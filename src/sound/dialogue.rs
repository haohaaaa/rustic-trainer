use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use crate::abi::{Api, Field, GameGuid, Method, Object, RetainedObject};

const CAMPAIGN: &std::ffi::CStr = c"chainsaw.CampaignManager";
const DIRECTOR: &std::ffi::CStr = c"chainsaw.DialogSessionDirector";
const MESSAGE_MANAGER: &std::ffi::CStr = c"chainsaw.MessageManager";
const DIALOG_MANAGER: &std::ffi::CStr = c"chainsaw.DialogManager";
const CHAPTERS: &std::ffi::CStr =
    c"System.Collections.Generic.Dictionary`2<chainsaw.ChapterID,chainsaw.DialogSessionUserdata>";
const UNIT: &std::ffi::CStr = c"chainsaw.DialogSessionUnit";
const UNIT_ARRAY: &std::ffi::CStr = c"chainsaw.DialogSessionUnit[]";
const HANDLE: &std::ffi::CStr = c"chainsaw.gui.MessageParamHandleBase";
const HANDLE_LIST: &std::ffi::CStr =
    c"System.Collections.Generic.List`1<chainsaw.gui.MessageParamHandleBase>";
const ARGS: &std::ffi::CStr = c"chainsaw.gui.MessageHandleRequestArgs";
const MAX_CHAPTER_LINES: i32 = 512;
const REQUEST_SETTLE: Duration = Duration::from_millis(500);
// chainsaw.gui.MessageAnalyzeType.Conv
const CONVERSATION: i32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DialogueSelection {
    pub generation: u64,
    pub index: i32,
}

pub(crate) struct DialogueEntry {
    pub index: i32,
    pub label: String,
    pub guid: String,
    id: GameGuid,
}

pub(crate) struct DialogueCatalog {
    source: usize,
    pub chapter: i32,
    pub generation: u64,
    pub entries: Vec<DialogueEntry>,
}

struct Methods {
    chapter: Method,
    chapters: Field,
    contains_chapter: Method,
    chapter_data: Method,
    session_list: Field,
    array_len: Method,
    session_at: Method,
    enabled: Field,
    id: Field,
    manager: Method,
    handles: [Field; 2],
    handle_count: Method,
    handle_item: Method,
    args_ctor: Method,
    args_type: Field,
    request: Method,
    ended: Field,
    stop: Method,
}

impl Methods {
    fn resolve(api: Api) -> Option<Self> {
        let method = |ty, name, ret, count| api.method(ty, name, ret, count).ok();
        let int = c"System.Int32";
        let boolean = c"System.Boolean";
        let void = c"System.Void";
        let chapter = c"chainsaw.ChapterID";
        let userdata = c"chainsaw.DialogSessionUserdata";
        Some(Self {
            chapter: method(CAMPAIGN, c"get_CurrentChapter", chapter, 0)?,
            chapters: api.field(DIRECTOR, c"_ChapterUserdata", CHAPTERS)?,
            contains_chapter: method(CHAPTERS, c"ContainsKey", boolean, 1)?,
            chapter_data: method(CHAPTERS, c"get_Item", userdata, 1)?,
            session_list: api.field(userdata, c"_DialogSessionList", UNIT_ARRAY)?,
            array_len: method(c"System.Array", c"get_Length", int, 0)?,
            session_at: method(UNIT_ARRAY, c"Get(System.Int32)", UNIT, 1)?,
            enabled: api.field(UNIT, c"_Enable", boolean)?,
            id: api.field(UNIT, c"_DialogMessage", c"System.Guid")?,
            manager: method(MESSAGE_MANAGER, c"get_DialogManager", DIALOG_MANAGER, 0)?,
            handles: [
                api.field(DIALOG_MANAGER, c"_ReqHandleList", HANDLE_LIST)?,
                api.field(DIALOG_MANAGER, c"_CurrHandleList", HANDLE_LIST)?,
            ],
            handle_count: method(HANDLE_LIST, c"get_Count", int, 0)?,
            handle_item: method(HANDLE_LIST, c"get_Item", HANDLE, 1)?,
            args_ctor: method(ARGS, c".ctor()", void, 0)?,
            args_type: api.field(ARGS, c"AnalyzeType", c"chainsaw.gui.MessageAnalyzeType")?,
            request: method(
                DIALOG_MANAGER,
                c"requestConv",
                c"chainsaw.ConvMessageParamHandle",
                2,
            )?,
            ended: api.field(HANDLE, c"IsEnded", boolean)?,
            stop: method(HANDLE, c"requestForceEnd", void, 0)?,
        })
    }

    fn source(&self, api: Api) -> Option<(i32, Object)> {
        let chapter = api.integer(self.chapter, api.singleton(CAMPAIGN)?)?;
        let dict = api.object_field(self.chapters, api.singleton(DIRECTOR)?)?;
        if !api.boolean_with_i32(self.contains_chapter, dict, chapter)? {
            return None;
        }
        let data = api.object_with_i32(self.chapter_data, dict, chapter)?;
        Some((chapter, api.object_field(self.session_list, data)?))
    }

    fn line(&self, api: Api, array: Object, index: i32) -> Option<GameGuid> {
        let unit = api.object_with_i32(self.session_at, array, index)?;
        if !api.bool_field(self.enabled, unit)? {
            return None;
        }
        let id = api.guid_field(self.id, unit)?;
        (id.0 != [0; 16]).then_some(id)
    }

    fn manager(&self, api: Api) -> Option<Object> {
        api.object(self.manager, api.singleton(MESSAGE_MANAGER)?)
    }

    fn contains(&self, api: Api, manager: Object, handle: Object) -> Option<bool> {
        for field in self.handles {
            let list = api.object_field(field, manager)?;
            let count = api.integer(self.handle_count, list)?;
            if !(0..=128).contains(&count) {
                return None;
            }
            for index in 0..count {
                if api.object_with_i32(self.handle_item, list, index)?.addr() == handle.addr() {
                    return Some(true);
                }
            }
        }
        Some(false)
    }
}

struct Preview {
    manager: usize,
    handle: RetainedObject,
    started: Instant,
    stop_requested: bool,
}

#[derive(Default)]
pub(super) struct Dialogue {
    methods: OnceLock<Option<Methods>>,
    generation: u64,
    pub catalog: Option<Arc<DialogueCatalog>>,
    active: Option<Preview>,
}

impl Dialogue {
    pub fn update(&mut self, api: Api, gameplay: bool, rescan: bool, now: Instant) {
        let Some(methods) = self.methods.get_or_init(|| Methods::resolve(api)).as_ref() else {
            return;
        };
        if self.active.as_ref().is_some_and(|preview| {
            let handle = preview.handle.get();
            api.bool_field(methods.ended, handle) == Some(true)
                || methods.manager(api).is_some_and(|manager| {
                    manager.addr() != preview.manager
                        || (now.duration_since(preview.started) >= REQUEST_SETTLE
                            && methods.contains(api, manager, handle) == Some(false))
                })
        }) {
            self.active = None;
        }
        let source = gameplay.then(|| methods.source(api)).flatten();
        let Some((chapter, array)) = source else {
            self.catalog = None;
            return;
        };
        if !rescan
            && self
                .catalog
                .as_ref()
                .is_some_and(|old| old.chapter == chapter && old.source == array.addr())
        {
            return;
        }
        let length = api.integer(methods.array_len, array).unwrap_or(0);
        let entries = (0..length.clamp(0, MAX_CHAPTER_LINES))
            .filter_map(|index| {
                let id = methods.line(api, array, index)?;
                Some(DialogueEntry {
                    index,
                    label: format!("Dialogue {}", index + 1),
                    guid: format_guid(id),
                    id,
                })
            })
            .collect();
        self.generation = self.generation.wrapping_add(1);
        self.catalog = Some(Arc::new(DialogueCatalog {
            source: array.addr(),
            chapter,
            generation: self.generation,
            entries,
        }));
    }

    pub fn play(
        &mut self,
        api: Api,
        selection: DialogueSelection,
        now: Instant,
    ) -> Result<&'static str, &'static str> {
        let stale = "Dialogue catalog changed. Select a line from the refreshed list.";
        let methods = self.methods.get().and_then(Option::as_ref).ok_or(stale)?;
        let catalog = self
            .catalog
            .as_ref()
            .filter(|catalog| catalog.generation == selection.generation)
            .ok_or(stale)?;
        let entry = catalog
            .entries
            .iter()
            .find(|entry| entry.index == selection.index)
            .ok_or(stale)?;
        let (chapter, array) = methods.source(api).ok_or(stale)?;
        if chapter != catalog.chapter
            || array.addr() != catalog.source
            || api
                .integer(methods.array_len, array)
                .is_none_or(|length| entry.index >= length)
            || methods.line(api, array, entry.index) != Some(entry.id)
        {
            return Err(stale);
        }
        let manager = methods.manager(api).ok_or(stale)?;
        if self.active.is_some()
            || methods.handles.iter().any(|&field| {
                api.object_field(field, manager)
                    .and_then(|list| api.integer(methods.handle_count, list))
                    != Some(0)
            })
        {
            return Err("Wait for the current dialogue to finish or stop the preview.");
        }
        let args = api
            .create_instance(ARGS)
            .ok_or("Could not create dialogue options.")?;
        api.call_void(methods.args_ctor, args)
            .and_then(|()| api.set_i32_field(methods.args_type, args, CONVERSATION))
            .ok_or("Could not initialize dialogue options.")?;
        let handle = api
            .object_with_guid_object(methods.request, manager, entry.id, args)
            .ok_or("The game declined this dialogue.")?;
        let handle = api.retain(handle).ok_or_else(|| {
            let _ = api.call_void(methods.stop, handle);
            "Could not retain the dialogue preview."
        })?;
        self.active = Some(Preview {
            manager: manager.addr(),
            handle,
            started: now,
            stop_requested: false,
        });
        Ok("chapter dialogue")
    }

    pub fn stop(&mut self, api: Api) -> bool {
        let Some(preview) = self.active.as_mut() else {
            return true;
        };
        let Some(methods) = self.methods.get().and_then(Option::as_ref) else {
            return false;
        };
        let handle = preview.handle.get();
        if api.bool_field(methods.ended, handle) == Some(true)
            || methods.manager(api).is_some_and(|manager| {
                manager.addr() != preview.manager
                    || methods.contains(api, manager, handle) == Some(false)
            })
        {
            self.active = None;
            return true;
        }
        if !preview.stop_requested {
            preview.stop_requested = api.call_void(methods.stop, handle).is_some();
        }
        preview.stop_requested
    }

    pub fn active(&self) -> bool {
        self.active.is_some()
    }
}

fn format_guid(id: GameGuid) -> String {
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = id.0;
    format!(
        "{d:02x}{c:02x}{b:02x}{a:02x}-{f:02x}{e:02x}-{h:02x}{g:02x}-{i:02x}{j:02x}-{k:02x}{l:02x}{m:02x}{n:02x}{o:02x}{p:02x}"
    )
}
