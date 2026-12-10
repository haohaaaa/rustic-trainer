use std::collections::{HashSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::abi::{Api, Method, Object};

use super::{ARMS, Game, VIA_GAME_OBJECT, VIA_RENDER_MESH};

const SCAN_INTERVAL: Duration = Duration::from_millis(500);
const MAX_OBJECTS: usize = 128;
const STRING: &std::ffi::CStr = c"System.String";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeshPartsAction {
    pub revision: u64,
    pub change: MeshPartsChange,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeshPartsChange {
    Set { mesh: usize, id: u8, visible: bool },
    SetMesh { mesh: usize, visible: bool },
    RestoreMesh { mesh: usize },
    Solo { mesh: usize, id: u8 },
    SetAll { visible: bool },
    Restore,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeshPartsBatchAction {
    pub revision: u64,
    pub targets: Vec<(usize, u8)>,
    pub visible: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct MeshKey {
    mesh: usize,
    owner: usize,
    material: Option<i32>,
    material_count: Option<i32>,
}

pub(crate) struct MeshPart {
    pub id: u8,
    pub visible: bool,
    original: Option<bool>,
}

impl MeshPart {
    pub(crate) fn changed(&self) -> bool {
        self.original
            .is_some_and(|original| original != self.visible)
    }
}

pub(crate) struct MeshEntry {
    key: MeshKey,
    pub label: Arc<MeshLabel>,
    pub parts: Vec<MeshPart>,
}

#[derive(Default)]
pub(crate) struct MeshLabel {
    pub object: Option<String>,
    pub materials: Vec<String>,
}

#[derive(Default)]
pub(crate) struct MeshPartsView {
    pub revision: u64,
    pub meshes: Vec<MeshEntry>,
}

impl MeshPartsView {
    fn same_parts<'a>(&self, meshes: impl ExactSizeIterator<Item = &'a MeshEntry>) -> bool {
        self.meshes.len() == meshes.len()
            && self.meshes.iter().zip(meshes).all(|(old, new)| {
                old.key == new.key
                    && old
                        .parts
                        .iter()
                        .map(|part| part.id)
                        .eq(new.parts.iter().map(|part| part.id))
            })
    }
}

#[derive(Default)]
pub(crate) struct MeshPartsState {
    root: Option<usize>,
    last_scan: Option<Instant>,
    view: Arc<MeshPartsView>,
}

impl MeshPartsState {
    pub(super) fn has_overrides(&self) -> bool {
        self.view
            .meshes
            .iter()
            .any(|mesh| mesh.parts.iter().any(MeshPart::changed))
    }

    pub(crate) fn clear(&mut self) {
        if self.root.take().is_some() {
            self.last_scan = None;
            self.view = Arc::new(MeshPartsView {
                revision: self.view.revision.wrapping_add(1),
                ..MeshPartsView::default()
            });
        }
    }

    pub(crate) fn view(&self) -> Arc<MeshPartsView> {
        Arc::clone(&self.view)
    }
}

pub(super) struct MeshTargets {
    count: Method,
    index: Method,
    get: Method,
    set: Method,
    material: Option<Method>,
    material_hash: Option<Method>,
    material_count: Option<Method>,
    material_name: Option<Method>,
    object_name: Option<Method>,
    string_access: Option<(Method, Method)>,
}

impl MeshTargets {
    pub(super) fn resolve(api: Api) -> Option<Self> {
        Some(Self {
            count: api
                .method(
                    VIA_RENDER_MESH,
                    c"getPartsEnableIndicesCount",
                    c"System.UInt64",
                    0,
                )
                .ok()?,
            index: api
                .method(
                    VIA_RENDER_MESH,
                    c"getPartsEnableIndices(System.UInt64)",
                    c"System.Byte",
                    1,
                )
                .ok()?,
            get: api
                .method(
                    VIA_RENDER_MESH,
                    c"getPartsEnable(System.UInt64)",
                    c"System.Boolean",
                    1,
                )
                .ok()?,
            set: api
                .method(
                    VIA_RENDER_MESH,
                    c"setPartsEnable(System.UInt64, System.Boolean)",
                    c"System.Void",
                    2,
                )
                .ok()?,
            material: api
                .method(
                    VIA_RENDER_MESH,
                    c"get_Material",
                    c"via.render.MeshMaterialResourceHolder",
                    0,
                )
                .ok(),
            material_hash: api
                .method(c"via.ResourceHolder", c"GetHashCode", c"System.Int32", 0)
                .ok(),
            material_count: api
                .method(VIA_RENDER_MESH, c"get_MaterialNum", c"System.UInt32", 0)
                .ok(),
            material_name: api
                .method(
                    VIA_RENDER_MESH,
                    c"getMaterialName(System.UInt32)",
                    STRING,
                    1,
                )
                .ok(),
            object_name: api.method(VIA_GAME_OBJECT, c"get_Name", STRING, 0).ok(),
            string_access: api
                .method(STRING, c"get_Length", c"System.Int32", 0)
                .ok()
                .zip(
                    api.method(STRING, c"get_Chars(System.Int32)", c"System.Char", 1)
                        .ok(),
                ),
        })
    }

    fn part_visibility(&self, api: Api, mesh: Object, id: u8) -> Option<bool> {
        api.boolean_with_u64(self.get, mesh, u64::from(id))
    }

    fn set_visible(&self, api: Api, mesh: Object, part: &mut MeshPart, visible: bool) {
        let before = part.visible;
        if visible != before
            && api
                .call_u64_bool(self.set, mesh, u64::from(part.id), visible)
                .is_some()
            && let Some(actual) = self.part_visibility(api, mesh, part.id)
            && actual != before
        {
            part.original.get_or_insert(before);
            part.visible = actual;
        }
        if part.original == Some(part.visible) {
            part.original = None;
        }
    }

    fn label(&self, api: Api, owner: Object, mesh: Object, key: MeshKey) -> MeshLabel {
        let Some((length, char_at)) = self.string_access else {
            return MeshLabel::default();
        };
        let read = |string| {
            api.string_value(length, char_at, string)
                .map(|name| name.trim().to_owned())
                .filter(|name| !name.is_empty())
        };
        let object = self
            .object_name
            .and_then(|method| api.object(method, owner))
            .and_then(read);
        let mut materials = Vec::new();
        if let Some(method) = self.material_name {
            for index in 0..key.material_count.unwrap_or(0).clamp(0, 32) {
                if let Some(name) = api.object_with_i32(method, mesh, index).and_then(read)
                    && !materials.contains(&name)
                {
                    materials.push(name);
                }
            }
        }
        MeshLabel { object, materials }
    }

    fn inspect(
        &self,
        api: Api,
        mesh: Object,
        owner: Object,
        view: &MeshPartsView,
    ) -> Option<MeshEntry> {
        let count = api.u64(self.count, mesh)?.min(256);
        let mut ids = (0..count)
            .map(|index| api.byte_with_u64(self.index, mesh, index))
            .collect::<Option<Vec<_>>>()?;
        ids.sort_unstable();
        ids.dedup();
        if ids.is_empty() {
            return None;
        }
        let key = MeshKey {
            mesh: mesh.addr(),
            owner: owner.addr(),
            // The getter creates a new holder wrapper. Its hash identifies the resource.
            material: self
                .material
                .zip(self.material_hash)
                .and_then(|(get, hash)| api.integer(hash, api.object(get, mesh)?)),
            material_count: self
                .material_count
                .and_then(|method| api.integer(method, mesh)),
        };
        let previous = view.meshes.iter().find(|entry| entry.key == key);
        let mut parts = Vec::with_capacity(ids.len());
        for id in ids {
            let visible = self.part_visibility(api, mesh, id)?;
            let original = previous
                .and_then(|entry| entry.parts.iter().find(|part| part.id == id))
                .and_then(|part| part.original);
            parts.push(MeshPart {
                id,
                visible,
                original,
            });
        }
        let label = previous.map_or_else(
            || Arc::new(self.label(api, owner, mesh, key)),
            |entry| Arc::clone(&entry.label),
        );
        Some(MeshEntry { key, label, parts })
    }
}

impl Game {
    pub(super) fn update_mesh_parts(
        &self,
        api: Api,
        state: &mut MeshPartsState,
        root: Option<Object>,
        action: Option<MeshPartsAction>,
        batch: Option<MeshPartsBatchAction>,
    ) {
        let (Some(root), Some(targets)) = (root, &self.mesh_targets) else {
            state.clear();
            return;
        };
        if state.root != Some(root.addr()) {
            state.clear();
            state.root = Some(root.addr());
        }
        let now = Instant::now();
        if action.is_none()
            && batch.is_none()
            && state
                .last_scan
                .is_some_and(|last| now.duration_since(last) < SCAN_INTERVAL)
        {
            return;
        }
        state.last_scan = Some(now);
        let Some(mut meshes) = self.scan_character_meshes(api, root, targets, &state.view) else {
            state.clear();
            return;
        };
        let revision = state.view.revision.wrapping_add(u64::from(
            !state.view.same_parts(meshes.iter().map(|(_, mesh)| mesh)),
        ));
        if let Some(action) = action.filter(|action| action.revision == revision) {
            match action.change {
                MeshPartsChange::Set { mesh, id, visible } => {
                    if let Some((object, entry)) = meshes.get_mut(mesh)
                        && let Some(part) = entry.parts.iter_mut().find(|part| part.id == id)
                    {
                        targets.set_visible(api, *object, part, visible);
                    }
                }
                MeshPartsChange::SetMesh { mesh, visible } => {
                    if let Some((object, entry)) = meshes.get_mut(mesh) {
                        for part in &mut entry.parts {
                            if part.visible != visible {
                                targets.set_visible(api, *object, part, visible);
                            }
                        }
                    }
                }
                MeshPartsChange::RestoreMesh { mesh } => {
                    if let Some((object, entry)) = meshes.get_mut(mesh) {
                        for part in &mut entry.parts {
                            if let Some(original) = part.original {
                                targets.set_visible(api, *object, part, original);
                            }
                        }
                    }
                }
                MeshPartsChange::Solo { mesh, id } => {
                    for (m_idx, (object, entry)) in meshes.iter_mut().enumerate() {
                        for part in &mut entry.parts {
                            let target_vis = m_idx == mesh && part.id == id;
                            if part.visible != target_vis {
                                targets.set_visible(api, *object, part, target_vis);
                            }
                        }
                    }
                }
                MeshPartsChange::SetAll { visible } => {
                    for (object, entry) in &mut meshes {
                        for part in &mut entry.parts {
                            if part.visible != visible {
                                targets.set_visible(api, *object, part, visible);
                            }
                        }
                    }
                }
                MeshPartsChange::Restore => {
                    for (object, entry) in &mut meshes {
                        for part in &mut entry.parts {
                            if let Some(original) = part.original {
                                targets.set_visible(api, *object, part, original);
                            }
                        }
                    }
                }
            }
        }
        if let Some(batch) = batch.filter(|batch| batch.revision == revision) {
            for (mesh_idx, part_id) in batch.targets {
                if let Some((object, entry)) = meshes.get_mut(mesh_idx)
                    && let Some(part) = entry.parts.iter_mut().find(|part| part.id == part_id)
                    && part.visible != batch.visible
                {
                    targets.set_visible(api, *object, part, batch.visible);
                }
            }
        }
        state.view = Arc::new(MeshPartsView {
            revision,
            meshes: meshes.into_iter().map(|(_, entry)| entry).collect(),
        });
    }

    fn scan_character_meshes(
        &self,
        api: Api,
        root: Object,
        targets: &MeshTargets,
        view: &MeshPartsView,
    ) -> Option<Vec<(Object, MeshEntry)>> {
        let component = self.convenience.go_get_component?;
        let mesh_type = api.runtime_type(VIA_RENDER_MESH)?;
        let weapon_type = api.runtime_type(ARMS)?;
        let transform = self.camera.go_get_transform?;
        let get_child = self.visibility_stealth.transform_get_child?;
        let get_sibling = self.visibility_stealth.transform_get_next?;
        let get_object = self.visibility_stealth.transform_get_game_object?;
        let mut queue = VecDeque::from([root]);
        let mut visited = HashSet::new();
        let mut meshes = Vec::new();
        while let Some(owner) = queue.pop_front() {
            if !visited.insert(owner.addr()) {
                continue;
            }
            if visited.len() > MAX_OBJECTS {
                break;
            }
            if api
                .object_with_object(component, owner, weapon_type)
                .is_some()
            {
                continue;
            }
            if let Some(mesh) = api.object_with_object(component, owner, mesh_type)
                && let Some(entry) = targets.inspect(api, mesh, owner, view)
            {
                meshes.push((mesh, entry));
            }
            let mut child = api
                .object(transform, owner)
                .and_then(|parent| api.object(get_child, parent));
            for _ in 0..MAX_OBJECTS {
                let Some(node) = child else { break };
                if let Some(object) = api.object(get_object, node) {
                    queue.push_back(object);
                }
                child = api.object(get_sibling, node);
            }
        }
        Some(meshes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(material: i32, id: u8, visible: bool) -> MeshEntry {
        MeshEntry {
            key: MeshKey {
                mesh: 1,
                owner: 2,
                material: Some(material),
                material_count: Some(1),
            },
            label: Arc::default(),
            parts: vec![MeshPart {
                id,
                visible,
                original: None,
            }],
        }
    }

    #[test]
    fn actions_follow_the_mesh_layout_even_for_part_ids_above_31() {
        let view = MeshPartsView {
            revision: 1,
            meshes: vec![entry(1, 45, true)],
        };
        assert!(view.same_parts([entry(1, 45, false)].iter()));
        assert!(!view.same_parts([entry(1, 44, true)].iter()));
        assert!(!view.same_parts([entry(2, 45, true)].iter()));
    }
}
