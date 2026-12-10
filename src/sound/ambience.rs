use std::collections::HashSet;
use std::sync::{Arc, OnceLock};

use crate::abi::{Api, Field, Method, Object};

use super::preview::{CONTAINER, TRIGGER, valid_id};

const EMITTER: &std::ffi::CStr = c"chainsaw.SoundEnvSceneGenerator";
const POSITIONS: &std::ffi::CStr = c"chainsaw.SoundEnvSceneGenerator.TriggerPosition[]";
const POSITION: &std::ffi::CStr = c"chainsaw.SoundEnvSceneGenerator.TriggerPosition";
const CONTAINER_APP: &std::ffi::CStr = c"chainsaw.SoundContainerApp";
const TRIGGERS: &std::ffi::CStr = c"System.Collections.Generic.List`1<soundlib.SoundTriggerInfo>";
const GAME_OBJECT: &std::ffi::CStr = c"via.GameObject";
const MAX_ROWS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AmbienceSelection {
    pub generation: u64,
    pub index: usize,
}

pub(crate) struct AmbienceEntry {
    pub emitter: String,
    pub trigger: u32,
    pub event: u32,
    source: usize,
    container: usize,
    trigger_index: i32,
}

pub(crate) struct AmbienceCatalog {
    key: SceneKey,
    pub generation: u64,
    pub entries: Vec<AmbienceEntry>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct SceneKey {
    scene: usize,
    player: usize,
    stage: i32,
}

struct Methods {
    scene: Method,
    player: Method,
    stage: Method,
    components: Method,
    array_len: Method,
    component_at: Method,
    game_object: Method,
    name: Method,
    string_len: Method,
    string_char: Method,
    emitter_stage: Field,
    container: Field,
    positions: Field,
    position_at: Method,
    ambient_trigger: Method,
    triggers: Field,
    trigger_count: Method,
    trigger_at: Method,
    id: Field,
    event: Field,
    muted: Field,
    trigger_ctor: Method,
    range: Field,
    spatialization: Field,
    loaded: Field,
}

impl Methods {
    fn resolve(api: Api) -> Option<Self> {
        let method = |ty, name, ret, count| api.method(ty, name, ret, count).ok();
        let int = c"System.Int32";
        let uint = c"System.UInt32";
        let bool = c"System.Boolean";
        let void = c"System.Void";
        let stage = c"chainsaw.StageID";
        let context = c"chainsaw.CharacterContext";
        Some(Self {
            scene: api
                .static_method(c"via.SceneManager", c"get_CurrentScene", c"via.Scene", 0)
                .ok()?,
            player: method(
                c"chainsaw.CharacterManager",
                c"getPlayerContextRef()",
                context,
                0,
            )?,
            stage: method(context, c"get_CurrentStageID", stage, 0)?,
            components: method(
                c"via.Scene",
                c"findComponents(System.Type)",
                c"via.Component[]",
                1,
            )?,
            array_len: method(c"System.Array", c"get_Length", int, 0)?,
            component_at: method(
                c"via.Component[]",
                c"Get(System.Int32)",
                c"via.Component",
                1,
            )?,
            game_object: method(c"via.Component", c"get_GameObject", GAME_OBJECT, 0)?,
            name: method(GAME_OBJECT, c"get_Name", c"System.String", 0)?,
            string_len: method(c"System.String", c"get_Length", int, 0)?,
            string_char: method(
                c"System.String",
                c"get_Chars(System.Int32)",
                c"System.Char",
                1,
            )?,
            emitter_stage: api.field(EMITTER, c"_StageID", stage)?,
            container: api.field(EMITTER, c"_Container", CONTAINER_APP)?,
            positions: api.field(EMITTER, c"_TriggerPositionList", POSITIONS)?,
            position_at: method(POSITIONS, c"Get(System.Int32)", POSITION, 1)?,
            ambient_trigger: method(POSITION, c"get_TriggerId", uint, 0)?,
            triggers: api.field(CONTAINER, c"_TriggerInfoList", TRIGGERS)?,
            trigger_count: method(TRIGGERS, c"get_Count", int, 0)?,
            trigger_at: method(TRIGGERS, c"get_Item(System.Int32)", TRIGGER, 1)?,
            id: api.field(TRIGGER, c"_TriggerId", uint)?,
            event: api.field(TRIGGER, c"_EventId", uint)?,
            muted: api.field(TRIGGER, c"_Mute", bool)?,
            trigger_ctor: method(TRIGGER, c".ctor(soundlib.SoundTriggerInfo)", void, 1)?,
            range: api.field(TRIGGER, c"_TriggerRange", c"System.Single")?,
            spatialization: api.field(TRIGGER, c"_Spatialization", uint)?,
            loaded: api.field(CONTAINER, c"_LoadedData", c"System.Boolean")?,
        })
    }

    fn scene(&self, api: Api) -> Option<(Object, SceneKey)> {
        let scene = api.static_object(self.scene)?;
        let player = api.object(self.player, api.singleton(c"chainsaw.CharacterManager")?)?;
        let stage = api.integer(self.stage, player)?;
        (stage > 0).then_some((
            scene,
            SceneKey {
                scene: scene.addr(),
                player: player.addr(),
                stage,
            },
        ))
    }

    fn emitters(
        &self,
        api: Api,
        scene: Object,
        stage: i32,
    ) -> Option<impl Iterator<Item = Object>> {
        let list = api.object_with_object(self.components, scene, api.runtime_type(EMITTER)?)?;
        let len = api.integer(self.array_len, list)?;
        Some((0..len.clamp(0, 256)).filter_map(move |index| {
            let source = api.object_with_i32(self.component_at, list, index)?;
            (api.i32_field(self.emitter_stage, source) == Some(stage)).then_some(source)
        }))
    }

    fn trigger_list(&self, api: Api, emitter: Object) -> Option<(Object, Object, i32)> {
        let container = api.object_field(self.container, emitter)?;
        if api.bool_field(self.loaded, container) != Some(true) {
            return None;
        }
        let triggers = api.object_field(self.triggers, container)?;
        let count = api.integer(self.trigger_count, triggers)?;
        Some((container, triggers, count.clamp(0, 4096)))
    }

    fn scan(&self, api: Api, scene: Object, key: SceneKey) -> Option<Vec<AmbienceEntry>> {
        let mut entries = Vec::new();
        for emitter in self.emitters(api, scene, key.stage)? {
            let Some((container, triggers, trigger_count)) = self.trigger_list(api, emitter) else {
                continue;
            };
            let Some(positions) = api.object_field(self.positions, emitter) else {
                continue;
            };
            let name = api
                .object(self.game_object, emitter)
                .and_then(|go| api.object(self.name, go))
                .and_then(|text| api.string_value(self.string_len, self.string_char, text))
                .unwrap_or_else(|| "Scene ambience".into());
            let len = api
                .integer(self.array_len, positions)
                .unwrap_or(0)
                .clamp(0, 4096);
            let mut ids: HashSet<_> = (0..len)
                .filter_map(|i| {
                    let position = api.object_with_i32(self.position_at, positions, i)?;
                    api.integer(self.ambient_trigger, position)
                        .map(|id| id as u32)
                })
                .filter(|id| valid_id(*id))
                .collect();
            for index in 0..trigger_count {
                if ids.is_empty() {
                    break;
                }
                let Some(info) = api.object_with_i32(self.trigger_at, triggers, index) else {
                    continue;
                };
                let Some(id) = api.i32_field(self.id, info).map(|id| id as u32) else {
                    continue;
                };
                if !ids.contains(&id) || api.bool_field(self.muted, info) != Some(false) {
                    continue;
                }
                let Some(event) = api
                    .i32_field(self.event, info)
                    .map(|id| id as u32)
                    .filter(|&id| valid_id(id))
                else {
                    continue;
                };
                ids.remove(&id);
                entries.push(AmbienceEntry {
                    emitter: name.clone(),
                    trigger: id,
                    event,
                    source: emitter.addr(),
                    container: container.addr(),
                    trigger_index: index,
                });
                if entries.len() == MAX_ROWS {
                    return Some(entries);
                }
            }
        }
        Some(entries)
    }
}

#[derive(Default)]
pub(super) struct Ambience {
    methods: OnceLock<Option<Methods>>,
    generation: u64,
    pub catalog: Option<Arc<AmbienceCatalog>>,
}

impl Ambience {
    pub fn update(&mut self, api: Api, gameplay: bool, rescan: bool) {
        let Some(methods) = self.methods.get_or_init(|| Methods::resolve(api)).as_ref() else {
            return;
        };
        let current = gameplay.then(|| methods.scene(api)).flatten();
        let Some((scene, key)) = current else {
            self.catalog = None;
            return;
        };
        if !rescan
            && self
                .catalog
                .as_ref()
                .is_some_and(|catalog| catalog.key == key)
        {
            return;
        }
        self.catalog = methods.scan(api, scene, key).map(|entries| {
            self.generation = self.generation.wrapping_add(1);
            Arc::new(AmbienceCatalog {
                key,
                generation: self.generation,
                entries,
            })
        });
    }

    pub fn selected(
        &self,
        api: Api,
        selection: AmbienceSelection,
    ) -> Result<(Object, Object, &'static str), &'static str> {
        let stale = "Ambience changed. Select a sound from the refreshed list.";
        let methods = self.methods.get().and_then(Option::as_ref).ok_or(stale)?;
        let (scene, key) = methods.scene(api).ok_or(stale)?;
        let catalog = self
            .catalog
            .as_ref()
            .filter(|catalog| catalog.key == key && catalog.generation == selection.generation)
            .ok_or(stale)?;
        let entry = catalog.entries.get(selection.index).ok_or(stale)?;
        let emitter = methods
            .emitters(api, scene, key.stage)
            .ok_or(stale)?
            .find(|emitter| emitter.addr() == entry.source)
            .ok_or(stale)?;
        let (container, triggers, count) = methods.trigger_list(api, emitter).ok_or(stale)?;
        if container.addr() != entry.container || entry.trigger_index >= count {
            return Err(stale);
        }
        let info = api
            .object_with_i32(methods.trigger_at, triggers, entry.trigger_index)
            .ok_or(stale)?;
        if api.i32_field(methods.id, info).map(|id| id as u32) != Some(entry.trigger)
            || api.i32_field(methods.event, info).map(|id| id as u32) != Some(entry.event)
            || api.bool_field(methods.muted, info) != Some(false)
        {
            return Err(stale);
        }
        let preview = api
            .create_instance(TRIGGER)
            .ok_or("Could not create the sound preview.")?;
        api.call_object(methods.trigger_ctor, preview, info)
            .and_then(|()| api.set_f32_field(methods.range, preview, 0.0))
            .and_then(|()| api.set_i32_field(methods.spatialization, preview, 0))
            .ok_or("Could not initialize the sound preview.")?;
        Ok((container, preview, "scene ambience"))
    }
}
