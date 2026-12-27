//! Inventory & Misc gameplay extras:
//! - Merchant anywhere (`InGameShopFlowController::open`), Free Shop & Upgrades, Free Crafting
//! - Max Attaché Case (`XXL`), Unlock All 37 Charms, Refill All Inventory Stacks
//! - Loot Vacuum (`chainsaw.DropItem` warp to player), Shooting Range helper,
//!   Vehicle God Mode (Boat / Minecart / Jet Ski), and Reload Checkpoint.

use std::ffi::CStr;

use crate::abi::{Api, Field, Method, Object, Vec3};

use super::hooks::{
    init_shooting_gallery_hook, post_free_crafting_true, post_free_shop_zero, pre_free_shop_skip,
    pre_shooting_gallery_update, pre_vehicle_god_mode_skip, trigger_shooting_range_max_score,
};
use super::{
    CHARACTER_CONTEXT, DROP_ITEM, Game, IN_GAME_SHOP_MANAGER, INVENTORY_CONTROLLER,
    INVENTORY_MANAGER, ITEM, SAVE_DATA_MANAGER,
};

const SHOP_FLOW_CONTROLLER: &CStr = c"chainsaw.InGameShopFlowController";
const SHOP_OPEN_PARAM: &CStr = c"chainsaw.InGameShopFlowController.OpenParam";
const SHOP_PRICE_SETTING: &CStr = c"chainsaw.gui.shop.ItemPriceSetting";
const CONTEXT_ID: &CStr = c"chainsaw.ContextID";
const SHOOTING_GALLERY_CTRL: &CStr = c"chainsaw.ShootingGallery2Controller";
const GAME_LOAD_REQUEST_ARGS: &CStr = c"share.GameLoadRequestArgs";
const MAIN_MODE_MANAGER: &CStr = c"share.MainModeManager";
const GAME_STATE_CLEANUP: &CStr = c"chainsaw.GameStateInGameCleanup";
const GAME_STATE_CLEANUP_ARG: &CStr = c"chainsaw.GameStateInGameCleanup.Argument";
const GAME_STATE_SETUP: &CStr = c"chainsaw.GameStateIngameSetup";
const ATTACHE_CASE_SIZE_XXL: i32 = 4;

/// All 37 native RE4R Charm `chainsaw.ItemID` values verified from live TDB.
const ALL_CHARM_ITEM_IDS: &[i32] = &[
    120_800_000,
    120_801_600,
    120_803_200,
    120_809_600,
    120_812_800,
    120_814_400,
    120_816_000,
    120_817_600,
    120_819_200,
    120_820_800,
    120_822_400,
    120_824_000,
    120_825_600,
    120_827_200,
    120_828_800,
    120_830_400,
    120_832_000,
    120_833_600,
    120_835_200,
    120_838_400,
    120_840_000,
    120_841_600,
    120_843_200,
    120_844_800,
    120_846_400,
    120_848_000,
    120_849_600,
    120_851_200,
    120_852_800,
    120_854_400,
    120_856_000,
    120_857_600,
    120_860_800,
    120_864_000,
    120_865_600,
    120_867_200,
    120_960_000,
];

pub(super) struct ExtrasMethods {
    shop_get_flow_controller: Option<Method>,
    shop_flow_open: Option<Method>,
    shop_open_param_user: Option<Field>,
    context_get_id: Option<Method>,
    cs_inv_change_size: Option<Method>,
    item_get_stack_max: Option<Method>,
    item_get_count: Option<Method>,
    item_set_count: Option<Method>,
    load_args_ctor: Option<Method>,
    sdm_request_load_game: Option<Method>,
    mmm_request_change_state: Option<Method>,
    cleanup_arg_ctor: Option<Method>,
    cleanup_arg_next_state: Option<Field>,
    cleanup_arg_reset: Option<Field>,
}

impl ExtrasMethods {
    pub(super) fn resolve(api: Api) -> Self {
        // Free Shop & Upgrades hooks
        if let Ok(m) = api.method(INVENTORY_MANAGER, c"reducePTAS", c"System.Void", 1) {
            let _ = api.add_hook(m, Some(pre_free_shop_skip), None, false);
        }
        if let Ok(m) = api.method(
            IN_GAME_SHOP_MANAGER,
            c"reduceSpinelCount",
            c"System.Void",
            1,
        ) {
            let _ = api.add_hook(m, Some(pre_free_shop_skip), None, false);
        }
        if let Ok(m) = api.method(IN_GAME_SHOP_MANAGER, c"reduceStock", c"System.Void", 2) {
            let _ = api.add_hook(m, Some(pre_free_shop_skip), None, false);
        }
        if let Ok(m) = api.method(IN_GAME_SHOP_MANAGER, c"getRepairPrice", c"System.Int32", 3) {
            let _ = api.add_hook(m, None, Some(post_free_shop_zero), false);
        }
        if let Ok(m) = api.method(SHOP_PRICE_SETTING, c"get_PurchasePrice", c"System.Int32", 0) {
            let _ = api.add_hook(m, None, Some(post_free_shop_zero), false);
        }

        // Free Crafting hook
        if let Ok(m) = api.method(
            INVENTORY_CONTROLLER,
            c"existsCraftMaterial",
            c"System.Boolean",
            1,
        ) {
            let _ = api.add_hook(m, None, Some(post_free_crafting_true), false);
        }

        // Vehicle God Mode hooks (Boat, Minecart, Jet Ski)
        for (ty, name, params) in [
            (c"chainsaw.GmBoat", c"onHitDamage", 1),
            (c"chainsaw.GmRailCar", c"onHitDamage", 1),
            (c"chainsaw.GmRailCar", c"addDamage", 3),
            (c"chainsaw.GmRailCar", c"requestForceDamage", 1),
            (c"chainsaw.GmJetSki", c"processDamage", 4),
        ] {
            if let Some(m) = api.method_any_return(ty, name, params) {
                let _ = api.add_hook(m, Some(pre_vehicle_god_mode_skip), None, false);
            }
        }

        // Shooting Range helper hook
        if let (Some(timer_f), Some(bonus_f), Some(score_f), Ok(update_m)) = (
            api.field(SHOOTING_GALLERY_CTRL, c"_Timer", c"System.Single"),
            api.field(SHOOTING_GALLERY_CTRL, c"_TimerBonusWave", c"System.Single"),
            api.field(SHOOTING_GALLERY_CTRL, c"_Score", c"System.Int32"),
            api.method(SHOOTING_GALLERY_CTRL, c"update", c"System.Void", 0),
        ) {
            init_shooting_gallery_hook(api, timer_f, bonus_f, score_f);
            let _ = api.add_hook(update_m, Some(pre_shooting_gallery_update), None, false);
        }

        Self {
            shop_get_flow_controller: api
                .method(
                    IN_GAME_SHOP_MANAGER,
                    c"get_FlowController",
                    SHOP_FLOW_CONTROLLER,
                    0,
                )
                .ok(),
            shop_flow_open: api
                .method(SHOP_FLOW_CONTROLLER, c"open", c"System.Boolean", 1)
                .ok(),
            shop_open_param_user: api.field(SHOP_OPEN_PARAM, c"User", CONTEXT_ID),
            context_get_id: api.method(CHARACTER_CONTEXT, c"get_ID", CONTEXT_ID, 0).ok(),
            cs_inv_change_size: api
                .method(INVENTORY_CONTROLLER, c"changeSize", c"System.Boolean", 2)
                .ok(),
            item_get_stack_max: api.method(ITEM, c"get_StackMax", c"System.Int32", 0).ok(),
            item_get_count: api
                .method(ITEM, c"get_CurrentItemCount", c"System.Int32", 0)
                .ok(),
            item_set_count: api.method(ITEM, c"setItemCount", c"System.Void", 1).ok(),
            load_args_ctor: api
                .method(GAME_LOAD_REQUEST_ARGS, c".ctor", c"System.Void", 0)
                .ok(),
            sdm_request_load_game: api
                .method(
                    SAVE_DATA_MANAGER,
                    c"requestLoadGameData(System.Int32, share.GameLoadRequestArgs)",
                    c"System.Void",
                    2,
                )
                .ok(),
            mmm_request_change_state: api
                .method(
                    MAIN_MODE_MANAGER,
                    c"requestToChangeGameState(System.Type, share.GameStateArgument)",
                    c"System.Void",
                    2,
                )
                .ok(),
            cleanup_arg_ctor: api
                .method(GAME_STATE_CLEANUP_ARG, c".ctor", c"System.Void", 0)
                .ok(),
            cleanup_arg_next_state: api.field(
                GAME_STATE_CLEANUP_ARG,
                c"NextState",
                c"System.Type",
            ),
            cleanup_arg_reset: api.field(GAME_STATE_CLEANUP_ARG, c"Reset", c"System.Boolean"),
        }
    }
}

impl Game {
    pub(super) fn process_extras_actions(
        &self,
        api: Api,
        player: Option<Object>,
        head: Option<Object>,
        actions: &super::ActionRequests,
    ) {
        if actions.shooting_range_max_score {
            trigger_shooting_range_max_score();
            api.log(c"ShootingRange: queued max score (99,999).");
        }
        if actions.reload_checkpoint {
            self.reload_checkpoint(api);
        }
        if let Some(player_obj) = player {
            if actions.open_merchant {
                self.open_merchant_anywhere(api, player_obj);
            }
            if actions.vacuum_loot {
                self.vacuum_nearby_loot(api, player_obj);
            }
        }
        if let Some(head_obj) = head {
            if actions.max_attache_case {
                self.max_attache_case(api, head_obj);
            }
            if actions.unlock_all_charms {
                self.unlock_all_charms(api, head_obj);
            }
            if actions.refill_all_stacks {
                self.refill_all_inventory_stacks(api, head_obj);
            }
        }
    }

    fn open_merchant_anywhere(&self, api: Api, player: Object) {
        let (Some(get_flow), Some(flow_open), Some(user_field), Some(get_ctx_id)) = (
            self.extras.shop_get_flow_controller,
            self.extras.shop_flow_open,
            self.extras.shop_open_param_user,
            self.extras.context_get_id,
        ) else {
            api.log(c"OpenMerchant: SDK methods unavailable.");
            return;
        };
        let Some(shop_mgr) = api.singleton(IN_GAME_SHOP_MANAGER) else {
            return;
        };
        let Some(flow) = api.object(get_flow, shop_mgr) else {
            api.log(c"OpenMerchant: InGameShopFlowController not active in this scene.");
            return;
        };
        let Some(ctx_id) = api.object(get_ctx_id, player) else {
            return;
        };
        let Some(param) = api.create_instance(SHOP_OPEN_PARAM) else {
            return;
        };
        let _ = api.set_object_field(user_field, param, ctx_id);
        let opened = api
            .boolean_with_object(flow_open, flow, param)
            .unwrap_or(false);
        api.log_str(&format!("OpenMerchant: open() -> {opened}"));
    }

    fn max_attache_case(&self, api: Api, head: Object) {
        let Some(change_size) = self.extras.cs_inv_change_size else {
            return;
        };
        let Some(inv_ctrl) = api.object(self.inventory, head) else {
            return;
        };
        let _ = api.call_i32_bool(change_size, inv_ctrl, ATTACHE_CASE_SIZE_XXL, true);
        api.log(c"Inventory: expanded attaché case to XXL.");
    }

    fn unlock_all_charms(&self, api: Api, head: Object) {
        for &charm_id in ALL_CHARM_ITEM_IDS {
            self.spawn_item_to_inventory(api, head, charm_id, 1);
        }
        api.log_str(&format!(
            "Inventory: unlocked {} charms.",
            ALL_CHARM_ITEM_IDS.len()
        ));
    }

    fn refill_all_inventory_stacks(&self, api: Api, head: Object) {
        let (Some(get_max), Some(get_cnt), Some(set_cnt), Some(items_field)) = (
            self.extras.item_get_stack_max,
            self.extras.item_get_count,
            self.extras.item_set_count,
            self.cs_inventory_items_field,
        ) else {
            return;
        };
        let Some(cs_inv) = self.resolve_cs_inventory(api, head) else {
            return;
        };
        let Some(list) = api.object_field(items_field, cs_inv) else {
            return;
        };
        let Some(count) = api.integer(self.cs_list_count, list) else {
            return;
        };
        let mut refilled = 0u32;
        for idx in 0..count.clamp(0, 256) {
            let Some(cs_item) = api.object_with_i32(self.cs_list_item, list, idx) else {
                continue;
            };
            let item = self
                .inv_item_field
                .and_then(|f| api.object_field(f, cs_item))
                .or_else(|| api.object(self.inv_item_inner, cs_item));
            let Some(item) = item else {
                continue;
            };
            let Some(max_stack) = api.integer(get_max, item) else {
                continue;
            };
            let Some(cur) = api.integer(get_cnt, item) else {
                continue;
            };
            if max_stack > 1 && cur < max_stack {
                let _ = api.set_integer(set_cnt, item, max_stack);
                refilled += 1;
            }
        }
        api.log_str(&format!("Inventory: refilled {refilled} item stacks."));
    }

    fn vacuum_nearby_loot(&self, api: Api, player: Object) {
        let (
            Some(get_scene),
            Some(find_comps),
            Some(arr_len),
            Some(arr_get),
            Some(comp_go),
            Some(get_tf),
            Some(get_pos),
            Some(set_pos),
            Some(drop_ty),
            Some(get_body),
        ) = (
            self.lighting.get_current_scene,
            self.lighting.scene_find_components,
            self.progression.array_get_length,
            self.lighting.comp_array_get,
            self.lighting.comp_get_game_object,
            self.camera.go_get_transform,
            self.camera.transform_get_position,
            self.convenience.transform_set_position,
            api.runtime_type(DROP_ITEM),
            self.convenience.char_body_game_object,
        )
        else {
            return;
        };
        let Some(body_go) = api.object(get_body, player) else {
            return;
        };
        let Some(player_tf) = api.object(get_tf, body_go) else {
            return;
        };
        let Some(player_pos) = api.vec3(get_pos, player_tf) else {
            return;
        };
        let Some(scene) = api.static_object(get_scene) else {
            return;
        };
        let Some(arr) = api.object_with_object(find_comps, scene, drop_ty) else {
            return;
        };
        let Some(len) = api.integer(arr_len, arr) else {
            return;
        };
        let target = Vec3::new(player_pos.x, player_pos.y + 0.35, player_pos.z);
        let mut moved = 0u32;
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
            let dx = pos.x - player_pos.x;
            let dy = pos.y - player_pos.y;
            let dz = pos.z - player_pos.z;
            if dx * dx + dy * dy + dz * dz <= 60.0 * 60.0 {
                let _ = api.set_vec3(set_pos, tf, target);
                moved += 1;
            }
        }
        api.log_str(&format!(
            "LootVacuum: pulled {moved} nearby drop items to player."
        ));
    }

    fn reload_checkpoint(&self, api: Api) {
        let Some(load_m) = self.extras.sdm_request_load_game else {
            return;
        };
        let Some(sdm) = api.singleton(SAVE_DATA_MANAGER) else {
            return;
        };
        let Some(args) = api.create_instance(GAME_LOAD_REQUEST_ARGS) else {
            api.log(c"ReloadCheckpoint: failed to allocate share.GameLoadRequestArgs.");
            return;
        };
        if let Some(ctor) = self.extras.load_args_ctor {
            let _ = api.call_void(ctor, args);
        }
        // Slot 0 is RE4R's AutoSave / latest checkpoint slot.
        let _ = api.call_i32_object(load_m, sdm, 0, args);
        let (
            Some(change_state),
            Some(mmm),
            Some(cleanup_ty),
            Some(setup_ty),
            Some(cleanup_arg),
        ) = (
            self.extras.mmm_request_change_state,
            api.singleton(MAIN_MODE_MANAGER),
            api.runtime_type(GAME_STATE_CLEANUP),
            api.runtime_type(GAME_STATE_SETUP),
            api.create_instance(GAME_STATE_CLEANUP_ARG),
        ) else {
            api.log(c"ReloadCheckpoint: loaded slot 0 data, but scene transition API was unavailable.");
            return;
        };
        if let Some(ctor) = self.extras.cleanup_arg_ctor {
            let _ = api.call_void(ctor, cleanup_arg);
        }
        if let Some(f) = self.extras.cleanup_arg_next_state {
            let _ = api.set_object_field(f, cleanup_arg, setup_ty);
        }
        if let Some(f) = self.extras.cleanup_arg_reset {
            let _ = api.set_bool_field(f, cleanup_arg, false);
        }
        let _ = api.call_object_object(change_state, mmm, cleanup_ty, cleanup_arg);
        api.log(c"Misc: requested checkpoint reload (AutoSave slot 0 -> GameStateInGameCleanup).");
    }
}
