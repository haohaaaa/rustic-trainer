use std::sync::Arc;

use crate::abi::{Api, Field, Method, Object};

use super::preview::{CONTAINER, TRIGGER, valid_id};

const CHARACTER_MANAGER: &std::ffi::CStr = c"chainsaw.CharacterManager";
const CHARACTER_CONTEXT: &std::ffi::CStr = c"chainsaw.CharacterContext";
const GAME_OBJECT: &std::ffi::CStr = c"via.GameObject";
const GUN_CONTAINER: &std::ffi::CStr = c"chainsaw.SoundGunContainer";
const TRIGGER_LIST: &std::ffi::CStr =
    c"System.Collections.Generic.List`1<soundlib.SoundTriggerInfo>";
const MAX_TRIGGERS: i32 = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SfxSource {
    Character,
    Weapon,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SfxSelection {
    pub source: SfxSource,
    pub generation: u64,
    pub index: i32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct ContainerKey {
    object: usize,
    list: usize,
    count: i32,
}

pub(crate) struct SfxEntry {
    pub index: i32,
    pub trigger_id: u32,
    pub event_id: u32,
    label: Option<&'static str>,
    pub muted: bool,
}

impl SfxEntry {
    pub fn name(&self) -> &'static str {
        self.label.unwrap_or("Unidentified")
    }
}

pub(crate) struct SfxCatalog {
    key: ContainerKey,
    pub generation: u64,
    pub entries: Vec<SfxEntry>,
}

impl SfxCatalog {
    fn preview_entry(&self, selection: SfxSelection) -> Option<&SfxEntry> {
        if self.generation != selection.generation {
            return None;
        }
        self.entries
            .iter()
            .find(|entry| entry.index == selection.index && !entry.muted)
    }
}

pub(super) struct LiveContainer {
    object: Object,
    list: Object,
    key: ContainerKey,
}

pub(super) struct SfxTargets {
    player_context: Method,
    player_body: Method,
    player_head: Method,
    equipment: Method,
    equipped_weapon: Method,
    game_object: Method,
    component: Method,
    trigger_list: Field,
    list_count: Method,
    list_item: Method,
    trigger_id: Field,
    event_id: Field,
    muted: Field,
    loaded: Field,
    shot: Option<Field>,
    shell: Option<Field>,
}

impl SfxTargets {
    pub fn resolve(api: Api) -> Option<Self> {
        let method = |ty, name, ret, params| api.method(ty, name, ret, params).ok();
        Some(Self {
            player_context: method(
                CHARACTER_MANAGER,
                c"getPlayerContextRef()",
                CHARACTER_CONTEXT,
                0,
            )?,
            player_body: method(CHARACTER_CONTEXT, c"get_BodyGameObject", GAME_OBJECT, 0)?,
            player_head: method(
                CHARACTER_CONTEXT,
                c"get_HeadUpdater",
                c"chainsaw.CharacterHeadUpdater",
                0,
            )?,
            equipment: method(
                c"chainsaw.PlayerHeadUpdater",
                c"get_Equipment",
                c"chainsaw.PlayerEquipment",
                0,
            )?,
            equipped_weapon: method(
                c"chainsaw.Equipment",
                c"getEquipWeapon",
                c"chainsaw.Arms",
                0,
            )?,
            game_object: method(c"via.Component", c"get_GameObject", GAME_OBJECT, 0)?,
            component: method(
                GAME_OBJECT,
                c"getComponent(System.Type)",
                c"via.Component",
                1,
            )?,
            trigger_list: api.field(CONTAINER, c"_TriggerInfoList", TRIGGER_LIST)?,
            list_count: method(TRIGGER_LIST, c"get_Count", c"System.Int32", 0)?,
            list_item: method(TRIGGER_LIST, c"get_Item(System.Int32)", TRIGGER, 1)?,
            trigger_id: api.field(TRIGGER, c"_TriggerId", c"System.UInt32")?,
            event_id: api.field(TRIGGER, c"_EventId", c"System.UInt32")?,
            muted: api.field(TRIGGER, c"_Mute", c"System.Boolean")?,
            loaded: api.field(CONTAINER, c"_LoadedData", c"System.Boolean")?,
            shot: api.field(GUN_CONTAINER, c"_TriggerShot", c"System.UInt32"),
            shell: api.field(GUN_CONTAINER, c"_TriggerShellDrop", c"System.UInt32"),
        })
    }

    pub fn current(&self, api: Api) -> [Option<LiveContainer>; 2] {
        let Some(context) = api
            .singleton(CHARACTER_MANAGER)
            .and_then(|manager| api.object(self.player_context, manager))
        else {
            return [None, None];
        };
        let character = api
            .object(self.player_body, context)
            .and_then(|body| self.container(api, body, c"chainsaw.SoundPlayerContainer"));
        let weapon = api
            .object(self.player_head, context)
            .and_then(|head| api.object(self.equipment, head))
            .and_then(|equipment| api.object(self.equipped_weapon, equipment))
            .and_then(|weapon| api.object(self.game_object, weapon))
            .and_then(|object| self.container(api, object, c"chainsaw.SoundWeaponContainer"));
        [character, weapon]
    }

    fn container(&self, api: Api, object: Object, ty: &std::ffi::CStr) -> Option<LiveContainer> {
        let kind = api.runtime_type(ty)?;
        let object = api.object_with_object(self.component, object, kind)?;
        if !api.bool_field(self.loaded, object)? {
            return None;
        }
        let list = api.object_field(self.trigger_list, object)?;
        let count = api.integer(self.list_count, list)?;
        if !(0..=MAX_TRIGGERS).contains(&count) {
            return None;
        }
        Some(LiveContainer {
            object,
            list,
            key: ContainerKey {
                object: object.addr(),
                list: list.addr(),
                count,
            },
        })
    }

    pub fn refresh(
        &self,
        api: Api,
        catalog: &mut Option<Arc<SfxCatalog>>,
        live: Option<&LiveContainer>,
        source: SfxSource,
        rescan: bool,
        next_generation: &mut u64,
    ) {
        let Some(live) = live else {
            *catalog = None;
            return;
        };
        if !rescan && catalog.as_ref().is_some_and(|old| old.key == live.key) {
            return;
        }
        *next_generation = next_generation.wrapping_add(1);
        let shot = self
            .shot
            .and_then(|field| api.i32_field(field, live.object))
            .map(|id| id as u32);
        let shell = self
            .shell
            .and_then(|field| api.i32_field(field, live.object))
            .map(|id| id as u32);
        let entries = (0..live.key.count)
            .filter_map(|index| {
                let info = api.object_with_i32(self.list_item, live.list, index)?;
                let trigger_id = api.i32_field(self.trigger_id, info)? as u32;
                let event_id = api.i32_field(self.event_id, info)? as u32;
                if !valid_id(trigger_id) || !valid_id(event_id) {
                    return None;
                }
                let label = match source {
                    SfxSource::Character
                        if (trigger_id, event_id) == (126_057_983, 954_507_100) =>
                    {
                        Some("Footstep (left)")
                    }
                    SfxSource::Character
                        if (trigger_id, event_id) == (893_238_976, 954_507_100) =>
                    {
                        Some("Footstep (right)")
                    }
                    SfxSource::Character
                        if (trigger_id, event_id) == (1_327_025_640, 18_976_231) =>
                    {
                        Some("Character voice (emote)")
                    }
                    SfxSource::Weapon if shot == Some(trigger_id) => Some("Gunshot"),
                    SfxSource::Weapon if shell == Some(trigger_id) => Some("Shell casing drop"),
                    _ => None,
                };
                Some(SfxEntry {
                    index,
                    trigger_id,
                    event_id,
                    label,
                    muted: api.bool_field(self.muted, info)?,
                })
            })
            .collect();
        *catalog = Some(Arc::new(SfxCatalog {
            key: live.key,
            generation: *next_generation,
            entries,
        }));
    }

    pub fn selected(
        &self,
        api: Api,
        live: Option<&LiveContainer>,
        catalog: Option<&SfxCatalog>,
        selection: SfxSelection,
    ) -> Result<(Object, Object, &'static str), &'static str> {
        let stale = "Source changed. Select a sound from the refreshed list.";
        let live = live.ok_or(stale)?;
        let catalog = catalog
            .filter(|catalog| catalog.key == live.key)
            .ok_or(stale)?;
        let entry = catalog.preview_entry(selection).ok_or(stale)?;
        let info = api
            .object_with_i32(self.list_item, live.list, entry.index)
            .ok_or(stale)?;
        if api.i32_field(self.trigger_id, info).map(|id| id as u32) != Some(entry.trigger_id)
            || api.i32_field(self.event_id, info).map(|id| id as u32) != Some(entry.event_id)
            || api.bool_field(self.muted, info) != Some(false)
        {
            return Err(stale);
        }
        Ok((live.object, info, entry.name()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rescan_cannot_replay_a_selection_from_an_older_catalog() {
        let mut catalog = SfxCatalog {
            key: ContainerKey {
                object: 1,
                list: 2,
                count: 3,
            },
            generation: 11,
            entries: vec![
                SfxEntry {
                    index: 0,
                    trigger_id: 3_074_067_878,
                    event_id: 4_248_629_768,
                    label: Some("Gunshot"),
                    muted: false,
                },
                SfxEntry {
                    index: 2,
                    trigger_id: 6,
                    event_id: 7,
                    label: None,
                    muted: true,
                },
                SfxEntry {
                    index: 1,
                    trigger_id: 4,
                    event_id: 5,
                    label: None,
                    muted: false,
                },
            ],
        };
        let selection = SfxSelection {
            source: SfxSource::Weapon,
            generation: 11,
            index: 0,
        };
        assert_eq!(
            catalog.preview_entry(selection).map(|event| event.event_id),
            Some(4_248_629_768)
        );
        assert_eq!(
            catalog
                .preview_entry(SfxSelection {
                    index: 1,
                    ..selection
                })
                .map(SfxEntry::name),
            Some("Unidentified")
        );
        assert!(
            catalog
                .preview_entry(SfxSelection {
                    index: 2,
                    ..selection
                })
                .is_none()
        );
        catalog.generation = 12;
        assert!(catalog.preview_entry(selection).is_none());
    }
}
