use std::time::{Duration, Instant};

use crate::Snapshot;
use crate::abi::{Api, Field, Method, Object, StaticObjectField, Vec3};
use crate::config::{CheatSettings, DEFAULT_SPEED, FlashlightMode, LanternStyle};

pub const MAX_ESP_ITEMS: usize = 32;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ItemEspEntry {
    pub pos: [f32; 3],
    pub item_id: i32,
    pub count: i32,
}

use super::hooks::{
    is_blocking_game_keyboard, is_waypoint_beacon_active, post_block_gui_or_command_input,
    post_block_keyboard_bool, post_block_mouse_button, post_character_controller_ground,
    post_melee_on_demand, post_melee_target_type, post_noclip_blocked_check, post_save_on_pro,
    pre_auto_save_setting, pre_character_controller_ground, pre_melee_on_demand,
    pre_melee_target_type, pre_noclip_check_fall, pre_noclip_check_terrain_action,
    pre_noclip_update_state_tags, set_auto_save_pro_field_offset,
};
use super::*;

pub(super) struct WorldTargets {
    pub(super) get_global_speed: Option<Method>,
    pub(super) set_global_speed: Option<Method>,
}

impl WorldTargets {
    pub(super) fn resolve(api: Api) -> Self {
        Self {
            get_global_speed: api
                .static_method(VIA_APPLICATION, c"get_GlobalSpeed", c"System.Single", 0)
                .ok(),
            set_global_speed: api
                .static_method(
                    VIA_APPLICATION,
                    c"set_GlobalSpeed(System.Single)",
                    c"System.Void",
                    1,
                )
                .ok(),
        }
    }

    pub(super) fn available(&self) -> bool {
        self.get_global_speed.is_some() && self.set_global_speed.is_some()
    }
}

pub(super) struct ProgressionTargets {
    pub(super) clock_actual_playing: Option<Method>,
    pub(super) clock_demo_spending: Option<Method>,
    pub(super) clock_inventory_spending: Option<Method>,
    pub(super) clock_pause_spending: Option<Method>,
    pub(super) clock_set_elapsed: Option<Method>,
    pub(super) get_save_count: Option<Method>,
    pub(super) set_save_count: Option<Method>,
    pub(super) get_difficulty: Option<Method>,
    pub(super) set_difficulty: Option<Method>,
    pub(super) set_current_difficulty: Option<Method>,
    pub(super) get_game_rank: Option<Method>,
    pub(super) set_game_rank: Option<Method>,
    pub(super) get_action_point: Option<Method>,
    pub(super) set_action_point: Option<Method>,
    pub(super) get_item_point: Option<Method>,
    pub(super) set_item_point: Option<Method>,
    pub(super) set_rank_point_fix: Option<Method>,
    pub(super) get_kill_count: Option<Method>,
    pub(super) get_ongoing_stats: Option<Method>,
    pub(super) ongoing_get_kill: Option<Method>,
    pub(super) kill_get_count: Option<Method>,
    pub(super) kill_set_count: Option<Method>,
    pub(super) kill_count_field: Option<Field>,
    pub(super) ex_shop_data_list_field: Option<Field>,
    pub(super) array_get_length: Option<Method>,
    pub(super) ex_shop_array_get: Option<Method>,
    pub(super) ex_shop_set_unlock: Option<Method>,
}

impl ProgressionTargets {
    pub(super) fn resolve(api: Api) -> Self {
        Self {
            clock_actual_playing: api
                .method(GAME_CLOCK, c"get_ActualPlayingTime", c"System.UInt64", 0)
                .ok(),
            clock_demo_spending: api
                .method(GAME_CLOCK, c"get__DemoSpendingTime", c"System.UInt64", 0)
                .ok(),
            clock_inventory_spending: api
                .method(
                    GAME_CLOCK,
                    c"get__InventorySpendingTime",
                    c"System.UInt64",
                    0,
                )
                .ok(),
            clock_pause_spending: api
                .method(GAME_CLOCK, c"get__PauseSpendingTime", c"System.UInt64", 0)
                .ok(),
            clock_set_elapsed: api
                .method(
                    GAME_CLOCK,
                    c"set__GameElapsedTime(System.UInt64)",
                    c"System.Void",
                    1,
                )
                .ok(),
            get_save_count: api
                .method(CAMPAIGN_MANAGER, c"get_SaveCount", c"System.Int32", 0)
                .ok(),
            set_save_count: api
                .method(
                    CAMPAIGN_MANAGER,
                    c"set_SaveCount(System.Int32)",
                    c"System.Void",
                    1,
                )
                .ok(),
            get_difficulty: api
                .method(
                    CAMPAIGN_MANAGER,
                    c"get_CurrentDifficulty",
                    c"chainsaw.CampaignManager.Difficulty",
                    0,
                )
                .ok(),
            set_difficulty: api
                .method(
                    CAMPAIGN_MANAGER,
                    c"setDifficulty(chainsaw.CampaignManager.Difficulty)",
                    c"System.Void",
                    1,
                )
                .ok(),
            set_current_difficulty: api
                .method(
                    CAMPAIGN_MANAGER,
                    c"set_CurrentDifficulty(chainsaw.CampaignManager.Difficulty)",
                    c"System.Void",
                    1,
                )
                .ok(),
            get_game_rank: api
                .method(GAME_RANK_SYSTEM, c"get_GameRank", c"System.Int32", 0)
                .ok(),
            set_game_rank: api
                .method(
                    GAME_RANK_SYSTEM,
                    c"set_GameRank(System.Int32)",
                    c"System.Void",
                    1,
                )
                .ok(),
            get_action_point: api
                .method(GAME_RANK_SYSTEM, c"get_ActionPoint", c"System.Single", 0)
                .ok(),
            set_action_point: api
                .method(
                    GAME_RANK_SYSTEM,
                    c"set_ActionPoint(System.Single)",
                    c"System.Void",
                    1,
                )
                .or_else(|_| api.method(GAME_RANK_SYSTEM, c"set_ActionPoint", c"System.Void", 1))
                .ok(),
            get_item_point: api
                .method(GAME_RANK_SYSTEM, c"get_ItemPoint", c"System.Single", 0)
                .ok(),
            set_item_point: api
                .method(
                    GAME_RANK_SYSTEM,
                    c"set_ItemPoint(System.Single)",
                    c"System.Void",
                    1,
                )
                .or_else(|_| api.method(GAME_RANK_SYSTEM, c"set_ItemPoint", c"System.Void", 1))
                .ok(),
            set_rank_point_fix: api
                .method(
                    GAME_RANK_SYSTEM,
                    c"set_IsRankPointFix(System.Boolean)",
                    c"System.Void",
                    1,
                )
                .ok()
                .or_else(|| {
                    api.method(
                        GAME_RANK_SYSTEM,
                        c"setIsRankPointFix(System.Boolean)",
                        c"System.Void",
                        1,
                    )
                    .ok()
                }),
            get_kill_count: api
                .method(GAME_STATS_MANAGER, c"getKillCount", c"System.Int32", 0)
                .ok(),
            get_ongoing_stats: api
                .method(GAME_STATS_MANAGER, c"get_OngoingStats", ONGOING_STATS, 0)
                .ok(),
            ongoing_get_kill: api
                .method(ONGOING_STATS, c"get_Kill", KILL_COUNT_ELEMENT, 0)
                .ok(),
            kill_get_count: api
                .method(KILL_COUNT_ELEMENT, c"get_Count", c"System.Int32", 0)
                .ok(),
            kill_set_count: api
                .method(
                    KILL_COUNT_ELEMENT,
                    c"set_Count(System.Int32)",
                    c"System.Void",
                    1,
                )
                .ok(),
            kill_count_field: api.field(KILL_COUNT_ELEMENT, c"_Count", c"System.Int32"),
            ex_shop_data_list_field: api.field(
                GAME_RECORD_MANAGER,
                c"ExShopDataList",
                EX_SHOP_DATA_ARRAY,
            ),
            array_get_length: api
                .method(SYSTEM_ARRAY, c"get_Length", c"System.Int32", 0)
                .ok(),
            ex_shop_array_get: api
                .method(EX_SHOP_DATA_ARRAY, c"Get(System.Int32)", EX_SHOP_DATA, 1)
                .ok()
                .or_else(|| {
                    api.method(
                        EX_SHOP_DATA_ARRAY,
                        c"get_Item(System.Int32)",
                        EX_SHOP_DATA,
                        1,
                    )
                    .ok()
                }),
            ex_shop_set_unlock: api
                .method(
                    EX_SHOP_DATA,
                    c"setUnlock(System.Boolean)",
                    c"System.Void",
                    1,
                )
                .ok(),
        }
    }

    pub(super) fn game_clock_available(&self) -> bool {
        self.clock_actual_playing.is_some()
            && self.clock_demo_spending.is_some()
            && self.clock_inventory_spending.is_some()
            && self.clock_pause_spending.is_some()
            && self.clock_set_elapsed.is_some()
    }

    pub(super) fn save_count_available(&self) -> bool {
        self.get_save_count.is_some() && self.set_save_count.is_some()
    }

    pub(super) fn difficulty_available(&self) -> bool {
        self.get_difficulty.is_some()
            && (self.set_difficulty.is_some() || self.set_current_difficulty.is_some())
    }

    pub(super) fn game_rank_available(&self) -> bool {
        self.get_game_rank.is_some() && self.set_game_rank.is_some()
    }

    pub(super) fn kill_count_available(&self) -> bool {
        self.get_ongoing_stats.is_some()
            && self.ongoing_get_kill.is_some()
            && (self.kill_set_count.is_some() || self.kill_count_field.is_some())
    }

    pub(super) fn unlock_bonus_available(&self) -> bool {
        self.ex_shop_data_list_field.is_some()
            && self.array_get_length.is_some()
            && self.ex_shop_array_get.is_some()
            && self.ex_shop_set_unlock.is_some()
    }
}

struct TerrainRaycast {
    filter: StaticObjectField,
    clear_options: Method,
    enable_all_hits: Method,
    enable_near_sort: Method,
    enable_front_faces: Method,
    set_ray: Method,
    set_filter: Method,
    cast_ray: Method,
    contact_count: Method,
    contact: Method,
}

impl TerrainRaycast {
    fn resolve(api: Api) -> Result<Self, &'static CStr> {
        let query_method =
            |name, params| api.method(VIA_CAST_RAY_QUERY, name, c"System.Void", params);
        Ok(Self {
            filter: api
                .static_object_field(
                    c"chainsaw.CollisionUtil.Filter",
                    c"TerrainAll",
                    c"via.physics.FilterInfo",
                )
                .ok_or(c"chainsaw.CollisionUtil.Filter.TerrainAll")?,
            clear_options: query_method(c"clearOptions", 0)?,
            enable_all_hits: query_method(c"enableAllHits", 0)?,
            enable_near_sort: query_method(c"enableNearSort", 0)?,
            enable_front_faces: query_method(c"enableFrontFacingTriangleHits", 0)?,
            set_ray: query_method(c"setRay(via.vec3, via.vec3)", 2)?,
            set_filter: query_method(c"set_FilterInfo(via.physics.FilterInfo)", 1)?,
            cast_ray: api.static_method(
                VIA_PHYSICS_SYSTEM,
                c"castRay(via.physics.CastRayQuery, via.physics.CastRayResult)",
                c"System.Void",
                2,
            )?,
            contact_count: api.method(
                VIA_CAST_RAY_RESULT,
                c"get_NumContactPoints",
                c"System.UInt32",
                0,
            )?,
            contact: api.method(
                VIA_CAST_RAY_RESULT,
                c"getContactPoint(System.UInt32)",
                c"via.physics.ContactPoint",
                1,
            )?,
        })
    }

    fn cast_contacts(
        &self,
        api: Api,
        origin: [f32; 3],
        direction: [f32; 3],
        max_dist: f32,
    ) -> Option<(Object, i32)> {
        let filter = api.read_static_object(self.filter)?;
        let query = api.create_instance(VIA_CAST_RAY_QUERY)?;
        let endpoint = |distance| {
            let [x, y, z] = std::array::from_fn(|i| origin[i] + direction[i] * distance);
            Vec3::new(x, y, z)
        };
        api.call_vec3_quat(self.set_ray, query, endpoint(0.05), endpoint(max_dist))?;
        api.call_void(self.clear_options, query)?;
        api.call_void(self.enable_all_hits, query)?;
        api.call_void(self.enable_near_sort, query)?;
        api.call_void(self.enable_front_faces, query)?;
        api.call_object(self.set_filter, query, filter)?;

        // The single-argument overload can return a native result without a managed wrapper.
        let result = api.create_instance(VIA_CAST_RAY_RESULT)?;
        api.call_static_object_pair(self.cast_ray, query, result)?;
        let count = api.integer(self.contact_count, result)?;
        Some((result, count))
    }

    fn cast(
        &self,
        api: Api,
        origin: [f32; 3],
        direction: [f32; 3],
        max_dist: f32,
    ) -> Option<AimRaycast> {
        let (result, count) = self.cast_contacts(api, origin, direction, max_dist)?;
        if count == 0 {
            return Some(AimRaycast::Miss);
        }
        api.ray_contact_position(self.contact, result, 0)
            .map(AimRaycast::Hit)
    }

    fn cast_all(
        &self,
        api: Api,
        origin: [f32; 3],
        direction: [f32; 3],
        max_dist: f32,
    ) -> Option<Vec<[f32; 3]>> {
        let (result, count) = self.cast_contacts(api, origin, direction, max_dist)?;
        let n = count.clamp(0, 16) as u32;
        let mut hits = Vec::with_capacity(n as usize);
        for i in 0..n {
            if let Some(pos) = api.ray_contact_position(self.contact, result, i) {
                hits.push(pos);
            }
        }
        Some(hits)
    }
}

pub(super) struct ConvenienceTargets {
    pub(super) save_args_ctor: Option<Method>,
    pub(super) request_save_flow: Option<Method>,
    pub(super) auto_save_pro_hooked: bool,
    pub(super) timeline_list_field: Option<Field>,
    pub(super) timeline_list_count: Option<Method>,
    pub(super) timeline_list_item: Option<Method>,
    pub(super) timeline_get_flow_no: Option<Method>,
    pub(super) timeline_identifier_field: Option<Field>,
    pub(super) timeline_id_value_field: Option<Field>,
    pub(super) timeline_skip: Option<Method>,
    pub(super) event_pause_skip_hooked: bool,
    pub(super) eps_open_param_field: Option<Field>,
    pub(super) eps_event_type_field: Option<Field>,
    pub(super) eps_curr_mode: Option<Method>,
    pub(super) eps_can_skip: Option<Method>,
    pub(super) eps_exit_conv_skip: Option<Method>,
    pub(super) char_get_kind_id: Option<Method>,
    pub(super) notify_light_switch: Option<Method>,
    pub(super) get_main_camera: Option<Method>,
    pub(super) go_get_component: Option<Method>,
    pub(super) set_render_output_id: Option<Method>,
    pub(super) char_get_position: Option<Method>,
    pub(super) char_set_position: Option<Method>,
    pub(super) char_set_rotation: Option<Method>,
    pub(super) body_set_rotation: Option<Method>,
    pub(super) body_warp: Option<Method>,
    pub(super) char_body_game_object: Option<Method>,
    pub(super) player_body_updater: Option<Method>,
    pub(super) ground_adsorber_field: Option<Field>,
    pub(super) player_get_state: Option<Method>,
    pub(super) player_set_ground: Option<Method>,
    pub(super) noclip_hooks_ready: bool,
    pub(super) transform_set_position: Option<Method>,
    pub(super) controller_warp: Option<Method>,
    pub(super) controller_get_enabled: Option<Method>,
    pub(super) controller_set_enabled: Option<Method>,
    pub(super) partner_list_field: Option<Field>,
    pub(super) partner_list_count: Option<Method>,
    pub(super) partner_list_item: Option<Method>,
    pub(super) enemy_list_field: Option<Field>,
    pub(super) enemy_list_count: Option<Method>,
    pub(super) enemy_list_item: Option<Method>,
    pub(super) request_operation_stop: Option<Method>,
    pub(super) camera_get_view_proj: Option<Method>,
    pub(super) gui_get_open_close_data: Option<Method>,
    pub(super) gui_get_curr_active_input_level: Option<Method>,
    pub(super) gui_is_open: Option<Method>,
    pub(super) gui_is_mouse_pointer_disp: Option<Method>,
    pub(super) go_get_time_scale: Option<Method>,
    pub(super) go_set_time_scale: Option<Method>,
    pub(super) transform_get_local_scale: Option<Method>,
    pub(super) transform_set_local_scale: Option<Method>,
    pub(super) drop_item_field: Option<Field>,
    pub(super) get_gm_ashley_lantern: Option<Method>,
    pub(super) lantern_set_cur: Option<Method>,
    pub(super) lantern_update_display: Option<Method>,
    pub(super) enemy_get_body_scale: Option<Method>,
    pub(super) enemy_set_body_scale: Option<Method>,
    pub(super) hitpoint_set_default_hp: Option<Method>,
    pub(super) partner_get_is_kidnapped: Option<Method>,
    pub(super) partner_set_is_kidnapped: Option<Method>,
    pub(super) partner_set_is_caution_kidnap: Option<Method>,
    pub(super) partner_set_is_permit_kidnapped: Option<Method>,
    pub(super) partner_set_kidnapped_rate: Option<Method>,
    pub(super) partner_set_kidnapper_hash: Option<Method>,
    pub(super) motion_get_layer: Option<Method>,
    pub(super) layer_get_frame: Option<Method>,
    pub(super) layer_set_frame: Option<Method>,
    pub(super) layer_get_end_frame: Option<Method>,
    pub(super) layer_get_bank_id: Option<Method>,
    pub(super) layer_get_motion_id: Option<Method>,
    pub(super) chain_get_enabled: Option<Method>,
    pub(super) chain_set_enabled: Option<Method>,
    pub(super) behavior_set_enabled: Option<Method>,
    pub(super) body_player_look_at_field: Option<Field>,
    pub(super) player_look_at_req_field: Option<Field>,
    pub(super) look_at_req_type_field: Option<Field>,
    pub(super) look_at_req_pos_field: Option<Field>,
    pub(super) char_look_at_request: Option<Method>,
    pub(super) body_is_reject_grapple_field: Option<Field>,
    pub(super) userdata_danger_thresh_field: Option<Field>,
    pub(super) userdata_danger_hp_field: Option<Field>,
    pub(super) userdata_parry_param_field: Option<Field>,
    pub(super) parry_accept_time_field: Option<Field>,
    pub(super) parry_ignore_time_field: Option<Field>,
    pub(super) enemy_wince_unit_field: Option<Field>,
    pub(super) enemy_stopping_unit_field: Option<Field>,
    pub(super) resist_max_field: Option<Field>,
    pub(super) resist_cur_field: Option<Field>,
    pub(super) cc_get_jump: Option<Method>,
    pub(super) cc_set_jump: Option<Method>,
    pub(super) cc_get_gravity_dir: Option<Method>,
    pub(super) cc_set_gravity_dir: Option<Method>,
    pub(super) ground_adsorber_fall_limit_field: Option<Field>,
    pub(super) head_action_sign_field: Option<Field>,
    pub(super) sign_is_enable_parry: Option<Method>,
    pub(super) sign_get_parry_info: Option<Method>,
    pub(super) sign_get_avoid_info: Option<Method>,
    pub(super) sign_set_req_parry: Option<Method>,
    pub(super) sign_req_reserve_parry: Option<Method>,
    pub(super) sign_req_reserve_avoid: Option<Method>,
    pub(super) sign_info_is_enable_field: Option<Field>,
    pub(super) sign_info_accepting_field: Option<Field>,
    pub(super) sign_info_input_trigger_field: Option<Field>,
    pub(super) sign_info_req_action_field: Option<Field>,
    pub(super) sign_info_req_reserve_field: Option<Field>,
    pub(super) sign_info_just_timing_field: Option<Field>,
    pub(super) head_request_fatal: Option<Method>,
    pub(super) head_request_knife_fatal: Option<Method>,
    pub(super) head_request_stomp_fatal: Option<Method>,
    pub(super) body_get_motion_controller: Option<Method>,
    pub(super) motion_has_motion: Option<Method>,
    pub(super) mc_change_motion: Option<Method>,
    pub(super) enemy_get_wince_hash: Option<Method>,
    pub(super) enemy_get_stopping_hash: Option<Method>,
    pub(super) enemy_get_action_driver: Option<Method>,
    pub(super) enemy_ad_force_apply_action: Option<Method>,
    terrain_raycast: Option<TerrainRaycast>,
}

static ACTIVE_EVENT_PAUSE_SKIP_ADDR: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
static LAST_SKIPPED_OPEN_PARAM_ADDR: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

unsafe extern "C" fn pre_event_pause_skip_late_update(
    argc: std::ffi::c_int,
    argv: *mut *mut std::ffi::c_void,
    _arg_tys: *mut crate::abi::TypeDefinitionHandle,
    _ret_addr: u64,
) -> std::ffi::c_int {
    if argc >= 2 && !argv.is_null() {
        let this = unsafe { *argv.add(1) };
        if !this.is_null() {
            ACTIVE_EVENT_PAUSE_SKIP_ADDR.store(
                this.expose_provenance(),
                std::sync::atomic::Ordering::Release,
            );
        }
    }
    0 // REFRAMEWORK_HOOK_CALL_ORIGINAL
}

impl ConvenienceTargets {
    pub(super) fn resolve(api: Api) -> Self {
        let auto_save_pro_hooked = api
            .method(AUTO_SAVE_SETTING, c"get_SaveOnPro", c"System.Boolean", 0)
            .ok()
            .and_then(|method| api.add_hook(method, None, Some(post_save_on_pro), false))
            .is_some();
        if let Some(offset) = api
            .field(AUTO_SAVE_SETTING, c"_SaveOnPro", c"System.Boolean")
            .and_then(|field| api.field_offset_from_base(field))
        {
            set_auto_save_pro_field_offset(offset);
            for method_name in [c"onHitAutoSave", c"triggerProcess"] {
                if let Ok(method) = api.method(AUTO_SAVE_SETTING, method_name, c"System.Void", 0) {
                    let _ = api.add_hook(method, Some(pre_auto_save_setting), None, false);
                }
            }
        }

        let controller_ground_hooked = api
            .method(
                VIA_CHARACTER_CONTROLLER,
                c"get_Ground",
                c"System.Boolean",
                0,
            )
            .ok()
            .and_then(|method| {
                api.add_hook(
                    method,
                    Some(pre_character_controller_ground),
                    Some(post_character_controller_ground),
                    false,
                )
            })
            .is_some();
        let check_fall_hooked = api
            .method(PLAYER_BODY_UPDATER, c"checkFall", c"System.Boolean", 0)
            .ok()
            .and_then(|method| {
                api.add_hook(
                    method,
                    Some(pre_noclip_check_fall),
                    Some(post_noclip_blocked_check),
                    false,
                )
            })
            .is_some();
        let ground_adsorber_field = api.field(
            CHARACTER_BODY_UPDATER,
            c"<GroundAdsorber>k__BackingField",
            CHAINSAW_GROUND_ADSORBER,
        );
        let state_tags_hooked = (|| {
            let adsorber = ground_adsorber_field?;
            let ground = api.field(
                CHAINSAW_GROUND_ADSORBER,
                c"<Ground>k__BackingField",
                c"System.Boolean",
            )?;
            let method = api
                .method(
                    PLAYER_BODY_UPDATER,
                    c"updateStateTagStatus",
                    c"System.Void",
                    0,
                )
                .ok()?;
            hooks::init_noclip_ground_fields(api, adsorber, ground);
            api.add_hook(method, Some(pre_noclip_update_state_tags), None, false)
        })()
        .is_some();
        let adsorber_ground_hooked = api
            .method(
                CHAINSAW_GROUND_ADSORBER,
                c"checkGround",
                c"System.Boolean",
                1,
            )
            .ok()
            .and_then(|method| {
                api.add_hook(
                    method,
                    Some(hooks::pre_noclip_adsorber_check_ground),
                    Some(hooks::post_noclip_adsorber_check_ground),
                    false,
                )
            })
            .is_some();
        // Declining the terrain checks lets the native action update clear any pending
        // traversal request while ordinary locomotion and camera updates keep running.
        let terrain_actions_hooked = [
            (
                c"checkStepActionTerrain(chainsaw.PlayerDefine.State, System.Boolean)",
                2,
            ),
            (c"checkAutoTerrainAction", 0),
        ]
        .map(|(name, param_count)| {
            api.method(PLAYER_HEAD_UPDATER, name, c"System.Boolean", param_count)
                .ok()
                .and_then(|method| {
                    api.add_hook(
                        method,
                        Some(pre_noclip_check_terrain_action),
                        Some(post_noclip_blocked_check),
                        false,
                    )
                })
                .is_some()
        })
        .into_iter()
        .all(|hooked| hooked);

        if let Ok(check_fatal_target) = api
            .method(
                PLAYER_HEAD_UPDATER,
                c"checkFatalTarget(via.GameObject)",
                c"System.Boolean",
                1,
            )
            .or_else(|_| {
                api.method(
                    PLAYER_HEAD_UPDATER,
                    c"checkFatalTarget",
                    c"System.Boolean",
                    1,
                )
            })
        {
            let _ = api.add_hook(
                check_fatal_target,
                Some(pre_melee_on_demand),
                Some(post_melee_on_demand),
                false,
            );
        }

        if let Ok(check_target_type) = api
            .method(
                c"chainsaw.PlayerTargetSelector",
                c"checkTargetType(chainsaw.EnemyBaseContext, System.Boolean, System.Boolean)",
                c"chainsaw.PlayerTargetSelector.TargetType",
                3,
            )
            .or_else(|_| {
                api.method(
                    c"chainsaw.PlayerTargetSelector",
                    c"checkTargetType",
                    c"chainsaw.PlayerTargetSelector.TargetType",
                    3,
                )
            })
        {
            let _ = api.add_hook(
                check_target_type,
                Some(pre_melee_target_type),
                Some(post_melee_target_type),
                false,
            );
        }

        // Suppress managed keyboard, mouse button & GUI command queries while typing into overlay
        // text fields, capturing Esc, or clicking on the Trainer window (including Standby -> Focused).
        for (class_name, name, params) in [
            (VIA_KEYBOARD_DEVICE, c"isDown(via.hid.KeyboardKey)", 1),
            (VIA_KEYBOARD_DEVICE, c"isTrigger(via.hid.KeyboardKey)", 1),
            (VIA_KEYBOARD_DEVICE, c"isRelease(via.hid.KeyboardKey)", 1),
            (VIA_KEYBOARD_DEVICE, c"isRepeat(via.hid.KeyboardKey)", 1),
            (VIA_KEYBOARD_DEVICE, c"isChange(via.hid.KeyboardKey)", 1),
            (VIA_KEYBOARD_DEVICE, c"get_AnyKeyDown", 0),
            (VIA_KEYBOARD_DEVICE, c"get_AnyKeyTrigger", 0),
            (VIA_KEYBOARD_DEVICE, c"get_AnyKeyRelease", 0),
            (SHARE_HID_DEVICE, c"isDown(via.hid.KeyboardKey)", 1),
            (SHARE_HID_DEVICE, c"isTrigger(via.hid.KeyboardKey)", 1),
            (SHARE_HID_DEVICE, c"isRelease(via.hid.KeyboardKey)", 1),
            (SHARE_HID_DEVICE, c"isRepeat(via.hid.KeyboardKey)", 1),
            (SHARE_HID_DEVICE, c"isAnyInput(via.hid.KeyboardDevice)", 1),
        ] {
            if let Ok(method) = api.method(class_name, name, c"System.Boolean", params) {
                let _ = api.add_hook(method, None, Some(post_block_keyboard_bool), false);
            }
        }

        for (class_name, name, params) in [
            (VIA_MOUSE_DEVICE, c"isDown(via.hid.MouseButton)", 1),
            (VIA_MOUSE_DEVICE, c"isTrigger(via.hid.MouseButton)", 1),
            (VIA_MOUSE_DEVICE, c"isRelease(via.hid.MouseButton)", 1),
            (VIA_MOUSE_DEVICE, c"isRepeat(via.hid.MouseButton)", 1),
            (VIA_MOUSE_DEVICE, c"get_Button", 0),
            (VIA_MOUSE_DEVICE, c"get_ButtonDown", 0),
            (VIA_MOUSE_DEVICE, c"get_ButtonUp", 0),
            (VIA_MOUSE_DEVICE, c"get_ButtonRepeat", 0),
            (
                SHARE_HID_DEVICE,
                c"isDown(via.hid.MouseButton, share.CollectType)",
                2,
            ),
            (
                SHARE_HID_DEVICE,
                c"isTrigger(via.hid.MouseButton, share.CollectType)",
                2,
            ),
            (
                SHARE_HID_DEVICE,
                c"isRelease(via.hid.MouseButton, share.CollectType)",
                2,
            ),
            (
                SHARE_HID_DEVICE,
                c"isRepeat(via.hid.MouseButton, share.CollectType)",
                2,
            ),
            (SHARE_HID_DEVICE, c"get_MouseButtonDown", 0),
            (SHARE_HID_DEVICE, c"get_MouseButtonTrigger", 0),
            (SHARE_HID_DEVICE, c"get_MouseButtonRelease", 0),
            (SHARE_HID_DEVICE, c"get_MouseButtonRepeat", 0),
        ] {
            if let Some(method) = api.method_any_return(class_name, name, params) {
                let _ = api.add_hook(method, None, Some(post_block_mouse_button), false);
            }
        }

        for (class_name, name, params) in [
            (SHARE_HID_COMMAND, c"isDown(System.UInt32)", 1),
            (SHARE_HID_COMMAND, c"isTrigger(System.UInt32)", 1),
            (SHARE_HID_COMMAND, c"isRelease(System.UInt32)", 1),
            (
                GUI_INPUT_MANAGER,
                c"isTrigger(chainsaw.GuiCommandType, System.Boolean)",
                2,
            ),
            (
                GUI_INPUT_MANAGER,
                c"isTrigger(chainsaw.GuiExtraCommandType)",
                1,
            ),
            (GUI_INPUT_MANAGER, c"isDown(chainsaw.GuiCommandType)", 1),
            (GUI_INPUT_MANAGER, c"isRelease(chainsaw.GuiCommandType)", 1),
        ] {
            if let Ok(method) = api.method(class_name, name, c"System.Boolean", params) {
                let _ = api.add_hook(method, None, Some(post_block_gui_or_command_input), false);
            }
        }

        let event_pause_skip_hooked = api
            .method(
                c"chainsaw.EventPauseSkipGuiBehavior",
                c"lateUpdateOnActive",
                c"System.Void",
                0,
            )
            .ok()
            .and_then(|method| {
                api.add_hook(method, Some(pre_event_pause_skip_late_update), None, false)
            })
            .is_some();

        Self {
            save_args_ctor: api
                .method(GAME_SAVE_REQUEST_ARGS, c".ctor", c"System.Void", 0)
                .ok(),
            request_save_flow: api
                .method(
                    SAVE_DATA_MANAGER,
                    c"requestStartSaveGameDataFlow(System.Int32, share.GameSaveRequestArgs)",
                    c"System.Void",
                    2,
                )
                .ok(),
            auto_save_pro_hooked,
            timeline_list_field: api.field(
                TIMELINE_EVENT_MANAGER,
                c"_PlayerInfoList",
                TIMELINE_PLAYER_INFO_LIST,
            ),
            timeline_list_count: api
                .method(TIMELINE_PLAYER_INFO_LIST, c"get_Count", c"System.Int32", 0)
                .ok(),
            timeline_list_item: api
                .method(
                    TIMELINE_PLAYER_INFO_LIST,
                    c"get_Item",
                    TIMELINE_PLAYER_INFO,
                    1,
                )
                .ok(),
            timeline_get_flow_no: api
                .method(TIMELINE_PLAYER_INFO, c"get_FlowNo", c"System.Int32", 0)
                .ok(),
            timeline_identifier_field: api.field(
                c"chainsaw.AppEventPlayerInfo",
                c"_Identifier",
                c"chainsaw.AppEventDefine.Identifier",
            ),
            timeline_id_value_field: api.field(
                c"chainsaw.AppEventDefine.Identifier",
                c"_ID",
                c"System.UInt16",
            ),
            timeline_skip: api
                .method(
                    TIMELINE_EVENT_MANAGER,
                    c"skipTimelineEvent(System.Object, System.Int32, System.Action, System.Action)",
                    c"System.Boolean",
                    4,
                )
                .ok(),
            event_pause_skip_hooked,
            eps_open_param_field: api.field(
                c"chainsaw.EventPauseSkipGuiBehavior",
                c"_OpenParam",
                c"chainsaw.EventPauseSkipGuiBehavior.OpenParam",
            ),
            eps_event_type_field: api.field(
                c"chainsaw.EventPauseSkipGuiBehavior.OpenParam",
                c"eventType",
                c"chainsaw.EventPauseSkipGuiBehavior.EventType",
            ),
            eps_curr_mode: api
                .method(
                    c"chainsaw.EventPauseSkipGuiBehavior",
                    c"get_CurrMode",
                    c"chainsaw.EventPauseSkipGuiBehavior.ModeType",
                    0,
                )
                .ok(),
            eps_can_skip: api
                .method(
                    c"chainsaw.EventPauseSkipGuiBehavior",
                    c"canSkip",
                    c"System.Boolean",
                    0,
                )
                .ok(),
            eps_exit_conv_skip: api
                .method(
                    c"chainsaw.EventPauseSkipGuiBehavior",
                    c"exitConvSkip",
                    c"System.Boolean",
                    0,
                )
                .ok(),
            char_get_kind_id: api
                .method(
                    CHARACTER_CONTEXT,
                    c"get_KindID",
                    c"chainsaw.CharacterKindID",
                    0,
                )
                .ok(),
            notify_light_switch: api
                .method(
                    LIGHT_SWITCH_ZONE_MANAGER,
                    c"notifyLightSwitch(chainsaw.CharacterKindID, System.Boolean)",
                    c"System.Void",
                    2,
                )
                .ok(),
            get_main_camera: api
                .method(CAMERA_SYSTEM, c"get_MainCamera", VIA_GAME_OBJECT, 0)
                .ok(),
            go_get_component: api
                .method(
                    VIA_GAME_OBJECT,
                    c"getComponent(System.Type)",
                    c"via.Component",
                    1,
                )
                .ok(),
            set_render_output_id: api
                .method(
                    VIA_RENDER_OUTPUT,
                    c"set_RenderOutputID(via.render.RenderOutputID)",
                    c"System.Void",
                    1,
                )
                .ok(),
            char_get_position: api
                .method(CHARACTER_CONTEXT, c"get_Position", c"via.vec3", 0)
                .ok(),
            char_set_position: api
                .method(
                    CHARACTER_CONTEXT,
                    c"set_Position(via.vec3)",
                    c"System.Void",
                    1,
                )
                .ok(),
            char_set_rotation: api
                .method(
                    CHARACTER_CONTEXT,
                    c"set_Rotation(via.Quaternion)",
                    c"System.Void",
                    1,
                )
                .or_else(|_| api.method(CHARACTER_CONTEXT, c"set_Rotation", c"System.Void", 1))
                .ok(),
            body_set_rotation: api
                .method(
                    CHARACTER_BODY_UPDATER,
                    c"set_Rotation(via.Quaternion)",
                    c"System.Void",
                    1,
                )
                .or_else(|_| {
                    api.method(CHARACTER_BODY_UPDATER, c"set_Rotation", c"System.Void", 1)
                })
                .ok(),
            body_warp: api
                .method(
                    CHARACTER_BODY_UPDATER,
                    c"warp(via.vec3, via.Quaternion)",
                    c"System.Void",
                    2,
                )
                .or_else(|_| api.method(CHARACTER_BODY_UPDATER, c"warp", c"System.Void", 2))
                .ok(),
            char_body_game_object: api
                .method(CHARACTER_CONTEXT, c"get_BodyGameObject", VIA_GAME_OBJECT, 0)
                .ok(),
            player_body_updater: api
                .method(PLAYER_BASE_CONTEXT, c"get_BodyUpdater", CHARACTER_BODY_UPDATER, 0)
                .ok(),
            ground_adsorber_field,
            player_get_state: api
                .method(
                    PLAYER_BASE_CONTEXT,
                    c"get_State",
                    c"chainsaw.PlayerDefine.State",
                    0,
                )
                .ok(),
            player_set_ground: api
                .method(PLAYER_BASE_CONTEXT, c"set_IsGround", c"System.Void", 1)
                .ok(),
            noclip_hooks_ready: controller_ground_hooked
                && check_fall_hooked
                && state_tags_hooked
                && adsorber_ground_hooked
                && terrain_actions_hooked,
            transform_set_position: api
                .method(VIA_TRANSFORM, c"set_Position(via.vec3)", c"System.Void", 1)
                .ok(),
            controller_warp: api
                .method(VIA_CHARACTER_CONTROLLER, c"warp", c"System.Void", 0)
                .ok(),
            controller_get_enabled: api
                .method(VIA_CHARACTER_CONTROLLER, c"get_Enabled", c"System.Boolean", 0)
                .ok(),
            controller_set_enabled: api
                .method(VIA_CHARACTER_CONTROLLER, c"set_Enabled", c"System.Void", 1)
                .ok(),
            partner_list_field: api.field(
                CHARACTER_MANAGER,
                c"<PartnerContextList>k__BackingField",
                CHARACTER_CONTEXT_LIST,
            ),
            partner_list_count: api
                .method(CHARACTER_CONTEXT_LIST, c"get_Count", c"System.Int32", 0)
                .ok(),
            partner_list_item: api
                .method(CHARACTER_CONTEXT_LIST, c"get_Item", CHARACTER_CONTEXT, 1)
                .ok(),
            enemy_list_field: api.field(
                CHARACTER_MANAGER,
                c"<EnemyContextList>k__BackingField",
                ENEMY_CONTEXT_LIST,
            ),
            enemy_list_count: api
                .method(ENEMY_CONTEXT_LIST, c"get_Count", c"System.Int32", 0)
                .ok(),
            enemy_list_item: api.method_any_return(ENEMY_CONTEXT_LIST, c"get_Item", 1),
            request_operation_stop: api
                .method(
                    CHARACTER_MANAGER,
                    c"requestOperationStop(chainsaw.CharacterControlIndex, chainsaw.character.PauseLayer)",
                    c"System.Void",
                    2,
                )
                .ok(),
            camera_get_view_proj: api
                .method(VIA_CAMERA, c"get_ViewProjMatrix", c"via.mat4", 0)
                .ok(),
            gui_get_open_close_data: api
                .method(GUI_MANAGER, c"get_GuiOpenCloseData", PLAYER_GUI_OPEN_CLOSE_DATA, 0)
                .ok(),
            gui_get_curr_active_input_level: api
                .method(PLAYER_GUI_OPEN_CLOSE_DATA, c"get_CurrActiveInputevel", c"chainsaw.GuiInputLevel", 0)
                .ok(),
            gui_is_open: api
                .method(GUI_MANAGER, c"isOpenGui(chainsaw.GuiType, chainsaw.RenderOutputType)", c"System.Boolean", 2)
                .ok(),
            gui_is_mouse_pointer_disp: api
                .method(
                    GUI_MANAGER,
                    c"isMousePointerDispGui(chainsaw.RenderOutputType, via.hid.GamePadButton)",
                    c"System.Boolean",
                    2,
                )
                .ok(),
            go_get_time_scale: api
                .method(VIA_GAME_OBJECT, c"get_TimeScale", c"System.Single", 0)
                .ok(),
            go_set_time_scale: api
                .method(
                    VIA_GAME_OBJECT,
                    c"set_TimeScale(System.Single)",
                    c"System.Void",
                    1,
                )
                .or_else(|_| api.method(VIA_GAME_OBJECT, c"set_TimeScale", c"System.Void", 1))
                .ok(),
            transform_get_local_scale: api
                .method(VIA_TRANSFORM, c"get_LocalScale", c"via.vec3", 0)
                .ok(),
            transform_set_local_scale: api
                .method(VIA_TRANSFORM, c"set_LocalScale(via.vec3)", c"System.Void", 1)
                .or_else(|_| api.method(VIA_TRANSFORM, c"set_LocalScale", c"System.Void", 1))
                .ok(),
            drop_item_field: api.field(DROP_ITEM, c"_Item", ITEM),
            get_gm_ashley_lantern: api
                .method(
                    PLAYER_HEAD_UPDATER,
                    c"get_GmAshleyLantern",
                    GM_ASHLEY_LANTERN,
                    0,
                )
                .ok(),
            lantern_set_cur: api
                .method(
                    GM_ASHLEY_LANTERN,
                    c"setCurLantern(chainsaw.GmAshleyLantern.LanternType)",
                    c"System.Void",
                    1,
                )
                .or_else(|_| {
                    api.method(GM_ASHLEY_LANTERN, c"set_CurLantern", c"System.Void", 1)
                })
                .ok(),
            lantern_update_display: api
                .method(GM_ASHLEY_LANTERN, c"updateDisplay", c"System.Void", 0)
                .ok(),
            enemy_get_body_scale: api
                .method(ENEMY_BASE_CONTEXT, c"get_BodyScale", c"System.Single", 0)
                .ok(),
            enemy_set_body_scale: api
                .method(
                    ENEMY_BASE_CONTEXT,
                    c"set_BodyScale(System.Single)",
                    c"System.Void",
                    1,
                )
                .or_else(|_| api.method(ENEMY_BASE_CONTEXT, c"set_BodyScale", c"System.Void", 1))
                .ok(),
            hitpoint_set_default_hp: api
                .method(HIT_POINT, c"set_DefaultHitPoint(System.Int32)", c"System.Void", 1)
                .or_else(|_| api.method(HIT_POINT, c"set_DefaultHitPoint", c"System.Void", 1))
                .ok(),
            partner_get_is_kidnapped: api
                .method(PARTNER_BASE_CONTEXT, c"get_IsKidnapped", c"System.Boolean", 0)
                .ok(),
            partner_set_is_kidnapped: api
                .method(
                    PARTNER_BASE_CONTEXT,
                    c"set_IsKidnapped(System.Boolean)",
                    c"System.Void",
                    1,
                )
                .or_else(|_| {
                    api.method(PARTNER_BASE_CONTEXT, c"set_IsKidnapped", c"System.Void", 1)
                })
                .ok(),
            partner_set_is_caution_kidnap: api
                .method(
                    PARTNER_BASE_CONTEXT,
                    c"set_IsCautionKidnap(System.Boolean)",
                    c"System.Void",
                    1,
                )
                .or_else(|_| {
                    api.method(
                        PARTNER_BASE_CONTEXT,
                        c"set_IsCautionKidnap",
                        c"System.Void",
                        1,
                    )
                })
                .ok(),
            partner_set_is_permit_kidnapped: api
                .method(
                    PARTNER_BASE_CONTEXT,
                    c"set_IsPermitKidnapped(System.Boolean)",
                    c"System.Void",
                    1,
                )
                .or_else(|_| {
                    api.method(
                        PARTNER_BASE_CONTEXT,
                        c"set_IsPermitKidnapped",
                        c"System.Void",
                        1,
                    )
                })
                .ok(),
            partner_set_kidnapped_rate: api
                .method(
                    PARTNER_BASE_CONTEXT,
                    c"set_KidnappedRate(System.Single)",
                    c"System.Void",
                    1,
                )
                .or_else(|_| {
                    api.method(
                        PARTNER_BASE_CONTEXT,
                        c"set_KidnappedRate",
                        c"System.Void",
                        1,
                    )
                })
                .ok(),
            partner_set_kidnapper_hash: api
                .method(
                    PARTNER_BASE_CONTEXT,
                    c"set_KidnapperHeadHash(System.UInt32)",
                    c"System.Void",
                    1,
                )
                .or_else(|_| {
                    api.method(
                        PARTNER_BASE_CONTEXT,
                        c"set_KidnapperHeadHash",
                        c"System.Void",
                        1,
                    )
                })
                .ok(),
            motion_get_layer: api
                .method(
                    VIA_MOTION,
                    c"getLayer(System.UInt32)",
                    VIA_MOTION_TREE_LAYER,
                    1,
                )
                .or_else(|_| api.method(VIA_MOTION, c"getLayer", VIA_MOTION_TREE_LAYER, 1))
                .ok(),
            layer_get_frame: api
                .method(VIA_MOTION_TREE_LAYER, c"get_Frame", c"System.Single", 0)
                .ok(),
            layer_set_frame: api
                .method(
                    VIA_MOTION_TREE_LAYER,
                    c"set_Frame(System.Single)",
                    c"System.Void",
                    1,
                )
                .or_else(|_| api.method(VIA_MOTION_TREE_LAYER, c"set_Frame", c"System.Void", 1))
                .ok(),
            layer_get_end_frame: api
                .method(VIA_MOTION_TREE_LAYER, c"get_EndFrame", c"System.Single", 0)
                .ok(),
            layer_get_bank_id: api
                .method(
                    VIA_MOTION_TREE_LAYER,
                    c"get_MotionBankID",
                    c"System.UInt32",
                    0,
                )
                .ok(),
            layer_get_motion_id: api
                .method(VIA_MOTION_TREE_LAYER, c"get_MotionID", c"System.UInt32", 0)
                .ok(),
            chain_get_enabled: api
                .method(VIA_MOTION_CHAIN, c"get_Enabled", c"System.Boolean", 0)
                .ok(),
            chain_set_enabled: api
                .method(
                    VIA_MOTION_CHAIN,
                    c"set_Enabled(System.Boolean)",
                    c"System.Void",
                    1,
                )
                .or_else(|_| api.method(VIA_MOTION_CHAIN, c"set_Enabled", c"System.Void", 1))
                .ok(),
            behavior_set_enabled: api
                .method(
                    VIA_BEHAVIOR,
                    c"set_Enabled(System.Boolean)",
                    c"System.Void",
                    1,
                )
                .or_else(|_| api.method(VIA_BEHAVIOR, c"set_Enabled", c"System.Void", 1))
                .ok(),
            body_player_look_at_field: api.field(
                PLAYER_BODY_UPDATER,
                c"<PlayerLookAt>k__BackingField",
                PLAYER_LOOK_AT,
            ),
            player_look_at_req_field: api.field(
                PLAYER_LOOK_AT,
                c"_LookAtRequest",
                LOOK_AT_REQUEST,
            ),
            look_at_req_type_field: api.field(
                LOOK_AT_REQUEST,
                c"<Type>k__BackingField",
                c"chainsaw.LookAtRequest.RequestType",
            ),
            look_at_req_pos_field: api.field(
                LOOK_AT_REQUEST,
                c"<Position>k__BackingField",
                c"via.vec3",
            ),
            char_look_at_request: api
                .method(
                    CHARACTER_LOOK_AT,
                    c"requestLookAt(chainsaw.LookAtRequest, System.Boolean)",
                    c"System.Void",
                    2,
                )
                .or_else(|_| api.method(CHARACTER_LOOK_AT, c"requestLookAt", c"System.Void", 2))
                .ok(),
            body_is_reject_grapple_field: api.field(
                PLAYER_BODY_UPDATER,
                c"_IsRejectGrapple",
                c"System.Boolean",
            ),
            userdata_danger_thresh_field: api.field(
                PLAYER_COMMON_USERDATA,
                c"_DangerThreshold",
                c"System.Single",
            ),
            userdata_danger_hp_field: api.field(
                PLAYER_COMMON_USERDATA,
                c"_DangerThresholdHitPoint",
                c"System.Int32",
            ),
            userdata_parry_param_field: api.field(
                PLAYER_COMMON_USERDATA,
                c"_ParryParam",
                PLAYER_COMMON_PARRY,
            ),
            parry_accept_time_field: api.field(
                PLAYER_COMMON_PARRY,
                c"_ParryAcceptTime",
                c"System.Single",
            ),
            parry_ignore_time_field: api.field(
                PLAYER_COMMON_PARRY,
                c"_IgnoreParryTime",
                c"System.Single",
            ),
            enemy_wince_unit_field: api.field(
                ENEMY_HEAD_UPDATER,
                c"<WinceResistUnit>k__BackingField",
                RESIST_UNIT,
            ),
            enemy_stopping_unit_field: api.field(
                ENEMY_HEAD_UPDATER,
                c"<StoppingResistUnit>k__BackingField",
                RESIST_UNIT,
            ),
            resist_max_field: api.field(
                RESIST_UNIT,
                c"<ResistMax>k__BackingField",
                c"System.Single",
            ),
            resist_cur_field: api.field(
                RESIST_UNIT,
                c"<Resist>k__BackingField",
                c"System.Single",
            ),
            cc_get_jump: api
                .method(VIA_CHARACTER_CONTROLLER, c"get_Jump", c"System.Boolean", 0)
                .ok(),
            cc_set_jump: api
                .method(
                    VIA_CHARACTER_CONTROLLER,
                    c"set_Jump(System.Boolean)",
                    c"System.Void",
                    1,
                )
                .or_else(|_| api.method(VIA_CHARACTER_CONTROLLER, c"set_Jump", c"System.Void", 1))
                .ok(),
            cc_get_gravity_dir: api
                .method(
                    VIA_CHARACTER_CONTROLLER,
                    c"get_GravityDirection",
                    c"via.vec3",
                    0,
                )
                .ok(),
            cc_set_gravity_dir: api
                .method(
                    VIA_CHARACTER_CONTROLLER,
                    c"set_GravityDirection(via.vec3)",
                    c"System.Void",
                    1,
                )
                .or_else(|_| {
                    api.method(
                        VIA_CHARACTER_CONTROLLER,
                        c"set_GravityDirection",
                        c"System.Void",
                        1,
                    )
                })
                .ok(),
            ground_adsorber_fall_limit_field: api.field(
                CHAINSAW_GROUND_ADSORBER,
                c"_FallLimitHeight",
                c"System.Single",
            ),
            head_action_sign_field: api.field(
                PLAYER_HEAD_UPDATER,
                c"<ActionSignDriver>k__BackingField",
                c"chainsaw.PlayerHeadActionSign",
            ),
            sign_is_enable_parry: api
                .method(
                    c"chainsaw.PlayerHeadActionSign",
                    c"get_IsEnableParry",
                    c"System.Boolean",
                    0,
                )
                .ok(),
            sign_get_parry_info: api
                .method(
                    c"chainsaw.PlayerHeadActionSign",
                    c"get_ParryInfo",
                    c"chainsaw.PlayerHeadActionSign.Parry",
                    0,
                )
                .ok(),
            sign_get_avoid_info: api
                .method(
                    c"chainsaw.PlayerHeadActionSign",
                    c"get_AvoidInfo",
                    c"chainsaw.PlayerHeadActionSign.Avoid",
                    0,
                )
                .ok(),
            sign_set_req_parry: api
                .method(
                    c"chainsaw.PlayerHeadActionSign",
                    c"set_RequestParryAction(System.Boolean)",
                    c"System.Void",
                    1,
                )
                .or_else(|_| {
                    api.method(
                        c"chainsaw.PlayerHeadActionSign",
                        c"set_RequestParryAction",
                        c"System.Void",
                        1,
                    )
                })
                .ok(),
            sign_req_reserve_parry: api
                .method(
                    c"chainsaw.PlayerHeadActionSign",
                    c"requestReserveParry",
                    c"System.Void",
                    0,
                )
                .ok(),
            sign_req_reserve_avoid: api
                .method(
                    c"chainsaw.PlayerHeadActionSign",
                    c"requestReserveAvoid",
                    c"System.Void",
                    0,
                )
                .ok(),
            sign_info_is_enable_field: api.field(
                c"chainsaw.PlayerHeadActionSign.Info",
                c"<IsEnable>k__BackingField",
                c"System.Boolean",
            ),
            sign_info_accepting_field: api.field(
                c"chainsaw.PlayerHeadActionSign.Info",
                c"<Accepting>k__BackingField",
                c"System.Boolean",
            ),
            sign_info_input_trigger_field: api.field(
                c"chainsaw.PlayerHeadActionSign.Info",
                c"<InputTrigger>k__BackingField",
                c"System.Boolean",
            ),
            sign_info_req_action_field: api.field(
                c"chainsaw.PlayerHeadActionSign.Info",
                c"<RequestAction>k__BackingField",
                c"System.Boolean",
            ),
            sign_info_req_reserve_field: api.field(
                c"chainsaw.PlayerHeadActionSign.Info",
                c"<RequestReserve>k__BackingField",
                c"System.Boolean",
            ),
            sign_info_just_timing_field: api.field(
                c"chainsaw.PlayerHeadActionSign.Info",
                c"<JustTiming>k__BackingField",
                c"System.Boolean",
            ),
            head_request_fatal: api
                .method(PLAYER_HEAD_UPDATER, c"requestFatal", c"System.Boolean", 0)
                .ok(),
            head_request_knife_fatal: api
                .method(
                    PLAYER_HEAD_UPDATER,
                    c"requestKnifeFatal",
                    c"System.Boolean",
                    0,
                )
                .ok(),
            head_request_stomp_fatal: api
                .method(
                    PLAYER_HEAD_UPDATER,
                    c"requestStompFatal",
                    c"System.Boolean",
                    0,
                )
                .ok(),
            body_get_motion_controller: api
                .method(
                    c"chainsaw.CharacterBodyUpdater",
                    c"get_MotionController",
                    c"chainsaw.MotionController",
                    0,
                )
                .ok(),
            motion_has_motion: api
                .method(
                    VIA_MOTION,
                    c"hasMotion(System.UInt32, System.UInt32)",
                    c"System.Boolean",
                    2,
                )
                .or_else(|_| api.method(VIA_MOTION, c"hasMotion", c"System.Boolean", 2))
                .ok(),
            mc_change_motion: api
                .method(
                    c"chainsaw.MotionController",
                    c"changeMotion(System.Int32, System.UInt32, System.UInt32, System.Single)",
                    c"System.Void",
                    4,
                )
                .or_else(|_| {
                    api.method(
                        c"chainsaw.MotionController",
                        c"changeMotion",
                        c"System.Void",
                        4,
                    )
                })
                .ok(),
            enemy_get_wince_hash: api
                .method(
                    ENEMY_HEAD_UPDATER,
                    c"getWinceActionHash",
                    c"System.UInt32",
                    0,
                )
                .or_else(|_| {
                    api.method(
                        c"chainsaw.Ch1c0HeadUpdaterCommon",
                        c"getWinceActionHash",
                        c"System.UInt32",
                        0,
                    )
                })
                .ok(),
            enemy_get_stopping_hash: api
                .method(
                    ENEMY_HEAD_UPDATER,
                    c"getStoppingActionHash(System.Boolean)",
                    c"System.UInt32",
                    1,
                )
                .or_else(|_| {
                    api.method(
                        c"chainsaw.Ch1c0HeadUpdaterCommon",
                        c"getStoppingActionHash(System.Boolean)",
                        c"System.UInt32",
                        1,
                    )
                })
                .ok(),
            enemy_get_action_driver: api
                .method(
                    ENEMY_HEAD_UPDATER,
                    c"get_ActionDriver",
                    c"chainsaw.CharacterHeadActionDriver",
                    0,
                )
                .or_else(|_| {
                    api.method(
                        c"chainsaw.CharacterHeadUpdater",
                        c"get_ActionDriver",
                        c"chainsaw.CharacterHeadActionDriver",
                        0,
                    )
                })
                .ok(),
            enemy_ad_force_apply_action: api
                .method(
                    c"chainsaw.EnemyHeadActionDriver",
                    c"forceApplyAction(System.UInt32, System.Boolean)",
                    c"System.Boolean",
                    2,
                )
                .ok(),
            terrain_raycast: TerrainRaycast::resolve(api).inspect_err(|name| {
                api.log_str(&format!("Terrain raycast SDK lookup failed: {}", name.to_string_lossy()));
            }).ok(),
        }
    }

    pub(super) fn lantern_available(&self) -> bool {
        self.get_gm_ashley_lantern.is_some() && self.lantern_set_cur.is_some()
    }

    pub(super) fn quick_save_available(&self) -> bool {
        self.request_save_flow.is_some()
    }

    pub(super) fn skip_cutscenes_available(&self) -> bool {
        let has_id = self.timeline_get_flow_no.is_some()
            || (self.timeline_identifier_field.is_some() && self.timeline_id_value_field.is_some());
        self.timeline_list_field.is_some()
            && self.timeline_list_count.is_some()
            && self.timeline_list_item.is_some()
            && has_id
            && self.timeline_skip.is_some()
    }

    pub(super) fn skip_comms_available(&self) -> bool {
        self.event_pause_skip_hooked
            && self.eps_open_param_field.is_some()
            && self.eps_event_type_field.is_some()
            && self.eps_can_skip.is_some()
            && self.eps_exit_conv_skip.is_some()
    }

    pub(super) fn flashlight_available(&self) -> bool {
        self.char_get_kind_id.is_some() && self.notify_light_switch.is_some()
    }

    pub(super) fn hide_ui_available(&self) -> bool {
        self.get_main_camera.is_some()
            && self.go_get_component.is_some()
            && self.set_render_output_id.is_some()
    }

    pub(super) fn teleport_available(&self) -> bool {
        self.char_get_position.is_some()
            && self.char_body_game_object.is_some()
            && self.go_get_component.is_some()
            && self.transform_set_position.is_some()
    }

    pub(super) fn terrain_raycast_available(&self) -> bool {
        self.terrain_raycast.is_some()
    }

    pub(super) fn teleport_partner_available(&self) -> bool {
        self.teleport_available() && self.partner_available()
    }

    pub(super) fn partner_available(&self) -> bool {
        self.partner_list_field.is_some()
            && self.partner_list_count.is_some()
            && self.partner_list_item.is_some()
    }

    pub(super) fn enemies_available(&self) -> bool {
        self.enemy_list_field.is_some()
            && self.enemy_list_count.is_some()
            && self.enemy_list_item.is_some()
    }
}

impl Game {
    pub(super) fn apply_game_speed(
        &self,
        api: Api,
        state: &mut GameState,
        target_speed: f32,
        snapshot: &mut Snapshot,
    ) {
        let (Some(getter), Some(setter)) =
            (self.world.get_global_speed, self.world.set_global_speed)
        else {
            return;
        };

        let is_default = (target_speed - DEFAULT_SPEED).abs() <= 0.001;
        let needs_restore = state
            .last_game_speed
            .is_some_and(|prev| (prev - DEFAULT_SPEED).abs() > 0.001);
        if (!is_default || needs_restore) && api.set_static_float(setter, target_speed).is_some() {
            state.last_game_speed = Some(target_speed);
        }
        snapshot.game_speed = api.static_float(getter);
    }

    pub(super) fn process_progression(
        &self,
        api: Api,
        state: &mut GameState,
        settings: &CheatSettings,
        actions: &ActionRequests,
        snapshot: &mut Snapshot,
    ) {
        self.process_game_clock(api, state, settings, actions, snapshot);
        self.process_campaign(api, settings, actions, snapshot);
        self.process_game_rank(api, state, settings, actions, snapshot);
        self.process_kill_count(api, actions, snapshot);
        if actions.unlock_all_bonuses {
            self.unlock_all_bonuses(api);
        }
    }

    pub(super) fn process_game_clock(
        &self,
        api: Api,
        state: &mut GameState,
        settings: &CheatSettings,
        actions: &ActionRequests,
        snapshot: &mut Snapshot,
    ) {
        let Some(clock) = api.singleton(GAME_CLOCK) else {
            return;
        };
        let Some(get_actual) = self.progression.clock_actual_playing else {
            return;
        };
        let Some(mut actual_us) = api.u64(get_actual, clock) else {
            return;
        };

        let explicit_target_us = actions
            .set_play_time_secs
            .map(|secs| secs.min(MAX_PLAY_TIME_SECS) * MICROSECONDS_PER_SECOND)
            .or_else(|| {
                (actions.add_play_time_secs != 0).then(|| {
                    let cur_secs = (actual_us / MICROSECONDS_PER_SECOND) as i64;
                    let next_secs = cur_secs
                        .saturating_add(actions.add_play_time_secs)
                        .clamp(0, MAX_PLAY_TIME_SECS as i64)
                        as u64;
                    next_secs * MICROSECONDS_PER_SECOND
                })
            });

        let target_us = if let Some(explicit) = explicit_target_us {
            if settings.freeze_game_clock {
                state.frozen_play_time_us = Some(explicit);
            }
            Some(explicit)
        } else if settings.freeze_game_clock {
            let frozen = *state.frozen_play_time_us.get_or_insert(actual_us);
            Some(frozen)
        } else {
            state.frozen_play_time_us = None;
            None
        };

        if let Some(desired_us) = target_us
            && let (Some(get_demo), Some(get_inv), Some(get_pause), Some(set_elapsed)) = (
                self.progression.clock_demo_spending,
                self.progression.clock_inventory_spending,
                self.progression.clock_pause_spending,
                self.progression.clock_set_elapsed,
            )
            && let (Some(demo), Some(inv), Some(pause)) = (
                api.u64(get_demo, clock),
                api.u64(get_inv, clock),
                api.u64(get_pause, clock),
            )
        {
            let total_elapsed = desired_us
                .saturating_add(demo)
                .saturating_add(inv)
                .saturating_add(pause);
            if api.set_u64(set_elapsed, clock, total_elapsed).is_some()
                && let Some(updated) = api.u64(get_actual, clock)
            {
                actual_us = updated;
            }
        }

        snapshot.play_time_secs = Some(actual_us / MICROSECONDS_PER_SECOND);
    }

    pub(super) fn process_campaign(
        &self,
        api: Api,
        settings: &CheatSettings,
        actions: &ActionRequests,
        snapshot: &mut Snapshot,
    ) {
        let Some(campaign) = api.singleton(CAMPAIGN_MANAGER) else {
            return;
        };

        if let Some(get_saves) = self.progression.get_save_count {
            let mut saves = api.integer(get_saves, campaign);
            let target = if settings.lock_save_count_zero {
                Some(0)
            } else {
                actions.set_save_count.map(|v| v.clamp(0, 99_999))
            };
            if let Some(target) = target
                && saves != Some(target)
                && let Some(set_saves) = self.progression.set_save_count
                && api.set_integer(set_saves, campaign, target).is_some()
            {
                saves = api.integer(get_saves, campaign);
            }
            snapshot.save_count = saves;
        }

        if let Some(get_diff) = self.progression.get_difficulty {
            let mut diff = api.integer(get_diff, campaign);
            if let Some(target_diff) = actions.set_difficulty
                && matches!(
                    target_diff,
                    DIFFICULTY_ASSISTED
                        | DIFFICULTY_STANDARD
                        | DIFFICULTY_HARDCORE
                        | DIFFICULTY_PROFESSIONAL
                )
            {
                if let Some(setter) = self.progression.set_difficulty {
                    let _ = api.set_integer(setter, campaign, target_diff);
                }
                if api.integer(get_diff, campaign) != Some(target_diff)
                    && let Some(setter) = self.progression.set_current_difficulty
                {
                    let _ = api.set_integer(setter, campaign, target_diff);
                }
                diff = api.integer(get_diff, campaign);
            }
            snapshot.difficulty = diff;
        }
    }

    pub(super) fn process_game_rank(
        &self,
        api: Api,
        state: &mut GameState,
        settings: &CheatSettings,
        actions: &ActionRequests,
        snapshot: &mut Snapshot,
    ) {
        let Some(rank_sys) = api.singleton(GAME_RANK_SYSTEM) else {
            return;
        };
        let Some(get_rank) = self.progression.get_game_rank else {
            return;
        };

        let mut rank = api.integer(get_rank, rank_sys);
        if settings.lock_game_rank {
            if let Some(set_fix) = self.progression.set_rank_point_fix {
                let _ = api.set_bool(set_fix, rank_sys, true);
                state.last_rank_locked = Some(true);
            }
            if rank != Some(settings.target_game_rank)
                && let Some(set_rank) = self.progression.set_game_rank
                && api
                    .set_integer(set_rank, rank_sys, settings.target_game_rank)
                    .is_some()
            {
                rank = api.integer(get_rank, rank_sys);
            }
        } else if state.last_rank_locked == Some(true) {
            if let Some(set_fix) = self.progression.set_rank_point_fix {
                let _ = api.set_bool(set_fix, rank_sys, false);
            }
            state.last_rank_locked = Some(false);
        }

        if let Some(ap) = actions.set_action_point
            && let Some(set_ap) = self.progression.set_action_point
        {
            let _ = api.set_float(set_ap, rank_sys, ap.clamp(-50_000.0, 50_000.0));
        }
        if let Some(ip) = actions.set_item_point
            && let Some(set_ip) = self.progression.set_item_point
        {
            let _ = api.set_float(set_ip, rank_sys, ip.clamp(-50_000.0, 50_000.0));
        }

        snapshot.game_rank = rank;
        snapshot.rank_action_point = self
            .progression
            .get_action_point
            .and_then(|method| api.float(method, rank_sys));
        snapshot.rank_item_point = self
            .progression
            .get_item_point
            .and_then(|method| api.float(method, rank_sys));
    }

    pub(super) fn process_kill_count(
        &self,
        api: Api,
        actions: &ActionRequests,
        snapshot: &mut Snapshot,
    ) {
        let Some(stats_mgr) = api.singleton(GAME_STATS_MANAGER) else {
            return;
        };

        if let Some(target_kills) = actions.set_kill_count
            && let (Some(get_ongoing), Some(get_kill)) = (
                self.progression.get_ongoing_stats,
                self.progression.ongoing_get_kill,
            )
            && let Some(ongoing) = api.object(get_ongoing, stats_mgr)
            && let Some(kill_elem) = api.object(get_kill, ongoing)
        {
            let clamped = target_kills.clamp(0, 999_999);
            if let Some(setter) = self.progression.kill_set_count {
                let _ = api.set_integer(setter, kill_elem, clamped);
            }
            if let Some(field) = self.progression.kill_count_field {
                let _ = api.set_i32_field(field, kill_elem, clamped);
            }
        }

        snapshot.kill_count = self
            .progression
            .get_kill_count
            .and_then(|method| api.integer(method, stats_mgr))
            .or_else(|| {
                let ongoing = api.object(self.progression.get_ongoing_stats?, stats_mgr)?;
                let kill_elem = api.object(self.progression.ongoing_get_kill?, ongoing)?;
                api.integer(self.progression.kill_get_count?, kill_elem)
            });
    }

    pub(super) fn unlock_all_bonuses(&self, api: Api) {
        let (Some(records), Some(list_field), Some(get_len), Some(get_elem), Some(set_unlock)) = (
            api.singleton(GAME_RECORD_MANAGER),
            self.progression.ex_shop_data_list_field,
            self.progression.array_get_length,
            self.progression.ex_shop_array_get,
            self.progression.ex_shop_set_unlock,
        ) else {
            return;
        };
        let Some(array) = api.object_field(list_field, records) else {
            return;
        };
        let Some(len) = api.integer(get_len, array) else {
            return;
        };
        let mut unlocked = 0i32;
        for index in 0..len.max(0) {
            if let Some(entry) = api.object_with_i32(get_elem, array, index)
                && api.set_bool(set_unlock, entry, true).is_some()
            {
                unlocked += 1;
            }
        }
        api.log_str(&format!(
            "Unlock all bonuses completed ({unlocked}/{len} ExShopData entries)."
        ));
    }

    pub(super) fn process_global_convenience(
        &self,
        api: Api,
        state: &mut GameState,
        settings: &CheatSettings,
        actions: &ActionRequests,
    ) {
        if let Some(slot) = actions.quick_save_slot {
            self.trigger_quick_save(api, slot);
        }
        if settings.auto_skip_cutscenes || actions.skip_cutscene_now {
            self.skip_active_cutscenes(api);
        }
        if settings.auto_skip_comms || actions.skip_comms_now {
            self.skip_active_comms(api, actions.skip_comms_now);
        }
        if is_blocking_game_keyboard()
            && let Some(op_stop) = self.convenience.request_operation_stop
            && let Some(manager) = api.singleton(CHARACTER_MANAGER)
        {
            // CharacterControlIndex::Player_1 = 0, PauseLayer::Self = 1.
            let _ = api.call_i32_i32(op_stop, manager, 0, 1);
        }
        self.apply_hide_ui(api, state, settings.hide_ui);
        self.apply_pause_menu_blackout(api, state, settings.blackout_pause_menu);
    }

    pub(super) fn trigger_quick_save(&self, api: Api, slot: i32) {
        let Some(request_save) = self.convenience.request_save_flow else {
            return;
        };
        let Some(save_mgr) = api.singleton(SAVE_DATA_MANAGER) else {
            return;
        };
        let Some(args) = api.create_instance(GAME_SAVE_REQUEST_ARGS) else {
            api.log(c"Quick save failed: could not allocate share.GameSaveRequestArgs.");
            return;
        };
        if let Some(ctor) = self.convenience.save_args_ctor {
            let _ = api.call_void(ctor, args);
        }
        let clamped_slot = slot.clamp(0, 19);
        if api
            .call_i32_object(request_save, save_mgr, clamped_slot, args)
            .is_some()
        {
            api.log_str(&format!("Quick save requested for slot {clamped_slot}."));
        }
    }

    fn timeline_event_id(&self, api: Api, info: Object) -> Option<i32> {
        if let (Some(id_field), Some(val_field)) = (
            self.convenience.timeline_identifier_field,
            self.convenience.timeline_id_value_field,
        ) && let Some(identifier) = api.object_field(id_field, info)
            && let Some(event_id) = api.u16_field(val_field, identifier)
            && event_id != 0
        {
            return Some(i32::from(event_id));
        }
        self.convenience
            .timeline_get_flow_no
            .and_then(|get_flow| api.integer(get_flow, info))
            .filter(|&flow_no| flow_no != 0)
    }

    pub(super) fn is_timeline_event_active(&self, api: Api) -> bool {
        let (Some(manager), Some(list_field), Some(get_count), Some(get_item)) = (
            api.singleton(TIMELINE_EVENT_MANAGER),
            self.convenience.timeline_list_field,
            self.convenience.timeline_list_count,
            self.convenience.timeline_list_item,
        ) else {
            return false;
        };
        let Some(list) = api.object_field(list_field, manager) else {
            return false;
        };
        let Some(count) = api.integer(get_count, list) else {
            return false;
        };
        for index in 0..count.clamp(0, 64) {
            if let Some(info) = api.object_with_i32(get_item, list, index)
                && self.timeline_event_id(api, info).is_some()
            {
                return true;
            }
        }
        false
    }

    pub(super) fn skip_active_cutscenes(&self, api: Api) {
        let (Some(manager), Some(list_field), Some(get_count), Some(get_item), Some(skip_fn)) = (
            api.singleton(TIMELINE_EVENT_MANAGER),
            self.convenience.timeline_list_field,
            self.convenience.timeline_list_count,
            self.convenience.timeline_list_item,
            self.convenience.timeline_skip,
        ) else {
            return;
        };
        let Some(list) = api.object_field(list_field, manager) else {
            return;
        };
        let Some(count) = api.integer(get_count, list) else {
            return;
        };
        for index in 0..count.max(0) {
            if let Some(info) = api.object_with_i32(get_item, list, index)
                && let Some(event_id) = self.timeline_event_id(api, info)
            {
                let skipped = api.call_skip_timeline(skip_fn, manager, event_id);
                if skipped == Some(true) {
                    api.log_str(&format!(
                        "Cutscene skip: requested skipTimelineEvent({event_id})."
                    ));
                }
            }
        }
    }

    pub(super) fn skip_active_comms(&self, api: Api, force_now: bool) {
        // EventPauseSkipGuiBehavior.EventType::Conv == 2, ModeType::PreClose == 5.
        const EVENT_TYPE_CONV: i32 = 2;
        const MODE_PRE_CLOSE: i32 = 5;

        let addr = ACTIVE_EVENT_PAUSE_SKIP_ADDR.swap(0, std::sync::atomic::Ordering::AcqRel);
        if addr == 0 {
            return;
        }
        let Some(behavior) = Object::from_handle(std::ptr::with_exposed_provenance_mut(addr))
        else {
            return;
        };
        let (Some(op_field), Some(et_field), Some(can_skip), Some(exit_conv_skip)) = (
            self.convenience.eps_open_param_field,
            self.convenience.eps_event_type_field,
            self.convenience.eps_can_skip,
            self.convenience.eps_exit_conv_skip,
        ) else {
            return;
        };
        let Some(open_param) = api.object_field(op_field, behavior) else {
            return;
        };
        if api.i32_field(et_field, open_param) != Some(EVENT_TYPE_CONV) {
            return;
        }
        if let Some(get_mode) = self.convenience.eps_curr_mode
            && api.integer(get_mode, behavior) == Some(MODE_PRE_CLOSE)
        {
            return;
        }
        if api.boolean(can_skip, behavior) != Some(true) {
            return;
        }
        let op_addr = open_param.addr();
        let prev = LAST_SKIPPED_OPEN_PARAM_ADDR.load(std::sync::atomic::Ordering::Relaxed);
        if (force_now || prev != op_addr) && api.boolean(exit_conv_skip, behavior) == Some(true) {
            LAST_SKIPPED_OPEN_PARAM_ADDR.store(op_addr, std::sync::atomic::Ordering::Relaxed);
            api.log(c"Comms skip: called EventPauseSkipGuiBehavior.exitConvSkip().");
        }
    }

    pub(super) fn apply_hide_ui(&self, api: Api, state: &mut GameState, hide_ui: bool) {
        if !hide_ui && state.last_hide_ui != Some(true) {
            return;
        }
        let (Some(get_cam), Some(get_comp), Some(set_output)) = (
            self.convenience.get_main_camera,
            self.convenience.go_get_component,
            self.convenience.set_render_output_id,
        ) else {
            return;
        };
        let Some(cam_sys) = api.singleton(CAMERA_SYSTEM) else {
            return;
        };
        let Some(cam_go) = api.object(get_cam, cam_sys) else {
            return;
        };
        let Some(render_output_ty) = api.runtime_type(VIA_RENDER_OUTPUT) else {
            return;
        };
        let Some(render_output) = api.object_with_object(get_comp, cam_go, render_output_ty) else {
            return;
        };
        // RenderOutputID: 1 = normal (with UI), 2 = scene only (HUD hidden).
        let output_id = if hide_ui { 2 } else { 1 };
        if api
            .set_integer(set_output, render_output, output_id)
            .is_some()
        {
            state.last_hide_ui = Some(hide_ui);
        }
    }

    pub(super) fn is_pause_menu_open(&self, api: Api) -> bool {
        let Some(gui_mgr) = api.singleton(GUI_MANAGER) else {
            return false;
        };
        if let Some(open) = self.convenience.gui_is_open.and_then(|method| {
            let is_open =
                |gui| api.boolean_with_two_u32(method, gui_mgr, gui, DEFAULT_RENDER_OUTPUT);
            Some(is_open(IN_GAME_MENU)? || is_open(IN_GAME_MENU_BACKGROUND)?)
        }) {
            return open;
        }
        let (Some(get_data), Some(bit0_field)) = (
            self.convenience.gui_get_open_close_data,
            self.visibility_stealth.active_gui_type_bit0_field,
        ) else {
            return false;
        };
        let Some(data) = api.object(get_data, gui_mgr) else {
            return false;
        };
        let Some(bits0) = api.u64_field(bit0_field, data) else {
            return false;
        };
        (bits0 & PAUSE_MENU_GUI_BITS_0) != 0
    }

    pub(super) fn apply_pause_menu_blackout(&self, api: Api, state: &mut GameState, enabled: bool) {
        let should_blackout = enabled && self.is_pause_menu_open(api);
        if !should_blackout && !state.pause_blackout_active {
            return;
        }
        let (Some(get_cam), Some(get_comp), Some(set_enabled)) = (
            self.convenience.get_main_camera,
            self.convenience.go_get_component,
            self.visibility_stealth.camera_set_enabled,
        ) else {
            return;
        };
        let Some(cam_sys) = api.singleton(CAMERA_SYSTEM) else {
            return;
        };
        let Some(cam_go) = api.object(get_cam, cam_sys) else {
            return;
        };
        let Some(cam_ty) = api.runtime_type(VIA_CAMERA) else {
            return;
        };
        let Some(camera) = api.object_with_object(get_comp, cam_go, cam_ty) else {
            return;
        };
        if api
            .set_bool(set_enabled, camera, !should_blackout)
            .is_some()
        {
            state.pause_blackout_active = should_blackout;
        }
    }

    pub(super) fn read_camera_view_proj(&self, api: Api) -> Option<[f32; 16]> {
        let get_cam = self.convenience.get_main_camera?;
        let get_comp = self.convenience.go_get_component?;
        let get_vp = self.convenience.camera_get_view_proj?;
        let cam_sys = api.singleton(CAMERA_SYSTEM)?;
        let cam_go = api.object(get_cam, cam_sys)?;
        let cam_ty = api.runtime_type(VIA_CAMERA)?;
        let camera = api.object_with_object(get_comp, cam_go, cam_ty)?;
        api.mat4(get_vp, camera)
    }

    pub(super) fn process_player_convenience(
        &self,
        api: Api,
        state: &mut GameState,
        player: Object,
        settings: &CheatSettings,
        actions: &ActionRequests,
        snapshot: &mut Snapshot,
    ) {
        if settings.flashlight != FlashlightMode::Auto
            && let (Some(light_mgr), Some(get_kind), Some(notify)) = (
                api.singleton(LIGHT_SWITCH_ZONE_MANAGER),
                self.convenience.char_get_kind_id,
                self.convenience.notify_light_switch,
            )
            && let Some(kind_id) = api.integer(get_kind, player)
        {
            let on = settings.flashlight == FlashlightMode::ForceOn;
            let _ = api.call_i32_bool(notify, light_mgr, kind_id, on);
        }

        let explicit_target = actions
            .teleport_to
            .filter(|[x, y, z]| x.is_finite() && y.is_finite() && z.is_finite());

        if settings.freeze_position {
            if self.set_character_controller_enabled(api, player, false) {
                state.char_ctrl_disabled = true;
            }
            if let Some([x, y, z]) = explicit_target {
                self.set_character_position(api, player, Vec3::new(x, y, z), false);
                state.frozen_player_pos = Some([x, y, z]);
            } else if let Some([fx, fy, fz]) = state.frozen_player_pos {
                self.set_character_position(api, player, Vec3::new(fx, fy, fz), false);
            } else if let Some(cur) = self
                .convenience
                .char_get_position
                .and_then(|getter| api.vec3(getter, player))
            {
                state.frozen_player_pos = Some([cur.x, cur.y, cur.z]);
            }
        } else if snapshot.noclip_active {
            state.frozen_player_pos = None;
            if let Some([x, y, z]) = explicit_target {
                self.set_character_position(api, player, Vec3::new(x, y, z), false);
                state.noclip_pos = Some([x, y, z]);
            }
        } else {
            let was_frozen_pos = state.frozen_player_pos.take();
            let flight_exit_pos = (!snapshot.noclip_waiting && state.noclip_last_tick.is_some())
                .then_some(state.noclip_pos)
                .flatten();
            let target = if state.char_ctrl_disabled {
                state.char_ctrl_disabled =
                    !self.set_character_controller_enabled(api, player, true);
                explicit_target.or(was_frozen_pos).or(flight_exit_pos)
            } else {
                explicit_target
            };
            if let Some([x, y, z]) = target {
                self.set_character_position(api, player, Vec3::new(x, y, z), true);
            }
        }

        let current_pos = self
            .convenience
            .char_get_position
            .and_then(|getter| api.vec3(getter, player));
        snapshot.player_pos = current_pos.map(|pos| [pos.x, pos.y, pos.z]);
        if is_waypoint_beacon_active() || settings.enemy_esp {
            snapshot.view_proj = self.read_camera_view_proj(api);
        }
    }

    pub(super) fn set_character_controller_enabled(
        &self,
        api: Api,
        context: Object,
        enabled: bool,
    ) -> bool {
        if let Some(set_enabled) = self.convenience.controller_set_enabled
            && let Some(get_body) = self.convenience.char_body_game_object
            && let Some(get_comp) = self.convenience.go_get_component
            && let Some(body) = api.object(get_body, context)
            && let Some(cc_ty) = api.runtime_type(VIA_CHARACTER_CONTROLLER)
            && let Some(cc) = api.object_with_object(get_comp, body, cc_ty)
        {
            api.set_bool(set_enabled, cc, enabled).is_some()
        } else {
            false
        }
    }

    pub(super) fn set_character_position(
        &self,
        api: Api,
        context: Object,
        target: Vec3,
        warp_controller: bool,
    ) {
        if let Some(get_body) = self.convenience.char_body_game_object
            && let Some(get_comp) = self.convenience.go_get_component
            && let Some(body) = api.object(get_body, context)
        {
            if let Some(set_pos) = self.convenience.transform_set_position
                && let Some(tr_ty) = api.runtime_type(VIA_TRANSFORM)
                && let Some(tr) = api.object_with_object(get_comp, body, tr_ty)
            {
                let _ = api.set_vec3(set_pos, tr, target);
            }
            if warp_controller
                && let Some(warp) = self.convenience.controller_warp
                && let Some(cc_ty) = api.runtime_type(VIA_CHARACTER_CONTROLLER)
                && let Some(cc) = api.object_with_object(get_comp, body, cc_ty)
            {
                let _ = api.call_void(warp, cc);
            }
        }
        if let Some(set_ctx_pos) = self.convenience.char_set_position {
            let _ = api.set_vec3(set_ctx_pos, context, target);
        }
    }

    pub(super) fn character_position(&self, api: Api, context: Object) -> Option<Vec3> {
        if let Some(get_pos) = self.convenience.char_get_position
            && let Some(pos) = api.vec3(get_pos, context)
        {
            return Some(pos);
        }
        let body = api.object(self.convenience.char_body_game_object?, context)?;
        let tr_ty = api.runtime_type(VIA_TRANSFORM)?;
        let tr = api.object_with_object(self.convenience.go_get_component?, body, tr_ty)?;
        api.vec3(self.camera.transform_get_position?, tr)
    }

    pub(super) fn warp_character(&self, api: Api, context: Object, target: Vec3) {
        self.set_character_position(api, context, target, true);
    }

    pub(super) fn cast_ray_world(
        &self,
        api: Api,
        start: [f32; 3],
        dir: [f32; 3],
        max_dist: f32,
    ) -> AimRaycast {
        self.convenience
            .terrain_raycast
            .as_ref()
            .and_then(|raycast| raycast.cast(api, start, dir, max_dist))
            .unwrap_or(AimRaycast::Unavailable)
    }

    pub(super) fn cast_ray_world_all(
        &self,
        api: Api,
        start: [f32; 3],
        dir: [f32; 3],
        max_dist: f32,
    ) -> Vec<[f32; 3]> {
        self.convenience
            .terrain_raycast
            .as_ref()
            .and_then(|raycast| raycast.cast_all(api, start, dir, max_dist))
            .unwrap_or_default()
    }

    pub(super) fn cast_walkable_ground(
        &self,
        api: Api,
        start: [f32; 3],
        distance: f32,
    ) -> Option<[f32; 3]> {
        let raycast = self.convenience.terrain_raycast.as_ref()?;
        let (result, count) = raycast.cast_contacts(api, start, [0.0, -1.0, 0.0], distance)?;
        if count <= 0 {
            return None;
        }
        let (point, normal_y) = api.ray_contact_surface(raycast.contact, result, 0)?;
        (normal_y >= 0.7).then_some(point)
    }

    pub(super) fn set_character_rotation(
        &self,
        api: Api,
        context: Object,
        body_go: Object,
        yaw: f32,
        warp_controller: bool,
    ) {
        let q = super::camera::quat_from_yxz(yaw, 0.0, 0.0);
        let q_vec = Vec3 {
            x: q[0],
            y: q[1],
            z: q[2],
            w: q[3],
        };
        if let (Some(get_tf), Some(set_rot)) = (
            self.camera.go_get_transform,
            self.camera.transform_set_rotation,
        ) && let Some(tf) = api.object(get_tf, body_go)
        {
            let _ = api.set_vec3(set_rot, tf, q_vec);
        }
        if let Some(set_ctx_rot) = self.convenience.char_set_rotation {
            let _ = api.set_vec3(set_ctx_rot, context, q_vec);
        }
        if let Some(get_body_up) = self.item_adder.char_body_updater
            && let Some(body_up) = api.object(get_body_up, context)
        {
            if let (Some(warp_method), Some(cur_pos)) = (
                self.convenience.body_warp,
                self.convenience
                    .char_get_position
                    .and_then(|getter| api.vec3(getter, context)),
            ) {
                let _ = api.call_vec3_quat(warp_method, body_up, cur_pos, q_vec);
            } else if let Some(set_body_rot) = self.convenience.body_set_rotation {
                let _ = api.set_vec3(set_body_rot, body_up, q_vec);
            }
        }
        if warp_controller
            && let Some(warp) = self.convenience.controller_warp
            && let Some(get_comp) = self.convenience.go_get_component
            && let Some(cc_ty) = api.runtime_type(VIA_CHARACTER_CONTROLLER)
            && let Some(cc) = api.object_with_object(get_comp, body_go, cc_ty)
        {
            let _ = api.call_void(warp, cc);
        }
    }

    pub(super) fn apply_lantern_style(
        &self,
        api: Api,
        state: &mut GameState,
        player: Option<Object>,
        style: LanternStyle,
    ) {
        let Some(target_enum) = style.game_enum_value() else {
            state.last_lantern_style = None;
            return;
        };
        if state.last_lantern_style == Some(target_enum) {
            return;
        }
        let (Some(player), Some(get_lantern), Some(set_cur)) = (
            player,
            self.convenience.get_gm_ashley_lantern,
            self.convenience.lantern_set_cur,
        ) else {
            return;
        };
        let Some(head) = api.object(self.head_updater, player) else {
            return;
        };
        let Some(lantern) = api.object(get_lantern, head) else {
            return;
        };
        if api.set_integer(set_cur, lantern, target_enum).is_some() {
            if let Some(update) = self.convenience.lantern_update_display {
                let _ = api.call_void(update, lantern);
            }
            state.last_lantern_style = Some(target_enum);
        }
    }

    pub(super) fn process_item_esp(
        &self,
        api: Api,
        state: &mut GameState,
        settings: &CheatSettings,
        snapshot: &mut Snapshot,
    ) {
        if !settings.item_esp {
            state.cached_esp_items.clear();
            state.last_item_esp_scan = None;
            return;
        }
        let should_scan = state
            .last_item_esp_scan
            .is_none_or(|t| t.elapsed() >= Duration::from_millis(500));
        if should_scan {
            state.last_item_esp_scan = Some(Instant::now());
            state.cached_esp_items.clear();
            if let (
                Some(get_scene),
                Some(find_comps),
                Some(arr_len),
                Some(arr_get),
                Some(comp_go),
                Some(get_tf),
                Some(get_pos),
                Some(drop_ty),
            ) = (
                self.lighting.get_current_scene,
                self.lighting.scene_find_components,
                self.progression.array_get_length,
                self.lighting.comp_array_get,
                self.lighting.comp_get_game_object,
                self.camera.go_get_transform,
                self.camera.transform_get_position,
                api.runtime_type(DROP_ITEM),
            ) && let Some(scene) = api.static_object(get_scene)
                && let Some(arr) = api.object_with_object(find_comps, scene, drop_ty)
                && let Some(len) = api.integer(arr_len, arr)
            {
                let max_d = settings.item_esp_max_distance.max(5.0);
                let max_d2 = max_d * max_d;
                let player_pos = snapshot.player_pos;
                let mut found: Vec<(f32, ItemEspEntry)> = Vec::new();
                for i in 0..len.clamp(0, 512) {
                    let Some(drop_comp) = api.object_with_i32(arr_get, arr, i) else {
                        continue;
                    };
                    let Some(go) = api.object(comp_go, drop_comp) else {
                        continue;
                    };
                    let Some(tf) = api.object(get_tf, go) else {
                        continue;
                    };
                    let Some(pos) = api.vec3(get_pos, tf) else {
                        continue;
                    };
                    let dist2 = if let Some([px, py, pz]) = player_pos {
                        let dx = pos.x - px;
                        let dy = pos.y - py;
                        let dz = pos.z - pz;
                        dx * dx + dy * dy + dz * dz
                    } else {
                        0.0
                    };
                    if player_pos.is_some() && dist2 > max_d2 {
                        continue;
                    }
                    let mut item_id = 0;
                    let mut count = 1;
                    if let Some(item_field) = self.convenience.drop_item_field
                        && let Some(item_obj) = api.object_field(item_field, drop_comp)
                    {
                        item_id = self
                            .items
                            .item_id
                            .and_then(|m| api.integer(m, item_obj))
                            .or_else(|| {
                                self.items
                                    .item_id_field
                                    .and_then(|f| api.i32_field(f, item_obj))
                            })
                            .unwrap_or(0);
                        count = self
                            .items
                            .count
                            .and_then(|m| api.integer(m, item_obj))
                            .or_else(|| {
                                self.items
                                    .count_field
                                    .and_then(|f| api.i32_field(f, item_obj))
                            })
                            .unwrap_or(1);
                    }
                    if item_id == 0 || count <= 0 {
                        continue;
                    }
                    found.push((
                        dist2,
                        ItemEspEntry {
                            pos: [pos.x, pos.y, pos.z],
                            item_id,
                            count,
                        },
                    ));
                }
                found.sort_by(|a, b| a.0.total_cmp(&b.0));
                for (_, entry) in found.into_iter().take(MAX_ESP_ITEMS) {
                    state.cached_esp_items.push(entry);
                }
            }
        }
        let n = state.cached_esp_items.len().min(MAX_ESP_ITEMS);
        snapshot.esp_items[..n].copy_from_slice(&state.cached_esp_items[..n]);
        snapshot.esp_item_count = n;
    }
}
