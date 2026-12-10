use std::ffi::CStr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::abi::{Api, Field, Method, Object};

use super::{CHARACTER_CONTEXT, CHARACTER_MANAGER, PLAYER_BASE_CONTEXT, SYSTEM_ARRAY};

pub(super) const COSTUME_MANAGER: &CStr = c"chainsaw.CostumeManager";
const COSTUME_PRESET: &CStr = c"chainsaw.CostumeManager.Preset";
const COSTUME_CATALOG: &CStr =
    c"System.Collections.Concurrent.ConcurrentDictionary`2<chainsaw.CharacterKindID,chainsaw.CostumeManager.Preset>";
const PRESET_DATA: &CStr =
    c"share.DictionaryCatalog`2<System.UInt32,chainsaw.CostumeManager.Preset.Datas>";
const DATAS: &CStr = c"chainsaw.CostumeManager.Preset.Datas";
const DATAS_ARRAY: &CStr = c"chainsaw.CostumeManager.Preset.Datas[]";
const PART_DATA: &CStr = c"chainsaw.CostumeManager.Preset.Data";
const PART_ARRAY: &CStr = c"chainsaw.CostumeManager.Preset.Data[]";
const PREFAB: &CStr = c"share.PrefabController";
const STRING: &CStr = c"System.String";
const CATALOG_RETRY: Duration = Duration::from_secs(1);
const CHANGE_TIMEOUT: Duration = Duration::from_secs(10);

const PLAYER_SYNTH_PRESETS: [u32; 2] = [0xF000_0001, 0xF000_0002];
const PARTNER_SYNTH_PRESETS: [u32; 2] = [0xF000_0003, 0xF000_0004];

#[derive(Clone, Copy)]
pub(super) enum OutfitTarget {
    Player,
    Partner,
}

/// Playable, partner, and story NPC CharacterKindIDs whose costume catalogs can be
/// registered into the active player's `DataList` for runtime cross-character outfit swaps.
const CROSS_CHARACTER_KINDS: &[(u32, &str)] = &[
    (100_000, "Leon"),
    (110_000, "Ashley"),
    (200_031, "Ada"),
    (200_032, "Luis"),
    (200_034, "Merchant"),
    (200_035, "Hunnigan"),
    (200_036, "Mendez / NPC"),
    (200_037, "Salazar / NPC"),
    (380_000, "Mercs Ada / Krauser"),
];

pub(super) struct CostumeCatalogMethods {
    catalog: Field,
    contains: Method,
    entry: Method,
    preset_data: Method,
    keys: Method,
    length: Method,
    key_at: Method,
}

impl CostumeCatalogMethods {
    pub(super) fn resolve(api: Api) -> Option<Self> {
        let method = |ty, name, result, count| api.method(ty, name, result, count).ok();
        Some(Self {
            catalog: api.field(COSTUME_MANAGER, c"Catalog", COSTUME_CATALOG)?,
            contains: method(COSTUME_CATALOG, c"ContainsKey", c"System.Boolean", 1)?,
            entry: method(COSTUME_CATALOG, c"get_Item", COSTUME_PRESET, 1)?,
            preset_data: method(COSTUME_PRESET, c"get_DataList", PRESET_DATA, 0)?,
            keys: method(PRESET_DATA, c"getKeys", c"System.UInt32[]", 0)?,
            length: method(SYSTEM_ARRAY, c"get_Length", c"System.Int32", 0)?,
            key_at: method(
                c"System.UInt32[]",
                c"Get(System.Int32)",
                c"System.UInt32",
                1,
            )?,
        })
    }

    pub(super) fn catalog(&self, api: Api, manager: Object) -> Option<Object> {
        api.object_field(self.catalog, manager)
    }

    pub(super) fn data(&self, api: Api, catalog: Object, kind: u32) -> Option<Object> {
        if !api.boolean_with_i32(self.contains, catalog, kind as i32)? {
            return None;
        }
        let entry = api.object_with_i32(self.entry, catalog, kind as i32)?;
        api.object(self.preset_data, entry)
    }

    pub(super) fn keys(
        &self,
        api: Api,
        data: Object,
        limit: i32,
    ) -> Option<impl Iterator<Item = (i32, u32)>> {
        let keys = api.object(self.keys, data)?;
        let count = api.integer(self.length, keys)?.clamp(0, limit);
        let key_at = self.key_at;
        Some(
            (0..count)
                .filter_map(move |i| api.integer_at(key_at, keys, i).map(|key| (i, key as u32))),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OutfitRequest {
    revision: u64,
    expected_kind: u32,
    expected_preset: u32,
    source_kind: u32,
    preset: u32,
}

#[derive(Debug)]
pub(crate) struct OutfitPreset {
    pub kind: u32,
    pub character: String,
    pub id: u32,
    pub label: String,
}

#[derive(Clone, Copy)]
pub(crate) enum OutfitStatus {
    Idle,
    Loading,
    Applied,
    Failed(&'static str),
}

#[derive(Clone)]
pub(crate) struct PlayerOutfitView {
    revision: u64,
    pub player_kind: u32,
    pub current_kind: u32,
    pub current: u32,
    pub restore: Option<(u32, u32)>,
    pub presets: Arc<[OutfitPreset]>,
    pub busy: bool,
    pub status: OutfitStatus,
}

impl PlayerOutfitView {
    pub(crate) fn request(&self, source_kind: u32, preset: u32) -> OutfitRequest {
        OutfitRequest {
            revision: self.revision,
            expected_kind: self.current_kind,
            expected_preset: self.current,
            source_kind,
            preset,
        }
    }
}

#[derive(Default)]
pub(crate) struct PlayerOutfitState {
    revision: u64,
    active: Option<ActiveOutfit>,
}

struct PendingSwap {
    raw_target: u32,
    source_kind: u32,
    source_preset: u32,
    synth_id: Option<u32>,
    started: Instant,
}

struct ActiveOutfit {
    identity: (usize, u32, Option<u32>),
    view: PlayerOutfitView,
    original: Option<(u32, u32)>,
    raw_current: u32,
    current_synth: Option<u32>,
    stale_synth: Option<u32>,
    pending: Option<PendingSwap>,
    catalog_scan: Option<Instant>,
}

impl ActiveOutfit {
    fn observe(&mut self, raw_current: u32, changing: bool, now: Instant) {
        self.raw_current = raw_current;
        if self.pending.is_none() && raw_current != self.current_raw_expected() {
            // External outfit change (e.g. cutscene or another script)
            self.view.current_kind = self.view.player_kind;
            self.view.current = raw_current;
            self.current_synth = None;
            self.view.status = OutfitStatus::Idle;
        }
        if let Some(pending) = &self.pending {
            if !changing && raw_current == pending.raw_target {
                let finished = self.pending.take().expect("pending present");
                if let Some(prev) = self.current_synth
                    && Some(prev) != finished.synth_id
                {
                    self.stale_synth = Some(prev);
                }
                self.current_synth = finished.synth_id;
                self.view.current_kind = finished.source_kind;
                self.view.current = finished.source_preset;
                self.view.status = OutfitStatus::Applied;
            } else if now.duration_since(pending.started) >= CHANGE_TIMEOUT {
                let timed_out = self.pending.take().expect("pending present");
                if let Some(synth) = timed_out.synth_id
                    && self.current_synth != Some(synth)
                {
                    self.stale_synth = Some(synth);
                }
                self.view.status = OutfitStatus::Failed("Outfit change timed out");
            }
        }
        if self.pending.is_none()
            && !changing
            && self.original == Some((self.view.current_kind, self.view.current))
        {
            self.original = None;
        }
        self.view.busy = changing || self.pending.is_some();
        self.view.restore = self
            .original
            .filter(|&(ok, op)| ok != self.view.current_kind || op != self.view.current);
    }

    fn current_raw_expected(&self) -> u32 {
        self.current_synth.unwrap_or(self.view.current)
    }

    fn accepts(&self, request: OutfitRequest) -> bool {
        !self.view.busy
            && request.revision == self.view.revision
            && request.expected_kind == self.view.current_kind
            && request.expected_preset == self.view.current
            && (request.source_kind != self.view.current_kind
                || request.preset != self.view.current)
            && (self.view.restore == Some((request.source_kind, request.preset))
                || self
                    .view
                    .presets
                    .iter()
                    .any(|p| p.kind == request.source_kind && p.id == request.preset))
    }
}

impl PlayerOutfitState {
    pub(crate) fn clear(&mut self) {
        self.active = None;
    }

    pub(crate) fn view(&self) -> Option<PlayerOutfitView> {
        self.active.as_ref().map(|active| active.view.clone())
    }

    pub(super) fn restore_request(&self) -> Option<OutfitRequest> {
        let view = &self.active.as_ref()?.view;
        let (kind, preset) = view.restore?;
        Some(view.request(kind, preset))
    }

    pub(super) fn owns_change_for(&self, context: Object) -> bool {
        self.active
            .as_ref()
            .is_some_and(|active| active.identity.0 == context.addr() && active.original.is_some())
    }

    pub(super) fn pending(&self) -> bool {
        self.active
            .as_ref()
            .is_some_and(|active| active.pending.is_some())
    }
}

pub(super) struct PlayerOutfitMethods {
    catalog: CostumeCatalogMethods,
    costume: Method,
    kind: Method,
    current: Method,
    scenario: Method,
    changing: Method,
    valid: Method,
    request: Method,
    register: Option<Method>,
    unregister: Option<Method>,
    values: Method,
    value_at: Method,
    parts: Method,
    part_at: Method,
    prefab: Method,
    path: Method,
    string_length: Method,
    string_char: Method,
}

impl PlayerOutfitMethods {
    pub(super) fn resolve(api: Api) -> Option<Self> {
        let method = |ty, name, result, count| api.method(ty, name, result, count).ok();
        Some(Self {
            catalog: CostumeCatalogMethods::resolve(api)?,
            costume: method(CHARACTER_MANAGER, c"get_CostumeManager", COSTUME_MANAGER, 0)?,
            kind: method(
                CHARACTER_CONTEXT,
                c"get_KindID",
                c"chainsaw.CharacterKindID",
                0,
            )?,
            current: method(
                CHARACTER_CONTEXT,
                c"get_CostumePresetID",
                c"System.UInt32",
                0,
            )?,
            scenario: method(
                PLAYER_BASE_CONTEXT,
                c"get_ScenarioCostumePresetID",
                c"System.UInt32",
                0,
            )?,
            changing: method(
                CHARACTER_CONTEXT,
                c"get_IsCostumeChanging",
                c"System.Boolean",
                0,
            )?,
            valid: method(COSTUME_MANAGER, c"isExistAsset", c"System.Boolean", 2)?,
            request: method(
                CHARACTER_MANAGER,
                c"requestCostumeChange",
                c"System.Void",
                3,
            )?,
            register: method(
                PRESET_DATA,
                c"register(System.UInt32, chainsaw.CostumeManager.Preset.Datas)",
                c"System.Void",
                2,
            ),
            unregister: method(PRESET_DATA, c"unregister(System.UInt32)", c"System.Void", 1),
            values: method(PRESET_DATA, c"getValues", DATAS_ARRAY, 0)?,
            value_at: method(DATAS_ARRAY, c"Get(System.Int32)", DATAS, 1)?,
            parts: method(DATAS, c"get_Prefabs", PART_ARRAY, 0)?,
            part_at: method(PART_ARRAY, c"Get(System.Int32)", PART_DATA, 1)?,
            prefab: method(PART_DATA, c"get_PrefabController", PREFAB, 0)?,
            path: method(PREFAB, c"get_ResourcePath", STRING, 0)?,
            string_length: method(STRING, c"get_Length", c"System.Int32", 0)?,
            string_char: method(STRING, c"get_Chars(System.Int32)", c"System.Char", 1)?,
        })
    }

    pub(super) fn update(
        &self,
        api: Api,
        player: Object,
        state: &mut PlayerOutfitState,
        request: Option<OutfitRequest>,
        target: OutfitTarget,
    ) -> Option<()> {
        let manager = api.singleton(CHARACTER_MANAGER)?;
        let costume = api.object(self.costume, manager)?;
        let kind = api.integer(self.kind, player)? as u32;
        let current = api.integer(self.current, player)? as u32;
        let changing = api.boolean(self.changing, player)?;
        let scenario = match target {
            OutfitTarget::Player => api.integer(self.scenario, player).map(|value| value as u32),
            OutfitTarget::Partner => None,
        };
        let identity = (player.addr(), kind, scenario);
        let now = Instant::now();
        if state
            .active
            .as_ref()
            .is_none_or(|active| active.identity != identity)
        {
            state.revision = state.revision.wrapping_add(1);
            state.active = Some(ActiveOutfit {
                identity,
                view: PlayerOutfitView {
                    revision: state.revision,
                    player_kind: kind,
                    current_kind: kind,
                    current,
                    restore: None,
                    presets: Arc::default(),
                    busy: changing,
                    status: OutfitStatus::Idle,
                },
                original: None,
                raw_current: current,
                current_synth: None,
                stale_synth: None,
                pending: None,
                catalog_scan: None,
            });
        }
        let active = state.active.as_mut()?;
        active.observe(current, changing, now);

        // Clean up any stale synthetic preset once the game finished switching away from it.
        if let Some(stale) = active.stale_synth.take()
            && let Some(unreg) = self.unregister
            && let Some(catalog) = self.catalog.catalog(api, costume)
            && let Some(player_dl) = self.catalog.data(api, catalog, kind)
        {
            let _ = api.call_u32(unreg, player_dl, stale);
        }

        if active.view.presets.is_empty()
            && active
                .catalog_scan
                .is_none_or(|last| now.duration_since(last) >= CATALOG_RETRY)
        {
            active.catalog_scan = Some(now);
            active.view.presets = self
                .all_presets(api, costume, kind)
                .unwrap_or_default()
                .into();
        }

        let Some(request) = request.filter(|&request| active.accepts(request)) else {
            return Some(());
        };
        if api.boolean_with_two_u32(self.valid, costume, request.source_kind, request.preset)
            != Some(true)
        {
            active.view.status = OutfitStatus::Failed("Outfit is unavailable in this scene");
            return Some(());
        }

        let (raw_target, synth_id) = if request.source_kind == kind {
            (request.preset, None)
        } else {
            let Some(reg) = self.register else {
                active.view.status =
                    OutfitStatus::Failed("Cross-character swap unavailable on this build");
                return Some(());
            };
            let Some(catalog) = self.catalog.catalog(api, costume) else {
                active.view.status = OutfitStatus::Failed("Costume catalog unavailable");
                return Some(());
            };
            let Some(player_dl) = self.catalog.data(api, catalog, kind) else {
                active.view.status = OutfitStatus::Failed("Character costume DataList unavailable");
                return Some(());
            };
            let Some(source_datas) =
                self.find_preset_datas(api, catalog, request.source_kind, request.preset)
            else {
                active.view.status = OutfitStatus::Failed("Source character preset data not found");
                return Some(());
            };
            let [first, second] = match target {
                OutfitTarget::Player => PLAYER_SYNTH_PRESETS,
                OutfitTarget::Partner => PARTNER_SYNTH_PRESETS,
            };
            let synth = if active.raw_current == first {
                second
            } else {
                first
            };
            if api
                .call_u32_object(reg, player_dl, synth, source_datas)
                .is_none()
            {
                active.view.status =
                    OutfitStatus::Failed("Failed to register cross-character preset");
                return Some(());
            }
            (synth, Some(synth))
        };

        if api
            .request_costume_change(self.request, manager, player, raw_target)
            .is_none()
        {
            if let Some(synth) = synth_id
                && let Some(unreg) = self.unregister
                && let Some(catalog) = self.catalog.catalog(api, costume)
                && let Some(player_dl) = self.catalog.data(api, catalog, kind)
            {
                let _ = api.call_u32(unreg, player_dl, synth);
            }
            active.view.status = OutfitStatus::Failed("Game rejected the outfit request");
            return Some(());
        }

        active
            .original
            .get_or_insert((active.view.current_kind, active.view.current));
        active.pending = Some(PendingSwap {
            raw_target,
            source_kind: request.source_kind,
            source_preset: request.preset,
            synth_id,
            started: now,
        });
        active.view.busy = true;
        active.view.status = OutfitStatus::Loading;
        Some(())
    }

    fn find_preset_datas(
        &self,
        api: Api,
        catalog: Object,
        source_kind: u32,
        preset_id: u32,
    ) -> Option<Object> {
        let data = self.catalog.data(api, catalog, source_kind)?;
        let values = api.object(self.values, data)?;
        let (index, _) = self
            .catalog
            .keys(api, data, 64)?
            .find(|&(_, id)| id == preset_id)?;
        api.object_with_i32(self.value_at, values, index)
    }

    fn all_presets(
        &self,
        api: Api,
        costume: Object,
        player_kind: u32,
    ) -> Option<Vec<OutfitPreset>> {
        let catalog = self.catalog.catalog(api, costume)?;
        let mut out = Vec::new();
        let mut seen_kinds = Vec::new();

        // Always list the player's own character first.
        let player_name = character_kind_label(player_kind);
        self.collect_kind_presets(api, costume, catalog, player_kind, &player_name, &mut out);
        seen_kinds.push(player_kind);

        // If `register` is available, also list cross-character outfits from other catalogs.
        if self.register.is_some() {
            for &(kind, name) in CROSS_CHARACTER_KINDS {
                if seen_kinds.contains(&kind) {
                    continue;
                }
                self.collect_kind_presets(api, costume, catalog, kind, name, &mut out);
                seen_kinds.push(kind);
            }
        }
        Some(out)
    }

    fn collect_kind_presets(
        &self,
        api: Api,
        costume: Object,
        catalog: Object,
        kind: u32,
        character: &str,
        out: &mut Vec<OutfitPreset>,
    ) {
        let Some(data) = self.catalog.data(api, catalog, kind) else {
            return;
        };
        let Some(keys) = self.catalog.keys(api, data, 64) else {
            return;
        };
        let values = api.object(self.values, data);
        for (index, id) in keys {
            if PLAYER_SYNTH_PRESETS.contains(&id) || PARTNER_SYNTH_PRESETS.contains(&id) {
                continue;
            }
            if api.boolean_with_two_u32(self.valid, costume, kind, id) != Some(true) {
                continue;
            }
            let label = values
                .and_then(|array| self.prefab_stem(api, array, index))
                .map_or_else(|| format!("Preset {id}"), |stem| format!("{stem} ({id})"));
            out.push(OutfitPreset {
                kind,
                character: character.to_owned(),
                id,
                label,
            });
        }
    }

    fn prefab_stem(&self, api: Api, values: Object, index: i32) -> Option<String> {
        let data = api.object_with_i32(self.value_at, values, index)?;
        let parts = api.object(self.parts, data)?;
        if api.integer(self.catalog.length, parts)? == 0 {
            return None;
        }
        let part = api.object_with_i32(self.part_at, parts, 0)?;
        let prefab = api.object(self.prefab, part)?;
        let path = api.object(self.path, prefab)?;
        let path = api.string_value(self.string_length, self.string_char, path)?;
        let file = path.rsplit(['/', '\\']).next()?;
        Some(file.strip_suffix(".pfb").unwrap_or(file).to_owned())
    }
}

fn character_kind_label(kind: u32) -> String {
    if kind == 200_030 {
        return "Ashley (Partner)".to_owned();
    }
    CROSS_CHARACTER_KINDS
        .iter()
        .find(|&&(k, _)| k == kind)
        .map_or_else(|| format!("Kind {kind}"), |&(_, name)| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outfit_request_matches_the_same_player_and_waits_for_game_completion() {
        let start = Instant::now();
        let mut outfit = ActiveOutfit {
            identity: (1, 100_000, Some(10)),
            view: PlayerOutfitView {
                revision: 3,
                player_kind: 100_000,
                current_kind: 100_000,
                current: 10,
                restore: None,
                presets: Arc::new([
                    OutfitPreset {
                        kind: 100_000,
                        character: "Leon".into(),
                        id: 20,
                        label: "Alternate".into(),
                    },
                    OutfitPreset {
                        kind: 200_031,
                        character: "Ada".into(),
                        id: 99,
                        label: "cha200_00 (99)".into(),
                    },
                ]),
                busy: false,
                status: OutfitStatus::Idle,
            },
            original: None,
            raw_current: 10,
            current_synth: None,
            stale_synth: None,
            pending: None,
            catalog_scan: None,
        };
        let request = outfit.view.request(100_000, 20);
        assert!(outfit.accepts(request));
        assert!(!outfit.accepts(outfit.view.request(100_000, 30)));
        outfit.view.revision = 4;
        assert!(!outfit.accepts(request));

        outfit.original = Some((100_000, 10));
        outfit.pending = Some(PendingSwap {
            raw_target: 20,
            source_kind: 100_000,
            source_preset: 20,
            synth_id: None,
            started: start,
        });
        outfit.observe(20, true, start);
        assert!(outfit.view.busy);
        assert!(!outfit.accepts(outfit.view.request(100_000, 10)));
        outfit.observe(20, false, start);
        assert!(matches!(outfit.view.status, OutfitStatus::Applied));
        assert!(outfit.accepts(outfit.view.request(100_000, 10)));

        // Cross-character swap using synthetic preset ID
        let ada_req = outfit.view.request(200_031, 99);
        assert!(outfit.accepts(ada_req));
        let [synthetic, _] = PLAYER_SYNTH_PRESETS;
        outfit.pending = Some(PendingSwap {
            raw_target: synthetic,
            source_kind: 200_031,
            source_preset: 99,
            synth_id: Some(synthetic),
            started: start,
        });
        outfit.observe(synthetic, false, start);
        assert_eq!(outfit.view.current_kind, 200_031);
        assert_eq!(outfit.view.current, 99);
        assert_eq!(outfit.current_synth, Some(synthetic));

        // Restore original Leon outfit clears synthetic preset and restore state
        outfit.pending = Some(PendingSwap {
            raw_target: 10,
            source_kind: 100_000,
            source_preset: 10,
            synth_id: None,
            started: start,
        });
        outfit.observe(10, false, start);
        assert_eq!(outfit.stale_synth, Some(synthetic));
        assert!(outfit.view.restore.is_none());
        assert!(!outfit.view.busy);
    }
}
