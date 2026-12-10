use crate::abi::{Api, Method, Object};
use serde::Serialize;

use super::{CAMPAIGN_MANAGER, CHARACTER_CONTEXT, Game, SAVE_DATA_MANAGER, TIMELINE_EVENT_MANAGER};

const MAIN_MODE: &std::ffi::CStr = c"share.MainModeManager";

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum GamePhase {
    #[default]
    Unknown,
    Title,
    MainMenu,
    Loading,
    Playing,
    Cutscene,
    Paused,
    GameOver,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct DebugSample {
    pub phase: GamePhase,
    pub gui_input_level: Option<i32>,
    pub chapter: Option<i32>,
    pub stage: Option<i32>,
    pub campaign: Option<i32>,
    pub player_kind: Option<i32>,
    pub operation_enabled: Option<bool>,
    pub weapon_id: Option<i32>,
    pub last_loaded_slot: Option<i32>,
}

pub(super) struct DebugMethods {
    current_state: Option<Method>,
    mode_phase: Option<Method>,
    runtime_name: Option<Method>,
    string_length: Option<Method>,
    string_char: Option<Method>,
    campaign: Option<Method>,
    chapter: Option<Method>,
    stage: Option<Method>,
    kind: Option<Method>,
    operation_enabled: Option<Method>,
    timeline_status: Option<Method>,
    last_loaded_slot: Option<Method>,
}

impl DebugMethods {
    pub(super) fn resolve(api: Api) -> Self {
        let method = |ty, name, returns, arity| api.method(ty, name, returns, arity).ok();
        Self {
            current_state: method(MAIN_MODE, c"get_CurrStateType", c"System.Type", 0),
            mode_phase: method(
                MAIN_MODE,
                c"get_CurrPhase",
                c"share.MainModeManager.Phase",
                0,
            ),
            runtime_name: method(c"System.RuntimeType", c"get_Name", c"System.String", 0),
            string_length: method(c"System.String", c"get_Length", c"System.Int32", 0),
            string_char: method(
                c"System.String",
                c"get_Chars(System.Int32)",
                c"System.Char",
                1,
            ),
            campaign: method(
                CAMPAIGN_MANAGER,
                c"get_CurrentCampaign",
                c"chainsaw.CampaignID",
                0,
            ),
            chapter: method(
                CAMPAIGN_MANAGER,
                c"get_CurrentChapter",
                c"chainsaw.ChapterID",
                0,
            ),
            stage: method(
                CHARACTER_CONTEXT,
                c"get_CurrentStageID",
                c"chainsaw.StageID",
                0,
            ),
            kind: method(
                CHARACTER_CONTEXT,
                c"get_KindID",
                c"chainsaw.CharacterKindID",
                0,
            ),
            operation_enabled: method(
                CHARACTER_CONTEXT,
                c"get_OperationEnable",
                c"System.Boolean",
                0,
            ),
            timeline_status: method(
                c"chainsaw.TimelineEventPlayerInfo",
                c"get_CurrentStatus",
                c"chainsaw.TimelineEventPlayer.Status",
                0,
            ),
            last_loaded_slot: method(
                SAVE_DATA_MANAGER,
                c"get_LastLoadSuccessedGameSlot",
                c"System.Int32",
                0,
            ),
        }
    }

    fn read_phase(&self, api: Api) -> Option<GamePhase> {
        let mode = api.singleton(MAIN_MODE)?;
        let state = api.object(self.current_state?, mode)?;
        let name = api.object(self.runtime_name?, state)?;
        let name = api.string_value(self.string_length?, self.string_char?, name)?;
        if api.integer(self.mode_phase?, mode)? != 6 {
            return Some(GamePhase::Loading);
        }
        Some(match name.as_str() {
            "GameStateTitle" => GamePhase::Title,
            "GameStateMainMenu" | "GameStateAOMainMenu" | "GameStateMSMainMenu" => {
                GamePhase::MainMenu
            }
            "GameStateIngameSetup" | "GameStateInGameCleanup" | "GameStateInGameChapterChange" => {
                GamePhase::Loading
            }
            "GameStateInGame" => GamePhase::Playing,
            "GameStateInGameInterlude" | "GameStateEnding" => GamePhase::Cutscene,
            "GameStateGameOver" => GamePhase::GameOver,
            _ => GamePhase::Unknown,
        })
    }
}

impl Game {
    pub(super) fn sample_debug(
        &self,
        api: Api,
        player: Option<Object>,
        gui_input_level: Option<i32>,
    ) -> DebugSample {
        let methods = &self.debug_runtime;
        let mut phase = methods.read_phase(api).unwrap_or_default();
        if phase == GamePhase::Playing {
            phase = if self.is_pause_menu_open(api) {
                GamePhase::Paused
            } else if self.debug_cutscene_playing(api) {
                GamePhase::Cutscene
            } else if player.is_none() {
                GamePhase::Loading
            } else {
                GamePhase::Playing
            };
        }
        let campaign = api.singleton(CAMPAIGN_MANAGER);
        let identifier = |method: Option<Method>, object: Option<Object>| {
            api.integer(method?, object?).filter(|id| *id > 0)
        };
        DebugSample {
            phase,
            gui_input_level,
            chapter: identifier(methods.chapter, campaign),
            stage: identifier(methods.stage, player),
            campaign: (|| api.integer(methods.campaign?, campaign?))().filter(|id| *id >= 0),
            player_kind: identifier(methods.kind, player),
            operation_enabled: (|| api.boolean(methods.operation_enabled?, player?))(),
            weapon_id: player
                .and_then(|player| api.object(self.head_updater, player))
                .and_then(|head| self.active_weapon_id(api, head)),
            last_loaded_slot: (|| {
                api.integer(methods.last_loaded_slot?, api.singleton(SAVE_DATA_MANAGER)?)
            })()
            .filter(|slot| *slot >= 0),
        }
    }

    fn debug_cutscene_playing(&self, api: Api) -> bool {
        (|| {
            let manager = api.singleton(TIMELINE_EVENT_MANAGER)?;
            let list = api.object_field(self.convenience.timeline_list_field?, manager)?;
            let count = api.integer(self.convenience.timeline_list_count?, list)?;
            let item = self.convenience.timeline_list_item?;
            let status = self.debug_runtime.timeline_status?;
            Some((0..count.clamp(0, 64)).any(|i| {
                api.object_with_i32(item, list, i)
                    .and_then(|info| api.integer(status, info))
                    .is_some_and(|value| (2..=5).contains(&value))
            }))
        })()
        .unwrap_or(false)
    }
}
