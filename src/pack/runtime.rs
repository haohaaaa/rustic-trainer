//! Runtime Mod Pack controller: manages pack library scanning, active outfit/overlay
//! selections, memory VFS updates, and two-phase `CostumeManager` hot-swapping.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::{CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::abi::{Api, Field, Method, Object, RetainedObject};

use super::composition::{
    CUSTOM_OUTFIT_ID, PartRef, PatchEdit, PatchVariant, Resolver, resolve_custom,
};
use super::presentation::{Presentation, PresentationState};
use super::user_presets::{self, PresetEdit, UserPresets};
use super::vfs;
use super::{
    ArchiveSnapshot, LoadedPack, OutfitSpec, OutfitTarget, PackKind, PackManifest, PackSelection,
    PartSpec, ResolvedPackPlan, ScopeIssues, scan_pack_library, validate_source,
};

const CHARACTER_MANAGER: &CStr = c"chainsaw.CharacterManager";
const CHARACTER_CONTEXT: &CStr = c"chainsaw.CharacterContext";
const PLAYER_BASE_CONTEXT: &CStr = c"chainsaw.PlayerBaseContext";
const COSTUME_MANAGER: &CStr = c"chainsaw.CostumeManager";
const COSTUME_PRESET: &CStr = c"chainsaw.CostumeManager.Preset";
const COSTUME_CATALOG: &CStr =
    c"System.Collections.Concurrent.ConcurrentDictionary`2<chainsaw.CharacterKindID,chainsaw.CostumeManager.Preset>";
const PRESET_DATA: &CStr =
    c"share.DictionaryCatalog`2<System.UInt32,chainsaw.CostumeManager.Preset.Datas>";
const DATAS: &CStr = c"chainsaw.CostumeManager.Preset.Datas";
const PART_DATA: &CStr = c"chainsaw.CostumeManager.Preset.Data";
const PART_ARRAY: &CStr = c"chainsaw.CostumeManager.Preset.Data[]";
const INT_ARRAY: &CStr = c"System.Int32[]";
const PREFAB: &CStr = c"via.Prefab";
const PREFAB_CONTROLLER: &CStr = c"share.PrefabController";

/// Alternating synthetic preset IDs dedicated to runtime mod packs (disjoint from costume.rs).
const PLAYER_SYNTH_PRESETS: [u32; 2] = [0xF000_0011, 0xF000_0012];
const PARTNER_SYNTH_PRESETS: [u32; 2] = [0xF000_0013, 0xF000_0014];
const HAIR_SLOT_KEY: u32 = 1_341_135_168;
const SWAP_TIMEOUT: Duration = Duration::from_secs(10);
const CONTEXT_GRACE: Duration = Duration::from_secs(1);
/// Brief settle delay after returning to the scenario preset so RE Engine's async
/// ResourceManager releases unreferenced `.tex`/`.mdf2`/`.mesh` caches before reload.
const CACHE_FLUSH_SETTLE: Duration = Duration::from_millis(350);
const CUSTOM_OUTFITS_FILE: &str = "pack-outfits.json";
type CustomOutfits = BTreeMap<String, SavedOutfit>;

#[derive(Clone, Deserialize, Serialize)]
#[serde(untagged)]
pub(crate) enum SavedOutfit {
    Parts(Vec<PartRef>),
    Current(SavedCurrentOutfit),
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct SavedCurrentOutfit {
    pub(super) base: Option<SavedOutfitBase>,
    pub(super) replacements: Vec<SavedReplacement>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not", rename = "unsafe")]
    pub(super) requires_confirmation: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) versions: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) presentation: Vec<PresentationItem>,
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct SavedPack {
    pub(super) id: String,
    pub(super) selection: PackSelection,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) variant: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) presentation: Vec<PresentationItem>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum SavedOutfitBase {
    Pack(SavedPack),
    Parts(Vec<PartRef>),
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum SavedReplacement {
    Pack(SavedPack),
    Part(ComponentPatch),
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub(crate) struct ComponentPatch {
    pub(crate) part: PartRef,
    pub(crate) match_pfb: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) slot_key: Option<u32>,
}

impl ComponentPatch {
    fn pick(&self, target: OutfitTarget) -> PackUse {
        PackUse {
            id: format!("@part/{}/{}", self.part.pack, self.part.part),
            target: Some(target),
        }
    }
}

#[derive(Clone)]
pub(crate) struct CurrentPart {
    pub(crate) source: PartRef,
    pub(crate) model: PartSpec,
    pub(crate) slot_key: u32,
    pub(crate) replacement: Option<PackUse>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackAction {
    SetLibraryDir(String),
    Rescan,
    ValidateSource(PathBuf),
    EquipOutfit {
        pack_id: String,
        target: OutfitTarget,
        variant: Option<String>,
        presentation: Vec<PresentationItem>,
    },
    EquipCustom {
        target: OutfitTarget,
        parts: Vec<PartRef>,
    },
    SaveCustom {
        name: String,
        parts: Vec<PartRef>,
        replace: bool,
    },
    ApplyPart {
        target: OutfitTarget,
        replacement: ComponentPatch,
    },
    SaveCurrentOutfit {
        target: OutfitTarget,
        name: String,
        replace: bool,
    },
    EquipSavedOutfit {
        target: OutfitTarget,
        name: String,
    },
    DeleteSavedOutfit(String),
    ExportSavedOutfit {
        name: String,
        path: PathBuf,
    },
    ImportOutfit(PathBuf),
    UnequipOutfit(OutfitTarget),
    ConfirmUnsafe(bool),
    UndoPatch {
        pack_id: String,
        target: OutfitTarget,
    },
    ToggleOverlay {
        pack_id: String,
        enabled: bool,
    },
    SetSingle {
        pack: PackUse,
        group_id: String,
        option_id: String,
    },
    SetMulti {
        pack: PackUse,
        group_id: String,
        option_id: String,
        enabled: bool,
    },
    ApplyPreset {
        pack: PackUse,
        preset_id: String,
    },
    ApplyUserPreset {
        pack: PackUse,
        name: String,
    },
    EditUserPreset {
        pack: PackUse,
        edit: PresetEdit,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PresentationItem {
    Skeleton,
    MotionBank,
    ActionVoice,
}

impl PresentationItem {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Skeleton => "Skeleton proportions",
            Self::MotionBank => "Motion bank",
            Self::ActionVoice => "Action voice",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PackUse {
    pub id: String,
    pub target: Option<OutfitTarget>,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct OutfitActors {
    pub base_player: Option<usize>,
    pub player: Option<usize>,
    pub partner: Option<usize>,
}

impl OutfitActors {
    fn get(self, target: OutfitTarget) -> Option<Object> {
        match target {
            OutfitTarget::Player => self.player,
            OutfitTarget::Partner => self.partner.filter(|partner| Some(*partner) != self.player),
        }
        .map(Object::from_addr)
    }

    fn contains(self, actor: Object) -> bool {
        [self.base_player, self.player, self.partner].contains(&Some(actor.addr()))
    }
}

#[derive(Clone)]
pub(crate) enum PackValidation {
    Checking,
    Finished(Result<String, String>),
}

#[derive(Clone, Default)]
pub struct PackView {
    pub library_dir: String,
    pub packs: Arc<[PackManifest]>,
    pub scan_errors: Arc<[String]>,
    pub unavailable_packs: Arc<BTreeMap<String, String>>,
    pub(crate) scope_issues: Arc<BTreeMap<String, ScopeIssues>>,
    pub(crate) validation: Option<PackValidation>,
    pub(crate) unsafe_notice: Option<String>,
    pub active_outfits: BTreeMap<OutfitTarget, String>,
    pub(crate) active_patches: BTreeSet<PackUse>,
    pub(crate) current_parts: BTreeMap<OutfitTarget, Vec<CurrentPart>>,
    pub(crate) outfit_providers: BTreeMap<OutfitTarget, BTreeSet<String>>,
    pub restore_pending: BTreeSet<OutfitTarget>,
    pub partner_available: bool,
    pub player_outfit_owned: bool,
    pub partner_outfit_owned: bool,
    pub active_overlays: Arc<[String]>,
    pub selections: BTreeMap<PackUse, PackSelection>,
    pub user_presets: Arc<UserPresets>,
    pub(crate) custom_outfits: Arc<CustomOutfits>,
    pub preset_notice: Option<String>,
    pub vfs_mapped_files: usize,
    pub busy: bool,
    pub status: Option<String>,
}

struct PackCostumeMethods {
    costume: Method,
    kind: Method,
    current: Method,
    scenario: Method,
    changing: Method,
    request: Method,
    catalog: Field,
    contains: Method,
    entry: Method,
    data_list: Method,
    register: Method,
    unregister: Method,
    prefab_set_path: Method,
    pc_ctor: Method,
    datas_has_enhanced: Field,
    datas_requires_strands: Field,
    datas_arrays: [(Field, Method); 4],
    part_pc: Field,
    set_part_pc: Method,
    part_key: Field,
    set_part_off_list: Method,
    part_array_set: Method,
    part_array_get: Method,
    int_array_set: Method,
    array_length: Method,
    find_data: Method,
    prefab_path: Method,
    string_length: Method,
    string_char: Method,
}

impl PackCostumeMethods {
    fn resolve(api: Api) -> Option<Self> {
        let method = |ty, name, ret, params| api.method(ty, name, ret, params).ok();
        let datas_array = |field, setter| {
            Some((
                api.field(DATAS, field, PART_ARRAY)?,
                method(DATAS, setter, c"System.Void", 1)?,
            ))
        };
        Some(Self {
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
            request: method(
                CHARACTER_MANAGER,
                c"requestCostumeChange",
                c"System.Void",
                3,
            )?,
            catalog: api.field(COSTUME_MANAGER, c"Catalog", COSTUME_CATALOG)?,
            contains: method(COSTUME_CATALOG, c"ContainsKey", c"System.Boolean", 1)?,
            entry: method(COSTUME_CATALOG, c"get_Item", COSTUME_PRESET, 1)?,
            data_list: method(COSTUME_PRESET, c"get_DataList", PRESET_DATA, 0)?,
            register: method(
                PRESET_DATA,
                c"register(System.UInt32, chainsaw.CostumeManager.Preset.Datas)",
                c"System.Void",
                2,
            )?,
            unregister: method(PRESET_DATA, c"unregister(System.UInt32)", c"System.Void", 1)?,
            prefab_set_path: method(PREFAB, c"set_Path", c"System.Void", 1)?,
            pc_ctor: method(PREFAB_CONTROLLER, c".ctor(via.Prefab)", c"System.Void", 1)?,
            datas_has_enhanced: api.field(
                DATAS,
                c"<HasEnhanced>k__BackingField",
                c"System.Boolean",
            )?,
            datas_requires_strands: api.field(DATAS, c"RequiresStrands", c"System.Boolean")?,
            datas_arrays: [
                datas_array(c"<Prefabs>k__BackingField", c"set_Prefabs")?,
                datas_array(c"<Additionals>k__BackingField", c"set_Additionals")?,
                datas_array(c"<EnhancedPrefabs>k__BackingField", c"set_EnhancedPrefabs")?,
                datas_array(
                    c"<EnhancedAdditionals>k__BackingField",
                    c"set_EnhancedAdditionals",
                )?,
            ],
            part_pc: api.field(
                PART_DATA,
                c"<PrefabController>k__BackingField",
                PREFAB_CONTROLLER,
            )?,
            set_part_pc: method(PART_DATA, c"set_PrefabController", c"System.Void", 1)?,
            part_key: api.field(PART_DATA, c"<Key>k__BackingField", c"System.UInt32")?,
            set_part_off_list: method(PART_DATA, c"set_InitialPartsOffList", c"System.Void", 1)?,
            part_array_set: method(
                PART_ARRAY,
                c"Set(System.Int32, chainsaw.CostumeManager.Preset.Data)",
                c"System.Void",
                2,
            )?,
            part_array_get: method(PART_ARRAY, c"Get(System.Int32)", PART_DATA, 1)?,
            array_length: method(c"System.Array", c"get_Length", c"System.Int32", 0)?,
            find_data: method(PRESET_DATA, c"tryGetValue", c"System.Boolean", 2)?,
            prefab_path: method(PREFAB_CONTROLLER, c"get_ResourcePath", c"System.String", 0)?,
            string_length: method(c"System.String", c"get_Length", c"System.Int32", 0)?,
            string_char: method(
                c"System.String",
                c"get_Chars(System.Int32)",
                c"System.Char",
                1,
            )?,
            int_array_set: method(
                INT_ARRAY,
                c"Set(System.Int32, System.Int32)",
                c"System.Void",
                2,
            )?,
        })
    }

    fn costume_data_list(&self, api: Api, manager: Object, kind: u32) -> Option<Object> {
        let costume = api.object(self.costume, manager)?;
        let catalog = api.object_field(self.catalog, costume)?;
        if !api.boolean_with_i32(self.contains, catalog, kind as i32)? {
            return None;
        }
        let preset = api.object_with_i32(self.entry, catalog, kind as i32)?;
        api.object(self.data_list, preset)
    }

    fn build_part(&self, api: Api, part: &PartSpec, key: u32) -> Option<Object> {
        let pfb = api.create_instance(PREFAB)?;
        let path = api.create_managed_string(&CString::new(part.pfb.as_str()).ok()?)?;
        api.call_object(self.prefab_set_path, pfb, path)?;
        let pc = api.create_instance(PREFAB_CONTROLLER)?;
        api.call_object(self.pc_ctor, pc, pfb)?;
        let off_arr =
            api.create_managed_array(c"System.Int32", part.initial_parts_off.len() as u32)?;
        for (index, &part_idx) in part.initial_parts_off.iter().enumerate() {
            api.call_i32_i32(self.int_array_set, off_arr, index as i32, part_idx)?;
        }
        let object = api.create_instance(PART_DATA)?;
        api.call_object(self.set_part_pc, object, pc)?;
        api.set_i32_field(self.part_key, object, key as i32)?;
        api.call_object(self.set_part_off_list, object, off_arr)?;
        Some(object)
    }

    fn build_synthetic_datas(&self, api: Api, parts: &[PartSpec]) -> Option<Object> {
        let arr = api.create_managed_array(PART_DATA, parts.len() as u32)?;
        let empty_parts = api.create_managed_array(PART_DATA, 0)?;

        for (idx, part) in parts.iter().enumerate() {
            let key = part.key.unwrap_or((idx + 1) as u32);
            let part_obj = self.build_part(api, part, key)?;
            api.call_i32_object(self.part_array_set, arr, idx as i32, part_obj)?;
        }

        let datas = api.create_instance(DATAS)?;
        api.set_bool_field(self.datas_has_enhanced, datas, false)?;
        api.set_bool_field(
            self.datas_requires_strands,
            datas,
            parts.iter().any(|part| part.strands == Some(true)),
        )?;
        for ((_, setter), array) in
            self.datas_arrays
                .into_iter()
                .zip([arr, empty_parts, empty_parts, empty_parts])
        {
            api.call_object(setter, datas, array)?;
        }
        Some(datas)
    }

    fn read_preset(&self, api: Api, catalog: Object, preset: u32) -> Option<Object> {
        api.try_get_object_with_u32(self.find_data, catalog, preset)
    }

    fn patched_arrays(
        &self,
        api: Api,
        arrays: [Option<Object>; 2],
        patches: &[&ResolvedPatch],
        variant: &str,
    ) -> Result<[Option<Object>; 2], String> {
        const READ: &str = "Could not read the original outfit prefab data.";
        const WRITE: &str = "Could not construct the modified outfit prefab arrays.";
        enum Prefab<'a> {
            Original(Object),
            New(&'a PartSpec),
        }
        let prefab_path = |part| {
            let controller = api.object_field(self.part_pc, part)?;
            let path = api.object(self.prefab_path, controller)?;
            api.string_value(self.string_length, self.string_char, path)
        };
        let mut groups = [Vec::new(), Vec::new()];
        for (items, source) in groups.iter_mut().zip(arrays) {
            if let Some(source) = source {
                let len = api.integer(self.array_length, source).ok_or(READ)?;
                for index in 0..len {
                    let part = api
                        .object_with_i32(self.part_array_get, source, index)
                        .ok_or(READ)?;
                    let key = api.i32_field(self.part_key, part).ok_or(READ)? as u32;
                    items.push(Slot {
                        key,
                        pfb: prefab_path(part),
                        value: Prefab::Original(part),
                    });
                }
            }
        }
        let mut changed = [false; 2];
        for patch in patches {
            let matches = matching_slots(&groups, patch);
            match &patch.edit {
                ResolvedEdit::Add(model, _) if matches.is_empty() => {
                    groups[0].push(Slot::new(patch.key, model, Prefab::New(model)));
                    changed[0] = true;
                }
                ResolvedEdit::Add(..) => {
                    return Err(format!(
                        "Slot {} is occupied in the {variant} outfit.",
                        patch.key
                    ));
                }
                edit => {
                    let [(group, index)] = matches.as_slice() else {
                        return Err(format!(
                            "Slot {} matched {} parts in the {variant} outfit. Expected exactly one.",
                            patch.key,
                            matches.len()
                        ));
                    };
                    changed[*group] = true;
                    if let ResolvedEdit::Replace(model, _) = edit {
                        groups[*group][*index] = Slot::new(patch.key, model, Prefab::New(model));
                    } else {
                        groups[*group].remove(*index);
                    }
                }
            }
        }
        let mut output = [None, None];
        for (group, items) in groups.into_iter().enumerate() {
            if !changed[group] {
                continue;
            }
            let array = api
                .create_managed_array(PART_DATA, items.len() as u32)
                .ok_or(WRITE)?;
            for (index, item) in items.into_iter().enumerate() {
                let part = match item.value {
                    Prefab::Original(object) => object,
                    Prefab::New(model) => self.build_part(api, model, item.key).ok_or(WRITE)?,
                };
                api.call_i32_object(self.part_array_set, array, index as i32, part)
                    .ok_or(WRITE)?;
            }
            output[group] = Some(array);
        }
        Ok(output)
    }

    fn patched_datas(
        &self,
        api: Api,
        source: Object,
        patches: &[&ResolvedPatch],
        synthetic_strands: Option<bool>,
    ) -> Result<Object, String> {
        const READ: &str = "Could not read the original outfit preset.";
        const WRITE: &str = "Could not construct the modified outfit preset.";
        let destination = api.create_instance(DATAS).ok_or(WRITE)?;
        let has_enhanced = api
            .bool_field(self.datas_has_enhanced, source)
            .ok_or(READ)?;
        let strands = api
            .bool_field(self.datas_requires_strands, source)
            .ok_or(READ)?;
        let strands = synthetic_strands.unwrap_or_else(|| patched_native_strands(strands, patches));
        api.set_bool_field(self.datas_has_enhanced, destination, has_enhanced)
            .ok_or(WRITE)?;
        api.set_bool_field(self.datas_requires_strands, destination, strands)
            .ok_or(WRITE)?;
        let [prefabs, additionals, enhanced_prefabs, enhanced_additionals] = self.datas_arrays;
        for (enabled, variant, fields) in [
            (true, "standard", [prefabs, additionals]),
            (
                has_enhanced,
                "enhanced",
                [enhanced_prefabs, enhanced_additionals],
            ),
        ] {
            let arrays = fields.map(|(field, _)| api.object_field(field, source));
            let modified = if enabled {
                self.patched_arrays(api, arrays, patches, variant)?
            } else {
                [None, None]
            };
            for (((_, setter), original), modified) in fields.into_iter().zip(arrays).zip(&modified)
            {
                if let Some(array) = modified.or(original) {
                    api.call_object(setter, destination, array).ok_or(WRITE)?;
                }
            }
        }
        Ok(destination)
    }
}

#[derive(Clone, Default)]
struct Loadout {
    order: Vec<PackUse>,
    selections: BTreeMap<PackUse, PackSelection>,
    custom: BTreeMap<OutfitTarget, Vec<PartRef>>,
    component_patches: BTreeMap<PackUse, ComponentPatch>,
    variants: BTreeMap<PackUse, String>,
    unsafe_targets: BTreeSet<OutfitTarget>,
    presentations: BTreeMap<PackUse, (Presentation, Vec<PresentationItem>)>,
}

impl Loadout {
    fn enable(&mut self, pack: PackUse) {
        if let Some(target) = pack.target {
            self.remove_outfit(target);
        } else {
            self.order.retain(|active| active != &pack);
        }
        self.order.push(pack);
    }

    fn remove_outfit(&mut self, target: OutfitTarget) {
        self.order.retain(|active| active.target != Some(target));
        self.custom.remove(&target);
        self.component_patches
            .retain(|pick, _| pick.target != Some(target));
        self.variants.retain(|pick, _| pick.target != Some(target));
        self.unsafe_targets.remove(&target);
        self.presentations
            .retain(|pick, _| pick.target != Some(target));
    }
}

#[derive(Clone)]
enum OutfitPlan {
    Synthetic(Vec<PartSpec>),
    Vanilla(Option<u32>),
}

#[derive(Clone)]
struct ResolvedUse {
    pack: PackUse,
    outfit: Option<OutfitPlan>,
    patches: Vec<ResolvedPatch>,
    references: Vec<PartRef>,
    files: HashMap<String, PathBuf>,
    contributing_packs: BTreeSet<String>,
    // Keep the original ZIP sources available for rollback and unrelated edits after a rescan.
    _archives: Vec<Arc<ArchiveSnapshot>>,
}

#[derive(Clone)]
struct ResolvedPatch {
    edit: ResolvedEdit,
    key: u32,
    character_kinds: Vec<u32>,
    match_pfb: Option<String>,
}

#[derive(Clone)]
enum ResolvedEdit {
    Add(PartSpec, PartRef),
    Hide,
    Replace(PartSpec, PartRef),
}

impl ResolvedPatch {
    fn overlaps(&self, other: &Self) -> bool {
        self.key == other.key
            && match (&self.match_pfb, &other.match_pfb) {
                (Some(a), Some(b)) => {
                    a.eq_ignore_ascii_case(b)
                        || self
                            .model()
                            .is_some_and(|model| model.pfb.eq_ignore_ascii_case(b))
                }
                _ => true,
            }
    }

    fn model(&self) -> Option<&PartSpec> {
        match &self.edit {
            ResolvedEdit::Add(model, _) | ResolvedEdit::Replace(model, _) => Some(model),
            ResolvedEdit::Hide => None,
        }
    }
}

fn patched_native_strands(original: bool, patches: &[&ResolvedPatch]) -> bool {
    let mut native_hair = original;
    let mut requires_strands = false;
    for (index, patch) in patches.iter().enumerate() {
        if patches[index + 1..]
            .iter()
            .any(|later| patch.overlaps(later))
        {
            continue;
        }
        let strands = patch.model().and_then(|part| part.strands);
        if patch.key == HAIR_SLOT_KEY || strands == Some(false) {
            native_hair = false;
        }
        requires_strands |= strands == Some(true);
    }
    native_hair || requires_strands
}

struct Slot<T> {
    key: u32,
    pfb: Option<String>,
    value: T,
}

impl<T> Slot<T> {
    fn new(key: u32, model: &PartSpec, value: T) -> Self {
        Self {
            key,
            pfb: Some(model.pfb.clone()),
            value,
        }
    }
}

fn matching_slots<T>(groups: &[Vec<Slot<T>>; 2], patch: &ResolvedPatch) -> Vec<(usize, usize)> {
    groups
        .iter()
        .enumerate()
        .flat_map(|(group, slots)| {
            slots.iter().enumerate().filter_map(move |(index, slot)| {
                (slot.key == patch.key
                    && patch.match_pfb.as_ref().is_none_or(|expected| {
                        slot.pfb
                            .as_ref()
                            .is_some_and(|path| path.eq_ignore_ascii_case(expected))
                    }))
                .then_some((group, index))
            })
        })
        .collect()
}

fn choose_branch<'a>(
    branches: &'a [PatchVariant],
    picked: Option<&str>,
    character: u32,
    appearance: u32,
) -> Result<&'a PatchVariant, String> {
    let compatible = |branch: &&PatchVariant| {
        branch.matcher.character_kinds.is_empty()
            || branch.matcher.character_kinds.contains(&character)
    };
    if let Some(id) = picked {
        return branches
            .iter()
            .filter(compatible)
            .find(|branch| branch.id == id)
            .ok_or_else(|| format!("Variant {id:?} is unavailable for character {character}."));
    }
    let matches: Vec<_> = branches
        .iter()
        .filter(compatible)
        .filter(|branch| {
            branch.matcher.appearance_kinds.is_empty()
                || branch.matcher.appearance_kinds.contains(&appearance)
        })
        .collect();
    match matches.as_slice() {
        [branch] => Ok(branch),
        [] => {
            Err("No patch variant matches this outfit. Select a variant if available.".to_owned())
        }
        _ => Err("Several variants match this outfit. Select the variant to apply.".to_owned()),
    }
}

fn resolve_patch_edits(
    manifest: &PackManifest,
    branch: &PatchVariant,
    plan: &ResolvedPackPlan,
) -> Result<Vec<ResolvedPatch>, String> {
    let model = |raw: &str| {
        let reference = manifest
            .part_reference(raw)
            .ok_or("Missing outfit part catalog.")?;
        let model = plan
            .references
            .iter()
            .zip(&plan.parts)
            .find(|(part, _)| **part == reference)
            .map(|(_, model)| model.clone())
            .ok_or_else(|| format!("Missing patch part {raw:?}."))?;
        Ok::<_, String>((model, reference))
    };
    branch
        .edits
        .iter()
        .map(|edit| {
            let (key, match_pfb, edit) = match edit {
                PatchEdit::Add { part } => {
                    let (model, reference) = model(part)?;
                    let key = model
                        .key
                        .ok_or("Added outfit part has no native slot key.")?;
                    (key, None, ResolvedEdit::Add(model, reference))
                }
                PatchEdit::Hide { slot } => (slot.key, slot.pfb.clone(), ResolvedEdit::Hide),
                PatchEdit::Replace { slot, part } => {
                    let (model, reference) = model(part)?;
                    (
                        slot.key,
                        slot.pfb.clone(),
                        ResolvedEdit::Replace(model, reference),
                    )
                }
            };
            Ok(ResolvedPatch {
                key,
                match_pfb,
                edit,
                character_kinds: branch.matcher.character_kinds.clone(),
            })
        })
        .collect()
}

#[derive(Clone, Default)]
struct ActivationPlan {
    uses: Vec<ResolvedUse>,
    files: HashMap<String, PathBuf>,
}

impl ActivationPlan {
    fn from_uses(uses: Vec<ResolvedUse>) -> Result<Self, String> {
        let mut sources: HashMap<&str, (&Path, &PackUse)> = HashMap::new();
        for (index, entry) in uses.iter().enumerate() {
            let later = &uses[index + 1..];
            if !entry.patches.is_empty()
                && entry.patches.iter().all(|previous| {
                    later
                        .iter()
                        .filter(|candidate| candidate.pack.target == entry.pack.target)
                        .flat_map(|candidate| &candidate.patches)
                        .any(|patch| previous.overlaps(patch))
                })
            {
                continue;
            }
            let conflict = entry
                .files
                .iter()
                .filter_map(|(path, source)| {
                    let (current, owner) = sources.get(path.as_str())?;
                    (*current != source && !same_source(current, source)).then_some((path, *owner))
                })
                .min_by_key(|(path, _)| *path);
            if let Some((path, owner)) = conflict {
                let name = |pick: &PackUse| {
                    pick.target.map_or_else(
                        || pick.id.clone(),
                        |target| format!("{} ({})", pick.id, target.name()),
                    )
                };
                return Err(format!(
                    "Resource conflict at {path}: {} and {} need different files.",
                    name(owner),
                    name(&entry.pack)
                ));
            }
            sources.extend(
                entry
                    .files
                    .iter()
                    .map(|(path, file)| (path.as_str(), (file.as_path(), &entry.pack))),
            );
        }
        let files = sources
            .into_iter()
            .map(|(path, (file, _))| (path.to_owned(), file.to_path_buf()))
            .collect();
        Ok(Self { uses, files })
    }

    fn outfit(&self, target: OutfitTarget) -> Option<&ResolvedUse> {
        self.uses
            .iter()
            .find(|entry| entry.pack.target == Some(target) && entry.outfit.is_some())
    }

    fn has_outfit(&self, target: OutfitTarget) -> bool {
        self.uses
            .iter()
            .any(|entry| entry.pack.target == Some(target))
    }

    fn patches(&self, target: OutfitTarget) -> Vec<&ResolvedPatch> {
        self.uses
            .iter()
            .filter(|entry| entry.pack.target == Some(target))
            .flat_map(|entry| &entry.patches)
            .collect()
    }

    fn can_undo(&self, pick: &PackUse) -> bool {
        let Some(index) = self
            .uses
            .iter()
            .position(|entry| &entry.pack == pick && !entry.patches.is_empty())
        else {
            return false;
        };
        !self.uses[index + 1..]
            .iter()
            .filter(|entry| entry.pack.target == pick.target)
            .flat_map(|entry| &entry.patches)
            .any(|next| {
                self.uses[index]
                    .patches
                    .iter()
                    .any(|patch| patch.overlaps(next))
            })
    }

    fn current_parts(&self, target: OutfitTarget) -> Vec<CurrentPart> {
        let base = self
            .outfit(target)
            .and_then(|entry| match entry.outfit.as_ref()? {
                OutfitPlan::Synthetic(models) => Some((&entry.references, models.as_slice())),
                OutfitPlan::Vanilla(_) => None,
            });
        let base = base.map_or_else(Vec::new, |(references, models)| {
            references
                .iter()
                .zip(models)
                .enumerate()
                .map(|(index, (source, model))| {
                    Slot::new(
                        model.key.unwrap_or((index + 1) as u32),
                        model,
                        CurrentPart {
                            source: source.clone(),
                            model: model.clone(),
                            slot_key: model.key.unwrap_or((index + 1) as u32),
                            replacement: None,
                        },
                    )
                })
                .collect()
        });
        let mut groups = [base, Vec::new()];
        for entry in self
            .uses
            .iter()
            .filter(|entry| entry.pack.target == Some(target))
        {
            for patch in &entry.patches {
                let found = matching_slots(&groups, patch);
                if let ResolvedEdit::Hide = patch.edit {
                    if let [(group, index)] = found.as_slice() {
                        groups[*group].remove(*index);
                    }
                    continue;
                }
                let (ResolvedEdit::Add(model, source) | ResolvedEdit::Replace(model, source)) =
                    &patch.edit
                else {
                    unreachable!()
                };
                let slot = Slot::new(
                    patch.key,
                    model,
                    CurrentPart {
                        source: source.clone(),
                        model: model.clone(),
                        slot_key: patch.key,
                        replacement: Some(entry.pack.clone()),
                    },
                );
                if let [(group, index)] = found.as_slice() {
                    groups[*group][*index] = slot;
                } else {
                    groups[0].push(slot);
                }
            }
        }
        groups
            .into_iter()
            .flatten()
            .map(|slot| slot.value)
            .collect()
    }

    fn without_outfit(&self, target: OutfitTarget) -> Result<Self, String> {
        Self::from_uses(
            self.uses
                .iter()
                .filter(|entry| entry.pack.target != Some(target))
                .cloned()
                .collect(),
        )
    }

    fn changes_files_for(&self, previous: &Self, target: OutfitTarget) -> bool {
        previous
            .uses
            .iter()
            .filter(|entry| entry.pack.target == Some(target))
            .any(|entry| {
                entry.files.keys().any(|path| {
                    match (previous.files.get(path), self.files.get(path)) {
                        (Some(a), Some(b)) => a != b && !same_source(a, b),
                        (a, b) => a != b,
                    }
                })
            })
    }
}

fn same_source(first: &Path, second: &Path) -> bool {
    first
        .canonicalize()
        .ok()
        .zip(second.canonicalize().ok())
        .is_some_and(|(first, second)| first == second)
}

struct Registration {
    preset: u32,
    catalog: RetainedObject,
}

struct WornOutfit {
    actor: RetainedObject,
    original_preset: u32,
    missing_since: Option<Instant>,
}

struct Transition {
    loadout: Loadout,
    plan: ActivationPlan,
    target: OutfitTarget,
    actor: RetainedObject,
    original_preset: u32,
    fallback_preset: u32,
    failure: Option<String>,
}

enum SwapPhase {
    Idle,
    Preparing {
        transition: Transition,
        started: Instant,
    },
    ClearingCache {
        transition: Transition,
        started: Instant,
        cleared_at: Option<Instant>,
    },
    Applying {
        transition: Transition,
        preset: u32,
        started: Instant,
    },
}

impl SwapPhase {
    fn pending(&self) -> Option<(&Transition, Instant)> {
        match self {
            Self::Idle => None,
            Self::Preparing {
                transition,
                started,
            }
            | Self::ClearingCache {
                transition,
                started,
                ..
            }
            | Self::Applying {
                transition,
                started,
                ..
            } => Some((transition, *started)),
        }
    }
}

struct LibraryScan {
    packs: Vec<LoadedPack>,
    errors: Vec<String>,
    unavailable: BTreeMap<String, String>,
    scope_issues: BTreeMap<String, ScopeIssues>,
}

impl LibraryScan {
    fn run(dir: &Path, previous: &[LoadedPack]) -> Self {
        let (packs, errors) = scan_pack_library(dir, previous);
        let mut resolver = Resolver::new(&packs);
        let unavailable = packs
            .iter()
            .filter_map(|pack| {
                resolver
                    .validate_references(pack)
                    .err()
                    .map(|error| (pack.manifest.id.clone(), error))
            })
            .collect();
        let scope_issues = packs
            .iter()
            .filter_map(|pack| {
                let issues = pack.scope_issues(&mut resolver);
                issues.messages().next()?;
                Some((pack.manifest.id.clone(), issues))
            })
            .collect();
        Self {
            packs,
            errors,
            unavailable,
            scope_issues,
        }
    }
}

struct PackWorker<T>(Option<JoinHandle<T>>);

impl<T> Default for PackWorker<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T> PackWorker<T> {
    fn running(&self) -> bool {
        self.0.as_ref().is_some_and(|worker| !worker.is_finished())
    }

    fn poll(&mut self) -> Option<thread::Result<T>> {
        if self.running() {
            return None;
        }
        self.0.take().map(JoinHandle::join)
    }
}

impl<T> Drop for PackWorker<T> {
    fn drop(&mut self) {
        // The worker executes code from this DLL, so it cannot outlive the core.
        if let Some(thread) = self.0.take() {
            let _ = thread.join();
        }
    }
}

pub struct PackRuntime {
    methods: OnceLock<Option<PackCostumeMethods>>,
    library_dir: String,
    scan_requested: bool,
    scan_worker: PackWorker<LibraryScan>,
    validation_worker: PackWorker<Result<String, String>>,
    validation: Option<PackValidation>,
    packs: Arc<[LoadedPack]>,
    manifests: Arc<[PackManifest]>,
    scan_errors: Arc<[String]>,
    unavailable_packs: Arc<BTreeMap<String, String>>,
    scope_issues: Arc<BTreeMap<String, ScopeIssues>>,
    preset_path: Option<PathBuf>,
    user_presets: Arc<UserPresets>,
    custom_outfit_path: Option<PathBuf>,
    custom_outfits: Arc<CustomOutfits>,
    preset_notice: Option<String>,
    active: Loadout,
    applied: ActivationPlan,
    actors: OutfitActors,
    worn: BTreeMap<OutfitTarget, WornOutfit>,
    registrations: BTreeMap<OutfitTarget, Registration>,
    next_synthetic: BTreeMap<OutfitTarget, usize>,
    phase: SwapPhase,
    status: Option<String>,
    pending_unsafe: Option<PendingUnsafe>,
    applied_presentation: PresentationState,
}

struct PendingUnsafe {
    loadout: Loadout,
    plan: ActivationPlan,
    target: OutfitTarget,
    actor: RetainedObject,
    notice: String,
}

impl Default for PackRuntime {
    fn default() -> Self {
        Self {
            methods: OnceLock::new(),
            library_dir: String::new(),
            scan_requested: false,
            scan_worker: PackWorker::default(),
            validation_worker: PackWorker::default(),
            validation: None,
            packs: Arc::default(),
            manifests: Arc::default(),
            scan_errors: Arc::default(),
            unavailable_packs: Arc::default(),
            scope_issues: Arc::default(),
            preset_path: None,
            user_presets: Arc::default(),
            custom_outfit_path: None,
            custom_outfits: Arc::default(),
            preset_notice: None,
            active: Loadout::default(),
            applied: ActivationPlan::default(),
            actors: OutfitActors::default(),
            worn: BTreeMap::new(),
            registrations: BTreeMap::new(),
            next_synthetic: BTreeMap::new(),
            phase: SwapPhase::Idle,
            status: None,
            pending_unsafe: None,
            applied_presentation: PresentationState::default(),
        }
    }
}

impl PackRuntime {
    pub(crate) fn sync_presentation(
        &mut self,
        settings: &mut crate::config::CheatSettings,
        partner_view: Option<crate::game::PartnerMotionBankView>,
    ) -> Option<crate::game::PartnerMotionBankRequest> {
        let effective = |target| {
            let mut result = Presentation::default();
            for pick in self
                .active
                .order
                .iter()
                .filter(|pick| pick.target == Some(target))
            {
                if let Some((presentation, _)) = self.active.presentations.get(pick) {
                    result.extend(*presentation);
                }
            }
            result
        };
        let player = effective(OutfitTarget::Player);
        let partner = effective(OutfitTarget::Partner);
        let partner_view = partner_view.filter(|view| !self.changing_outfit_for(view.actor));
        self.applied_presentation
            .sync(settings, player, partner, partner_view)
    }

    pub fn set_data_dir(&mut self, data_dir: Option<&Path>) {
        self.preset_path = data_dir.map(|dir| dir.join(user_presets::FILE_NAME));
        self.custom_outfit_path = data_dir.map(|dir| dir.join(CUSTOM_OUTFITS_FILE));
        self.refresh_user_presets();
    }

    fn refresh_user_presets(&mut self) {
        if let Some(path) = &self.preset_path {
            match user_presets::load(path) {
                Ok(presets) => self.user_presets = Arc::new(presets),
                Err(error) => self.preset_notice = Some(error),
            }
        }
        if let Some(path) = &self.custom_outfit_path {
            match user_presets::load_json(path, CUSTOM_OUTFITS_FILE) {
                Ok(outfits) => self.custom_outfits = Arc::new(outfits),
                Err(error) => self.preset_notice = Some(error),
            }
        }
    }

    pub fn set_library_dir(&mut self, dir: &str) {
        let trimmed = dir.trim();
        if self.library_dir != trimmed {
            self.library_dir = trimmed.to_owned();
            self.scan_requested = true;
            self.packs = Arc::default();
            self.manifests = Arc::default();
            self.scan_errors = Arc::default();
            self.unavailable_packs = Arc::default();
            self.scope_issues = Arc::default();
        }
    }

    fn poll_scan(&mut self) {
        if let Some(result) = self.scan_worker.poll()
            && !self.scan_requested
        {
            match result {
                Ok(scan) => self.apply_scan(scan),
                Err(_) => self.status = Some("Pack library scan stopped unexpectedly.".to_owned()),
            }
        }
        if self.scan_worker.0.is_some() || !std::mem::take(&mut self.scan_requested) {
            return;
        }
        self.refresh_user_presets();
        if self.library_dir.is_empty() {
            self.apply_scan(LibraryScan {
                packs: Vec::new(),
                errors: Vec::new(),
                unavailable: BTreeMap::new(),
                scope_issues: BTreeMap::new(),
            });
            return;
        }
        let dir = PathBuf::from(&self.library_dir);
        let previous = self.packs.clone();
        match thread::Builder::new()
            .name("pack-library-scan".to_owned())
            .spawn(move || LibraryScan::run(&dir, &previous))
        {
            Ok(thread) => self.scan_worker.0 = Some(thread),
            Err(error) => self.status = Some(format!("Could not start pack library scan: {error}")),
        }
    }

    fn validate_pack(&mut self, path: PathBuf) {
        if self.validation_worker.0.is_some() {
            return;
        }
        let library = self.packs.clone();
        match thread::Builder::new()
            .name("pack-validation".to_owned())
            .spawn(move || {
                validate_source(&path, &library)
                    .map(|pack| format!("{pack} · {}", path.display()))
                    .map_err(|error| format!("{}: {error}", path.display()))
            }) {
            Ok(worker) => {
                self.validation_worker.0 = Some(worker);
                self.validation = Some(PackValidation::Checking);
            }
            Err(error) => self.validation = Some(PackValidation::Finished(Err(error.to_string()))),
        }
    }

    fn apply_scan(&mut self, scan: LibraryScan) {
        self.pending_unsafe = None;
        let LibraryScan {
            packs,
            errors,
            unavailable,
            scope_issues,
        } = scan;
        let pack_count = packs
            .iter()
            .filter(|pack| pack.manifest.source_id.is_none())
            .count();
        let issues = errors.len() + unavailable.len();
        self.status = Some(if issues == 0 {
            format!("Found {pack_count} pack(s)")
        } else {
            format!("Found {pack_count} pack(s), {issues} unavailable packs or entries")
        });
        self.manifests = packs.iter().map(|pack| pack.manifest.clone()).collect();
        self.packs = packs.into();
        self.scan_errors = errors.into();
        self.unavailable_packs = Arc::new(unavailable);
        self.scope_issues = Arc::new(scope_issues);
    }

    pub fn owns_actor(&self, actor: Option<usize>) -> bool {
        let Some(actor) = actor else { return false };
        self.worn
            .values()
            .any(|worn| worn.actor.get().addr() == actor)
            || self.changing_outfit_for(actor)
    }

    pub fn changing_outfit_for(&self, actor: usize) -> bool {
        self.phase
            .pending()
            .is_some_and(|(pending, _)| pending.actor.get().addr() == actor)
    }

    pub fn update(
        &mut self,
        api: Api,
        action: Option<PackAction>,
        actors: OutfitActors,
        now: Instant,
        suspend_motion_bank: impl FnOnce(
            Object,
        ) -> Result<
            Option<crate::config::MotionBankPreset>,
            &'static str,
        >,
    ) -> PackView {
        self.actors = actors;
        if api.game_thread_ready() {
            self.tick_swap(api, now, suspend_motion_bank);
            self.prune_missing(api, now);
        }
        if let Some(action) = action
            && matches!(self.phase, SwapPhase::Idle)
        {
            self.handle_action(api, action, now);
        }
        self.poll_scan();
        if let Some(result) = self.validation_worker.poll() {
            self.validation =
                Some(PackValidation::Finished(result.unwrap_or_else(|_| {
                    Err("Pack validation stopped unexpectedly.".to_owned())
                })));
        }
        self.view()
    }

    pub fn restore_for_reload(
        &mut self,
        api: Api,
        actors: OutfitActors,
        suspend_motion_bank: impl FnOnce(
            Object,
        ) -> Result<
            Option<crate::config::MotionBankPreset>,
            &'static str,
        >,
    ) -> bool {
        if self.scan_worker.running() || self.validation_worker.running() {
            return false;
        }
        self.actors = actors;
        let now = Instant::now();
        if api.game_thread_ready() {
            self.tick_swap(api, now, suspend_motion_bank);
            self.prune_missing(api, now);
        }
        if !matches!(self.phase, SwapPhase::Idle) {
            return false;
        }
        if let Some((&target, wearer)) = self.worn.first_key_value() {
            if api.game_thread_ready()
                && self.actors.contains(wearer.actor.get())
                && let Err(err) = self.remove_outfit(api, target, now)
            {
                self.status = Some(format!("Outfit cleanup failed: {err}"));
            }
            return false;
        }
        if let Err(err) = vfs::set_mappings(&HashMap::new()) {
            self.status = Some(format!("Pack cleanup failed: {err}"));
            return false;
        }
        self.active = Loadout::default();
        self.applied = ActivationPlan::default();
        true
    }

    fn handle_action(&mut self, api: Api, action: PackAction, now: Instant) {
        self.preset_notice = None;
        if !matches!(action, PackAction::ConfirmUnsafe(_)) {
            self.pending_unsafe = None;
        }
        let result = match action {
            PackAction::SetLibraryDir(dir) => {
                self.set_library_dir(&dir);
                self.scan_requested = true;
                Ok(())
            }
            PackAction::Rescan => {
                self.scan_requested = true;
                Ok(())
            }
            PackAction::ValidateSource(path) => {
                self.validate_pack(path);
                Ok(())
            }
            PackAction::UnequipOutfit(target) => self.remove_outfit(api, target, now),
            PackAction::ConfirmUnsafe(confirm) => self.confirm_unsafe(api, confirm, now),
            PackAction::SaveCustom {
                name,
                parts,
                replace,
            } => {
                let result = resolve_custom(&self.packs, &parts)
                    .and_then(|_| self.save_custom(&name, SavedOutfit::Parts(parts), replace));
                self.preset_notice = Some(match result {
                    Ok(notice) => notice,
                    Err(error) => format!("Could not save combination: {error}"),
                });
                Ok(())
            }
            PackAction::SaveCurrentOutfit {
                target,
                name,
                replace,
            } => {
                self.preset_notice = Some(
                    match self
                        .current_outfit(target)
                        .and_then(|outfit| self.save_custom(&name, outfit, replace))
                    {
                        Ok(notice) => notice,
                        Err(error) => format!("Could not save outfit: {error}"),
                    },
                );
                Ok(())
            }
            PackAction::EquipSavedOutfit { target, name } => {
                self.equip_saved(api, target, &name, now)
            }
            PackAction::DeleteSavedOutfit(name) => {
                self.preset_notice = Some(match self.delete_saved_outfit(&name) {
                    Ok(notice) => notice,
                    Err(error) => format!("Could not delete saved outfit: {error}"),
                });
                Ok(())
            }
            PackAction::ExportSavedOutfit { name, path } => {
                self.preset_notice = Some(match self.custom_outfits.get(&name) {
                    None => format!("Saved outfit {name:?} is unavailable."),
                    Some(saved) => match super::share::save(&path, &name, saved, &self.packs) {
                        Ok(()) => format!("Exported outfit to {}.", path.display()),
                        Err(error) => error,
                    },
                });
                Ok(())
            }
            PackAction::ImportOutfit(path) => {
                self.preset_notice = Some(
                    match super::share::load(&path).and_then(|(name, saved)| {
                        let diagnostics = super::share::diagnostics(&saved, &self.packs);
                        let notice = self.save_custom(&name, saved, false)?;
                        Ok(if diagnostics.is_empty() {
                            notice
                        } else {
                            format!("{notice}\n{}", diagnostics.join("\n"))
                        })
                    }) {
                        Ok(notice) => notice,
                        Err(error) => format!("Could not import outfit: {error}"),
                    },
                );
                Ok(())
            }
            PackAction::EditUserPreset { pack, edit } => {
                self.preset_notice = Some(match self.edit_user_preset(&pack, edit) {
                    Ok(notice) => notice,
                    Err(error) => format!("Preset update failed: {error}"),
                });
                Ok(())
            }
            action => self.stage_action(api, action, now),
        };
        if let Err(err) = result {
            self.status = Some(format!("Activation failed: {err}"));
        }
    }

    fn edit_user_preset(&mut self, pick: &PackUse, edit: PresetEdit) -> Result<String, String> {
        let path = self
            .preset_path
            .as_deref()
            .ok_or("Trainer data directory unavailable.")?;
        let manifest = &self.pack(&pick.id)?.manifest;
        if !self.active.order.contains(pick) {
            return Err(format!("Pack {:?} is inactive for this target.", pick.id));
        }
        let (presets, notice) = user_presets::edit(path, &pick.id, edit, || {
            self.active.selections.get(pick).map_or_else(
                || PackSelection::from_defaults(manifest),
                |selection| user_presets::resolve(selection, manifest).0,
            )
        })?;
        self.user_presets = Arc::new(presets);
        Ok(notice)
    }

    fn save_custom(
        &mut self,
        name: &str,
        outfit: SavedOutfit,
        replace: bool,
    ) -> Result<String, String> {
        let name = user_presets::checked_name(name)?;
        self.edit_saved_outfits(|saved| {
            if saved.contains_key(name) != replace {
                return Err(if replace {
                    format!("Combination {name:?} is unavailable.")
                } else {
                    format!("Combination {name:?} already exists. Use Replace saved.")
                });
            }
            saved.insert(name.to_owned(), outfit);
            Ok(format!("Saved combination {name:?}."))
        })
    }

    fn delete_saved_outfit(&mut self, name: &str) -> Result<String, String> {
        self.edit_saved_outfits(|saved| {
            saved
                .remove(name)
                .ok_or_else(|| format!("Saved outfit {name:?} is unavailable."))?;
            Ok(format!("Deleted saved outfit {name:?}."))
        })
    }

    fn edit_saved_outfits(
        &mut self,
        edit: impl FnOnce(&mut CustomOutfits) -> Result<String, String>,
    ) -> Result<String, String> {
        let path = self
            .custom_outfit_path
            .as_deref()
            .ok_or("Trainer data directory unavailable.")?;
        let mut saved: CustomOutfits = user_presets::load_json(path, CUSTOM_OUTFITS_FILE)?;
        let notice = edit(&mut saved)?;
        user_presets::save_json(path, &saved, CUSTOM_OUTFITS_FILE)
            .map_err(|err| err.to_string())?;
        self.custom_outfits = Arc::new(saved);
        Ok(notice)
    }

    fn current_outfit(&self, target: OutfitTarget) -> Result<SavedOutfit, String> {
        if !self.applied.has_outfit(target) {
            return Err("Equip an outfit or apply a part first.".to_owned());
        }
        let save_pack = |pick: &PackUse| -> Result<SavedPack, String> {
            let manifest = &self.pack(&pick.id)?.manifest;
            let selection = self
                .active
                .selections
                .get(pick)
                .cloned()
                .unwrap_or_else(|| PackSelection::from_defaults(manifest));
            Ok(SavedPack {
                id: pick.id.clone(),
                selection,
                variant: self.active.variants.get(pick).cloned(),
                presentation: self
                    .active
                    .presentations
                    .get(pick)
                    .map(|(_, items)| items.clone())
                    .unwrap_or_default(),
            })
        };
        let base = match self.applied.outfit(target) {
            Some(entry) if entry.pack.id == CUSTOM_OUTFIT_ID => {
                Some(SavedOutfitBase::Parts(entry.references.clone()))
            }
            Some(entry) => Some(SavedOutfitBase::Pack(save_pack(&entry.pack)?)),
            None => None,
        };
        let replacements = self
            .applied
            .uses
            .iter()
            .filter(|entry| entry.pack.target == Some(target) && !entry.patches.is_empty())
            .map(
                |entry| match self.active.component_patches.get(&entry.pack) {
                    Some(part) => Ok(SavedReplacement::Part(part.clone())),
                    None => save_pack(&entry.pack).map(SavedReplacement::Pack),
                },
            )
            .collect::<Result<Vec<_>, _>>()?;
        Ok(SavedOutfit::Current(SavedCurrentOutfit {
            base,
            replacements,
            requires_confirmation: self.active.unsafe_targets.contains(&target),
            versions: BTreeMap::new(),
            presentation: self
                .active
                .presentations
                .iter()
                .filter(|(pick, _)| pick.target == Some(target))
                .flat_map(|(_, (_, items))| items.iter().copied())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
        }))
    }

    fn equip_saved(
        &mut self,
        api: Api,
        target: OutfitTarget,
        name: &str,
        now: Instant,
    ) -> Result<(), String> {
        self.check_wearer(target)?;
        let saved = self
            .custom_outfits
            .get(name)
            .ok_or_else(|| format!("Saved outfit {name:?} is unavailable."))?;
        let problems = super::share::diagnostics(saved, &self.packs);
        if !problems.is_empty() {
            return Err(problems.join("\n"));
        }
        let (loadout, plan) = self.prepare_saved(target, saved)?;
        let requires_confirmation = matches!(
            saved,
            SavedOutfit::Current(outfit) if outfit.requires_confirmation
        );
        self.activate_checked(api, loadout, plan, Some(target), now, requires_confirmation)
    }

    fn prepare_saved(
        &self,
        target: OutfitTarget,
        saved: &SavedOutfit,
    ) -> Result<(Loadout, ActivationPlan), String> {
        let mut loadout = self.active.clone();
        loadout.remove_outfit(target);
        let add_parts = |loadout: &mut Loadout, parts: &[PartRef]| {
            loadout.order.push(PackUse {
                id: CUSTOM_OUTFIT_ID.to_owned(),
                target: Some(target),
            });
            loadout.custom.insert(target, parts.to_vec());
        };
        let add_pack = |loadout: &mut Loadout,
                        saved: &SavedPack,
                        patch: bool|
         -> Result<(), String> {
            let manifest = &super::share::resolve_entry(saved, &self.packs)
                .ok_or_else(|| format!("Saved outfit entry {:?} is unavailable.", saved.id))?
                .manifest;
            if !manifest.supports_outfit_target(target)
                || manifest.outfit.as_ref().is_some_and(OutfitSpec::is_patch) != patch
            {
                return Err(format!(
                    "Pack {:?} no longer supports this saved use.",
                    saved.id
                ));
            }
            let pick = PackUse {
                id: manifest.id.clone(),
                target: Some(target),
            };
            let (selection, missing) = user_presets::resolve(&saved.selection, manifest);
            if !missing.is_empty() {
                return Err(format!(
                    "Pack {:?} no longer provides saved options: {}",
                    saved.id,
                    missing.join(", ")
                ));
            }
            loadout.selections.insert(pick.clone(), selection);
            if let Some(variant) = &saved.variant {
                loadout.variants.insert(pick.clone(), variant.clone());
            }
            if !saved.presentation.is_empty() {
                let presentation =
                    Presentation::read(manifest.recommended.as_ref(), &saved.presentation, target)?;
                loadout
                    .presentations
                    .insert(pick.clone(), (presentation, saved.presentation.clone()));
            }
            loadout.order.push(pick);
            Ok(())
        };
        match saved {
            SavedOutfit::Parts(parts) => add_parts(&mut loadout, parts),
            SavedOutfit::Current(saved) => {
                match &saved.base {
                    Some(SavedOutfitBase::Parts(parts)) => add_parts(&mut loadout, parts),
                    Some(SavedOutfitBase::Pack(pack)) => add_pack(&mut loadout, pack, false)?,
                    None => {}
                }
                for replacement in &saved.replacements {
                    match replacement {
                        SavedReplacement::Pack(pack) => add_pack(&mut loadout, pack, true)?,
                        SavedReplacement::Part(part) => {
                            let pick = part.pick(target);
                            loadout.component_patches.insert(pick.clone(), part.clone());
                            loadout.order.push(pick);
                        }
                    }
                }
            }
        }
        let edited: Vec<_> = loadout
            .order
            .iter()
            .filter(|pick| pick.target == Some(target))
            .cloned()
            .collect();
        if edited.is_empty() {
            return Err("The saved outfit is empty.".to_owned());
        }
        let plan = self.prepare(&mut loadout, &edited)?;
        Ok((loadout, plan))
    }

    fn check_wearer(&self, target: OutfitTarget) -> Result<(), String> {
        if let Some(wearer) = self.worn.get(&target)
            && self.actors.get(target) != Some(wearer.actor.get())
        {
            return Err(format!(
                "Restore the outfit still worn by the previous {} before equipping this character.",
                target.name()
            ));
        }
        Ok(())
    }

    fn stage_action(&mut self, api: Api, action: PackAction, now: Instant) -> Result<(), String> {
        let mut loadout = self.active.clone();
        let mut preset_notice = None;
        let edits_selection = matches!(
            action,
            PackAction::SetSingle { .. }
                | PackAction::SetMulti { .. }
                | PackAction::ApplyPreset { .. }
                | PackAction::ApplyUserPreset { .. }
        );
        let edited = match action {
            PackAction::EquipOutfit {
                pack_id,
                target,
                variant,
                presentation,
            } => {
                let pack = self.pack(&pack_id)?;
                if !pack.manifest.supports_outfit_target(target) {
                    return Err(format!(
                        "{pack_id:?} cannot be equipped on the {}.",
                        target.name()
                    ));
                }
                self.check_wearer(target)?;
                let pick = PackUse {
                    id: pack_id,
                    target: Some(target),
                };
                let rig =
                    Presentation::read(pack.manifest.recommended.as_ref(), &presentation, target)?;
                if let Some(OutfitSpec::BranchPatch(branches)) = &pack.manifest.outfit {
                    let wearer = self.actors.get(target).ok_or("No active character.")?;
                    let methods = self
                        .methods
                        .get_or_init(|| PackCostumeMethods::resolve(api))
                        .as_ref()
                        .ok_or("CostumeManager methods unavailable.")?;
                    let kind =
                        api.integer(methods.kind, wearer)
                            .ok_or("Character KindID unavailable.")? as u32;
                    let appearance = self
                        .applied
                        .outfit(target)
                        .and_then(|outfit| self.pack(&outfit.pack.id).ok())
                        .and_then(|pack| pack.manifest.appearance.as_ref());
                    let selected = choose_branch(
                        branches,
                        variant.as_deref(),
                        kind,
                        appearance.map_or(kind, |value| value.kind),
                    )?;
                    loadout.variants.insert(pick.clone(), selected.id.clone());
                }
                if pack
                    .manifest
                    .outfit
                    .as_ref()
                    .is_some_and(OutfitSpec::is_patch)
                {
                    loadout.order.retain(|active| active != &pick);
                    loadout.order.push(pick.clone());
                } else {
                    loadout.enable(pick.clone());
                }
                if !presentation.is_empty() {
                    loadout
                        .presentations
                        .insert(pick.clone(), (rig, presentation));
                }
                pick
            }
            PackAction::UndoPatch { pack_id, target } => {
                let pick = PackUse {
                    id: pack_id,
                    target: Some(target),
                };
                if !self.applied.can_undo(&pick) {
                    return Err("Undo newer changes to the same slots first.".to_owned());
                }
                self.check_wearer(target)?;
                loadout.order.retain(|active| active != &pick);
                loadout.component_patches.remove(&pick);
                loadout.variants.remove(&pick);
                loadout.presentations.remove(&pick);
                pick
            }
            PackAction::ApplyPart {
                target,
                replacement,
            } => {
                self.check_wearer(target)?;
                let pick = replacement.pick(target);
                loadout.component_patches.insert(pick.clone(), replacement);
                loadout.order.retain(|active| active != &pick);
                loadout.order.push(pick.clone());
                pick
            }
            PackAction::EquipCustom { target, parts } => {
                self.check_wearer(target)?;
                let pick = PackUse {
                    id: CUSTOM_OUTFIT_ID.to_owned(),
                    target: Some(target),
                };
                loadout.enable(pick.clone());
                loadout.custom.insert(target, parts);
                pick
            }
            PackAction::ToggleOverlay { pack_id, enabled } => {
                let pick = PackUse {
                    id: pack_id,
                    target: None,
                };
                if enabled {
                    if self.pack(&pick.id)?.manifest.kind != PackKind::Overlay {
                        return Err(format!("{:?} requires a character target.", pick.id));
                    }
                    loadout.enable(pick.clone());
                } else {
                    loadout.order.retain(|active| active != &pick);
                }
                pick
            }
            PackAction::SetSingle {
                pack,
                group_id,
                option_id,
            } => {
                self.selection_mut(&mut loadout, &pack)?
                    .set_single(&group_id, &option_id);
                pack
            }
            PackAction::SetMulti {
                pack,
                group_id,
                option_id,
                enabled,
            } => {
                self.selection_mut(&mut loadout, &pack)?
                    .set_multi(&group_id, &option_id, enabled);
                pack
            }
            PackAction::ApplyPreset { pack, preset_id } => {
                let manifest = &self.pack(&pack.id)?.manifest;
                self.selection_mut(&mut loadout, &pack)?
                    .apply_preset(manifest, &preset_id);
                pack
            }
            PackAction::ApplyUserPreset { pack, name } => {
                let manifest = &self.pack(&pack.id)?.manifest;
                let saved = self
                    .user_presets
                    .get(&pack.id)
                    .and_then(|presets| presets.get(&name))
                    .ok_or_else(|| format!("Preset {name:?} is unavailable."))?;
                let (selection, missing) = user_presets::resolve(saved, manifest);
                *self.selection_mut(&mut loadout, &pack)? = selection;
                if !missing.is_empty() {
                    preset_notice = Some(format!(
                        "Unavailable options in {name:?}: {}",
                        missing.join(", ")
                    ));
                }
                pack
            }
            _ => unreachable!("Library, restore and preset edits are handled separately"),
        };
        if edits_selection && !loadout.order.contains(&edited) {
            self.active.selections = loadout.selections;
            self.preset_notice = preset_notice;
            return Ok(());
        }
        let plan = self.prepare(&mut loadout, std::slice::from_ref(&edited))?;
        self.activate_checked(api, loadout, plan, edited.target, now, false)?;
        self.preset_notice = preset_notice;
        Ok(())
    }

    fn pack(&self, id: &str) -> Result<&LoadedPack, String> {
        self.packs
            .iter()
            .find(|pack| pack.manifest.id == id)
            .ok_or_else(|| format!("Pack {id:?} is unavailable in this library."))
    }

    fn selection_mut<'a>(
        &self,
        loadout: &'a mut Loadout,
        pick: &PackUse,
    ) -> Result<&'a mut PackSelection, String> {
        let manifest = &self.pack(&pick.id)?.manifest;
        if !pick
            .target
            .map_or(manifest.kind == PackKind::Overlay, |target| {
                manifest.supports_outfit_target(target)
            })
        {
            return Err(format!(
                "Pack {:?} is unavailable for this target.",
                pick.id
            ));
        }
        Ok(loadout
            .selections
            .entry(pick.clone())
            .or_insert_with(|| PackSelection::from_defaults(manifest)))
    }

    fn archives_for(&self, plan: &ResolvedPackPlan) -> Vec<Arc<ArchiveSnapshot>> {
        self.packs
            .iter()
            .filter(|pack| plan.contributing_packs.contains(&pack.manifest.id))
            .filter_map(|pack| pack.archive.clone())
            .collect()
    }

    fn prepare(&self, loadout: &mut Loadout, edited: &[PackUse]) -> Result<ActivationPlan, String> {
        let uses = loadout
            .order
            .iter()
            .map(|pick| {
                // Rescanning a library can change its contents. Keep the committed mapping
                // for every use outside the one the user is editing.
                if !edited.contains(pick)
                    && let Some(applied) =
                        self.applied.uses.iter().find(|entry| entry.pack == *pick)
                {
                    return Ok(applied.clone());
                }
                if let Some(edit) = loadout.component_patches.get(pick) {
                    let manifest = &self.pack(&edit.part.pack)?.manifest;
                    let target = pick.target.ok_or("A part replacement needs a character.")?;
                    if !manifest.provides_components_for(target) {
                        return Err(format!(
                            "{} does not provide parts for this character.",
                            manifest.name
                        ));
                    }
                    let resolved = resolve_custom(&self.packs, std::slice::from_ref(&edit.part))?;
                    let [model] = resolved.parts.as_slice() else {
                        return Err("Expected one replacement part.".to_owned());
                    };
                    return Ok(ResolvedUse {
                        pack: pick.clone(),
                        outfit: None,
                        patches: vec![ResolvedPatch {
                            key: edit
                                .slot_key
                                .or(model.key)
                                .ok_or("This part does not declare a native slot key.")?,
                            edit: ResolvedEdit::Replace(model.clone(), edit.part.clone()),
                            character_kinds: Vec::new(),
                            match_pfb: edit.match_pfb.clone(),
                        }],
                        _archives: self.archives_for(&resolved),
                        references: resolved.references,
                        files: resolved.vfs_files,
                        contributing_packs: resolved.contributing_packs,
                    });
                }
                if pick.id == CUSTOM_OUTFIT_ID {
                    let references = pick
                        .target
                        .and_then(|target| loadout.custom.get(&target))
                        .ok_or("Missing custom outfit selection.")?;
                    let resolved = resolve_custom(&self.packs, references)?;
                    return Ok(ResolvedUse {
                        pack: pick.clone(),
                        _archives: self.archives_for(&resolved),
                        outfit: Some(OutfitPlan::Synthetic(resolved.parts)),
                        patches: Vec::new(),
                        references: resolved.references,
                        files: resolved.vfs_files,
                        contributing_packs: resolved.contributing_packs,
                    });
                }
                let pack = self.pack(&pick.id)?;
                let defaults = PackSelection::from_defaults(&pack.manifest);
                let selection = loadout.selections.get(pick).unwrap_or(&defaults);
                let branch = if let Some(OutfitSpec::BranchPatch(branches)) = &pack.manifest.outfit
                {
                    Some(
                        loadout
                            .variants
                            .get(pick)
                            .and_then(|id| branches.iter().find(|branch| &branch.id == id))
                            .ok_or("Select an available patch variant.")?,
                    )
                } else {
                    None
                };
                let resolved = pack.resolve_entry(selection, &self.packs, branch)?;
                let archives = self.archives_for(&resolved);
                let mut patches = Vec::new();
                let outfit = if let Some(target) = pick.target {
                    let outfit = pack
                        .manifest
                        .outfit
                        .as_ref()
                        .filter(|_| pack.manifest.supports_outfit_target(target))
                        .ok_or_else(|| {
                            format!("{:?} no longer provides this character outfit.", pick.id)
                        })?;
                    match outfit {
                        OutfitSpec::Compose if resolved.parts.is_empty() => {
                            return Err(
                                "The selected outfit has no enabled prefab parts.".to_owned()
                            );
                        }
                        OutfitSpec::Compose => Some(OutfitPlan::Synthetic(resolved.parts)),
                        OutfitSpec::VanillaPreset(preset) => Some(OutfitPlan::Vanilla(*preset)),
                        OutfitSpec::BranchPatch(_) => {
                            let branch = branch.ok_or("Select an available patch variant.")?;
                            patches = resolve_patch_edits(&pack.manifest, branch, &resolved)?;
                            None
                        }
                    }
                } else {
                    None
                };
                Ok(ResolvedUse {
                    pack: pick.clone(),
                    outfit,
                    patches,
                    references: resolved.references,
                    files: resolved.vfs_files,
                    contributing_packs: resolved.contributing_packs,
                    _archives: archives,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        ActivationPlan::from_uses(uses)
    }

    fn remove_outfit(
        &mut self,
        api: Api,
        target: OutfitTarget,
        now: Instant,
    ) -> Result<(), String> {
        if !self.worn.contains_key(&target) {
            return Ok(());
        }
        let mut loadout = self.active.clone();
        loadout.remove_outfit(target);
        let plan = self.applied.without_outfit(target)?;
        self.activate(api, loadout, plan, Some(target), now)
    }

    fn outfit_constraints(
        &self,
        api: Api,
        loadout: &Loadout,
        plan: &ActivationPlan,
        target: OutfitTarget,
        actor: Object,
    ) -> Result<Vec<String>, String> {
        let parts = plan.current_parts(target);
        let equipped = plan
            .outfit(target)
            .and_then(|entry| self.pack(&entry.pack.id).ok());
        let declared = equipped
            .and_then(|pack| pack.manifest.appearance.as_ref())
            .and_then(|appearance| appearance.profile.as_deref());
        let profiles = parts
            .iter()
            .filter_map(|part| part.model.provides_profile.as_deref())
            .collect::<BTreeSet<_>>();
        if profiles.len() > 1 {
            return Err(format!(
                "Outfit contains conflicting body profiles: {}.",
                profiles.into_iter().collect::<Vec<_>>().join(", ")
            ));
        }
        let body = profiles.first().copied();
        let native_profile = || {
            let methods = self
                .methods
                .get_or_init(|| PackCostumeMethods::resolve(api))
                .as_ref()?;
            match api.integer(methods.kind, actor)? {
                100000 => Some("vanilla:leon"),
                110000 | 200030 => Some("vanilla:ashley"),
                200031 | 380000 => Some("vanilla:ada"),
                200032 => Some("vanilla:luis"),
                _ => None,
            }
        };
        let has_custom_body = matches!(
            plan.outfit(target).and_then(|entry| entry.outfit.as_ref()),
            Some(OutfitPlan::Synthetic(_))
        );
        let profile = body
            .or(declared)
            .or_else(|| (!has_custom_body).then(native_profile).flatten());
        let mut issues = Vec::new();
        if let (Some(body), Some(declared)) = (body, declared)
            && body != declared
        {
            issues.push(format!(
                "The body provides {body}, while the outfit declares {declared}."
            ));
        }
        let current_profile = profile.unwrap_or("unknown");
        let check_profile = |label: &str, compatible: &[String]| {
            (!compatible.is_empty()
                && !compatible
                    .iter()
                    .any(|expected| Some(expected.as_str()) == profile))
            .then(|| {
                format!(
                    "{label} expects {}, current body profile is {current_profile}.",
                    compatible.join(" or ")
                )
            })
        };
        let mut selected = BTreeMap::<&str, BTreeSet<&str>>::new();
        for part in &parts {
            selected
                .entry(&part.source.pack)
                .or_default()
                .insert(&part.source.part);
            let label = part.model.label.as_deref().unwrap_or(&part.source.part);
            issues.extend(check_profile(label, &part.model.compatible_profiles));
        }
        for (pack_id, selected) in selected {
            let Some(catalog) = self
                .pack(pack_id)
                .ok()
                .and_then(|pack| pack.manifest.composition.as_ref())
            else {
                continue;
            };
            for (group, members) in &catalog.part_sets {
                let missing = members
                    .iter()
                    .filter(|id| !selected.contains(id.as_str()))
                    .cloned()
                    .collect::<Vec<_>>();
                if !missing.is_empty() && missing.len() < members.len() {
                    issues.push(format!(
                        "{pack_id}:{group} must be used together. Missing {}.",
                        missing.join(", ")
                    ));
                }
            }
        }
        for entry in plan
            .uses
            .iter()
            .filter(|entry| entry.pack.target == Some(target) && plan.can_undo(&entry.pack))
        {
            if let Some(id) = loadout.variants.get(&entry.pack)
                && let Ok(pack) = self.pack(&entry.pack.id)
                && let Some(OutfitSpec::BranchPatch(variants)) = &pack.manifest.outfit
                && let Some(variant) = variants.iter().find(|variant| &variant.id == id)
            {
                issues.extend(check_profile(&variant.label, &variant.compatible_profiles));
            }
        }
        Ok(issues)
    }

    fn activate_checked(
        &mut self,
        api: Api,
        mut loadout: Loadout,
        plan: ActivationPlan,
        target: Option<OutfitTarget>,
        now: Instant,
        requires_confirmation: bool,
    ) -> Result<(), String> {
        if let Some(target) = target {
            if !api.game_thread_ready() {
                return Err("Game is not ready yet.".to_owned());
            }
            let actor = self.actors.get(target).ok_or("No active character.")?;
            if loadout
                .presentations
                .iter()
                .any(|(pick, (presentation, _))| {
                    pick.target == Some(target) && presentation.action_voice.is_some()
                })
            {
                let methods = self
                    .methods
                    .get_or_init(|| PackCostumeMethods::resolve(api))
                    .as_ref()
                    .ok_or("CostumeManager methods unavailable.")?;
                if api.integer(methods.kind, actor) != Some(100000) {
                    return Err("Action voice presets are available for Leon.".to_owned());
                }
            }
            let issues = self.outfit_constraints(api, &loadout, &plan, target, actor)?;
            if requires_confirmation || !issues.is_empty() {
                vfs::check_mappings(&plan.files)?;
                loadout.unsafe_targets.insert(target);
                self.pending_unsafe = Some(PendingUnsafe {
                    loadout,
                    plan,
                    target,
                    actor: api
                        .retain(actor)
                        .ok_or("Could not retain the character for confirmation.")?,
                    notice: if issues.is_empty() {
                        "This combination was saved as an unsafe outfit.".to_owned()
                    } else {
                        issues.join("\n")
                    },
                });
                return Ok(());
            }
            loadout.unsafe_targets.remove(&target);
        }
        self.activate(api, loadout, plan, target, now)
    }

    fn confirm_unsafe(&mut self, api: Api, confirm: bool, now: Instant) -> Result<(), String> {
        let Some(pending) = self.pending_unsafe.take().filter(|_| confirm) else {
            return Ok(());
        };
        if self.actors.get(pending.target) != Some(pending.actor.get()) {
            return Err("The character changed. Select the outfit again.".to_owned());
        }
        self.activate(
            api,
            pending.loadout,
            pending.plan,
            Some(pending.target),
            now,
        )
    }

    fn activate(
        &mut self,
        api: Api,
        loadout: Loadout,
        plan: ActivationPlan,
        requested_target: Option<OutfitTarget>,
        now: Instant,
    ) -> Result<(), String> {
        let mut affected = self
            .worn
            .keys()
            .copied()
            .filter(|target| plan.changes_files_for(&self.applied, *target));
        let target = if let Some(target) = requested_target {
            if let Some(other) = affected.find(|other| *other != target) {
                return Err(format!(
                    "This change would replace a resource used by the {}'s current outfit.",
                    other.name()
                ));
            }
            Some(target)
        } else {
            let target = affected.next();
            if affected.next().is_some() {
                return Err("This resource change would affect both equipped outfits. Restore either outfit first.".to_owned());
            }
            target.or_else(|| {
                // Preserve the single-outfit refresh for resource overlays.
                (self.worn.len() == 1 && plan.files != self.applied.files)
                    .then(|| self.worn.keys().next().copied())
                    .flatten()
            })
        };
        let Some(target) = target else {
            vfs::set_mappings(&plan.files)?;
            self.status = Some(
                "Resource files staged. Reload affected in-game assets to see changes.".to_owned(),
            );
            self.active = loadout;
            self.applied = plan;
            return Ok(());
        };
        vfs::check_mappings(&plan.files)?;
        if !api.game_thread_ready() {
            return Err("Game is not ready yet.".to_owned());
        }
        let methods = self
            .methods
            .get_or_init(|| PackCostumeMethods::resolve(api))
            .as_ref()
            .ok_or("CostumeManager methods unavailable.")?;
        api.singleton(CHARACTER_MANAGER)
            .ok_or("CharacterManager unavailable.")?;
        let wearer = self.worn.get(&target);
        let actor = if let Some(wearer) = wearer {
            let actor = wearer.actor.get();
            if !self.actors.contains(actor) {
                return Err(format!(
                    "The character wearing the {} outfit is unavailable.",
                    target.name()
                ));
            }
            actor
        } else {
            self.actors
                .get(target)
                .ok_or_else(|| format!("No active {} character.", target.name()))?
        };
        if self
            .worn
            .iter()
            .any(|(other, wearer)| *other != target && wearer.actor.get() == actor)
        {
            return Err(
                "This character already has a runtime outfit in the other slot.".to_owned(),
            );
        }
        if api.boolean(methods.changing, actor) != Some(false) {
            return Err("Wait for the character's costume change to finish.".to_owned());
        }
        let current = api
            .integer(methods.current, actor)
            .ok_or("Current costume unavailable.")? as u32;
        if !plan.patches(target).is_empty()
            && self
                .registrations
                .get(&target)
                .is_some_and(|entry| entry.preset != current)
        {
            return Err(
                "The current costume changed outside Packs. Restore before applying a replacement."
                    .to_owned(),
            );
        }
        let original_preset = wearer.map_or(current, |wearer| wearer.original_preset);
        let fallback_preset = if self.actors.base_player == Some(actor.addr()) {
            api.integer(methods.scenario, actor)
                .map_or(original_preset, |id| id as u32)
        } else {
            original_preset
        };
        let transition = Transition {
            loadout,
            plan,
            target,
            actor: api
                .retain(actor)
                .ok_or("Could not retain the character context.")?,
            original_preset,
            fallback_preset,
            failure: None,
        };
        self.phase = SwapPhase::Preparing {
            transition,
            started: now,
        };
        self.status = Some("Preparing outfit change...".to_owned());
        Ok(())
    }

    fn start_swap(&mut self, api: Api, manager: Object, transition: Transition, now: Instant) {
        if self.registrations.contains_key(&transition.target) {
            let methods = self.methods.get().and_then(Option::as_ref).unwrap();
            if api
                .request_costume_change(
                    methods.request,
                    manager,
                    transition.actor.get(),
                    transition.fallback_preset,
                )
                .is_some()
            {
                self.phase = SwapPhase::ClearingCache {
                    transition,
                    started: now,
                    cleared_at: None,
                };
                self.status = Some("Refreshing outfit assets...".to_owned());
            } else {
                self.recover(
                    api,
                    manager,
                    transition,
                    now,
                    "Game rejected the fallback costume request.".to_owned(),
                );
            }
        } else {
            self.apply_or_recover(api, manager, transition, now);
        }
    }

    fn apply_or_recover(
        &mut self,
        api: Api,
        manager: Object,
        transition: Transition,
        now: Instant,
    ) {
        match self.apply_to_actor(api, manager, &transition) {
            Ok(preset) => {
                self.status = Some(if transition.failure.is_some() {
                    "Restoring the previous outfit...".to_owned()
                } else {
                    format!(
                        "Loading {} costume preset {preset}...",
                        transition.target.name()
                    )
                });
                self.phase = SwapPhase::Applying {
                    transition,
                    preset,
                    started: now,
                };
            }
            Err(err) => self.recover(api, manager, transition, now, err),
        }
    }

    fn apply_to_actor(
        &mut self,
        api: Api,
        manager: Object,
        transition: &Transition,
    ) -> Result<u32, String> {
        let methods = self.methods.get().and_then(Option::as_ref).unwrap();
        let actor = transition.actor.get();
        vfs::set_mappings(&transition.plan.files)?;
        let outfit = transition
            .plan
            .outfit(transition.target)
            .and_then(|entry| entry.outfit.as_ref());
        // Setting a native prefab path can start resource resolution. Construct the
        // replacement only after its files have been staged and the fallback has settled.
        let modified = self.build_modified_preset(api, manager, transition)?;
        let datas = match (modified, outfit) {
            (Some(datas), _) => Some(datas),
            (None, Some(OutfitPlan::Synthetic(parts))) => Some(
                methods
                    .build_synthetic_datas(api, parts)
                    .ok_or("Could not construct the outfit preset.")?,
            ),
            _ => None,
        };
        let preset = if let Some(datas) = datas {
            let kind = api
                .integer(methods.kind, actor)
                .ok_or("Character KindID unavailable.")? as u32;
            let catalog = methods
                .costume_data_list(api, manager, kind)
                .and_then(|list| api.retain(list))
                .ok_or("Character costume DataList unavailable.")?;
            let ids = match transition.target {
                OutfitTarget::Player => PLAYER_SYNTH_PRESETS,
                OutfitTarget::Partner => PARTNER_SYNTH_PRESETS,
            };
            let index = self.next_synthetic.entry(transition.target).or_default();
            let preset = ids[*index];
            *index ^= 1;
            let _ = api.call_u32(methods.unregister, catalog.get(), preset);
            // Keep new objects local to this game callback until the native catalog
            // takes ownership of the whole preset. Manually promoting intermediate
            // objects can disturb the VM's stack of local references.
            api.call_u32_object(methods.register, catalog.get(), preset, datas)
                .ok_or("Could not register the outfit preset.")?;
            self.registrations
                .insert(transition.target, Registration { preset, catalog });
            preset
        } else if let Some(OutfitPlan::Vanilla(preset)) = outfit {
            preset.unwrap_or(transition.fallback_preset)
        } else {
            transition.original_preset
        };
        if api
            .request_costume_change(methods.request, manager, actor, preset)
            .is_none()
        {
            self.unregister(api, transition.target);
            return Err("Game rejected the outfit request.".to_owned());
        }
        Ok(preset)
    }

    fn build_modified_preset(
        &self,
        api: Api,
        manager: Object,
        transition: &Transition,
    ) -> Result<Option<Object>, String> {
        let patches = transition.plan.patches(transition.target);
        if patches.is_empty() {
            return Ok(None);
        }
        let methods = self.methods.get().and_then(Option::as_ref).unwrap();
        let actor = transition.actor.get();
        let kind = api
            .integer(methods.kind, actor)
            .ok_or("Character KindID unavailable.")? as u32;
        if patches.iter().any(|patch| {
            !patch.character_kinds.is_empty() && !patch.character_kinds.contains(&kind)
        }) {
            return Err(format!(
                "This replacement is unavailable for character ID {kind}."
            ));
        }
        let outfit = transition
            .plan
            .outfit(transition.target)
            .and_then(|entry| entry.outfit.as_ref());
        let base = if let Some(OutfitPlan::Synthetic(parts)) = outfit {
            methods.build_synthetic_datas(api, parts)
        } else {
            let preset = match outfit {
                Some(OutfitPlan::Vanilla(preset)) => preset.unwrap_or(transition.fallback_preset),
                _ => transition.original_preset,
            };
            methods
                .costume_data_list(api, manager, kind)
                .and_then(|catalog| methods.read_preset(api, catalog, preset))
        }
        .ok_or("Could not read the current outfit preset.")?;
        let synthetic_strands = matches!(outfit, Some(OutfitPlan::Synthetic(_))).then(|| {
            transition
                .plan
                .current_parts(transition.target)
                .iter()
                .any(|part| part.model.strands == Some(true))
        });
        methods
            .patched_datas(api, base, &patches, synthetic_strands)
            .map(Some)
    }

    fn unregister(&mut self, api: Api, target: OutfitTarget) {
        if let Some(registration) = self.registrations.remove(&target)
            && let Some(methods) = self.methods.get().and_then(Option::as_ref)
        {
            let _ = api.call_u32(
                methods.unregister,
                registration.catalog.get(),
                registration.preset,
            );
        }
    }

    fn restore_resources(&self, err: String) -> String {
        match vfs::set_mappings(&self.applied.files) {
            Ok(_) => err,
            Err(restore_err) => format!("{err} Resource rollback failed: {restore_err}"),
        }
    }

    fn recover(
        &mut self,
        api: Api,
        manager: Object,
        transition: Transition,
        now: Instant,
        err: String,
    ) {
        if let Some(initial) = transition.failure {
            let err = if self.registrations.contains_key(&transition.target) {
                err
            } else {
                self.restore_resources(err)
            };
            // A failed recovery can leave an engine request or synthetic preset in
            // use. Keep the original actor available for a manual or reload restore.
            self.worn.entry(transition.target).or_insert(WornOutfit {
                actor: transition.actor,
                original_preset: transition.original_preset,
                missing_since: None,
            });
            self.status = Some(format!(
                "Activation failed: {initial} Outfit rollback failed: {err}"
            ));
            return;
        }
        let recovery = Transition {
            loadout: self.active.clone(),
            plan: self.applied.clone(),
            failure: Some(err),
            ..transition
        };
        self.start_swap(api, manager, recovery, now);
    }

    fn tick_swap(
        &mut self,
        api: Api,
        now: Instant,
        suspend_motion_bank: impl FnOnce(
            Object,
        ) -> Result<
            Option<crate::config::MotionBankPreset>,
            &'static str,
        >,
    ) {
        let Some((transition, started)) = self.phase.pending() else {
            return;
        };
        let target = transition.target;
        let actor = transition.actor.get();
        let manager = api.singleton(CHARACTER_MANAGER);
        let Some(manager) = manager.filter(|_| self.actors.contains(actor)) else {
            if now.duration_since(started) >= SWAP_TIMEOUT {
                let preparing = matches!(self.phase, SwapPhase::Preparing { .. });
                self.phase = SwapPhase::Idle;
                let error = format!(
                    "The {} character changed during the outfit operation.",
                    target.name()
                );
                self.status = Some(if preparing {
                    error
                } else {
                    self.unregister(api, target);
                    self.restore_resources(error)
                });
            }
            return;
        };
        let methods = self.methods.get().and_then(Option::as_ref).unwrap();
        let changing = api.boolean(methods.changing, actor);
        let preset_id = api.integer(methods.current, actor).map(|id| id as u32);
        match std::mem::replace(&mut self.phase, SwapPhase::Idle) {
            SwapPhase::Preparing { transition, .. } => {
                if changing != Some(false) {
                    self.status =
                        Some("Wait for the character's costume change to finish.".to_owned());
                    return;
                }
                match suspend_motion_bank(actor) {
                    Ok(preset) => {
                        if let Some(preset) = preset {
                            self.applied_presentation
                                .suspend_partner_bank(actor.addr(), preset);
                        }
                        self.start_swap(api, manager, transition, now);
                    }
                    Err(error) => self.status = Some(error.to_owned()),
                }
            }
            SwapPhase::ClearingCache {
                transition,
                started,
                cleared_at,
            } => {
                if changing == Some(false) && preset_id == Some(transition.fallback_preset) {
                    self.unregister(api, target);
                    let flushed = cleared_at.unwrap_or(now);
                    if now.duration_since(flushed) >= CACHE_FLUSH_SETTLE {
                        self.apply_or_recover(api, manager, transition, now);
                    } else {
                        self.phase = SwapPhase::ClearingCache {
                            transition,
                            started,
                            cleared_at: Some(flushed),
                        };
                    }
                } else if now.duration_since(started) >= SWAP_TIMEOUT {
                    self.recover(
                        api,
                        manager,
                        transition,
                        now,
                        "Fallback costume did not finish loading.".to_owned(),
                    );
                } else {
                    self.phase = SwapPhase::ClearingCache {
                        transition,
                        started,
                        cleared_at: None,
                    };
                }
            }
            SwapPhase::Applying {
                transition,
                preset,
                started,
            } => {
                if changing == Some(false)
                    && preset_id == Some(preset)
                    && now.duration_since(started) >= CACHE_FLUSH_SETTLE
                {
                    if let Some(err) = transition.failure {
                        self.status = Some(format!(
                            "Activation failed: {err} Previous outfit restored."
                        ));
                        return;
                    }
                    if transition.plan.has_outfit(target) {
                        self.worn.insert(
                            target,
                            WornOutfit {
                                actor: transition.actor,
                                original_preset: transition.original_preset,
                                missing_since: None,
                            },
                        );
                        self.status = Some(format!("Custom {} outfit active.", target.name()));
                    } else {
                        self.worn.remove(&target);
                        self.status = Some(format!("Restored original {} outfit.", target.name()));
                    }
                    self.active = transition.loadout;
                    self.applied = transition.plan;
                } else if now.duration_since(started) >= SWAP_TIMEOUT {
                    self.recover(
                        api,
                        manager,
                        transition,
                        now,
                        format!("Costume preset {preset} did not finish loading."),
                    );
                } else {
                    self.phase = SwapPhase::Applying {
                        transition,
                        preset,
                        started,
                    };
                }
            }
            SwapPhase::Idle => {}
        }
    }

    fn prune_missing(&mut self, api: Api, now: Instant) {
        if !matches!(self.phase, SwapPhase::Idle) {
            return;
        }
        let mut missing = BTreeSet::new();
        for (&target, wearer) in &mut self.worn {
            if self.actors.contains(wearer.actor.get()) {
                wearer.missing_since = None;
            } else if now.duration_since(*wearer.missing_since.get_or_insert(now)) >= CONTEXT_GRACE
            {
                missing.insert(target);
                wearer.missing_since = Some(now);
            }
        }
        if missing.is_empty() {
            return;
        }
        let plan = ActivationPlan::from_uses(
            self.applied
                .uses
                .iter()
                .filter(|entry| {
                    entry
                        .pack
                        .target
                        .is_none_or(|target| !missing.contains(&target))
                })
                .cloned()
                .collect(),
        );
        match plan.and_then(|plan| {
            for target in OutfitTarget::ALL {
                if !missing.contains(&target) && plan.changes_files_for(&self.applied, target) {
                    return Err(format!(
                        "Removing a departed outfit would affect the {}'s outfit.",
                        target.name()
                    ));
                }
            }
            vfs::set_mappings(&plan.files)?;
            Ok(plan)
        }) {
            Ok(plan) => {
                for target in missing {
                    self.unregister(api, target);
                    self.worn.remove(&target);
                    self.active.remove_outfit(target);
                }
                self.applied = plan;
                self.status = Some("Cleared the departed character's runtime outfit.".to_owned());
            }
            Err(err) => self.status = Some(format!("Outfit cleanup failed: {err}")),
        }
    }

    fn view(&self) -> PackView {
        let mut outfit_providers: BTreeMap<_, BTreeSet<_>> = BTreeMap::new();
        for entry in &self.applied.uses {
            if let Some(target) = entry.pack.target {
                outfit_providers.entry(target).or_default().extend(
                    entry
                        .contributing_packs
                        .iter()
                        .filter(|id| **id != entry.pack.id)
                        .cloned(),
                );
            }
        }
        PackView {
            library_dir: self.library_dir.clone(),
            packs: Arc::clone(&self.manifests),
            scan_errors: Arc::clone(&self.scan_errors),
            unavailable_packs: Arc::clone(&self.unavailable_packs),
            scope_issues: Arc::clone(&self.scope_issues),
            validation: self.validation.clone(),
            unsafe_notice: self
                .pending_unsafe
                .as_ref()
                .map(|pending| pending.notice.clone()),
            active_outfits: self
                .active
                .order
                .iter()
                .filter_map(|pick| {
                    let target = pick.target?;
                    (self.applied.outfit(target)?.pack == *pick).then(|| (target, pick.id.clone()))
                })
                .collect(),
            active_patches: self
                .applied
                .uses
                .iter()
                .filter(|entry| self.applied.can_undo(&entry.pack))
                .map(|entry| entry.pack.clone())
                .collect(),
            current_parts: OutfitTarget::ALL
                .into_iter()
                .filter(|target| self.applied.has_outfit(*target))
                .map(|target| (target, self.applied.current_parts(target)))
                .collect(),
            outfit_providers,
            restore_pending: self
                .worn
                .keys()
                .copied()
                .filter(|target| !self.applied.has_outfit(*target))
                .collect(),
            partner_available: self.actors.get(OutfitTarget::Partner).is_some(),
            player_outfit_owned: self.owns_actor(self.actors.player),
            partner_outfit_owned: self.owns_actor(self.actors.partner),
            active_overlays: self
                .active
                .order
                .iter()
                .filter(|pick| pick.target.is_none())
                .map(|pick| pick.id.clone())
                .collect(),
            selections: self.active.selections.clone(),
            user_presets: Arc::clone(&self.user_presets),
            custom_outfits: Arc::clone(&self.custom_outfits),
            preset_notice: self.preset_notice.clone(),
            vfs_mapped_files: vfs::mapped_count(),
            busy: !matches!(self.phase, SwapPhase::Idle),
            status: if self.scan_worker.0.is_some() {
                Some("Scanning pack library...".to_owned())
            } else {
                self.status.clone()
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deleting_a_saved_outfit_preserves_other_entries_after_reload() {
        let dir = std::env::temp_dir().join(format!("re4r-delete-outfit-{}", std::process::id()));
        let mut runtime = PackRuntime::default();
        runtime.set_data_dir(Some(&dir));
        let parts = || {
            SavedOutfit::Parts(vec![PartRef {
                pack: "sample".into(),
                part: "body".into(),
            }])
        };
        runtime.save_custom("Old outfit", parts(), false).unwrap();
        runtime.save_custom("Keep outfit", parts(), false).unwrap();

        runtime.delete_saved_outfit("Old outfit").unwrap();
        assert!(!runtime.custom_outfits.contains_key("Old outfit"));
        assert!(runtime.delete_saved_outfit("Old outfit").is_err());
        runtime.refresh_user_presets();
        assert_eq!(
            runtime.custom_outfits.keys().collect::<Vec<_>>(),
            ["Keep outfit"]
        );
        runtime.delete_saved_outfit("Keep outfit").unwrap();
        runtime.refresh_user_presets();
        assert!(runtime.custom_outfits.is_empty());

        std::fs::remove_file(dir.join(CUSTOM_OUTFITS_FILE)).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn saved_outfit_replays_author_options_and_cross_pack_replacements() {
        let dir = std::env::temp_dir().join(format!("re4r-current-outfit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("blue"), b"blue").unwrap();
        std::fs::write(dir.join("tail"), b"tail").unwrap();
        let base = LoadedPack::parse(&dir, r#"{
          "schema":3,"id":"base","name":"Base","version":"1.0.0",
          "extensionsUsed":["std.character_outfit.v5"],"extensionsRequired":["std.character_outfit.v5"],
          "layers":{"blue":{"files":{"body.tex.2":"blue"}}},
          "extensions":{"official":{"std.character_outfit.v5":{
            "parts":{"body":{"pfb":"body.pfb","preview":[],"key":1},"hair":{"pfb":"hair.pfb","preview":[],"key":2}},
            "entries":[{"id":"default","label":"Base","targets":["partner"],
            "groups":[{"id":"color","label":"Color","mode":"single","default":"natural","options":[
            {"id":"natural","label":"Natural"},{"id":"blue","label":"Blue","layers":["blue"]}
          ]}],
            "equip":{"mode":"compose","base_parts":["body","hair"]}}]}}}
        }"#).unwrap();
        let donor = LoadedPack::parse(&dir, r#"{
          "schema":3,"id":"donor","name":"Donor","version":"1.0.0",
          "extensionsUsed":["std.character_outfit.v5"],"extensionsRequired":["std.character_outfit.v5"],
          "layers":{"hair":{"files":{"tail.pfb.17":"tail"}}},
          "extensions":{"official":{"std.character_outfit.v5":{
            "parts":{"tail":{"pfb":"tail.pfb","preview":[],"key":2,"layers":["hair"]}}
          }}}
        }"#).unwrap();
        let entry = base.entries().next().unwrap();
        let mut runtime = PackRuntime {
            packs: vec![base, donor, entry].into(),
            ..Default::default()
        };
        let target = OutfitTarget::Partner;
        let base = PackUse {
            id: "base#default".into(),
            target: Some(target),
        };
        let change = ComponentPatch {
            part: PartRef {
                pack: "donor".into(),
                part: "tail".into(),
            },
            match_pfb: None,
            slot_key: None,
        };
        let pick = change.pick(target);
        let mut loadout = Loadout::default();
        loadout.enable(base.clone());
        loadout
            .selections
            .entry(base)
            .or_default()
            .set_single("color", "blue");
        loadout.order.push(pick.clone());
        loadout.component_patches.insert(pick.clone(), change);
        runtime.applied = runtime.prepare(&mut loadout, &[]).unwrap();
        runtime.active = loadout;
        let json = serde_json::to_vec(&runtime.current_outfit(target).unwrap()).unwrap();
        let saved = serde_json::from_slice(&json).unwrap();
        runtime.applied = ActivationPlan::default();
        runtime.active = Loadout::default();
        let (mut restored, plan) = runtime.prepare_saved(target, &saved).unwrap();
        let parts = plan.current_parts(target);
        assert_eq!(parts[0].model.pfb, "body.pfb");
        assert_eq!(parts[1].model.pfb, "tail.pfb");
        assert_eq!(parts[1].slot_key, 2);
        assert_eq!(parts[1].replacement.as_ref(), Some(&pick));
        assert!(plan.files.contains_key("body.tex.2"));
        assert!(plan.files.contains_key("tail.pfb.17"));

        restored.order.retain(|entry| entry != &pick);
        restored.component_patches.remove(&pick);
        let undone = runtime.prepare(&mut restored, &[]).unwrap();
        assert_eq!(undone.current_parts(target)[1].model.pfb, "hair.pfb");
        assert!(undone.files.contains_key("body.tex.2"));
        assert!(!undone.files.contains_key("tail.pfb.17"));
        let parts_only: SavedOutfit =
            serde_json::from_str(r#"[{"pack":"base","part":"body"}]"#).unwrap();
        assert_eq!(
            runtime
                .prepare_saved(target, &parts_only)
                .unwrap()
                .1
                .current_parts(target)
                .len(),
            1
        );
        std::fs::remove_file(dir.join("blue")).unwrap();
        std::fs::remove_file(dir.join("tail")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    fn outfit(target: OutfitTarget, files: &[(&str, &str)]) -> ResolvedUse {
        ResolvedUse {
            pack: PackUse {
                id: "outfit".to_owned(),
                target: Some(target),
            },
            outfit: Some(OutfitPlan::Vanilla(None)),
            patches: Vec::new(),
            references: Vec::new(),
            contributing_packs: BTreeSet::new(),
            _archives: Vec::new(),
            files: files
                .iter()
                .map(|(key, source)| ((*key).to_owned(), PathBuf::from(source)))
                .collect(),
        }
    }

    #[test]
    fn shared_resources_survive_restoring_one_wearer() {
        let player = outfit(
            OutfitTarget::Player,
            &[("head.tex", "same"), ("short.pfb", "short")],
        );
        let mut partner = outfit(
            OutfitTarget::Partner,
            &[("head.tex", "same"), ("long.pfb", "long")],
        );
        partner.contributing_packs = BTreeSet::from(["outfit".into(), "base".into()]);
        let plan = ActivationPlan::from_uses(vec![player, partner]).unwrap();
        assert_eq!(plan.files.len(), 3);
        let mut runtime = PackRuntime {
            applied: plan.clone(),
            ..Default::default()
        };
        let view = runtime.view();
        assert_eq!(
            view.outfit_providers[&OutfitTarget::Partner],
            BTreeSet::from(["base".into()])
        );
        assert!(!view.outfit_providers[&OutfitTarget::Player].contains("base"));
        let restored = plan.without_outfit(OutfitTarget::Partner).unwrap();
        assert!(!restored.changes_files_for(&plan, OutfitTarget::Player));
        assert_eq!(restored.files["head.tex"], Path::new("same"));
        assert!(!restored.files.contains_key("long.pfb"));
        runtime.applied = restored;
        assert!(
            !runtime
                .view()
                .outfit_providers
                .contains_key(&OutfitTarget::Partner)
        );
    }

    #[test]
    fn conflicting_outfit_sources_are_rejected_before_activation() {
        let player = outfit(OutfitTarget::Player, &[("hair.tex", "red")]);
        let partner = outfit(OutfitTarget::Partner, &[("hair.tex", "black")]);
        let result = ActivationPlan::from_uses(vec![player, partner]);
        assert!(
            result
                .err()
                .unwrap()
                .contains("Resource conflict at hair.tex")
        );
    }

    #[test]
    fn overlays_reject_competing_sources_and_keep_committed_paths_after_rescan() {
        let active = PackUse {
            id: "base".to_owned(),
            target: None,
        };
        let other = PackUse {
            id: "other".to_owned(),
            target: None,
        };
        let overlay = |pack: PackUse, path: &str| ResolvedUse {
            pack,
            outfit: None,
            patches: Vec::new(),
            references: Vec::new(),
            contributing_packs: BTreeSet::new(),
            _archives: Vec::new(),
            files: HashMap::from([("hair.tex".to_owned(), PathBuf::from(path))]),
        };
        let conflict = ActivationPlan::from_uses(vec![
            overlay(active.clone(), "one"),
            overlay(other.clone(), "two"),
        ])
        .err()
        .unwrap();
        assert!(conflict.contains("base and other need different files"));
        let mut runtime = PackRuntime::default();
        runtime.active.enable(active.clone());
        runtime.applied = ActivationPlan::from_uses(vec![overlay(active, "one")]).unwrap();
        let plan = runtime
            .prepare(&mut runtime.active.clone(), std::slice::from_ref(&other))
            .unwrap();
        assert_eq!(plan.files["hair.tex"], Path::new("one"));
    }

    #[test]
    fn zip_pack_rescan_keeps_committed_dependency_files_available() {
        use super::super::archive::write_zip;
        use std::fs;

        let library = tempfile::tempdir().unwrap();
        let overlay = library.path().join("overlay");
        fs::create_dir(&overlay).unwrap();
        fs::write(
            overlay.join("pack.json"),
            br#"{
            "schema": 3, "id": "overlay", "name": "Overlay",
            "dependencies": {"provider": ["^1.0.0"]}, "base_layers": ["provider:asset"]
        }"#,
        )
        .unwrap();
        let zip = library.path().join("provider.zip");
        let manifest = br#"{
            "schema": 3, "id": "provider", "name": "Provider", "version": "1.0.0",
            "layers": {"asset": {"mount": "assets"}}
        }"#;
        write_zip(
            &zip,
            &[("pack.json", manifest), ("assets/asset.bin", b"old")],
        );
        let mut runtime = PackRuntime::default();
        runtime.apply_scan(LibraryScan::run(library.path(), &[]));
        assert!(runtime.scan_errors.is_empty(), "{:?}", runtime.scan_errors);
        assert!(
            runtime.unavailable_packs.is_empty(),
            "{:?}",
            runtime.unavailable_packs
        );
        let pick = PackUse {
            id: "overlay".to_owned(),
            target: None,
        };
        runtime.active.enable(pick.clone());
        runtime.applied = runtime
            .prepare(&mut runtime.active.clone(), std::slice::from_ref(&pick))
            .unwrap();
        let old = runtime.applied.files["asset.bin"].clone();

        write_zip(
            &zip,
            &[
                ("pack.json", manifest),
                ("assets/asset.bin", b"replacement"),
            ],
        );
        runtime.apply_scan(LibraryScan::run(library.path(), &runtime.packs));
        let committed = runtime.prepare(&mut runtime.active.clone(), &[]).unwrap();
        assert_eq!(fs::read(&committed.files["asset.bin"]).unwrap(), b"old");
        let updated = runtime
            .prepare(&mut runtime.active.clone(), &[pick])
            .unwrap();
        assert_eq!(
            fs::read(&updated.files["asset.bin"]).unwrap(),
            b"replacement"
        );
        runtime.applied = updated;
        drop(committed);
        assert!(!old.exists());
    }

    #[test]
    fn patch_only_plan_controls_the_wearer_and_can_be_removed_independently() {
        let target = OutfitTarget::Partner;
        let base = outfit(target, &[("body.mesh", "body")]);
        let patch = ResolvedUse {
            pack: PackUse {
                id: "ponytail".to_owned(),
                target: Some(target),
            },
            outfit: None,
            patches: vec![ResolvedPatch {
                key: 1341135168,
                edit: ResolvedEdit::Replace(
                    PartSpec {
                        label: None,
                        pfb: "hair.pfb".to_owned(),
                        key: Some(1341135168),
                        initial_parts_off: Vec::new(),
                        strands: None,
                        provides_profile: None,
                        compatible_profiles: Vec::new(),
                    },
                    PartRef {
                        pack: "ponytail".into(),
                        part: "hair".into(),
                    },
                ),
                character_kinds: vec![200030],
                match_pfb: None,
            }],
            references: Vec::new(),
            contributing_packs: BTreeSet::new(),
            _archives: Vec::new(),
            files: HashMap::from([("hair.pfb.17".to_owned(), PathBuf::from("hair"))]),
        };
        let only = ActivationPlan::from_uses(vec![patch.clone()]).unwrap();
        assert!(only.has_outfit(target));
        assert!(only.outfit(target).is_none());
        let both = ActivationPlan::from_uses(vec![base.clone(), patch]).unwrap();
        assert_eq!(both.patches(target).len(), 1);
        let restored = ActivationPlan::from_uses(vec![base]).unwrap();
        assert!(restored.has_outfit(target));
        assert!(restored.patches(target).is_empty());
        assert_eq!(restored.files["body.mesh"], Path::new("body"));
    }

    #[test]
    fn pack_selections_are_independent_for_each_role() {
        let player = PackUse {
            id: "outfit".to_owned(),
            target: Some(OutfitTarget::Player),
        };
        let partner = PackUse {
            id: "outfit".to_owned(),
            target: Some(OutfitTarget::Partner),
        };
        let mut loadout = Loadout::default();
        loadout.enable(player.clone());
        loadout.enable(partner.clone());
        loadout
            .selections
            .entry(player.clone())
            .or_default()
            .set_single("hair", "short");
        loadout
            .selections
            .entry(partner.clone())
            .or_default()
            .set_single("hair", "long");
        loadout.remove_outfit(OutfitTarget::Partner);
        assert_eq!(loadout.order, std::slice::from_ref(&player));
        assert_eq!(loadout.selections[&player].single["hair"], "short");
        assert_eq!(loadout.selections[&partner].single["hair"], "long");
    }
    #[test]
    fn documented_v5_patch_applies_add_operations_and_matches_the_appearance() {
        let library = tempfile::tempdir().unwrap();
        let root = library.path().join("example");
        std::fs::create_dir_all(root.join("assets/models")).unwrap();
        let spec = include_str!("../../docs/character-outfit-v5-SPEC.md").replace("\r\n", "\n");
        let manifest = spec
            .split_once("```json\n")
            .unwrap()
            .1
            .split_once("\n```")
            .unwrap()
            .0;
        std::fs::write(root.join("pack.json"), manifest).unwrap();
        let (packs, errors) = scan_pack_library(library.path(), &[]);
        assert!(errors.is_empty(), "{errors:?}");
        let pack = packs
            .iter()
            .find(|pack| pack.manifest.id == "example-style#glasses")
            .unwrap();
        let Some(OutfitSpec::BranchPatch(variants)) = &pack.manifest.outfit else {
            panic!("Missing patch variants")
        };
        assert!(choose_branch(variants, None, 100000, 100000).is_err());
        let branch = choose_branch(variants, None, 100000, 110000).unwrap();
        assert_eq!(branch.id, "ashley");
        assert_eq!(
            choose_branch(variants, Some("ashley"), 100000, 100000)
                .unwrap()
                .id,
            "ashley"
        );
        let assets = pack
            .resolve_entry(&PackSelection::default(), &packs, Some(branch))
            .unwrap();
        let edits = resolve_patch_edits(&pack.manifest, branch, &assets).unwrap();
        assert!(
            matches!(&edits[0].edit, ResolvedEdit::Add(part, _) if part.pfb == "_example/glasses.pfb")
        );
    }

    #[test]
    fn patch_history_restores_prior_parts_and_unrelated_slots_survive() {
        let target = OutfitTarget::Player;
        let part = |name: &str, key| PartSpec {
            label: None,
            pfb: format!("{name}.pfb"),
            key: Some(key),
            initial_parts_off: Vec::new(),
            strands: (name == "twins").then_some(true),
            provides_profile: None,
            compatible_profiles: Vec::new(),
        };
        let reference = |name: &str| PartRef {
            pack: name.into(),
            part: name.into(),
        };
        let mut base = outfit(target, &[]);
        base.outfit = Some(OutfitPlan::Synthetic(vec![
            part("base", HAIR_SLOT_KEY),
            part("jacket", 444),
        ]));
        base.references = vec![reference("base"), reference("jacket")];
        let edit = |name: &str, key, edit: ResolvedEdit, file: Option<&str>| {
            let files: Vec<_> = file.into_iter().map(|path| ("hair.tex", path)).collect();
            let mut entry = outfit(target, &files);
            entry.pack.id = name.to_owned();
            entry.outfit = None;
            entry.patches = vec![ResolvedPatch {
                edit,
                key,
                match_pfb: None,
                character_kinds: Vec::new(),
            }];
            entry
        };
        let twins = edit(
            "twins",
            HAIR_SLOT_KEY,
            ResolvedEdit::Replace(part("twins", HAIR_SLOT_KEY), reference("twins")),
            Some("twin-file"),
        );
        let tail = edit(
            "tail",
            HAIR_SLOT_KEY,
            ResolvedEdit::Replace(part("tail", HAIR_SLOT_KEY), reference("tail")),
            Some("tail-file"),
        );
        let glasses = edit(
            "glasses",
            789,
            ResolvedEdit::Add(part("glasses", 789), reference("glasses")),
            None,
        );
        let hide = edit("hide-jacket", 444, ResolvedEdit::Hide, None);
        let plan = ActivationPlan::from_uses(vec![
            base.clone(),
            twins.clone(),
            glasses.clone(),
            tail.clone(),
            hide,
        ])
        .unwrap();
        assert!(plan.can_undo(&tail.pack));
        assert!(!plan.can_undo(&twins.pack));
        assert!(plan.can_undo(&glasses.pack));
        assert_eq!(plan.files["hair.tex"], PathBuf::from("tail-file"));
        let names = |plan: &ActivationPlan| {
            plan.current_parts(target)
                .into_iter()
                .map(|item| item.model.pfb)
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&plan), ["tail.pfb", "glasses.pfb"]);
        assert!(!patched_native_strands(true, &plan.patches(target)));
        let plan = ActivationPlan::from_uses(vec![base, twins.clone(), glasses]).unwrap();
        assert!(plan.can_undo(&twins.pack));
        assert_eq!(names(&plan), ["twins.pfb", "jacket.pfb", "glasses.pfb"]);
        assert_eq!(plan.files["hair.tex"], PathBuf::from("twin-file"));
        assert!(patched_native_strands(false, &plan.patches(target)));
    }
}
