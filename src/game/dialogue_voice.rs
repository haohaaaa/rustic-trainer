use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{CStr, c_void};
use std::sync::{Arc, Mutex, OnceLock};

use crate::abi::{Api, Field, HOOK_CALL_ORIGINAL, Method, Object, TypeDefinitionHandle};
use crate::config::{ActionVoiceLanguage, CharacterVoiceLanguages};

use super::action_voice::{
    OwnedWwiseBank, WwiseBankApi, read_dialogue_bank, read_scene_dialogue_banks,
};

const CONTAINER: &CStr = c"chainsaw.SoundConvContainer";
const SCENE_CONTAINER: &CStr = c"chainsaw.SoundContainerApp";
const CHARACTER: &CStr = c"chainsaw.SoundCharacterContainer";
const CONTEXT: &CStr = c"chainsaw.CharacterContext";
const REQUEST: &CStr = c"soundlib.SoundManager.RequestInfo";
const TRIGGER: &CStr = c"soundlib.SoundTriggerInfo";
const REQUEST_CONTAINERS: &CStr =
    c"System.Collections.Generic.Dictionary`2<System.UInt32,chainsaw.SoundCharacterContainer>";
const MESSAGE_MANAGER: &CStr = c"chainsaw.MessageManager";
const DIALOG_MANAGER: &CStr = c"chainsaw.DialogManager";
const HANDLE: &CStr = c"chainsaw.gui.MessageParamHandleBase";
const HANDLE_LIST: &CStr =
    c"System.Collections.Generic.List`1<chainsaw.gui.MessageParamHandleBase>";
const SOUND_PARAM: &CStr = c"chainsaw.gui.MessageSoundParam";
const SOUND_DATA: &CStr = c"chainsaw.gui.MessageSoundParam.Data";
const INT: &CStr = c"System.Int32";
const UINT: &CStr = c"System.UInt32";
const STRING: &CStr = c"System.String";

const BANK_STEMS: [&str; 2] = ["ch_dialogue_voice", "ch_dialogue_voice_1st"];
const CHARACTER_BANK_SPECS: [(&str, Speaker); 2] = [
    ("ch_cha0_voice_emo", Speaker::Leon),
    ("ch_cha1_voice_emo", Speaker::Ashley),
];
const MAX_SCENE_BANKS: usize = 256;

fn bank_id_base(language_slot: usize, bank_slot: usize) -> u32 {
    // Each bank gets separate ranges for BKHD, sounds, actions, events and embedded media.
    0x7f20_0000 + (language_slot * BANK_STEMS.len() + bank_slot) as u32 * 0x0008_0000
}

fn character_bank_id_base(language_slot: usize, bank_slot: usize) -> u32 {
    0x7500_0000 + (language_slot * CHARACTER_BANK_SPECS.len() + bank_slot) as u32 * 0x0008_0000
}

fn scene_bank_id_base(language_slot: usize, bank_slot: usize) -> u32 {
    0x1000_0000 + (language_slot * MAX_SCENE_BANKS + bank_slot) as u32 * 0x0008_0000
}

fn wwise_id(name: &str) -> u32 {
    name.bytes().fold(2_166_136_261, |hash, byte| {
        hash.wrapping_mul(16_777_619) ^ u32::from(byte.to_ascii_lowercase())
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Speaker {
    Leon,
    Ashley,
    Ada,
    Luis,
    Other,
}

impl Speaker {
    fn from_message_id(id: &str) -> Self {
        match id {
            "cha000" => Self::Leon,
            "cha100" => Self::Ashley,
            "cha200" => Self::Ada,
            "cha300" => Self::Luis,
            _ => Self::Other,
        }
    }

    fn from_radio_message_name(name: &str) -> Option<Self> {
        let line = name.strip_prefix("CH_Mes_Main_Radio_")?;
        let line = line.strip_suffix("_Radio").unwrap_or(line);
        Some(Self::from_message_id(line.rsplit('_').next()?))
    }

    fn from_kind(kind: i32) -> Self {
        match kind {
            100_000 | 600_000 => Self::Leon,
            110_000 | 200_030 => Self::Ashley,
            200_031 | 380_000 | 600_004 => Self::Ada,
            200_032 | 600_001 => Self::Luis,
            _ => Self::Other,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Leon => "Leon",
            Self::Ashley => "Ashley",
            Self::Ada => "Ada",
            Self::Luis => "Luis",
            Self::Other => "unknown",
        }
    }

    fn language(self, languages: CharacterVoiceLanguages) -> ActionVoiceLanguage {
        match self {
            Self::Leon => languages.leon,
            Self::Ashley => languages.ashley,
            Self::Ada => languages.ada,
            Self::Luis => languages.luis,
            Self::Other => ActionVoiceLanguage::Game,
        }
    }
}

fn named_scene_events(scene: &str) -> HashMap<u32, Speaker> {
    let mut speakers = HashMap::new();
    for slot in 0..=5 {
        for (code, speaker) in [
            ("cha0", Speaker::Leon),
            ("cha1", Speaker::Ashley),
            ("cha2", Speaker::Ada),
            ("cha3", Speaker::Luis),
        ] {
            for suffix in ["", "_radio"] {
                let name = format!("play_{scene}_{slot:02}_dialogue_{code}{suffix}");
                speakers.insert(wwise_id(&name), speaker);
            }
        }
    }
    speakers
}

struct LanguageBanks {
    api: Api,
    suffix: &'static str,
    owned: Vec<OwnedWwiseBank>,
    events: HashMap<u32, u32>,
    scene_events: HashMap<u32, (Speaker, u32)>,
    character_events: HashMap<u32, (Speaker, u32)>,
}

impl LanguageBanks {
    fn load(api: Api, language_slot: usize, suffix: &'static str) -> Option<Self> {
        let wwise = WwiseBankApi::resolve()?;
        let exe = std::env::current_exe().ok()?;
        let game_dir = exe.parent()?;
        let mut owned = Vec::new();
        let mut events = HashMap::new();
        for (bank_slot, stem) in BANK_STEMS.iter().enumerate() {
            let base = bank_id_base(language_slot, bank_slot);
            let Some((bytes, mapping)) = read_dialogue_bank(game_dir, stem, suffix, base) else {
                api.log_str(&format!(
                    "DialogueVoice: could not synthesize {stem} [{suffix}]."
                ));
                continue;
            };
            match wwise.load_synthetic(&bytes) {
                Ok(bank) => {
                    owned.push(bank);
                    for (original, localized) in mapping {
                        // An event appearing in both banks has no unique replacement by ID.
                        events
                            .entry(original)
                            .and_modify(|id| *id = 0)
                            .or_insert(localized);
                    }
                }
                Err(result) => api.log_str(&format!(
                    "DialogueVoice: Wwise rejected {stem} [{suffix}] (AKRESULT={result})."
                )),
            }
        }
        events.retain(|_, event| *event != 0);
        let mut scene_events = HashMap::new();
        if SCENE_HOOK.get().copied() == Some(true) {
            let scenes: Vec<_> = ["csa", "csb"]
                .into_iter()
                .flat_map(|family| (0..=499).map(move |number| format!("{family}{number:03}")))
                .collect();
            let stems: Vec<_> = scenes
                .iter()
                .map(|scene| format!("ch_{scene}_dialogue"))
                .collect();
            for (slot, (scene, files)) in read_scene_dialogue_banks(game_dir, &stems, suffix)
                .into_iter()
                .take(MAX_SCENE_BANKS)
                .enumerate()
            {
                let speakers = named_scene_events(&scenes[scene]);
                let base = scene_bank_id_base(language_slot, slot);
                let Some((bytes, mapping)) =
                    files.synthesize(base, |id| speakers.contains_key(&id))
                else {
                    continue;
                };
                match wwise.load_synthetic(&bytes) {
                    Ok(bank) => {
                        owned.push(bank);
                        for (original, localized) in mapping {
                            let speaker = speakers[&original];
                            scene_events
                                .entry(original)
                                .and_modify(|route: &mut (Speaker, u32)| route.1 = 0)
                                .or_insert((speaker, localized));
                        }
                    }
                    Err(result) => api.log_str(&format!(
                        "DialogueVoice: Wwise rejected {} [{suffix}] (AKRESULT={result}).",
                        stems[scene]
                    )),
                }
            }
            scene_events.retain(|_, (_, event)| *event != 0);
        }
        let mut character_events = HashMap::new();
        if SCENE_HOOK.get().copied() == Some(true) {
            for (bank_slot, &(stem, speaker)) in CHARACTER_BANK_SPECS.iter().enumerate() {
                let base = character_bank_id_base(language_slot, bank_slot);
                let Some((bytes, mapping)) = read_dialogue_bank(game_dir, stem, suffix, base)
                else {
                    api.log_str(&format!(
                        "DialogueVoice: could not synthesize {stem} [{suffix}]."
                    ));
                    continue;
                };
                match wwise.load_synthetic(&bytes) {
                    Ok(bank) => {
                        owned.push(bank);
                        for (original, localized) in mapping {
                            character_events
                                .entry(original)
                                .and_modify(|route: &mut (Speaker, u32)| route.1 = 0)
                                .or_insert((speaker, localized));
                        }
                    }
                    Err(result) => api.log_str(&format!(
                        "DialogueVoice: Wwise rejected {stem} [{suffix}] (AKRESULT={result})."
                    )),
                }
            }
            character_events.retain(|_, (_, event)| *event != 0);
        }
        if events.is_empty() && scene_events.is_empty() && character_events.is_empty() {
            return None;
        }
        api.log_str(&format!(
            "DialogueVoice: loaded {} bank(s) for [{suffix}], {} dialogue, {} scene, and {} character events.",
            owned.len(),
            events.len(),
            scene_events.len(),
            character_events.len(),
        ));
        Some(Self {
            api,
            suffix,
            owned,
            events,
            scene_events,
            character_events,
        })
    }
}

impl Drop for LanguageBanks {
    fn drop(&mut self) {
        let results: Vec<_> = self
            .owned
            .iter_mut()
            .rev()
            .map(OwnedWwiseBank::unload)
            .collect();
        self.api.log_str(&format!(
            "DialogueVoice: unloaded [{}] Wwise banks (AKRESULTs={results:?}).",
            self.suffix,
        ));
    }
}

#[derive(Default)]
pub(super) struct DialogueVoiceState {
    languages: CharacterVoiceLanguages,
    banks: HashMap<ActionVoiceLanguage, Arc<LanguageBanks>>,
}

struct Routes {
    languages: CharacterVoiceLanguages,
    banks: HashMap<ActionVoiceLanguage, Arc<LanguageBanks>>,
}

static ROUTES: Mutex<Option<Arc<Routes>>> = Mutex::new(None);
static HOOK: OnceLock<Option<DialogueHook>> = OnceLock::new();
static SCENE_HOOK: OnceLock<bool> = OnceLock::new();

impl DialogueVoiceState {
    pub(super) fn is_active(&self) -> bool {
        self.languages != CharacterVoiceLanguages::default()
    }

    pub(super) fn sync(&mut self, api: Api, languages: CharacterVoiceLanguages) {
        if self.languages == languages {
            return;
        }
        let previous = self.languages;
        self.languages = languages;
        self.banks
            .retain(|&language, _| languages.contains(language));
        if self.is_active() && HOOK.get_or_init(|| DialogueHook::install(api)).is_some() {
            SCENE_HOOK.get_or_init(|| install_scene_hook(api));
            for (slot, language) in ActionVoiceLanguage::ALL.into_iter().enumerate() {
                if let Some(suffix) = language.suffix()
                    && languages.contains(language)
                    && !previous.contains(language)
                    && let Some(banks) = LanguageBanks::load(api, slot, suffix)
                {
                    self.banks.insert(language, Arc::new(banks));
                }
            }
        }
        let next = (!self.banks.is_empty()).then(|| {
            Arc::new(Routes {
                languages,
                banks: self.banks.clone(),
            })
        });
        let old = std::mem::replace(&mut *ROUTES.lock().expect("dialogue routes"), next);
        drop(old);
    }
}

struct DialogueHook {
    api: Api,
    manager: Method,
    handles: [Field; 2],
    ended: Field,
    count: Method,
    item: Method,
    sound_param: Field,
    data_count: Method,
    data_at: Method,
    data_trigger: Field,
    data_message: Option<Field>,
    message_name: Option<Method>,
    speaker_id: Method,
    string_len: Method,
    string_char: Method,
    request_id: Field,
    request_trigger: Field,
    event: Field,
    request_containers: Field,
    contains_request: Method,
    request_container: Method,
    character_context: Field,
    kind: Method,
}

impl DialogueHook {
    fn install(api: Api) -> Option<Self> {
        let Some(hook) = Self::resolve(api).and_then(|(hook, trigger)| {
            api.add_hook(trigger, Some(route_request), Some(finish_request), false)?;
            Some(hook)
        }) else {
            api.log(c"DialogueVoice: dialogue request hook unavailable on this game build.");
            return None;
        };
        Some(hook)
    }

    fn resolve(api: Api) -> Option<(Self, Method)> {
        let method = |ty, name, ret, count| api.method(ty, name, ret, count).ok();
        let trigger = method(
            CONTAINER,
            c"trigger(soundlib.SoundManager.RequestInfo)",
            UINT,
            1,
        )?;
        Some((
            Self {
                api,
                manager: method(MESSAGE_MANAGER, c"get_DialogManager", DIALOG_MANAGER, 0)?,
                handles: [
                    api.field(DIALOG_MANAGER, c"_CurrHandleList", HANDLE_LIST)?,
                    api.field(DIALOG_MANAGER, c"_ReqHandleList", HANDLE_LIST)?,
                ],
                ended: api.field(HANDLE, c"IsEnded", c"System.Boolean")?,
                count: method(HANDLE_LIST, c"get_Count", INT, 0)?,
                item: method(HANDLE_LIST, c"get_Item(System.Int32)", HANDLE, 1)?,
                sound_param: api.field(
                    HANDLE,
                    c"<SoundParam>k__BackingField",
                    c"chainsaw.gui.MessageSoundParamBase",
                )?,
                data_count: method(SOUND_PARAM, c"get_DataCount", INT, 0)?,
                data_at: method(SOUND_PARAM, c"get", SOUND_DATA, 1)?,
                data_trigger: api.field(SOUND_DATA, c"TriggerId", UINT)?,
                data_message: api.field(SOUND_DATA, c"MessageId", c"System.Guid"),
                message_name: method(c"via.gui.message", c"getName(System.Guid)", STRING, 1),
                speaker_id: method(
                    c"chainsaw.gui.MessageSoundParam.VoiceData",
                    c"getSpeakerId",
                    STRING,
                    0,
                )?,
                string_len: method(STRING, c"get_Length", INT, 0)?,
                string_char: method(STRING, c"get_Chars(System.Int32)", c"System.Char", 1)?,
                request_id: api.field(REQUEST, c"<RequestId>k__BackingField", UINT)?,
                request_trigger: api.field(TRIGGER, c"_TriggerId", UINT)?,
                event: api.field(TRIGGER, c"_EventId", UINT)?,
                request_containers: api.field(
                    CONTAINER,
                    c"_ReqIdContainerDict",
                    REQUEST_CONTAINERS,
                )?,
                contains_request: method(REQUEST_CONTAINERS, c"ContainsKey", c"System.Boolean", 1)?,
                request_container: method(REQUEST_CONTAINERS, c"get_Item", CHARACTER, 1)?,
                character_context: api.field(CHARACTER, c"_CharaContext", CONTEXT)?,
                kind: method(CONTEXT, c"get_KindID", c"chainsaw.CharacterKindID", 0)?,
            },
            trigger,
        ))
    }

    fn message_speaker(&self, trigger: i32) -> Option<Speaker> {
        let api = self.api;
        let manager = api.object(self.manager, api.singleton(MESSAGE_MANAGER)?)?;
        let mut matched = None;
        for field in self.handles {
            let Some(handles) = api.object_field(field, manager) else {
                continue;
            };
            let count = api.integer(self.count, handles)?.clamp(0, 64);
            for index in 0..count {
                let Some(handle) = api.object_with_i32(self.item, handles, index) else {
                    continue;
                };
                if api.bool_field(self.ended, handle) != Some(false) {
                    continue;
                }
                let Some(param) = api.object_field(self.sound_param, handle) else {
                    continue;
                };
                let count = api
                    .integer(self.data_count, param)
                    .unwrap_or(0)
                    .clamp(0, 256);
                for index in 0..count {
                    let Some(data) = api.object_with_i32(self.data_at, param, index) else {
                        continue;
                    };
                    if api.i32_field(self.data_trigger, data) != Some(trigger) {
                        continue;
                    }
                    let speaker = self.radio_speaker(data).unwrap_or_else(|| {
                        api.object(self.speaker_id, data)
                            .and_then(|id| api.string_value(self.string_len, self.string_char, id))
                            .map_or(Speaker::Other, |id| Speaker::from_message_id(&id))
                    });
                    if matched.is_some_and(|previous| previous != speaker) {
                        return Some(Speaker::Other);
                    }
                    matched = Some(speaker);
                }
            }
        }
        matched
    }

    fn radio_speaker(&self, data: Object) -> Option<Speaker> {
        // Native radio lines can share Leon's emitter even when another actor is speaking.
        let api = self.api;
        let id = api.guid_field(self.data_message?, data)?;
        let name = api.static_object_with_guid(self.message_name?, id)?;
        let name = api.string_value(self.string_len, self.string_char, name)?;
        Speaker::from_radio_message_name(&name)
    }

    fn container_kind(&self, container: Object, id: i32) -> Option<i32> {
        if id == 0 || id == -1 {
            return None;
        }
        let api = self.api;
        let requests = api.object_field(self.request_containers, container)?;
        if !api.boolean_with_i32(self.contains_request, requests, id)? {
            return None;
        }
        let character = api.object_with_u32(self.request_container, requests, id as u32)?;
        let context = api.object_field(self.character_context, character)?;
        api.integer(self.kind, context)
    }

    fn route(&self, container: Object, request: Object) -> Option<RequestRoute> {
        let api = self.api;
        let original = api.i32_field(self.event, request)? as u32;
        let routes = ROUTES.lock().ok()?.clone()?;
        if !crate::debug::rpc_enabled()
            && !routes
                .banks
                .values()
                .any(|bank| bank.events.contains_key(&original))
        {
            return None;
        }
        let trigger = api.i32_field(self.request_trigger, request)?;
        let id = api.i32_field(self.request_id, request)?;
        let speaker = self
            .message_speaker(trigger)
            .or_else(|| self.container_kind(container, id).map(Speaker::from_kind))
            .unwrap_or(Speaker::Other);
        let language = speaker.language(routes.languages);
        let bank = routes.banks.get(&language);
        let event = bank.and_then(|bank| bank.events.get(&original)).copied();
        if event.is_none() && language == ActionVoiceLanguage::Game {
            return None;
        }
        if let Some(event) = event {
            api.set_i32_field(self.event, request, event as i32)?;
        }
        Some(RequestRoute {
            container: container.addr(),
            request: request.addr(),
            trigger,
            speaker,
            language,
            original,
            event,
            scene: false,
            _bank: bank.cloned(),
        })
    }

    fn route_scene(&self, container: Object, request: Object) -> Option<RequestRoute> {
        let api = self.api;
        let original = api.i32_field(self.event, request)? as u32;
        let routes = ROUTES.lock().ok()?.clone()?;
        let (speaker, event, bank, scene) = if let Some((speaker, _)) = routes
            .banks
            .values()
            .find_map(|bank| bank.scene_events.get(&original))
        {
            let language = speaker.language(routes.languages);
            let bank = routes.banks.get(&language)?;
            let (local_speaker, event) = *bank.scene_events.get(&original)?;
            if local_speaker != *speaker {
                return None;
            }
            (*speaker, event, bank, true)
        } else if let Some((speaker, _)) = routes
            .banks
            .values()
            .find_map(|bank| bank.character_events.get(&original))
        {
            let context = api.object_field(self.character_context, container)?;
            let kind = api.integer(self.kind, context)?;
            let container_speaker = Speaker::from_kind(kind);
            if container_speaker != *speaker {
                return None;
            }
            let language = container_speaker.language(routes.languages);
            let bank = routes.banks.get(&language)?;
            let (local_speaker, event) = *bank.character_events.get(&original)?;
            if local_speaker != container_speaker {
                return None;
            }
            (container_speaker, event, bank, false)
        } else {
            return None;
        };
        let language = speaker.language(routes.languages);
        let trigger = api.i32_field(self.request_trigger, request)?;
        api.set_i32_field(self.event, request, event as i32)?;
        Some(RequestRoute {
            container: container.addr(),
            request: request.addr(),
            trigger,
            speaker,
            language,
            original,
            event: Some(event),
            scene,
            _bank: Some(bank.clone()),
        })
    }
}

fn install_scene_hook(api: Api) -> bool {
    let installed = api
        .method(
            SCENE_CONTAINER,
            c"trigger(soundlib.SoundManager.RequestInfo)",
            UINT,
            1,
        )
        .ok()
        .and_then(|method| {
            api.add_hook(
                method,
                Some(route_scene_request),
                Some(finish_request),
                false,
            )
        })
        .is_some();
    if !installed {
        api.log(c"DialogueVoice: scene request hook unavailable on this game build.");
    }
    installed
}

struct RequestRoute {
    container: usize,
    request: usize,
    trigger: i32,
    speaker: Speaker,
    language: ActionVoiceLanguage,
    original: u32,
    event: Option<u32>,
    scene: bool,
    _bank: Option<Arc<LanguageBanks>>,
}

thread_local! {
    static REQUEST_ROUTES: RefCell<Vec<Option<RequestRoute>>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "C" fn route_request(
    argc: i32,
    argv: *mut *mut c_void,
    _types: *mut TypeDefinitionHandle,
    _return_address: u64,
) -> i32 {
    handle_request(argc, argv, DialogueHook::route)
}

unsafe extern "C" fn route_scene_request(
    argc: i32,
    argv: *mut *mut c_void,
    _types: *mut TypeDefinitionHandle,
    _return_address: u64,
) -> i32 {
    handle_request(argc, argv, DialogueHook::route_scene)
}

fn handle_request(
    argc: i32,
    argv: *mut *mut c_void,
    route: fn(&DialogueHook, Object, Object) -> Option<RequestRoute>,
) -> i32 {
    let route = (|| {
        if argc < 3 || argv.is_null() {
            return None;
        }
        let container = unsafe { *argv.add(1) }.expose_provenance();
        let request = unsafe { *argv.add(2) }.expose_provenance();
        if container == 0 || request == 0 {
            return None;
        }
        route(
            HOOK.get()?.as_ref()?,
            Object::from_addr(container),
            Object::from_addr(request),
        )
    })();
    REQUEST_ROUTES.with_borrow_mut(|stack| stack.push(route));
    HOOK_CALL_ORIGINAL
}

unsafe extern "C" fn finish_request(
    _result: *mut *mut c_void,
    _ty: TypeDefinitionHandle,
    _return_address: u64,
) {
    let route = REQUEST_ROUTES.with_borrow_mut(Vec::pop).flatten();
    if let Some(route) = route
        && crate::debug::rpc_enabled()
        && let Some(Some(hook)) = HOOK.get()
    {
        let request = Object::from_addr(route.request);
        let id = hook.api.i32_field(hook.request_id, request).unwrap_or(0);
        let kind = (!route.scene)
            .then(|| hook.container_kind(Object::from_addr(route.container), id))
            .flatten();
        let source = if route.scene { " scene" } else { "" };
        hook.api.log_str(&format!(
            "DialogueVoice:{source} trigger={} speaker={} kind={kind:?} [{:?}] event={} -> {} request={}.",
            route.trigger as u32,
            route.speaker.label(),
            route.language,
            route.original,
            route.event.unwrap_or(route.original),
            id as u32,
        ));
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn language_and_bank_id_ranges_do_not_overlap() {
        let mut high_words = HashSet::new();
        for slot in 0..ActionVoiceLanguage::ALL.len() {
            for bank in 0..BANK_STEMS.len() {
                let base = bank_id_base(slot, bank);
                for kind in 0..=4 {
                    assert!(high_words.insert((base >> 16) + kind));
                }
            }
            for bank in 0..CHARACTER_BANK_SPECS.len() {
                let base = character_bank_id_base(slot, bank);
                for kind in 0..=4 {
                    assert!(high_words.insert((base >> 16) + kind));
                }
            }
            for bank in 0..MAX_SCENE_BANKS {
                let base = scene_bank_id_base(slot, bank);
                for kind in 0..=4 {
                    assert!(high_words.insert((base >> 16) + kind));
                }
            }
        }
    }

    #[test]
    fn story_speaker_uses_its_own_language_and_unknown_stays_original() {
        let languages = CharacterVoiceLanguages {
            leon: ActionVoiceLanguage::ZhCn,
            ashley: ActionVoiceLanguage::Game,
            ada: ActionVoiceLanguage::Ja,
            luis: ActionVoiceLanguage::Fr,
        };
        for (id, kind, expected) in [
            ("cha000", 100_000, languages.leon),
            ("cha100", 200_030, languages.ashley),
            ("cha200", 200_031, languages.ada),
            ("cha300", 200_032, languages.luis),
            ("cha700", 200_034, ActionVoiceLanguage::Game),
        ] {
            assert_eq!(Speaker::from_message_id(id).language(languages), expected);
            assert_eq!(Speaker::from_kind(kind).language(languages), expected);
        }
    }

    #[test]
    fn radio_message_uses_authored_speaker_instead_of_shared_emitter() {
        assert!(
            Speaker::from_radio_message_name("CH_Mes_Main_Radio_0014_010_cha200_Radio")
                == Some(Speaker::Ada)
        );
        assert!(
            Speaker::from_radio_message_name("CH_Mes_Main_Radio_0014_080_cha000")
                == Some(Speaker::Leon)
        );
        assert!(
            Speaker::from_radio_message_name("CH_Mes_Main_Radio_0012_020_chb200_Radio")
                == Some(Speaker::Other)
        );
        assert!(
            Speaker::from_radio_message_name("CH_Mes_Main_Radio_0014_010_chy000")
                == Some(Speaker::Other)
        );
        assert!(Speaker::from_radio_message_name("CH_Mes_Main_0080_cha000").is_none());
    }

    #[test]
    fn scene_events_identify_independent_radio_and_cutscene_speakers() {
        let radio = named_scene_events("csa413");
        assert!(radio[&954_860_212] == Speaker::Leon);
        assert!(radio[&318_091_127] == Speaker::Luis);
        let scene = named_scene_events("csa143");
        assert!(scene[&988_887_327] == Speaker::Ashley);
    }
}
