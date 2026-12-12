use std::sync::atomic::Ordering;
use std::time::Instant;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_DOWN, VK_LEFT, VK_RBUTTON, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_UP,
};

use crate::Snapshot;
use crate::abi::{Api, Field, Method, Object, Vec3};
use crate::config::{CheatSettings, LaserMode};

use super::hooks::{
    FREECAM_FLYING_ACTIVE, FREECAM_MOUSE_DX, FREECAM_MOUSE_DY, post_adjust_fov, set_player_aiming,
};
use super::world::ConvenienceTargets;
use super::*;

const HOLD: i32 = 6;
const HOLD_IRON_SIGHT: i32 = 7;

#[derive(Clone, Copy)]
struct LaserSight {
    ray: [[f32; 3]; 2],
    start: [f32; 3],
}

pub(super) struct CameraTargets {
    pub(super) fov_hooked: bool,
    pub(super) aim_state_hooked: bool,
    pub(super) get_main_camera_controller: Option<Method>,
    pub(super) get_busy_camera_controller: Option<Method>,
    pub(super) get_is_player_camera: Option<Method>,
    pub(super) get_is_scope_camera: Option<Method>,
    current_state_param: Option<Method>,
    camera_state: Option<Method>,
    muzzle_joint: Option<Method>,
    scope_controller: Option<Method>,
    scope_camera: Option<Field>,
    scope_enabled: [Option<Method>; 3],
    check_iron_sight: Option<Method>,
    joint_position: Option<Method>,
    joint_rotation: Option<Method>,
    pub(super) get_camera_joint: Option<Method>,
    pub(super) get_fov: Option<Method>,
    pub(super) player_cam_param_field: Option<Field>,
    pub(super) interp_next_info_field: Option<Field>,
    pub(super) interp_prev_info_field: Option<Field>,
    pub(super) pos_param_field: Option<Field>,
    pub(super) param_gaze_distance_field: Option<Field>,
    pub(super) param_offset_field: Option<Field>,
    pub(super) go_get_transform: Option<Method>,
    pub(super) transform_get_position: Option<Method>,
    pub(super) transform_get_rotation: Option<Method>,
    pub(super) transform_set_rotation: Option<Method>,
    pub(super) joint_set_local_position: Option<Method>,
    pub(super) joint_set_local_rotation: Option<Method>,
    pub(super) player_head_is_hold: Option<Method>,
    pub(super) scene_get_primary_camera: Option<Method>,
}

impl CameraTargets {
    pub(super) fn resolve(api: Api) -> Self {
        let fov_hooked = api
            .static_method(
                MAIN_CAMERA_CONTROLLER,
                c"calcFov(System.Boolean, System.Single, System.Single)",
                c"System.Single",
                3,
            )
            .ok()
            .and_then(|method| api.add_hook(method, None, Some(post_adjust_fov), false))
            .is_some();

        Self {
            fov_hooked,
            muzzle_joint: api.method(ARMS, c"getMuzzleJoint", VIA_JOINT, 0).ok(),
            scope_controller: api
                .method(
                    c"chainsaw.Gun",
                    c"get_ScopeController",
                    c"chainsaw.ScopeController",
                    0,
                )
                .ok(),
            scope_camera: api.field(c"chainsaw.ScopeController", c"_CameraRef", VIA_CAMERA),
            scope_enabled: [
                c"get_IsEnableOpticalScope",
                c"get_IsEnableSpecialOpticalScope",
                c"get_IsEnableThermalScope",
            ]
            .map(|name| {
                api.method(PLAYER_EQUIPMENT, name, c"System.Boolean", 0)
                    .ok()
            }),
            check_iron_sight: api
                .method(
                    PLAYER_HEAD_UPDATER,
                    c"checkEquipmentIronSight",
                    c"System.Boolean",
                    0,
                )
                .ok(),
            joint_position: api.method(VIA_JOINT, c"get_Position", c"via.vec3", 0).ok(),
            joint_rotation: api
                .method(VIA_JOINT, c"get_Rotation", c"via.Quaternion", 0)
                .ok(),
            current_state_param: api
                .method(
                    PLAYER_CAMERA_CONTROLLER,
                    c"get_CurrentStateParam",
                    c"chainsaw.PlayerCameraStateParam",
                    0,
                )
                .ok(),
            camera_state: api
                .method(
                    c"chainsaw.PlayerCameraStateParam",
                    c"get_State",
                    c"chainsaw.CameraDefine.PlayerCameraState",
                    0,
                )
                .ok(),
            aim_state_hooked: api
                .method(
                    c"chainsaw.PlayerCameraPositionSetting",
                    c"getState(chainsaw.CameraDefine.PlayerCameraState)",
                    c"chainsaw.CameraDefine.PlayerCameraState",
                    1,
                )
                .ok()
                .and_then(|m| api.add_hook(m, None, Some(hooks::post_player_camera_state), false))
                .is_some(),
            get_main_camera_controller: api
                .method(
                    CAMERA_SYSTEM,
                    c"get_MainCameraController",
                    MAIN_CAMERA_CONTROLLER,
                    0,
                )
                .ok(),
            get_busy_camera_controller: api
                .method(
                    MAIN_CAMERA_CONTROLLER,
                    c"get_BusyCameraController",
                    CAMERA_CONTROLLER_ROOT,
                    0,
                )
                .ok(),
            get_is_player_camera: api
                .method(
                    MAIN_CAMERA_CONTROLLER,
                    c"get_IsPlayerCamera",
                    c"System.Boolean",
                    0,
                )
                .ok(),
            get_is_scope_camera: api
                .method(
                    MAIN_CAMERA_CONTROLLER,
                    c"get_IsScopeCamera",
                    c"System.Boolean",
                    0,
                )
                .ok(),
            get_camera_joint: api
                .method(MAIN_CAMERA_CONTROLLER, c"get_CameraJoint", VIA_JOINT, 0)
                .ok(),
            get_fov: api.method(VIA_CAMERA, c"get_FOV", c"System.Single", 0).ok(),
            scene_get_primary_camera: api
                .method(VIA_SCENE, c"get_PrimaryCamera", VIA_CAMERA, 0)
                .ok(),
            player_cam_param_field: api.field(
                PLAYER_CAMERA_CONTROLLER,
                c"_Param",
                CAMERA_INTERPOLATION_PARAM,
            ),
            interp_next_info_field: api.field(
                CAMERA_INTERPOLATION_PARAM,
                c"_NextInfo",
                CAMERA_POSITION_PARAM,
            ),
            interp_prev_info_field: api.field(
                CAMERA_INTERPOLATION_PARAM,
                c"_PrevInfo",
                CAMERA_POSITION_PARAM,
            ),
            pos_param_field: api.field(CAMERA_POSITION_PARAM, c"_Param", PLAYER_CAMERA_PARAM),
            param_gaze_distance_field: api.field(
                PLAYER_CAMERA_PARAM,
                c"_GazeDistance",
                c"System.Single",
            ),
            param_offset_field: api.field(PLAYER_CAMERA_PARAM, c"_Offset", c"via.vec3"),
            go_get_transform: api
                .method(VIA_GAME_OBJECT, c"get_Transform", VIA_TRANSFORM, 0)
                .ok(),
            transform_get_position: api
                .method(VIA_TRANSFORM, c"get_Position", c"via.vec3", 0)
                .ok(),
            transform_get_rotation: api
                .method(VIA_TRANSFORM, c"get_Rotation", c"via.Quaternion", 0)
                .ok(),
            transform_set_rotation: api
                .method(
                    VIA_TRANSFORM,
                    c"set_Rotation(via.Quaternion)",
                    c"System.Void",
                    1,
                )
                .ok(),
            joint_set_local_position: api
                .method(VIA_JOINT, c"set_LocalPosition(via.vec3)", c"System.Void", 1)
                .ok(),
            joint_set_local_rotation: api
                .method(
                    VIA_JOINT,
                    c"set_LocalRotation(via.Quaternion)",
                    c"System.Void",
                    1,
                )
                .ok(),
            player_head_is_hold: api
                .method(PLAYER_HEAD_UPDATER, c"get_IsHold", c"System.Boolean", 0)
                .ok(),
        }
    }

    pub(super) fn laser_available(&self) -> bool {
        let muzzle = self.muzzle_joint.is_some()
            && self.joint_position.is_some()
            && self.joint_rotation.is_some();
        let scope = self.scope_controller.is_some()
            && self.scope_camera.is_some()
            && self.scope_enabled.iter().any(Option::is_some);
        (muzzle || scope)
            && self.current_state_param.is_some()
            && self.camera_state.is_some()
            && self.get_busy_camera_controller.is_some()
    }

    pub(super) fn offset_available(&self) -> bool {
        self.get_main_camera_controller.is_some()
            && self.get_busy_camera_controller.is_some()
            && self.player_cam_param_field.is_some()
            && self.interp_next_info_field.is_some()
            && self.pos_param_field.is_some()
            && self.param_gaze_distance_field.is_some()
            && self.param_offset_field.is_some()
    }

    pub(super) fn free_cam_available(&self, convenience: &ConvenienceTargets) -> bool {
        convenience.get_main_camera.is_some()
            && convenience.transform_set_position.is_some()
            && self.go_get_transform.is_some()
            && self.transform_get_position.is_some()
            && self.transform_get_rotation.is_some()
            && self.transform_set_rotation.is_some()
    }
}

impl Game {
    pub(super) fn process_camera(
        &self,
        api: Api,
        state: &mut GameState,
        player: Option<Object>,
        settings: &CheatSettings,
        actions: &ActionRequests,
        snapshot: &mut Snapshot,
    ) {
        // Never fall back to the last weapon during a switch or scene change.
        let head = player.and_then(|p| api.object(self.head_updater, p));
        let weapon = if settings.third_person_rifle_aim && self.capabilities.third_person_rifle_aim
        {
            head.and_then(|h| api.object(self.equipment, h))
                .and_then(|eq| api.integer(self.equip_weapon_id?, eq))
        } else {
            None
        };
        hooks::RIFLE_AIM_WEAPON.store(weapon.unwrap_or_default(), Ordering::Relaxed);
        let Some(cam_sys) = api.singleton(CAMERA_SYSTEM) else {
            state.free_cam_active = false;
            state.free_cam_last_tick = None;
            return;
        };

        // Read live FOV from main via.Camera component.
        let main_cam_go = self
            .convenience
            .get_main_camera
            .and_then(|get_cam| api.object(get_cam, cam_sys));
        if let (Some(cam_go), Some(get_comp), Some(get_fov), Some(cam_ty)) = (
            main_cam_go,
            self.convenience.go_get_component,
            self.camera.get_fov,
            api.runtime_type(VIA_CAMERA),
        ) && let Some(via_cam) = api.object_with_object(get_comp, cam_go, cam_ty)
            && let Some(fov) = api.float(get_fov, via_cam)
            && fov.is_finite()
            && fov > 0.0
        {
            snapshot.current_fov = Some(fov);
        }

        if let (Some(cam_go), Some(get_tf)) = (main_cam_go, self.camera.go_get_transform)
            && let Some(tf) = api.object(get_tf, cam_go)
        {
            if let Some(get_rot) = self.camera.transform_get_rotation
                && let Some(rot) = api.vec3(get_rot, tf)
            {
                let q = [rot.x, rot.y, rot.z, rot.w];
                let (yaw, _) = quat_to_yaw_pitch(q);
                snapshot.camera_yaw = Some(yaw);
                snapshot.camera_forward = Some(quat_rotate_vec3(q, [0.0, 0.0, -1.0]));
            }
            if let Some(get_pos) = self.camera.transform_get_position
                && let Some(pos) = api.vec3(get_pos, tf)
            {
                snapshot.camera_pos = Some([pos.x, pos.y, pos.z]);
            }
        }

        let is_aiming = head
            .and_then(|head| {
                self.camera
                    .player_head_is_hold
                    .and_then(|m| api.boolean(m, head))
            })
            .unwrap_or(false);
        set_player_aiming(is_aiming);

        let main_cam_ctrl = self
            .camera
            .get_main_camera_controller
            .and_then(|m| api.object(m, cam_sys));

        if let Some(ctrl) = main_cam_ctrl {
            let player_cam = self
                .camera
                .get_is_player_camera
                .and_then(|m| api.boolean(m, ctrl));
            let scope_cam = self
                .camera
                .get_is_scope_camera
                .and_then(|m| api.boolean(m, ctrl));
            let shoulder_camera = player_cam.unwrap_or(true) && !scope_cam.unwrap_or(false);
            let laser = settings.laser_beam
                && self.capabilities.laser_beam
                && !settings.free_cam
                && !settings.hide_ui
                && !snapshot.game_cursor_active;
            if laser {
                // IsHold can stay false during rifle aim. Read the actual camera state.
                let camera = &self.camera;
                let camera_state = camera
                    .get_busy_camera_controller
                    .and_then(|m| api.object(m, ctrl))
                    .and_then(|busy| api.object(camera.current_state_param?, busy))
                    .and_then(|param| api.integer(camera.camera_state?, param));
                let native_iron_sight = camera_state == Some(HOLD_IRON_SIGHT);
                if native_iron_sight || (shoulder_camera && camera_state == Some(HOLD)) {
                    snapshot.laser_beam = head.and_then(|h| {
                        self.sample_laser_beam(
                            api,
                            h,
                            settings.laser_mode,
                            native_iron_sight,
                            snapshot,
                        )
                    });
                }
            }
            if shoulder_camera {
                self.apply_camera_distance_offset(api, state, ctrl, settings, is_aiming);
            }
        }

        self.process_free_cam(
            api,
            state,
            main_cam_go,
            main_cam_ctrl,
            player,
            settings,
            actions,
            snapshot,
        );
    }

    fn weapon_sight_view(&self, api: Api, arms: Object) -> Option<LaserSight> {
        let controller = api.object(self.camera.scope_controller?, arms)?;
        let camera = api.object_field(self.camera.scope_camera?, controller)?;
        let go = api.object(self.visibility_stealth.component_get_game_object?, camera)?;
        let tf = api.object(self.camera.go_get_transform?, go)?;
        let pos = api.vec3(self.camera.transform_get_position?, tf)?;
        let rot = api.vec3(self.camera.transform_get_rotation?, tf)?;
        // via.Camera looks along local -Z, while the model joint faces +Z.
        let dir = laser_direction([rot.x, rot.y, rot.z, rot.w])?.map(|x| -x);
        let start = [pos.x, pos.y, pos.z];
        Some(LaserSight {
            ray: [start, dir],
            start,
        })
    }

    fn sample_laser_beam(
        &self,
        api: Api,
        head: Object,
        mode: LaserMode,
        native_iron_sight: bool,
        snapshot: &mut Snapshot,
    ) -> Option<LaserBeam> {
        let equipment = api.object(self.equipment, head)?;
        let arms = api.object(self.weapon_feel.equip_weapon?, equipment)?;
        let rifle = self
            .equip_weapon_id
            .and_then(|method| api.integer(method, equipment))
            .is_some_and(hooks::is_rifle);
        if native_iron_sight && !rifle {
            return None;
        }
        let sight = match mode {
            LaserMode::Muzzle => None,
            _ if native_iron_sight => {
                let start = snapshot.camera_pos?;
                Some(LaserSight {
                    ray: [start, snapshot.camera_forward?],
                    start,
                })
            }
            _ => {
                let optical = self
                    .camera
                    .scope_enabled
                    .iter()
                    .flatten()
                    .any(|&m| api.boolean(m, equipment) == Some(true));
                if optical {
                    self.weapon_sight_view(api, arms)
                } else if rifle
                    && self
                        .camera
                        .check_iron_sight
                        .and_then(|method| api.boolean(method, head))
                        == Some(true)
                {
                    // Unscoped shoulder aim follows the main camera's sightline.
                    let origin = snapshot.camera_pos?;
                    let start = self
                        .weapon_sight_view(api, arms)
                        .map_or(origin, |sight| sight.start);
                    Some(LaserSight {
                        ray: [origin, snapshot.camera_forward?],
                        start,
                    })
                } else {
                    None
                }
            }
        };
        let muzzle = || {
            let joint = api.object(self.camera.muzzle_joint?, arms)?;
            let pos = api.vec3(self.camera.joint_position?, joint)?;
            let rot = api.vec3(self.camera.joint_rotation?, joint)?;
            let dir = laser_direction([rot.x, rot.y, rot.z, rot.w])?;
            Some([[pos.x, pos.y, pos.z], dir])
        };
        if snapshot.view_proj.is_none() {
            snapshot.view_proj = self.read_camera_view_proj(api);
        }
        snapshot.view_proj?;
        trace_laser(mode, muzzle, sight, |origin, direction, distance| {
            self.cast_ray_world(api, origin, direction, distance)
        })
    }

    pub(super) fn apply_camera_distance_offset(
        &self,
        api: Api,
        state: &mut GameState,
        main_cam_ctrl: Object,
        settings: &CheatSettings,
        is_aiming: bool,
    ) {
        let (
            Some(get_busy),
            Some(param_field),
            Some(next_field),
            Some(pos_param_field),
            Some(dist_field),
            Some(offset_field),
        ) = (
            self.camera.get_busy_camera_controller,
            self.camera.player_cam_param_field,
            self.camera.interp_next_info_field,
            self.camera.pos_param_field,
            self.camera.param_gaze_distance_field,
            self.camera.param_offset_field,
        )
        else {
            return;
        };

        let Some(busy_ctrl) = api.object(get_busy, main_cam_ctrl) else {
            return;
        };
        let Some(interp) = api.object_field(param_field, busy_ctrl) else {
            return;
        };

        let (dist_offset, axis_offset) = if is_aiming && !settings.camera_always_same {
            (
                settings.aim_camera_distance_offset,
                settings.aim_camera_offset,
            )
        } else {
            (settings.camera_distance_offset, settings.camera_offset)
        };
        let active_offset =
            dist_offset.abs() > 0.001 || axis_offset.iter().any(|v| v.abs() > 0.001);

        let mut params = [None; 2];
        if let Some(next_info) = api.object_field(next_field, interp) {
            params[0] = api.object_field(pos_param_field, next_info);
        }
        if let Some(prev_field) = self.camera.interp_prev_info_field
            && let Some(prev_info) = api.object_field(prev_field, interp)
        {
            params[1] = api.object_field(pos_param_field, prev_info);
        }

        for param in params.into_iter().flatten() {
            let addr = param.addr();
            if active_offset {
                let (orig_dist, orig_off) =
                    *state.camera_param_baselines.entry(addr).or_insert_with(|| {
                        let d = api.f32_field(dist_field, param).unwrap_or(2.0);
                        let o = api
                            .vec3_field(offset_field, param)
                            .map_or([0.0, 0.0, 0.0], |v| [v.x, v.y, v.z]);
                        (d, o)
                    });
                let next_dist = (orig_dist + dist_offset).clamp(0.15, 15.0);
                let _ = api.set_f32_field(dist_field, param, next_dist);
                let _ = api.set_vec3_field(
                    offset_field,
                    param,
                    Vec3::new(
                        orig_off[0] + axis_offset[0],
                        orig_off[1] + axis_offset[1],
                        orig_off[2] + axis_offset[2],
                    ),
                );
            } else if let Some((orig_dist, orig_off)) = state.camera_param_baselines.remove(&addr) {
                let _ = api.set_f32_field(dist_field, param, orig_dist);
                let _ = api.set_vec3_field(
                    offset_field,
                    param,
                    Vec3::new(orig_off[0], orig_off[1], orig_off[2]),
                );
            }
        }
    }

    pub fn apply_free_cam_late(
        &self,
        api: Api,
        state: &mut GameState,
        settings: &CheatSettings,
        step_input: bool,
    ) -> Option<[f32; 3]> {
        if !settings.free_cam || !api.game_thread_ready() {
            return None;
        }
        let cam_sys = api.singleton(CAMERA_SYSTEM);
        let main_cam_go = cam_sys.and_then(|sys| {
            self.convenience
                .get_main_camera
                .and_then(|get_cam| api.object(get_cam, sys))
        });
        let main_cam_ctrl = cam_sys.and_then(|sys| {
            self.camera
                .get_main_camera_controller
                .and_then(|m| api.object(m, sys))
        });
        let target_cam_go = main_cam_go.or_else(|| {
            if !settings.cutscene_free_cam {
                return None;
            }
            let get_scene = self.lighting.get_current_scene?;
            let scene = api.static_object(get_scene)?;
            let get_prim = self.camera.scene_get_primary_camera?;
            let prim_cam = api.object(get_prim, scene)?;
            let comp_go = self.lighting.comp_get_game_object?;
            api.object(comp_go, prim_cam)
        })?;
        let res = self.write_free_cam_transform(
            api,
            state,
            target_cam_go,
            main_cam_ctrl,
            settings,
            step_input,
        );
        // During cutscenes, the active timeline camera may be a separate PrimaryCamera GameObject.
        if settings.cutscene_free_cam
            && let (Some(get_scene), Some(get_prim), Some(comp_go)) = (
                self.lighting.get_current_scene,
                self.camera.scene_get_primary_camera,
                self.lighting.comp_get_game_object,
            )
            && let Some(scene) = api.static_object(get_scene)
            && let Some(prim_cam) = api.object(get_prim, scene)
            && let Some(prim_go) = api.object(comp_go, prim_cam)
            && prim_go.addr() != target_cam_go.addr()
        {
            let _ = self.write_free_cam_transform(api, state, prim_go, None, settings, false);
        }
        res
    }

    pub(super) fn write_free_cam_transform(
        &self,
        api: Api,
        state: &mut GameState,
        cam_go: Object,
        main_cam_ctrl: Option<Object>,
        settings: &CheatSettings,
        step_input: bool,
    ) -> Option<[f32; 3]> {
        let (Some(get_transform), Some(get_pos), Some(set_pos), Some(get_rot), Some(set_rot)) = (
            self.camera.go_get_transform,
            self.camera.transform_get_position,
            self.convenience.transform_set_position,
            self.camera.transform_get_rotation,
            self.camera.transform_set_rotation,
        ) else {
            return None;
        };

        let transform = api.object(get_transform, cam_go)?;

        let now = Instant::now();
        if !state.free_cam_active {
            let pos = api.vec3(get_pos, transform)?;
            let rot = api.vec3(get_rot, transform).unwrap_or(Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
                w: 1.0,
            });
            let (yaw, pitch) = quat_to_yaw_pitch([rot.x, rot.y, rot.z, rot.w]);
            state.free_cam_pos = [pos.x, pos.y, pos.z];
            state.free_cam_yaw = yaw;
            state.free_cam_pitch = pitch;
            state.free_cam_roll = 0.0;
            state.free_cam_active = true;
            state.free_cam_last_tick = Some(now);
            FREECAM_MOUSE_DX.store(0, Ordering::Relaxed);
            FREECAM_MOUSE_DY.store(0, Ordering::Relaxed);
        }

        if step_input {
            let dt = state
                .free_cam_last_tick
                .map_or(0.016, |prev| now.duration_since(prev).as_secs_f32())
                .clamp(0.0, 0.1);
            state.free_cam_last_tick = Some(now);

            let flying_now =
                !settings.free_cam_lock && FREECAM_FLYING_ACTIVE.load(Ordering::Relaxed);
            if flying_now {
                let dx = FREECAM_MOUSE_DX.swap(0, Ordering::Relaxed) as f32;
                let dy = FREECAM_MOUSE_DY.swap(0, Ordering::Relaxed) as f32;
                let sens = settings.free_cam_sensitivity * 0.012;
                if async_key_down(VK_RBUTTON.0) {
                    state.free_cam_roll -= dx * sens;
                } else {
                    state.free_cam_yaw -= dx * sens;
                    state.free_cam_pitch = (state.free_cam_pitch - dy * sens).clamp(-1.52, 1.52);
                }

                let mut local_move = [0.0f32; 3];
                if async_key_down(b'W' as u16) || async_key_down(VK_UP.0) {
                    local_move[2] -= 1.0;
                }
                if async_key_down(b'S' as u16) || async_key_down(VK_DOWN.0) {
                    local_move[2] += 1.0;
                }
                if async_key_down(b'A' as u16) || async_key_down(VK_LEFT.0) {
                    local_move[0] -= 1.0;
                }
                if async_key_down(b'D' as u16) || async_key_down(VK_RIGHT.0) {
                    local_move[0] += 1.0;
                }
                if async_key_down(b'E' as u16) || async_key_down(VK_SPACE.0) {
                    local_move[1] += 1.0;
                }
                if async_key_down(b'Q' as u16) || async_key_down(b'C' as u16) {
                    local_move[1] -= 1.0;
                }

                let len_sq = local_move[0] * local_move[0]
                    + local_move[1] * local_move[1]
                    + local_move[2] * local_move[2];
                if len_sq > 0.0001 {
                    let inv_len = len_sq.sqrt().recip();
                    let dir_local = [
                        local_move[0] * inv_len,
                        local_move[1] * inv_len,
                        local_move[2] * inv_len,
                    ];
                    let mut speed = settings.free_cam_speed;
                    if async_key_down(VK_SHIFT.0) {
                        speed *= 3.0;
                    } else if async_key_down(VK_CONTROL.0) {
                        speed *= 0.25;
                    }
                    let q = quat_from_yxz(
                        state.free_cam_yaw,
                        state.free_cam_pitch,
                        state.free_cam_roll,
                    );
                    let dir_world = quat_rotate_vec3(q, dir_local);
                    state.free_cam_pos[0] += dir_world[0] * speed * dt;
                    state.free_cam_pos[1] += dir_world[1] * speed * dt;
                    state.free_cam_pos[2] += dir_world[2] * speed * dt;
                }
            } else {
                FREECAM_MOUSE_DX.store(0, Ordering::Relaxed);
                FREECAM_MOUSE_DY.store(0, Ordering::Relaxed);
            }
        }

        let q = quat_from_yxz(
            state.free_cam_yaw,
            state.free_cam_pitch,
            state.free_cam_roll,
        );
        let _ = api.set_vec3(
            set_pos,
            transform,
            Vec3::new(
                state.free_cam_pos[0],
                state.free_cam_pos[1],
                state.free_cam_pos[2],
            ),
        );
        let _ = api.set_vec3(
            set_rot,
            transform,
            Vec3 {
                x: q[0],
                y: q[1],
                z: q[2],
                w: q[3],
            },
        );

        // Zero local offset on the camera joint so animation/head-bob never fights FreeCam.
        if let (Some(ctrl), Some(get_joint)) = (main_cam_ctrl, self.camera.get_camera_joint)
            && let Some(joint) = api.object(get_joint, ctrl)
        {
            if let Some(set_local_pos) = self.camera.joint_set_local_position {
                let _ = api.set_vec3(set_local_pos, joint, Vec3::new(0.0, 0.0, 0.0));
            }
            if let Some(set_local_rot) = self.camera.joint_set_local_rotation {
                let _ = api.set_vec3(
                    set_local_rot,
                    joint,
                    Vec3 {
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                        w: 1.0,
                    },
                );
            }
        }

        Some(state.free_cam_pos)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn process_free_cam(
        &self,
        api: Api,
        state: &mut GameState,
        main_cam_go: Option<Object>,
        main_cam_ctrl: Option<Object>,
        player: Option<Object>,
        settings: &CheatSettings,
        actions: &ActionRequests,
        snapshot: &mut Snapshot,
    ) {
        if !settings.free_cam || (player.is_none() && !settings.cutscene_free_cam) {
            state.free_cam_active = false;
            state.free_cam_last_tick = None;
            return;
        }

        if actions.reset_free_cam_roll {
            state.free_cam_roll = 0.0;
        }

        if !state.free_cam_active
            && let Some(cam_go) = main_cam_go
        {
            let _ =
                self.write_free_cam_transform(api, state, cam_go, main_cam_ctrl, settings, false);
        }

        if actions.teleport_player_to_free_cam
            && state.free_cam_active
            && let Some(player_obj) = player
        {
            let target = Vec3::new(
                state.free_cam_pos[0],
                state.free_cam_pos[1],
                state.free_cam_pos[2],
            );
            self.set_character_position(api, player_obj, target, !settings.freeze_position);
            if settings.freeze_position {
                state.frozen_player_pos = Some(state.free_cam_pos);
            }
        }

        if state.free_cam_active {
            snapshot.free_cam_pos = Some(state.free_cam_pos);
            snapshot.camera_pos = Some(state.free_cam_pos);
            snapshot.camera_yaw = Some(state.free_cam_yaw);
            let q = quat_from_yxz(
                state.free_cam_yaw,
                state.free_cam_pitch,
                state.free_cam_roll,
            );
            snapshot.camera_forward = Some(quat_rotate_vec3(q, [0.0, 0.0, -1.0]));
        }
    }
}

pub(super) fn async_key_down(vk: u16) -> bool {
    // SAFETY: `GetAsyncKeyState` reads physical key state with no pointer arguments.
    unsafe { (GetAsyncKeyState(i32::from(vk)) as u16 & 0x8000) != 0 }
}

pub(super) use crate::math::{quat_from_yxz, quat_rotate_vec3};

fn trace_laser(
    mode: LaserMode,
    muzzle: impl FnOnce() -> Option<[[f32; 3]; 2]>,
    sight: Option<LaserSight>,
    mut cast: impl FnMut([f32; 3], [f32; 3], f32) -> AimRaycast,
) -> Option<LaserBeam> {
    use glam::Vec3;
    let (start, [origin, dir]) = match (mode, sight) {
        (LaserMode::PureScope, Some(sight)) => (sight.start, sight.ray),
        (LaserMode::PureScope, None) => return None,
        (LaserMode::Scope, Some(sight)) => (muzzle()?[0], sight.ray),
        _ => {
            let view = muzzle()?;
            (view[0], view)
        }
    };
    let ray = cast(origin, dir, 120.0);
    let far = std::array::from_fn(|i| origin[i] + dir[i] * 120.0);
    let mut end = ray.destination(Some(far))?;
    let mut hit = matches!(ray, AimRaycast::Hit(_));
    if start != origin {
        // Clip the visible segment separately when the aiming camera can see past cover.
        let delta = Vec3::from_array(end) - Vec3::from_array(start);
        if delta.dot(Vec3::from_array(dir)) <= 0.0 || delta.length() <= 0.05 {
            return None;
        }
        let segment = delta.try_normalize()?.to_array();
        match cast(start, segment, delta.length()) {
            AimRaycast::Hit(point) => {
                end = point;
                hit = true;
            }
            AimRaycast::Miss => {}
            _ => return None,
        }
    }
    Some(LaserBeam { start, end, hit })
}

fn laser_direction(rotation: [f32; 4]) -> Option<[f32; 3]> {
    let q = glam::Quat::from_array(rotation);
    let length = q.length();
    if !length.is_finite() || length < 1e-6 {
        return None;
    }
    Some(((q / length) * glam::Vec3::Z).to_array())
}

#[test]
fn pure_scope_uses_only_the_lens_and_hides_without_it() {
    let lens = [1.0, 2.0, 3.0];
    let dir = [0.0, 0.0, 1.0];
    let target = [1.0, 2.0, 8.0];
    let muzzle = || panic!("Pure Scope must not read the muzzle");
    let mut casts = 0;
    let mut cast = |origin, axis, _| {
        casts += 1;
        assert_eq!(origin, lens);
        assert_eq!(axis, dir);
        AimRaycast::Hit(target)
    };
    let view = Some(LaserSight {
        ray: [lens, dir],
        start: lens,
    });
    let beam = trace_laser(LaserMode::PureScope, muzzle, view, &mut cast).unwrap();
    assert_eq!(beam.start, lens);
    assert_eq!(beam.end, target);
    assert!(beam.hit);
    assert!(trace_laser(LaserMode::PureScope, muzzle, None, &mut cast).is_none());
    assert_eq!(casts, 1);
}

#[test]
fn laser_scope_uses_lens_endpoint_and_clips_nearer_cover() {
    let start = [0.0; 3];
    let dir = [0.0, 0.0, 1.0];
    let lens = [0.0, 1.0, -1.0];
    let target = [0.0, 1.0, 4.0];
    let cover = [0.0, 0.5, 2.0];
    for obstacle in [None, Some(cover)] {
        let muzzle = || Some([start, dir]);
        let cast = |origin, axis: [f32; 3], dist: f32| {
            if origin == lens {
                assert_eq!(axis, dir);
                return AimRaycast::Hit(target);
            }
            assert_eq!(origin, start);
            assert!((axis[1] * dist - 1.0).abs() < 1e-5);
            obstacle.map_or(AimRaycast::Miss, AimRaycast::Hit)
        };
        let sight = LaserSight {
            ray: [lens, dir],
            start: lens,
        };
        let beam = trace_laser(LaserMode::Scope, muzzle, Some(sight), cast).unwrap();
        assert_eq!(beam.start, start);
        assert_eq!(beam.end, obstacle.unwrap_or(target));
        assert!(beam.hit);
    }
}

#[test]
fn pure_scope_unscoped_shoulder_aim_traces_from_camera_and_draws_from_sight() {
    let camera = [0.0, 1.0, 0.0];
    let sight_start = [1.0, 0.0, 1.0];
    let forward = [0.0, 0.0, 1.0];
    let wall = [0.0, 1.0, 9.0];
    let sight = LaserSight {
        ray: [camera, forward],
        start: sight_start,
    };
    let muzzle = || panic!("Pure Scope must not read the muzzle");

    let beam = trace_laser(
        LaserMode::PureScope,
        muzzle,
        Some(sight),
        |origin, dir, distance| {
            if origin == camera {
                assert_eq!(dir, forward);
                AimRaycast::Hit(wall)
            } else {
                assert_eq!(origin, sight_start);
                let end = std::array::from_fn::<_, 3, _>(|i| origin[i] + dir[i] * distance);
                assert!(glam::Vec3::from_array(end).distance(glam::Vec3::from_array(wall)) < 1e-5);
                AimRaycast::Miss
            }
        },
    )
    .unwrap();
    assert_eq!(beam.start, sight_start);
    assert_eq!(beam.end, wall);
    assert!(beam.hit);
}

#[test]
fn laser_missing_scope_keeps_muzzle_ray_and_sky_has_no_dot() {
    let dir = [0.0, 0.0, 1.0];
    let muzzle = || Some([[0.0; 3], dir]);
    let beam = trace_laser(LaserMode::Scope, muzzle, None, |origin, axis, _| {
        assert_eq!(origin, [0.0; 3]);
        assert_eq!(axis, dir);
        AimRaycast::Miss
    })
    .unwrap();
    assert_eq!(beam.end, [0.0, 0.0, 120.0]);
    assert!(!beam.hit);
    let unavailable = |_, _, _| AimRaycast::Unavailable;
    assert!(trace_laser(LaserMode::Muzzle, muzzle, None, unavailable).is_none());
}

#[test]
fn laser_follows_joint_rotation_and_rejects_invalid_poses() {
    let q = glam::Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
    let dir = laser_direction((q * 2.0).to_array()).unwrap();
    assert!((glam::Vec3::from_array(dir) - glam::Vec3::X).length() < 1e-5);
    assert_eq!(laser_direction([0.0; 4]), None);
    assert_eq!(laser_direction([f32::NAN; 4]), None);
}

pub(super) fn quat_to_yaw_pitch(q: [f32; 4]) -> (f32, f32) {
    let fwd = quat_rotate_vec3(q, [0.0, 0.0, -1.0]);
    let pitch = fwd[1].clamp(-1.0, 1.0).asin().clamp(-1.52, 1.52);
    let yaw = (-fwd[0]).atan2(-fwd[2]);
    (yaw, pitch)
}
