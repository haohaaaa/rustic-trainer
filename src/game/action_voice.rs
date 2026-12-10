//! Runtime action-voice remapping for the controlled Leon player (`KindID = 100000`).
//!
//! Preserves Leon's `SoundPlayerContainer`, emitter GameObject, spatial positioning, and
//! random variation while remapping matching trigger rows in `ch_cha0_voice.sbnk` to
//! Ada (`mc_chi4_vo.sbnk` + `mc_chi4_vo_media.sbnk`) or Ashley
//! (`ch_cha1_voice.sbnk` + `ch_cha1_voice_media.sbnk`).
//!
//! On a cold-start main campaign, RE Engine's `ResourceManager::create_resource` does not
//! automatically load unreferenced Wwise `.sbnk` files into Wwise. We read the exact
//! localized `.sbnk` payload directly from RE4R's mounted PAK archives (patch PAKs first,
//! then `re_chunk_000.pak`, decompressing Zstd entries via `ruzstd`) and load the raw Wwise
//! `BKHD` bytes through `re4.exe`'s exported `AK::SoundEngine::LoadBankMemoryCopy`, cleanly
//! unloading owned bank IDs via `AK::SoundEngine::UnloadBank` on disable, preset switch, or
//! hot-reload (while leaving already-loaded game-owned banks untouched).
//!
//! Weapons, footsteps, emotes, ambience, and story dialogue live in separate banks/containers
//! and are untouched. Every remapped `SoundTriggerInfo` row is tracked with its original
//! `_EventId` and cleanly restored on disable, character/container change, or hot-reload.

use std::collections::HashMap;
use std::ffi::{CStr, c_void};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::ptr;

use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::core::{PCSTR, w};

use crate::abi::{Api, Field, Method, Object, RetainedObject};
use crate::config::ActionVoicePreset;

use super::{Game, VIA_COMPONENT, VIA_GAME_OBJECT};

const CHARACTER_MANAGER: &CStr = c"chainsaw.CharacterManager";
const CHARACTER_CONTEXT: &CStr = c"chainsaw.CharacterContext";
const SOUND_CONTAINER: &CStr = c"soundlib.SoundContainer";
const SOUND_PLAYER_CONTAINER: &CStr = c"chainsaw.SoundPlayerContainer";
const GROUP_LIST: &CStr = c"System.Collections.Generic.List`1<soundlib.SoundTriggerInfoListData>";
const GROUP_DATA: &CStr = c"soundlib.SoundTriggerInfoListData";
const TRIGGER_LIST: &CStr = c"System.Collections.Generic.List`1<soundlib.SoundTriggerInfo>";
const TRIGGER_INFO: &CStr = c"soundlib.SoundTriggerInfo";
const RESOURCE_HOLDER: &CStr = c"via.ResourceHolder";
const BANK_HOLDER: &CStr = c"via.simplewwise.BankResourceHolder";
const RESOURCE_MANAGER: &CStr = c"via.ResourceManager";
const SYSTEM_STRING: &CStr = c"System.String";

const LEON_KIND_ID: u32 = 100_000;
const LEON_VOICE_BANK_SUFFIX: &str = "ch_cha0_voice.sbnk";
const MAX_GROUPS: i32 = 256;
const MAX_TRIGGERS: i32 = 4096;

const AK_SUCCESS: i32 = 1;
const AK_BANK_ALREADY_LOADED: i32 = 69;

const PAK_MAGIC: &[u8; 4] = b"KPKA";
const PAK_ENTRY_SIZE: usize = 48;
const MAX_PAK_ENTRIES: usize = 2_000_000;
const MAX_BANK_BYTES: usize = 32 * 1024 * 1024;

/// Localized Wwise `.sbnk` stems (under `natives/stm/_chainsaw/sound/wwise/`) loaded via
/// `AK::SoundEngine::LoadBankMemoryCopy` so Ada's voice works on a cold-start main campaign.
/// `mc_chi4_vo.sbnk` (`bankId = 0x88567600`) contains Ada's 45 combat/effort/breathing events,
/// and `mc_chi4_vo_media.sbnk` holds their in-memory `.wem` audio.
const ADA_BANK_STEMS: [&str; 2] = ["mc_chi4_vo_media", "mc_chi4_vo"];

/// Localized Wwise `.sbnk` stems for Ashley (needed when Leon is solo without partner Ashley).
const ASHLEY_BANK_STEMS: [&str; 2] = ["ch_cha1_voice_media", "ch_cha1_voice"];

type LoadBankMemoryCopyFn = unsafe extern "system" fn(*const c_void, u32, *mut u32) -> i32;
type UnloadBankByIdFn = unsafe extern "system" fn(u32, *const c_void) -> i32;
type RawExport = unsafe extern "system" fn() -> isize;

#[derive(Clone, Copy)]
struct WwiseBankApi {
    load_memory_copy: LoadBankMemoryCopyFn,
    unload_by_id: UnloadBankByIdFn,
}

impl WwiseBankApi {
    fn resolve() -> Option<Self> {
        let module = unsafe { GetModuleHandleW(w!("re4.exe")).ok()? };
        let load_raw = unsafe {
            GetProcAddress(
                module,
                PCSTR(
                    c"?LoadBankMemoryCopy@SoundEngine@AK@@YA?AW4AKRESULT@@PEBXIAEAI@Z"
                        .as_ptr()
                        .cast(),
                ),
            )?
        };
        let unload_raw = unsafe {
            GetProcAddress(
                module,
                PCSTR(
                    c"?UnloadBank@SoundEngine@AK@@YA?AW4AKRESULT@@IPEBX@Z"
                        .as_ptr()
                        .cast(),
                ),
            )?
        };
        Some(Self {
            load_memory_copy: unsafe {
                std::mem::transmute::<RawExport, LoadBankMemoryCopyFn>(load_raw)
            },
            unload_by_id: unsafe { std::mem::transmute::<RawExport, UnloadBankByIdFn>(unload_raw) },
        })
    }
}

struct OwnedWwiseBank {
    bank_id: u32,
    unload: UnloadBankByIdFn,
}

impl Drop for OwnedWwiseBank {
    fn drop(&mut self) {
        if self.bank_id != 0 {
            unsafe {
                (self.unload)(self.bank_id, ptr::null());
            }
        }
    }
}

fn bank_stems_for(preset: ActionVoicePreset) -> &'static [&'static str] {
    match preset {
        ActionVoicePreset::Original => &[],
        ActionVoicePreset::Ada => &ADA_BANK_STEMS,
        ActionVoicePreset::Ashley => &ASHLEY_BANK_STEMS,
    }
}

fn language_suffix(lang_id: i32) -> &'static str {
    match lang_id {
        0 => "ja",
        1 => "en",
        2 => "fr",
        3 => "it",
        4 => "de",
        5 => "es",
        6 => "ru",
        11 => "ptbr",
        13 => "zhcn",
        _ => "en",
    }
}

fn murmur3_32(bytes: &[u8], seed: u32) -> u32 {
    const C1: u32 = 0xcc9e_2d51;
    const C2: u32 = 0x1b87_3593;
    let mut h1 = seed;
    let (chunks, rem) = bytes.as_chunks::<4>();
    for &chunk in chunks {
        let mut k1 = u32::from_le_bytes(chunk);
        k1 = k1.wrapping_mul(C1).rotate_left(15).wrapping_mul(C2);
        h1 ^= k1;
        h1 = h1.rotate_left(13).wrapping_mul(5).wrapping_add(0xe654_6b64);
    }
    let mut k1 = 0u32;
    if rem.len() >= 3 {
        k1 ^= u32::from(rem[2]) << 16;
    }
    if rem.len() >= 2 {
        k1 ^= u32::from(rem[1]) << 8;
    }
    if !rem.is_empty() {
        k1 ^= u32::from(rem[0]);
        k1 = k1.wrapping_mul(C1).rotate_left(15).wrapping_mul(C2);
        h1 ^= k1;
    }
    h1 ^= bytes.len() as u32;
    h1 ^= h1 >> 16;
    h1 = h1.wrapping_mul(0x85eb_ca6b);
    h1 ^= h1 >> 13;
    h1 = h1.wrapping_mul(0xc2b2_ae35);
    h1 ^= h1 >> 16;
    h1
}

fn hash_pak_path(path: &str) -> (u32, u32) {
    let lower_bytes: Vec<u8> = path
        .to_ascii_lowercase()
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let upper_bytes: Vec<u8> = path
        .to_ascii_uppercase()
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    (
        murmur3_32(&lower_bytes, 0xffff_ffff),
        murmur3_32(&upper_bytes, 0xffff_ffff),
    )
}

fn collect_pak_paths(game_dir: &Path) -> Vec<PathBuf> {
    let mut patches = Vec::new();
    if let Ok(entries) = std::fs::read_dir(game_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if let Some(name) = p.file_name().and_then(|n| n.to_str())
                && name.starts_with("re_chunk_000.pak.patch_")
                && name.ends_with(".pak")
            {
                patches.push(p);
            }
        }
    }
    // Highest patch number wins.
    patches.sort();
    patches.reverse();

    let base = game_dir.join("re_chunk_000.pak");
    if base.is_file() {
        patches.push(base);
    }

    let dlc_dir = game_dir.join("dlc");
    if let Ok(entries) = std::fs::read_dir(dlc_dir) {
        let mut dlcs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("pak"))
            .collect();
        dlcs.sort();
        patches.extend(dlcs);
    }
    patches
}

fn read_entry_from_pak(pak_path: &Path, target_hashes: (u32, u32)) -> Option<Vec<u8>> {
    let mut file = File::open(pak_path).ok()?;
    let mut hdr = [0u8; 16];
    file.read_exact(&mut hdr).ok()?;
    if &hdr[0..4] != PAK_MAGIC || hdr[4] != 4 || hdr[5] != 0 {
        return None;
    }
    let features = u16::from_le_bytes([hdr[6], hdr[7]]);
    if features != 0 {
        return None;
    }
    let count = u32::from_le_bytes([hdr[8], hdr[9], hdr[10], hdr[11]]) as usize;
    if count == 0 || count > MAX_PAK_ENTRIES {
        return None;
    }
    let mut table = vec![0u8; count * PAK_ENTRY_SIZE];
    file.read_exact(&mut table).ok()?;

    let (want_l, want_u) = target_hashes;
    for chunk in table.as_chunks::<PAK_ENTRY_SIZE>().0 {
        let hl = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        let hu = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
        if hl != want_l || hu != want_u {
            continue;
        }
        let offset = u64::from_le_bytes(chunk[8..16].try_into().ok()?);
        let comp_size = u64::from_le_bytes(chunk[16..24].try_into().ok()?) as usize;
        let uncomp_size = u64::from_le_bytes(chunk[24..32].try_into().ok()?) as usize;
        let flags = u64::from_le_bytes(chunk[32..40].try_into().ok()?);
        let comp_type = flags & 0xf;
        let enc_type = (flags >> 16) & 0xff;
        if enc_type != 0
            || comp_size == 0
            || comp_size > MAX_BANK_BYTES
            || uncomp_size > MAX_BANK_BYTES
        {
            return None;
        }
        file.seek(SeekFrom::Start(offset)).ok()?;
        let mut raw = vec![0u8; comp_size];
        file.read_exact(&mut raw).ok()?;
        let data = match comp_type {
            0 => raw,
            2 => {
                let mut decoder = ruzstd::decoding::StreamingDecoder::new(raw.as_slice()).ok()?;
                let mut out = Vec::with_capacity(uncomp_size);
                decoder.read_to_end(&mut out).ok()?;
                out
            }
            _ => return None,
        };
        if data.len() >= 16 && &data[0..4] == b"BKHD" {
            return Some(data);
        }
        return None;
    }
    None
}

fn read_sbnk_from_game_paks(game_dir: &Path, stem: &str, lang: &str) -> Option<Vec<u8>> {
    let paks = collect_pak_paths(game_dir);
    let mut candidates = vec![format!(
        "natives/stm/_chainsaw/sound/wwise/{stem}.sbnk.1.x64.{lang}"
    )];
    if lang != "en" {
        candidates.push(format!(
            "natives/stm/_chainsaw/sound/wwise/{stem}.sbnk.1.x64.en"
        ));
    }
    for rel in candidates {
        let hashes = hash_pak_path(&rel);
        for pak in &paks {
            if let Some(data) = read_entry_from_pak(pak, hashes) {
                return Some(data);
            }
        }
    }
    None
}

/// Verified `(trigger_id, leon_event_id, ada_event_id)` mappings from `ch_cha0_voice.sbnk`
/// matched against native Separate Ways Ada (`KindID = 380000`, `ao_cha8_voice.sbnk`).
/// See `docs/action-voice-RESEARCH.md`.
const ADA_VOICE_MAP: &[(u32, u32, u32)] = &[
    (97_476_465, 3_338_180_489, 1_810_645_825),
    (198_619_862, 2_867_335_418, 130_488_758),
    (225_445_278, 1_830_083_374, 3_988_952_834),
    (241_971_642, 1_327_437_210, 3_355_596_162),
    (245_185_356, 3_335_216_735, 4_221_062_435),
    (312_934_744, 3_629_514_342, 852_062_026),
    (316_149_529, 1_401_815_104, 1_395_138_324),
    (334_207_463, 351_831_192, 1_043_487_069),
    (419_213_464, 3_629_514_360, 852_062_036),
    (518_407_763, 2_480_865_422, 3_711_151_922),
    (544_654_109, 3_335_216_734, 4_221_062_434),
    (667_389_037, 1_124_773_542, 2_577_853_290),
    (712_466_065, 3_629_514_343, 852_062_027),
    (747_765_203, 354_424_697, 1_887_090_749),
    (788_245_862, 2_533_667_357, 2_750_806_545),
    (793_842_317, 2_867_335_397, 130_488_745),
    (821_638_833, 351_831_175, 1_043_487_043),
    (895_965_152, 766_308_436, 3_701_078_472),
    (903_120_636, 3_613_472_545, 1_143_648_749),
    (967_079_712, 3_015_419_564, 2_628_562_136),
    (988_011_787, 2_552_219_097, 2_401_234_173),
    (1_070_378_329, 3_335_216_705, 4_221_062_461),
    (1_131_008_639, 2_608_554_633, 284_793_869),
    (1_173_674_411, 2_826_996_600, 2_589_004_252),
    (1_415_438_227, 3_015_419_571, 2_628_562_119),
    (1_460_204_861, 3_338_180_502, 1_810_645_854),
    (1_773_445_295, 1_170_680_289, 1_342_998_181),
    (1_880_960_747, 2_635_665_353, 4_094_074_909),
    (2_003_669_359, 2_480_865_424, 3_711_151_916),
    (2_185_972_985, 2_608_113_479, 285_632_563),
    (2_235_125_024, 2_086_827_955, 4_112_627_087),
    (2_329_363_285, 3_437_297_362, 4_133_620_318),
    (2_409_006_636, 3_437_297_357, 4_133_620_289),
    (2_542_579_247, 2_480_865_423, 3_711_151_922),
    (2_793_847_304, 2_552_219_078, 2_401_234_146),
    (2_879_581_708, 3_015_419_565, 2_628_562_137),
    (3_136_955_154, 3_951_003_302, 1_261_206_202),
    (3_794_032_559, 3_366_271_455, 4_167_943_987),
    (3_894_467_164, 1_762_155_411, 4_166_347_671),
    (3_924_987_161, 4_031_944_723, 3_882_706_279),
    (4_009_049_180, 2_283_392_463, 1_443_680_595),
    (4_025_439_701, 2_867_335_396, 130_488_744),
    (4_083_469_745, 168_943_928, 1_545_543_244),
    (4_129_396_565, 1_943_198_381, 4_033_362_373),
    (4_260_546_771, 351_831_193, 1_043_487_069),
];

/// Verified `(trigger_id, leon_event_id, ashley_event_id)` mappings from `ch_cha0_voice.sbnk`
/// matched against live partner Ashley (`KindID = 200030`, `ch_cha1_voice.sbnk`).
const ASHLEY_VOICE_MAP: &[(u32, u32, u32)] = &[
    (198_619_862, 2_867_335_418, 2_351_796_005),
    (245_185_356, 3_335_216_735, 2_004_470_622),
    (312_934_744, 3_629_514_342, 759_030_433),
    (334_207_463, 351_831_192, 1_800_277_391),
    (419_213_464, 3_629_514_360, 759_030_463),
    (544_654_109, 3_335_216_734, 2_004_470_623),
    (712_466_065, 3_629_514_343, 759_030_432),
    (788_245_862, 2_533_667_357, 1_614_187_392),
    (793_842_317, 2_867_335_397, 2_351_796_026),
    (821_638_833, 351_831_175, 2_810_094_464),
    (903_120_636, 3_613_472_545, 3_103_173_410),
    (967_079_712, 3_015_419_564, 3_986_116_205),
    (988_011_787, 2_552_219_097, 1_539_215_078),
    (1_070_378_329, 3_335_216_705, 2_004_470_592),
    (1_131_008_639, 2_608_554_633, 958_208_072),
    (1_415_438_227, 3_015_419_571, 3_986_116_210),
    (1_773_445_295, 1_170_680_289, 4_142_894_696),
    (2_185_972_985, 2_608_113_479, 959_340_862),
    (2_235_125_024, 2_086_827_955, 1_096_982_626),
    (2_329_363_285, 3_437_297_362, 530_302_621),
    (2_409_006_636, 3_437_297_357, 530_302_594),
    (2_793_847_304, 2_552_219_078, 1_539_215_097),
    (3_794_032_559, 3_366_271_455, 1_292_699_254),
    (3_924_987_161, 4_031_944_723, 3_854_071_842),
    (4_009_049_180, 2_283_392_463, 4_056_778_478),
    (4_025_439_701, 2_867_335_396, 2_351_796_027),
    (4_260_546_771, 351_831_193, 2_810_094_494),
];

/// Semantic fallback `(trigger_id, leon_event_id, ashley_event_id)` mappings for the remaining
/// 34 active `ch_cha0_voice.sbnk` triggers that lack a same-ID counterpart in `ch_cha1_voice.sbnk`.
/// Grouped by verified gameplay tests (Spacebar/parry + continuous knife swings) and Leon WEM duration.
const ASHLEY_FALLBACK_MAP: &[(u32, u32, u32)] = &[
    // Short actions & Spacebar/parry (< 560ms): mapped to user-verified soft effort 2004470592 (299..418ms)
    (225_445_278, 1_830_083_374, 2_004_470_592),
    (316_149_529, 1_401_815_104, 2_004_470_592),
    (667_389_037, 1_124_773_542, 2_004_470_592),
    (802_057_294, 2_756_548_066, 2_004_470_592),
    (3_264_731_611, 1_640_479_118, 2_004_470_592),
    (4_083_469_745, 168_943_928, 2_004_470_592),
    // Continuous / follow-up knife swings (0x93df00xx): mapped to Ashley's 0xaae810xx combat effort family
    (518_407_763, 2_480_865_422, 2_351_796_027),
    (2_003_669_359, 2_480_865_424, 2_351_796_005),
    (2_542_579_247, 2_480_865_423, 2_351_796_026),
    // Medium actions & same-family 0xb3bba6xx sibling (650..1085ms)
    (97_476_465, 3_338_180_489, 759_030_432),
    (241_971_642, 1_327_437_210, 1_800_277_391),
    (349_362_017, 1_374_131_865, 3_103_173_410),
    (859_052_819, 3_823_369_443, 1_614_187_392),
    (1_601_259_079, 374_833_725, 1_800_277_391),
    (2_601_317_151, 374_833_698, 1_800_277_391),
    (2_879_581_708, 3_015_419_565, 3_986_116_205),
    (3_055_322_963, 3_823_369_443, 1_614_187_392),
    (3_894_467_164, 1_762_155_411, 3_103_173_410),
    // Heavy hit / stagger / struggle (1100..2100ms)
    (746_781_430, 712_309_594, 1_539_215_097),
    (1_173_674_411, 2_826_996_600, 1_539_215_097),
    (1_439_743_290, 582_461_872, 1_539_215_097),
    (1_460_204_861, 3_338_180_502, 1_539_215_078),
    (1_503_996_723, 189_170_020, 2_004_470_623),
    (1_880_960_747, 2_635_665_353, 1_539_215_078),
    (3_515_176_367, 2_755_697_922, 2_004_470_623),
    (4_129_396_565, 1_943_198_381, 2_004_470_623),
    (4_227_181_169, 3_526_512_095, 1_539_215_078),
    // Long fall / knockdown / death (> 2300ms)
    (698_755_883, 2_616_879_467, 4_142_894_696),
    (747_765_203, 354_424_697, 530_302_594),
    (895_965_152, 766_308_436, 530_302_594),
    (2_163_805_484, 3_824_505_424, 530_302_594),
    (2_348_331_568, 1_559_576_480, 530_302_594),
    (3_072_396_392, 735_982_489, 4_142_894_696),
    (3_136_955_154, 3_951_003_302, 530_302_594),
];

fn lookup_target_event(
    preset: ActionVoicePreset,
    trigger_id: u32,
    current_event_id: u32,
) -> Option<u32> {
    let tables: &[&[(u32, u32, u32)]] = match preset {
        ActionVoicePreset::Original => return None,
        ActionVoicePreset::Ada => &[ADA_VOICE_MAP],
        ActionVoicePreset::Ashley => &[ASHLEY_VOICE_MAP, ASHLEY_FALLBACK_MAP],
    };
    tables
        .iter()
        .flat_map(|t| t.iter())
        .find(|&&(tid, leon_eid, _)| tid == trigger_id && leon_eid == current_event_id)
        .map(|&(_, _, target_eid)| target_eid)
}

pub(super) struct ActionVoiceMethods {
    control_target: Option<Method>,
    context_kind: Method,
    context_body: Method,
    go_get_component: Method,
    loaded: Field,
    all_groups: Field,
    group_count: Method,
    group_item: Method,
    group_bank: Method,
    group_triggers: Method,
    holder_path: Method,
    trigger_count: Method,
    trigger_item: Method,
    trigger_id: Field,
    event_id: Field,
    muted: Field,
    string_length: Method,
    string_char: Method,
    resource_language: Option<Method>,
    wwise_api: Option<WwiseBankApi>,
}

impl ActionVoiceMethods {
    pub(super) fn resolve(api: Api) -> Option<Self> {
        let method = |ty, name, ret, params| api.method(ty, name, ret, params).ok();
        Some(Self {
            control_target: method(CHARACTER_MANAGER, c"getControlTarget", CHARACTER_CONTEXT, 1),
            context_kind: method(
                CHARACTER_CONTEXT,
                c"get_KindID",
                c"chainsaw.CharacterKindID",
                0,
            )?,
            context_body: method(CHARACTER_CONTEXT, c"get_BodyGameObject", VIA_GAME_OBJECT, 0)?,
            go_get_component: method(
                VIA_GAME_OBJECT,
                c"getComponent(System.Type)",
                VIA_COMPONENT,
                1,
            )?,
            loaded: api.field(SOUND_CONTAINER, c"_LoadedData", c"System.Boolean")?,
            all_groups: api.field(
                SOUND_CONTAINER,
                c"<AllTriggerInfoListData>k__BackingField",
                GROUP_LIST,
            )?,
            group_count: method(GROUP_LIST, c"get_Count", c"System.Int32", 0)?,
            group_item: method(GROUP_LIST, c"get_Item(System.Int32)", GROUP_DATA, 1)?,
            group_bank: method(GROUP_DATA, c"get_Bank", BANK_HOLDER, 0)?,
            group_triggers: method(GROUP_DATA, c"get_TriggerInfoList", TRIGGER_LIST, 0)?,
            holder_path: method(RESOURCE_HOLDER, c"get_ResourcePath", SYSTEM_STRING, 0)?,
            trigger_count: method(TRIGGER_LIST, c"get_Count", c"System.Int32", 0)?,
            trigger_item: method(TRIGGER_LIST, c"get_Item(System.Int32)", TRIGGER_INFO, 1)?,
            trigger_id: api.field(TRIGGER_INFO, c"_TriggerId", c"System.UInt32")?,
            event_id: api.field(TRIGGER_INFO, c"_EventId", c"System.UInt32")?,
            muted: api.field(TRIGGER_INFO, c"_Mute", c"System.Boolean")?,
            string_length: method(SYSTEM_STRING, c"get_Length", c"System.Int32", 0)?,
            string_char: method(SYSTEM_STRING, c"get_Chars(System.Int32)", c"System.Char", 1)?,
            resource_language: method(RESOURCE_MANAGER, c"get_Language", c"via.Language", 0),
            wwise_api: WwiseBankApi::resolve(),
        })
    }
}

struct RemappedRow {
    row: RetainedObject,
    original_event: u32,
    applied_event: u32,
}

struct AppliedVoice {
    container_addr: usize,
    preset: ActionVoicePreset,
    remapped: Vec<RemappedRow>,
}

#[derive(Default)]
pub(crate) struct ActionVoiceState {
    applied: Option<AppliedVoice>,
    owned_banks: HashMap<ActionVoicePreset, Vec<OwnedWwiseBank>>,
    failed: Option<(usize, ActionVoicePreset)>,
}

impl ActionVoiceState {
    pub(crate) fn is_overridden(&self) -> bool {
        self.applied.is_some() || !self.owned_banks.is_empty()
    }

    pub(crate) fn clear(&mut self) {
        self.applied = None;
        self.owned_banks.clear();
        self.failed = None;
    }

    fn restore_rows(&mut self, api: Api, event_id_field: Field) -> usize {
        let Some(applied) = self.applied.take() else {
            return 0;
        };
        let mut restored = 0usize;
        for item in &applied.remapped {
            if api
                .i32_field(event_id_field, item.row.get())
                .map(|id| id as u32)
                == Some(item.applied_event)
                && api
                    .set_i32_field(event_id_field, item.row.get(), item.original_event as i32)
                    .is_some()
            {
                restored += 1;
            }
        }
        restored
    }
}

impl Game {
    pub(super) fn sync_action_voice(
        &self,
        api: Api,
        state: &mut super::GameState,
        base_player: Object,
        preset: ActionVoicePreset,
    ) {
        let Some(methods) = self.action_voice.as_ref() else {
            return;
        };

        if preset == ActionVoicePreset::Original {
            let restored = state.action_voice.restore_rows(api, methods.event_id);
            let had_banks = !state.action_voice.owned_banks.is_empty();
            state.action_voice.owned_banks.clear();
            state.action_voice.failed = None;
            if restored > 0 || had_banks {
                api.log_str(&format!(
                    "ActionVoice: restored {restored} voice trigger(s) to Original."
                ));
            }
            return;
        }

        let active_target = methods
            .control_target
            .and_then(|m| {
                let manager = api.singleton(CHARACTER_MANAGER)?;
                api.object_with_i32(m, manager, 0)
            })
            .unwrap_or(base_player);

        let kind = api
            .integer(methods.context_kind, active_target)
            .map(|k| k as u32);
        if kind != Some(LEON_KIND_ID) {
            // Do not remap non-Leon characters (e.g. native playable Ada / Ashley).
            if state.action_voice.applied.is_some() {
                state.action_voice.restore_rows(api, methods.event_id);
            }
            return;
        }

        let Some(body) = api.object(methods.context_body, active_target) else {
            return;
        };
        let Some(container_ty) = api.runtime_type(SOUND_PLAYER_CONTAINER) else {
            return;
        };
        let Some(container) = api.object_with_object(methods.go_get_component, body, container_ty)
        else {
            return;
        };
        if api.bool_field(methods.loaded, container) != Some(true) {
            return;
        }

        let container_addr = container.addr();
        if state
            .action_voice
            .applied
            .as_ref()
            .is_some_and(|a| a.container_addr == container_addr && a.preset == preset)
        {
            return;
        }
        if state.action_voice.failed == Some((container_addr, preset)) {
            return;
        }

        // Switching preset or container: restore previous owned rows first.
        if state.action_voice.applied.is_some() {
            state.action_voice.restore_rows(api, methods.event_id);
        }

        // Unload owned Wwise banks for any other preset when switching presets.
        state.action_voice.owned_banks.retain(|&p, _| p == preset);

        // Load target Wwise soundbanks directly from RE4R PAKs via AK::SoundEngine::LoadBankMemoryCopy.
        if !state.action_voice.owned_banks.contains_key(&preset) {
            let Some(wwise) = methods.wwise_api else {
                api.log(c"ActionVoice: Wwise LoadBankMemoryCopy/UnloadBank exports unavailable.");
                state.action_voice.failed = Some((container_addr, preset));
                return;
            };
            let Some(game_dir) = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(Path::to_path_buf))
            else {
                api.log(c"ActionVoice: failed to locate game directory.");
                state.action_voice.failed = Some((container_addr, preset));
                return;
            };
            let lang_id = methods
                .resource_language
                .and_then(|m| {
                    api.resource_manager_object()
                        .and_then(|rm| api.integer(m, rm))
                })
                .unwrap_or(1);
            let lang = language_suffix(lang_id);

            let mut loaded = Vec::new();
            for &stem in bank_stems_for(preset) {
                let Some(bytes) = read_sbnk_from_game_paks(&game_dir, stem, lang) else {
                    api.log_str(&format!(
                        "ActionVoice: failed to read {stem}.sbnk ({lang}) from game PAKs."
                    ));
                    state.action_voice.failed = Some((container_addr, preset));
                    return;
                };
                let Ok(size) = u32::try_from(bytes.len()) else {
                    state.action_voice.failed = Some((container_addr, preset));
                    return;
                };
                let mut bank_id: u32 = 0;
                let ak_res =
                    unsafe { (wwise.load_memory_copy)(bytes.as_ptr().cast(), size, &mut bank_id) };
                if ak_res == AK_SUCCESS {
                    loaded.push(OwnedWwiseBank {
                        bank_id,
                        unload: wwise.unload_by_id,
                    });
                } else if ak_res == AK_BANK_ALREADY_LOADED {
                    // Already owned by the game (e.g. partner Ashley in scene); do not unload it.
                } else {
                    api.log_str(&format!(
                        "ActionVoice: AK::LoadBankMemoryCopy failed for {stem} (AKRESULT={ak_res})."
                    ));
                    state.action_voice.failed = Some((container_addr, preset));
                    return;
                }
            }
            state.action_voice.owned_banks.insert(preset, loaded);
        }

        let Some(groups) = api.object_field(methods.all_groups, container) else {
            state.action_voice.failed = Some((container_addr, preset));
            return;
        };
        let Some(group_count) = api.integer(methods.group_count, groups) else {
            state.action_voice.failed = Some((container_addr, preset));
            return;
        };
        if !(0..=MAX_GROUPS).contains(&group_count) {
            state.action_voice.failed = Some((container_addr, preset));
            return;
        }

        let mut remapped = Vec::new();
        for g_idx in 0..group_count {
            let Some(group) = api.object_with_i32(methods.group_item, groups, g_idx) else {
                continue;
            };
            let Some(bank) = api.object(methods.group_bank, group) else {
                continue;
            };
            let Some(path_obj) = api.object(methods.holder_path, bank) else {
                continue;
            };
            let Some(path_str) =
                api.string_value(methods.string_length, methods.string_char, path_obj)
            else {
                continue;
            };
            if !path_str
                .to_ascii_lowercase()
                .ends_with(LEON_VOICE_BANK_SUFFIX)
            {
                continue;
            }
            let Some(triggers) = api.object(methods.group_triggers, group) else {
                continue;
            };
            let Some(trigger_count) = api.integer(methods.trigger_count, triggers) else {
                continue;
            };
            if !(0..=MAX_TRIGGERS).contains(&trigger_count) {
                continue;
            }
            for t_idx in 0..trigger_count {
                let Some(row) = api.object_with_i32(methods.trigger_item, triggers, t_idx) else {
                    continue;
                };
                if api.bool_field(methods.muted, row) != Some(false) {
                    continue;
                }
                let Some(tid) = api.i32_field(methods.trigger_id, row).map(|v| v as u32) else {
                    continue;
                };
                let Some(eid) = api.i32_field(methods.event_id, row).map(|v| v as u32) else {
                    continue;
                };
                let Some(target_eid) = lookup_target_event(preset, tid, eid) else {
                    continue;
                };
                let Some(retained) = api.retain(row) else {
                    continue;
                };
                if api
                    .set_i32_field(methods.event_id, row, target_eid as i32)
                    .is_some()
                {
                    remapped.push(RemappedRow {
                        row: retained,
                        original_event: eid,
                        applied_event: target_eid,
                    });
                }
            }
        }

        if remapped.is_empty() {
            state.action_voice.failed = Some((container_addr, preset));
            api.log_str(&format!(
                "ActionVoice: no matching Leon voice triggers found for {}.",
                preset.label()
            ));
            return;
        }

        let count = remapped.len();
        let bank_count = state
            .action_voice
            .owned_banks
            .get(&preset)
            .map_or(0, Vec::len);
        state.action_voice.applied = Some(AppliedVoice {
            container_addr,
            preset,
            remapped,
        });
        state.action_voice.failed = None;
        api.log_str(&format!(
            "ActionVoice: remapped {count} Leon voice trigger(s) to {} ({bank_count} Wwise bank(s) loaded).",
            preset.label()
        ));
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn ada_voice_map_is_well_formed_and_contains_verified_triggers() {
        assert_eq!(ADA_VOICE_MAP.len(), 45);
        let mut seen = HashSet::new();
        for &(tid, leon_eid, ada_eid) in ADA_VOICE_MAP {
            assert!(tid != 0 && tid != u32::MAX);
            assert!(leon_eid != 0 && leon_eid != u32::MAX);
            assert!(ada_eid != 0 && ada_eid != u32::MAX);
            assert!(seen.insert(tid), "duplicate Ada trigger_id {tid}");
        }
        // All 4 handoff-verified triggers from docs/action-voice-RESEARCH.md
        assert_eq!(
            lookup_target_event(ActionVoicePreset::Ada, 518_407_763, 2_480_865_422),
            Some(3_711_151_922)
        );
        assert_eq!(
            lookup_target_event(ActionVoicePreset::Ada, 4_025_439_701, 2_867_335_396),
            Some(130_488_744)
        );
        assert_eq!(
            lookup_target_event(ActionVoicePreset::Ada, 793_842_317, 2_867_335_397),
            Some(130_488_745)
        );
        assert_eq!(
            lookup_target_event(ActionVoicePreset::Ada, 2_235_125_024, 2_086_827_955),
            Some(4_112_627_087)
        );
        // Mismatched source event or Original preset must not remap
        assert_eq!(
            lookup_target_event(ActionVoicePreset::Ada, 4_025_439_701, 999),
            None
        );
        assert_eq!(
            lookup_target_event(ActionVoicePreset::Original, 4_025_439_701, 2_867_335_396),
            None
        );
    }

    #[test]
    fn ashley_voice_map_is_well_formed_and_contains_verified_triggers() {
        assert_eq!(ASHLEY_VOICE_MAP.len(), 27);
        assert_eq!(ASHLEY_FALLBACK_MAP.len(), 34);
        let mut seen = HashSet::new();
        for &(tid, leon_eid, ash_eid) in ASHLEY_VOICE_MAP.iter().chain(ASHLEY_FALLBACK_MAP.iter()) {
            assert!(tid != 0 && tid != u32::MAX);
            assert!(leon_eid != 0 && leon_eid != u32::MAX);
            assert!(ash_eid != 0 && ash_eid != u32::MAX);
            assert!(seen.insert(tid), "duplicate Ashley trigger_id {tid}");
        }
        assert_eq!(seen.len(), 61);
        assert_eq!(
            lookup_target_event(ActionVoicePreset::Ashley, 4_025_439_701, 2_867_335_396),
            Some(2_351_796_027)
        );
        assert_eq!(
            lookup_target_event(ActionVoicePreset::Ashley, 793_842_317, 2_867_335_397),
            Some(2_351_796_026)
        );
        assert_eq!(
            lookup_target_event(ActionVoicePreset::Ashley, 2_235_125_024, 2_086_827_955),
            Some(1_096_982_626)
        );
        // Verified semantic fallbacks: Spacebar action + continuous knife swing
        assert_eq!(
            lookup_target_event(ActionVoicePreset::Ashley, 316_149_529, 1_401_815_104),
            Some(2_004_470_592)
        );
        assert_eq!(
            lookup_target_event(ActionVoicePreset::Ashley, 518_407_763, 2_480_865_422),
            Some(2_351_796_027)
        );
    }

    #[test]
    fn pak_path_hash_matches_verified_mc_chi4_vo_entry() {
        assert_eq!(
            hash_pak_path("natives/stm/_chainsaw/sound/wwise/mc_chi4_vo.sbnk.1.x64.en"),
            (0x87eb_d7c6, 0x6032_45aa)
        );
        assert_eq!(language_suffix(0), "ja");
        assert_eq!(language_suffix(1), "en");
        assert_eq!(language_suffix(13), "zhcn");
        assert_eq!(language_suffix(99), "en");
    }
}
