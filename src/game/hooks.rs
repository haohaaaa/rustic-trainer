use std::ffi::{CStr, c_int, c_void};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU8, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE};

use crate::abi::{
    Api, Field, HOOK_CALL_ORIGINAL, HOOK_SKIP_ORIGINAL, Method, Object, TypeDefinitionHandle, Vec3,
};
use crate::config::{
    CheatSettings, DEFAULT_FOV_MULTIPLIER, DEFAULT_FOV_OFFSET, DEFAULT_WEAPON_RATE,
};
use crate::debug::perf;

pub(super) static LOGGED_REFILL_MISMATCH: AtomicBool = AtomicBool::new(false);
pub(super) static LOGGED_AMMO_STAGE: AtomicU8 = AtomicU8::new(0);

pub(super) static HOOK_NO_RECOIL: AtomicBool = AtomicBool::new(false);
pub(super) static HOOK_FULL_AUTO: AtomicBool = AtomicBool::new(false);
pub(super) static RIFLE_AIM_WEAPON: AtomicI32 = AtomicI32::new(0);
pub(super) static HOOK_AUTO_SAVE_PRO: AtomicBool = AtomicBool::new(false);
static AUTO_SAVE_PRO_FIELD_OFFSET: AtomicU32 = AtomicU32::new(0);
pub(super) static HOOK_STEALTH: AtomicBool = AtomicBool::new(false);
pub(super) static HOOK_PARTNER_IGNORE: AtomicBool = AtomicBool::new(false);
static NOCLIP_CONTROLLER: AtomicUsize = AtomicUsize::new(0);
static NOCLIP_BODY_UPDATER: AtomicUsize = AtomicUsize::new(0);
static NOCLIP_HEAD_UPDATER: AtomicUsize = AtomicUsize::new(0);
static NOCLIP_GROUND_ADSORBER: AtomicUsize = AtomicUsize::new(0);
static HOOK_NOCLIP_ACTIVE: AtomicBool = AtomicBool::new(false);
static NOCLIP_GROUND_FIELDS: OnceLock<(Api, Field, Field)> = OnceLock::new();
static HOOK_WALLHACK_GROUND: AtomicBool = AtomicBool::new(false);
pub(super) static HOOK_MELEE_ON_DEMAND: AtomicBool = AtomicBool::new(false);
pub(super) static HOOK_MELEE_TARGET_TYPE: AtomicU32 = AtomicU32::new(0);
pub(super) static HOOK_MELEE_INCLUDE_DEAD: AtomicBool = AtomicBool::new(false);
static MELEE_TARGET_ALIVE: AtomicBool = AtomicBool::new(false);
static FATAL_TARGET_ALIVE: AtomicBool = AtomicBool::new(false);
const MAX_ALIVE_ENEMY_TRACK: usize = 64;
static ALIVE_ENEMY_CTX_ADDRS: [AtomicUsize; MAX_ALIVE_ENEMY_TRACK] =
    [const { AtomicUsize::new(0) }; MAX_ALIVE_ENEMY_TRACK];
static ALIVE_ENEMY_BODY_ADDRS: [AtomicUsize; MAX_ALIVE_ENEMY_TRACK] =
    [const { AtomicUsize::new(0) }; MAX_ALIVE_ENEMY_TRACK];
static PARTNER_BODY_ADDRS: [AtomicUsize; 4] = [
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
];
pub(super) static CONTROLLED_PARTNER_HEAD: AtomicUsize = AtomicUsize::new(0);
pub(super) static HOOK_BLOCK_KEYBOARD: AtomicBool = AtomicBool::new(false);
pub(super) static HOOK_BLOCK_ESCAPE: AtomicBool = AtomicBool::new(false);
pub(super) static HOOK_BLOCK_MOUSE_BUTTONS: AtomicBool = AtomicBool::new(false);
pub(super) static WAYPOINT_BEACON_ACTIVE: AtomicBool = AtomicBool::new(false);
pub(super) static ANALYTICS_ACTIVE: AtomicBool = AtomicBool::new(false);
static AIM_PREVIEW_ACTIVE: AtomicBool = AtomicBool::new(false);
static AIM_RAY_OX: AtomicU32 = AtomicU32::new(0);
static AIM_RAY_OY: AtomicU32 = AtomicU32::new(0);
static AIM_RAY_OZ: AtomicU32 = AtomicU32::new(0);
static AIM_RAY_DX: AtomicU32 = AtomicU32::new(0);
static AIM_RAY_DY: AtomicU32 = AtomicU32::new(0);
static AIM_RAY_DZ: AtomicU32 = AtomicU32::new(0);
pub(super) static HOOK_FIRE_RATE_BITS: AtomicU32 = AtomicU32::new(DEFAULT_WEAPON_RATE.to_bits());
pub(super) static HOOK_RELOAD_SPEED_BITS: AtomicU32 = AtomicU32::new(DEFAULT_WEAPON_RATE.to_bits());
pub(super) static HOOK_WEAPON_DAMAGE_BITS: AtomicU32 =
    AtomicU32::new(DEFAULT_WEAPON_RATE.to_bits());
pub(super) static HOOK_MAGAZINE_MULT_BITS: AtomicU32 =
    AtomicU32::new(DEFAULT_WEAPON_RATE.to_bits());
pub(super) static HOOK_INFINITE_PENETRATION: AtomicBool = AtomicBool::new(false);
pub(super) static HOOK_ALWAYS_CRITICAL: AtomicBool = AtomicBool::new(false);
pub(super) static HOOK_NO_SPREAD: AtomicBool = AtomicBool::new(false);
pub(super) static HOOK_FREE_SHOP: AtomicBool = AtomicBool::new(false);
pub(super) static HOOK_FREE_CRAFTING: AtomicBool = AtomicBool::new(false);
pub(super) static HOOK_VEHICLE_GOD_MODE: AtomicBool = AtomicBool::new(false);
pub(super) static HOOK_SHOOTING_RANGE_FREEZE: AtomicBool = AtomicBool::new(false);
static SHOOTING_RANGE_MAX_SCORE_PULSE: AtomicBool = AtomicBool::new(false);
static PLAYER_BODY_GO_ADDR: AtomicUsize = AtomicUsize::new(0);
static PLAYER_HIT_CONTROLLER_ADDR: AtomicUsize = AtomicUsize::new(0);
pub(super) static HOOK_NO_STAGGER: AtomicBool = AtomicBool::new(false);
pub(super) static HOOK_FOV_MULT_BITS: AtomicU32 = AtomicU32::new(DEFAULT_FOV_MULTIPLIER.to_bits());
pub(super) static HOOK_FOV_OFFSET_BITS: AtomicU32 = AtomicU32::new(DEFAULT_FOV_OFFSET.to_bits());
pub(super) static HOOK_AIM_FOV_OFFSET_BITS: AtomicU32 =
    AtomicU32::new(DEFAULT_FOV_OFFSET.to_bits());
pub(super) static HOOK_CAMERA_ALWAYS_SAME: AtomicBool = AtomicBool::new(false);
pub(super) static IS_PLAYER_AIMING: AtomicBool = AtomicBool::new(false);
pub(super) static FREECAM_FLYING_ACTIVE: AtomicBool = AtomicBool::new(false);
pub(super) static FREECAM_MOUSE_DX: AtomicI32 = AtomicI32::new(0);
pub(super) static FREECAM_MOUSE_DY: AtomicI32 = AtomicI32::new(0);
pub(super) static HOOK_SKELETON_PRESET: AtomicU8 = AtomicU8::new(0);

struct SkeletonJointTarget {
    joint: Object,
    ada_pos: [f32; 3],
    ada_flat_pos: [f32; 3],
    ashley_pos: [f32; 3],
    ashley_heels_pos: [f32; 3],
    rot_override: Option<[f32; 4]>,
}

// SAFETY: Managed joint handles are only written and read on RE4R's game update thread
// while the owning `body_go` is active, and cleared whenever the player context unloads.
unsafe impl Send for SkeletonJointTarget {}

struct SkeletonHipTarget(Object);

// SAFETY: Managed joint handle is only accessed on RE4R's game update thread while the
// owning `body_go` is active, and cleared whenever the player context unloads.
unsafe impl Send for SkeletonHipTarget {}

/// Vertical `Hip` lift applied when retargeting Leon (`KindID = 100000`) to Ada / heels
/// proportions (`+2.5 cm`) or Ashley flat proportions (`+2.0 cm`, matching native Ashley
/// `Hip_dy = 0.987m` / `L_Toe_dy = +0.020m`).
const ADA_LEON_HOST_HIP_LIFT_Y: f32 = 0.025;
const ASHLEY_FLAT_LEON_HOST_HIP_LIFT_Y: f32 = 0.020;

#[derive(Default)]
struct SkeletonHookState {
    api: Option<Api>,
    get_local_pos: Option<Method>,
    set_local_pos: Option<Method>,
    set_local_rot: Option<Method>,
    body_updater_addr: usize,
    body_go_addr: usize,
    is_leon_host: bool,
    hip_joint: Option<SkeletonHipTarget>,
    joints: Vec<SkeletonJointTarget>,
    ik_applied_for_ada: bool,
    ik_original: Option<(f32, f32, f32)>,
}

static SKELETON_HOOK_STATE: Mutex<SkeletonHookState> = Mutex::new(SkeletonHookState {
    api: None,
    get_local_pos: None,
    set_local_pos: None,
    set_local_rot: None,
    body_updater_addr: 0,
    body_go_addr: 0,
    is_leon_host: false,
    hip_joint: None,
    joints: Vec::new(),
    ik_applied_for_ada: false,
    ik_original: None,
});

/// Native Ada (`KindID = 380000`) `via.motion.IkLeg2` high-heel ground-contact parameters.
const ADA_IK_HEAL_HEIGHT: f32 = 0.14685;
const ADA_IK_TOE_HEIGHT: f32 = 0.01685;
const ADA_IK_FOOT_ROT_RATE: f32 = 0.30;

struct IkLegMethods {
    get_heal: Method,
    set_heal: Method,
    get_toe: Method,
    set_toe: Method,
    get_rot_rate: Method,
    set_rot_rate: Method,
}

static IK_LEG_METHODS: std::sync::OnceLock<Option<IkLegMethods>> = std::sync::OnceLock::new();

impl IkLegMethods {
    fn resolve(api: Api) -> Option<Self> {
        let ty = c"via.motion.IkLeg2";
        Some(Self {
            get_heal: api
                .method(ty, c"get_HealHeight", c"System.Single", 0)
                .ok()?,
            set_heal: api.method(ty, c"set_HealHeight", c"System.Void", 1).ok()?,
            get_toe: api.method(ty, c"get_ToeHeight", c"System.Single", 0).ok()?,
            set_toe: api.method(ty, c"set_ToeHeight", c"System.Void", 1).ok()?,
            get_rot_rate: api
                .method(ty, c"get_AdjustFootRotRate", c"System.Single", 0)
                .ok()?,
            set_rot_rate: api
                .method(ty, c"set_AdjustFootRotRate", c"System.Void", 1)
                .ok()?,
        })
    }
}

thread_local! {
    static NOCLIP_GROUND_MATCH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static NOCLIP_ADSORBER_MATCH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static NOCLIP_CHECK_BLOCKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SKELETON_LATE_UPDATE_MATCH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static NO_STAGGER_DAMAGE_MATCH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

type JointOverrideSpec = (&'static CStr, [f32; 3], [f32; 3], Option<[f32; 4]>, bool);

/// Full-body female joint `BaseLocalPosition`s (plus un-animated `L/R_ToeEnd` rest rotations)
/// measured live from native playable Ada (`ch3a8z0`) and Ashley (`ch2a1z0`), sharing
/// `ch0CommonJointMap.jmap` with Leon (`ch0a0z0`).
/// Includes all palm/finger bones and feet/toes so swapping `MotionBank` + female outfits onto
/// Leon does not stretch hands or bend boot tips upward.
const FEMALE_JOINT_OVERRIDES: &[JointOverrideSpec] = &[
    // Spine, neck & head
    (
        c"Spine_1",
        [0.0, 0.1370, 0.0],
        [0.0, 0.1373, 0.0070],
        None,
        false,
    ),
    (
        c"Spine_2",
        [0.0, 0.1150, 0.0],
        [0.0, 0.1048, -0.0225],
        None,
        false,
    ),
    (
        c"Neck_0",
        [0.0, 0.1623, -0.0287],
        [0.0, 0.1795, 0.0132],
        None,
        false,
    ),
    (
        c"Neck_1",
        [0.0, 0.0519, 0.0],
        [0.0, 0.0642, -0.0066],
        None,
        false,
    ),
    (
        c"Head",
        [0.0, 0.0772, 0.0],
        [0.0, 0.0623, 0.0058],
        None,
        false,
    ),
    // Shoulders & arms
    (
        c"L_Shoulder",
        [0.0365, 0.1333, 0.0184],
        [0.0360, 0.1350, 0.0300],
        None,
        false,
    ),
    (
        c"R_Shoulder",
        [-0.0365, 0.1333, 0.0184],
        [-0.0360, 0.1350, 0.0300],
        None,
        false,
    ),
    (
        c"L_UpperArm",
        [0.0906, 0.0022, -0.0598],
        [0.0938, 0.0200, -0.0455],
        None,
        false,
    ),
    (
        c"R_UpperArm",
        [-0.0906, 0.0022, -0.0598],
        [-0.0938, 0.0200, -0.0455],
        None,
        false,
    ),
    (
        c"L_Forearm",
        [0.2786, 0.0, 0.0],
        [0.2650, 0.0, 0.0],
        None,
        false,
    ),
    (
        c"R_Forearm",
        [-0.2786, 0.0, 0.0],
        [-0.2650, 0.0, 0.0],
        None,
        false,
    ),
    (
        c"L_Hand",
        [0.2213, 0.0, 0.0],
        [0.2213, 0.0, 0.0],
        None,
        false,
    ),
    (
        c"R_Hand",
        [-0.2213, 0.0, 0.0],
        [-0.2213, 0.0, 0.0],
        None,
        false,
    ),
    (
        c"L_Wep",
        [0.0800, -0.0286, 0.0],
        [0.0800, -0.0286, 0.0],
        None,
        false,
    ),
    (
        c"R_Wep",
        [-0.0800, -0.0286, 0.0],
        [-0.0800, -0.0286, 0.0],
        None,
        false,
    ),
    // Left palm & fingers
    (
        c"L_Palm",
        [0.0330, -0.0059, -0.0163],
        [0.0330, -0.0059, -0.0163],
        None,
        false,
    ),
    (
        c"L_Thumb1",
        [0.0245, -0.0093, 0.0190],
        [0.0245, -0.0093, 0.0190],
        None,
        false,
    ),
    (
        c"L_Thumb2",
        [0.0432, -0.0038, 0.0247],
        [0.0432, -0.0038, 0.0247],
        None,
        false,
    ),
    (
        c"L_Thumb3",
        [0.0222, 0.0, 0.0],
        [0.0222, 0.0, 0.0],
        None,
        false,
    ),
    (
        c"L_IndexF1",
        [0.0841, 0.0027, 0.0277],
        [0.0841, 0.0027, 0.0277],
        None,
        false,
    ),
    (
        c"L_IndexF2",
        [0.0400, 0.0, 0.0],
        [0.0400, 0.0, 0.0],
        None,
        false,
    ),
    (
        c"L_MiddleF2",
        [0.0420, 0.0, 0.0],
        [0.0420, 0.0, 0.0],
        None,
        false,
    ),
    (
        c"L_MiddleF3",
        [0.0250, 0.0, 0.0],
        [0.0250, 0.0, 0.0],
        None,
        false,
    ),
    (
        c"L_RingF1",
        [0.0500, 0.0074, 0.0047],
        [0.0500, 0.0074, 0.0047],
        None,
        false,
    ),
    (
        c"L_RingF2",
        [0.0381, 0.0, 0.0],
        [0.0381, 0.0, 0.0],
        None,
        false,
    ),
    (
        c"L_RingF3",
        [0.0240, 0.0, 0.0],
        [0.0240, 0.0, 0.0],
        None,
        false,
    ),
    (
        c"L_PinkyF1",
        [0.0399, 0.0049, -0.0132],
        [0.0399, 0.0049, -0.0132],
        None,
        false,
    ),
    (
        c"L_PinkyF2",
        [0.0301, 0.0, 0.0],
        [0.0301, 0.0, 0.0],
        None,
        false,
    ),
    (
        c"L_PinkyF3",
        [0.0196, 0.0, 0.0],
        [0.0196, 0.0, 0.0],
        None,
        false,
    ),
    // Right palm & fingers
    (
        c"R_Palm",
        [-0.0330, -0.0059, -0.0163],
        [-0.0330, -0.0059, -0.0163],
        None,
        false,
    ),
    (
        c"R_Thumb1",
        [-0.0245, -0.0093, 0.0190],
        [-0.0245, -0.0093, 0.0190],
        None,
        false,
    ),
    (
        c"R_Thumb2",
        [-0.0432, -0.0038, 0.0246],
        [-0.0432, -0.0038, 0.0246],
        None,
        false,
    ),
    (
        c"R_Thumb3",
        [-0.0222, 0.0, 0.0],
        [-0.0222, 0.0, 0.0],
        None,
        false,
    ),
    (
        c"R_IndexF1",
        [-0.0841, 0.0027, 0.0277],
        [-0.0841, 0.0027, 0.0277],
        None,
        false,
    ),
    (
        c"R_IndexF2",
        [-0.0400, 0.0, 0.0],
        [-0.0400, 0.0, 0.0],
        None,
        false,
    ),
    (
        c"R_MiddleF2",
        [-0.0420, 0.0, 0.0],
        [-0.0420, 0.0, 0.0],
        None,
        false,
    ),
    (
        c"R_MiddleF3",
        [-0.0250, 0.0, 0.0],
        [-0.0250, 0.0, 0.0],
        None,
        false,
    ),
    (
        c"R_RingF1",
        [-0.0500, 0.0074, 0.0047],
        [-0.0500, 0.0074, 0.0047],
        None,
        false,
    ),
    (
        c"R_RingF2",
        [-0.0381, 0.0, 0.0],
        [-0.0381, 0.0, 0.0],
        None,
        false,
    ),
    (
        c"R_RingF3",
        [-0.0240, 0.0, 0.0],
        [-0.0240, 0.0, 0.0],
        None,
        false,
    ),
    (
        c"R_PinkyF1",
        [-0.0399, 0.0049, -0.0132],
        [-0.0399, 0.0049, -0.0132],
        None,
        false,
    ),
    (
        c"R_PinkyF2",
        [-0.0301, 0.0, 0.0],
        [-0.0301, 0.0, 0.0],
        None,
        false,
    ),
    (
        c"R_PinkyF3",
        [-0.0196, 0.0, 0.0],
        [-0.0196, 0.0, 0.0],
        None,
        false,
    ),
    // Legs, feet & toes (remapped together in Full presets so Hip->Toe height stays grounded)
    (
        c"L_Thigh",
        [0.0840, -0.1082, 0.0012],
        [0.0816, -0.1075, -0.0111],
        None,
        true,
    ),
    (
        c"R_Thigh",
        [-0.0840, -0.1082, 0.0012],
        [-0.0816, -0.1075, -0.0111],
        None,
        true,
    ),
    (
        c"L_Shin",
        [0.0, -0.3800, 0.0],
        [0.0, -0.3763, 0.0],
        None,
        true,
    ),
    (
        c"R_Shin",
        [0.0, -0.3800, 0.0],
        [0.0, -0.3763, 0.0],
        None,
        true,
    ),
    (
        c"L_Foot",
        [0.0, -0.3800, 0.0],
        [0.0, -0.4043, 0.0],
        None,
        true,
    ),
    (
        c"R_Foot",
        [0.0, -0.3800, 0.0],
        [0.0, -0.4043, 0.0],
        None,
        true,
    ),
    (
        c"L_Toe",
        [0.0, -0.1300, 0.0560],
        [0.0, -0.1034, 0.0998],
        None,
        true,
    ),
    (
        c"R_Toe",
        [0.0, -0.1300, 0.0560],
        [0.0, -0.1034, 0.0998],
        None,
        true,
    ),
    (
        c"L_ToeEnd",
        [-0.0038, 0.0035, 0.0715],
        [-0.0038, 0.0035, 0.0715],
        Some([-0.02, -0.03, -0.02, 0.999]),
        true,
    ),
    (
        c"R_ToeEnd",
        [0.0038, 0.0035, 0.0715],
        [0.0038, 0.0035, 0.0715],
        Some([-0.02, 0.03, 0.02, 0.999]),
        true,
    ),
];

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_skeleton_hook_target(
    api: Api,
    active_kind: Option<u32>,
    body_updater: Option<Object>,
    body_go: Option<Object>,
    transform: Option<Object>,
    ik_leg: Option<Object>,
    get_joint_by_name: Option<Method>,
    set_local_pos: Option<Method>,
    set_local_rot: Option<Method>,
) {
    let Ok(mut state) = SKELETON_HOOK_STATE.try_lock() else {
        return;
    };
    let (Some(bu), Some(bgo), Some(tr), Some(get_joint), Some(set_pos)) = (
        body_updater,
        body_go,
        transform,
        get_joint_by_name,
        set_local_pos,
    ) else {
        state.body_updater_addr = 0;
        state.body_go_addr = 0;
        state.is_leon_host = false;
        state.hip_joint = None;
        state.joints.clear();
        state.ik_applied_for_ada = false;
        state.ik_original = None;
        return;
    };
    state.api = Some(api);
    if state.get_local_pos.is_none() {
        state.get_local_pos = api
            .method(c"via.Joint", c"get_LocalPosition", c"via.vec3", 0)
            .ok();
    }
    state.set_local_pos = Some(set_pos);
    state.set_local_rot = set_local_rot;
    state.body_updater_addr = bu.addr();
    state.is_leon_host = active_kind == Some(100_000);
    if state.body_go_addr != bgo.addr() || state.joints.is_empty() {
        state.body_go_addr = bgo.addr();
        state.ik_applied_for_ada = false;
        state.ik_original = None;
        state.hip_joint = api
            .create_managed_string(c"Hip")
            .and_then(|s| api.object_with_object(get_joint, tr, s))
            .map(SkeletonHipTarget);
        state.joints.clear();
        for &(name, ada_pos, ashley_pos, rot_override, _is_leg) in FEMALE_JOINT_OVERRIDES {
            if let Some(name_str) = api.create_managed_string(name)
                && let Some(joint) = api.object_with_object(get_joint, tr, name_str)
            {
                let ada_flat_pos = if name == c"L_Foot" || name == c"R_Foot" {
                    [0.0, -0.4000, 0.0]
                } else if name == c"L_Toe" || name == c"R_Toe" {
                    [0.0, -0.1000, 0.1000]
                } else {
                    ada_pos
                };
                let ashley_heels_pos = if name == c"L_Foot" || name == c"R_Foot" {
                    [0.0, -0.3800, 0.0]
                } else if name == c"L_Toe" || name == c"R_Toe" {
                    [0.0, -0.1300, 0.0560]
                } else {
                    ashley_pos
                };
                state.joints.push(SkeletonJointTarget {
                    joint,
                    ada_pos,
                    ada_flat_pos,
                    ashley_pos,
                    ashley_heels_pos,
                    rot_override,
                });
            }
        }
    }

    if let Some(ik) = ik_leg
        && let Some(ik_methods) = IK_LEG_METHODS
            .get_or_init(|| IkLegMethods::resolve(api))
            .as_ref()
    {
        let preset = HOOK_SKELETON_PRESET.load(Ordering::Relaxed);
        let want_ada_ik = matches!(preset, 1 | 3 | 4);
        if want_ada_ik && !state.ik_applied_for_ada {
            if state.ik_original.is_none()
                && let (Some(h), Some(t), Some(r)) = (
                    api.float(ik_methods.get_heal, ik),
                    api.float(ik_methods.get_toe, ik),
                    api.float(ik_methods.get_rot_rate, ik),
                )
            {
                state.ik_original = Some((h, t, r));
            }
            let _ = api.set_float(ik_methods.set_heal, ik, ADA_IK_HEAL_HEIGHT);
            let _ = api.set_float(ik_methods.set_toe, ik, ADA_IK_TOE_HEIGHT);
            let _ = api.set_float(ik_methods.set_rot_rate, ik, ADA_IK_FOOT_ROT_RATE);
            state.ik_applied_for_ada = true;
        } else if !want_ada_ik && state.ik_applied_for_ada {
            if let Some((h, t, r)) = state.ik_original {
                let _ = api.set_float(ik_methods.set_heal, ik, h);
                let _ = api.set_float(ik_methods.set_toe, ik, t);
                let _ = api.set_float(ik_methods.set_rot_rate, ik, r);
            }
            state.ik_applied_for_ada = false;
        }
    }
}

pub(super) unsafe extern "C" fn pre_player_body_late_update(
    argc: c_int,
    argv: *mut *mut c_void,
    _arg_tys: *mut TypeDefinitionHandle,
    _ret_addr: u64,
) -> c_int {
    let preset = HOOK_SKELETON_PRESET.load(Ordering::Relaxed);
    let matched = if preset != 0 && argc >= 2 && !argv.is_null() {
        let this_addr = unsafe { *argv.add(1) } as usize;
        SKELETON_HOOK_STATE
            .try_lock()
            .is_ok_and(|s| s.body_updater_addr != 0 && s.body_updater_addr == this_addr)
    } else {
        false
    };
    SKELETON_LATE_UPDATE_MATCH.with(|c| c.set(matched));
    HOOK_CALL_ORIGINAL
}

pub(super) unsafe extern "C" fn post_player_body_late_update(
    _ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    let matched = SKELETON_LATE_UPDATE_MATCH.with(|c| {
        let m = c.get();
        c.set(false);
        m
    });
    if !matched {
        return;
    }
    let preset = HOOK_SKELETON_PRESET.load(Ordering::Relaxed);
    if preset == 0 {
        return;
    }
    let Ok(state) = SKELETON_HOOK_STATE.try_lock() else {
        return;
    };
    let (Some(api), Some(set_pos)) = (state.api, state.set_local_pos) else {
        return;
    };
    let hip_lift = match preset {
        1 | 3 | 4 => ADA_LEON_HOST_HIP_LIFT_Y,
        2 => ASHLEY_FLAT_LEON_HOST_HIP_LIFT_Y,
        _ => 0.0,
    };
    if hip_lift > 0.0
        && state.is_leon_host
        && let (Some(hip), Some(get_pos)) = (state.hip_joint.as_ref(), state.get_local_pos)
        && let Some(mut hip_pos) = api.vec3(get_pos, hip.0)
    {
        hip_pos.y += hip_lift;
        let _ = api.set_vec3(set_pos, hip.0, hip_pos);
    }
    for entry in &state.joints {
        let pos = match preset {
            2 => entry.ashley_pos,
            3 => entry.ada_flat_pos,
            4 => entry.ashley_heels_pos,
            _ => entry.ada_pos,
        };
        let _ = api.set_vec3(set_pos, entry.joint, Vec3::new(pos[0], pos[1], pos[2]));
        if let Some(rot) = entry.rot_override
            && let Some(set_rot) = state.set_local_rot
        {
            let _ = api.set_vec3(
                set_rot,
                entry.joint,
                Vec3 {
                    x: rot[0],
                    y: rot[1],
                    z: rot[2],
                    w: rot[3],
                },
            );
        }
    }
}

pub fn sync_hook_settings(settings: &CheatSettings) {
    if !settings.third_person_rifle_aim {
        RIFLE_AIM_WEAPON.store(0, Ordering::Relaxed);
    }
    HOOK_NO_RECOIL.store(settings.no_recoil, Ordering::Relaxed);
    HOOK_FULL_AUTO.store(settings.full_auto, Ordering::Relaxed);
    HOOK_AUTO_SAVE_PRO.store(settings.auto_save_on_pro, Ordering::Relaxed);
    HOOK_STEALTH.store(settings.stealth_mode, Ordering::Relaxed);
    HOOK_PARTNER_IGNORE.store(settings.partner_ignore_enemies, Ordering::Relaxed);
    HOOK_NO_STAGGER.store(settings.no_stagger_anti_grab, Ordering::Relaxed);
    if !settings.noclip {
        set_noclip_overrides(None);
    }
    HOOK_MELEE_ON_DEMAND.store(settings.melee_on_demand, Ordering::Relaxed);
    HOOK_MELEE_TARGET_TYPE.store(
        if settings.melee_on_demand {
            settings.melee_on_demand_type as u32
        } else {
            0
        },
        Ordering::Relaxed,
    );
    HOOK_MELEE_INCLUDE_DEAD.store(settings.melee_on_demand_include_dead, Ordering::Relaxed);
    let mayhem_mult = if settings.player_mayhem { 1.5 } else { 1.0 };
    HOOK_FIRE_RATE_BITS.store(
        (settings.fire_rate * mayhem_mult).to_bits(),
        Ordering::Relaxed,
    );
    HOOK_RELOAD_SPEED_BITS.store(
        (settings.reload_speed * mayhem_mult).to_bits(),
        Ordering::Relaxed,
    );
    HOOK_WEAPON_DAMAGE_BITS.store(
        settings.weapon_damage_multiplier.to_bits(),
        Ordering::Relaxed,
    );
    HOOK_MAGAZINE_MULT_BITS.store(settings.magazine_multiplier.to_bits(), Ordering::Relaxed);
    HOOK_INFINITE_PENETRATION.store(settings.infinite_penetration, Ordering::Relaxed);
    HOOK_ALWAYS_CRITICAL.store(settings.always_critical, Ordering::Relaxed);
    HOOK_NO_SPREAD.store(settings.no_spread, Ordering::Relaxed);
    HOOK_FREE_SHOP.store(settings.free_shop, Ordering::Relaxed);
    HOOK_FREE_CRAFTING.store(settings.free_crafting, Ordering::Relaxed);
    HOOK_VEHICLE_GOD_MODE.store(settings.vehicle_god_mode, Ordering::Relaxed);
    HOOK_SHOOTING_RANGE_FREEZE.store(settings.shooting_range_freeze_timer, Ordering::Relaxed);
    HOOK_FOV_MULT_BITS.store(settings.fov_multiplier.to_bits(), Ordering::Relaxed);
    HOOK_FOV_OFFSET_BITS.store(settings.fov_offset.to_bits(), Ordering::Relaxed);
    HOOK_AIM_FOV_OFFSET_BITS.store(settings.aim_fov_offset.to_bits(), Ordering::Relaxed);
    HOOK_CAMERA_ALWAYS_SAME.store(settings.camera_always_same, Ordering::Relaxed);
    HOOK_SKELETON_PRESET.store(settings.skeleton_preset.as_u8(), Ordering::Relaxed);
}

pub(super) fn set_player_aiming(aiming: bool) {
    IS_PLAYER_AIMING.store(aiming, Ordering::Relaxed);
}

pub fn push_free_cam_mouse_delta(dx: i32, dy: i32) {
    FREECAM_MOUSE_DX.fetch_add(dx, Ordering::Relaxed);
    FREECAM_MOUSE_DY.fetch_add(dy, Ordering::Relaxed);
}

pub fn set_free_cam_flying_active(active: bool) {
    FREECAM_FLYING_ACTIVE.store(active, Ordering::Relaxed);
    if !active {
        FREECAM_MOUSE_DX.store(0, Ordering::Relaxed);
        FREECAM_MOUSE_DY.store(0, Ordering::Relaxed);
    }
}

pub fn set_block_game_input(blocked_kb: bool, block_escape: bool, block_mouse_buttons: bool) {
    HOOK_BLOCK_KEYBOARD.store(blocked_kb, Ordering::Relaxed);
    HOOK_BLOCK_ESCAPE.store(block_escape, Ordering::Relaxed);
    HOOK_BLOCK_MOUSE_BUTTONS.store(block_mouse_buttons, Ordering::Relaxed);
}

pub fn is_blocking_game_keyboard() -> bool {
    HOOK_BLOCK_KEYBOARD.load(Ordering::Relaxed)
}

pub fn set_waypoint_beacon_active(active: bool) {
    WAYPOINT_BEACON_ACTIVE.store(active, Ordering::Relaxed);
}

pub fn is_waypoint_beacon_active() -> bool {
    WAYPOINT_BEACON_ACTIVE.load(Ordering::Relaxed)
}

pub fn set_analytics_active(active: bool) {
    ANALYTICS_ACTIVE.store(active, Ordering::Relaxed);
}

pub fn is_analytics_active() -> bool {
    ANALYTICS_ACTIVE.load(Ordering::Relaxed)
}

pub fn set_aim_preview_ray(ray: Option<([f32; 3], [f32; 3])>) {
    if let Some(([ox, oy, oz], [dx, dy, dz])) = ray {
        AIM_RAY_OX.store(ox.to_bits(), Ordering::Relaxed);
        AIM_RAY_OY.store(oy.to_bits(), Ordering::Relaxed);
        AIM_RAY_OZ.store(oz.to_bits(), Ordering::Relaxed);
        AIM_RAY_DX.store(dx.to_bits(), Ordering::Relaxed);
        AIM_RAY_DY.store(dy.to_bits(), Ordering::Relaxed);
        AIM_RAY_DZ.store(dz.to_bits(), Ordering::Relaxed);
        AIM_PREVIEW_ACTIVE.store(true, Ordering::Release);
    } else {
        AIM_PREVIEW_ACTIVE.store(false, Ordering::Release);
    }
}

pub fn is_aim_preview_active() -> bool {
    AIM_PREVIEW_ACTIVE.load(Ordering::Acquire)
}

pub(super) fn get_aim_preview_ray() -> Option<([f32; 3], [f32; 3])> {
    if !AIM_PREVIEW_ACTIVE.load(Ordering::Acquire) {
        return None;
    }
    let origin = [
        f32::from_bits(AIM_RAY_OX.load(Ordering::Relaxed)),
        f32::from_bits(AIM_RAY_OY.load(Ordering::Relaxed)),
        f32::from_bits(AIM_RAY_OZ.load(Ordering::Relaxed)),
    ];
    let dir = [
        f32::from_bits(AIM_RAY_DX.load(Ordering::Relaxed)),
        f32::from_bits(AIM_RAY_DY.load(Ordering::Relaxed)),
        f32::from_bits(AIM_RAY_DZ.load(Ordering::Relaxed)),
    ];
    (origin.iter().all(|v| v.is_finite()) && dir.iter().all(|v| v.is_finite()))
        .then_some((origin, dir))
}

pub(super) fn scale_hook_f32(raw_bits: u32, multiplier: f32) -> u32 {
    if multiplier <= DEFAULT_WEAPON_RATE + 0.001 || !multiplier.is_finite() {
        return raw_bits;
    }
    let value = f32::from_bits(raw_bits);
    if !value.is_finite() {
        return raw_bits;
    }
    (value * multiplier).to_bits()
}

pub(super) unsafe extern "C" fn pre_request_recoil(
    _argc: c_int,
    _argv: *mut *mut c_void,
    _arg_tys: *mut TypeDefinitionHandle,
    _ret_addr: u64,
) -> c_int {
    let _perf = perf::scope("hook.request_recoil.pre");
    if HOOK_NO_RECOIL.load(Ordering::Relaxed) {
        HOOK_SKIP_ORIGINAL
    } else {
        HOOK_CALL_ORIGINAL
    }
}

pub(super) fn set_partner_body_addrs(addrs: &[usize]) {
    for (slot, dst) in PARTNER_BODY_ADDRS.iter().enumerate() {
        dst.store(addrs.get(slot).copied().unwrap_or(0), Ordering::Relaxed);
    }
}

fn is_partner_body_addr(addr: usize) -> bool {
    addr != 0
        && PARTNER_BODY_ADDRS
            .iter()
            .any(|slot| slot.load(Ordering::Relaxed) == addr)
}

pub(super) unsafe extern "C" fn pre_guard_pause_manager_null(
    argc: c_int,
    argv: *mut *mut c_void,
    _arg_tys: *mut TypeDefinitionHandle,
    _ret_addr: u64,
) -> c_int {
    // share.PauseManager::isPausedUpdate(via.GameObject obj):
    // argv[0] = thread_ctx, argv[1] = this (PauseManager), argv[2] = obj (via.GameObject).
    // When obj is null (e.g. during dynamic player control handoff), the native code
    // dereferences [r8+0x20] without a null check and crashes with 0xC0000005.
    if argc >= 3 && !argv.is_null() && unsafe { (*argv.add(2)).is_null() } {
        return HOOK_SKIP_ORIGINAL;
    }
    HOOK_CALL_ORIGINAL
}

pub(super) unsafe extern "C" fn pre_partner_watch_player(
    argc: c_int,
    argv: *mut *mut c_void,
    _arg_tys: *mut TypeDefinitionHandle,
    _ret_addr: u64,
) -> c_int {
    let target = CONTROLLED_PARTNER_HEAD.load(Ordering::Acquire);
    // Input mode clears the NPC look-at request data. The partner's motion tree
    // can still call watchPlayer while the same body is driven by player input.
    if target != 0 && argc >= 2 && !argv.is_null() && unsafe { *argv.add(1) } as usize == target {
        HOOK_SKIP_ORIGINAL
    } else {
        HOOK_CALL_ORIGINAL
    }
}

pub(super) unsafe extern "C" fn pre_block_stealth(
    argc: c_int,
    argv: *mut *mut c_void,
    _arg_tys: *mut TypeDefinitionHandle,
    _ret_addr: u64,
) -> c_int {
    let _perf = perf::scope("hook.stealth.pre");
    if HOOK_STEALTH.load(Ordering::Relaxed) {
        return HOOK_SKIP_ORIGINAL;
    }
    if HOOK_PARTNER_IGNORE.load(Ordering::Relaxed) && argc >= 3 && !argv.is_null() {
        let target_addr = unsafe { *argv.add(2) } as usize;
        if is_partner_body_addr(target_addr) {
            return HOOK_SKIP_ORIGINAL;
        }
    }
    HOOK_CALL_ORIGINAL
}

pub(super) unsafe extern "C" fn post_block_stealth_zero(
    ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    let _perf = perf::scope("hook.stealth.post");
    if HOOK_STEALTH.load(Ordering::Relaxed) && !ret_val.is_null() {
        unsafe {
            *ret_val = ptr::null_mut();
        }
    }
}

#[derive(Default)]
struct RapidMotionHookState {
    api: Option<Api>,
    motion_field: Option<Field>,
    arg_handle_id: Option<Method>,
    motion_layer_count: Option<Method>,
    motion_get_layer: Option<Method>,
    layer_set_speed: Option<Method>,
}

static RAPID_MOTION_HOOK_STATE: Mutex<RapidMotionHookState> = Mutex::new(RapidMotionHookState {
    api: None,
    motion_field: None,
    arg_handle_id: None,
    motion_layer_count: None,
    motion_get_layer: None,
    layer_set_speed: None,
});

pub(super) fn init_rapid_motion_hook(
    api: Api,
    motion_field: Field,
    arg_handle_id: Method,
    motion_layer_count: Method,
    motion_get_layer: Method,
    layer_set_speed: Method,
) {
    if let Ok(mut state) = RAPID_MOTION_HOOK_STATE.lock() {
        state.api = Some(api);
        state.motion_field = Some(motion_field);
        state.arg_handle_id = Some(arg_handle_id);
        state.motion_layer_count = Some(motion_layer_count);
        state.motion_get_layer = Some(motion_get_layer);
        state.layer_set_speed = Some(layer_set_speed);
    }
}

fn apply_rapid_layer_speed(argc: c_int, argv: *mut *mut c_void, speed: f32) {
    if argc < 3 || argv.is_null() {
        return;
    }
    let this_addr = unsafe { *argv.add(1) } as usize;
    let arg_addr = unsafe { *argv.add(2) } as usize;
    if this_addr == 0 || arg_addr == 0 {
        return;
    }
    let Ok(state) = RAPID_MOTION_HOOK_STATE.try_lock() else {
        return;
    };
    let (
        Some(api),
        Some(motion_field),
        Some(arg_handle_id),
        Some(motion_layer_count),
        Some(motion_get_layer),
        Some(layer_set_speed),
    ) = (
        state.api,
        state.motion_field,
        state.arg_handle_id,
        state.motion_layer_count,
        state.motion_get_layer,
        state.layer_set_speed,
    )
    else {
        return;
    };
    let action = Object::from_addr(this_addr);
    let arg = Object::from_addr(arg_addr);
    let Some(motion) = api.object_field(motion_field, action) else {
        return;
    };
    let Some(layer_idx) = api.integer(arg_handle_id, arg) else {
        return;
    };
    let Some(layer_count) = api.integer(motion_layer_count, motion) else {
        return;
    };
    if layer_idx < 0 || layer_idx >= layer_count {
        return;
    }
    if let Some(layer) = api.object_with_u32(motion_get_layer, motion, layer_idx as u32) {
        let _ = api.set_float(layer_set_speed, layer, speed);
    }
}

pub(super) unsafe extern "C" fn pre_rapid_action_update(
    argc: c_int,
    argv: *mut *mut c_void,
    _arg_tys: *mut TypeDefinitionHandle,
    _ret_addr: u64,
) -> c_int {
    let _perf = perf::scope("hook.rapid_motion.update");
    let multiplier = f32::from_bits(HOOK_FIRE_RATE_BITS.load(Ordering::Relaxed));
    if multiplier > DEFAULT_WEAPON_RATE + 0.001 {
        apply_rapid_layer_speed(argc, argv, multiplier);
    }
    HOOK_CALL_ORIGINAL
}

pub(super) unsafe extern "C" fn pre_rapid_action_end(
    argc: c_int,
    argv: *mut *mut c_void,
    _arg_tys: *mut TypeDefinitionHandle,
    _ret_addr: u64,
) -> c_int {
    let multiplier = f32::from_bits(HOOK_FIRE_RATE_BITS.load(Ordering::Relaxed));
    if multiplier > DEFAULT_WEAPON_RATE + 0.001 {
        apply_rapid_layer_speed(argc, argv, 1.0);
    }
    HOOK_CALL_ORIGINAL
}

/// `chainsaw.Gun::get_RapidSpeed()` returns a cooldown frame multiplier (smaller = faster;
/// the game's own exclusive upgrade divides by `_RapidSpeedScale`). Dividing by `multiplier`
/// shrinks the rapid-fire lockout window in `WeaponBehaviorTreeAction_Rapid::update`.
pub(super) unsafe extern "C" fn post_scale_rapid_speed(
    ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    let _perf = perf::scope("hook.fire_rate.post");
    let multiplier = f32::from_bits(HOOK_FIRE_RATE_BITS.load(Ordering::Relaxed));
    if multiplier <= DEFAULT_WEAPON_RATE + 0.001 || ret_val.is_null() {
        return;
    }
    let raw_bits = (unsafe { *ret_val } as usize) as u32;
    let scaled_bits = scale_hook_f32(raw_bits, 1.0 / multiplier);
    unsafe {
        *ret_val = ptr::without_provenance_mut(scaled_bits as usize);
    }
}

/// `chainsaw.Gun::get_PumpActionRapidSpeed()` is an animation playback rate (larger = faster).
pub(super) unsafe extern "C" fn post_scale_pump_rapid_speed(
    ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    let _perf = perf::scope("hook.fire_rate.post");
    let multiplier = f32::from_bits(HOOK_FIRE_RATE_BITS.load(Ordering::Relaxed));
    if multiplier <= DEFAULT_WEAPON_RATE + 0.001 || ret_val.is_null() {
        return;
    }
    let raw_bits = (unsafe { *ret_val } as usize) as u32;
    let scaled_bits = scale_hook_f32(raw_bits, multiplier);
    unsafe {
        *ret_val = ptr::without_provenance_mut(scaled_bits as usize);
    }
}

pub(super) unsafe extern "C" fn post_scale_reload_speed(
    ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    let _perf = perf::scope("hook.reload_speed.post");
    let multiplier = f32::from_bits(HOOK_RELOAD_SPEED_BITS.load(Ordering::Relaxed));
    if multiplier <= DEFAULT_WEAPON_RATE + 0.001 || ret_val.is_null() {
        return;
    }
    let raw_bits = (unsafe { *ret_val } as usize) as u32;
    let scaled_bits = scale_hook_f32(raw_bits, multiplier);
    unsafe {
        *ret_val = ptr::without_provenance_mut(scaled_bits as usize);
    }
}

#[derive(Default)]
struct DamageHitHookState {
    api: Option<Api>,
    get_attack_owner: Option<Method>,
    get_damage: Option<Method>,
    set_damage: Option<Method>,
    set_is_critical: Option<Method>,
}

static DAMAGE_HIT_HOOK_STATE: Mutex<DamageHitHookState> = Mutex::new(DamageHitHookState {
    api: None,
    get_attack_owner: None,
    get_damage: None,
    set_damage: None,
    set_is_critical: None,
});

pub(super) fn set_player_body_go_addr(addr: usize) {
    PLAYER_BODY_GO_ADDR.store(addr, Ordering::Relaxed);
}

pub(super) fn set_player_hit_controller_addr(addr: usize) {
    PLAYER_HIT_CONTROLLER_ADDR.store(addr, Ordering::Relaxed);
}

/// Reject incoming damage/stagger hits targeting the player while keeping `HitController` enabled
/// so outgoing melee kicks, knife slashes, and weapon hits continue to register normally.
pub(super) unsafe extern "C" fn pre_no_stagger_check_damage(
    argc: c_int,
    argv: *mut *mut c_void,
    _arg_tys: *mut TypeDefinitionHandle,
    _ret_addr: u64,
) -> c_int {
    let matched = HOOK_NO_STAGGER.load(Ordering::Relaxed) && argc >= 2 && !argv.is_null() && {
        let target_hc = (unsafe { *argv.add(1) }) as usize;
        let player_hc = PLAYER_HIT_CONTROLLER_ADDR.load(Ordering::Relaxed);
        player_hc != 0 && target_hc == player_hc
    };
    NO_STAGGER_DAMAGE_MATCH.with(|c| c.set(matched));
    HOOK_CALL_ORIGINAL
}

pub(super) unsafe extern "C" fn post_no_stagger_check_damage(
    ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    if NO_STAGGER_DAMAGE_MATCH.with(|c| c.replace(false)) && !ret_val.is_null() {
        unsafe {
            *ret_val = ptr::without_provenance_mut(0);
        }
    }
}

pub(super) fn init_damage_hit_hook(
    api: Api,
    get_attack_owner: Method,
    get_damage: Method,
    set_damage: Method,
    set_is_critical: Method,
) {
    if let Ok(mut state) = DAMAGE_HIT_HOOK_STATE.lock() {
        state.api = Some(api);
        state.get_attack_owner = Some(get_attack_owner);
        state.get_damage = Some(get_damage);
        state.set_damage = Some(set_damage);
        state.set_is_critical = Some(set_is_critical);
    }
}

pub(super) unsafe extern "C" fn pre_callback_damage_hit(
    argc: c_int,
    argv: *mut *mut c_void,
    _arg_tys: *mut TypeDefinitionHandle,
    _ret_addr: u64,
) -> c_int {
    let dmg_mult = f32::from_bits(HOOK_WEAPON_DAMAGE_BITS.load(Ordering::Relaxed));
    let force_crit = HOOK_ALWAYS_CRITICAL.load(Ordering::Relaxed);
    if (dmg_mult <= DEFAULT_WEAPON_RATE + 0.001 && !force_crit) || argc < 3 || argv.is_null() {
        return HOOK_CALL_ORIGINAL;
    }
    let player_body = PLAYER_BODY_GO_ADDR.load(Ordering::Relaxed);
    let info_addr = unsafe { *argv.add(2) } as usize;
    if player_body == 0 || info_addr == 0 {
        return HOOK_CALL_ORIGINAL;
    }
    let Ok(state) = DAMAGE_HIT_HOOK_STATE.try_lock() else {
        return HOOK_CALL_ORIGINAL;
    };
    let (Some(api), Some(get_owner), Some(get_damage), Some(set_damage), Some(set_is_critical)) = (
        state.api,
        state.get_attack_owner,
        state.get_damage,
        state.set_damage,
        state.set_is_critical,
    ) else {
        return HOOK_CALL_ORIGINAL;
    };
    let info = Object::from_addr(info_addr);
    let Some(owner) = api.object(get_owner, info) else {
        return HOOK_CALL_ORIGINAL;
    };
    if owner.addr() != player_body {
        return HOOK_CALL_ORIGINAL;
    }
    if dmg_mult > DEFAULT_WEAPON_RATE + 0.001
        && let Some(raw_dmg) = api.integer(get_damage, info)
        && raw_dmg > 0
    {
        let scaled = ((raw_dmg as f64) * (dmg_mult as f64))
            .round()
            .clamp(1.0, 999_999.0) as i32;
        let _ = api.set_integer(set_damage, info, scaled);
    }
    if force_crit {
        let _ = api.set_bool(set_is_critical, info, true);
    }
    HOOK_CALL_ORIGINAL
}

pub(super) unsafe extern "C" fn post_infinite_penetration(
    ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    if HOOK_INFINITE_PENETRATION.load(Ordering::Relaxed) && !ret_val.is_null() {
        unsafe {
            *ret_val = ptr::without_provenance_mut(99);
        }
    }
}

pub(super) unsafe extern "C" fn post_always_critical(
    ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    if HOOK_ALWAYS_CRITICAL.load(Ordering::Relaxed) && !ret_val.is_null() {
        unsafe {
            *ret_val = ptr::without_provenance_mut(100.0f32.to_bits() as usize);
        }
    }
}

pub(super) unsafe extern "C" fn post_no_spread(
    ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    if HOOK_NO_SPREAD.load(Ordering::Relaxed) && !ret_val.is_null() {
        unsafe {
            *ret_val = ptr::without_provenance_mut(0.0f32.to_bits() as usize);
        }
    }
}

pub(super) unsafe extern "C" fn post_scale_magazine_max(
    ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    let mult = f32::from_bits(HOOK_MAGAZINE_MULT_BITS.load(Ordering::Relaxed));
    if mult <= DEFAULT_WEAPON_RATE + 0.001 || ret_val.is_null() {
        return;
    }
    let raw = (unsafe { *ret_val } as usize) as i32;
    if raw > 0 && raw < 999 {
        let scaled = ((raw as f32) * mult).round().clamp(1.0, 999.0) as i32;
        unsafe {
            *ret_val = ptr::without_provenance_mut(scaled as usize);
        }
    }
}

pub(super) unsafe extern "C" fn pre_free_shop_skip(
    _argc: c_int,
    _argv: *mut *mut c_void,
    _arg_tys: *mut TypeDefinitionHandle,
    _ret_addr: u64,
) -> c_int {
    if HOOK_FREE_SHOP.load(Ordering::Relaxed) {
        HOOK_SKIP_ORIGINAL
    } else {
        HOOK_CALL_ORIGINAL
    }
}

pub(super) unsafe extern "C" fn post_free_shop_zero(
    ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    if HOOK_FREE_SHOP.load(Ordering::Relaxed) && !ret_val.is_null() {
        unsafe {
            *ret_val = ptr::null_mut();
        }
    }
}

pub(super) unsafe extern "C" fn post_free_crafting_true(
    ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    if HOOK_FREE_CRAFTING.load(Ordering::Relaxed) && !ret_val.is_null() {
        unsafe {
            *ret_val = ptr::without_provenance_mut(1);
        }
    }
}

pub(super) unsafe extern "C" fn pre_vehicle_god_mode_skip(
    _argc: c_int,
    _argv: *mut *mut c_void,
    _arg_tys: *mut TypeDefinitionHandle,
    _ret_addr: u64,
) -> c_int {
    if HOOK_VEHICLE_GOD_MODE.load(Ordering::Relaxed) {
        HOOK_SKIP_ORIGINAL
    } else {
        HOOK_CALL_ORIGINAL
    }
}

#[derive(Default)]
struct ShootingGalleryHookState {
    api: Option<Api>,
    timer_field: Option<Field>,
    bonus_timer_field: Option<Field>,
    score_field: Option<Field>,
}

static SHOOTING_GALLERY_STATE: Mutex<ShootingGalleryHookState> =
    Mutex::new(ShootingGalleryHookState {
        api: None,
        timer_field: None,
        bonus_timer_field: None,
        score_field: None,
    });

pub(super) fn init_shooting_gallery_hook(
    api: Api,
    timer_field: Field,
    bonus_timer_field: Field,
    score_field: Field,
) {
    if let Ok(mut state) = SHOOTING_GALLERY_STATE.lock() {
        state.api = Some(api);
        state.timer_field = Some(timer_field);
        state.bonus_timer_field = Some(bonus_timer_field);
        state.score_field = Some(score_field);
    }
}

pub(super) fn trigger_shooting_range_max_score() {
    SHOOTING_RANGE_MAX_SCORE_PULSE.store(true, Ordering::Relaxed);
}

pub(super) unsafe extern "C" fn pre_shooting_gallery_update(
    argc: c_int,
    argv: *mut *mut c_void,
    _arg_tys: *mut TypeDefinitionHandle,
    _ret_addr: u64,
) -> c_int {
    let freeze = HOOK_SHOOTING_RANGE_FREEZE.load(Ordering::Relaxed);
    let max_score = SHOOTING_RANGE_MAX_SCORE_PULSE.swap(false, Ordering::Relaxed);
    if (!freeze && !max_score) || argc < 2 || argv.is_null() {
        return HOOK_CALL_ORIGINAL;
    }
    let this_addr = unsafe { *argv.add(1) } as usize;
    if this_addr == 0 {
        return HOOK_CALL_ORIGINAL;
    }
    let Ok(state) = SHOOTING_GALLERY_STATE.try_lock() else {
        return HOOK_CALL_ORIGINAL;
    };
    let Some(api) = state.api else {
        return HOOK_CALL_ORIGINAL;
    };
    let ctrl = Object::from_addr(this_addr);
    if freeze {
        if let Some(tf) = state.timer_field {
            let _ = api.set_f32_field(tf, ctrl, 99.0);
        }
        if let Some(bf) = state.bonus_timer_field {
            let _ = api.set_f32_field(bf, ctrl, 99.0);
        }
    }
    if max_score && let Some(sf) = state.score_field {
        let _ = api.set_i32_field(sf, ctrl, 99_999);
    }
    HOOK_CALL_ORIGINAL
}

pub(super) unsafe extern "C" fn post_has_full_auto_gun(
    ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    let _perf = perf::scope("hook.full_auto.post");
    if HOOK_FULL_AUTO.load(Ordering::Relaxed) && !ret_val.is_null() {
        unsafe {
            *ret_val = ptr::without_provenance_mut(1);
        }
    }
}

pub(super) fn set_auto_save_pro_field_offset(offset: u32) {
    AUTO_SAVE_PRO_FIELD_OFFSET.store(offset, Ordering::Relaxed);
}

pub(super) unsafe extern "C" fn pre_auto_save_setting(
    argc: c_int,
    argv: *mut *mut c_void,
    _arg_tys: *mut TypeDefinitionHandle,
    _ret_addr: u64,
) -> c_int {
    let _perf = perf::scope("hook.save_on_pro.pre");
    if HOOK_AUTO_SAVE_PRO.load(Ordering::Relaxed) && argc >= 2 && !argv.is_null() {
        let offset = AUTO_SAVE_PRO_FIELD_OFFSET.load(Ordering::Relaxed);
        let this = unsafe { *argv.add(1) };
        if offset > 0 && !this.is_null() {
            unsafe {
                this.cast::<u8>().add(offset as usize).write_unaligned(1);
            }
        }
    }
    HOOK_CALL_ORIGINAL
}

pub(super) unsafe extern "C" fn post_save_on_pro(
    ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    let _perf = perf::scope("hook.save_on_pro.post");
    if HOOK_AUTO_SAVE_PRO.load(Ordering::Relaxed) && !ret_val.is_null() {
        unsafe {
            *ret_val = ptr::without_provenance_mut(1);
        }
    }
}

pub(super) fn set_wallhack_ground_override(active: bool) {
    HOOK_WALLHACK_GROUND.store(active, Ordering::Relaxed);
}

pub(super) fn init_noclip_ground_fields(api: Api, adsorber: Field, ground: Field) {
    let _ = NOCLIP_GROUND_FIELDS.set((api, adsorber, ground));
}

pub(super) fn set_noclip_overrides(target: Option<(Object, Object, Object, Object)>) {
    let (controller, body, head, adsorber) = target
        .map_or((0, 0, 0, 0), |(cc, body, head, adsorber)| {
            (cc.addr(), body.addr(), head.addr(), adsorber.addr())
        });
    NOCLIP_CONTROLLER.store(controller, Ordering::Relaxed);
    NOCLIP_BODY_UPDATER.store(body, Ordering::Relaxed);
    NOCLIP_HEAD_UPDATER.store(head, Ordering::Relaxed);
    NOCLIP_GROUND_ADSORBER.store(adsorber, Ordering::Relaxed);
    HOOK_NOCLIP_ACTIVE.store(target.is_some(), Ordering::Relaxed);
}

pub(super) unsafe extern "C" fn pre_noclip_update_state_tags(
    argc: c_int,
    argv: *mut *mut c_void,
    _arg_tys: *mut TypeDefinitionHandle,
    _ret_addr: u64,
) -> c_int {
    let target = NOCLIP_BODY_UPDATER.load(Ordering::Relaxed);
    if target != 0
        && argc >= 2
        && !argv.is_null()
        && unsafe { *argv.add(1) } as usize == target
        && let Some(&(api, adsorber_field, ground)) = NOCLIP_GROUND_FIELDS.get()
        && let Some(adsorber) = api.object_field(adsorber_field, Object::from_addr(target))
    {
        // The state update reads the adsorber field directly, bypassing get_Ground and checkFall.
        let _perf = perf::scope("hook.noclip_state_tags.pre");
        let _ = api.set_bool_field(ground, adsorber, true);
    }
    HOOK_CALL_ORIGINAL
}

pub(super) unsafe extern "C" fn pre_noclip_adsorber_check_ground(
    argc: c_int,
    argv: *mut *mut c_void,
    _arg_tys: *mut TypeDefinitionHandle,
    _ret_addr: u64,
) -> c_int {
    let target = NOCLIP_GROUND_ADSORBER.load(Ordering::Relaxed);
    let flying = target != 0
        && argc >= 3
        && !argv.is_null()
        && unsafe { *argv.add(1) } as usize == target
        && unsafe { *argv.add(2) } as usize & 0xff == 0;
    NOCLIP_ADSORBER_MATCH.set(flying);
    HOOK_CALL_ORIGINAL
}

pub(super) unsafe extern "C" fn post_noclip_adsorber_check_ground(
    ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    // lateUpdate consumes this result to set both the adsorber and controller airborne state.
    if NOCLIP_ADSORBER_MATCH.replace(false) && !ret_val.is_null() {
        let _perf = perf::scope("hook.noclip_adsorber_ground.post");
        unsafe {
            *ret_val = ptr::without_provenance_mut(1);
        }
    }
}

pub(super) unsafe extern "C" fn pre_character_controller_ground(
    argc: c_int,
    argv: *mut *mut c_void,
    _arg_tys: *mut TypeDefinitionHandle,
    _ret_addr: u64,
) -> c_int {
    let target = NOCLIP_CONTROLLER.load(Ordering::Relaxed);
    let flying =
        target != 0 && argc >= 2 && !argv.is_null() && unsafe { *argv.add(1) } as usize == target;
    NOCLIP_GROUND_MATCH.set(flying);
    HOOK_CALL_ORIGINAL
}

pub(super) unsafe extern "C" fn post_character_controller_ground(
    ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    let _perf = perf::scope("hook.noclip_ground.post");
    if (NOCLIP_GROUND_MATCH.replace(false) || HOOK_WALLHACK_GROUND.load(Ordering::Relaxed))
        && !ret_val.is_null()
    {
        unsafe {
            *ret_val = ptr::without_provenance_mut(1);
        }
    }
}

pub(super) unsafe extern "C" fn pre_noclip_check_fall(
    argc: c_int,
    argv: *mut *mut c_void,
    _arg_tys: *mut TypeDefinitionHandle,
    _ret_addr: u64,
) -> c_int {
    let target = NOCLIP_BODY_UPDATER.load(Ordering::Relaxed);
    let block =
        target != 0 && argc >= 2 && !argv.is_null() && unsafe { *argv.add(1) } as usize == target;
    NOCLIP_CHECK_BLOCKED.set(block);
    if block {
        HOOK_SKIP_ORIGINAL
    } else {
        HOOK_CALL_ORIGINAL
    }
}

pub(super) unsafe extern "C" fn pre_noclip_check_terrain_action(
    argc: c_int,
    argv: *mut *mut c_void,
    _arg_tys: *mut TypeDefinitionHandle,
    _ret_addr: u64,
) -> c_int {
    let target = NOCLIP_HEAD_UPDATER.load(Ordering::Relaxed);
    let block =
        target != 0 && argc >= 2 && !argv.is_null() && unsafe { *argv.add(1) } as usize == target;
    NOCLIP_CHECK_BLOCKED.set(block);
    if block {
        let _perf = perf::scope("hook.noclip_terrain_action.pre");
        HOOK_SKIP_ORIGINAL
    } else {
        HOOK_CALL_ORIGINAL
    }
}

pub(super) unsafe extern "C" fn post_noclip_blocked_check(
    ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    if NOCLIP_CHECK_BLOCKED.replace(false) && !ret_val.is_null() {
        unsafe {
            *ret_val = ptr::null_mut();
        }
    }
}

pub(super) fn set_alive_enemy_addrs(ctx_addrs: &[usize], body_addrs: &[usize]) {
    for (slot, dst) in ALIVE_ENEMY_CTX_ADDRS.iter().enumerate() {
        dst.store(ctx_addrs.get(slot).copied().unwrap_or(0), Ordering::Relaxed);
    }
    for (slot, dst) in ALIVE_ENEMY_BODY_ADDRS.iter().enumerate() {
        dst.store(
            body_addrs.get(slot).copied().unwrap_or(0),
            Ordering::Relaxed,
        );
    }
}

fn is_alive_enemy_ctx(addr: usize) -> bool {
    addr != 0
        && ALIVE_ENEMY_CTX_ADDRS
            .iter()
            .any(|slot| slot.load(Ordering::Relaxed) == addr)
}

fn is_alive_enemy_body(addr: usize) -> bool {
    addr != 0
        && ALIVE_ENEMY_BODY_ADDRS
            .iter()
            .any(|slot| slot.load(Ordering::Relaxed) == addr)
}

pub(super) unsafe extern "C" fn pre_melee_on_demand(
    argc: c_int,
    argv: *mut *mut c_void,
    _arg_tys: *mut TypeDefinitionHandle,
    _ret_addr: u64,
) -> c_int {
    let _perf = perf::scope("hook.melee_on_demand.pre");
    let alive = if HOOK_MELEE_ON_DEMAND.load(Ordering::Relaxed) {
        if HOOK_MELEE_INCLUDE_DEAD.load(Ordering::Relaxed) {
            true
        } else if argc >= 3 && !argv.is_null() {
            let target_go = unsafe { *argv.add(2) } as usize;
            is_alive_enemy_body(target_go)
        } else {
            false
        }
    } else {
        false
    };
    FATAL_TARGET_ALIVE.store(alive, Ordering::Relaxed);
    HOOK_CALL_ORIGINAL
}

pub(super) unsafe extern "C" fn post_melee_on_demand(
    ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    let _perf = perf::scope("hook.melee_on_demand.post");
    if HOOK_MELEE_ON_DEMAND.load(Ordering::Relaxed)
        && FATAL_TARGET_ALIVE.load(Ordering::Relaxed)
        && !ret_val.is_null()
    {
        unsafe {
            *ret_val = ptr::without_provenance_mut(1);
        }
    }
}

pub(super) unsafe extern "C" fn pre_melee_target_type(
    argc: c_int,
    argv: *mut *mut c_void,
    _arg_tys: *mut TypeDefinitionHandle,
    _ret_addr: u64,
) -> c_int {
    let _perf = perf::scope("hook.melee_target_type.pre");
    let alive = if HOOK_MELEE_TARGET_TYPE.load(Ordering::Relaxed) != 0 {
        if HOOK_MELEE_INCLUDE_DEAD.load(Ordering::Relaxed) {
            true
        } else if argc >= 3 && !argv.is_null() {
            let enemy_ctx = unsafe { *argv.add(2) } as usize;
            is_alive_enemy_ctx(enemy_ctx)
        } else {
            false
        }
    } else {
        false
    };
    MELEE_TARGET_ALIVE.store(alive, Ordering::Relaxed);
    HOOK_CALL_ORIGINAL
}

pub(super) unsafe extern "C" fn post_melee_target_type(
    ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    let _perf = perf::scope("hook.melee_target_type.post");
    let target_type = HOOK_MELEE_TARGET_TYPE.load(Ordering::Relaxed);
    if target_type != 0 && MELEE_TARGET_ALIVE.load(Ordering::Relaxed) && !ret_val.is_null() {
        unsafe {
            *ret_val = ptr::without_provenance_mut(target_type as usize);
        }
    }
}

fn is_escape_physically_down() -> bool {
    // SAFETY: `GetAsyncKeyState` reads physical key state with no pointer arguments.
    unsafe { (GetAsyncKeyState(i32::from(VK_ESCAPE.0)) as u16 & 0x8000) != 0 }
}

fn should_allow_freecam_escape_passthrough() -> bool {
    !HOOK_BLOCK_ESCAPE.load(Ordering::Relaxed)
        && FREECAM_FLYING_ACTIVE.load(Ordering::Relaxed)
        && is_escape_physically_down()
}

fn should_suppress_keyboard() -> bool {
    if should_allow_freecam_escape_passthrough() {
        return false;
    }
    if HOOK_BLOCK_KEYBOARD.load(Ordering::Relaxed) {
        return true;
    }
    if HOOK_BLOCK_ESCAPE.load(Ordering::Relaxed) && is_escape_physically_down() {
        HOOK_BLOCK_KEYBOARD.store(true, Ordering::Relaxed);
        return true;
    }
    false
}

pub(super) unsafe extern "C" fn post_block_keyboard_bool(
    ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    let _perf = perf::scope("hook.block_keyboard.post");
    if should_suppress_keyboard() && !ret_val.is_null() {
        unsafe {
            *ret_val = ptr::null_mut();
        }
    }
}

pub(super) unsafe extern "C" fn post_block_mouse_button(
    ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    let _perf = perf::scope("hook.block_mouse_button.post");
    if HOOK_BLOCK_MOUSE_BUTTONS.load(Ordering::Relaxed) && !ret_val.is_null() {
        unsafe {
            *ret_val = ptr::null_mut();
        }
    }
}

pub(super) unsafe extern "C" fn post_block_gui_or_command_input(
    ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    let _perf = perf::scope("hook.block_gui_or_command_input.post");
    if should_allow_freecam_escape_passthrough() {
        return;
    }
    if (should_suppress_keyboard() || HOOK_BLOCK_MOUSE_BUTTONS.load(Ordering::Relaxed))
        && !ret_val.is_null()
    {
        unsafe {
            *ret_val = ptr::null_mut();
        }
    }
}

pub(super) fn is_rifle(weapon: i32) -> bool {
    // WeaponID (not inventory ItemID): SR M1903, Stingray, CQBR.
    matches!(weapon, 4400..=4402)
}

pub(super) fn use_shoulder_aim(weapon: i32, state: u32) -> bool {
    // PlayerCameraState: HoldIronSight through ViaScope, excluding RifleChangeWeapon (12).
    is_rifle(weapon) && matches!(state, 7..=11)
}

pub(super) unsafe extern "C" fn post_player_camera_state(
    ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    if HOOK_NOCLIP_ACTIVE.load(Ordering::Relaxed) && !ret_val.is_null() {
        let state = unsafe { *ret_val } as usize as u32;
        if let Some(state) = noclip_camera_state(state) {
            unsafe { *ret_val = ptr::without_provenance_mut(state as usize) };
        }
    }
    let weapon = RIFLE_AIM_WEAPON.load(Ordering::Relaxed);
    if weapon == 0 || ret_val.is_null() {
        return;
    }
    let state = unsafe { *ret_val } as usize as u32;
    if use_shoulder_aim(weapon, state) {
        const HOLD: usize = 6;
        unsafe { *ret_val = ptr::without_provenance_mut(HOLD) };
    }
}

fn noclip_camera_state(state: u32) -> Option<u32> {
    matches!(state, 28 | 38 | 39).then_some(0)
}

pub(super) unsafe extern "C" fn post_adjust_fov(
    ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    let _perf = perf::scope("hook.adjust_fov.post");
    let mult = f32::from_bits(HOOK_FOV_MULT_BITS.load(Ordering::Relaxed));
    let aiming = IS_PLAYER_AIMING.load(Ordering::Relaxed);
    let always_same = HOOK_CAMERA_ALWAYS_SAME.load(Ordering::Relaxed);
    let offset = if aiming && !always_same {
        f32::from_bits(HOOK_AIM_FOV_OFFSET_BITS.load(Ordering::Relaxed))
    } else {
        f32::from_bits(HOOK_FOV_OFFSET_BITS.load(Ordering::Relaxed))
    };
    if ((mult - DEFAULT_FOV_MULTIPLIER).abs() <= 0.001
        && (offset - DEFAULT_FOV_OFFSET).abs() <= 0.01)
        || ret_val.is_null()
    {
        return;
    }
    let raw_bits = (unsafe { *ret_val } as usize) as u32;
    let orig = f32::from_bits(raw_bits);
    if !orig.is_finite() || orig <= 1.0 {
        return;
    }
    let adjusted = (orig * mult + offset).clamp(15.0, 140.0);
    unsafe {
        *ret_val = ptr::without_provenance_mut(adjusted.to_bits() as usize);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noclip_camera_replaces_fall_and_jump_states_with_normal() {
        assert_eq!(noclip_camera_state(28), Some(0));
        assert_eq!(noclip_camera_state(38), Some(0));
        assert_eq!(noclip_camera_state(39), Some(0));
        assert_eq!(noclip_camera_state(7), None);
    }

    #[test]
    fn noclip_adsorber_only_overrides_the_flying_players_normal_ground_check() {
        let player_adsorber = 0x1000;
        let other_adsorber = 0x2000;
        let probe = |adsorber, is_warp, native_ground| {
            let mut args = [
                ptr::null_mut(),
                ptr::without_provenance_mut(adsorber),
                ptr::without_provenance_mut(usize::from(is_warp)),
            ];
            let mut result = ptr::without_provenance_mut(usize::from(native_ground));
            let action = unsafe {
                let action =
                    pre_noclip_adsorber_check_ground(3, args.as_mut_ptr(), ptr::null_mut(), 0);
                post_noclip_adsorber_check_ground(&mut result, ptr::null_mut(), 0);
                action
            };
            (action, !result.is_null())
        };

        let previous = NOCLIP_GROUND_ADSORBER.swap(player_adsorber, Ordering::Relaxed);
        let flight = probe(player_adsorber, false, false);
        let other = probe(other_adsorber, false, false);
        let warp = probe(player_adsorber, true, false);
        let native_ground = probe(other_adsorber, false, true);
        NOCLIP_GROUND_ADSORBER.store(0, Ordering::Relaxed);
        let after_flight = probe(player_adsorber, false, false);
        NOCLIP_GROUND_ADSORBER.store(previous, Ordering::Relaxed);

        assert_eq!(flight, (HOOK_CALL_ORIGINAL, true));
        assert_eq!(other, (HOOK_CALL_ORIGINAL, false));
        assert_eq!(warp, (HOOK_CALL_ORIGINAL, false));
        assert_eq!(native_ground, (HOOK_CALL_ORIGINAL, true));
        assert_eq!(after_flight, (HOOK_CALL_ORIGINAL, false));
    }
}
