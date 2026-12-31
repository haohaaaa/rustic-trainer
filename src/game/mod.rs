mod action_voice;
pub(crate) mod body_shape;
mod camera;
mod character_spawn;
mod costume;
mod debug_runtime;
mod dialogue_voice;
mod dynamic_ai;
mod enemies;
mod enemy_spawn_catalog;
mod extras;
mod ground_recovery;
mod hooks;
mod lighting;
mod mercenaries;
mod mesh_parts;
mod motion_bank;
mod motion_player;
mod player;
mod player_control;
mod world;

use std::collections::HashMap;
use std::ffi::CStr;
use std::time::Instant;

use crate::abi::{Api, Field, Method, Object};
use crate::config::{CheatSettings, DEFAULT_TONE_CONTRAST};
use crate::{Phase, Snapshot};

pub(crate) use character_spawn::{CharacterSpawnAction, CharacterSpawnStatus, SpawnCharacter};
use character_spawn::{CharacterSpawnMethods, CharacterSpawns};
pub(crate) use costume::{OutfitRequest, OutfitStatus, PlayerOutfitView};
use costume::{OutfitTarget, PlayerOutfitMethods, PlayerOutfitState};
pub(crate) use debug_runtime::{DebugSample, GamePhase};
pub(crate) use enemy_spawn_catalog::{EnemySpawnCatalog, enemy_name};
pub(crate) use ground_recovery::GroundRecoveryStatus;
use ground_recovery::{GroundRecovery, GroundRecoveryMethods};
pub use mercenaries::MercenariesSnapshot;
use mercenaries::{MercenariesState, MercenariesTargets};
pub(crate) use mesh_parts::{
    MeshLabel, MeshPartsAction, MeshPartsBatchAction, MeshPartsChange, MeshPartsView,
};
use mesh_parts::{MeshPartsState, MeshTargets};
pub(crate) use motion_bank::{PartnerMotionBankRequest, PartnerMotionBankView};
pub(crate) use motion_player::{MotionCatalogView, MotionPlayRequest, MotionTarget};
use motion_player::{MotionPlayerMethods, MotionPlayerState};
pub(crate) use player_control::{
    PartnerControlStatus, PlayerControlAction, PlayerControlStatus, PlayerControlView,
    playable_kind_label,
};
use player_control::{PlayerControlMethods, PlayerControlState};

pub use enemies::{EnemyEspEntry, EnemyKindEntry, MAX_ENEMY_KINDS, MAX_ESP_ENEMIES};
pub use hooks::{
    is_aim_preview_active, is_analytics_active, is_blocking_game_keyboard,
    is_waypoint_beacon_active, push_free_cam_mouse_delta, set_aim_preview_ray,
    set_analytics_active, set_block_game_input, set_free_cam_flying_active,
    set_waypoint_beacon_active, sync_hook_settings,
};
pub use lighting::{
    DEBUG_LIGHT_TAG_BACKLIGHT, DEBUG_LIGHT_TAG_FLASHLIGHT, DEBUG_LIGHT_TAG_PLAYER_TREE,
    DEBUG_LIGHT_TAG_STUDIO, DebugLightEntry, DebugLightStats, MAX_DEBUG_LIGHTS, MAX_STUDIO_LIGHTS,
    StudioLightAction, StudioLightConfig, StudioLightKind, StudioLightOrigin,
};
pub use world::{ItemEspEntry, MAX_ESP_ITEMS};

use camera::CameraTargets;
use lighting::{LightingTargets, LiveStudioLight};
use player::{
    CurrencyTargets, GodModeTargets, ItemAdderTargets, ItemTargets, MoveSpeedTargets, VestTargets,
    VisibilityStealthTargets, WeaponFeelTargets, record_ammo_stage,
};
use world::{ConvenienceTargets, ProgressionTargets, WorldTargets};

pub(super) const STAGE_HEAD_MISSING: u8 = 1;
pub(super) const STAGE_INVENTORY_MISSING: u8 = 2;
pub(super) const STAGE_NO_FIREARM: u8 = 3;
pub(super) const STAGE_WEAPON_READY: u8 = 4;

pub(super) const CHARACTER_MANAGER: &CStr = c"chainsaw.CharacterManager";
pub(super) const CHARACTER_CONTEXT: &CStr = c"chainsaw.CharacterContext";
pub(super) const PLAYER_BASE_CONTEXT: &CStr = c"chainsaw.PlayerBaseContext";
pub(super) const PARTNER_BASE_CONTEXT: &CStr = c"chainsaw.PartnerBaseContext";
pub(super) const CHARACTER_PARAMETER: &CStr = c"chainsaw.CharacterParameter";
pub(super) const PLAYER_COMMON_PARAM: &CStr = c"chainsaw.PlayerCommonParameter";
pub(super) const PLAYER_COMMON_USERDATA: &CStr = c"chainsaw.PlayerCommonParamUserData";
pub(super) const PLAYER_HEAD_UPDATER: &CStr = c"chainsaw.PlayerHeadUpdater";
pub(super) const EQUIPMENT: &CStr = c"chainsaw.Equipment";
pub(super) const PLAYER_EQUIPMENT: &CStr = c"chainsaw.PlayerEquipment";
pub(super) const ARMS: &CStr = c"chainsaw.Arms";
pub(super) const GUN: &CStr = c"chainsaw.Gun";
pub(super) const WEAPON_RETICLE_FIT_PARAM: &CStr = c"chainsaw.WeaponReticleFitParam";
pub(super) const PLAYER_CAMERA_CONTROLLER: &CStr = c"chainsaw.PlayerCameraController";
pub(super) const INVENTORY_CONTROLLER: &CStr = c"chainsaw.CsInventoryController";
pub(super) const CS_INVENTORY: &CStr = c"chainsaw.gui.inventory.CsInventory";
pub(super) const INVENTORY_ITEM_BASE: &CStr = c"chainsaw.InventoryItemBase";
pub(super) const CS_INVENTORY_ITEM: &CStr = c"chainsaw.CsInventoryItem";
pub(super) const CS_INVENTORY_LIST: &CStr =
    c"System.Collections.Generic.List`1<chainsaw.CsInventoryItem>";
pub(super) const UNIQUE_INVENTORY_CONTROLLER: &CStr = c"chainsaw.UniqueInventoryController";
pub(super) const UNIQUE_INVENTORY: &CStr = c"chainsaw.UniqueInventory";
pub(super) const UNIQUE_INVENTORY_ITEM: &CStr = c"chainsaw.UniqueInventoryItem";
pub(super) const UNIQUE_INVENTORY_LIST: &CStr =
    c"System.Collections.Generic.List`1<chainsaw.UniqueInventoryItem>";
pub(super) const KEY_ITEM_INVENTORY_CONTROLLER: &CStr = c"chainsaw.KeyItemInventoryController";
pub(super) const TREASURE_INVENTORY_CONTROLLER: &CStr = c"chainsaw.TreasureInventoryController";
pub(super) const CHAINSAW_GUI_UTIL: &CStr = c"chainsaw.ChainsawGuiUtil";
pub(super) const INVENTORY_MANAGER: &CStr = c"chainsaw.InventoryManager";
pub(super) const IN_GAME_SHOP_MANAGER: &CStr = c"chainsaw.InGameShopManager";
pub(super) const GAME_RECORD_MANAGER: &CStr = c"chainsaw.GameRecordManager";
pub(super) const GAME_CLOCK: &CStr = c"share.GameClock";
pub(super) const CAMPAIGN_MANAGER: &CStr = c"chainsaw.CampaignManager";
pub(super) const GAME_RANK_SYSTEM: &CStr = c"chainsaw.GameRankSystem";
pub(super) const GAME_STATS_MANAGER: &CStr = c"chainsaw.GameStatsManager";
pub(super) const ONGOING_STATS: &CStr = c"chainsaw.OngoingStats";
pub(super) const KILL_COUNT_ELEMENT: &CStr = c"chainsaw.GameStatsKillCountElement";
pub(super) const EX_SHOP_DATA: &CStr = c"chainsaw.ExShopData";
pub(super) const EX_SHOP_DATA_ARRAY: &CStr = c"chainsaw.ExShopData[]";
pub(super) const SYSTEM_ARRAY: &CStr = c"System.Array";
pub(super) const SAVE_DATA_MANAGER: &CStr = c"share.SaveDataManager";
pub(super) const GAME_SAVE_REQUEST_ARGS: &CStr = c"share.GameSaveRequestArgs";
pub(super) const AUTO_SAVE_SETTING: &CStr = c"chainsaw.AutoSaveSetting";
pub(super) const TIMELINE_EVENT_MANAGER: &CStr = c"chainsaw.TimelineEventManager";
pub(super) const TIMELINE_PLAYER_INFO: &CStr = c"chainsaw.TimelineEventPlayerInfo";
pub(super) const TIMELINE_PLAYER_INFO_LIST: &CStr =
    c"System.Collections.Generic.List`1<chainsaw.TimelineEventPlayerInfo>";
pub(super) const LIGHT_SWITCH_ZONE_MANAGER: &CStr = c"chainsaw.LightSwitchZoneManager";
pub(super) const CAMERA_SYSTEM: &CStr = c"chainsaw.CameraSystem";
pub(super) const MAIN_CAMERA_CONTROLLER: &CStr = c"chainsaw.MainCameraController";
pub(super) const CAMERA_CONTROLLER_ROOT: &CStr = c"chainsaw.CameraControllerRoot";
pub(super) const CAMERA_INTERPOLATION_PARAM: &CStr = c"chainsaw.CameraInterpolationParam";
pub(super) const CAMERA_POSITION_PARAM: &CStr = c"chainsaw.CameraPositionParam";
pub(super) const PLAYER_CAMERA_PARAM: &CStr = c"chainsaw.PlayerCameraParam";
pub(super) const VIA_GAME_OBJECT: &CStr = c"via.GameObject";
pub(super) const VIA_TRANSFORM: &CStr = c"via.Transform";
pub(super) const VIA_JOINT: &CStr = c"via.Joint";
pub(super) const VIA_CHARACTER_CONTROLLER: &CStr = c"via.physics.CharacterController";
pub(super) const CHAINSAW_GROUND_ADSORBER: &CStr = c"chainsaw.GroundAdsorber";
pub(super) const VIA_PHYSICS_SYSTEM: &CStr = c"via.physics.System";
pub(super) const VIA_CAST_RAY_QUERY: &CStr = c"via.physics.CastRayQuery";
pub(super) const VIA_CAST_RAY_RESULT: &CStr = c"via.physics.CastRayResult";
pub(super) const VIA_MOTION: &CStr = c"via.motion.Motion";
pub(super) const VIA_MOTION_TREE_LAYER: &CStr = c"via.motion.TreeLayer";
pub(super) const VIA_MOTION_CHAIN: &CStr = c"via.motion.Chain";
pub(super) const VIA_RENDER_MESH: &CStr = c"via.render.Mesh";
pub(super) const VIA_BEHAVIOR: &CStr = c"via.Behavior";
pub(super) const CHARACTER_LOOK_AT: &CStr = c"chainsaw.CharacterLookAt";
pub(super) const PLAYER_LOOK_AT: &CStr = c"chainsaw.PlayerLookAt";
pub(super) const LOOK_AT_REQUEST: &CStr = c"chainsaw.LookAtRequest";
pub(super) const HIT_CONTROLLER: &CStr = c"chainsaw.HitController";
pub(super) const PLAYER_COMMON_PARRY: &CStr = c"chainsaw.PlayerCommonParamUserData.Parry";
pub(super) const ENEMY_HEAD_UPDATER: &CStr = c"chainsaw.EnemyHeadUpdater";
pub(super) const RESIST_UNIT: &CStr = c"chainsaw.ResistUnit";
pub(super) const VIA_RENDER_OUTPUT: &CStr = c"via.render.RenderOutput";
pub(super) const VIA_CAMERA: &CStr = c"via.Camera";
pub(super) const VIA_SCENE_MANAGER: &CStr = c"via.SceneManager";
pub(super) const VIA_SCENE: &CStr = c"via.Scene";
pub(super) const VIA_COMPONENT: &CStr = c"via.Component";
pub(super) const VIA_COMPONENT_ARRAY: &CStr = c"via.Component[]";
pub(super) const VIA_TONE_MAPPING: &CStr = c"via.render.ToneMapping";
pub(super) const VIA_LIGHT: &CStr = c"via.render.Light";
pub(super) const VIA_POINT_LIGHT: &CStr = c"via.render.PointLight";
pub(super) const VIA_SPOT_LIGHT: &CStr = c"via.render.SpotLight";
pub(super) const VIA_IES_LIGHT: &CStr = c"via.render.IESLight";
pub(super) const VIA_PROJECTION_SPOT_LIGHT: &CStr = c"via.render.ProjectionSpotLight";
pub(super) const VIA_DIRECTIONAL_LIGHT: &CStr = c"via.render.DirectionalLight";
pub(super) const CHAINSAW_FLASHLIGHT: &CStr = c"chainsaw.Flashlight";
pub(super) const CHAINSAW_PLAYER_LIGHT_CONTROLLER: &CStr = c"chainsaw.PlayerLightController";
pub(super) const PROJECTION_SPOT_LIGHT_LIST: &CStr =
    c"System.Collections.Generic.List`1<via.render.ProjectionSpotLight>";
pub(super) const VIA_KEYBOARD_DEVICE: &CStr = c"via.hid.KeyboardDevice";
pub(super) const VIA_MOUSE_DEVICE: &CStr = c"via.hid.MouseDevice";
pub(super) const SHARE_HID_DEVICE: &CStr = c"share.hid.Device";
pub(super) const SHARE_HID_COMMAND: &CStr = c"share.hid.Command";
pub(super) const GUI_MANAGER: &CStr = c"chainsaw.GuiManager";
pub(super) const GUI_INPUT_MANAGER: &CStr = c"chainsaw.GuiInputManager";
pub(super) const HATE_CONTROLLER: &CStr = c"chainsaw.HateController";
pub(super) const PLAYER_GUI_OPEN_CLOSE_DATA: &CStr = c"chainsaw.PlayerGuiOpenCloseData";
const IN_GAME_MENU: u32 = 53;
const IN_GAME_MENU_BACKGROUND: u32 = 54;
const DEFAULT_RENDER_OUTPUT: u32 = 2;
const PAUSE_MENU_GUI_BITS_0: u64 = (1u64 << IN_GAME_MENU) | (1u64 << IN_GAME_MENU_BACKGROUND);
pub(super) const CHARACTER_CONTEXT_LIST: &CStr =
    c"System.Collections.Generic.List`1<chainsaw.CharacterContext>";
pub(super) const ENEMY_CONTEXT_LIST: &CStr =
    c"System.Collections.Generic.List`1<chainsaw.EnemyBaseContext>";
pub(super) const HIT_POINT: &CStr = c"chainsaw.HitPoint";

pub(super) const ITEM: &CStr = c"chainsaw.Item";
pub(super) const WEAPON_ITEM: &CStr = c"chainsaw.WeaponItem";
pub(super) const CUSTOM_LEVEL_IN_WEAPON: &CStr = c"chainsaw.CustomLevelInWeapon";
pub(super) const LEVEL_IN_WEAPON: &CStr = c"chainsaw.LevelInWeapon";
pub(super) const COMMON_LEVEL_LIST: &CStr =
    c"System.Collections.Generic.List`1<chainsaw.CommonLevelInWeapon>";
pub(super) const INDIVIDUAL_LEVEL_LIST: &CStr =
    c"System.Collections.Generic.List`1<chainsaw.IndividualLevelInWeapon>";
pub(super) const LIMIT_BREAK_LEVEL_LIST: &CStr =
    c"System.Collections.Generic.List`1<chainsaw.LimitBreakLevelInWeapon>";
pub(super) const INVENTORY_CONTROLLER_BASE: &CStr = c"chainsaw.InventoryControllerBase";
pub(super) const DROP_ITEM: &CStr = c"chainsaw.DropItem";
pub(super) const ENEMY_BASE_CONTEXT: &CStr = c"chainsaw.EnemyBaseContext";
pub(super) const CHARACTER_BODY_UPDATER: &CStr = c"chainsaw.CharacterBodyUpdater";
pub(super) const PLAYER_BODY_UPDATER: &CStr = c"chainsaw.PlayerBodyUpdater";
pub(super) const NATURE_CONDITION_DRIVER: &CStr = c"chainsaw.CharacterBodyNatureConditionDriver";
pub(super) const CHARACTER_RAIN_SHADER_PARAM: &CStr = c"chainsaw.CharacterRainShaderParam";
pub(super) const GM_ASHLEY_LANTERN: &CStr = c"chainsaw.GmAshleyLantern";
pub(super) const VIA_APPLICATION: &CStr = c"via.Application";

pub(super) const EQUIP_TYPE_MAIN: i32 = 0;
pub(super) const EQUIP_TYPE_SUB: i32 = 1;
pub(super) const BROKEN_KNIFE_ITEM_ID: i32 = 117_604_800;
pub(super) const INFINITE_ITEM_COUNT: i32 = 999;
pub(super) const MAX_CURRENCY: i32 = 999_999_999;
pub(super) const MICROSECONDS_PER_SECOND: u64 = 1_000_000;
pub(super) const MAX_PLAY_TIME_SECS: u64 = 999 * 3600 + 59 * 60 + 59;

pub const DIFFICULTY_ASSISTED: i32 = 10;
pub const DIFFICULTY_STANDARD: i32 = 20;
pub const DIFFICULTY_HARDCORE: i32 = 30;
pub const DIFFICULTY_PROFESSIONAL: i32 = 40;

pub fn difficulty_label(code: i32) -> &'static str {
    match code {
        DIFFICULTY_ASSISTED => "Assisted",
        DIFFICULTY_STANDARD => "Standard",
        DIFFICULTY_HARDCORE => "Hardcore",
        DIFFICULTY_PROFESSIONAL => "Professional",
        _ => "Unknown",
    }
}

pub fn format_play_time(total_secs: u64) -> String {
    let hours = total_secs / 3600;
    let minutes = (total_secs % 3600) / 60;
    let seconds = total_secs % 60;
    format!("{hours:02}:{minutes:02}:{seconds:02}")
}

pub(super) const USERDATA_PARAM_FIELDS: [&CStr; 4] = [
    c"_PlayerCommonParamUserData",
    c"_PlayerCommonParamUserData_Assisted",
    c"_PlayerCommonParamUserData_Hardcore",
    c"_PlayerCommonParamUserData_Professional",
];

pub(super) const MOVE_SPEED_FIELDS: [&CStr; 8] = [
    c"_WalkSpeedRate",
    c"_RunSpeedRate",
    c"_NarrowWalkSpeedRate",
    c"_NarrowRunSpeedRate",
    c"_HoldWalkSpeedRate",
    c"_BattleWalkSpeedRate",
    c"_BattleRunSpeedRate",
    c"_WalkStartSpeedRate",
];

pub(super) const RETICLE_FIT_FIELDS: [&CStr; 4] = [
    c"_HoldAddPoint",
    c"_MoveSubPoint",
    c"_CameraSubPoint",
    c"_ShootSubPoint",
];

pub(super) const RETICLE_FIT_TARGET_VALUES: [f32; RETICLE_FIT_FIELDS.len()] =
    [1000.0, 0.0, 0.0, 0.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]

pub struct Meter {
    pub current: i32,
    pub maximum: i32,
}

impl Meter {
    pub fn read(current: i32, maximum: i32) -> Option<Self> {
        (current >= 0 && maximum > 0).then_some(Self { current, maximum })
    }

    pub fn needs_refill(self, enabled: bool, allow_empty: bool) -> bool {
        enabled && self.current < self.maximum && (allow_empty || self.current > 0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum AimRaycast {
    #[default]
    Pending,
    Unavailable,
    Miss,
    Hit([f32; 3]),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LaserBeam {
    pub start: [f32; 3],
    pub end: [f32; 3],
    pub hit: bool,
}

impl AimRaycast {
    pub fn destination(self, sky_fallback: Option<[f32; 3]>) -> Option<[f32; 3]> {
        match self {
            Self::Hit(position) => Some(position),
            Self::Miss => sky_fallback,
            Self::Pending | Self::Unavailable => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capabilities {
    pub god_mode: bool,
    pub move_speed: bool,
    pub no_recoil: bool,
    pub fit_crosshair: bool,
    pub full_auto: bool,
    pub fire_rate: bool,
    pub reload_speed: bool,
    pub durability: bool,
    pub items: bool,
    pub vest: bool,
    pub ptas: bool,
    pub spinels: bool,
    pub extra_points: bool,
    pub game_speed: bool,
    pub game_clock: bool,
    pub save_count: bool,
    pub difficulty: bool,
    pub game_rank: bool,
    pub kill_count: bool,
    pub unlock_bonus: bool,
    pub quick_save: bool,
    pub auto_save_on_pro: bool,
    pub skip_cutscenes: bool,
    pub skip_comms: bool,
    pub flashlight: bool,
    pub hide_ui: bool,
    pub blackout_pause_menu: bool,
    pub hide_character: bool,
    pub stealth: bool,
    pub teleport: bool,
    pub noclip: bool,
    pub ground_recovery: bool,
    pub teleport_partner: bool,
    pub partner_health: bool,
    pub enemies: bool,
    pub item_adder: bool,
    pub camera_fov: bool,
    pub third_person_rifle_aim: bool,
    pub laser_beam: bool,
    pub camera_offset: bool,
    pub free_cam: bool,
    pub lighting_tonemap: bool,
    pub lighting_flashlight: bool,
    pub lighting_scene: bool,
    pub lighting_studio: bool,
    pub item_esp: bool,
    pub weapon_upgrades: bool,
    pub remove_item: bool,
    pub lantern: bool,
    pub wet_dirty: bool,
    pub holster_hide: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActionRequests {
    pub set_health: Option<i32>,
    pub restore_full_health: bool,
    pub set_partner_health: Option<i32>,
    pub set_ammo: Option<i32>,
    pub set_durability: Option<i32>,
    pub set_vest: Option<i32>,
    pub refill_ammo: bool,
    pub repair_durability: bool,
    pub repair_vest: bool,
    pub set_ptas: Option<i32>,
    pub add_ptas: i32,
    pub set_spinels: Option<i32>,
    pub add_spinels: i32,
    pub add_extra_points: i32,
    pub set_play_time_secs: Option<u64>,
    pub add_play_time_secs: i64,
    pub set_save_count: Option<i32>,
    pub set_difficulty: Option<i32>,
    pub set_kill_count: Option<i32>,
    pub set_action_point: Option<f32>,
    pub set_item_point: Option<f32>,
    pub unlock_all_bonuses: bool,
    pub quick_save_slot: Option<i32>,
    pub skip_cutscene_now: bool,
    pub skip_comms_now: bool,
    pub teleport_to: Option<[f32; 3]>,
    pub blink_forward: bool,
    pub release_wallhack_hover: bool,
    pub recover_ground: bool,
    pub set_player_motion_frame: Option<f32>,
    pub player_mesh_parts: Option<MeshPartsAction>,
    pub partner_mesh_parts: Option<MeshPartsAction>,
    pub player_mesh_parts_batch: Option<MeshPartsBatchAction>,
    pub partner_mesh_parts_batch: Option<MeshPartsBatchAction>,
    pub player_outfit: Option<OutfitRequest>,
    pub partner_outfit: Option<OutfitRequest>,
    pub partner_motion_bank: Option<PartnerMotionBankRequest>,
    pub motion_select: Option<(MotionTarget, u32)>,
    pub motion_rescan: bool,
    pub motion_play: Option<MotionPlayRequest>,
    pub sound_action: Option<crate::sound::SoundAction>,
    pub pack_action: Option<crate::pack::runtime::PackAction>,
    pub motion_lock: Option<Option<MotionPlayRequest>>,
    pub motion_set_frame: Option<f32>,
    pub motion_step_frame: Option<f32>,
    pub motion_set_paused: Option<bool>,
    pub motion_set_speed: Option<Option<f32>>,
    pub motion_set_loop: Option<bool>,
    pub motion_reset: bool,
    pub teleport_player_to_partner: bool,
    pub swap_player_partner: bool,
    pub set_player_yaw: Option<f32>,
    pub face_player_to_partner: bool,
    pub face_player_to_camera: bool,
    pub step_player_pose: bool,
    pub teleport_partner: bool,
    pub teleport_partner_to: Option<[f32; 3]>,
    pub partner_beside_player: bool,
    pub set_partner_yaw: Option<f32>,
    pub face_partner_to_player: bool,
    pub face_partner_to_camera: bool,
    pub face_each_other: bool,
    pub step_partner_pose: bool,
    pub rescue_partner: bool,
    pub partner_spawn: Option<CharacterSpawnAction>,
    pub player_control: Option<PlayerControlAction>,
    pub enemy_spawn: Option<CharacterSpawnAction>,
    pub weaken_all_enemies: bool,
    pub move_enemies_to_player: bool,
    pub spawn_item: Option<(i32, i32)>,
    pub remove_item: Option<(i32, i32)>,
    pub upgrade_all_weapons: bool,
    pub unlock_exclusive_upgrades: bool,
    pub reset_free_cam_roll: bool,
    pub teleport_player_to_free_cam: bool,
    pub teleport_partner_to_free_cam: bool,
    pub studio_light: Option<StudioLightAction>,
    pub dump_lights_to_log: bool,
    pub merc_set_time_left: Option<f32>,
    pub merc_add_time_left: Option<f32>,
    pub merc_set_time_spent: Option<f32>,
    pub merc_set_combo: Option<i32>,
    pub merc_set_max_combo: Option<i32>,
    pub merc_set_kills: Option<i32>,
    pub merc_fill_mayhem: bool,
    pub merc_start_mayhem: bool,
    pub merc_end_mayhem: bool,
    pub trigger_melee_kick: bool,
    pub trigger_melee_spin_kick: bool,
    pub trigger_melee_knife: bool,
    pub trigger_melee_stomp: bool,
    pub stagger_nearby_enemies: bool,
    pub knockdown_nearby_enemies: bool,
    pub open_merchant: bool,
    pub max_attache_case: bool,
    pub unlock_all_charms: bool,
    pub refill_all_stacks: bool,
    pub vacuum_loot: bool,
    pub shooting_range_max_score: bool,
    pub reload_checkpoint: bool,
}

impl ActionRequests {
    pub fn any_pending(&self) -> bool {
        self.set_health.is_some()
            || self.restore_full_health
            || self.set_partner_health.is_some()
            || self.set_ammo.is_some()
            || self.set_durability.is_some()
            || self.set_vest.is_some()
            || self.refill_ammo
            || self.repair_durability
            || self.repair_vest
            || self.set_ptas.is_some()
            || self.add_ptas != 0
            || self.set_spinels.is_some()
            || self.add_spinels != 0
            || self.add_extra_points != 0
            || self.set_play_time_secs.is_some()
            || self.add_play_time_secs != 0
            || self.set_save_count.is_some()
            || self.set_difficulty.is_some()
            || self.set_kill_count.is_some()
            || self.set_action_point.is_some()
            || self.set_item_point.is_some()
            || self.unlock_all_bonuses
            || self.quick_save_slot.is_some()
            || self.skip_cutscene_now
            || self.skip_comms_now
            || self.teleport_to.is_some()
            || self.blink_forward
            || self.release_wallhack_hover
            || self.recover_ground
            || self.set_player_motion_frame.is_some()
            || self.player_mesh_parts.is_some()
            || self.partner_mesh_parts.is_some()
            || self.player_mesh_parts_batch.is_some()
            || self.partner_mesh_parts_batch.is_some()
            || self.player_outfit.is_some()
            || self.partner_outfit.is_some()
            || self.partner_motion_bank.is_some()
            || self.motion_select.is_some()
            || self.motion_rescan
            || self.motion_play.is_some()
            || self.sound_action.is_some()
            || self.pack_action.is_some()
            || self.motion_lock.is_some()
            || self.motion_set_frame.is_some()
            || self.motion_step_frame.is_some()
            || self.motion_set_paused.is_some()
            || self.motion_set_speed.is_some()
            || self.motion_set_loop.is_some()
            || self.motion_reset
            || self.teleport_player_to_partner
            || self.swap_player_partner
            || self.set_player_yaw.is_some()
            || self.face_player_to_partner
            || self.face_player_to_camera
            || self.step_player_pose
            || self.teleport_partner
            || self.teleport_partner_to.is_some()
            || self.partner_beside_player
            || self.set_partner_yaw.is_some()
            || self.face_partner_to_player
            || self.face_partner_to_camera
            || self.face_each_other
            || self.step_partner_pose
            || self.rescue_partner
            || self.partner_spawn.is_some()
            || self.player_control.is_some()
            || self.enemy_spawn.is_some()
            || self.weaken_all_enemies
            || self.move_enemies_to_player
            || self.spawn_item.is_some()
            || self.remove_item.is_some()
            || self.upgrade_all_weapons
            || self.unlock_exclusive_upgrades
            || self.reset_free_cam_roll
            || self.teleport_player_to_free_cam
            || self.teleport_partner_to_free_cam
            || self.studio_light.is_some()
            || self.dump_lights_to_log
            || self.merc_set_time_left.is_some()
            || self.merc_add_time_left.is_some()
            || self.merc_set_time_spent.is_some()
            || self.merc_set_combo.is_some()
            || self.merc_set_max_combo.is_some()
            || self.merc_set_kills.is_some()
            || self.merc_fill_mayhem
            || self.merc_start_mayhem
            || self.merc_end_mayhem
            || self.trigger_melee_kick
            || self.trigger_melee_spin_kick
            || self.trigger_melee_knife
            || self.trigger_melee_stomp
            || self.stagger_nearby_enemies
            || self.knockdown_nearby_enemies
            || self.open_merchant
            || self.max_attache_case
            || self.unlock_all_charms
            || self.refill_all_stacks
            || self.vacuum_loot
            || self.shooting_range_max_score
            || self.reload_checkpoint
    }

    pub fn merge_from(&mut self, next: Self) {
        if let Some(outfit) = next.player_outfit {
            self.player_outfit = Some(outfit);
        }
        if let Some(outfit) = next.partner_outfit {
            self.partner_outfit = Some(outfit);
        }
        if let Some(bank) = next.partner_motion_bank {
            self.partner_motion_bank = Some(bank);
        }
        if let Some(action) = next.sound_action {
            self.sound_action = Some(action);
        }
        if let Some(action) = next.pack_action {
            self.pack_action = Some(action);
        }
        if let Some(health) = next.set_health {
            self.set_health = Some(health);
        }
        self.restore_full_health |= next.restore_full_health;
        if let Some(partner_hp) = next.set_partner_health {
            self.set_partner_health = Some(partner_hp);
        }
        if let Some(ammo) = next.set_ammo {
            self.set_ammo = Some(ammo);
        }
        if let Some(durability) = next.set_durability {
            self.set_durability = Some(durability);
        }
        if let Some(vest) = next.set_vest {
            self.set_vest = Some(vest);
        }
        self.refill_ammo |= next.refill_ammo;
        self.repair_durability |= next.repair_durability;
        self.repair_vest |= next.repair_vest;
        if let Some(ptas) = next.set_ptas {
            self.set_ptas = Some(ptas);
            self.add_ptas = 0;
        }
        self.add_ptas = self.add_ptas.saturating_add(next.add_ptas);
        if let Some(spinels) = next.set_spinels {
            self.set_spinels = Some(spinels);
            self.add_spinels = 0;
        }
        self.add_spinels = self.add_spinels.saturating_add(next.add_spinels);
        self.add_extra_points = self.add_extra_points.saturating_add(next.add_extra_points);
        if let Some(secs) = next.set_play_time_secs {
            self.set_play_time_secs = Some(secs);
            self.add_play_time_secs = 0;
        }
        self.add_play_time_secs = self
            .add_play_time_secs
            .saturating_add(next.add_play_time_secs);
        if let Some(saves) = next.set_save_count {
            self.set_save_count = Some(saves);
        }
        if let Some(diff) = next.set_difficulty {
            self.set_difficulty = Some(diff);
        }
        if let Some(kills) = next.set_kill_count {
            self.set_kill_count = Some(kills);
        }
        if let Some(ap) = next.set_action_point {
            self.set_action_point = Some(ap);
        }
        if let Some(ip) = next.set_item_point {
            self.set_item_point = Some(ip);
        }
        self.unlock_all_bonuses |= next.unlock_all_bonuses;
        if let Some(slot) = next.quick_save_slot {
            self.quick_save_slot = Some(slot);
        }
        self.skip_cutscene_now |= next.skip_cutscene_now;
        self.skip_comms_now |= next.skip_comms_now;
        if let Some(pos) = next.teleport_to {
            self.teleport_to = Some(pos);
        }
        self.blink_forward |= next.blink_forward;
        self.release_wallhack_hover |= next.release_wallhack_hover;
        self.recover_ground |= next.recover_ground;
        if let Some(frame) = next.set_player_motion_frame {
            self.set_player_motion_frame = Some(frame);
        }
        if let Some(action) = next.player_mesh_parts {
            self.player_mesh_parts = Some(action);
        }
        if let Some(action) = next.partner_mesh_parts {
            self.partner_mesh_parts = Some(action);
        }
        if let Some(batch) = next.player_mesh_parts_batch {
            self.player_mesh_parts_batch = Some(batch);
        }
        if let Some(batch) = next.partner_mesh_parts_batch {
            self.partner_mesh_parts_batch = Some(batch);
        }
        if let Some(select) = next.motion_select {
            self.motion_select = Some(select);
        }
        self.motion_rescan |= next.motion_rescan;
        if let Some(play) = next.motion_play {
            self.motion_play = Some(play);
        }
        if let Some(lock) = next.motion_lock {
            self.motion_lock = Some(lock);
        }
        if let Some(frame) = next.motion_set_frame {
            self.motion_set_frame = Some(frame);
        }
        if let Some(delta) = next.motion_step_frame {
            self.motion_step_frame = Some(self.motion_step_frame.unwrap_or(0.0) + delta);
        }
        if let Some(paused) = next.motion_set_paused {
            self.motion_set_paused = Some(paused);
        }
        if let Some(speed) = next.motion_set_speed {
            self.motion_set_speed = Some(speed);
        }
        if let Some(loop_en) = next.motion_set_loop {
            self.motion_set_loop = Some(loop_en);
        }
        self.motion_reset |= next.motion_reset;
        self.teleport_player_to_partner |= next.teleport_player_to_partner;
        self.swap_player_partner |= next.swap_player_partner;
        if let Some(yaw) = next.set_player_yaw {
            self.set_player_yaw = Some(yaw);
        }
        self.face_player_to_partner |= next.face_player_to_partner;
        self.face_player_to_camera |= next.face_player_to_camera;
        self.step_player_pose |= next.step_player_pose;
        self.teleport_partner |= next.teleport_partner;
        if let Some(pos) = next.teleport_partner_to {
            self.teleport_partner_to = Some(pos);
        }
        self.partner_beside_player |= next.partner_beside_player;
        if let Some(yaw) = next.set_partner_yaw {
            self.set_partner_yaw = Some(yaw);
        }
        self.face_partner_to_player |= next.face_partner_to_player;
        self.face_partner_to_camera |= next.face_partner_to_camera;
        self.face_each_other |= next.face_each_other;
        self.step_partner_pose |= next.step_partner_pose;
        self.rescue_partner |= next.rescue_partner;
        if let Some(action) = next.partner_spawn {
            self.partner_spawn = Some(action);
        }
        if let Some(action) = next.player_control {
            self.player_control = Some(action);
        }
        if let Some(action) = next.enemy_spawn {
            self.enemy_spawn = Some(action);
        }
        self.weaken_all_enemies |= next.weaken_all_enemies;
        self.move_enemies_to_player |= next.move_enemies_to_player;
        if let Some(spawn) = next.spawn_item {
            self.spawn_item = Some(spawn);
        }
        if let Some(rem) = next.remove_item {
            self.remove_item = Some(rem);
        }
        self.upgrade_all_weapons |= next.upgrade_all_weapons;
        self.unlock_exclusive_upgrades |= next.unlock_exclusive_upgrades;
        self.reset_free_cam_roll |= next.reset_free_cam_roll;
        self.teleport_player_to_free_cam |= next.teleport_player_to_free_cam;
        self.teleport_partner_to_free_cam |= next.teleport_partner_to_free_cam;
        if let Some(action) = next.studio_light {
            self.studio_light = Some(action);
        }
        self.dump_lights_to_log |= next.dump_lights_to_log;
        if let Some(v) = next.merc_set_time_left {
            self.merc_set_time_left = Some(v);
        }
        if let Some(v) = next.merc_add_time_left {
            self.merc_add_time_left = Some(self.merc_add_time_left.unwrap_or(0.0) + v);
        }
        if let Some(v) = next.merc_set_time_spent {
            self.merc_set_time_spent = Some(v);
        }
        if let Some(v) = next.merc_set_combo {
            self.merc_set_combo = Some(v);
        }
        if let Some(v) = next.merc_set_max_combo {
            self.merc_set_max_combo = Some(v);
        }
        if let Some(v) = next.merc_set_kills {
            self.merc_set_kills = Some(v);
        }
        self.merc_fill_mayhem |= next.merc_fill_mayhem;
        self.merc_start_mayhem |= next.merc_start_mayhem;
        self.merc_end_mayhem |= next.merc_end_mayhem;
        self.trigger_melee_kick |= next.trigger_melee_kick;
        self.trigger_melee_spin_kick |= next.trigger_melee_spin_kick;
        self.trigger_melee_knife |= next.trigger_melee_knife;
        self.trigger_melee_stomp |= next.trigger_melee_stomp;
        self.stagger_nearby_enemies |= next.stagger_nearby_enemies;
        self.knockdown_nearby_enemies |= next.knockdown_nearby_enemies;
        self.open_merchant |= next.open_merchant;
        self.max_attache_case |= next.max_attache_case;
        self.unlock_all_charms |= next.unlock_all_charms;
        self.refill_all_stacks |= next.refill_all_stacks;
        self.vacuum_loot |= next.vacuum_loot;
        self.shooting_range_max_score |= next.shooting_range_max_score;
        self.reload_checkpoint |= next.reload_checkpoint;
    }
}

#[derive(Default)]
pub(super) struct TonemapBaseline {
    pub(super) exposure: Option<(f32, i32)>,
    pub(super) contrast: Option<f32>,
    pub(super) vignetting: Option<i32>,
    pub(super) vignetting_brightness: Option<f32>,
}

impl TonemapBaseline {
    pub(super) fn is_empty(&self) -> bool {
        self.exposure.is_none()
            && self.contrast.is_none()
            && self.vignetting.is_none()
            && self.vignetting_brightness.is_none()
    }
}

#[derive(Clone, Copy, Debug)]
struct PlayerWallhackOverrides {
    cc_addr: usize,
    orig_enabled: bool,
    orig_jump: bool,
    orig_gravity_dir: [f32; 3],
    adsorber_addr: Option<usize>,
    orig_fall_limit: f32,
    flip_enabled: bool,
    ground_y: Option<f32>,
    descending: bool,
    last_tick: Option<Instant>,
}

#[derive(Clone, Copy, Debug, Default)]
enum PlayerWallhackState {
    #[default]
    Inactive,
    Overriding(PlayerWallhackOverrides),
    YieldingToTraversal,
}

#[derive(Default)]
pub struct GameState {
    character_spawns: CharacterSpawns,
    pub(crate) body_shapes: body_shape::BodyShapeState,
    last_god_mode: Option<(usize, bool)>,
    last_partner_god_mode: Option<bool>,
    speed_baselines: HashMap<usize, ([f32; MOVE_SPEED_FIELDS.len()], f32)>,
    reticle_baselines: HashMap<usize, ([f32; RETICLE_FIT_FIELDS.len()], bool)>,
    last_game_speed: Option<f32>,
    frozen_play_time_us: Option<u64>,
    last_rank_locked: Option<bool>,
    last_hide_ui: Option<bool>,
    pause_blackout_active: bool,
    hidden_player_objects: HashMap<usize, bool>,
    hidden_partner_objects: HashMap<usize, bool>,
    frozen_player_pos: Option<[f32; 3]>,
    char_ctrl_disabled: bool,
    noclip_player: Option<usize>,
    noclip_pos: Option<[f32; 3]>,
    noclip_last_tick: Option<Instant>,
    player_wallhack: PlayerWallhackState,
    ground_recovery: GroundRecovery,
    disabled_chain_components: HashMap<usize, bool>,
    pub(crate) mesh_parts: MeshPartsState,
    pub(crate) partner_mesh_parts: MeshPartsState,
    pub(crate) player_outfit: PlayerOutfitState,
    pub(crate) partner_outfit: PlayerOutfitState,
    pub(crate) pack_actors: crate::pack::runtime::OutfitActors,
    pub(crate) motion_bank: motion_bank::MotionBankState,
    pub(crate) partner_motion_bank: motion_bank::PartnerMotionBankState,
    pub(crate) action_voice: action_voice::ActionVoiceState,
    dialogue_voice: dialogue_voice::DialogueVoiceState,
    pub(crate) motion_player: MotionPlayerState,
    pub(crate) player_control: PlayerControlState,
    pub(crate) mercenaries: MercenariesState,
    danger_baselines: HashMap<usize, (f32, i32)>,
    parry_baselines: HashMap<usize, (f32, f32)>,
    enemy_wince_baselines: HashMap<usize, (f32, f32)>,
    look_at_disabled: bool,
    no_stagger_active: bool,
    frozen_enemy_positions: HashMap<usize, [f32; 3]>,
    enemies_frozen: bool,
    enemy_last_hp: HashMap<usize, i32>,
    total_damage_dealt: u64,
    max_hit_damage: i32,
    camera_param_baselines: HashMap<usize, (f32, [f32; 3])>,
    free_cam_active: bool,
    free_cam_pos: [f32; 3],
    free_cam_yaw: f32,
    free_cam_pitch: f32,
    free_cam_roll: f32,
    free_cam_last_tick: Option<Instant>,
    last_scene_addr: usize,
    tonemap_baselines: HashMap<usize, TonemapBaseline>,
    flashlight_baselines: HashMap<usize, (f32, f32, f32, f32, [f32; 3])>,
    backlight_baselines: HashMap<usize, (bool, f32, [f32; 3])>,
    sun_baselines: HashMap<usize, (f32, [f32; 3])>,
    darkroom_baselines: HashMap<usize, bool>,
    last_scene_light_scan: Option<Instant>,
    studio_lights: Vec<LiveStudioLight>,
    next_studio_light_id: u32,
    enemy_speed_baselines: HashMap<usize, f32>,
    enemy_scale_baselines: HashMap<usize, (f32, [f32; 3])>,
    enemy_hp_baselines: HashMap<usize, (i32, f32)>,
    hidden_enemy_objects: HashMap<usize, bool>,
    player_scale_baseline: Option<(usize, [f32; 3])>,
    player_time_scale_baseline: Option<(usize, f32)>,
    player_pose_step_until: Option<Instant>,
    partner_pose_step_until: Option<Instant>,
    hidden_weapon_objects: HashMap<usize, bool>,
    partner_scale_baselines: HashMap<usize, [f32; 3]>,
    partner_speed_baselines: HashMap<usize, f32>,
    frozen_partner_positions: HashMap<usize, [f32; 3]>,
    frozen_partner_axis_anchors: HashMap<usize, [f32; 3]>,
    partners_frozen: bool,
    partner_kidnap_blocked: bool,
    frozen_axis_anchor: Option<[f32; 3]>,
    holster_hidden: bool,
    shadow_baselines: HashMap<usize, (f32, f32)>,
    light_dist_baselines: HashMap<usize, f32>,
    sun_shadow_dist_baselines: HashMap<usize, f32>,
    last_lantern_style: Option<i32>,
    last_item_esp_scan: Option<Instant>,
    cached_esp_items: Vec<ItemEspEntry>,
}

impl GameState {
    pub fn is_clean_for_reload(&self, defaults: &CheatSettings) -> bool {
        !self.needs_sync(defaults)
            && self.frozen_partner_axis_anchors.is_empty()
            && !self.mesh_parts.has_overrides()
            && !self.partner_mesh_parts.has_overrides()
            && self.partner_outfit.restore_request().is_none()
            && !self.partner_motion_bank.is_overridden()
    }

    pub fn needs_sync(&self, settings: &CheatSettings) -> bool {
        self.character_spawns.needs_sync()
            || self.body_shapes.has_targets()
            || self.player_control.has_partner_control()
            || self.player_outfit.pending()
            || self.partner_outfit.pending()
            || (self.motion_bank.is_overridden()
                && settings.motion_bank_preset == crate::config::MotionBankPreset::Original)
            || (self.action_voice.is_overridden()
                && settings.action_voice_preset == crate::config::ActionVoicePreset::Original
                && settings.character_voice_languages.leon
                    == crate::config::ActionVoiceLanguage::Game)
            || (self.dialogue_voice.is_active()
                && settings.character_voice_languages == Default::default())
            || self.motion_player.has_active_overrides()
            || self
                .last_god_mode
                .is_some_and(|(_, active)| active != settings.god_mode)
            || self
                .last_partner_god_mode
                .is_some_and(|active| active != settings.partner_god_mode)
            || self
                .speed_baselines
                .values()
                .any(|&(_, mult)| (mult - settings.move_speed).abs() > 0.001)
            || self
                .reticle_baselines
                .values()
                .any(|&(_, applied)| applied != settings.fit_crosshair)
            || self
                .last_game_speed
                .is_some_and(|prev| (prev - settings.game_speed).abs() > 0.001)
            || self
                .last_rank_locked
                .is_some_and(|locked| locked != settings.lock_game_rank)
            || self
                .last_hide_ui
                .is_some_and(|hidden| hidden != settings.hide_ui)
            || (self.pause_blackout_active && !settings.blackout_pause_menu)
            || (!self.hidden_player_objects.is_empty() && !settings.hide_player_model)
            || (!self.hidden_partner_objects.is_empty() && !settings.hide_partner_model)
            || (self.char_ctrl_disabled && !settings.freeze_position && !settings.noclip)
            || (!matches!(self.player_wallhack, PlayerWallhackState::Inactive)
                && !settings.wallhack)
            || (!self.disabled_chain_components.is_empty() && !settings.freeze_player_physics)
            || (!self.danger_baselines.is_empty() && !settings.injured_pose)
            || (!self.parry_baselines.is_empty() && !settings.easy_perfect_parry)
            || (!self.enemy_wince_baselines.is_empty() && !settings.instant_stagger)
            || (self.look_at_disabled
                && settings.look_at_mode != crate::config::LookAtMode::Disable)
            || (self.no_stagger_active && !settings.no_stagger_anti_grab)
            || (self.enemies_frozen && !settings.freeze_enemies)
            || (!self.camera_param_baselines.is_empty() && !settings.camera_overrides_active())
            || (self.free_cam_active && !settings.free_cam)
            || (!self.tonemap_baselines.is_empty()
                && !settings.manual_exposure
                && (settings.tone_contrast - DEFAULT_TONE_CONTRAST).abs() <= 0.01
                && !settings.disable_vignette
                && (settings.vignette_brightness - crate::config::DEFAULT_VIGNETTE_BRIGHTNESS)
                    .abs()
                    <= 0.01)
            || (!self.flashlight_baselines.is_empty() && !settings.flashlight_overrides_active())
            || (!self.backlight_baselines.is_empty()
                && !settings.player_backlight_overrides_active())
            || (!self.sun_baselines.is_empty() && !settings.sun_overrides_active())
            || (!self.darkroom_baselines.is_empty() && !settings.darkroom_mode)
            || (!self.shadow_baselines.is_empty()
                && (settings.shadow_coarseness - crate::config::DEFAULT_SHADOW_COARSENESS).abs()
                    <= 0.01)
            || ((!self.light_dist_baselines.is_empty()
                || !self.sun_shadow_dist_baselines.is_empty())
                && (settings.lighting_distance - crate::config::DEFAULT_LIGHTING_DISTANCE).abs()
                    <= 0.01)
            || (!self.enemy_speed_baselines.is_empty()
                && !settings.freeze_all_characters
                && (settings.enemy_speed - crate::config::DEFAULT_ENEMY_SPEED).abs() <= 0.01)
            || (!self.enemy_scale_baselines.is_empty()
                && (settings.enemy_scale - crate::config::DEFAULT_CHAR_SCALE).abs() <= 0.01)
            || (!self.enemy_hp_baselines.is_empty()
                && (settings.enemy_hp_multiplier - crate::config::DEFAULT_ENEMY_HP_MULT).abs()
                    <= 0.01)
            || (!self.hidden_enemy_objects.is_empty() && !settings.enemy_invisible)
            || (self.player_scale_baseline.is_some()
                && (settings.player_scale - crate::config::DEFAULT_CHAR_SCALE).abs() <= 0.01)
            || (self.player_time_scale_baseline.is_some()
                && !settings.freeze_player_animation
                && !settings.freeze_all_characters
                && (settings.player_time_scale - crate::config::DEFAULT_PLAYER_TIME_SCALE).abs()
                    <= 0.01)
            || self.player_pose_step_until.is_some()
            || self.partner_pose_step_until.is_some()
            || (!self.hidden_weapon_objects.is_empty() && !settings.hide_equipped_weapon)
            || (!self.partner_scale_baselines.is_empty()
                && (settings.partner_scale - crate::config::DEFAULT_CHAR_SCALE).abs() <= 0.01)
            || (!self.partner_speed_baselines.is_empty()
                && !settings.freeze_partner_animation
                && !settings.freeze_all_characters
                && (settings.partner_speed - crate::config::DEFAULT_SPEED).abs() <= 0.01)
            || (self.partners_frozen && !settings.freeze_partner_position)
            || (self.partner_kidnap_blocked && !settings.partner_ignore_enemies)
            || (self.holster_hidden && !settings.hide_holstered_weapons)
            || !self.studio_lights.is_empty()
    }
}

pub struct Game {
    debug_runtime: debug_runtime::DebugMethods,
    player_context: Method,
    context_ready: Method,
    context_eliminated: Method,
    hit_point: Method,
    head_updater: Method,
    equipment: Method,
    equip_weapon_id: Option<Method>,
    last_equip_weapon_id: Option<Method>,
    inventory: Method,
    cs_inventory: Method,
    cs_equipped_item: Method,
    cs_inventory_items_field: Option<Field>,
    cs_list_count: Method,
    cs_list_item: Method,
    inv_item_field: Option<Field>,
    inv_item_inner: Method,
    health: Method,
    max_health: Method,
    set_health: Method,
    ammo: Method,
    max_ammo: Method,
    weapon_id: Option<Method>,
    set_ammo: Method,
    force_set_ammo: Method,
    ammo_count_field: Option<Field>,
    god_mode: GodModeTargets,
    move_speed: MoveSpeedTargets,
    weapon_feel: WeaponFeelTargets,
    progression: ProgressionTargets,
    convenience: ConvenienceTargets,
    ground_recovery: Option<GroundRecoveryMethods>,
    mesh_targets: Option<MeshTargets>,
    body_shape: Option<body_shape::BodyShapeMethods>,
    player_outfit: Option<PlayerOutfitMethods>,
    motion_bank: Option<motion_bank::MotionBankMethods>,
    action_voice: Option<action_voice::ActionVoiceMethods>,
    motion_player: MotionPlayerMethods,
    player_control: Option<PlayerControlMethods>,
    character_spawn: Option<CharacterSpawnMethods>,
    mercenaries: MercenariesTargets,
    camera: CameraTargets,
    visibility_stealth: VisibilityStealthTargets,
    lighting: LightingTargets,
    item_adder: ItemAdderTargets,
    items: ItemTargets,
    vest: VestTargets,
    currency: CurrencyTargets,
    world: WorldTargets,
    extras: extras::ExtrasMethods,
    capabilities: Capabilities,
}

impl Game {
    pub fn resolve(api: Api) -> Result<Self, &'static CStr> {
        let getter = |ty, name, returns| api.method(ty, name, returns, 0);
        let setter = |ty, name| api.method(ty, name, c"System.Void", 1);

        let god_mode = GodModeTargets::resolve(api);
        let move_speed = MoveSpeedTargets::resolve(api);
        let weapon_feel = WeaponFeelTargets::resolve(api);
        let progression = ProgressionTargets::resolve(api);
        let convenience = ConvenienceTargets::resolve(api);
        let ground_recovery = GroundRecoveryMethods::resolve(api);
        let camera = CameraTargets::resolve(api);
        let equip_weapon_id =
            getter(PLAYER_EQUIPMENT, c"get_EquipWeaponID", c"chainsaw.WeaponID").ok();
        let visibility_stealth = VisibilityStealthTargets::resolve(api);
        let lighting = LightingTargets::resolve(api);
        let item_adder = ItemAdderTargets::resolve(api);
        let items = ItemTargets::resolve(api);
        let vest = VestTargets::resolve(api);
        let currency = CurrencyTargets::resolve(api);
        let world = WorldTargets::resolve(api);

        let capabilities = Capabilities {
            god_mode: god_mode.available(),
            move_speed: move_speed.available(),
            no_recoil: weapon_feel.no_recoil_hooked,
            fit_crosshair: weapon_feel.fit_crosshair_available(),
            full_auto: weapon_feel.full_auto_hooked,
            fire_rate: weapon_feel.fire_rate_hooked,
            reload_speed: weapon_feel.reload_speed_hooked,
            durability: items.durability_available(),
            items: items.items_available(),
            vest: vest.available(&items),
            ptas: currency.ptas_available(),
            spinels: currency.spinels_available(),
            extra_points: currency.extra_points_available(),
            game_speed: world.available(),
            game_clock: progression.game_clock_available(),
            save_count: progression.save_count_available(),
            difficulty: progression.difficulty_available(),
            game_rank: progression.game_rank_available(),
            kill_count: progression.kill_count_available(),
            unlock_bonus: progression.unlock_bonus_available(),
            quick_save: convenience.quick_save_available(),
            auto_save_on_pro: convenience.auto_save_pro_hooked,
            skip_cutscenes: convenience.skip_cutscenes_available(),
            skip_comms: convenience.skip_comms_available(),
            flashlight: convenience.flashlight_available(),
            hide_ui: convenience.hide_ui_available(),
            blackout_pause_menu: visibility_stealth.blackout_pause_menu_available(&convenience),
            hide_character: visibility_stealth.hide_character_available(&convenience),
            stealth: visibility_stealth.stealth_hooked,
            teleport: convenience.teleport_available(),
            noclip: convenience.teleport_available()
                && convenience.player_get_state.is_some()
                && convenience.player_set_ground.is_some()
                && convenience.player_body_updater.is_some()
                && convenience.controller_set_enabled.is_some()
                && convenience.noclip_hooks_ready,
            ground_recovery: ground_recovery.is_some()
                && convenience.terrain_raycast_available()
                && convenience.player_get_state.is_some(),
            teleport_partner: convenience.teleport_partner_available(),
            partner_health: convenience.partner_available(),
            enemies: convenience.enemies_available(),
            item_adder: item_adder.available(),
            camera_fov: camera.fov_hooked,
            third_person_rifle_aim: camera.aim_state_hooked && equip_weapon_id.is_some(),
            laser_beam: camera.laser_available() && weapon_feel.equip_weapon.is_some(),
            camera_offset: camera.offset_available(),
            free_cam: camera.free_cam_available(&convenience),
            lighting_tonemap: lighting.tonemap_available(&convenience),
            lighting_flashlight: lighting.flashlight_available(&convenience),
            lighting_scene: lighting.scene_available(&progression),
            lighting_studio: lighting.studio_available(&convenience, &camera),
            item_esp: lighting.scene_available(&progression)
                && convenience.drop_item_field.is_some(),
            weapon_upgrades: item_adder.weapon_upgrades_available(),
            remove_item: item_adder.remove_item_available(),
            lantern: convenience.lantern_available(),
            wet_dirty: item_adder.wet_dirty_available(),
            holster_hide: item_adder.holster_hide_available(),
        };

        if !capabilities.god_mode
            || !capabilities.move_speed
            || !capabilities.no_recoil
            || !capabilities.fit_crosshair
            || !capabilities.fire_rate
            || !capabilities.reload_speed
            || !capabilities.game_clock
            || !capabilities.save_count
            || !capabilities.difficulty
            || !capabilities.game_rank
            || !capabilities.kill_count
            || !capabilities.unlock_bonus
            || !capabilities.quick_save
            || !capabilities.auto_save_on_pro
            || !capabilities.skip_cutscenes
            || !capabilities.flashlight
            || !capabilities.hide_ui
            || !capabilities.teleport
            || !capabilities.items
            || !capabilities.ptas
            || !capabilities.spinels
            || !capabilities.game_speed
        {
            api.log_str(&format!("Optional capabilities resolved: {capabilities:?}"));
        }

        Ok(Self {
            debug_runtime: debug_runtime::DebugMethods::resolve(api),
            ground_recovery,
            player_context: getter(
                CHARACTER_MANAGER,
                c"getPlayerContextRef()",
                CHARACTER_CONTEXT,
            )?,
            context_ready: getter(CHARACTER_CONTEXT, c"get_Setupped", c"System.Boolean")?,
            context_eliminated: getter(CHARACTER_CONTEXT, c"get_IsEliminated", c"System.Boolean")?,
            hit_point: getter(CHARACTER_CONTEXT, c"get_HitPoint", HIT_POINT)?,
            head_updater: getter(
                CHARACTER_CONTEXT,
                c"get_HeadUpdater",
                c"chainsaw.CharacterHeadUpdater",
            )?,
            equipment: getter(PLAYER_HEAD_UPDATER, c"get_Equipment", PLAYER_EQUIPMENT)?,
            equip_weapon_id,
            last_equip_weapon_id: getter(
                PLAYER_EQUIPMENT,
                c"get_LastEquipWeaponID",
                c"chainsaw.WeaponID",
            )
            .ok(),
            inventory: getter(
                PLAYER_HEAD_UPDATER,
                c"get_InventoryController",
                INVENTORY_CONTROLLER,
            )?,
            cs_inventory: getter(INVENTORY_CONTROLLER, c"get__CsInventory", CS_INVENTORY)?,
            cs_equipped_item: api.method(CS_INVENTORY, c"getEquippedItem", CS_INVENTORY_ITEM, 1)?,
            cs_inventory_items_field: api.field(
                CS_INVENTORY,
                c"_InventoryItems",
                CS_INVENTORY_LIST,
            ),
            cs_list_count: getter(CS_INVENTORY_LIST, c"get_Count", c"System.Int32")?,
            cs_list_item: api.method(CS_INVENTORY_LIST, c"get_Item", CS_INVENTORY_ITEM, 1)?,
            inv_item_field: api.field(
                INVENTORY_ITEM_BASE,
                c"<Item>k__BackingField",
                c"chainsaw.Item",
            ),
            inv_item_inner: getter(INVENTORY_ITEM_BASE, c"get_Item", c"chainsaw.Item")?,
            health: getter(HIT_POINT, c"get_CurrentHitPoint", c"System.Int32")?,
            max_health: getter(HIT_POINT, c"get_DefaultHitPoint", c"System.Int32")?,
            set_health: setter(HIT_POINT, c"set_CurrentHitPoint(System.Int32)")?,
            ammo: getter(WEAPON_ITEM, c"get_CurrentAmmoCount", c"System.Int32")?,
            max_ammo: getter(WEAPON_ITEM, c"get_CurrentAmmoMax", c"System.Int32")?,
            weapon_id: getter(WEAPON_ITEM, c"get_WeaponId", c"chainsaw.WeaponID").ok(),
            set_ammo: setter(WEAPON_ITEM, c"setAmmoCount(System.Int32)")?,
            force_set_ammo: setter(WEAPON_ITEM, c"forceSetAmmoCount(System.Int32)")?,
            ammo_count_field: api.field(WEAPON_ITEM, c"_CurrentAmmoCount", c"System.Int32"),
            god_mode,
            move_speed,
            weapon_feel,
            progression,
            convenience,
            mesh_targets: MeshTargets::resolve(api),
            player_outfit: PlayerOutfitMethods::resolve(api),
            motion_bank: motion_bank::MotionBankMethods::resolve(api),
            action_voice: action_voice::ActionVoiceMethods::resolve(api),
            motion_player: MotionPlayerMethods::resolve(api),
            player_control: PlayerControlMethods::resolve(api),
            character_spawn: CharacterSpawnMethods::resolve(api)
                .inspect_err(|method| {
                    api.log(c"Character spawning unavailable: SDK method resolution failed:");
                    api.log(method);
                })
                .ok(),
            mercenaries: MercenariesTargets::resolve(api),
            camera,
            visibility_stealth,
            lighting,
            item_adder,
            items,
            vest,
            currency,
            world,
            extras: extras::ExtrasMethods::resolve(api),
            body_shape: body_shape::BodyShapeMethods::resolve(api),
            capabilities,
        })
    }

    fn base_player(&self, api: Api) -> Option<Object> {
        let manager = api.singleton(CHARACTER_MANAGER)?;
        let player = api.object(self.player_context, manager)?;
        (api.boolean(self.context_ready, player)?
            && !api.boolean(self.context_eliminated, player)?)
        .then_some(player)
    }

    pub fn player(&self, api: Api) -> Option<Object> {
        self.base_player(api)
    }

    fn controlled_player(&self, api: Api, base_player: Object) -> Object {
        if let Some(control) = self.player_control.as_ref()
            && let Some(manager) = api.singleton(CHARACTER_MANAGER)
            && let Some(controlled) = control.get_control_target(api, manager)
            && api.boolean(self.context_ready, controlled) == Some(true)
            && api.boolean(self.context_eliminated, controlled) == Some(false)
        {
            return controlled;
        }
        base_player
    }

    pub fn restore_for_reload(&self, api: Api, state: &mut GameState, defaults: &CheatSettings) {
        let restore_mesh = |parts: &MeshPartsState| {
            parts.has_overrides().then(|| MeshPartsAction {
                revision: parts.view().revision,
                change: MeshPartsChange::Restore,
            })
        };
        let actions = ActionRequests {
            motion_reset: state.motion_player.has_active_overrides(),
            player_mesh_parts: restore_mesh(&state.mesh_parts),
            partner_mesh_parts: restore_mesh(&state.partner_mesh_parts),
            partner_outfit: state.partner_outfit.restore_request(),
            partner_motion_bank: state.partner_motion_bank.restore_request(),
            partner_spawn: Some(CharacterSpawnAction::Remove),
            player_control: state
                .player_control
                .has_partner_control()
                .then_some(PlayerControlAction::Restore),
            enemy_spawn: Some(CharacterSpawnAction::Remove),
            studio_light: Some(StudioLightAction::ClearAll),
            ..ActionRequests::default()
        };
        self.tick(api, state, defaults, actions);
        self.sync_body_shapes(
            api,
            &mut state.body_shapes,
            [None; 2],
            &defaults.body_shapes,
        );
    }

    pub fn tick(
        &self,
        api: Api,
        state: &mut GameState,
        settings: &CheatSettings,
        mut actions: ActionRequests,
    ) -> Snapshot {
        state.pack_actors = Default::default();
        let mut snapshot = Snapshot {
            phase: Phase::Waiting,
            capabilities: self.capabilities,
            game_cursor_active: true,
            ..Snapshot::default()
        };
        self.apply_game_speed(api, state, settings.game_speed, &mut snapshot);
        self.process_currency(api, &actions, &mut snapshot);
        self.process_progression(api, state, settings, &actions, &mut snapshot);
        self.process_global_convenience(api, state, settings, &actions);
        state
            .dialogue_voice
            .sync(api, settings.character_voice_languages);
        dynamic_ai::sync(api, settings);
        snapshot.mercenaries = self.update_mercenaries(api, settings, &actions, state);

        let base_player = self.base_player(api);
        let gui_input_level = base_player.and_then(|_| self.gui_input_level(api));
        if crate::debug::rpc_enabled() {
            snapshot.debug = self.sample_debug(api, base_player, gui_input_level);
        }
        self.update_player_control(
            api,
            &mut state.player_control,
            base_player,
            actions.player_control,
        );
        if state.player_control.has_partner_control() {
            actions.partner_spawn = None;
        }
        let Some(base_player) = base_player else {
            self.sync_body_shapes(
                api,
                &mut state.body_shapes,
                [None; 2],
                &settings.body_shapes,
            );
            self.process_extras_actions(api, None, None, &actions);
            state.mesh_parts.clear();
            state.partner_mesh_parts.clear();
            state.player_outfit.clear();
            state.partner_outfit.clear();
            state.motion_bank.clear();
            state.partner_motion_bank.clear();
            if let Some(methods) = &self.action_voice {
                methods.reset(api, &mut state.action_voice);
            }
            state.motion_player.clear();
            state.player_wallhack = PlayerWallhackState::Inactive;
            state.noclip_player = None;
            state.noclip_pos = None;
            state.noclip_last_tick = None;
            state.ground_recovery = GroundRecovery::default();
            hooks::set_noclip_overrides(None);
            hooks::set_wallhack_ground_override(false);
            hooks::set_player_body_go_addr(0);
            self.process_camera(api, state, None, settings, &actions, &mut snapshot);
            self.update_character_spawns(
                api,
                &mut state.character_spawns,
                None,
                &actions,
                &mut snapshot,
            );
            return snapshot;
        };

        let player = self.player(api).unwrap_or(base_player);
        let outfit_target = self.controlled_player(api, player);
        state.pack_actors.base_player = Some(base_player.addr());
        state.pack_actors.player = Some(outfit_target.addr());
        hooks::set_player_body_go_addr(
            self.convenience
                .char_body_game_object
                .and_then(|m| api.object(m, outfit_target))
                .map_or(0, Object::addr),
        );

        snapshot.phase = Phase::Ready;
        if self
            .player_outfit
            .as_ref()
            .and_then(|methods| {
                methods.update(
                    api,
                    outfit_target,
                    &mut state.player_outfit,
                    actions.player_outfit,
                    OutfitTarget::Player,
                )
            })
            .is_none()
        {
            state.player_outfit.clear();
        }
        snapshot.game_cursor_active =
            gui_input_level.is_some_and(|level| level > 0) || self.mouse_pointer_disp_gui(api);
        snapshot.health = self.process_health_and_god_mode(
            api,
            state,
            player,
            settings,
            actions.set_health,
            actions.restore_full_health,
        );
        snapshot.partner_health =
            self.process_partners(api, state, settings, actions.set_partner_health);
        self.apply_move_speed(api, state, player, settings);
        self.sync_motion_bank(api, state, player, settings.motion_bank_preset);
        self.sync_action_voice(
            api,
            state,
            player,
            settings.action_voice_preset,
            settings
                .character_voice_languages
                .action_language(settings.action_voice_preset),
        );
        self.process_character_visibility(api, state, player, settings);
        if state.noclip_player != Some(player.addr()) {
            state.noclip_pos = None;
            state.noclip_last_tick = None;
        }
        if settings.noclip && self.capabilities.noclip && !settings.freeze_position {
            let flags = self
                .convenience
                .player_get_state
                .and_then(|get| api.u64(get, player));
            snapshot.noclip_active =
                player::noclip_can_take_control(state.noclip_player == Some(player.addr()), flags)
                    && !self.is_timeline_event_active(api);
            snapshot.noclip_waiting = !snapshot.noclip_active;
        }
        if !snapshot.noclip_active {
            hooks::set_noclip_overrides(None);
        }
        self.process_player_convenience(api, state, player, settings, &actions, &mut snapshot);
        self.process_enemies(
            api,
            state,
            settings,
            actions.weaken_all_enemies,
            actions.move_enemies_to_player,
            actions.stagger_nearby_enemies,
            actions.knockdown_nearby_enemies,
            &mut snapshot,
        );
        self.process_camera(api, state, Some(player), settings, &actions, &mut snapshot);
        self.process_lighting(api, state, Some(player), settings, &actions, &mut snapshot);
        self.process_item_esp(api, state, settings, &mut snapshot);
        self.apply_lantern_style(api, state, Some(player), settings.lantern_style);

        let head = api.object(self.head_updater, player);
        self.process_extras_actions(api, Some(player), head, &actions);
        self.apply_player_and_partner_extras(
            api,
            state,
            player,
            head,
            settings,
            &mut actions,
            &mut snapshot,
        );
        snapshot.body_shape_characters = self.sync_body_shapes(
            api,
            &mut state.body_shapes,
            [
                (!state.player_outfit.pending()).then_some(outfit_target),
                state
                    .pack_actors
                    .partner
                    .filter(|_| !state.partner_outfit.pending())
                    .map(Object::from_addr),
            ],
            &settings.body_shapes,
        );
        self.update_character_spawns(
            api,
            &mut state.character_spawns,
            Some(player),
            &actions,
            &mut snapshot,
        );

        let Some(head) = head else {
            record_ammo_stage(api, STAGE_HEAD_MISSING);
            return snapshot;
        };

        snapshot.ammo = self.ammo(
            api,
            head,
            settings.infinite_ammo || settings.player_mayhem,
            actions.refill_ammo,
            actions.set_ammo,
        );
        self.apply_fit_crosshair(api, state, head, settings.fit_crosshair);
        if let Some((item_id, count)) = actions.spawn_item {
            self.spawn_item_to_inventory(api, head, item_id, count);
        }
        if let Some((item_id, count)) = actions.remove_item {
            self.remove_item_from_player(api, head, item_id, count);
        }
        if actions.upgrade_all_weapons || actions.unlock_exclusive_upgrades {
            self.apply_weapon_upgrades(
                api,
                head,
                actions.upgrade_all_weapons,
                actions.unlock_exclusive_upgrades,
            );
        }

        if let Some(cs_inventory) = self.resolve_cs_inventory(api, head) {
            snapshot.knife_durability = self.process_cs_items(
                api,
                cs_inventory,
                settings,
                actions.repair_durability,
                actions.set_durability,
            );
        }

        snapshot.armor_durability = self.process_vest(
            api,
            head,
            settings.infinite_vest,
            actions.repair_vest,
            actions.set_vest,
        );

        snapshot
    }

    fn gui_input_level(&self, api: Api) -> Option<i32> {
        let manager = api.singleton(GUI_MANAGER)?;
        let data = api.object(self.convenience.gui_get_open_close_data?, manager)?;
        api.integer(self.convenience.gui_get_curr_active_input_level?, data)
    }

    fn mouse_pointer_disp_gui(&self, api: Api) -> bool {
        let Some(manager) = api.singleton(GUI_MANAGER) else {
            return false;
        };
        let Some(method) = self.convenience.gui_is_mouse_pointer_disp else {
            return false;
        };
        api.boolean_with_two_u32(method, manager, DEFAULT_RENDER_OUTPUT, 0)
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::hooks::scale_hook_f32;
    use super::player::is_infinite_item_id;
    use super::{
        ActionRequests, AimRaycast, DIFFICULTY_ASSISTED, DIFFICULTY_HARDCORE,
        DIFFICULTY_PROFESSIONAL, DIFFICULTY_STANDARD, GameState, Meter, difficulty_label,
        format_play_time,
    };
    use crate::config::CheatSettings;

    #[test]
    fn rifle_aim_only_replaces_sight_states_for_equipped_rifles() {
        use super::hooks::use_shoulder_aim;
        for weapon in [4400, 4401, 4402] {
            for state in [7, 8, 9, 10, 11] {
                assert!(use_shoulder_aim(weapon, state));
            }
            for state in [0, 6, 12, 13, 16, u32::MAX] {
                assert!(!use_shoulder_aim(weapon, state));
            }
        }
        for weapon in [0, -1, 4000, 4200, 4403, 4500, 275_475_456] {
            assert!(!use_shoulder_aim(weapon, 8));
        }
    }

    #[test]
    fn aim_destination_prefers_terrain_and_falls_back_only_after_a_miss() {
        let ground = [1.0, 2.0, 3.0];
        let sky = Some([4.0, 5.0, 6.0]);

        assert_eq!(AimRaycast::Hit(ground).destination(None), Some(ground));
        assert_eq!(AimRaycast::Hit(ground).destination(sky), Some(ground));
        assert_eq!(AimRaycast::Miss.destination(None), None);
        assert_eq!(AimRaycast::Miss.destination(sky), sky);
        assert_eq!(AimRaycast::Pending.destination(sky), None);
        assert_eq!(AimRaycast::Unavailable.destination(sky), None);
    }

    #[test]
    fn play_time_and_difficulty_formatting_are_consistent() {
        assert_eq!(format_play_time(0), "00:00:00");
        assert_eq!(format_play_time(3661), "01:01:01");
        assert_eq!(format_play_time(5 * 3600 + 29 * 60 + 59), "05:29:59");
        assert_eq!(difficulty_label(DIFFICULTY_ASSISTED), "Assisted");
        assert_eq!(difficulty_label(DIFFICULTY_STANDARD), "Standard");
        assert_eq!(difficulty_label(DIFFICULTY_HARDCORE), "Hardcore");
        assert_eq!(difficulty_label(DIFFICULTY_PROFESSIONAL), "Professional");
        assert_eq!(difficulty_label(99), "Unknown");
    }

    #[test]
    fn scale_hook_f32_multiplies_valid_values_and_preserves_default_or_non_finite() {
        let base = 1.5f32.to_bits();
        assert_eq!(f32::from_bits(scale_hook_f32(base, 1.0)), 1.5);
        assert_eq!(f32::from_bits(scale_hook_f32(base, 2.5)), 3.75);
        assert_eq!(scale_hook_f32(f32::NAN.to_bits(), 3.0), f32::NAN.to_bits());
        assert_eq!(scale_hook_f32(base, f32::INFINITY), base);
    }

    #[test]
    fn infinite_item_filter_includes_grenades_and_consumables_and_excludes_weapons() {
        // Throwables (Hand Grenade, Heavy Grenade, Flash Grenade)
        assert!(is_infinite_item_id(277_075_456));
        assert!(is_infinite_item_id(277_077_056));
        assert!(is_infinite_item_id(277_078_656));
        // Ammo, herbs/eggs, gunpowder/resources, small consumables
        assert!(is_infinite_item_id(112_800_000));
        assert!(is_infinite_item_id(114_400_000));
        assert!(is_infinite_item_id(116_000_000));
        assert!(is_infinite_item_id(117_600_000));
        // Broken Knife, Combat Knife, SG-09 R, Charms, Treasure, Weapon Parts
        assert!(!is_infinite_item_id(117_604_800));
        assert!(!is_infinite_item_id(276_435_456));
        assert!(!is_infinite_item_id(274_835_456));
        assert!(!is_infinite_item_id(120_800_000));
        assert!(!is_infinite_item_id(124_160_000));
        assert!(!is_infinite_item_id(119_203_200));
    }

    #[test]
    fn refill_ignores_disabled_full_and_invalid_meters() {
        assert!(!Meter::read(3, 6).unwrap().needs_refill(false, true));
        assert!(!Meter::read(6, 6).unwrap().needs_refill(true, true));
        assert!(!Meter::read(7, 6).unwrap().needs_refill(true, true));
        assert!(Meter::read(-1, 6).is_none());
        assert!(Meter::read(0, 0).is_none());
    }

    #[test]
    fn refills_empty_magazines_but_does_not_revive_a_dead_player() {
        assert!(Meter::read(3, 6).unwrap().needs_refill(true, false));
        assert!(Meter::read(0, 6).unwrap().needs_refill(true, true));
        assert!(!Meter::read(0, 6).unwrap().needs_refill(true, false));
    }

    #[test]
    fn action_requests_merge_prefers_explicit_set_over_older_deltas() {
        let mut pending = ActionRequests::default();
        pending.merge_from(ActionRequests {
            add_ptas: 500,
            add_spinels: 10,
            ..ActionRequests::default()
        });
        pending.merge_from(ActionRequests {
            set_ptas: Some(9999),
            add_extra_points: 1000,
            refill_ammo: true,
            ..ActionRequests::default()
        });
        assert_eq!(pending.set_ptas, Some(9999));
        assert_eq!(pending.add_ptas, 0);
        assert_eq!(pending.add_spinels, 10);
        assert_eq!(pending.add_extra_points, 1000);
        assert!(pending.refill_ammo);
        assert!(pending.any_pending());
    }

    #[test]
    fn game_state_requests_sync_when_disabling_active_modifiers() {
        let mut state = GameState::default();
        let off = CheatSettings::default();
        assert!(!state.needs_sync(&off));

        state.last_god_mode = Some((0x1234, true));
        assert!(state.needs_sync(&off));
        state.last_god_mode = Some((0x1234, false));

        state.last_game_speed = Some(2.0);
        assert!(state.needs_sync(&off));
        state.last_game_speed = Some(1.0);
        assert!(!state.needs_sync(&off));

        state
            .reticle_baselines
            .insert(0x5678, ([10.0, 2.0, 1.0, 5.0], true));
        assert!(state.needs_sync(&off));
        state.reticle_baselines.clear();

        state.last_rank_locked = Some(true);
        assert!(state.needs_sync(&off));
    }

    #[test]
    fn free_cam_quaternion_roundtrips_yaw_and_pitch() {
        let q = super::camera::quat_from_yxz(0.65, -0.35, 0.0);
        let (yaw, pitch) = super::camera::quat_to_yaw_pitch(q);
        assert!((yaw - 0.65).abs() < 0.001);
        assert!((pitch + 0.35).abs() < 0.001);
    }
}
