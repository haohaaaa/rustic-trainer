use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::abi::{Api, Field, Method, Object};

mod ambience;
mod bgm;
mod dialogue;
mod preview;
mod sfx;
mod transport;
use ambience::Ambience;
pub(crate) use ambience::{AmbienceCatalog, AmbienceSelection};
use bgm::Bgm;
pub(crate) use bgm::{BgmAction, BgmTrack, BgmView};
use dialogue::Dialogue;
pub(crate) use dialogue::{DialogueCatalog, DialogueSelection};
use preview::{CONTAINER, EventPreview, PreviewTargets, TRIGGER};
use sfx::{LiveContainer, SfxTargets};
pub(crate) use sfx::{SfxCatalog, SfxSelection, SfxSource};
pub(crate) use transport::EventTransport;

const GUI_MANAGER: &std::ffi::CStr = c"chainsaw.GuiSoundManager";
const GUI_ROUTER: &std::ffi::CStr = c"soundlib.SoundTargetOperationTriggerListBehavior";
const SOURCE_POLL_INTERVAL: Duration = Duration::from_millis(350);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum MenuSound {
    Cursor,
    Confirm,
    Close,
    OpenAttacheCase,
}

impl MenuSound {
    pub const ALL: [Self; 4] = [
        Self::Cursor,
        Self::Confirm,
        Self::Close,
        Self::OpenAttacheCase,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Cursor => "Menu cursor",
            Self::Confirm => "Menu confirm",
            Self::Close => "Menu close",
            Self::OpenAttacheCase => "Open attaché case",
        }
    }

    // chainsaw.gui.GuiSoundType values verified against RE4R's live GUI sound table.
    pub fn gui_id(self) -> u32 {
        match self {
            Self::Cursor => 2_151_675_037,
            Self::Confirm => 1_036_470_041,
            Self::Close => 3_876_752_424,
            Self::OpenAttacheCase => 371_491_153,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum HotkeyCue {
    #[serde(alias = "Windows")]
    Silent,
    Game(MenuSound),
}

impl HotkeyCue {
    pub fn label(self) -> &'static str {
        match self {
            Self::Silent => "Silent",
            Self::Game(sound) => sound.label(),
        }
    }

    pub fn available(self, menu_available: bool) -> bool {
        matches!(self, Self::Game(_)) && menu_available
    }

    fn request(self, api: Api, menu: Option<(Object, Method)>) -> Result<(), &'static str> {
        match self {
            Self::Silent => Ok(()),
            Self::Game(sound) => request_menu_sound(api, menu, sound),
        }
    }
}

fn request_menu_sound(
    api: Api,
    menu: Option<(Object, Method)>,
    sound: MenuSound,
) -> Result<(), &'static str> {
    menu.and_then(|(manager, play)| api.call_void_u32(play, manager, sound.gui_id()))
        .ok_or("Game menu sound is unavailable.")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SoundSelection {
    Menu(MenuSound),
    Sfx(SfxSelection),
    Dialogue(DialogueSelection),
    Ambience(AmbienceSelection),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SoundAction {
    Rescan,
    Select(SoundSelection),
    Play,
    Restart,
    StopPreview,
    SetLoop(bool),
    SetPaused { playing_id: u32, paused: bool },
    Seek { playing_id: u32, milliseconds: u32 },
    Bgm(BgmAction),
    Hotkey { cue: HotkeyCue, preview: bool },
}

#[derive(Clone, Copy)]
pub(crate) enum SoundFeedback {
    Rescanned,
    Requested(&'static str),
    Updated(&'static str),
    Failed(&'static str),
}

#[derive(Clone, Default)]
pub(crate) struct SoundPlayerView {
    pub menu_available: bool,
    pub catalogs: [Option<Arc<SfxCatalog>>; 2],
    pub dialogue: Option<Arc<DialogueCatalog>>,
    pub ambience: Option<Arc<AmbienceCatalog>>,
    pub bgm: BgmView,
    pub selection: Option<SoundSelection>,
    pub playback: PlaybackPhase,
    pub looping: bool,
    pub event: EventTransport,
    pub feedback: Option<SoundFeedback>,
    pub hotkey_preview: Option<Result<&'static str, &'static str>>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum PlaybackPhase {
    #[default]
    Idle,
    Starting,
    Playing,
    Stopping,
}

#[derive(Default)]
struct Playback {
    selection: Option<SoundSelection>,
    phase: PlaybackPhase,
    looping: bool,
}

impl Playback {
    fn ended(&mut self) {
        self.phase = if self.looping && self.phase == PlaybackPhase::Playing {
            PlaybackPhase::Starting
        } else {
            PlaybackPhase::Idle
        };
    }
}

struct SoundTargets {
    router: Field,
    container: Field,
    play: Method,
    menu_clips: Option<MenuClips>,
}

impl SoundTargets {
    fn resolve(api: Api) -> Option<Self> {
        Some(Self {
            router: api.field(GUI_MANAGER, c"_WwiseTargetOperationTrigger", GUI_ROUTER)?,
            container: api.field(
                c"soundlib.SoundContainerExtensionBase",
                c"_Container",
                c"soundlib.SoundContainer",
            )?,
            play: api
                .method(
                    GUI_MANAGER,
                    c"wwiseTriggerTarget(chainsaw.gui.GuiSoundType)",
                    c"System.Void",
                    1,
                )
                .ok()?,
            menu_clips: MenuClips::resolve(api),
        })
    }
}

#[derive(Clone, Copy)]
struct MenuSource {
    manager: Object,
    router: Object,
    container: Object,
    hotkey: Method,
}

struct MenuClips {
    map: Field,
    contains: Method,
    trigger_for: Method,
    list: Field,
    count: Method,
    item: Method,
    id: Field,
    muted: Field,
}

impl MenuClips {
    fn resolve(api: Api) -> Option<Self> {
        let map = c"System.Collections.Generic.Dictionary`2<System.UInt32,System.UInt32>";
        let list = c"System.Collections.Generic.List`1<soundlib.SoundTriggerInfo>";
        Some(Self {
            map: api.field(GUI_ROUTER, c"_TargetOperationTriggerDict", map)?,
            contains: api.method(map, c"ContainsKey", c"System.Boolean", 1).ok()?,
            trigger_for: api.method(map, c"get_Item", c"System.UInt32", 1).ok()?,
            list: api.field(CONTAINER, c"_TriggerInfoList", list)?,
            count: api.method(list, c"get_Count", c"System.Int32", 0).ok()?,
            item: api.method(list, c"get_Item", TRIGGER, 1).ok()?,
            id: api.field(TRIGGER, c"_TriggerId", c"System.UInt32")?,
            muted: api.field(TRIGGER, c"_Mute", c"System.Boolean")?,
        })
    }

    fn selected(&self, api: Api, source: MenuSource, sound: MenuSound) -> Option<Object> {
        let map = api.object_field(self.map, source.router)?;
        if !api.boolean_with_i32(self.contains, map, sound.gui_id() as i32)? {
            return None;
        }
        let trigger = api.u32_with_u32(self.trigger_for, map, sound.gui_id())?;
        let list = api.object_field(self.list, source.container)?;
        let count = api.integer(self.count, list)?.clamp(0, 4096);
        (0..count)
            .filter_map(|index| api.object_with_i32(self.item, list, index))
            .find(|&info| api.i32_field(self.id, info).map(|id| id as u32) == Some(trigger))
            .filter(|&info| api.bool_field(self.muted, info) == Some(false))
    }
}

#[derive(Default)]
pub(crate) struct SoundPlayback {
    menu_targets: OnceLock<Option<SoundTargets>>,
    sfx_targets: OnceLock<Option<SfxTargets>>,
    preview_targets: OnceLock<Option<PreviewTargets>>,
    event: Option<EventPreview>,
    playback: Playback,
    last_poll: Option<Instant>,
    generation: u64,
    bgm: Bgm,
    dialogue: Dialogue,
    ambience: Ambience,
    view: SoundPlayerView,
}

impl SoundPlayback {
    pub fn update(
        &mut self,
        api: Api,
        action: Option<SoundAction>,
        now: Instant,
        gameplay: bool,
    ) -> SoundPlayerView {
        if !api.game_thread_ready() {
            self.view = SoundPlayerView::default();
            self.last_poll = None;
            if let Some(SoundAction::Hotkey { cue, preview }) = action {
                self.request_hotkey(api, None, cue, preview);
            }
            return self.view.clone();
        }
        if action.is_none()
            && self
                .last_poll
                .is_some_and(|last| now.duration_since(last) < SOURCE_POLL_INTERVAL)
            && self.playback.phase == PlaybackPhase::Idle
        {
            return self.view.clone();
        }
        self.last_poll = Some(now);
        let rescan = action == Some(SoundAction::Rescan);
        self.dialogue.update(api, gameplay, rescan, now);
        self.ambience.update(api, gameplay, rescan);
        let (bgm, music_result) = self.bgm.update(
            api,
            match action {
                Some(SoundAction::Bgm(action)) => Some(action),
                _ => None,
            },
        );
        self.view.bgm = bgm;
        self.view.dialogue = self.dialogue.catalog.clone();
        self.view.ambience = self.ambience.catalog.clone();

        let menu = self
            .menu_targets
            .get_or_init(|| SoundTargets::resolve(api))
            .as_ref()
            .and_then(|targets| {
                let manager = api.singleton(GUI_MANAGER)?;
                let router = api.object_field(targets.router, manager)?;
                let container = api.object_field(targets.container, router)?;
                Some(MenuSource {
                    manager,
                    router,
                    container,
                    hotkey: targets.play,
                })
            });
        self.view.menu_available = menu.is_some();

        let targets = self
            .sfx_targets
            .get_or_init(|| SfxTargets::resolve(api))
            .as_ref();
        let live = targets
            .map(|targets| targets.current(api))
            .unwrap_or([None, None]);
        if let Some(targets) = targets {
            for source in [SfxSource::Character, SfxSource::Weapon] {
                let index = source as usize;
                targets.refresh(
                    api,
                    &mut self.view.catalogs[index],
                    live[index].as_ref(),
                    source,
                    rescan,
                    &mut self.generation,
                );
            }
        }

        if self
            .playback
            .selection
            .is_some_and(|selection| !self.selection_is_current(selection))
            || matches!(self.playback.selection, Some(SoundSelection::Menu(_)))
                && self.event.as_ref().is_some_and(|event| {
                    menu.is_none_or(|menu| menu.container.addr() != event.container_addr())
                })
        {
            self.playback.selection = None;
            self.playback.phase = PlaybackPhase::Stopping;
            self.stop_preview(api);
        }
        if let Some(event) = self.event.as_ref()
            && let Some(targets) = self.preview_targets.get().and_then(Option::as_ref)
            && targets.ended(api, event, now)
        {
            self.event = None;
        }
        let just_ended = !self.has_previews() && self.playback.phase == PlaybackPhase::Playing;
        if just_ended || (!self.has_previews() && self.playback.phase == PlaybackPhase::Stopping) {
            self.playback.ended();
        }

        match action {
            Some(SoundAction::Rescan) => {
                self.view.feedback = Some(SoundFeedback::Rescanned);
            }
            Some(SoundAction::Select(selection))
                if self.playback.selection != Some(selection)
                    && self.selection_is_current(selection) =>
            {
                if self.stop_preview(api) {
                    self.playback.selection = Some(selection);
                    self.playback.phase = if self.has_previews() {
                        PlaybackPhase::Stopping
                    } else {
                        PlaybackPhase::Idle
                    };
                    self.view.feedback = None;
                } else {
                    self.view.feedback = Some(SoundFeedback::Failed(
                        "Could not stop the previous preview.",
                    ));
                }
            }
            Some(SoundAction::Play | SoundAction::Restart) if self.playback.selection.is_some() => {
                if self.stop_preview(api) {
                    self.playback.phase = PlaybackPhase::Starting;
                } else {
                    self.view.feedback = Some(SoundFeedback::Failed(
                        "Could not stop the previous preview.",
                    ));
                }
            }
            Some(SoundAction::StopPreview) => {
                self.playback.phase = PlaybackPhase::Stopping;
                self.view.feedback = Some(if self.stop_preview(api) {
                    SoundFeedback::Updated(if self.has_previews() {
                        "Stopping preview"
                    } else {
                        "Stopped preview"
                    })
                } else {
                    SoundFeedback::Failed("Could not stop the preview.")
                });
            }
            Some(SoundAction::SetLoop(enabled)) => {
                self.playback.looping = enabled;
                if !enabled && self.playback.phase == PlaybackPhase::Starting && just_ended {
                    self.playback.phase = PlaybackPhase::Idle;
                }
            }
            Some(SoundAction::SetPaused { playing_id, paused }) => {
                self.view.feedback = self.event.as_mut().and_then(|event| {
                    event
                        .set_paused(api, playing_id, paused)
                        .err()
                        .map(SoundFeedback::Failed)
                });
            }
            Some(SoundAction::Seek {
                playing_id,
                milliseconds,
            }) => {
                self.view.feedback = self.event.as_mut().and_then(|event| {
                    event
                        .seek(api, playing_id, milliseconds)
                        .err()
                        .map(SoundFeedback::Failed)
                });
            }
            Some(SoundAction::Bgm(_)) => {
                self.view.feedback = music_result.map(|result| {
                    result.map_or_else(SoundFeedback::Failed, SoundFeedback::Updated)
                });
            }
            Some(SoundAction::Hotkey { cue, preview }) => self.request_hotkey(
                api,
                menu.map(|menu| (menu.manager, menu.hotkey)),
                cue,
                preview,
            ),
            _ => {}
        }

        if !self.has_previews() {
            if let (PlaybackPhase::Starting, Some(selection)) =
                (self.playback.phase, self.playback.selection)
            {
                let result = self.start_preview(api, selection, menu, &live, now);
                self.playback.phase = if result.is_ok() {
                    PlaybackPhase::Playing
                } else {
                    PlaybackPhase::Idle
                };
                self.view.feedback =
                    Some(result.map_or_else(SoundFeedback::Failed, SoundFeedback::Requested));
            } else if self.playback.phase == PlaybackPhase::Stopping {
                self.playback.phase = PlaybackPhase::Idle;
            }
        }
        self.view.event = self
            .event
            .as_ref()
            .map_or_else(EventTransport::default, |event| event.transport(api));
        self.view.selection = self.playback.selection;
        self.view.playback = self.playback.phase;
        self.view.looping = self.playback.looping;
        self.view.clone()
    }

    fn selection_is_current(&self, selection: SoundSelection) -> bool {
        match selection {
            SoundSelection::Menu(_) => self.view.menu_available,
            SoundSelection::Sfx(selection) => self.view.catalogs[selection.source as usize]
                .as_ref()
                .is_some_and(|catalog| catalog.generation == selection.generation),
            SoundSelection::Ambience(selection) => self
                .view
                .ambience
                .as_ref()
                .is_some_and(|catalog| catalog.generation == selection.generation),
            SoundSelection::Dialogue(selection) => self
                .view
                .dialogue
                .as_ref()
                .is_some_and(|catalog| catalog.generation == selection.generation),
        }
    }

    fn start_preview(
        &mut self,
        api: Api,
        selection: SoundSelection,
        menu: Option<MenuSource>,
        live: &[Option<LiveContainer>; 2],
        now: Instant,
    ) -> Result<&'static str, &'static str> {
        let (container, info, label) = match selection {
            SoundSelection::Menu(sound) => {
                let unavailable = "This menu sound is unavailable.";
                let source = menu.ok_or(unavailable)?;
                let info = self
                    .menu_targets
                    .get()
                    .and_then(Option::as_ref)
                    .and_then(|targets| targets.menu_clips.as_ref())
                    .and_then(|clips| clips.selected(api, source, sound))
                    .ok_or(unavailable)?;
                (source.container, info, sound.label())
            }
            SoundSelection::Sfx(selection) => {
                let index = selection.source as usize;
                self.sfx_targets
                    .get()
                    .and_then(Option::as_ref)
                    .ok_or("Scene audio is unavailable.")?
                    .selected(
                        api,
                        live[index].as_ref(),
                        self.view.catalogs[index].as_deref(),
                        selection,
                    )?
            }
            SoundSelection::Ambience(selection) => self.ambience.selected(api, selection)?,
            SoundSelection::Dialogue(selection) => return self.dialogue.play(api, selection, now),
        };
        let targets = self
            .preview_targets
            .get_or_init(|| PreviewTargets::resolve(api))
            .as_ref()
            .ok_or("Sound previews are unavailable.")?;
        self.event = Some(targets.start(api, container, info, now)?);
        Ok(label)
    }

    fn stop_preview(&mut self, api: Api) -> bool {
        let dialogue = self.dialogue.stop(api);
        let event_stopped = self.event.as_ref().is_none_or(|event| {
            self.preview_targets
                .get()
                .and_then(Option::as_ref)
                .is_some_and(|targets| targets.stop(api, event))
        });
        if event_stopped {
            self.event = None;
        }
        dialogue && event_stopped
    }

    fn has_previews(&self) -> bool {
        self.event.is_some() || self.dialogue.active()
    }

    pub fn restore_for_reload(&mut self, api: Api) -> bool {
        if !api.game_thread_ready() {
            return self.bgm.is_restored() && !self.has_previews();
        }
        self.playback.phase = PlaybackPhase::Stopping;
        let previews_stopped = self.stop_preview(api);
        self.bgm.restore(api);
        previews_stopped && self.bgm.is_restored()
    }

    fn request_hotkey(
        &mut self,
        api: Api,
        menu: Option<(Object, Method)>,
        cue: HotkeyCue,
        preview: bool,
    ) {
        let playback = cue.request(api, menu);
        if preview {
            self.view.hotkey_preview = Some(playback.map(|()| cue.label()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Playback, PlaybackPhase};

    #[test]
    fn loop_restarts_after_natural_end_and_respects_stop() {
        let mut playback = Playback {
            phase: PlaybackPhase::Playing,
            ..Playback::default()
        };
        playback.ended();
        assert!(playback.phase == PlaybackPhase::Idle);

        playback.looping = true;
        playback.phase = PlaybackPhase::Playing;
        playback.ended();
        assert!(playback.phase == PlaybackPhase::Starting);

        playback.phase = PlaybackPhase::Stopping;
        playback.ended();
        assert!(playback.phase == PlaybackPhase::Idle);
    }
}
