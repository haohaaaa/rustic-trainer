//! Cross-character control swap using RE4R's native playable `CharacterContext` and
//! `CharacterManager.requestControl`.
//!
//! Engine invariants (verified live on RE4R):
//! - Never use `PlayerManager.requestSwitchPlayer()` on dynamically spawned contexts; it assumes
//!   campaign-registered `PlayerInitialSettingDB` entries and crashes on the next frame.
//! - `share.PauseManager::isPausedUpdate(via.GameObject)` crashes with `0xC0000005` (`cmp [r8+0x20], 0`)
//!   when called with a null `GameObject` during dynamic player control handoff (`releaseControl`).
//!   We install a native PreHook (`hooks::pre_guard_pause_manager_null`) that skips the call when
//!   `obj == null`, making two-stage restore (`releaseControl` -> wait 300ms for `getControlTarget(0)`
//!   to return to base player -> `requestSuspend` + `requestDestroyHead/Body` + `release*`) 100% safe!
//! - Use a terrain raycast to find a supported spot by the base player before taking control.
//!   Dynamic actors start at the origin until the Trainer moves them into the player's area.

use std::collections::HashSet;
use std::ffi::CStr;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use crate::abi::{Api, Method, Object, RetainedObject, Vec3};

use super::costume::{COSTUME_MANAGER, CostumeCatalogMethods};
use super::{
    AimRaycast, CHARACTER_CONTEXT, CHARACTER_MANAGER, Game, SYSTEM_ARRAY, VIA_CHARACTER_CONTROLLER,
    VIA_TRANSFORM,
};

const CONTEXT_ID: &CStr = c"chainsaw.ContextID";
const COORDINATOR: &CStr = c"chainsaw.CharacterInstanceCoordinator";
const LINK_COORDINATOR: &CStr = c"chainsaw.CharacterLinkCoordinator";
const CATALOG: &CStr =
    c"share.DictionaryCatalog`2<chainsaw.CharacterKindID,share.PrefabController>";
const KIND_ARRAY: &CStr = c"chainsaw.CharacterKindID[]";
const PREFAB_ARRAY: &CStr = c"share.PrefabController[]";
const DYNAMIC_PURPOSE: u32 = 2;
const CONTROL_INDEX_PLAYER_1: i32 = 0;
const CONTROL_PRIORITY_OVERRIDE: i32 = -1;
const ASHLEY_PARTNER_KIND: i32 = 200_030;
const CONTROL_MODE_INPUT: i32 = 1;
const CONTROL_MODE_THINK: i32 = 2;
const LOAD_TIMEOUT: Duration = Duration::from_secs(8);
const LINK_TIMEOUT: Duration = Duration::from_secs(5);
const CONTROL_SETTLE: Duration = Duration::from_millis(250);
const RELEASE_GRACE: Duration = Duration::from_millis(300);
const RELEASE_TIMEOUT: Duration = Duration::from_secs(4);
const REMOVE_TIMEOUT: Duration = Duration::from_secs(5);
const CATALOG_REFRESH: Duration = Duration::from_secs(2);

/// Native playable `CharacterKindID`s (subclasses of `PlayerHeadUpdater` / `PlayerBodyUpdater`).
/// Filtered dynamically at runtime against the active campaign's `HeadCatalog`, `BodyCatalog`,
/// and `CostumeManager.Catalog`.
const PLAYABLE_CHARACTER_KINDS: &[(u32, &str, Option<u32>)] = &[
    (100_000, "Leon", None),
    (110_000, "Ashley (Playable)", Some(3_840_938_514)),
    (380_000, "Ada (Playable)", Some(2_384_654_012)),
    (600_000, "Leon (Mercs)", None),
    (600_001, "Luis (Mercs)", None),
    (600_002, "Krauser (Mercs)", None),
    (600_003, "HUNK (Mercs)", None),
    (600_004, "Ada (Mercs)", None),
    (600_005, "Wesker (Mercs)", None),
];

/// DLC / alternate-mode playable characters whose head/body prefabs exist in installed PAKs
/// (when their costumes are present in `CostumeManager.Catalog`) and can be dynamically
/// registered into `CharacterInstanceCoordinator`'s `HeadCatalog`/`BodyCatalog` in Main Story.
const DYNAMIC_PREFAB_PATHS: &[(u32, &CStr, &CStr)] = &[(
    380_000,
    c"_Mercenaries/AppSystem/Character/ch3a8z0/ch3a8z0_head.pfb",
    c"_Mercenaries/AppSystem/Character/ch3a8z0/ch3a8z0_body.pfb",
)];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PlayableCharacterOption {
    pub kind_id: u32,
    pub label: &'static str,
    pub default_costume: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlayerControlAction {
    SwitchTo(u32),
    TakeOverPartner,
    Restore,
    WarpToBase,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PartnerControlStatus {
    Available,
    TakingControl,
    Active,
    Returning,
    Failed(&'static str),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PlayerControlStatus {
    #[default]
    Unavailable,
    Original,
    Loading(u32),
    Linking(u32),
    Active(u32),
    Releasing,
    Removing,
    Failed(&'static str),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PlayerControlView {
    pub base_kind: Option<u32>,
    pub active_kind: Option<u32>,
    pub status: PlayerControlStatus,
    pub options: Arc<[PlayableCharacterOption]>,
    pub partner: Option<PartnerControlStatus>,
}

impl PlayerControlView {
    pub(crate) fn partner_engaged(&self) -> bool {
        matches!(
            self.partner,
            Some(
                PartnerControlStatus::TakingControl
                    | PartnerControlStatus::Active
                    | PartnerControlStatus::Returning
            )
        )
    }
}

pub(crate) fn playable_kind_label(kind: u32) -> &'static str {
    PLAYABLE_CHARACTER_KINDS
        .iter()
        .find_map(|&(id, label, _)| (id == kind).then_some(label))
        .unwrap_or("Unknown")
}

pub(super) struct PlayerControlMethods {
    instance: Method,
    link: Method,
    costume: Method,
    head_catalog: Method,
    body_catalog: Method,
    keys: Method,
    prefabs: Method,
    length: Method,
    kind_at: Method,
    prefab_at: Method,
    prefab_ready: Method,
    has_costume: Method,
    load_head: Method,
    load_body: Method,
    load_costume: Method,
    release_head: Method,
    release_body: Method,
    release_costume: Method,
    allocate_id: Method,
    id_in_use: Method,
    find: Method,
    create_head: Method,
    create_body: Method,
    spawn: Method,
    suspend: Method,
    destroy_head: Method,
    destroy_body: Method,
    request_control: Method,
    release_control: Method,
    get_control_target: Method,
    context_id: Method,
    context_kind: Method,
    context_setupped: Method,
    context_body: Method,
    context_body_updater: Option<Method>,
    context_head_updater: Method,
    transform_get_joint_by_name: Option<Method>,
    joint_set_local_pos: Option<Method>,
    joint_set_local_rot: Option<Method>,
    get_stage_id: Option<Method>,
    set_stage_id: Option<Method>,
    get_space_id: Option<Method>,
    set_space_id: Option<Method>,
    cc_set_position: Option<Method>,
    get_main_camera_controller: Option<Method>,
    head_set_camera_controller: Option<Method>,
    partner_control: Option<PartnerControlMethods>,
    catalog_register: Option<Method>,
    prefab_set_path: Option<Method>,
    pc_ctor_prefab: Option<Method>,
    costume_catalog: Option<CostumeCatalogMethods>,
}

struct PartnerControlMethods {
    mode: Method,
    camera_target: Method,
}

impl PlayerControlMethods {
    pub(super) fn resolve(api: Api) -> Option<Self> {
        let m = |ty, name, ret, count| api.method(ty, name, ret, count).ok();
        let mgr = |name, ret, count| m(CHARACTER_MANAGER, name, ret, count);
        let void = c"System.Void";
        let int = c"System.Int32";
        let boolean = c"System.Boolean";
        let prefab = c"share.PrefabController";
        let context_id = m(CHARACTER_CONTEXT, c"get_ID", CONTEXT_ID, 0)
            .or_else(|| m(c"chainsaw.Context", c"get_ID", CONTEXT_ID, 0))?;
        if let Ok(is_paused) = api.method(
            c"share.PauseManager",
            c"isPausedUpdate(via.GameObject)",
            boolean,
            1,
        ) {
            let _ = api.add_hook(
                is_paused,
                Some(super::hooks::pre_guard_pause_manager_null),
                None,
                false,
            );
        }
        if let Ok(pbu_late) = api.method(c"chainsaw.PlayerBodyUpdater", c"lateUpdate", void, 0) {
            let _ = api.add_hook(
                pbu_late,
                Some(super::hooks::pre_player_body_late_update),
                Some(super::hooks::post_player_body_late_update),
                false,
            );
        }
        Some(Self {
            instance: mgr(c"get_InstanceCoordinator", COORDINATOR, 0)?,
            link: mgr(c"get_LinkCoordinator", LINK_COORDINATOR, 0)?,
            costume: mgr(c"get_CostumeManager", COSTUME_MANAGER, 0)?,
            head_catalog: m(COORDINATOR, c"get_HeadCatalog", CATALOG, 0)?,
            body_catalog: m(COORDINATOR, c"get_BodyCatalog", CATALOG, 0)?,
            keys: m(CATALOG, c"getKeys", KIND_ARRAY, 0)?,
            prefabs: m(CATALOG, c"getValues", PREFAB_ARRAY, 0)?,
            length: m(SYSTEM_ARRAY, c"get_Length", int, 0)?,
            kind_at: m(
                KIND_ARRAY,
                c"Get(System.Int32)",
                c"chainsaw.CharacterKindID",
                1,
            )?,
            prefab_at: m(PREFAB_ARRAY, c"Get(System.Int32)", prefab, 1)?,
            prefab_ready: m(prefab, c"get_Ready", boolean, 0)?,
            has_costume: m(COSTUME_MANAGER, c"isExistAsset", boolean, 2)?,
            load_head: mgr(c"addRefHead", void, 1)?,
            load_body: mgr(c"addRefBody", void, 1)?,
            load_costume: m(COSTUME_MANAGER, c"addRef", void, 2)?,
            release_head: mgr(c"releaseHead", void, 1)?,
            release_body: mgr(c"releaseBody", void, 1)?,
            release_costume: m(COSTUME_MANAGER, c"release", void, 2)?,
            allocate_id: mgr(c"generateDynamicContextID", CONTEXT_ID, 0)?,
            id_in_use: m(LINK_COORDINATOR, c"isUsingContextID", boolean, 1)?,
            find: mgr(c"getContextRef(chainsaw.ContextID)", CHARACTER_CONTEXT, 1)?,
            create_head: mgr(c"requestCreateHead", int, 3)?,
            create_body: mgr(c"requestCreateBody", int, 4)?,
            spawn: mgr(
                c"requestSpawn(chainsaw.ContextID, chainsaw.ContextID, chainsaw.CharacterKindID, chainsaw.CharacterUsePurposeFlag, System.UInt32)",
                void,
                5,
            )?,
            suspend: mgr(c"requestSuspend", void, 1)?,
            destroy_head: mgr(c"requestDestroyHead", void, 1)?,
            destroy_body: mgr(c"requestDestroyBody", void, 1)?,
            request_control: mgr(c"requestControl", void, 3)?,
            release_control: mgr(c"releaseControl", void, 1)?,
            get_control_target: mgr(c"getControlTarget", CHARACTER_CONTEXT, 1)?,
            context_id,
            context_kind: m(CHARACTER_CONTEXT, c"get_KindID", c"chainsaw.CharacterKindID", 0)?,
            context_setupped: m(CHARACTER_CONTEXT, c"get_Setupped", boolean, 0)?,
            context_body: m(CHARACTER_CONTEXT, c"get_BodyGameObject", c"via.GameObject", 0)?,
            context_body_updater: m(
                CHARACTER_CONTEXT,
                c"get_BodyUpdater",
                c"chainsaw.CharacterBodyUpdater",
                0,
            ),
            context_head_updater: m(
                CHARACTER_CONTEXT,
                c"get_HeadUpdater",
                c"chainsaw.CharacterHeadUpdater",
                0,
            )?,
            transform_get_joint_by_name: m(
                VIA_TRANSFORM,
                c"getJointByName",
                super::VIA_JOINT,
                1,
            ),
            joint_set_local_pos: m(super::VIA_JOINT, c"set_LocalPosition(via.vec3)", void, 1),
            joint_set_local_rot: m(
                super::VIA_JOINT,
                c"set_LocalRotation(via.Quaternion)",
                void,
                1,
            ),
            get_stage_id: m(CHARACTER_CONTEXT, c"get_CurrentStageID", c"chainsaw.StageID", 0),
            set_stage_id: m(CHARACTER_CONTEXT, c"setCurrentStageID", void, 1),
            get_space_id: m(CHARACTER_CONTEXT, c"get_CurrentSpaceID", c"chainsaw.StageID", 0),
            set_space_id: m(CHARACTER_CONTEXT, c"setCurrentSpaceID", void, 1),
            cc_set_position: m(VIA_CHARACTER_CONTROLLER, c"set_Position", void, 1),
            get_main_camera_controller: m(
                c"chainsaw.CameraSystem",
                c"get_MainCameraController",
                c"chainsaw.MainCameraController",
                0,
            ),
            head_set_camera_controller: m(
                c"chainsaw.CharacterHeadUpdater",
                c"setCameraController",
                void,
                1,
            ),
            partner_control: (|| {
                let mode = m(
                    c"chainsaw.CharacterHeadUpdater",
                    c"get_ControlMode",
                    c"chainsaw.character.ControlMode",
                    0,
                )?;
                let camera_target = m(
                    c"chainsaw.MainCameraController",
                    c"get_CameraTargetContext",
                    CHARACTER_CONTEXT,
                    0,
                )?;
                let watch_player = m(c"chainsaw.PartnerHeadUpdater", c"watchPlayer", void, 0)?;
                api.add_hook(
                    watch_player,
                    Some(super::hooks::pre_partner_watch_player),
                    None,
                    false,
                )?;
                Some(PartnerControlMethods { mode, camera_target })
            })(),
            catalog_register: m(CATALOG, c"register", void, 2),
            prefab_set_path: m(c"via.Prefab", c"set_Path", void, 1),
            pc_ctor_prefab: m(prefab, c".ctor(via.Prefab)", void, 1),
            costume_catalog: CostumeCatalogMethods::resolve(api),
        })
    }

    pub(super) fn get_control_target(&self, api: Api, manager: Object) -> Option<Object> {
        api.object_with_i32(self.get_control_target, manager, CONTROL_INDEX_PLAYER_1)
    }

    fn prefab(&self, api: Api, coordinator: Object, catalog: Method, kind: u32) -> Option<Object> {
        let catalog = api.object(catalog, coordinator)?;
        let keys = api.object(self.keys, catalog)?;
        let count = api.integer(self.length, keys)?.clamp(0, 1024);
        let index =
            (0..count).find(|&i| api.integer_at(self.kind_at, keys, i) == Some(kind as i32))?;
        let prefabs = api.object(self.prefabs, catalog)?;
        if api.integer(self.length, prefabs) != Some(count) {
            return None;
        }
        api.object_with_i32(self.prefab_at, prefabs, index)
    }

    fn read_options(
        &self,
        api: Api,
        instance: Object,
        costume_mgr: Object,
        base_kind: u32,
    ) -> Vec<PlayableCharacterOption> {
        let read_keys = |catalog| {
            let catalog = api.object(catalog, instance)?;
            let keys = api.object(self.keys, catalog)?;
            let count = api.integer(self.length, keys)?.clamp(0, 1024);
            Some(
                (0..count)
                    .filter_map(|i| {
                        api.integer_at(self.kind_at, keys, i)
                            .map(|kind| kind as u32)
                    })
                    .collect::<HashSet<_>>(),
            )
        };
        let Some(heads) = read_keys(self.head_catalog) else {
            return Vec::new();
        };
        let Some(bodies) = read_keys(self.body_catalog) else {
            return Vec::new();
        };
        let catalog = self
            .costume_catalog
            .as_ref()
            .and_then(|c| c.catalog(api, costume_mgr));

        let can_register_dynamic = self.catalog_register.is_some()
            && self.prefab_set_path.is_some()
            && self.pc_ctor_prefab.is_some();

        let mut options = Vec::new();
        for &(kind_id, label, preferred_costume) in PLAYABLE_CHARACTER_KINDS {
            let in_catalog = heads.contains(&kind_id) && bodies.contains(&kind_id);
            let can_dynamic =
                can_register_dynamic && DYNAMIC_PREFAB_PATHS.iter().any(|&(k, _, _)| k == kind_id);
            if kind_id == base_kind || (!in_catalog && !can_dynamic) {
                continue;
            }
            let costume = preferred_costume
                .filter(|&cid| {
                    api.boolean_with_two_u32(self.has_costume, costume_mgr, kind_id, cid)
                        == Some(true)
                })
                .or_else(|| {
                    let cc = self.costume_catalog.as_ref()?;
                    let data = cc.data(api, catalog?, kind_id)?;
                    cc.keys(api, data, 32)?.find_map(|(_, cid)| {
                        (api.boolean_with_two_u32(self.has_costume, costume_mgr, kind_id, cid)
                            == Some(true))
                        .then_some(cid)
                    })
                });
            if let Some(default_costume) = costume {
                options.push(PlayableCharacterOption {
                    kind_id,
                    label,
                    default_costume,
                });
            }
        }
        options
    }

    fn ensure_dynamic_prefabs(&self, api: Api, instance: Object, kind: u32) -> bool {
        if self
            .prefab(api, instance, self.head_catalog, kind)
            .is_some()
            && self
                .prefab(api, instance, self.body_catalog, kind)
                .is_some()
        {
            return true;
        }
        let Some(&(_, head_path, body_path)) =
            DYNAMIC_PREFAB_PATHS.iter().find(|&&(k, _, _)| k == kind)
        else {
            return false;
        };
        let (Some(register), Some(set_path), Some(pc_ctor)) = (
            self.catalog_register,
            self.prefab_set_path,
            self.pc_ctor_prefab,
        ) else {
            return false;
        };
        let make_pc = |path: &CStr| -> Option<Object> {
            let pfb = api.create_instance(c"via.Prefab")?;
            let path_str = api.create_managed_string(path)?;
            api.call_object(set_path, pfb, path_str)?;
            let pc = api.create_instance(c"share.PrefabController")?;
            api.call_object(pc_ctor, pc, pfb)?;
            Some(pc)
        };
        if self
            .prefab(api, instance, self.head_catalog, kind)
            .is_none()
        {
            let Some(head_cat) = api.object(self.head_catalog, instance) else {
                return false;
            };
            let Some(pc) = make_pc(head_path) else {
                return false;
            };
            if api.call_u32_object(register, head_cat, kind, pc).is_none() {
                return false;
            }
        }
        if self
            .prefab(api, instance, self.body_catalog, kind)
            .is_none()
        {
            let Some(body_cat) = api.object(self.body_catalog, instance) else {
                return false;
            };
            let Some(pc) = make_pc(body_path) else {
                return false;
            };
            if api.call_u32_object(register, body_cat, kind, pc).is_none() {
                return false;
            }
        }
        true
    }

    fn main_camera(&self, api: Api) -> Option<Object> {
        api.object(
            self.get_main_camera_controller?,
            api.singleton(c"chainsaw.CameraSystem")?,
        )
    }

    fn rebind_camera_to_base(&self, api: Api, base_player: Object) {
        let (Some(mcc), Some(set_cam)) = (self.main_camera(api), self.head_set_camera_controller)
        else {
            return;
        };
        let Some(base_head) = api.object(self.context_head_updater, base_player) else {
            return;
        };
        // CharacterLinkCoordinator::setControlIndex iterates [0]=base_player then [1]=spawned_actor.
        // On Restore, [0] binds MainCameraController to base_player, then [1] calls
        // setCameraController(null) which wipes MainCameraController's target back to null.
        // Calling setCameraController(mcc) on base_player afterward restores full camera follow.
        let _ = api.call_object(set_cam, base_head, mcc);
    }

    fn landing_at_original(
        &self,
        api: Api,
        game: &Game,
        src: Object,
    ) -> Result<ControlLanding, &'static str> {
        let position = game
            .character_position(api, src)
            .ok_or("Original player position unavailable")?;
        let target = raised_ground(position, |origin| {
            game.cast_ray_world(api, origin, [0.0, -1.0, 0.0], 0.9)
        })
        .ok_or("No safe ground below the original player")?;
        let area = self
            .area(api, src)
            .ok_or("Original player area unavailable")?;
        Ok(ControlLanding { target, area })
    }

    fn area(&self, api: Api, context: Object) -> Option<(i32, i32)> {
        Some((
            api.integer(self.get_stage_id?, context)?,
            api.integer(self.get_space_id?, context)?,
        ))
    }

    fn place_actor(
        &self,
        api: Api,
        game: &Game,
        dst: Object,
        landing: ControlLanding,
    ) -> Result<(), &'static str> {
        let placement = (|| {
            let body = api.object(self.context_body, dst)?;
            let get_component = game.convenience.go_get_component?;
            let transform =
                api.object_with_object(get_component, body, api.runtime_type(VIA_TRANSFORM)?)?;
            let controller = api.object_with_object(
                get_component,
                body,
                api.runtime_type(VIA_CHARACTER_CONTROLLER)?,
            )?;
            api.set_vec3(
                game.convenience.transform_set_position?,
                transform,
                landing.target,
            )?;
            if let Some(set_position) = self.cc_set_position {
                api.set_vec3(set_position, controller, landing.target)?;
            }
            api.call_void(game.convenience.controller_warp?, controller)?;
            api.set_integer(self.set_stage_id?, dst, landing.area.0)?;
            api.set_integer(self.set_space_id?, dst, landing.area.1)?;
            Some(())
        })();
        placement.ok_or("Could not place the spawned character")
    }
}

#[derive(Clone, Copy)]
struct ControlLanding {
    target: Vec3,
    area: (i32, i32),
}

impl ControlLanding {
    fn still_near(self, position: Vec3) -> bool {
        (position.x - self.target.x).hypot(position.z - self.target.z) <= 3.0
            && (position.y - self.target.y).abs() <= 0.75
    }
}

fn raised_ground(position: Vec3, cast_down: impl FnOnce([f32; 3]) -> AimRaycast) -> Option<Vec3> {
    if ![position.x, position.y, position.z]
        .into_iter()
        .all(f32::is_finite)
    {
        return None;
    }
    let AimRaycast::Hit([_, ground_y, _]) = cast_down([position.x, position.y + 0.5, position.z])
    else {
        return None;
    };
    ((ground_y - position.y).abs() <= 0.25).then_some(Vec3::new(
        position.x,
        ground_y + 0.2,
        position.z,
    ))
}

enum ControlPhase {
    Loading {
        deadline: Instant,
    },
    Linking {
        ready_since: Option<Instant>,
        deadline: Instant,
    },
    TakingControl {
        landing: ControlLanding,
        check_at: Instant,
        deadline: Instant,
        corrected: bool,
    },
    Active,
    ReleasingControl {
        control_released_at: Option<Instant>,
        deadline: Instant,
    },
    Removing {
        deadline: Instant,
    },
}

struct OwnedControl {
    kind: u32,
    costume: u32,
    base_player_addr: usize,
    instance_addr: usize,
    id: Option<RetainedObject>,
    head: Option<i32>,
    body: Option<i32>,
    head_ref: bool,
    body_ref: bool,
    costume_ref: bool,
    control_requested: bool,
    phase: ControlPhase,
}

impl OwnedControl {
    fn context_id(&self) -> Option<Object> {
        self.id.as_ref().map(RetainedObject::get)
    }

    fn release_refs_only(
        &mut self,
        api: Api,
        methods: &PlayerControlMethods,
        manager: Object,
        costume: Object,
    ) {
        let kind = self.kind as i32;
        if std::mem::take(&mut self.head_ref) {
            let _ = api.set_integer(methods.release_head, manager, kind);
        }
        if std::mem::take(&mut self.body_ref) {
            let _ = api.set_integer(methods.release_body, manager, kind);
        }
        if std::mem::take(&mut self.costume_ref) {
            let _ = api.call_i32_i32(methods.release_costume, costume, kind, self.costume as i32);
        }
    }

    fn begin_release_control(
        &mut self,
        api: Api,
        methods: &PlayerControlMethods,
        manager: Object,
        now: Instant,
    ) {
        if std::mem::take(&mut self.control_requested)
            && let Some(id) = self.context_id()
        {
            let _ = api.call_object(methods.release_control, manager, id);
            self.phase = ControlPhase::ReleasingControl {
                control_released_at: None,
                deadline: now + RELEASE_TIMEOUT,
            };
        } else {
            self.begin_remove(api, methods, manager, now);
        }
    }

    fn begin_remove(
        &mut self,
        api: Api,
        methods: &PlayerControlMethods,
        manager: Object,
        now: Instant,
    ) {
        if let Some(id) = self.context_id() {
            let _ = api.call_object(methods.suspend, manager, id);
        }
        if let Some(head) = self.head.take() {
            let _ = api.set_integer(methods.destroy_head, manager, head);
        }
        if let Some(body) = self.body.take() {
            let _ = api.set_integer(methods.destroy_body, manager, body);
        }
        if let Some(costume) = api.object(methods.costume, manager) {
            self.release_refs_only(api, methods, manager, costume);
        }
        self.phase = ControlPhase::Removing {
            deadline: now + REMOVE_TIMEOUT,
        };
    }

    fn status(&self) -> PlayerControlStatus {
        match self.phase {
            ControlPhase::Loading { .. } => PlayerControlStatus::Loading(self.kind),
            ControlPhase::Linking { .. } | ControlPhase::TakingControl { .. } => {
                PlayerControlStatus::Linking(self.kind)
            }
            ControlPhase::Active => PlayerControlStatus::Active(self.kind),
            ControlPhase::ReleasingControl { .. } => PlayerControlStatus::Releasing,
            ControlPhase::Removing { .. } => PlayerControlStatus::Removing,
        }
    }
}

enum PartnerControlPhase {
    TakingControl { deadline: Instant },
    Active,
    Returning { retry_at: Instant },
}

struct ExistingPartnerControl {
    id: RetainedObject,
    head: RetainedObject,
    actor_addr: usize,
    base_addr: usize,
    area: (i32, i32),
    phase: PartnerControlPhase,
}

impl Drop for ExistingPartnerControl {
    fn drop(&mut self) {
        super::hooks::CONTROLLED_PARTNER_HEAD.store(0, Ordering::Release);
    }
}

#[derive(Default)]
pub(crate) struct PlayerControlState {
    owned: Option<OwnedControl>,
    partner: Option<ExistingPartnerControl>,
    partner_error: Option<&'static str>,
    options: Arc<[PlayableCharacterOption]>,
    catalog_read: Option<(usize, Instant)>,
    failure: Option<&'static str>,
    view: PlayerControlView,
}

impl PlayerControlState {
    pub(crate) fn view(&self) -> PlayerControlView {
        self.view.clone()
    }

    pub(super) fn has_partner_control(&self) -> bool {
        self.partner.is_some()
    }

    pub(crate) fn clear_spawned(&mut self) {
        self.owned = None;
        self.options = Arc::from([]);
        self.catalog_read = None;
        self.failure = None;
        if self.partner.is_none() {
            self.partner_error = None;
            self.view.partner = None;
        }
        self.view = PlayerControlView {
            partner: self.view.partner,
            ..PlayerControlView::default()
        };
    }
}

impl Game {
    fn ashley_for_control(
        &self,
        api: Api,
        methods: &PlayerControlMethods,
        manager: Object,
        area: (i32, i32),
    ) -> Option<(Object, Object)> {
        let list = api.object_field(self.convenience.partner_list_field?, manager)?;
        let count = api.integer(self.convenience.partner_list_count?, list)?;
        let item = self.convenience.partner_list_item?;
        let mode = methods.partner_control.as_ref()?.mode;
        (0..count.clamp(0, 8)).find_map(|index| {
            let actor = api.object_with_i32(item, list, index)?;
            if api.integer(methods.context_kind, actor) != Some(ASHLEY_PARTNER_KIND)
                || api.boolean(self.context_ready, actor) != Some(true)
                || api.boolean(self.context_eliminated, actor) != Some(false)
                || methods.area(api, actor) != Some(area)
            {
                return None;
            }
            api.object(methods.context_body, actor)?;
            let head = api.object(methods.context_head_updater, actor)?;
            (api.integer(mode, head) == Some(CONTROL_MODE_THINK)).then_some((actor, head))
        })
    }

    fn update_existing_partner_control(
        &self,
        api: Api,
        methods: &PlayerControlMethods,
        manager: Object,
        base: Option<Object>,
        state: &mut PlayerControlState,
        action: Option<PlayerControlAction>,
    ) -> Option<PartnerControlStatus> {
        let sdk = methods.partner_control.as_ref()?;
        let control = methods.get_control_target(api, manager).map(Object::addr);
        let camera = || {
            methods
                .main_camera(api)
                .and_then(|cam| api.object(sdk.camera_target, cam))
                .map(Object::addr)
        };
        if let Some(session) = state.partner.as_mut() {
            let now = Instant::now();
            let actor = api
                .object_with_object(methods.find, manager, session.id.get())
                .filter(|actor| actor.addr() == session.actor_addr);
            let head = actor.and_then(|actor| api.object(methods.context_head_updater, actor));
            let mode = head.and_then(|head| api.integer(sdk.mode, head));
            let partner_controls = control == Some(session.actor_addr);
            let original = base.filter(|base| base.addr() == session.base_addr);
            let restore = action == Some(PlayerControlAction::Restore);

            if !partner_controls
                && (actor.is_none() || mode == Some(CONTROL_MODE_THINK))
                && matches!(session.phase, PartnerControlPhase::Returning { .. })
            {
                if let Some(base) = original
                    && control == Some(session.base_addr)
                    && camera() != Some(session.base_addr)
                {
                    methods.rebind_camera_to_base(api, base);
                }
                api.log(c"Existing partner control: released.");
                state.partner = None;
                return state.partner_error.map(PartnerControlStatus::Failed);
            }

            let same_actor = actor.is_some_and(|actor| {
                api.boolean(self.context_ready, actor) == Some(true)
                    && api.boolean(self.context_eliminated, actor) == Some(false)
                    && methods.area(api, actor) == Some(session.area)
            }) && head.map(Object::addr) == Some(session.head.get().addr());
            let same_area = original.and_then(|base| methods.area(api, base)) == Some(session.area);

            let should_release = match session.phase {
                PartnerControlPhase::Returning { retry_at } => restore && now >= retry_at,
                _ if restore || !same_actor || !same_area => true,
                PartnerControlPhase::TakingControl { deadline } => {
                    if partner_controls
                        && mode == Some(CONTROL_MODE_INPUT)
                        && camera() == Some(session.actor_addr)
                    {
                        api.log(c"Existing partner control: Ashley owns input and camera.");
                        session.phase = PartnerControlPhase::Active;
                    } else if now >= deadline {
                        state.partner_error = Some("Could not verify Ashley's input and camera");
                        return Some(Self::release_existing_partner(
                            api, methods, manager, session,
                        ));
                    }
                    false
                }
                PartnerControlPhase::Active => !partner_controls,
            };
            if should_release {
                return Some(Self::release_existing_partner(
                    api, methods, manager, session,
                ));
            }
            return Some(match session.phase {
                PartnerControlPhase::TakingControl { .. } => PartnerControlStatus::TakingControl,
                PartnerControlPhase::Active => PartnerControlStatus::Active,
                PartnerControlPhase::Returning { .. } => PartnerControlStatus::Returning,
            });
        }

        let base = base?;
        if state.owned.is_some()
            || control != Some(base.addr())
            || methods.head_set_camera_controller.is_none()
        {
            return None;
        }
        let area = methods.area(api, base)?;
        let (actor, head) = self.ashley_for_control(api, methods, manager, area)?;
        if action != Some(PlayerControlAction::TakeOverPartner) {
            return Some(state.partner_error.map_or(
                PartnerControlStatus::Available,
                PartnerControlStatus::Failed,
            ));
        }
        let start = || {
            if self.gui_input_level(api) != Some(0)
                || self.is_pause_menu_open(api)
                || camera() != Some(base.addr())
            {
                return Err("Resume gameplay before taking control of Ashley");
            }
            let id = api
                .object(methods.context_id, actor)
                .filter(|&id| {
                    api.object_with_object(methods.find, manager, id)
                        .is_some_and(|resolved| resolved.addr() == actor.addr())
                })
                .and_then(|id| api.retain(id))
                .ok_or("Could not resolve Ashley's current context")?;
            let head = api
                .retain(head)
                .ok_or("Could not retain Ashley's head updater")?;
            let session = ExistingPartnerControl {
                id,
                head,
                actor_addr: actor.addr(),
                base_addr: base.addr(),
                area,
                phase: PartnerControlPhase::TakingControl {
                    deadline: Instant::now() + RELEASE_TIMEOUT,
                },
            };
            super::hooks::CONTROLLED_PARTNER_HEAD
                .store(session.head.get().addr(), Ordering::Release);
            api.call_object_i32_i32(
                methods.request_control,
                manager,
                session.id.get(),
                CONTROL_INDEX_PLAYER_1,
                CONTROL_PRIORITY_OVERRIDE,
            )
            .ok_or("Could not request Ashley's control slot")?;
            Ok(session)
        };
        match start() {
            Ok(session) => {
                state.partner_error = None;
                state.partner = Some(session);
                Some(PartnerControlStatus::TakingControl)
            }
            Err(error) => {
                state.partner_error = Some(error);
                Some(PartnerControlStatus::Failed(error))
            }
        }
    }

    fn release_existing_partner(
        api: Api,
        methods: &PlayerControlMethods,
        manager: Object,
        session: &mut ExistingPartnerControl,
    ) -> PartnerControlStatus {
        let _ = api.call_object(methods.release_control, manager, session.id.get());
        session.phase = PartnerControlPhase::Returning {
            retry_at: Instant::now() + RELEASE_TIMEOUT,
        };
        PartnerControlStatus::Returning
    }

    pub(super) fn update_player_control(
        &self,
        api: Api,
        state: &mut PlayerControlState,
        base_player: Option<Object>,
        action: Option<PlayerControlAction>,
    ) {
        let Some(methods) = self.player_control.as_ref() else {
            return;
        };
        let Some(manager) = api.singleton(CHARACTER_MANAGER) else {
            state.clear_spawned();
            super::hooks::sync_skeleton_hook_target(
                api, None, None, None, None, None, None, None, None,
            );
            return;
        };
        state.view.partner =
            self.update_existing_partner_control(api, methods, manager, base_player, state, action);
        let Some(base_player) = base_player else {
            state.clear_spawned();
            super::hooks::sync_skeleton_hook_target(
                api, None, None, None, None, None, None, None, None,
            );
            return;
        };
        let Some(instance) = api.object(methods.instance, manager) else {
            return;
        };
        let Some(link) = api.object(methods.link, manager) else {
            return;
        };
        let Some(costume_mgr) = api.object(methods.costume, manager) else {
            return;
        };

        let base_kind = api
            .integer(methods.context_kind, base_player)
            .map(|k| k as u32);
        let active_target = methods
            .get_control_target(api, manager)
            .unwrap_or(base_player);
        let active_kind = api
            .integer(methods.context_kind, active_target)
            .map(|k| k as u32);
        // Keep female skeleton proportion remap hook synced to the currently controlled player.
        let body_updater = methods
            .context_body_updater
            .and_then(|m| api.object(m, active_target));
        let body_go = api.object(methods.context_body, active_target);
        let transform = body_go.and_then(|b| {
            let get_comp = self.convenience.go_get_component?;
            let tr_ty = api.runtime_type(VIA_TRANSFORM)?;
            api.object_with_object(get_comp, b, tr_ty)
        });
        let ik_leg = body_go.and_then(|b| {
            let get_comp = self.convenience.go_get_component?;
            let ik_ty = api.runtime_type(c"via.motion.IkLeg2")?;
            api.object_with_object(get_comp, b, ik_ty)
        });
        super::hooks::sync_skeleton_hook_target(
            api,
            active_kind,
            body_updater,
            body_go,
            transform,
            ik_leg,
            methods.transform_get_joint_by_name,
            methods.joint_set_local_pos,
            methods.joint_set_local_rot,
        );

        let now = Instant::now();
        if state.catalog_read.is_none_or(|(old_addr, last)| {
            old_addr != base_player.addr() || now - last >= CATALOG_REFRESH
        }) {
            if let Some(bk) = base_kind {
                state.options = Arc::from(methods.read_options(api, instance, costume_mgr, bk));
            } else {
                state.options = Arc::from([]);
            }
            state.catalog_read = Some((base_player.addr(), now));
        }

        // Drop stale owned state if campaign/area changed out from under us.
        if let Some(own) = state.owned.as_ref()
            && (own.base_player_addr != base_player.addr() || own.instance_addr != instance.addr())
        {
            state.owned = None;
            state.failure = None;
        }

        // Advance active state machine
        if let Some(mut own) = state.owned.take() {
            let keep = match own.phase {
                ControlPhase::Loading { deadline } => {
                    if now >= deadline {
                        own.release_refs_only(api, methods, manager, costume_mgr);
                        state.failure = Some("Timed out loading character assets");
                        false
                    } else {
                        let head_ready = methods
                            .prefab(api, instance, methods.head_catalog, own.kind)
                            .and_then(|p| api.boolean(methods.prefab_ready, p))
                            == Some(true);
                        let body_ready = methods
                            .prefab(api, instance, methods.body_catalog, own.kind)
                            .and_then(|p| api.boolean(methods.prefab_ready, p))
                            == Some(true);
                        if head_ready && body_ready {
                            let submitted = (|| {
                                let id = api.object(methods.allocate_id, manager)?;
                                if api.boolean_with_object(methods.id_in_use, link, id)?
                                    || api.object_with_object(methods.find, manager, id).is_some()
                                {
                                    return None;
                                }
                                own.id = Some(api.retain(id)?);
                                own.head = Some(api.request_character_part(
                                    methods.create_head,
                                    manager,
                                    id,
                                    own.kind,
                                    DYNAMIC_PURPOSE,
                                    false,
                                )?);
                                own.body = Some(api.request_character_part(
                                    methods.create_body,
                                    manager,
                                    id,
                                    own.kind,
                                    DYNAMIC_PURPOSE,
                                    true,
                                )?);
                                api.request_character_spawn(
                                    methods.spawn,
                                    manager,
                                    id,
                                    own.kind,
                                    DYNAMIC_PURPOSE,
                                    own.costume,
                                )?;
                                Some(())
                            })();
                            if submitted.is_some() {
                                own.phase = ControlPhase::Linking {
                                    ready_since: None,
                                    deadline: now + LINK_TIMEOUT,
                                };
                                true
                            } else {
                                own.begin_remove(api, methods, manager, now);
                                state.failure = Some("Failed to request character spawn");
                                true
                            }
                        } else {
                            true
                        }
                    }
                }
                ControlPhase::Linking {
                    mut ready_since,
                    deadline,
                } => {
                    if matches!(action, Some(PlayerControlAction::Restore)) {
                        own.begin_remove(api, methods, manager, now);
                        state.failure = None;
                        true
                    } else if now >= deadline {
                        own.begin_remove(api, methods, manager, now);
                        state.failure = Some("Timed out linking spawned character");
                        true
                    } else if let Some(id) = own.context_id()
                        && let Some(actor) = api.object_with_object(methods.find, manager, id)
                        && api.boolean(methods.context_setupped, actor) == Some(true)
                        && api.object(methods.context_body, actor).is_some()
                        && api.object(methods.context_head_updater, actor).is_some()
                    {
                        let since = *ready_since.get_or_insert(now);
                        if now.saturating_duration_since(since) < Duration::from_millis(250) {
                            own.phase = ControlPhase::Linking {
                                ready_since: Some(since),
                                deadline,
                            };
                            true
                        } else {
                            let result = methods
                                .landing_at_original(api, self, base_player)
                                .and_then(|landing| {
                                    methods.place_actor(api, self, actor, landing)?;
                                    let actor_id =
                                        api.object(methods.context_id, actor).unwrap_or(id);
                                    api.call_object_i32_i32(
                                        methods.request_control,
                                        manager,
                                        actor_id,
                                        CONTROL_INDEX_PLAYER_1,
                                        CONTROL_PRIORITY_OVERRIDE,
                                    )
                                    .ok_or("requestControl failed")?;
                                    Ok(landing)
                                });
                            match result {
                                Ok(landing) => {
                                    own.control_requested = true;
                                    own.phase = ControlPhase::TakingControl {
                                        landing,
                                        check_at: now + CONTROL_SETTLE,
                                        deadline: now + RELEASE_TIMEOUT,
                                        corrected: false,
                                    };
                                    state.failure = None;
                                }
                                Err(reason) => {
                                    api.log_str(&format!("Character switch canceled: {reason}."));
                                    own.begin_remove(api, methods, manager, now);
                                    state.failure = Some(reason);
                                }
                            }
                            true
                        }
                    } else {
                        true
                    }
                }
                ControlPhase::TakingControl {
                    landing,
                    check_at,
                    deadline,
                    corrected,
                } => {
                    if matches!(action, Some(PlayerControlAction::Restore)) {
                        own.begin_release_control(api, methods, manager, now);
                        state.failure = None;
                    } else if now >= deadline
                        || methods.area(api, base_player) != Some(landing.area)
                    {
                        own.begin_release_control(api, methods, manager, now);
                        state.failure = Some("Could not verify character switch position");
                    } else if now >= check_at
                        && own
                            .context_id()
                            .and_then(|id| api.object_with_object(methods.find, manager, id))
                            .is_some_and(|actor| actor.addr() == active_target.addr())
                    {
                        let area = methods.area(api, active_target);
                        let position = self.character_position(api, active_target);
                        if area == Some(landing.area)
                            && position.is_some_and(|position| landing.still_near(position))
                        {
                            own.phase = ControlPhase::Active;
                        } else if !corrected
                            && methods
                                .place_actor(api, self, active_target, landing)
                                .is_ok()
                        {
                            api.log_str(&format!("Character switch: reapplied landing after game moved actor to {area:?}."));
                            own.phase = ControlPhase::TakingControl {
                                landing,
                                check_at: now + CONTROL_SETTLE,
                                deadline,
                                corrected: true,
                            };
                        } else {
                            api.log(c"Character switch canceled: game moved the actor away from the landing.");
                            own.begin_release_control(api, methods, manager, now);
                            state.failure = Some("Game moved the character away from the landing");
                        }
                    }
                    true
                }
                ControlPhase::Active => {
                    let alive = own
                        .context_id()
                        .and_then(|id| api.object_with_object(methods.find, manager, id));
                    if let Some(actor) = alive {
                        match action {
                            Some(PlayerControlAction::Restore) => {
                                own.begin_release_control(api, methods, manager, now);
                                state.failure = None;
                                true
                            }
                            Some(PlayerControlAction::WarpToBase) => {
                                if let Err(reason) = methods
                                    .landing_at_original(api, self, base_player)
                                    .and_then(|landing| {
                                        methods.place_actor(api, self, actor, landing)
                                    })
                                {
                                    api.log_str(&format!("Character warp skipped: {reason}."));
                                }
                                true
                            }
                            _ => true,
                        }
                    } else {
                        own.begin_release_control(api, methods, manager, now);
                        true
                    }
                }
                ControlPhase::ReleasingControl {
                    mut control_released_at,
                    deadline,
                } => {
                    let still_controlled = own
                        .context_id()
                        .and_then(|id| api.object_with_object(methods.find, manager, id))
                        .is_some_and(|actor| active_target.addr() == actor.addr());

                    if !still_controlled && control_released_at.is_none() {
                        methods.rebind_camera_to_base(api, base_player);
                        control_released_at = Some(now);
                        own.phase = ControlPhase::ReleasingControl {
                            control_released_at,
                            deadline,
                        };
                    }

                    let grace_done = control_released_at
                        .is_some_and(|t| now.saturating_duration_since(t) >= RELEASE_GRACE);
                    if grace_done || now >= deadline {
                        methods.rebind_camera_to_base(api, base_player);
                        own.begin_remove(api, methods, manager, now);
                    }
                    true
                }
                ControlPhase::Removing { deadline } => {
                    let still_present = own
                        .context_id()
                        .and_then(|id| api.object_with_object(methods.find, manager, id))
                        .is_some();
                    still_present && now < deadline
                }
            };
            if keep {
                state.owned = Some(own);
            }
        } else if state.partner.is_none()
            && let Some(PlayerControlAction::SwitchTo(target_kind)) = action
        {
            if let Some(opt) = state
                .options
                .iter()
                .find(|o| o.kind_id == target_kind)
                .cloned()
            {
                if !methods.ensure_dynamic_prefabs(api, instance, opt.kind_id) {
                    state.failure = Some("Failed to register character prefabs");
                } else {
                    let kind_i32 = opt.kind_id as i32;
                    let head_ref = api
                        .set_integer(methods.load_head, manager, kind_i32)
                        .is_some();
                    let body_ref = api
                        .set_integer(methods.load_body, manager, kind_i32)
                        .is_some();
                    let costume_ref = api
                        .call_i32_i32(
                            methods.load_costume,
                            costume_mgr,
                            kind_i32,
                            opt.default_costume as i32,
                        )
                        .is_some();
                    if head_ref && body_ref && costume_ref {
                        state.failure = None;
                        state.owned = Some(OwnedControl {
                            kind: opt.kind_id,
                            costume: opt.default_costume,
                            base_player_addr: base_player.addr(),
                            instance_addr: instance.addr(),
                            id: None,
                            head: None,
                            body: None,
                            head_ref,
                            body_ref,
                            costume_ref,
                            control_requested: false,
                            phase: ControlPhase::Loading {
                                deadline: now + LOAD_TIMEOUT,
                            },
                        });
                    } else {
                        if head_ref {
                            let _ = api.set_integer(methods.release_head, manager, kind_i32);
                        }
                        if body_ref {
                            let _ = api.set_integer(methods.release_body, manager, kind_i32);
                        }
                        if costume_ref {
                            let _ = api.call_i32_i32(
                                methods.release_costume,
                                costume_mgr,
                                kind_i32,
                                opt.default_costume as i32,
                            );
                        }
                        state.failure = Some("Failed to addRef character assets");
                    }
                }
            } else {
                state.failure = Some("Character not available in this chapter");
            }
        }

        let status = if let Some(own) = state.owned.as_ref() {
            own.status()
        } else if let Some(err) = state.failure {
            PlayerControlStatus::Failed(err)
        } else {
            PlayerControlStatus::Original
        };

        state.view = PlayerControlView {
            base_kind,
            active_kind,
            status,
            options: Arc::clone(&state.options),
            partner: state.view.partner,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::{AimRaycast, ControlLanding, Vec3, raised_ground};

    #[test]
    fn character_switch_lifts_at_original_xz_and_rejects_void() {
        let position = Vec3::new(3.0, 6.0, 4.0);
        let target = raised_ground(position, |origin| {
            assert_eq!(origin, [3.0, 6.5, 4.0]);
            AimRaycast::Hit([3.0, 6.0, 4.0])
        })
        .unwrap();
        assert_eq!((target.x, target.y, target.z), (3.0, 6.2, 4.0));
        assert!(raised_ground(position, |_| AimRaycast::Miss).is_none());
        assert!(raised_ground(position, |_| AimRaycast::Hit([3.0, 5.6, 4.0])).is_none());
        let landing = ControlLanding {
            target,
            area: (47_200, 47_200),
        };
        assert!(landing.still_near(Vec3::new(3.3, 6.0, 4.0)));
        assert!(!landing.still_near(Vec3::new(3.0, -30.0, 4.0)));
    }
}
