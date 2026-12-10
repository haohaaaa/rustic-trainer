use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::accesskit::{
    Action, ActionData, ActionRequest, Node, NodeId, Toggled, TreeId, TreeUpdate,
};
use egui::{Context, Event, Id, RawInput, Rect};
use egui_inspection::{InspectionPlugin, Request, Response};
use serde_json::{Value, json};

use super::{RpcError, RpcResult};

#[cfg(test)]
mod tests;

const TIMEOUT: Duration = Duration::from_secs(1);
const UNAVAILABLE: RpcError = (-32020, "Trainer window is hidden or unavailable");
const STALE: RpcError = (
    -32021,
    "UI snapshot or control is stale; read ui.tree again",
);
const UNSUPPORTED: RpcError = (-32022, "Control does not support this operation");
const BUSY: RpcError = (
    -32023,
    "Trainer UI is busy with another request or human input",
);
const TIMEOUT_ERROR: RpcError = (-32024, "UI request timed out before submission");
const UNKNOWN: RpcError = (
    -32025,
    "UI operation result unknown; inspect the current UI",
);
const PENDING: u8 = 0;
const SUBMITTED: u8 = 1;
const FINISHED: u8 = 2;
const CANCELED: u8 = 3;

pub(super) fn is_method(method: &str) -> bool {
    matches!(
        method,
        "ui.show" | "ui.hide" | "ui.tree" | "ui.click" | "ui.set"
    )
}

enum Operation {
    Click,
    Set(ActionData),
}

impl Operation {
    fn action(&self) -> Action {
        match self {
            Self::Click => Action::Click,
            Self::Set(_) => Action::SetValue,
        }
    }

    fn event(&self, target_node: NodeId) -> Event {
        Event::AccessKitActionRequest(ActionRequest {
            action: self.action(),
            target_node,
            target_tree: TreeId::ROOT,
            data: match self {
                Self::Click => None,
                Self::Set(data) => Some(data.clone()),
            },
        })
    }
}

enum Command {
    SetVisibility(bool),
    Tree,
    Act {
        snapshot: String,
        target: NodeId,
        operation: Operation,
    },
}

impl Command {
    fn parse(method: &str, params: &Value) -> Result<Self, RpcError> {
        match method {
            "ui.show" => return Ok(Self::SetVisibility(true)),
            "ui.hide" => return Ok(Self::SetVisibility(false)),
            "ui.tree" => return Ok(Self::Tree),
            _ => {}
        }
        let snapshot = params["snapshot"]
            .as_str()
            .filter(|text| !text.is_empty() && text.len() <= 40)
            .ok_or((-32602, "Expected a UI snapshot token"))?;
        let target = params["id"]
            .as_str()
            .and_then(|id| id.parse::<u64>().ok())
            .filter(|id| *id != 0)
            .map(NodeId)
            .ok_or((-32602, "Expected a nonzero decimal UI node ID string"))?;
        let operation = match method {
            "ui.click" => Operation::Click,
            "ui.set" => {
                let value = &params["value"];
                let data = if let Some(text) = value.as_str().filter(|text| text.len() <= 4096) {
                    ActionData::Value(text.into())
                } else if let Some(number) = value.as_f64().filter(|number| number.is_finite()) {
                    ActionData::NumericValue(number)
                } else {
                    return Err((
                        -32602,
                        "Expected a finite number or at most 4096 UTF-8 text bytes",
                    ));
                };
                Operation::Set(data)
            }
            _ => return Err((-32601, "Method not found")),
        };
        Ok(Self::Act {
            snapshot: snapshot.into(),
            target,
            operation,
        })
    }
}

enum Reply {
    Visibility(bool),
    Tree(Arc<Tree>),
    Applied,
}

struct Job {
    command: Command,
    generation: u64,
    token: String,
    deadline: Instant,
    state: AtomicU8,
    reply: SyncSender<Result<Reply, RpcError>>,
}

impl Job {
    fn pending(&self) -> bool {
        self.state.load(Ordering::Acquire) == PENDING && Instant::now() < self.deadline
    }

    fn transition(&self, from: u8, to: u8) -> bool {
        self.state
            .compare_exchange(from, to, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    fn reply(&self, from: u8, result: Result<Reply, RpcError>) -> bool {
        if !self.transition(from, FINISHED) {
            return false;
        }
        let _ = self.reply.try_send(result);
        true
    }

    fn timeout(&self) -> RpcError {
        let state = self.state.swap(CANCELED, Ordering::AcqRel);
        if !matches!(self.command, Command::Tree) && matches!(state, SUBMITTED | FINISHED) {
            UNKNOWN
        } else {
            TIMEOUT_ERROR
        }
    }
}

#[derive(Default)]
pub(crate) struct Mailbox {
    // Odd generations are visible and even generations are unavailable. A hide/show cycle
    // invalidates every previously issued snapshot even when no render occurs while hidden.
    generation: AtomicU64,
    sequence: AtomicU64,
    slot: Mutex<Option<Arc<Job>>>,
}

impl Mailbox {
    pub(crate) fn hide(&self) {
        if self
            .generation
            .try_update(Ordering::AcqRel, Ordering::Acquire, |generation| {
                (!generation.is_multiple_of(2)).then_some(generation.wrapping_add(1))
            })
            .is_ok()
            && let Some(job) = self.job()
            && !matches!(job.command, Command::SetVisibility(_))
        {
            job.reply(PENDING, Err(UNAVAILABLE));
        }
    }

    pub(crate) fn apply_visibility(&self, set_visible: impl FnOnce(bool)) {
        let Some(job) = self.job() else { return };
        let Command::SetVisibility(visible) = job.command else {
            return;
        };
        if !job.pending() || !job.transition(PENDING, SUBMITTED) {
            return;
        }
        set_visible(visible);
        if visible {
            self.generation.fetch_or(1, Ordering::AcqRel);
        } else {
            self.hide();
        }
        job.reply(SUBMITTED, Ok(Reply::Visibility(visible)));
    }

    fn job(&self) -> Option<Arc<Job>> {
        self.slot.try_lock().ok()?.clone()
    }

    pub(super) fn call(&self, method: &str, params: &Value) -> RpcResult {
        let command = Command::parse(method, params)?;
        let generation = self.generation.load(Ordering::Acquire);
        if generation.is_multiple_of(2) && !matches!(command, Command::SetVisibility(_)) {
            return Err(UNAVAILABLE);
        }
        let (reply, response) = mpsc::sync_channel(1);
        let sequence = self.sequence.fetch_add(1, Ordering::Relaxed);
        let job = Arc::new(Job {
            command,
            generation,
            token: format!("{:x}-{sequence:x}", std::process::id()),
            deadline: Instant::now() + TIMEOUT,
            state: AtomicU8::new(PENDING),
            reply,
        });
        {
            let mut slot = self.slot.lock().expect("inspection mailbox lock");
            if slot.is_some() {
                return Err(BUSY);
            }
            *slot = Some(Arc::clone(&job));
        }
        let result = response
            .recv_timeout(job.deadline.saturating_duration_since(Instant::now()))
            .or_else(|_| response.try_recv())
            .unwrap_or_else(|_| Err(job.timeout()));
        *self.slot.lock().expect("inspection mailbox lock") = None;
        match result? {
            Reply::Visibility(visible) => Ok(json!({"state": "applied", "visible": visible})),
            Reply::Tree(tree) => Ok(tree.json(&job.token)),
            Reply::Applied => Ok(json!({"state": "applied"})),
        }
    }
}

#[derive(Default)]
pub(crate) struct Inspector {
    snapshot: Option<Snapshot>,
    validated: Option<Arc<Job>>,
}

struct Snapshot {
    generation: u64,
    token: String,
    tree: Arc<Tree>,
}

pub(crate) struct Frame {
    job: Arc<Job>,
    response: Receiver<Response>,
    collecting_tree: bool,
    target_visible: bool,
}

impl Frame {
    pub(crate) fn after_draw(&mut self, ctx: &Context) {
        if self.collecting_tree
            && let Command::Act { target, .. } = &self.job.command
        {
            // During the pass, read_response prefers the just-drawn widget.
            self.target_visible = ctx.has_accesskit_node(egui_id(*target))
                && interactive_rect(ctx, *target).is_some();
        }
    }
}

impl Inspector {
    pub(crate) fn invalidate(&mut self) {
        self.snapshot = None;
        self.validated = None;
    }

    pub(crate) fn begin(
        &mut self,
        mailbox: &Mailbox,
        ctx: &Context,
        input: &RawInput,
        human_busy: bool,
    ) -> Option<Frame> {
        let mut generation = mailbox.generation.load(Ordering::Acquire);
        if generation.is_multiple_of(2) {
            generation = mailbox.generation.fetch_or(1, Ordering::AcqRel) | 1;
        }
        let validated = self.validated.take();
        let job = mailbox.job().filter(|job| job.pending())?;
        if job.generation != generation && !matches!(job.command, Command::SetVisibility(_)) {
            job.reply(PENDING, Err(UNAVAILABLE));
            return None;
        }
        let request = match &job.command {
            Command::SetVisibility(_) => return None,
            Command::Tree => Request::GetTree,
            Command::Act {
                snapshot,
                target,
                operation,
            } => {
                if human_busy || has_human_input(ctx, input) {
                    job.reply(PENDING, Err(BUSY));
                    return None;
                }
                let check = self
                    .snapshot
                    .as_ref()
                    .filter(|source| source.generation == generation && &source.token == snapshot)
                    .ok_or(STALE)
                    .and_then(|source| source.tree.check(*target, operation));
                if let Err(error) = check {
                    job.reply(PENDING, Err(error));
                    return None;
                }
                if validated.is_some_and(|validated| Arc::ptr_eq(&validated, &job)) {
                    Request::ApplyEvents {
                        events: vec![operation.event(*target)],
                    }
                } else {
                    Request::GetTree
                }
            }
        };
        let collecting_tree = matches!(request, Request::GetTree);
        if ctx.with_plugin::<InspectionPlugin, _>(|_| ()).is_none() {
            ctx.add_plugin(InspectionPlugin::new(Some("Rustic Trainer".into())));
        }
        if collecting_tree {
            ctx.enable_accesskit();
        } else {
            if !job.pending() || !job.transition(PENDING, SUBMITTED) {
                return None;
            }
            self.snapshot = None;
        }
        let (reply, response) = mpsc::sync_channel(1);
        ctx.with_plugin::<InspectionPlugin, _>(|plugin| {
            plugin.submit(request, move |result| {
                let _ = reply.try_send(result);
            });
        });
        Some(Frame {
            job,
            response,
            collecting_tree,
            target_visible: false,
        })
    }

    pub(crate) fn finish(
        &mut self,
        mailbox: &Mailbox,
        ctx: &Context,
        frame: Frame,
        final_tree: Option<TreeUpdate>,
    ) {
        if frame.collecting_tree {
            ctx.disable_accesskit();
        }
        let job = frame.job;
        match frame.response.try_recv() {
            Ok(Response::Done) => {
                job.reply(SUBMITTED, Ok(Reply::Applied));
            }
            Ok(Response::Tree {
                accesskit: Some(update),
                ..
            }) if job.pending() && job.generation == mailbox.generation.load(Ordering::Acquire) => {
                // A multi-pass frame can replace the tree after the plugin has replied.
                let tree = Tree::new(ctx, final_tree.unwrap_or(update));
                match &job.command {
                    Command::SetVisibility(_) => unreachable!("visibility is applied before egui"),
                    Command::Tree => {
                        let tree = Arc::new(tree);
                        if job.pending() && job.reply(PENDING, Ok(Reply::Tree(Arc::clone(&tree)))) {
                            self.snapshot = Some(Snapshot {
                                generation: job.generation,
                                token: job.token.clone(),
                                tree,
                            });
                        }
                    }
                    Command::Act {
                        target, operation, ..
                    } => {
                        if frame.target_visible
                            && tree.supports(*target, operation).is_ok()
                            && self
                                .snapshot
                                .as_ref()
                                .is_some_and(|snapshot| snapshot.tree.same_control(&tree, *target))
                        {
                            self.validated = Some(job);
                        } else {
                            job.reply(PENDING, Err(STALE));
                        }
                    }
                }
            }
            _ => {
                job.reply(PENDING, Err(UNAVAILABLE));
                job.reply(SUBMITTED, Err(UNKNOWN));
            }
        }
    }
}

fn has_human_input(ctx: &Context, input: &RawInput) -> bool {
    ctx.dragged_id().is_some()
        || ctx.input(|input| input.pointer.any_down())
        || input.events.iter().any(|event| match event {
            Event::ModifiersChanged(_) | Event::WindowFocused(_) | Event::PointerGone => false,
            Event::PointerMoved(pos) => ctx.input(|input| input.pointer.latest_pos()) != Some(*pos),
            _ => true,
        })
}

fn egui_id(node: NodeId) -> Id {
    // Only IDs read from egui's own tree reach this function. They are nonzero hashes.
    unsafe { Id::from_high_entropy_bits(node.0) }
}

fn interactive_rect(ctx: &Context, node: NodeId) -> Option<Rect> {
    let response = ctx.read_response(egui_id(node))?;
    if !response.enabled()
        || !response.visible()
        || !ctx.memory(|memory| memory.allows_interaction(response.layer_id))
    {
        return None;
    }
    let rect = ctx
        .layer_transform_to_global(response.layer_id)
        .map_or(response.interact_rect, |transform| {
            transform * response.interact_rect
        });
    (rect.is_finite() && rect.intersect(ctx.viewport_rect()).is_positive()).then_some(rect)
}

struct Tree {
    update: TreeUpdate,
    indexes: HashMap<NodeId, usize>,
    parents: HashMap<NodeId, NodeId>,
    targets: HashSet<NodeId>,
}

impl Tree {
    fn new(ctx: &Context, update: TreeUpdate) -> Self {
        let mut indexes = HashMap::new();
        let mut parents = HashMap::new();
        let mut targets = HashSet::new();
        let interactive = ctx.interactive_rects_last_pass();
        for (index, (id, node)) in update.nodes.iter().enumerate() {
            indexes.insert(*id, index);
            for child in node.children() {
                parents.insert(*child, *id);
            }
            if !node.is_disabled()
                && (node.supports_action(Action::Click) || node.supports_action(Action::SetValue))
                && interactive_rect(ctx, *id).is_some_and(|rect| interactive.contains(&rect))
            {
                targets.insert(*id);
            }
        }
        Self {
            update,
            indexes,
            parents,
            targets,
        }
    }

    fn node(&self, id: NodeId) -> Option<&Node> {
        self.indexes
            .get(&id)
            .map(|index| &self.update.nodes[*index].1)
    }

    fn label(&self, node: &Node) -> Option<String> {
        let labels = node.labelled_by().iter().filter_map(|id| {
            let label = self.node(*id)?;
            label.label().or_else(|| label.value())
        });
        if let Some(label) = node.label() {
            Some(label.into())
        } else {
            let label = labels.collect::<Vec<_>>().join(" ");
            (!label.is_empty()).then_some(label)
        }
    }

    fn state(node: &Node) -> Value {
        match node.toggled() {
            Some(Toggled::True) => json!(true),
            Some(Toggled::False) => json!(false),
            Some(Toggled::Mixed) => json!("mixed"),
            None => node
                .numeric_value()
                .filter(|value| value.is_finite())
                .map(|value| json!(value))
                .or_else(|| node.value().map(|value| json!(value)))
                .or_else(|| node.is_selected().map(|selected| json!(selected)))
                .unwrap_or(Value::Null),
        }
    }

    fn check(&self, id: NodeId, operation: &Operation) -> Result<(), RpcError> {
        self.supports(id, operation)?;
        self.targets.contains(&id).then_some(()).ok_or(UNSUPPORTED)
    }

    fn supports(&self, id: NodeId, operation: &Operation) -> Result<(), RpcError> {
        let node = self.node(id).ok_or(STALE)?;
        if node.is_disabled() || !node.supports_action(operation.action()) {
            return Err(UNSUPPORTED);
        }
        let numeric = node.numeric_value().is_some();
        match operation {
            Operation::Set(ActionData::NumericValue(_)) if !numeric => Err(UNSUPPORTED),
            Operation::Set(ActionData::Value(_)) if numeric => Err(UNSUPPORTED),
            _ => Ok(()),
        }
    }

    fn same_control(&self, current: &Self, id: NodeId) -> bool {
        let Some((before, after)) = self.node(id).zip(current.node(id)) else {
            return false;
        };
        self.parents.get(&id) == current.parents.get(&id)
            && before.role() == after.role()
            && self.label(before) == current.label(after)
            && Self::state(before) == Self::state(after)
    }

    fn json(&self, token: &str) -> Value {
        let nodes: Vec<_> = self
            .update
            .nodes
            .iter()
            .map(|(id, node)| {
                let mut actions = Vec::new();
                if self.targets.contains(id) {
                    if node.supports_action(Action::Click) {
                        actions.push("click");
                    }
                    if node.supports_action(Action::SetValue) {
                        actions.push("set");
                    }
                }
                json!({
                    "id": id.0.to_string(),
                    "parent_id": self.parents.get(id).map(|parent| parent.0.to_string()),
                    "role": format!("{:?}", node.role()),
                    "label": self.label(node),
                    "value": Self::state(node),
                    "actions": actions,
                })
            })
            .collect();
        json!({"snapshot": token, "nodes": nodes})
    }
}
