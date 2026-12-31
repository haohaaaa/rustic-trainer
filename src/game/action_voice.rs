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
use crate::config::{ActionVoiceLanguage, ActionVoicePreset};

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

/// Localized Wwise `.sbnk` stems for Leon's own combat/effort/breathing and emote voice banks.
/// Used when replacing Leon's voice language in place without switching voice character.
const LEON_BANK_STEMS: [&str; 4] = [
    "ch_cha0_voice_media",
    "ch_cha0_voice",
    "ch_cha0_voice_emo_media",
    "ch_cha0_voice_emo",
];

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
pub(super) struct WwiseBankApi {
    load_memory_copy: LoadBankMemoryCopyFn,
    unload_by_id: UnloadBankByIdFn,
}

impl WwiseBankApi {
    pub(super) fn resolve() -> Option<Self> {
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

    pub(super) fn load_synthetic(self, bytes: &[u8]) -> Result<OwnedWwiseBank, i32> {
        let size = u32::try_from(bytes.len()).expect("bounded PAK bank size");
        let mut bank_id = 0;
        let result = unsafe { (self.load_memory_copy)(bytes.as_ptr().cast(), size, &mut bank_id) };
        if result != AK_SUCCESS {
            return Err(result);
        }
        Ok(OwnedWwiseBank {
            bank_id,
            unload: self.unload_by_id,
        })
    }
}

pub(super) struct OwnedWwiseBank {
    bank_id: u32,
    unload: UnloadBankByIdFn,
}

impl OwnedWwiseBank {
    pub(super) fn unload(&mut self) -> i32 {
        let id = std::mem::take(&mut self.bank_id);
        if id == 0 {
            return AK_SUCCESS;
        }
        unsafe { (self.unload)(id, ptr::null()) }
    }
}

impl Drop for OwnedWwiseBank {
    fn drop(&mut self) {
        self.unload();
    }
}

struct ReplacedGameBank {
    bank_id: u32,
    original_lang: String,
    stem: &'static str,
    game_dir: PathBuf,
    load_memory_copy: LoadBankMemoryCopyFn,
    unload: UnloadBankByIdFn,
}

impl Drop for ReplacedGameBank {
    fn drop(&mut self) {
        if self.bank_id == 0 {
            return;
        }
        unsafe {
            (self.unload)(self.bank_id, ptr::null());
        }
        if let Some(bytes) =
            read_sbnk_from_game_paks(&self.game_dir, self.stem, &self.original_lang)
            && let Ok(size) = u32::try_from(bytes.len())
        {
            let mut restored_id: u32 = 0;
            unsafe {
                (self.load_memory_copy)(bytes.as_ptr().cast(), size, &mut restored_id);
            }
        }
    }
}

fn read_sbnk_bank_id(bytes: &[u8]) -> Option<u32> {
    if bytes.len() < 16 || &bytes[0..4] != b"BKHD" {
        return None;
    }
    Some(u32::from_le_bytes(bytes[12..16].try_into().ok()?))
}

fn bank_stems_for(preset: ActionVoicePreset) -> &'static [&'static str] {
    match preset {
        ActionVoicePreset::Original => &LEON_BANK_STEMS,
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

fn read_pak_table(file: &mut File) -> Option<Vec<u8>> {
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
    Some(table)
}

fn pak_entry_hashes(entry: &[u8; PAK_ENTRY_SIZE]) -> (u32, u32) {
    (
        u32::from_le_bytes(entry[0..4].try_into().unwrap()),
        u32::from_le_bytes(entry[4..8].try_into().unwrap()),
    )
}

fn read_pak_payload(file: &mut File, entry: &[u8; PAK_ENTRY_SIZE]) -> Option<Vec<u8>> {
    let offset = u64::from_le_bytes(entry[8..16].try_into().ok()?);
    let comp_size = u64::from_le_bytes(entry[16..24].try_into().ok()?) as usize;
    let uncomp_size = u64::from_le_bytes(entry[24..32].try_into().ok()?) as usize;
    let flags = u64::from_le_bytes(entry[32..40].try_into().ok()?);
    if (flags >> 16) & 0xff != 0
        || comp_size == 0
        || comp_size > MAX_BANK_BYTES
        || uncomp_size > MAX_BANK_BYTES
    {
        return None;
    }
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut raw = vec![0u8; comp_size];
    file.read_exact(&mut raw).ok()?;
    match flags & 0xf {
        0 => Some(raw),
        2 => {
            let mut decoder = ruzstd::decoding::StreamingDecoder::new(raw.as_slice()).ok()?;
            let mut out = Vec::with_capacity(uncomp_size);
            decoder.read_to_end(&mut out).ok()?;
            Some(out)
        }
        _ => None,
    }
}

fn read_entry_from_pak(pak_path: &Path, target_hashes: (u32, u32)) -> Option<Vec<u8>> {
    let mut file = File::open(pak_path).ok()?;
    let table = read_pak_table(&mut file)?;
    let entry = table
        .as_chunks::<PAK_ENTRY_SIZE>()
        .0
        .iter()
        .find(|entry| pak_entry_hashes(entry) == target_hashes)?;
    read_pak_payload(&mut file, entry)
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
            if let Some(data) = read_entry_from_pak(pak, hashes)
                && read_sbnk_bank_id(&data).is_some()
            {
                return Some(data);
            }
        }
    }
    None
}

pub(super) fn read_dialogue_bank(
    game_dir: &Path,
    stem: &str,
    lang: &str,
    id_base: u32,
) -> Option<(Vec<u8>, HashMap<u32, u32>)> {
    let paks = collect_pak_paths(game_dir);
    let read = |path: String| {
        let hashes = hash_pak_path(&path);
        paks.iter().find_map(|pak| read_entry_from_pak(pak, hashes))
    };
    let path = format!("_chainsaw/sound/wwise/{stem}");
    let bank = read(format!("natives/stm/{path}.sbnk.1.x64.{lang}"))?;
    let index = read(format!("natives/stm/{path}.spck.1.x64.{lang}"))?;
    let stream = read(format!("natives/stm/streaming/{path}.spck.1.x64.{lang}"))?;
    build_dialogue_bank(&bank, &index, &stream, id_base, |_| true)
}

#[derive(Default)]
pub(super) struct DialogueBankFiles {
    bank: Vec<u8>,
    index: Vec<u8>,
    stream: Vec<u8>,
}

impl DialogueBankFiles {
    pub(super) fn synthesize(
        &self,
        id_base: u32,
        select: impl Fn(u32) -> bool,
    ) -> Option<(Vec<u8>, HashMap<u32, u32>)> {
        build_dialogue_bank(&self.bank, &self.index, &self.stream, id_base, select)
    }
}

pub(super) fn read_scene_dialogue_banks(
    game_dir: &Path,
    stems: &[String],
    lang: &str,
) -> Vec<(usize, DialogueBankFiles)> {
    let mut wanted = HashMap::new();
    for (scene, stem) in stems.iter().enumerate() {
        let path = format!("_chainsaw/sound/wwise/{stem}");
        for (part, name) in [
            format!("natives/stm/{path}.sbnk.1.x64.{lang}"),
            format!("natives/stm/{path}.spck.1.x64.{lang}"),
            format!("natives/stm/streaming/{path}.spck.1.x64.{lang}"),
        ]
        .into_iter()
        .enumerate()
        {
            wanted.insert(hash_pak_path(&name), (scene, part));
        }
    }

    let mut files = std::collections::BTreeMap::<usize, DialogueBankFiles>::new();
    for path in collect_pak_paths(game_dir) {
        let Ok(mut file) = File::open(path) else {
            continue;
        };
        let Some(table) = read_pak_table(&mut file) else {
            continue;
        };
        for entry in table.as_chunks::<PAK_ENTRY_SIZE>().0 {
            let hashes = pak_entry_hashes(entry);
            let Some(&(scene, part)) = wanted.get(&hashes) else {
                continue;
            };
            if let Some(bytes) = read_pak_payload(&mut file, entry) {
                let parts = files.entry(scene).or_default();
                *[&mut parts.bank, &mut parts.index, &mut parts.stream][part] = bytes;
                wanted.remove(&hashes);
            }
        }
    }
    files
        .into_iter()
        .filter(|(_, files)| !files.bank.is_empty())
        .collect()
}

fn build_spck_stream_map(spck_index: &[u8]) -> Option<HashMap<u32, (usize, usize)>> {
    if spck_index.len() < 28 || &spck_index[0..4] != b"AKPK" {
        return None;
    }
    let lang_sz = u32::from_le_bytes(spck_index[12..16].try_into().ok()?) as usize;
    let bank_sz = u32::from_le_bytes(spck_index[16..20].try_into().ok()?) as usize;
    let stream_off = 28usize.checked_add(lang_sz)?.checked_add(bank_sz)?;
    if stream_off + 4 > spck_index.len() {
        return None;
    }
    let count =
        u32::from_le_bytes(spck_index[stream_off..stream_off + 4].try_into().ok()?) as usize;
    let mut map = HashMap::with_capacity(count);
    for i in 0..count {
        let e = stream_off + 4 + i * 20;
        if e + 20 > spck_index.len() {
            break;
        }
        let fid = u32::from_le_bytes(spck_index[e..e + 4].try_into().ok()?);
        let blk = u32::from_le_bytes(spck_index[e + 4..e + 8].try_into().ok()?) as usize;
        let fsz = u32::from_le_bytes(spck_index[e + 8..e + 12].try_into().ok()?) as usize;
        let start = u32::from_le_bytes(spck_index[e + 12..e + 16].try_into().ok()?) as usize;
        if let Some(byte_off) = start.checked_mul(blk) {
            map.insert(fid, (byte_off, fsz));
        }
    }
    Some(map)
}

fn wwise_node_routing(node: &[u8], start: usize) -> Option<(usize, u32, u32)> {
    // Wwise v140 NodeBaseParams starts with variable-sized effect and metadata lists.
    let effects = usize::from(*node.get(start + 1)?);
    let metadata = start + 2 + usize::from(effects > 0) + effects * 7;
    let metadata_count = usize::from(*node.get(metadata + 1)?);
    let bus_offset = metadata + 3 + metadata_count * 6;
    let bus = u32::from_le_bytes(node.get(bus_offset..bus_offset + 4)?.try_into().ok()?);
    let parent = u32::from_le_bytes(node.get(bus_offset + 4..bus_offset + 8)?.try_into().ok()?);
    Some((bus_offset, bus, parent))
}

fn sound_output_bus(sound: &[u8], objects: &HashMap<u32, (u8, &[u8])>) -> Option<(usize, u32)> {
    // Codec sources have no plugin parameters between AkBankSourceData and NodeBaseParams.
    if sound.get(4)? & 0xf != 1 {
        return None;
    }
    let (offset, bus, mut parent) = wwise_node_routing(sound, 18)?;
    if bus != 0 {
        return Some((offset, bus));
    }
    // The cloned sound has a new ID and its parent's child list names the original sound.
    // Resolve the authored bus so the clone still passes through the game's Voice RTPC.
    for _ in 0..16 {
        let &(kind, mixer) = objects.get(&parent)?;
        if kind != 7 {
            return None;
        }
        let (_, bus, next) = wwise_node_routing(mixer, 4)?;
        if bus != 0 {
            return Some((offset, bus));
        }
        parent = next;
    }
    None
}

/// Clones events with one Play action and a supported codec source into a Wwise v140 bank.
/// The bank embeds and deduplicates their complete media and explicitly routes each cloned sound.
fn build_dialogue_bank(
    bnk: &[u8],
    spck_index: &[u8],
    spck_stream: &[u8],
    id_base: u32,
    select: impl Fn(u32) -> bool,
) -> Option<(Vec<u8>, HashMap<u32, u32>)> {
    let stream_map = build_spck_stream_map(spck_index).unwrap_or_default();
    let mut embedded_map = HashMap::new();
    let mut embedded_media = &[][..];
    let mut bkhd_body: Option<&[u8]> = None;
    let mut objs: HashMap<u32, (u8, &[u8])> = HashMap::new();
    let mut event_ids = Vec::new();
    let mut pos = 0usize;
    while pos + 8 <= bnk.len() {
        let tag = &bnk[pos..pos + 4];
        let sz = u32::from_le_bytes(bnk[pos + 4..pos + 8].try_into().ok()?) as usize;
        if pos + 8 + sz > bnk.len() {
            break;
        }
        let body = &bnk[pos + 8..pos + 8 + sz];
        if tag == b"BKHD" {
            bkhd_body = Some(body);
        } else if tag == b"DIDX" {
            for entry in body.as_chunks::<12>().0 {
                let id = u32::from_le_bytes(entry[0..4].try_into().ok()?);
                let offset = u32::from_le_bytes(entry[4..8].try_into().ok()?) as usize;
                let size = u32::from_le_bytes(entry[8..12].try_into().ok()?) as usize;
                embedded_map.insert(id, (offset, size));
            }
        } else if tag == b"DATA" {
            embedded_media = body;
        } else if tag == b"HIRC" && body.len() >= 4 {
            let n = u32::from_le_bytes(body[0..4].try_into().ok()?) as usize;
            let mut p = 4usize;
            for _ in 0..n {
                if p + 5 > body.len() {
                    break;
                }
                let otype = body[p];
                let olen = u32::from_le_bytes(body[p + 1..p + 5].try_into().ok()?) as usize;
                if p + 5 + olen > body.len() || olen < 4 {
                    break;
                }
                let oid = u32::from_le_bytes(body[p + 5..p + 9].try_into().ok()?);
                if otype == 4 && select(oid) {
                    event_ids.push(oid);
                }
                objs.insert(oid, (otype, &body[p + 5..p + 5 + olen]));
                p += 5 + olen;
            }
        }
        pos += 8 + sz;
    }

    let bkhd_src = bkhd_body?;
    if bkhd_src.len() < 12
        || bkhd_src[..4] != 140u32.to_le_bytes()
        || id_base & 0x0007_ffff != 0
        || event_ids.len() > 0x10000
    {
        return None;
    }
    let synth_bank_id = id_base | 1;
    let mut next_sound_id = id_base | 0x0001_0000;
    let mut next_action_id = id_base | 0x0002_0000;
    let mut next_event_id = id_base | 0x0003_0000;
    let mut next_media_id = id_base | 0x0004_0000;

    let mut didx_entries: Vec<(u32, u32, u32)> = Vec::new();
    let mut media_offsets: HashMap<u32, (u32, u32)> = HashMap::new();
    let mut data_buf: Vec<u8> = Vec::new();
    let mut hirc_items: Vec<(u8, Vec<u8>)> = Vec::new();
    let mut event_map: HashMap<u32, u32> = HashMap::new();

    for orig_event_id in event_ids {
        let Some(&(ev_type, ev_data)) = objs.get(&orig_event_id) else {
            continue;
        };
        if ev_type != 4 || ev_data.len() < 9 || ev_data[4] != 1 {
            continue;
        }
        let Ok(action_bytes) = ev_data[5..9].try_into() else {
            continue;
        };
        let orig_action_id = u32::from_le_bytes(action_bytes);
        let Some(&(act_type, act_data)) = objs.get(&orig_action_id) else {
            continue;
        };
        if act_type != 3 || act_data.len() < 18 || act_data[4..6] != 0x0403u16.to_le_bytes() {
            continue;
        }
        let Ok(sound_bytes) = act_data[6..10].try_into() else {
            continue;
        };
        let orig_sound_id = u32::from_le_bytes(sound_bytes);
        let Some(&(snd_type, snd_data)) = objs.get(&orig_sound_id) else {
            continue;
        };
        if snd_type != 2 || snd_data.len() < 17 || snd_data[8] > 2 {
            continue;
        }
        // Leave the original event in use if its output routing cannot be resolved.
        let Some((bus_offset, bus)) = sound_output_bus(snd_data, &objs) else {
            continue;
        };
        let Ok(src_bytes) = snd_data[9..13].try_into() else {
            continue;
        };
        let source_id = u32::from_le_bytes(src_bytes);
        let (media, offsets) = if snd_data[8] == 0 {
            (embedded_media, &embedded_map)
        } else {
            // Prefetched streams also need the full WEM, not the prefix in DATA.
            (spck_stream, &stream_map)
        };
        let Some(&(wem_off, wem_sz)) = offsets.get(&source_id) else {
            continue;
        };
        let Some(wem_end) = wem_off.checked_add(wem_sz) else {
            continue;
        };
        if wem_end > media.len() || wem_sz == 0 {
            continue;
        }

        let (media_id, media_len) = *media_offsets.entry(source_id).or_insert_with(|| {
            let pad = (16 - (data_buf.len() % 16)) % 16;
            data_buf.resize(data_buf.len() + pad, 0);
            let rel_off = data_buf.len() as u32;
            data_buf.extend_from_slice(&media[wem_off..wem_end]);
            let len_u32 = wem_sz as u32;
            let media_id = next_media_id;
            next_media_id += 1;
            didx_entries.push((media_id, rel_off, len_u32));
            (media_id, len_u32)
        });

        let synth_sound_id = next_sound_id;
        let synth_action_id = next_action_id;
        let synth_event_id = next_event_id;
        next_sound_id = next_sound_id.wrapping_add(1);
        next_action_id = next_action_id.wrapping_add(1);
        next_event_id = next_event_id.wrapping_add(1);

        let mut new_snd = snd_data.to_vec();
        new_snd[0..4].copy_from_slice(&synth_sound_id.to_le_bytes());
        new_snd[8] = 0; // Use the full embedded WEM.
        new_snd[9..13].copy_from_slice(&media_id.to_le_bytes());
        new_snd[13..17].copy_from_slice(&media_len.to_le_bytes());
        new_snd[bus_offset..bus_offset + 4].copy_from_slice(&bus.to_le_bytes());

        let mut new_act = act_data.to_vec();
        new_act[0..4].copy_from_slice(&synth_action_id.to_le_bytes());
        new_act[6..10].copy_from_slice(&synth_sound_id.to_le_bytes());
        new_act[14..18].copy_from_slice(&synth_bank_id.to_le_bytes());

        let mut new_ev = ev_data.to_vec();
        new_ev[0..4].copy_from_slice(&synth_event_id.to_le_bytes());
        new_ev[5..9].copy_from_slice(&synth_action_id.to_le_bytes());

        hirc_items.push((2u8, new_snd));
        hirc_items.push((3u8, new_act));
        hirc_items.push((4u8, new_ev));
        event_map.insert(orig_event_id, synth_event_id);
    }

    if event_map.is_empty() {
        return None;
    }

    didx_entries.sort_unstable_by_key(|&(id, _, _)| id);

    let mut new_bkhd = bkhd_src.to_vec();
    new_bkhd[4..8].copy_from_slice(&synth_bank_id.to_le_bytes());
    new_bkhd[8..12].copy_from_slice(&0u32.to_le_bytes()); // neutral/SFX langId

    let mut didx = Vec::with_capacity(didx_entries.len() * 12);
    for (sid, off, len) in didx_entries {
        didx.extend_from_slice(&sid.to_le_bytes());
        didx.extend_from_slice(&off.to_le_bytes());
        didx.extend_from_slice(&len.to_le_bytes());
    }

    let mut hirc = Vec::with_capacity(4 + hirc_items.len() * 32);
    hirc.extend_from_slice(&(hirc_items.len() as u32).to_le_bytes());
    for (otype, data) in hirc_items {
        hirc.push(otype);
        hirc.extend_from_slice(&(data.len() as u32).to_le_bytes());
        hirc.extend_from_slice(&data);
    }

    let mut out = Vec::with_capacity(64 + didx.len() + data_buf.len() + hirc.len());
    for (tag, body) in [
        (b"BKHD", new_bkhd.as_slice()),
        (b"DIDX", didx.as_slice()),
        (b"DATA", data_buf.as_slice()),
        (b"HIRC", hirc.as_slice()),
    ] {
        out.extend_from_slice(tag);
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(body);
    }
    Some((out, event_map))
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
    pub(super) fn reset(&self, api: Api, state: &mut ActionVoiceState) {
        let overridden = state.is_overridden();
        let restored = state.restore_rows(api, self.event_id);
        state.clear();
        if overridden {
            api.log_str(&format!(
                "ActionVoice: restored {restored} voice trigger(s) and released action banks."
            ));
        }
    }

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
    owned_banks: HashMap<(ActionVoicePreset, String), Vec<OwnedWwiseBank>>,
    replaced_banks: HashMap<(ActionVoicePreset, String), Vec<ReplacedGameBank>>,
    failed: Option<(usize, ActionVoicePreset, ActionVoiceLanguage, String)>,
}

impl ActionVoiceState {
    pub(crate) fn is_overridden(&self) -> bool {
        self.applied.is_some() || !self.owned_banks.is_empty() || !self.replaced_banks.is_empty()
    }

    fn clear(&mut self) {
        self.applied = None;
        self.owned_banks.clear();
        self.replaced_banks.clear();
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
        lang_override: ActionVoiceLanguage,
    ) {
        let Some(methods) = self.action_voice.as_ref() else {
            return;
        };

        if preset == ActionVoicePreset::Original && lang_override == ActionVoiceLanguage::Game {
            methods.reset(api, &mut state.action_voice);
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
            methods.reset(api, &mut state.action_voice);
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

        let game_lang_id = methods
            .resource_language
            .and_then(|m| {
                api.resource_manager_object()
                    .and_then(|rm| api.integer(m, rm))
            })
            .unwrap_or(1);
        let game_lang = language_suffix(game_lang_id);
        let target_lang = lang_override.suffix().unwrap_or(game_lang);
        let bank_key = (preset, target_lang.to_string());
        let fail_key = (
            container.addr(),
            preset,
            lang_override,
            target_lang.to_string(),
        );

        let container_addr = container.addr();
        let row_already_applied = state
            .action_voice
            .applied
            .as_ref()
            .is_some_and(|a| a.container_addr == container_addr && a.preset == preset);
        let banks_already_applied = state.action_voice.owned_banks.contains_key(&bank_key)
            || state.action_voice.replaced_banks.contains_key(&bank_key)
            || (preset == ActionVoicePreset::Original && target_lang == game_lang);
        if row_already_applied && banks_already_applied {
            return;
        }
        if state.action_voice.failed.as_ref() == Some(&fail_key) {
            return;
        }

        // Switching preset or language: restore previous owned rows and release other banks first.
        if state.action_voice.applied.is_some() {
            state.action_voice.restore_rows(api, methods.event_id);
        }

        state.action_voice.owned_banks.retain(|k, _| k == &bank_key);
        state
            .action_voice
            .replaced_banks
            .retain(|k, _| k == &bank_key);

        // If Original + Follow game after a language override, nothing left to load.
        if preset == ActionVoicePreset::Original && target_lang == game_lang {
            let had_banks = !state.action_voice.owned_banks.is_empty()
                || !state.action_voice.replaced_banks.is_empty();
            state.action_voice.failed = None;
            if had_banks {
                api.log_str("ActionVoice: restored Leon voice banks to game language.");
            }
            return;
        }

        // Load or replace target Wwise soundbanks directly from RE4R PAKs.
        if !state.action_voice.owned_banks.contains_key(&bank_key)
            && !state.action_voice.replaced_banks.contains_key(&bank_key)
        {
            let Some(wwise) = methods.wwise_api else {
                api.log(c"ActionVoice: Wwise LoadBankMemoryCopy/UnloadBank exports unavailable.");
                state.action_voice.failed = Some(fail_key);
                return;
            };
            let Some(game_dir) = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(Path::to_path_buf))
            else {
                api.log(c"ActionVoice: failed to locate game directory.");
                state.action_voice.failed = Some(fail_key);
                return;
            };

            let replace_existing =
                preset == ActionVoicePreset::Original || target_lang != game_lang;
            let mut loaded_owned = Vec::new();
            let mut loaded_replaced = Vec::new();
            for &stem in bank_stems_for(preset) {
                let Some(bytes) = read_sbnk_from_game_paks(&game_dir, stem, target_lang) else {
                    api.log_str(&format!(
                        "ActionVoice: failed to read {stem}.sbnk ({target_lang}) from game PAKs."
                    ));
                    state.action_voice.failed = Some(fail_key);
                    return;
                };
                let Ok(size) = u32::try_from(bytes.len()) else {
                    state.action_voice.failed = Some(fail_key);
                    return;
                };
                let header_bank_id = read_sbnk_bank_id(&bytes);

                let mut unloaded_game_bank = false;
                if preset == ActionVoicePreset::Original
                    && let Some(bid) = header_bank_id
                {
                    let unload_res = unsafe { (wwise.unload_by_id)(bid, ptr::null()) };
                    unloaded_game_bank = unload_res == AK_SUCCESS;
                }

                let mut bank_id: u32 = 0;
                let mut ak_res =
                    unsafe { (wwise.load_memory_copy)(bytes.as_ptr().cast(), size, &mut bank_id) };

                if ak_res == AK_BANK_ALREADY_LOADED
                    && replace_existing
                    && let Some(bid) = header_bank_id
                {
                    let unload_res = unsafe { (wwise.unload_by_id)(bid, ptr::null()) };
                    if unload_res == AK_SUCCESS {
                        unloaded_game_bank = true;
                        bank_id = 0;
                        ak_res = unsafe {
                            (wwise.load_memory_copy)(bytes.as_ptr().cast(), size, &mut bank_id)
                        };
                    }
                }

                if ak_res == AK_SUCCESS {
                    if unloaded_game_bank {
                        loaded_replaced.push(ReplacedGameBank {
                            bank_id,
                            original_lang: game_lang.to_string(),
                            stem,
                            game_dir: game_dir.clone(),
                            load_memory_copy: wwise.load_memory_copy,
                            unload: wwise.unload_by_id,
                        });
                    } else {
                        loaded_owned.push(OwnedWwiseBank {
                            bank_id,
                            unload: wwise.unload_by_id,
                        });
                    }
                } else if ak_res == AK_BANK_ALREADY_LOADED {
                    // Already owned by the game in the same language (e.g. partner Ashley); leave it alone.
                } else {
                    api.log_str(&format!(
                        "ActionVoice: AK::LoadBankMemoryCopy failed for {stem} ({target_lang}, AKRESULT={ak_res})."
                    ));
                    state.action_voice.failed = Some(fail_key);
                    return;
                }
            }
            if !loaded_owned.is_empty() {
                state
                    .action_voice
                    .owned_banks
                    .insert(bank_key.clone(), loaded_owned);
            }
            if !loaded_replaced.is_empty() {
                state
                    .action_voice
                    .replaced_banks
                    .insert(bank_key.clone(), loaded_replaced);
            }
        }

        if preset == ActionVoicePreset::Original {
            state.action_voice.applied = Some(AppliedVoice {
                container_addr,
                preset,
                remapped: Vec::new(),
            });
            state.action_voice.failed = None;
            return;
        }

        let Some(groups) = api.object_field(methods.all_groups, container) else {
            state.action_voice.failed = Some(fail_key);
            return;
        };
        let Some(group_count) = api.integer(methods.group_count, groups) else {
            state.action_voice.failed = Some(fail_key);
            return;
        };
        if !(0..=MAX_GROUPS).contains(&group_count) {
            state.action_voice.failed = Some(fail_key);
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
            state.action_voice.failed = Some(fail_key);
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
            .get(&bank_key)
            .map_or(0, Vec::len)
            + state
                .action_voice
                .replaced_banks
                .get(&bank_key)
                .map_or(0, Vec::len);
        state.action_voice.applied = Some(AppliedVoice {
            container_addr,
            preset,
            remapped,
        });
        state.action_voice.failed = None;
        api.log_str(&format!(
            "ActionVoice: remapped {count} Leon voice trigger(s) to {} [{target_lang}] ({bank_count} Wwise bank(s)).",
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

    #[test]
    fn bkhd_bank_id_and_language_override_suffixes() {
        let mut bkhd = [0u8; 20];
        bkhd[0..4].copy_from_slice(b"BKHD");
        bkhd[12..16].copy_from_slice(&0x891e_72b7u32.to_le_bytes());
        assert_eq!(read_sbnk_bank_id(&bkhd), Some(0x891e_72b7));
        assert_eq!(read_sbnk_bank_id(b"XXXX0123456789012345"), None);
        assert_eq!(read_sbnk_bank_id(b"BKHD"), None);
        assert_eq!(ActionVoiceLanguage::Game.suffix(), None);
        assert_eq!(ActionVoiceLanguage::ZhCn.suffix(), Some("zhcn"));
        assert_eq!(ActionVoiceLanguage::Ja.suffix(), Some("ja"));
        assert_eq!(ActionVoiceLanguage::En.suffix(), Some("en"));
    }

    #[test]
    fn batch_dialogue_bank_synthesis_remaps_events_and_dedups_media() {
        // Minimal AKPK index with 1 stream entry (id=42, blk=1, size=4, start=0).
        let mut spck_idx = Vec::new();
        spck_idx.extend_from_slice(b"AKPK");
        spck_idx.extend_from_slice(&0u32.to_le_bytes()); // header size
        spck_idx.extend_from_slice(&1u32.to_le_bytes()); // version
        spck_idx.extend_from_slice(&0u32.to_le_bytes()); // lang map size
        spck_idx.extend_from_slice(&0u32.to_le_bytes()); // bank table size
        spck_idx.extend_from_slice(&0u32.to_le_bytes()); // stream table size
        spck_idx.extend_from_slice(&0u32.to_le_bytes()); // externals size
        spck_idx.extend_from_slice(&1u32.to_le_bytes()); // stream count
        for v in [42u32, 1, 4, 0, 1] {
            spck_idx.extend_from_slice(&v.to_le_bytes());
        }
        let spck_stream = b"RIFF".to_vec();

        // Two events share one WEM, with one inherited bus and one explicit bus.
        let mut bkhd = [0u8; 24];
        bkhd[0..4].copy_from_slice(&140u32.to_le_bytes());
        bkhd[4..8].copy_from_slice(&0x1111_2222u32.to_le_bytes());
        bkhd[8..12].copy_from_slice(&0x3333_4444u32.to_le_bytes());

        let mut hirc = Vec::new();
        hirc.extend_from_slice(&7u32.to_le_bytes());
        let mut mixer = [0u8; 17];
        mixer[0..4].copy_from_slice(&400u32.to_le_bytes());
        mixer[9..13].copy_from_slice(&777u32.to_le_bytes());
        hirc.push(7);
        hirc.extend_from_slice(&(mixer.len() as u32).to_le_bytes());
        hirc.extend_from_slice(&mixer);
        for (ev_id, act_id, snd_id) in [(100u32, 200u32, 300u32), (101u32, 201u32, 301u32)] {
            let mut snd = [0u8; 31];
            snd[0..4].copy_from_slice(&snd_id.to_le_bytes());
            snd[4] = 1; // codec source
            snd[8] = if ev_id == 100 { 2 } else { 1 }; // streamed and prefetched
            snd[9..13].copy_from_slice(&42u32.to_le_bytes());
            if ev_id == 100 {
                snd[27..31].copy_from_slice(&400u32.to_le_bytes());
            } else {
                snd[23..27].copy_from_slice(&888u32.to_le_bytes());
            }
            hirc.push(2);
            hirc.extend_from_slice(&(snd.len() as u32).to_le_bytes());
            hirc.extend_from_slice(&snd);

            let mut act = [0u8; 18];
            act[0..4].copy_from_slice(&act_id.to_le_bytes());
            act[4..6].copy_from_slice(&0x0403u16.to_le_bytes());
            act[6..10].copy_from_slice(&snd_id.to_le_bytes());
            act[14..18].copy_from_slice(&0x1111_2222u32.to_le_bytes());
            hirc.push(3);
            hirc.extend_from_slice(&(act.len() as u32).to_le_bytes());
            hirc.extend_from_slice(&act);

            let mut ev = [0u8; 9];
            ev[0..4].copy_from_slice(&ev_id.to_le_bytes());
            ev[4] = 1;
            ev[5..9].copy_from_slice(&act_id.to_le_bytes());
            hirc.push(4);
            hirc.extend_from_slice(&(ev.len() as u32).to_le_bytes());
            hirc.extend_from_slice(&ev);
        }

        let mut bnk = Vec::new();
        for (tag, body) in [(b"BKHD", bkhd.as_slice()), (b"HIRC", hirc.as_slice())] {
            bnk.extend_from_slice(tag);
            bnk.extend_from_slice(&(body.len() as u32).to_le_bytes());
            bnk.extend_from_slice(body);
        }

        let (out, map) = build_dialogue_bank(&bnk, &spck_idx, &spck_stream, 0x7f20_0000, |_| true)
            .expect("should synthesize batch bank");
        assert_eq!(map.len(), 2);
        assert!(map.contains_key(&100) && map.contains_key(&101));
        assert_eq!(&out[0..4], b"BKHD");
        // Check DIDX has exactly 1 deduplicated entry (12 bytes).
        let bkhd_len = u32::from_le_bytes(out[4..8].try_into().unwrap()) as usize;
        let didx_off = 8 + bkhd_len;
        assert_eq!(&out[didx_off..didx_off + 4], b"DIDX");
        assert_eq!(
            u32::from_le_bytes(out[didx_off + 4..didx_off + 8].try_into().unwrap()),
            12
        );

        let hirc_off = didx_off + 8 + 12 + 8 + 4;
        assert_eq!(&out[hirc_off..hirc_off + 4], b"HIRC");
        let first_sound_off = hirc_off + 8 + 4 + 5;
        let second_sound_off = first_sound_off + 31 + 5 + 18 + 5 + 9 + 5;
        assert_eq!(
            wwise_node_routing(&out[first_sound_off..][..31], 18),
            Some((23, 777, 400))
        );
        assert_eq!(
            wwise_node_routing(&out[second_sound_off..][..31], 18),
            Some((23, 888, 0))
        );

        // Scene banks can contain embedded tracks. Keep only the event assigned to the actor.
        let selected = map[&101];
        let (embedded, selected_map) =
            build_dialogue_bank(&out, &[], &[], 0x1000_0000, |id| id == selected).unwrap();
        assert_eq!(selected_map.len(), 1);
        assert!(selected_map.contains_key(&selected));
        let data_off = didx_off + 8 + 12;
        assert_eq!(&embedded[data_off..data_off + 12], b"DATA\x04\0\0\0RIFF");
    }

    #[test]
    fn sound_inherits_the_output_bus_through_actor_mixers() {
        let mut sound = [0u8; 31];
        sound[4] = 1; // Codec source.
        sound[27..31].copy_from_slice(&10u32.to_le_bytes());

        let mut parent = [0u8; 17];
        parent[13..17].copy_from_slice(&20u32.to_le_bytes());

        let mut ancestor = [0u8; 31];
        ancestor[5] = 1; // Effect count, followed by the bypass byte and a seven-byte entry.
        ancestor[15] = 1; // Metadata count, followed by a six-byte entry.
        ancestor[23..27].copy_from_slice(&123u32.to_le_bytes());

        let objects = HashMap::from([(10, (7, parent.as_slice())), (20, (7, ancestor.as_slice()))]);
        assert_eq!(sound_output_bus(&sound, &objects), Some((23, 123)));
        assert_eq!(sound_output_bus(&sound, &HashMap::new()), None);
        sound[23..27].copy_from_slice(&456u32.to_le_bytes());
        assert_eq!(sound_output_bus(&sound, &objects), Some((23, 456)));
    }
}
