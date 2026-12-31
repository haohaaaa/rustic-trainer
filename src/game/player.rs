use std::collections::HashMap;
use std::ffi::CStr;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use crate::Snapshot;
use crate::abi::{Api, Field, Method, Object, Vec3};
use crate::config::{CheatSettings, DEFAULT_PLAYER_TIME_SCALE, DEFAULT_SPEED};

use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_SHIFT, VK_SPACE};

use super::camera::{async_key_down, quat_rotate_vec3};
use super::hooks::{
    LOGGED_AMMO_STAGE, LOGGED_REFILL_MISMATCH, get_aim_preview_ray, init_damage_hit_hook,
    init_rapid_motion_hook, post_always_critical, post_block_stealth_zero, post_has_full_auto_gun,
    post_infinite_penetration, post_no_spread, post_no_stagger_check_damage,
    post_scale_magazine_max, post_scale_pump_rapid_speed, post_scale_rapid_speed,
    post_scale_reload_speed, pre_block_stealth, pre_callback_damage_hit,
    pre_no_stagger_check_damage, pre_rapid_action_end, pre_rapid_action_update, pre_request_recoil,
    set_partner_body_addrs, set_player_hit_controller_addr,
};
use super::world::ConvenienceTargets;
use super::*;

pub(super) struct GodModeTargets {
    pub(super) set_invincible: Option<Method>,
    pub(super) set_no_damage: Option<Method>,
    pub(super) player_set_invincible: Option<Method>,
}

impl GodModeTargets {
    pub(super) fn resolve(api: Api) -> Self {
        Self {
            set_invincible: api
                .method(
                    HIT_POINT,
                    c"set_Invincible(System.Boolean)",
                    c"System.Void",
                    1,
                )
                .ok(),
            set_no_damage: api
                .method(
                    HIT_POINT,
                    c"set_NoDamage(System.Boolean)",
                    c"System.Void",
                    1,
                )
                .ok(),
            player_set_invincible: api
                .method(
                    PLAYER_BASE_CONTEXT,
                    c"set_IsInvincible(System.Boolean)",
                    c"System.Void",
                    1,
                )
                .ok(),
        }
    }

    pub(super) fn available(&self) -> bool {
        self.set_invincible.is_some()
            || self.set_no_damage.is_some()
            || self.player_set_invincible.is_some()
    }
}

pub(super) struct MoveSpeedTargets {
    pub(super) character_parameter: Option<Method>,
    pub(super) userdata_fields: [Option<Field>; USERDATA_PARAM_FIELDS.len()],
    pub(super) speed_fields: [Option<Field>; MOVE_SPEED_FIELDS.len()],
}

impl MoveSpeedTargets {
    pub(super) fn resolve(api: Api) -> Self {
        let mut userdata_fields = [None; USERDATA_PARAM_FIELDS.len()];
        for (dst, name) in userdata_fields.iter_mut().zip(USERDATA_PARAM_FIELDS) {
            *dst = api.field(PLAYER_COMMON_PARAM, name, PLAYER_COMMON_USERDATA);
        }
        let mut speed_fields = [None; MOVE_SPEED_FIELDS.len()];
        for (dst, name) in speed_fields.iter_mut().zip(MOVE_SPEED_FIELDS) {
            *dst = api.field(PLAYER_COMMON_USERDATA, name, c"System.Single");
        }
        Self {
            character_parameter: api
                .method(
                    CHARACTER_CONTEXT,
                    c"get_CharacterParameter",
                    CHARACTER_PARAMETER,
                    0,
                )
                .ok(),
            userdata_fields,
            speed_fields,
        }
    }

    pub(super) fn available(&self) -> bool {
        self.character_parameter.is_some()
            && self.userdata_fields.iter().any(Option::is_some)
            && self.speed_fields.iter().any(Option::is_some)
    }
}

pub(super) struct ItemTargets {
    pub(super) item_id: Option<Method>,
    pub(super) item_id_field: Option<Field>,
    pub(super) durability: Option<Method>,
    pub(super) max_durability: Option<Method>,
    pub(super) set_durability: Option<Method>,
    pub(super) durability_field: Option<Field>,
    pub(super) count: Option<Method>,
    pub(super) set_count: Option<Method>,
    pub(super) count_field: Option<Field>,
}

impl ItemTargets {
    pub(super) fn resolve(api: Api) -> Self {
        Self {
            item_id: api.method(ITEM, c"get_ItemId", c"chainsaw.ItemID", 0).ok(),
            item_id_field: api.field(ITEM, c"_ItemId", c"chainsaw.ItemID"),
            durability: api
                .method(ITEM, c"get_CurrentDurability", c"System.Int32", 0)
                .ok(),
            max_durability: api
                .method(ITEM, c"get_CurrentDurabilityMax", c"System.Int32", 0)
                .ok(),
            set_durability: api
                .method(ITEM, c"setDurability(System.Int32)", c"System.Void", 1)
                .ok(),
            durability_field: api.field(ITEM, c"_CurrentDurability", c"System.Int32"),
            count: api
                .method(ITEM, c"get_CurrentItemCount", c"System.Int32", 0)
                .ok(),
            set_count: api
                .method(ITEM, c"setItemCount(System.Int32)", c"System.Void", 1)
                .ok(),
            count_field: api.field(ITEM, c"_CurrentItemCount", c"System.Int32"),
        }
    }

    pub(super) fn durability_available(&self) -> bool {
        self.durability.is_some()
            && self.max_durability.is_some()
            && (self.set_durability.is_some() || self.durability_field.is_some())
    }

    pub(super) fn items_available(&self) -> bool {
        (self.item_id.is_some() || self.item_id_field.is_some())
            && (self.count.is_some() || self.count_field.is_some())
            && (self.count_field.is_some() || self.set_count.is_some())
    }
}

pub(super) struct VestTargets {
    pub(super) controller: Option<Method>,
    pub(super) inventory: Option<Method>,
    pub(super) items_field: Option<Field>,
    pub(super) list_count: Option<Method>,
    pub(super) list_item: Option<Method>,
    pub(super) armor_durability: Option<Method>,
}

impl VestTargets {
    pub(super) fn resolve(api: Api) -> Self {
        Self {
            controller: api
                .method(
                    PLAYER_HEAD_UPDATER,
                    c"get_UniqueInventoryController",
                    UNIQUE_INVENTORY_CONTROLLER,
                    0,
                )
                .ok(),
            inventory: api
                .method(
                    UNIQUE_INVENTORY_CONTROLLER,
                    c"get__Inventory",
                    UNIQUE_INVENTORY,
                    0,
                )
                .ok(),
            items_field: api.field(UNIQUE_INVENTORY, c"_Items", UNIQUE_INVENTORY_LIST),
            list_count: api
                .method(UNIQUE_INVENTORY_LIST, c"get_Count", c"System.Int32", 0)
                .ok(),
            list_item: api
                .method(UNIQUE_INVENTORY_LIST, c"get_Item", UNIQUE_INVENTORY_ITEM, 1)
                .ok(),
            armor_durability: api
                .method(
                    UNIQUE_INVENTORY_CONTROLLER,
                    c"getArmorDurability",
                    c"System.Int32",
                    0,
                )
                .ok(),
        }
    }

    pub(super) fn available(&self, item: &ItemTargets) -> bool {
        item.durability_available()
            && self.controller.is_some()
            && self.inventory.is_some()
            && self.items_field.is_some()
            && self.list_count.is_some()
            && self.list_item.is_some()
    }
}

pub(super) struct CurrencyTargets {
    pub(super) curr_ptas: Option<Method>,
    pub(super) set_ptas: Option<Method>,
    pub(super) set_curr_ptas: Option<Method>,
    pub(super) curr_ptas_field: Option<Field>,
    pub(super) curr_spinels: Option<Method>,
    pub(super) set_spinels: Option<Method>,
    pub(super) set_curr_spinels: Option<Method>,
    pub(super) curr_spinels_field: Option<Field>,
    pub(super) get_ex_point: Option<Method>,
    pub(super) add_ex_point: Option<Method>,
}

impl CurrencyTargets {
    pub(super) fn resolve(api: Api) -> Self {
        Self {
            curr_ptas: api
                .method(INVENTORY_MANAGER, c"get_CurrPTAS", c"System.Int32", 0)
                .ok(),
            set_ptas: api
                .method(
                    INVENTORY_MANAGER,
                    c"setPTAS(System.Int32)",
                    c"System.Void",
                    1,
                )
                .ok(),
            set_curr_ptas: api
                .method(
                    INVENTORY_MANAGER,
                    c"set_CurrPTAS(System.Int32)",
                    c"System.Void",
                    1,
                )
                .ok(),
            curr_ptas_field: api.field(
                INVENTORY_MANAGER,
                c"<CurrPTAS>k__BackingField",
                c"System.Int32",
            ),
            curr_spinels: api
                .method(
                    IN_GAME_SHOP_MANAGER,
                    c"get_CurrSpinelCount",
                    c"System.Int32",
                    0,
                )
                .ok(),
            set_spinels: api
                .method(
                    IN_GAME_SHOP_MANAGER,
                    c"setSpinelCount(System.Int32)",
                    c"System.Void",
                    1,
                )
                .ok(),
            set_curr_spinels: api
                .method(
                    IN_GAME_SHOP_MANAGER,
                    c"set_CurrSpinelCount(System.Int32)",
                    c"System.Void",
                    1,
                )
                .ok(),
            curr_spinels_field: api.field(
                IN_GAME_SHOP_MANAGER,
                c"<CurrSpinelCount>k__BackingField",
                c"System.Int32",
            ),
            get_ex_point: api
                .method(GAME_RECORD_MANAGER, c"getExPoint", c"System.Int32", 0)
                .ok(),
            add_ex_point: api
                .method(
                    GAME_RECORD_MANAGER,
                    c"addExPoint(System.Int32)",
                    c"System.Void",
                    1,
                )
                .ok(),
        }
    }

    pub(super) fn ptas_available(&self) -> bool {
        self.curr_ptas.is_some()
            && (self.set_ptas.is_some()
                || self.set_curr_ptas.is_some()
                || self.curr_ptas_field.is_some())
    }

    pub(super) fn spinels_available(&self) -> bool {
        self.curr_spinels.is_some()
            && (self.set_spinels.is_some()
                || self.set_curr_spinels.is_some()
                || self.curr_spinels_field.is_some())
    }

    pub(super) fn extra_points_available(&self) -> bool {
        self.get_ex_point.is_some() && self.add_ex_point.is_some()
    }
}

pub(super) struct WeaponFeelTargets {
    pub(super) no_recoil_hooked: bool,
    pub(super) fire_rate_hooked: bool,
    pub(super) full_auto_hooked: bool,
    pub(super) reload_speed_hooked: bool,
    pub(super) equip_weapon: Option<Method>,
    pub(super) reticle_fit_param: Option<Method>,
    pub(super) reticle_fit_fields: [Option<Field>; RETICLE_FIT_FIELDS.len()],
}

impl WeaponFeelTargets {
    pub(super) fn resolve(api: Api) -> Self {
        let no_recoil_hooked = api
            .method(
                PLAYER_CAMERA_CONTROLLER,
                c"requestRecoil(chainsaw.CameraRecoilParam)",
                c"System.Void",
                1,
            )
            .ok()
            .and_then(|method| api.add_hook(method, Some(pre_request_recoil), None, false))
            .is_some();

        let rapid_hooked = api
            .method(GUN, c"get_RapidSpeed", c"System.Single", 0)
            .ok()
            .and_then(|method| api.add_hook(method, None, Some(post_scale_rapid_speed), false))
            .is_some();
        let pump_rapid_hooked = api
            .method(GUN, c"get_PumpActionRapidSpeed", c"System.Single", 0)
            .ok()
            .and_then(|method| api.add_hook(method, None, Some(post_scale_pump_rapid_speed), false))
            .is_some();

        // Also speed up the shoot animation TreeLayer while `WeaponBehaviorTreeAction_Rapid`
        // is active, because `get_RapidSpeed()` only shrinks the post-frame lockout window
        // while the shoot motion itself otherwise stays capped at 1.0x playback speed.
        const RAPID_ACTION: &CStr = c"chainsaw.WeaponBehaviorTreeAction_Rapid";
        if let (
            Some(motion_field),
            Some(arg_handle_id),
            Some(motion_layer_count),
            Some(motion_get_layer),
            Some(layer_set_speed),
            Ok(rapid_update),
            Ok(rapid_end),
        ) = (
            api.field(RAPID_ACTION, c"_Motion", VIA_MOTION),
            api.method(
                c"via.behaviortree.ContentArg",
                c"get_HandleID",
                c"System.UInt32",
                0,
            )
            .ok(),
            api.method(VIA_MOTION, c"getLayerCount", c"System.UInt32", 0)
                .ok(),
            api.method(VIA_MOTION, c"getLayer", VIA_MOTION_TREE_LAYER, 1)
                .ok(),
            api.method(VIA_MOTION_TREE_LAYER, c"set_Speed", c"System.Void", 1)
                .ok(),
            api.method(RAPID_ACTION, c"update", c"System.Void", 1),
            api.method(RAPID_ACTION, c"end", c"System.Void", 1),
        ) {
            init_rapid_motion_hook(
                api,
                motion_field,
                arg_handle_id,
                motion_layer_count,
                motion_get_layer,
                layer_set_speed,
            );
            let _ = api.add_hook(rapid_update, Some(pre_rapid_action_update), None, false);
            let _ = api.add_hook(rapid_end, Some(pre_rapid_action_end), None, false);
        }

        let full_auto_hooked = api
            .method(PLAYER_EQUIPMENT, c"hasFullAutoGun", c"System.Boolean", 0)
            .ok()
            .and_then(|method| api.add_hook(method, None, Some(post_has_full_auto_gun), false))
            .is_some();

        let reload_speed_hooked = api
            .method(GUN, c"get_ReloadSpeedRate", c"System.Single", 0)
            .ok()
            .and_then(|method| api.add_hook(method, None, Some(post_scale_reload_speed), false))
            .is_some();

        // Weapon damage multiplier & 100% critical hit hook on HitController::callbackDamageHit
        const DAMAGE_INFO: &CStr = c"chainsaw.HitController.DamageInfo";
        if let (Ok(cb_damage), Ok(get_owner), Ok(get_dmg), Ok(set_dmg), Ok(set_crit)) = (
            api.method(HIT_CONTROLLER, c"callbackDamageHit", c"System.Void", 1),
            api.method(DAMAGE_INFO, c"get_AttackOwnerObject", VIA_GAME_OBJECT, 0),
            api.method(DAMAGE_INFO, c"get_Damage", c"System.Int32", 0),
            api.method(DAMAGE_INFO, c"set_Damage", c"System.Void", 1),
            api.method(DAMAGE_INFO, c"set_IsCritical", c"System.Void", 1),
        ) {
            init_damage_hit_hook(api, get_owner, get_dmg, set_dmg, set_crit);
            let _ = api.add_hook(cb_damage, Some(pre_callback_damage_hit), None, false);
        }

        if let Ok(cb_check_damage) = api.method(
            HIT_CONTROLLER,
            c"callbackCheckDamageHit",
            c"System.Boolean",
            1,
        ) {
            let _ = api.add_hook(
                cb_check_damage,
                Some(pre_no_stagger_check_damage),
                Some(post_no_stagger_check_damage),
                false,
            );
        }

        // Bullet penetration, 100% critical rate, zero spread, and magazine capacity multiplier
        const WCM: &CStr = c"chainsaw.WeaponCustomManager";
        for name in [c"getThroughNum_Normal", c"getThroughNum_Fit"] {
            if let Ok(m) = api.method(WCM, name, c"System.Int32", 1) {
                let _ = api.add_hook(m, None, Some(post_infinite_penetration), false);
            }
        }
        for name in [c"getCriticalRate_Normal", c"getCriticalRate_Fit"] {
            if let Ok(m) = api.method(WCM, name, c"System.Single", 1) {
                let _ = api.add_hook(m, None, Some(post_always_critical), false);
            }
        }
        for name in [
            c"getRandomRadius_Normal",
            c"getRandomRadius_Fit",
            c"getAttachmentRandomRadius_Normal",
            c"getAttachmentRandomRadius_Fit",
        ] {
            if let Ok(m) = api.method(WCM, name, c"System.Single", 1) {
                let _ = api.add_hook(m, None, Some(post_no_spread), false);
            }
        }
        if let Ok(m) = api.method(WEAPON_ITEM, c"get_CurrentAmmoMax", c"System.Int32", 0) {
            let _ = api.add_hook(m, None, Some(post_scale_magazine_max), false);
        }

        let equip_weapon = api.method(EQUIPMENT, c"getEquipWeapon", ARMS, 0).ok();
        let reticle_fit_param = api
            .method(ARMS, c"get_ReticleFitParam", WEAPON_RETICLE_FIT_PARAM, 0)
            .ok();
        let mut reticle_fit_fields = [None; RETICLE_FIT_FIELDS.len()];
        for (dst, name) in reticle_fit_fields.iter_mut().zip(RETICLE_FIT_FIELDS) {
            *dst = api.field(WEAPON_RETICLE_FIT_PARAM, name, c"System.Single");
        }

        Self {
            no_recoil_hooked,
            fire_rate_hooked: rapid_hooked || pump_rapid_hooked,
            full_auto_hooked,
            reload_speed_hooked,
            equip_weapon,
            reticle_fit_param,
            reticle_fit_fields,
        }
    }

    pub(super) fn fit_crosshair_available(&self) -> bool {
        self.equip_weapon.is_some()
            && self.reticle_fit_param.is_some()
            && self.reticle_fit_fields.iter().all(Option::is_some)
    }
}

pub(super) struct ItemAdderTargets {
    pub(super) generate_item: Option<Method>,
    pub(super) cs_pickup_item: Option<Method>,
    pub(super) cs_reduce_item: Option<Method>,
    pub(super) inv_reduce_item: Option<Method>,
    pub(super) key_controller: Option<Method>,
    pub(super) key_pickup_item: Option<Method>,
    pub(super) treasure_controller: Option<Method>,
    pub(super) treasure_pickup_item: Option<Method>,
    pub(super) treasure_add_item: Option<Method>,
    pub(super) unique_controller: Option<Method>,
    pub(super) unique_pickup_item: Option<Method>,
    pub(super) weapon_get_custom_level: Option<Method>,
    pub(super) weapon_set_limit_break: Option<Method>,
    pub(super) weapon_on_customized: Option<Method>,
    pub(super) custom_common_list_field: Option<Field>,
    pub(super) custom_individual_list_field: Option<Field>,
    pub(super) custom_limit_break_list_field: Option<Field>,
    pub(super) common_list_count: Option<Method>,
    pub(super) common_list_item: Option<Method>,
    pub(super) individual_list_count: Option<Method>,
    pub(super) individual_list_item: Option<Method>,
    pub(super) limit_break_list_count: Option<Method>,
    pub(super) limit_break_list_item: Option<Method>,
    pub(super) level_now_field: Option<Field>,
    pub(super) equip_request_mount_disp_off: Option<Method>,
    pub(super) equip_cancel_mount_disp_off: Option<Method>,
    pub(super) char_body_updater: Option<Method>,
    pub(super) body_nature_driver_field: Option<Field>,
    pub(super) nature_current_param_field: Option<Field>,
    pub(super) nature_target_param_field: Option<Field>,
    pub(super) nature_disable_shader_field: Option<Field>,
    pub(super) rain_wet_rate_field: Option<Field>,
    pub(super) rain_rate_field: Option<Field>,
}

impl ItemAdderTargets {
    pub(super) fn resolve(api: Api) -> Self {
        Self {
            generate_item: api
                .static_method(
                    CHAINSAW_GUI_UTIL,
                    c"generateItem(chainsaw.ItemID, System.Int32, System.Int32, chainsaw.ItemID, System.Int32, System.Boolean)",
                    ITEM,
                    6,
                )
                .ok(),
            cs_pickup_item: api
                .method(
                    INVENTORY_CONTROLLER,
                    c"pickupItem(chainsaw.Item)",
                    c"System.Boolean",
                    1,
                )
                .ok(),
            cs_reduce_item: api
                .method(
                    INVENTORY_CONTROLLER,
                    c"reduce(chainsaw.ItemID, System.Int32)",
                    c"System.Void",
                    2,
                )
                .ok(),
            inv_reduce_item: api
                .method(
                    INVENTORY_CONTROLLER_BASE,
                    c"reduceItem(chainsaw.ItemID, System.Int32)",
                    c"System.Boolean",
                    2,
                )
                .ok(),
            key_controller: api
                .method(
                    PLAYER_HEAD_UPDATER,
                    c"get_KeyItemInventoryController",
                    KEY_ITEM_INVENTORY_CONTROLLER,
                    0,
                )
                .ok(),
            key_pickup_item: api
                .method(
                    KEY_ITEM_INVENTORY_CONTROLLER,
                    c"pickupItem(chainsaw.Item)",
                    c"System.Boolean",
                    1,
                )
                .ok(),
            treasure_controller: api
                .method(
                    PLAYER_HEAD_UPDATER,
                    c"get_TreasureInventoryController",
                    TREASURE_INVENTORY_CONTROLLER,
                    0,
                )
                .ok(),
            treasure_pickup_item: api
                .method(
                    TREASURE_INVENTORY_CONTROLLER,
                    c"pickupItem(chainsaw.Item)",
                    c"System.Boolean",
                    1,
                )
                .ok(),
            treasure_add_item: api
                .method(
                    TREASURE_INVENTORY_CONTROLLER,
                    c"add(chainsaw.Item)",
                    c"chainsaw.AddItemResult",
                    1,
                )
                .ok(),
            unique_controller: api
                .method(
                    PLAYER_HEAD_UPDATER,
                    c"get_UniqueInventoryController",
                    UNIQUE_INVENTORY_CONTROLLER,
                    0,
                )
                .ok(),
            unique_pickup_item: api
                .method(
                    UNIQUE_INVENTORY_CONTROLLER,
                    c"pickupItem(chainsaw.Item)",
                    c"System.Boolean",
                    1,
                )
                .ok(),
            weapon_get_custom_level: api
                .method(
                    WEAPON_ITEM,
                    c"get_CustomLevelInWeapon",
                    CUSTOM_LEVEL_IN_WEAPON,
                    0,
                )
                .ok(),
            weapon_set_limit_break: api
                .method(
                    WEAPON_ITEM,
                    c"setLimitBreakCustomPattern(chainsaw.gui.LimitBreakCustomPattern)",
                    c"System.Void",
                    1,
                )
                .or_else(|_| {
                    api.method(WEAPON_ITEM, c"setLimitBreakCustomPattern", c"System.Void", 1)
                })
                .ok(),
            weapon_on_customized: api
                .method(WEAPON_ITEM, c"onCustomized", c"System.Void", 0)
                .ok(),
            custom_common_list_field: api.field(
                CUSTOM_LEVEL_IN_WEAPON,
                c"_CommonLevelInWeapon",
                COMMON_LEVEL_LIST,
            ),
            custom_individual_list_field: api.field(
                CUSTOM_LEVEL_IN_WEAPON,
                c"_IndividualLevelInWeapon",
                INDIVIDUAL_LEVEL_LIST,
            ),
            custom_limit_break_list_field: api.field(
                CUSTOM_LEVEL_IN_WEAPON,
                c"_LimitBreakLevelInWeapon",
                LIMIT_BREAK_LEVEL_LIST,
            ),
            common_list_count: api
                .method(COMMON_LEVEL_LIST, c"get_Count", c"System.Int32", 0)
                .ok(),
            common_list_item: api.method_any_return(COMMON_LEVEL_LIST, c"get_Item", 1),
            individual_list_count: api
                .method(INDIVIDUAL_LEVEL_LIST, c"get_Count", c"System.Int32", 0)
                .ok(),
            individual_list_item: api.method_any_return(INDIVIDUAL_LEVEL_LIST, c"get_Item", 1),
            limit_break_list_count: api
                .method(LIMIT_BREAK_LEVEL_LIST, c"get_Count", c"System.Int32", 0)
                .ok(),
            limit_break_list_item: api.method_any_return(LIMIT_BREAK_LEVEL_LIST, c"get_Item", 1),
            level_now_field: api.field(LEVEL_IN_WEAPON, c"_NowLevel", c"System.Int32"),
            equip_request_mount_disp_off: api
                .method(
                    PLAYER_EQUIPMENT,
                    c"requestStorageWeaponDispOff(chainsaw.PlayerEquipment.MountDispRequestType)",
                    c"System.Void",
                    1,
                )
                .or_else(|_| {
                    api.method(
                        PLAYER_EQUIPMENT,
                        c"requestStorageWeaponDispOff",
                        c"System.Void",
                        1,
                    )
                })
                .ok(),
            equip_cancel_mount_disp_off: api
                .method(
                    PLAYER_EQUIPMENT,
                    c"cancelStorageWeaponDispOff(chainsaw.PlayerEquipment.MountDispRequestType)",
                    c"System.Void",
                    1,
                )
                .or_else(|_| {
                    api.method(
                        PLAYER_EQUIPMENT,
                        c"cancelStorageWeaponDispOff",
                        c"System.Void",
                        1,
                    )
                })
                .ok(),
            char_body_updater: api
                .method(
                    CHARACTER_CONTEXT,
                    c"get_BodyUpdater",
                    c"chainsaw.CharacterBodyUpdater",
                    0,
                )
                .ok(),
            body_nature_driver_field: api.field(
                PLAYER_BODY_UPDATER,
                c"<NatureConditionDriver>k__BackingField",
                NATURE_CONDITION_DRIVER,
            ),
            nature_current_param_field: api.field(
                NATURE_CONDITION_DRIVER,
                c"_CurrentParam",
                CHARACTER_RAIN_SHADER_PARAM,
            ),
            nature_target_param_field: api.field(
                NATURE_CONDITION_DRIVER,
                c"_TargetParam",
                CHARACTER_RAIN_SHADER_PARAM,
            ),
            nature_disable_shader_field: api.field(
                NATURE_CONDITION_DRIVER,
                c"_DisableApplyShaderParameter",
                c"System.Boolean",
            ),
            rain_wet_rate_field: api.field(
                CHARACTER_RAIN_SHADER_PARAM,
                c"_WetRate",
                c"System.Single",
            ),
            rain_rate_field: api.field(
                CHARACTER_RAIN_SHADER_PARAM,
                c"_RainRate",
                c"System.Single",
            ),
        }
    }

    pub(super) fn remove_item_available(&self) -> bool {
        self.cs_reduce_item.is_some() || self.inv_reduce_item.is_some()
    }

    pub(super) fn weapon_upgrades_available(&self) -> bool {
        self.weapon_get_custom_level.is_some() && self.level_now_field.is_some()
    }

    pub(super) fn holster_hide_available(&self) -> bool {
        self.equip_request_mount_disp_off.is_some()
    }

    pub(super) fn wet_dirty_available(&self) -> bool {
        self.char_body_updater.is_some()
            && self.body_nature_driver_field.is_some()
            && self.nature_current_param_field.is_some()
            && self.rain_wet_rate_field.is_some()
    }

    pub(super) fn available(&self) -> bool {
        self.generate_item.is_some() && self.cs_pickup_item.is_some()
    }
}

pub(super) struct VisibilityStealthTargets {
    pub(super) stealth_hooked: bool,
    pub(super) go_get_draw_self: Option<Method>,
    pub(super) go_set_draw_self: Option<Method>,
    pub(super) transform_get_child: Option<Method>,
    pub(super) transform_get_next: Option<Method>,
    pub(super) transform_get_game_object: Option<Method>,
    pub(super) component_get_game_object: Option<Method>,
    pub(super) camera_set_enabled: Option<Method>,
    pub(super) active_gui_type_bit0_field: Option<Field>,
}

impl VisibilityStealthTargets {
    pub(super) fn resolve(api: Api) -> Self {
        let mut stealth_hooks = 0usize;
        for (name, ret_ty, argc) in [
            (c"addHate(via.GameObject, System.Single)", c"System.Void", 2),
            (
                c"find(via.GameObject, chainsaw.HateTargetInfo.FindSourceType)",
                c"System.Void",
                2,
            ),
            (
                c"attention(via.GameObject, via.GameObject, via.vec3, System.Single, chainsaw.HateTargetInfo.FindSourceType)",
                c"System.Void",
                5,
            ),
        ] {
            if let Ok(method) = api.method(HATE_CONTROLLER, name, ret_ty, argc)
                && api
                    .add_hook(method, Some(pre_block_stealth), None, false)
                    .is_some()
            {
                stealth_hooks += 1;
            }
        }
        for (name, ret_ty) in [
            (c"get_CurrentTarget", c"chainsaw.HateTargetInfo"),
            (c"get_FindState", c"chainsaw.HateTargetInfo.FindStateType"),
        ] {
            if let Ok(method) = api.method(HATE_CONTROLLER, name, ret_ty, 0)
                && api
                    .add_hook(method, None, Some(post_block_stealth_zero), false)
                    .is_some()
            {
                stealth_hooks += 1;
            }
        }

        Self {
            stealth_hooked: stealth_hooks > 0,
            go_get_draw_self: api
                .method(VIA_GAME_OBJECT, c"get_DrawSelf", c"System.Boolean", 0)
                .ok(),
            go_set_draw_self: api
                .method(
                    VIA_GAME_OBJECT,
                    c"set_DrawSelf(System.Boolean)",
                    c"System.Void",
                    1,
                )
                .ok(),
            transform_get_child: api
                .method(VIA_TRANSFORM, c"get_Child", VIA_TRANSFORM, 0)
                .ok(),
            transform_get_next: api
                .method(VIA_TRANSFORM, c"get_Next", VIA_TRANSFORM, 0)
                .ok(),
            transform_get_game_object: api
                .method(VIA_TRANSFORM, c"get_GameObject", VIA_GAME_OBJECT, 0)
                .ok(),
            component_get_game_object: api
                .method(VIA_COMPONENT, c"get_GameObject", VIA_GAME_OBJECT, 0)
                .ok(),
            camera_set_enabled: api
                .method(
                    VIA_CAMERA,
                    c"set_Enabled(System.Boolean)",
                    c"System.Void",
                    1,
                )
                .or_else(|_| api.method(VIA_CAMERA, c"set_Enabled", c"System.Void", 1))
                .ok(),
            active_gui_type_bit0_field: api.field(
                PLAYER_GUI_OPEN_CLOSE_DATA,
                c"<ActiveGuiTypeBit_0>k__BackingField",
                c"System.UInt64",
            ),
        }
    }

    pub(super) fn hide_character_available(&self, convenience: &ConvenienceTargets) -> bool {
        convenience.char_body_game_object.is_some()
            && self.go_get_draw_self.is_some()
            && self.go_set_draw_self.is_some()
    }

    pub(super) fn blackout_pause_menu_available(&self, convenience: &ConvenienceTargets) -> bool {
        convenience.get_main_camera.is_some()
            && convenience.go_get_component.is_some()
            && convenience.gui_get_open_close_data.is_some()
            && self.camera_set_enabled.is_some()
            && self.active_gui_type_bit0_field.is_some()
    }
}

impl Game {
    pub(super) fn process_health_and_god_mode(
        &self,
        api: Api,
        state: &mut GameState,
        player: Object,
        settings: &CheatSettings,
        set_health: Option<i32>,
        restore_full_health: bool,
    ) -> Option<Meter> {
        let hit_point = api.object(self.hit_point, player)?;
        let player_addr = player.addr();
        let should_sync_god = settings.god_mode
            || state
                .last_god_mode
                .is_some_and(|(prev_addr, prev)| prev_addr != player_addr || prev);

        if should_sync_god && self.capabilities.god_mode {
            let enabled = settings.god_mode;
            if let Some(method) = self.god_mode.player_set_invincible {
                let _ = api.set_bool(method, player, enabled);
            }
            if let Some(method) = self.god_mode.set_invincible {
                let _ = api.set_bool(method, hit_point, enabled);
            }
            if let Some(method) = self.god_mode.set_no_damage {
                let _ = api.set_bool(method, hit_point, enabled);
            }
            state.last_god_mode = Some((player_addr, enabled));
        }

        let mut meter = Meter::read(
            api.integer(self.health, hit_point)?,
            api.integer(self.max_health, hit_point)?,
        )?;

        if meter.needs_refill(
            settings.keep_health_full || settings.god_mode || restore_full_health,
            false,
        ) {
            api.set_integer(self.set_health, hit_point, meter.maximum)?;
            meter.current = api.integer(self.health, hit_point)?;
        } else if let Some(target) = set_health
            && meter.current > 0
            && meter.maximum > 0
        {
            let clamped = target.clamp(1, meter.maximum);
            if clamped != meter.current {
                api.set_integer(self.set_health, hit_point, clamped)?;
                meter.current = api.integer(self.health, hit_point)?;
            }
        }
        Some(meter)
    }

    pub(super) fn apply_move_speed(
        &self,
        api: Api,
        state: &mut GameState,
        player: Object,
        settings: &CheatSettings,
    ) {
        if !self.capabilities.move_speed {
            return;
        }
        let Some(param_getter) = self.move_speed.character_parameter else {
            return;
        };
        let Some(param) = api.object(param_getter, player) else {
            return;
        };
        let mayhem = if settings.player_mayhem { 1.35 } else { 1.0 };
        let walk_mult = (settings.move_speed * settings.player_walk_speed * mayhem).clamp(0.1, 8.0);
        let run_mult = (settings.move_speed * settings.player_run_speed * mayhem).clamp(0.1, 8.0);
        let combined_key = walk_mult * 100.0 + run_mult;
        let is_default =
            (walk_mult - DEFAULT_SPEED).abs() <= 0.001 && (run_mult - DEFAULT_SPEED).abs() <= 0.001;

        for field in self.move_speed.userdata_fields.into_iter().flatten() {
            let Some(userdata) = api.object_field(field, param) else {
                continue;
            };
            let addr = userdata.addr();
            if let Some(&(baseline, applied_key)) = state.speed_baselines.get(&addr) {
                if (applied_key - combined_key).abs() <= 0.01 {
                    continue;
                }
                self.write_speed_fields(api, userdata, baseline, walk_mult, run_mult);
                state.speed_baselines.insert(addr, (baseline, combined_key));
            } else if !is_default {
                let Some(baseline) = self.read_speed_baseline(api, userdata) else {
                    continue;
                };
                self.write_speed_fields(api, userdata, baseline, walk_mult, run_mult);
                state.speed_baselines.insert(addr, (baseline, combined_key));
            }
        }
    }

    pub(super) fn read_speed_baseline(
        &self,
        api: Api,
        userdata: Object,
    ) -> Option<[f32; MOVE_SPEED_FIELDS.len()]> {
        let mut baseline = [1.0f32; MOVE_SPEED_FIELDS.len()];
        let mut read_any = false;
        for (dst, field) in baseline.iter_mut().zip(self.move_speed.speed_fields) {
            if let Some(field) = field
                && let Some(val) = api.f32_field(field, userdata)
                && val.is_finite()
                && val > 0.0
            {
                *dst = val;
                read_any = true;
            }
        }
        read_any.then_some(baseline)
    }

    pub(super) fn write_speed_fields(
        &self,
        api: Api,
        userdata: Object,
        baseline: [f32; MOVE_SPEED_FIELDS.len()],
        walk_mult: f32,
        run_mult: f32,
    ) {
        for (idx, (base, field)) in baseline
            .iter()
            .zip(self.move_speed.speed_fields)
            .enumerate()
        {
            if let Some(field) = field {
                let mult = if matches!(idx, 1 | 3 | 6) {
                    run_mult
                } else {
                    walk_mult
                };
                let _ = api.set_f32_field(field, userdata, base * mult);
            }
        }
    }

    pub(super) fn apply_fit_crosshair(
        &self,
        api: Api,
        state: &mut GameState,
        head: Object,
        enabled: bool,
    ) {
        if !self.capabilities.fit_crosshair {
            return;
        }
        let Some(equip_weapon) = self.weapon_feel.equip_weapon else {
            return;
        };
        let Some(reticle_fit_param) = self.weapon_feel.reticle_fit_param else {
            return;
        };
        let Some(equipment) = api.object(self.equipment, head) else {
            return;
        };
        let Some(arms) = api.object(equip_weapon, equipment) else {
            return;
        };
        let Some(param) = api.object(reticle_fit_param, arms) else {
            return;
        };
        let addr = param.addr();
        if let Some(&(baseline, applied)) = state.reticle_baselines.get(&addr) {
            if applied != enabled {
                let values = if enabled {
                    RETICLE_FIT_TARGET_VALUES
                } else {
                    baseline
                };
                self.write_reticle_fields(api, param, values);
                state.reticle_baselines.insert(addr, (baseline, enabled));
            }
        } else if enabled {
            let Some(baseline) = self.read_reticle_baseline(api, param) else {
                return;
            };
            self.write_reticle_fields(api, param, RETICLE_FIT_TARGET_VALUES);
            state.reticle_baselines.insert(addr, (baseline, true));
        }
        if !enabled {
            // Drop any previously equipped weapons' entries so switching weapons
            // while Fit Crosshair was enabled cannot block hot-reload cleanup.
            state.reticle_baselines.clear();
        }
    }

    pub(super) fn read_reticle_baseline(
        &self,
        api: Api,
        param: Object,
    ) -> Option<[f32; RETICLE_FIT_FIELDS.len()]> {
        let mut baseline = [0.0f32; RETICLE_FIT_FIELDS.len()];
        for (dst, field) in baseline.iter_mut().zip(self.weapon_feel.reticle_fit_fields) {
            let val = api.f32_field(field?, param)?;
            if !val.is_finite() {
                return None;
            }
            *dst = val;
        }
        Some(baseline)
    }

    pub(super) fn write_reticle_fields(
        &self,
        api: Api,
        param: Object,
        values: [f32; RETICLE_FIT_FIELDS.len()],
    ) {
        for (val, field) in values.into_iter().zip(self.weapon_feel.reticle_fit_fields) {
            if let Some(field) = field {
                let _ = api.set_f32_field(field, param, val);
            }
        }
    }

    pub(super) fn process_character_visibility(
        &self,
        api: Api,
        state: &mut GameState,
        player: Object,
        settings: &CheatSettings,
    ) {
        if let Some(get_body) = self.convenience.char_body_game_object
            && let Some(player_body) = api.object(get_body, player)
        {
            self.sync_game_object_tree_visibility(
                api,
                player_body,
                settings.hide_player_model,
                &mut state.hidden_player_objects,
            );
        }

        if settings.hide_partner_model || !state.hidden_partner_objects.is_empty() {
            let mut visited_partner = false;
            if let (
                Some(manager),
                Some(list_field),
                Some(get_count),
                Some(get_item),
                Some(get_body),
            ) = (
                api.singleton(CHARACTER_MANAGER),
                self.convenience.partner_list_field,
                self.convenience.partner_list_count,
                self.convenience.partner_list_item,
                self.convenience.char_body_game_object,
            ) && let Some(list) = api.object_field(list_field, manager)
                && let Some(count) = api.integer(get_count, list)
            {
                for index in 0..count.max(0) {
                    if let Some(partner) = api.object_with_i32(get_item, list, index)
                        && api.boolean(self.context_ready, partner).unwrap_or(false)
                        && !api
                            .boolean(self.context_eliminated, partner)
                            .unwrap_or(true)
                        && let Some(partner_body) = api.object(get_body, partner)
                    {
                        visited_partner = true;
                        self.sync_game_object_tree_visibility(
                            api,
                            partner_body,
                            settings.hide_partner_model,
                            &mut state.hidden_partner_objects,
                        );
                    }
                }
            }
            if !settings.hide_partner_model && !visited_partner {
                state.hidden_partner_objects.clear();
            }
        }
    }

    pub(super) fn sync_game_object_tree_visibility(
        &self,
        api: Api,
        root_go: Object,
        hide: bool,
        saved_draw_self: &mut HashMap<usize, bool>,
    ) {
        if !hide && saved_draw_self.is_empty() {
            return;
        }
        let (Some(get_draw), Some(set_draw)) = (
            self.visibility_stealth.go_get_draw_self,
            self.visibility_stealth.go_set_draw_self,
        ) else {
            return;
        };

        let mut stack = Vec::with_capacity(32);
        stack.push(root_go);
        let mut visited = 0usize;

        while let Some(go) = stack.pop() {
            if visited >= 256 {
                break;
            }
            visited += 1;

            let addr = go.addr();
            if hide {
                if let Some(current) = api.boolean(get_draw, go) {
                    saved_draw_self.entry(addr).or_insert(current);
                    if current {
                        let _ = api.set_bool(set_draw, go, false);
                    }
                }
            } else if let Some(orig) = saved_draw_self.remove(&addr) {
                let _ = api.set_bool(set_draw, go, orig);
            }

            if let (Some(get_tf), Some(get_child), Some(get_next), Some(get_go)) = (
                self.camera.go_get_transform,
                self.visibility_stealth.transform_get_child,
                self.visibility_stealth.transform_get_next,
                self.visibility_stealth.transform_get_game_object,
            ) && let Some(tf) = api.object(get_tf, go)
            {
                let mut child_tf = api.object(get_child, tf);
                let mut siblings = 0usize;
                while let Some(ctf) = child_tf {
                    if siblings >= 64 {
                        break;
                    }
                    siblings += 1;
                    if let Some(child_go) = api.object(get_go, ctf) {
                        stack.push(child_go);
                    }
                    child_tf = api.object(get_next, ctf);
                }
            }
        }

        if !hide {
            saved_draw_self.clear();
        }
    }

    pub(super) fn process_partners(
        &self,
        api: Api,
        state: &mut GameState,
        settings: &CheatSettings,
        set_health: Option<i32>,
    ) -> Option<Meter> {
        let (Some(manager), Some(list_field), Some(get_count), Some(get_item)) = (
            api.singleton(CHARACTER_MANAGER),
            self.convenience.partner_list_field,
            self.convenience.partner_list_count,
            self.convenience.partner_list_item,
        ) else {
            return None;
        };
        let list = api.object_field(list_field, manager)?;
        let count = api.integer(get_count, list)?;
        let should_sync_god = settings.partner_god_mode
            || state
                .last_partner_god_mode
                .is_some_and(|prev| prev != settings.partner_god_mode);
        let mut reported: Option<Meter> = None;
        let mut synced_any = false;

        for index in 0..count.max(0) {
            let Some(partner) = api.object_with_i32(get_item, list, index) else {
                continue;
            };
            if !api.boolean(self.context_ready, partner).unwrap_or(false)
                || api
                    .boolean(self.context_eliminated, partner)
                    .unwrap_or(true)
            {
                continue;
            }
            let Some(hit_point) = api.object(self.hit_point, partner) else {
                continue;
            };

            if should_sync_god && self.capabilities.god_mode {
                let enabled = settings.partner_god_mode;
                if let Some(method) = self.god_mode.player_set_invincible {
                    let _ = api.set_bool(method, partner, enabled);
                }
                if let Some(method) = self.god_mode.set_invincible {
                    let _ = api.set_bool(method, hit_point, enabled);
                }
                if let Some(method) = self.god_mode.set_no_damage {
                    let _ = api.set_bool(method, hit_point, enabled);
                }
                synced_any = true;
            }

            let (Some(cur), Some(max)) = (
                api.integer(self.health, hit_point),
                api.integer(self.max_health, hit_point),
            ) else {
                continue;
            };
            let Some(mut meter) = Meter::read(cur, max) else {
                continue;
            };

            if meter.needs_refill(settings.partner_god_mode, false) {
                let _ = api.set_integer(self.set_health, hit_point, meter.maximum);
                if let Some(updated) = api.integer(self.health, hit_point) {
                    meter.current = updated;
                }
            } else if let Some(target) = set_health
                && meter.current > 0
                && meter.maximum > 0
            {
                let clamped = target.clamp(1, meter.maximum);
                if clamped != meter.current {
                    let _ = api.set_integer(self.set_health, hit_point, clamped);
                    if let Some(updated) = api.integer(self.health, hit_point) {
                        meter.current = updated;
                    }
                }
            }

            if reported.is_none() {
                reported = Some(meter);
            }
        }

        if synced_any || !settings.partner_god_mode {
            state.last_partner_god_mode = Some(settings.partner_god_mode);
        }
        reported
    }

    pub(super) fn spawn_item_to_inventory(&self, api: Api, head: Object, item_id: i32, count: i32) {
        let Some(generate) = self.item_adder.generate_item else {
            return;
        };
        let clamped_count = count.clamp(1, 999);
        let Some(item) = api.call_generate_item(generate, item_id, clamped_count) else {
            api.log_str(&format!(
                "ItemAdder: generateItem failed for item_id={item_id} count={clamped_count}."
            ));
            return;
        };

        const EXCLUSIVE_UPGRADE_TICKET_ID: i32 = 120_867_200;
        if item_id == EXCLUSIVE_UPGRADE_TICKET_ID {
            if let (Some(get_ctrl), Some(add_item)) = (
                self.item_adder.treasure_controller,
                self.item_adder.treasure_add_item,
            ) && let Some(ctrl) = api.object(get_ctrl, head)
                && api.object_with_object(add_item, ctrl, item).is_some()
            {
                api.log_str(&format!(
                    "ItemAdder: added item_id={item_id} x{clamped_count} to TreasureInventory."
                ));
                return;
            }
            api.log_str(&format!(
                "ItemAdder: TreasureInventory add failed for item_id={item_id}."
            ));
            return;
        }
        let controllers: [(Option<Method>, Option<Method>, &str); 4] = [
            (
                Some(self.inventory),
                self.item_adder.cs_pickup_item,
                "CsInventory",
            ),
            (
                self.item_adder.key_controller,
                self.item_adder.key_pickup_item,
                "KeyItemInventory",
            ),
            (
                self.item_adder.treasure_controller,
                self.item_adder.treasure_pickup_item,
                "TreasureInventory",
            ),
            (
                self.item_adder.unique_controller,
                self.item_adder.unique_pickup_item,
                "UniqueInventory",
            ),
        ];

        for (get_ctrl, pickup, label) in controllers {
            if let (Some(get_ctrl), Some(pickup)) = (get_ctrl, pickup)
                && let Some(ctrl) = api.object(get_ctrl, head)
                && api.boolean_with_object(pickup, ctrl, item) == Some(true)
            {
                api.log_str(&format!(
                    "ItemAdder: added item_id={item_id} x{clamped_count} to {label}."
                ));
                return;
            }
        }
        api.log_str(&format!(
            "ItemAdder: pickupItem returned false for item_id={item_id} (case may be full)."
        ));
    }

    pub(super) fn process_currency(
        &self,
        api: Api,
        actions: &ActionRequests,
        snapshot: &mut Snapshot,
    ) {
        snapshot.ptas = sync_currency_singleton(
            api,
            INVENTORY_MANAGER,
            self.currency.curr_ptas,
            self.currency.set_ptas,
            self.currency.set_curr_ptas,
            self.currency.curr_ptas_field,
            actions.set_ptas,
            actions.add_ptas,
        );
        snapshot.spinels = sync_currency_singleton(
            api,
            IN_GAME_SHOP_MANAGER,
            self.currency.curr_spinels,
            self.currency.set_spinels,
            self.currency.set_curr_spinels,
            self.currency.curr_spinels_field,
            actions.set_spinels,
            actions.add_spinels,
        );

        if let Some(records) = api.singleton(GAME_RECORD_MANAGER)
            && let Some(getter) = self.currency.get_ex_point
        {
            if actions.add_extra_points != 0
                && let Some(adder) = self.currency.add_ex_point
            {
                let _ = api.set_integer(adder, records, actions.add_extra_points);
            }
            snapshot.extra_points = api.integer(getter, records);
        }
    }

    pub(super) fn resolve_cs_inventory(&self, api: Api, head: Object) -> Option<Object> {
        let Some(inventory) = api.object(self.inventory, head) else {
            record_ammo_stage(api, STAGE_INVENTORY_MISSING);
            return None;
        };
        api.object(self.cs_inventory, inventory)
    }

    pub(super) fn process_cs_items(
        &self,
        api: Api,
        cs_inventory: Object,
        settings: &CheatSettings,
        repair_once: bool,
        set_durability: Option<i32>,
    ) -> Option<Meter> {
        let list_field = self.cs_inventory_items_field?;
        let list = api.object_field(list_field, cs_inventory)?;
        let count = api.integer(self.cs_list_count, list)?;
        let mut reported_durability: Option<Meter> = None;

        for index in 0..count.max(0) {
            let Some(inv_item) = api.object_with_i32(self.cs_list_item, list, index) else {
                continue;
            };
            let Some(item) = self.read_backing_item(api, inv_item) else {
                continue;
            };

            if let Some(meter) = self.sync_durability(
                api,
                item,
                settings.infinite_durability || repair_once,
                set_durability,
            ) {
                reported_durability = Some(match reported_durability {
                    Some(prev) if prev.current * meter.maximum <= meter.current * prev.maximum => {
                        prev
                    }
                    _ => meter,
                });
            }

            if settings.infinite_items {
                self.refill_infinite_item(api, item);
            }
        }
        reported_durability
    }

    pub(super) fn process_vest(
        &self,
        api: Api,
        head: Object,
        infinite_vest: bool,
        repair_once: bool,
        set_vest: Option<i32>,
    ) -> Option<Meter> {
        let ctrl = api.object(self.vest.controller?, head)?;
        let unique_inv = api.object(self.vest.inventory?, ctrl)?;
        let list = api.object_field(self.vest.items_field?, unique_inv)?;
        let count = api.integer(self.vest.list_count?, list)?;
        let mut best_meter: Option<Meter> = None;

        for index in 0..count.max(0) {
            let Some(inv_item) = api.object_with_i32(self.vest.list_item?, list, index) else {
                continue;
            };
            let Some(item) = self.read_backing_item(api, inv_item) else {
                continue;
            };
            if let Some(meter) =
                self.sync_durability(api, item, infinite_vest || repair_once, set_vest)
            {
                best_meter = Some(best_meter.map_or(meter, |prev| {
                    if meter.maximum >= prev.maximum {
                        meter
                    } else {
                        prev
                    }
                }));
            }
        }

        if best_meter.is_none()
            && let Some(method) = self.vest.armor_durability
            && let Some(dur) = api.integer(method, ctrl)
            && dur > 0
        {
            best_meter = Some(Meter {
                current: dur,
                maximum: dur.max(1000),
            });
        }
        best_meter
    }

    pub(super) fn sync_durability(
        &self,
        api: Api,
        item: Object,
        refill: bool,
        set_value: Option<i32>,
    ) -> Option<Meter> {
        let get_cur = self.items.durability?;
        let get_max = self.items.max_durability?;
        let cur = api.integer(get_cur, item)?;
        let max = api.integer(get_max, item)?;
        let mut meter = Meter::read(cur, max)?;
        let target = if meter.needs_refill(refill, true) {
            Some(meter.maximum)
        } else {
            set_value
                .map(|v| v.clamp(0, meter.maximum))
                .filter(|&v| v != meter.current)
        };
        if let Some(target) = target
            && let Some(updated) = write_i32_with_fallbacks(
                api,
                item,
                target,
                get_cur,
                self.items.set_durability,
                None,
                self.items.durability_field,
            )
        {
            meter.current = updated;
        }
        Some(meter)
    }

    pub(super) fn refill_infinite_item(&self, api: Api, item: Object) {
        let Some(item_id) = self
            .items
            .item_id
            .and_then(|method| api.integer(method, item))
            .or_else(|| {
                self.items
                    .item_id_field
                    .and_then(|field| api.i32_field(field, item))
            })
        else {
            return;
        };
        if !is_infinite_item_id(item_id) {
            return;
        }

        let Some(cur) = self
            .items
            .count_field
            .and_then(|field| api.i32_field(field, item))
            .or_else(|| {
                self.items
                    .count
                    .and_then(|method| api.integer(method, item))
            })
        else {
            return;
        };
        if (1..INFINITE_ITEM_COUNT).contains(&cur) {
            // Write directly to _CurrentItemCount so single-stack items (grenades, eggs, herbs) keep 999 instead of clamping to StackMax.
            if let Some(field) = self.items.count_field {
                let _ = api.set_i32_field(field, item, INFINITE_ITEM_COUNT);
            } else if let Some(setter) = self.items.set_count {
                let _ = api.set_integer(setter, item, INFINITE_ITEM_COUNT);
            }
        }
    }

    pub fn ammo(
        &self,
        api: Api,
        head: Object,
        infinite_ammo: bool,
        refill_once: bool,
        set_ammo: Option<i32>,
    ) -> Option<Meter> {
        let Some((source, weapon, mut meter)) = self.equipped_firearm(api, head) else {
            if refill_once {
                api.log(c"Refill magazine clicked, but no firearm WeaponItem was found.");
            }
            return None;
        };
        let weapon_id = self
            .weapon_id
            .and_then(|method| api.integer(method, weapon))
            .unwrap_or(-1);
        if LOGGED_AMMO_STAGE.swap(STAGE_WEAPON_READY, Ordering::Relaxed) != STAGE_WEAPON_READY {
            api.log_str(&format!(
                "Ammo status: firearm resolved via {source} (ptr=0x{:x}, weapon_id={weapon_id}, cur={}, max={}).",
                weapon.addr(),
                meter.current,
                meter.maximum
            ));
        }

        if meter.needs_refill(infinite_ammo || refill_once, true) {
            meter.current =
                self.refill_weapon(api, source, weapon, weapon_id, meter, refill_once)?;
        } else if let Some(target) = set_ammo {
            let clamped = target.clamp(0, meter.maximum);
            if clamped != meter.current
                && let Some(updated) = write_i32_with_fallbacks(
                    api,
                    weapon,
                    clamped,
                    self.ammo,
                    Some(self.set_ammo),
                    Some(self.force_set_ammo),
                    self.ammo_count_field,
                )
            {
                meter.current = updated;
            }
        } else if refill_once {
            api.log_str(&format!(
                "Refill magazine clicked via {source} (ptr=0x{:x}, weapon_id={weapon_id}, cur={}, max={}); already full.",
                weapon.addr(),
                meter.current,
                meter.maximum
            ));
        }
        Some(meter)
    }

    pub(super) fn equipped_firearm(
        &self,
        api: Api,
        head: Object,
    ) -> Option<(&'static str, Object, Meter)> {
        let target_id = self.active_weapon_id(api, head);
        if let Some(cs_inventory) = self.resolve_cs_inventory(api, head)
            && let Some(found) = self
                .scan_cs_inventory(api, cs_inventory, target_id)
                .or_else(|| self.equipped_cs_slot(api, cs_inventory, target_id, true))
                .or_else(|| self.equipped_cs_slot(api, cs_inventory, None, false))
        {
            return Some(found);
        }

        record_ammo_stage(api, STAGE_NO_FIREARM);
        None
    }

    pub(super) fn read_backing_item(&self, api: Api, inv_item: Object) -> Option<Object> {
        self.inv_item_field
            .and_then(|field| api.object_field(field, inv_item))
            .or_else(|| api.object(self.inv_item_inner, inv_item))
    }

    pub(super) fn equipped_cs_slot(
        &self,
        api: Api,
        cs_inventory: Object,
        target_id: Option<i32>,
        require_target_match: bool,
    ) -> Option<(&'static str, Object, Meter)> {
        for (source, equip_type) in [("cs_main", EQUIP_TYPE_MAIN), ("cs_sub", EQUIP_TYPE_SUB)] {
            if let Some(inv_item) =
                api.object_with_i32(self.cs_equipped_item, cs_inventory, equip_type)
                && let Some(item) = self.read_backing_item(api, inv_item)
                && let Some((w, meter)) = self.read_weapon_meter(api, item)
            {
                let matches = !require_target_match
                    || target_id.is_none_or(|id| self.read_weapon_id(api, w) == Some(id));
                if matches {
                    return Some((source, w, meter));
                }
            }
        }
        None
    }

    pub(super) fn scan_cs_inventory(
        &self,
        api: Api,
        cs_inventory: Object,
        target_id: Option<i32>,
    ) -> Option<(&'static str, Object, Meter)> {
        let list_field = self.cs_inventory_items_field?;
        let list = api.object_field(list_field, cs_inventory)?;
        let count = api.integer(self.cs_list_count, list)?;
        let mut fallback = None;
        for index in 0..count.max(0) {
            if let Some(inv_item) = api.object_with_i32(self.cs_list_item, list, index)
                && let Some(item) = self.read_backing_item(api, inv_item)
                && let Some((w, meter)) = self.read_weapon_meter(api, item)
            {
                if target_id.is_some_and(|id| self.read_weapon_id(api, w) == Some(id)) {
                    return Some(("cs_list_match", w, meter));
                }
                if fallback.is_none() {
                    fallback = Some(("cs_list", w, meter));
                }
            }
        }
        fallback
    }

    pub(super) fn active_weapon_id(&self, api: Api, head: Object) -> Option<i32> {
        let equipment = api.object(self.equipment, head)?;
        for method in [self.equip_weapon_id, self.last_equip_weapon_id]
            .into_iter()
            .flatten()
        {
            if let Some(id) = api.integer(method, equipment)
                && id > 0
            {
                return Some(id);
            }
        }
        None
    }

    pub(super) fn read_weapon_id(&self, api: Api, weapon: Object) -> Option<i32> {
        self.weapon_id
            .and_then(|method| api.integer(method, weapon))
    }

    pub(super) fn read_weapon_meter(&self, api: Api, weapon: Object) -> Option<(Object, Meter)> {
        let meter = Meter::read(
            api.integer(self.ammo, weapon)?,
            api.integer(self.max_ammo, weapon)?,
        )?;
        Some((weapon, meter))
    }

    pub(super) fn refill_weapon(
        &self,
        api: Api,
        source: &str,
        weapon: Object,
        weapon_id: i32,
        meter: Meter,
        log_details: bool,
    ) -> Option<i32> {
        let current = write_i32_with_fallbacks(
            api,
            weapon,
            meter.maximum,
            self.ammo,
            Some(self.set_ammo),
            Some(self.force_set_ammo),
            self.ammo_count_field,
        )?;
        if log_details {
            api.log_str(&format!(
                "Refill magazine via {source} (ptr=0x{:x}, weapon_id={weapon_id}, before={}/{}, after={}/{}).",
                weapon.addr(),
                meter.current,
                meter.maximum,
                current,
                meter.maximum
            ));
        }
        if current < meter.maximum && !LOGGED_REFILL_MISMATCH.swap(true, Ordering::Relaxed) {
            api.log(c"Refill magazine attempted, but ammo count did not reach capacity.");
        }
        Some(current)
    }

    pub(super) fn remove_item_from_player(&self, api: Api, head: Object, item_id: i32, count: i32) {
        let qty = count.clamp(1, 999);
        const EXCLUSIVE_UPGRADE_TICKET_ID: i32 = 120_867_200;
        if item_id != EXCLUSIVE_UPGRADE_TICKET_ID
            && let Some(cs_ctrl) = api.object(self.inventory, head)
        {
            if let Some(reduce) = self.item_adder.cs_reduce_item {
                let _ = api.call_i32_i32(reduce, cs_ctrl, item_id, qty);
                return;
            }
            if let Some(reduce) = self.item_adder.inv_reduce_item {
                let _ = api.call_i32_i32(reduce, cs_ctrl, item_id, qty);
                return;
            }
        }
        if let Some(reduce) = self.item_adder.inv_reduce_item {
            for getter in [
                self.item_adder.key_controller,
                self.item_adder.treasure_controller,
                self.item_adder.unique_controller,
            ]
            .into_iter()
            .flatten()
            {
                if let Some(ctrl) = api.object(getter, head) {
                    let _ = api.call_i32_i32(reduce, ctrl, item_id, qty);
                }
            }
        }
    }

    pub(super) fn apply_weapon_upgrades(
        &self,
        api: Api,
        head: Object,
        upgrade_all: bool,
        unlock_exclusive: bool,
    ) {
        if !upgrade_all && !unlock_exclusive {
            return;
        }
        let Some(cs_ctrl) = api.object(self.inventory, head) else {
            return;
        };
        let Some(cs_inv) = api.object(self.cs_inventory, cs_ctrl) else {
            return;
        };
        let Some(list_field) = self.cs_inventory_items_field else {
            return;
        };
        let Some(list) = api.object_field(list_field, cs_inv) else {
            return;
        };
        let Some(count) = api.integer(self.cs_list_count, list) else {
            return;
        };

        let max_level = 5i32;
        for index in 0..count.max(0) {
            let Some(cs_item) = api.object_with_i32(self.cs_list_item, list, index) else {
                continue;
            };
            let Some(item) = self
                .inv_item_field
                .and_then(|f| api.object_field(f, cs_item))
                .or_else(|| api.object(self.inv_item_inner, cs_item))
            else {
                continue;
            };
            // Check if this item is a WeaponItem by querying its custom level container.
            let Some(get_custom) = self.item_adder.weapon_get_custom_level else {
                continue;
            };
            let Some(custom) = api.object(get_custom, item) else {
                continue;
            };

            let mut touched = false;
            if upgrade_all && let Some(now_field) = self.item_adder.level_now_field {
                for (list_f, count_m, item_m) in [
                    (
                        self.item_adder.custom_common_list_field,
                        self.item_adder.common_list_count,
                        self.item_adder.common_list_item,
                    ),
                    (
                        self.item_adder.custom_individual_list_field,
                        self.item_adder.individual_list_count,
                        self.item_adder.individual_list_item,
                    ),
                ] {
                    if let (Some(lf), Some(cm), Some(im)) = (list_f, count_m, item_m)
                        && let Some(lv_list) = api.object_field(lf, custom)
                        && let Some(n) = api.integer(cm, lv_list)
                    {
                        for i in 0..n.clamp(0, 32) {
                            if let Some(entry) = api.object_with_i32(im, lv_list, i) {
                                let _ = api.set_i32_field(now_field, entry, max_level);
                                touched = true;
                            }
                        }
                    }
                }
            }

            if unlock_exclusive {
                if let (Some(lf), Some(cm), Some(im), Some(now_field)) = (
                    self.item_adder.custom_limit_break_list_field,
                    self.item_adder.limit_break_list_count,
                    self.item_adder.limit_break_list_item,
                    self.item_adder.level_now_field,
                ) && let Some(lv_list) = api.object_field(lf, custom)
                    && let Some(n) = api.integer(cm, lv_list)
                {
                    for i in 0..n.clamp(0, 16) {
                        if let Some(entry) = api.object_with_i32(im, lv_list, i) {
                            let _ = api.set_i32_field(now_field, entry, 1);
                            touched = true;
                        }
                    }
                }
                if let Some(set_lb) = self.item_adder.weapon_set_limit_break {
                    // chainsaw.gui.LimitBreakCustomPattern::Pattern01 = 1
                    let _ = api.set_integer(set_lb, item, 1);
                    touched = true;
                }
            }

            if touched && let Some(on_cust) = self.item_adder.weapon_on_customized {
                let _ = api.call_void(on_cust, item);
            }
        }
    }

    fn apply_character_wet_dirty(
        &self,
        api: Api,
        character: Object,
        never_dirty: bool,
        wet_override: bool,
        wet_value: f32,
    ) {
        if !(never_dirty || wet_override) {
            return;
        }
        if let (Some(get_body_up), Some(driver_f), Some(cur_f), Some(wet_f)) = (
            self.item_adder.char_body_updater,
            self.item_adder.body_nature_driver_field,
            self.item_adder.nature_current_param_field,
            self.item_adder.rain_wet_rate_field,
        ) && let Some(body_up) = api.object(get_body_up, character)
            && let Some(driver) = api.object_field(driver_f, body_up)
        {
            let target_wet = if wet_override {
                wet_value.clamp(0.0, 1.0)
            } else {
                0.0
            };
            if let Some(cur_param) = api.object_field(cur_f, driver) {
                let _ = api.set_f32_field(wet_f, cur_param, target_wet);
                if let Some(rain_f) = self.item_adder.rain_rate_field {
                    let _ = api.set_f32_field(rain_f, cur_param, target_wet);
                }
            }
            if let Some(tgt_f) = self.item_adder.nature_target_param_field
                && let Some(tgt_param) = api.object_field(tgt_f, driver)
            {
                let _ = api.set_f32_field(wet_f, tgt_param, target_wet);
                if let Some(rain_f) = self.item_adder.rain_rate_field {
                    let _ = api.set_f32_field(rain_f, tgt_param, target_wet);
                }
            }
            if let Some(dis_f) = self.item_adder.nature_disable_shader_field {
                let _ = api.set_i32_field(dis_f, driver, 0);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply_player_and_partner_extras(
        &self,
        api: Api,
        state: &mut GameState,
        player: Object,
        head: Option<Object>,
        settings: &CheatSettings,
        actions: &mut ActionRequests,
        snapshot: &mut Snapshot,
    ) {
        // Pose-step timers (~45ms advance per click while animation is frozen)
        let now = Instant::now();
        if actions.step_player_pose {
            state.player_pose_step_until = Some(now + Duration::from_millis(45));
        }
        if actions.step_partner_pose {
            state.partner_pose_step_until = Some(now + Duration::from_millis(45));
        }
        let player_stepping = match state.player_pose_step_until {
            Some(until) if now < until => true,
            Some(_) => {
                state.player_pose_step_until = None;
                false
            }
            None => false,
        };
        let partner_stepping = match state.partner_pose_step_until {
            Some(until) if now < until => true,
            Some(_) => {
                state.partner_pose_step_until = None;
                false
            }
            None => false,
        };

        // 1. Player Scale, TimeScale / Freeze Animation, and live Yaw
        let player_body_go = self
            .convenience
            .char_body_game_object
            .and_then(|m| api.object(m, player));
        if let Some(body_go) = player_body_go {
            let p_scale_active =
                (settings.player_scale - crate::config::DEFAULT_CHAR_SCALE).abs() > 0.01;
            if p_scale_active {
                let orig = match state.player_scale_baseline {
                    Some((addr, s)) if addr == body_go.addr() => s,
                    _ => {
                        let s = self
                            .read_object_local_scale(api, body_go)
                            .unwrap_or([1.0, 1.0, 1.0]);
                        state.player_scale_baseline = Some((body_go.addr(), s));
                        s
                    }
                };
                self.write_object_local_scale(
                    api,
                    body_go,
                    [
                        orig[0] * settings.player_scale,
                        orig[1] * settings.player_scale,
                        orig[2] * settings.player_scale,
                    ],
                );
            } else if let Some((addr, orig)) = state.player_scale_baseline.take()
                && addr == body_go.addr()
            {
                self.write_object_local_scale(api, body_go, orig);
            }

            let player_frozen = settings.freeze_player_animation || settings.freeze_all_characters;
            let player_ts_override = player_frozen
                || (settings.player_time_scale - DEFAULT_PLAYER_TIME_SCALE).abs() > 0.01;
            let effective_player_ts = if player_frozen {
                if player_stepping { 1.0 } else { 0.0 }
            } else {
                settings.player_time_scale
            };
            if player_ts_override {
                let orig = match state.player_time_scale_baseline {
                    Some((addr, ts)) if addr == body_go.addr() => ts,
                    _ => {
                        let ts = self
                            .convenience
                            .go_get_time_scale
                            .and_then(|m| api.float(m, body_go))
                            .filter(|v| v.is_finite() && *v > 0.0)
                            .unwrap_or(1.0);
                        state.player_time_scale_baseline = Some((body_go.addr(), ts));
                        ts
                    }
                };
                if let Some(set_ts) = self.convenience.go_set_time_scale {
                    let _ = api.set_float(set_ts, body_go, orig * effective_player_ts);
                }
            } else if let Some((addr, orig)) = state.player_time_scale_baseline.take()
                && addr == body_go.addr()
                && let Some(set_ts) = self.convenience.go_set_time_scale
            {
                let _ = api.set_float(set_ts, body_go, orig);
            }

            if crate::debug::rpc_enabled() {
                snapshot.player_time_scale = self
                    .convenience
                    .go_get_time_scale
                    .and_then(|method| api.float(method, body_go));
            }

            if let (Some(get_tf), Some(get_rot)) = (
                self.camera.go_get_transform,
                self.camera.transform_get_rotation,
            ) && let Some(tf) = api.object(get_tf, body_go)
                && let Some(q) = api.vec3(get_rot, tf)
            {
                let fwd = quat_rotate_vec3([q.x, q.y, q.z, q.w], [0.0, 0.0, 1.0]);
                snapshot.player_yaw = Some(fwd[0].atan2(fwd[2]));
            }
        }

        // 2. Partner Control Suite:
        //    - Partner BodyGameObject addr sync (for HateController anti-kidnap hook)
        //    - Snapshot partner position / yaw / kidnapped state
        //    - Scale, Speed & Freeze Animation (TimeScale = 0.0 + Step +1)
        //    - Freeze Position (disable CharacterController + per-frame lock)
        //    - Anti-overlap Teleport to player (1.5m forward), Beside me (0.85m right), XYZ, Yaw, Face player/each other
        //    - Anti-kidnap (set_IsPermitKidnapped) & One-click Rescue
        //    - Partner Never Dirty / Wet Value
        let partner_scale_active =
            (settings.partner_scale - crate::config::DEFAULT_CHAR_SCALE).abs() > 0.01;
        let partner_frozen = settings.freeze_partner_animation || settings.freeze_all_characters;
        let partner_speed_override =
            partner_frozen || (settings.partner_speed - DEFAULT_SPEED).abs() > 0.01;
        let effective_partner_speed = if partner_frozen {
            if partner_stepping { 1.0 } else { 0.0 }
        } else {
            settings.partner_speed
        };

        let player_front_target = snapshot.player_pos.map(|p| {
            let yaw = snapshot.camera_yaw.unwrap_or(0.0);
            let (sy, cy) = yaw.sin_cos();
            Vec3::new(p[0] - sy * 1.5, p[1] + 0.1, p[2] - cy * 1.5)
        });
        let player_beside_target = snapshot.player_pos.map(|p| {
            let yaw = snapshot.player_yaw.unwrap_or(0.0);
            let (sy, cy) = yaw.sin_cos();
            // Local +Z forward = (sin(yaw), 0, cos(yaw)); right side = (cos(yaw), 0, -sin(yaw))
            Vec3::new(p[0] + cy * 0.85, p[1] + 0.05, p[2] - sy * 0.85)
        });
        let explicit_partner_target = actions
            .teleport_partner_to
            .filter(|[x, y, z]| x.is_finite() && y.is_finite() && z.is_finite())
            .map(|[x, y, z]| Vec3::new(x, y, z))
            .or_else(|| {
                (actions.teleport_partner_to_free_cam && state.free_cam_active).then(|| {
                    Vec3::new(
                        state.free_cam_pos[0],
                        state.free_cam_pos[1],
                        state.free_cam_pos[2],
                    )
                })
            })
            .or_else(|| {
                actions
                    .partner_beside_player
                    .then_some(player_beside_target)
                    .flatten()
            })
            .or_else(|| {
                (actions.teleport_partner || actions.rescue_partner)
                    .then_some(player_front_target)
                    .flatten()
            });

        let mut partner_body_addrs = [0usize; 4];
        let mut partner_body_count = 0usize;
        let mut visited_any_partner = false;
        let mut first_partner_for_swap: Option<(Object, Object)> = None;
        let mut partner_for_appearance = None;

        if let (Some(manager), Some(list_field), Some(get_count), Some(get_item)) = (
            api.singleton(CHARACTER_MANAGER),
            self.convenience.partner_list_field,
            self.convenience.partner_list_count,
            self.convenience.partner_list_item,
        ) && let Some(list) = api.object_field(list_field, manager)
            && let Some(count) = api.integer(get_count, list)
        {
            for idx in 0..count.max(0) {
                let Some(partner) = api.object_with_i32(get_item, list, idx) else {
                    continue;
                };
                if !api.boolean(self.context_ready, partner).unwrap_or(false)
                    || api
                        .boolean(self.context_eliminated, partner)
                        .unwrap_or(true)
                {
                    continue;
                }
                let Some(go) = self
                    .convenience
                    .char_body_game_object
                    .and_then(|m| api.object(m, partner))
                else {
                    continue;
                };
                visited_any_partner = true;
                if first_partner_for_swap.is_none() {
                    first_partner_for_swap = Some((partner, go));
                }
                if state.partner_motion_bank.owns_override_for(partner)
                    || state.partner_outfit.owns_change_for(partner)
                {
                    partner_for_appearance = Some((partner, go));
                }
                let addr = go.addr();
                if partner_body_count < partner_body_addrs.len() {
                    partner_body_addrs[partner_body_count] = addr;
                    partner_body_count += 1;
                }

                // Anti-kidnap permission toggle
                if settings.partner_ignore_enemies {
                    if let Some(set_permit) = self.convenience.partner_set_is_permit_kidnapped {
                        let _ = api.set_bool(set_permit, partner, false);
                        state.partner_kidnap_blocked = true;
                    }
                } else if state.partner_kidnap_blocked
                    && let Some(set_permit) = self.convenience.partner_set_is_permit_kidnapped
                {
                    let _ = api.set_bool(set_permit, partner, true);
                }

                // One-click Rescue (force cancel kidnap state)
                if actions.rescue_partner {
                    if let Some(m) = self.convenience.partner_set_is_kidnapped {
                        let _ = api.set_bool(m, partner, false);
                    }
                    if let Some(m) = self.convenience.partner_set_is_caution_kidnap {
                        let _ = api.set_bool(m, partner, false);
                    }
                    if let Some(m) = self.convenience.partner_set_kidnapped_rate {
                        let _ = api.set_float(m, partner, 0.0);
                    }
                    if let Some(m) = self.convenience.partner_set_kidnapper_hash {
                        let _ = api.set_integer(m, partner, 0);
                    }
                }

                // Scale
                if partner_scale_active {
                    let orig = *state
                        .partner_scale_baselines
                        .entry(addr)
                        .or_insert_with(|| {
                            self.read_object_local_scale(api, go)
                                .unwrap_or([1.0, 1.0, 1.0])
                        });
                    self.write_object_local_scale(
                        api,
                        go,
                        [
                            orig[0] * settings.partner_scale,
                            orig[1] * settings.partner_scale,
                            orig[2] * settings.partner_scale,
                        ],
                    );
                } else if let Some(orig) = state.partner_scale_baselines.remove(&addr) {
                    self.write_object_local_scale(api, go, orig);
                }

                // Speed / Freeze Animation (TimeScale = 0.0)
                if partner_speed_override {
                    let orig = *state
                        .partner_speed_baselines
                        .entry(addr)
                        .or_insert_with(|| {
                            self.convenience
                                .go_get_time_scale
                                .and_then(|m| api.float(m, go))
                                .filter(|v| v.is_finite() && *v > 0.0)
                                .unwrap_or(1.0)
                        });
                    if let Some(set_ts) = self.convenience.go_set_time_scale {
                        let _ = api.set_float(set_ts, go, orig * effective_partner_speed);
                    }
                } else if let Some(orig) = state.partner_speed_baselines.remove(&addr)
                    && let Some(set_ts) = self.convenience.go_set_time_scale
                {
                    let _ = api.set_float(set_ts, go, orig);
                }

                // Freeze Position & Teleport
                if settings.freeze_partner_position {
                    if self.set_character_controller_enabled(api, partner, false) {
                        state.partners_frozen = true;
                    }
                    if let Some(target) = explicit_partner_target {
                        self.set_character_position(api, partner, target, false);
                        state
                            .frozen_partner_positions
                            .insert(addr, [target.x, target.y, target.z]);
                    } else if let Some(&[fx, fy, fz]) = state.frozen_partner_positions.get(&addr) {
                        self.set_character_position(api, partner, Vec3::new(fx, fy, fz), false);
                    } else if let Some(cur) = self
                        .convenience
                        .char_get_position
                        .and_then(|getter| api.vec3(getter, partner))
                    {
                        state
                            .frozen_partner_positions
                            .insert(addr, [cur.x, cur.y, cur.z]);
                    }
                } else {
                    let prev_frozen = state.frozen_partner_positions.remove(&addr);
                    if state.partners_frozen {
                        let _ = self.set_character_controller_enabled(api, partner, true);
                        if let Some(target) = explicit_partner_target
                            .or_else(|| prev_frozen.map(|[x, y, z]| Vec3::new(x, y, z)))
                        {
                            self.set_character_position(api, partner, target, true);
                        }
                    } else if let Some(target) = explicit_partner_target {
                        self.warp_character(api, partner, target);
                        if settings.freeze_partner_x
                            || settings.freeze_partner_y
                            || settings.freeze_partner_z
                        {
                            state
                                .frozen_partner_axis_anchors
                                .insert(addr, [target.x, target.y, target.z]);
                        }
                    } else if (settings.freeze_partner_x
                        || settings.freeze_partner_y
                        || settings.freeze_partner_z)
                        && let Some(cur) = self
                            .convenience
                            .char_get_position
                            .and_then(|getter| api.vec3(getter, partner))
                    {
                        let anchor = *state
                            .frozen_partner_axis_anchors
                            .entry(addr)
                            .or_insert([cur.x, cur.y, cur.z]);
                        let target = Vec3::new(
                            if settings.freeze_partner_x {
                                anchor[0]
                            } else {
                                cur.x
                            },
                            if settings.freeze_partner_y {
                                anchor[1]
                            } else {
                                cur.y
                            },
                            if settings.freeze_partner_z {
                                anchor[2]
                            } else {
                                cur.z
                            },
                        );
                        if (target.x - cur.x).abs() > 0.002
                            || (target.y - cur.y).abs() > 0.002
                            || (target.z - cur.z).abs() > 0.002
                        {
                            self.set_character_position(api, partner, target, true);
                        }
                    }
                }

                // Orientation (Yaw / Face Player / Face Camera / Beside Player / Face Each Other)
                let desired_yaw = if actions.face_partner_to_player || actions.face_each_other {
                    snapshot.player_pos.and_then(|p_pos| {
                        let cur = self
                            .convenience
                            .char_get_position
                            .and_then(|getter| api.vec3(getter, partner))?;
                        let dx = p_pos[0] - cur.x;
                        let dz = p_pos[2] - cur.z;
                        ((dx * dx + dz * dz) > 1e-4).then(|| dx.atan2(dz))
                    })
                } else if actions.face_partner_to_camera {
                    snapshot
                        .camera_pos
                        .and_then(|cam_pos| {
                            let cur = self
                                .convenience
                                .char_get_position
                                .and_then(|getter| api.vec3(getter, partner))?;
                            let dx = cam_pos[0] - cur.x;
                            let dz = cam_pos[2] - cur.z;
                            ((dx * dx + dz * dz) > 1e-4).then(|| dx.atan2(dz))
                        })
                        .or(snapshot.camera_yaw)
                } else if actions.partner_beside_player {
                    snapshot.player_yaw
                } else {
                    actions.set_partner_yaw.filter(|v| v.is_finite())
                };
                if let Some(yaw) = desired_yaw {
                    self.set_character_rotation(
                        api,
                        partner,
                        go,
                        yaw,
                        !settings.freeze_partner_position,
                    );
                }

                // Partner Never Dirty / Wet Value
                self.apply_character_wet_dirty(
                    api,
                    partner,
                    settings.partner_never_dirty,
                    settings.partner_wet_override,
                    settings.partner_wet_value,
                );

                // Populate live partner snapshot (first active partner)
                if snapshot.partner_pos.is_none() {
                    snapshot.partner_pos = self
                        .convenience
                        .char_get_position
                        .and_then(|getter| api.vec3(getter, partner))
                        .map(|p| [p.x, p.y, p.z]);
                    if let (Some(get_tf), Some(get_rot)) = (
                        self.camera.go_get_transform,
                        self.camera.transform_get_rotation,
                    ) && let Some(tf) = api.object(get_tf, go)
                        && let Some(q) = api.vec3(get_rot, tf)
                    {
                        let fwd = quat_rotate_vec3([q.x, q.y, q.z, q.w], [0.0, 0.0, 1.0]);
                        snapshot.partner_yaw = Some(fwd[0].atan2(fwd[2]));
                    }
                }
                if let Some(get_kidnapped) = self.convenience.partner_get_is_kidnapped
                    && api.boolean(get_kidnapped, partner).unwrap_or(false)
                {
                    snapshot.partner_kidnapped = true;
                }
            }
        }

        set_partner_body_addrs(&partner_body_addrs[..partner_body_count]);
        if !partner_scale_active {
            state.partner_scale_baselines.clear();
        }
        if !partner_speed_override {
            state.partner_speed_baselines.clear();
        }
        if !settings.freeze_partner_position {
            state.partners_frozen = false;
            state.frozen_partner_positions.clear();
        } else if !visited_any_partner {
            state.frozen_partner_positions.clear();
        }
        if settings.freeze_partner_position
            || !(settings.freeze_partner_x
                || settings.freeze_partner_y
                || settings.freeze_partner_z)
            || !visited_any_partner
        {
            state.frozen_partner_axis_anchors.clear();
        }
        if !settings.partner_ignore_enemies {
            state.partner_kidnap_blocked = false;
        }

        // 2b. Player Orientation (Yaw / Face Partner / Face Camera / Face Each Other)
        if let Some(body_go) = player_body_go {
            let desired_player_yaw = if actions.face_player_to_partner || actions.face_each_other {
                snapshot
                    .player_pos
                    .zip(snapshot.partner_pos)
                    .and_then(|(p_pos, partner_pos)| {
                        let dx = partner_pos[0] - p_pos[0];
                        let dz = partner_pos[2] - p_pos[2];
                        ((dx * dx + dz * dz) > 1e-4).then(|| dx.atan2(dz))
                    })
            } else if actions.face_player_to_camera {
                snapshot
                    .camera_pos
                    .zip(snapshot.player_pos)
                    .and_then(|(cam_pos, p_pos)| {
                        let dx = cam_pos[0] - p_pos[0];
                        let dz = cam_pos[2] - p_pos[2];
                        ((dx * dx + dz * dz) > 1e-4).then(|| dx.atan2(dz))
                    })
                    .or(snapshot.camera_yaw)
            } else {
                actions.set_player_yaw.filter(|v| v.is_finite())
            };
            if let Some(yaw) = desired_player_yaw {
                self.set_character_rotation(api, player, body_go, yaw, !settings.freeze_position);
                snapshot.player_yaw = Some(yaw);
            }
        }

        // 2c. Teleport Player to Partner & Swap Player / Partner Positions + Facing
        if actions.swap_player_partner
            && let (Some(p_pos), Some(partner_pos), Some(p_go), Some((partner_ctx, partner_go))) = (
                snapshot.player_pos,
                snapshot.partner_pos,
                player_body_go,
                first_partner_for_swap,
            )
        {
            let p_yaw = snapshot.player_yaw;
            let partner_yaw = snapshot.partner_yaw;
            let p_target = Vec3::new(partner_pos[0], partner_pos[1] + 0.05, partner_pos[2]);
            let partner_target = Vec3::new(p_pos[0], p_pos[1] + 0.05, p_pos[2]);

            self.set_character_position(api, player, p_target, !settings.freeze_position);
            if settings.freeze_position {
                state.frozen_player_pos = Some([p_target.x, p_target.y, p_target.z]);
            }
            self.set_character_position(
                api,
                partner_ctx,
                partner_target,
                !settings.freeze_partner_position,
            );
            if settings.freeze_partner_position {
                state.frozen_partner_positions.insert(
                    partner_go.addr(),
                    [partner_target.x, partner_target.y, partner_target.z],
                );
            }
            if let Some(yaw) = partner_yaw {
                self.set_character_rotation(api, player, p_go, yaw, !settings.freeze_position);
                snapshot.player_yaw = Some(yaw);
            }
            if let Some(yaw) = p_yaw {
                self.set_character_rotation(
                    api,
                    partner_ctx,
                    partner_go,
                    yaw,
                    !settings.freeze_partner_position,
                );
                snapshot.partner_yaw = Some(yaw);
            }
            snapshot.player_pos = Some([p_target.x, p_target.y, p_target.z]);
            snapshot.partner_pos = Some([partner_target.x, partner_target.y, partner_target.z]);
        } else if actions.teleport_player_to_partner
            && let Some(partner_pos) = snapshot.partner_pos
        {
            let (ox, oz) = match snapshot.partner_yaw {
                Some(yaw) => {
                    let (sy, cy) = yaw.sin_cos();
                    // 1.2m in front of partner's facing (+Z local)
                    (sy * 1.2, cy * 1.2)
                }
                None => (1.2, 0.0),
            };
            let target = Vec3::new(
                partner_pos[0] + ox,
                partner_pos[1] + 0.1,
                partner_pos[2] + oz,
            );
            self.set_character_position(api, player, target, !settings.freeze_position);
            if settings.freeze_position {
                state.frozen_player_pos = Some([target.x, target.y, target.z]);
            }
            snapshot.player_pos = Some([target.x, target.y, target.z]);
        }

        // 3. Per-axis Freeze X / Y / Z (when full freeze_position is not active)
        if !settings.freeze_position
            && (settings.freeze_pos_x || settings.freeze_pos_y || settings.freeze_pos_z)
        {
            if let Some(cur) = snapshot.player_pos {
                let anchor = *state.frozen_axis_anchor.get_or_insert(cur);
                let target = Vec3::new(
                    if settings.freeze_pos_x {
                        anchor[0]
                    } else {
                        cur[0]
                    },
                    if settings.freeze_pos_y {
                        anchor[1]
                    } else {
                        cur[1]
                    },
                    if settings.freeze_pos_z {
                        anchor[2]
                    } else {
                        cur[2]
                    },
                );
                if (target.x - cur[0]).abs() > 0.002
                    || (target.y - cur[1]).abs() > 0.002
                    || (target.z - cur[2]).abs() > 0.002
                {
                    self.set_character_position(api, player, target, true);
                }
            }
        } else {
            state.frozen_axis_anchor = None;
        }

        // 4. Hide Holstered Weapons & Hide Equipped Weapon
        if let Some(head_obj) = head
            && let Some(equip) = api.object(self.equipment, head_obj)
        {
            if settings.hide_holstered_weapons {
                if let Some(req) = self.item_adder.equip_request_mount_disp_off {
                    // MountDispRequestType::All = 4
                    let _ = api.set_integer(req, equip, 4);
                    state.holster_hidden = true;
                }
            } else if state.holster_hidden {
                if let Some(cancel) = self.item_adder.equip_cancel_mount_disp_off {
                    let _ = api.set_integer(cancel, equip, 4);
                }
                state.holster_hidden = false;
            }

            if (settings.hide_equipped_weapon || !state.hidden_weapon_objects.is_empty())
                && let (Some(get_arms), Some(comp_get_go)) = (
                    self.weapon_feel.equip_weapon,
                    self.visibility_stealth.component_get_game_object,
                )
            {
                if let Some(arms) = api.object(get_arms, equip)
                    && let Some(weapon_go) = api.object(comp_get_go, arms)
                {
                    self.sync_game_object_tree_visibility(
                        api,
                        weapon_go,
                        settings.hide_equipped_weapon,
                        &mut state.hidden_weapon_objects,
                    );
                } else if !settings.hide_equipped_weapon {
                    state.hidden_weapon_objects.clear();
                }
            }
        } else if !settings.hide_equipped_weapon {
            state.hidden_weapon_objects.clear();
        }

        // 5. Player Never Dirty / Wet Value
        self.apply_character_wet_dirty(
            api,
            player,
            settings.player_never_dirty,
            settings.player_wet_override,
            settings.player_wet_value,
        );

        // 6. Live Aim Preview Raycast & Teleport to Aim / Crosshair
        if let Some((origin, dir)) = get_aim_preview_ray() {
            snapshot.aim_raycast = self.cast_ray_world(api, origin, dir, 120.0);
        }

        if actions.blink_forward
            && let Some(cur) = snapshot.player_pos
        {
            let dir = snapshot.camera_forward.unwrap_or_else(|| {
                let yaw = snapshot.camera_yaw.unwrap_or(0.0);
                let (sy, cy) = yaw.sin_cos();
                [-sy, 0.0, -cy]
            });
            let ray_origin = snapshot
                .camera_pos
                .unwrap_or([cur[0], cur[1] + 1.5, cur[2]]);
            let fallback = std::array::from_fn(|i| cur[i] + dir[i] * settings.blink_distance);
            if let Some([x, y, z]) = self
                .cast_ray_world(api, ray_origin, dir, 120.0)
                .destination(Some(fallback))
            {
                let target = Vec3::new(x, y + 0.15, z);
                let warp_ctrl = !settings.freeze_position && !snapshot.noclip_active;
                self.set_character_position(api, player, target, warp_ctrl);
                let arr = [target.x, target.y, target.z];
                if settings.freeze_position {
                    state.frozen_player_pos = Some(arr);
                }
                if snapshot.noclip_active {
                    state.noclip_pos = Some(arr);
                }
                snapshot.player_pos = Some(arr);
            }
        }

        let recovery_move = self.prepare_ground_recovery(
            api,
            state,
            player,
            settings,
            actions.recover_ground,
            snapshot,
        );

        // 6b. Wallhack (Ultimate controller toggle/warp + smoothed TerrainAll floor/stairs tracking)
        if settings.wallhack || !matches!(state.player_wallhack, PlayerWallhackState::Inactive) {
            self.sync_player_wallhack(
                api,
                state,
                player,
                player_body_go,
                settings,
                actions,
                snapshot,
                now,
            );
        }
        if let Some(placement) = recovery_move {
            self.apply_ground_recovery(api, &mut state.ground_recovery, placement);
        }
        snapshot.ground_recovery = state.ground_recovery.status;

        // 7. NoClip / Fly Mode
        let flight_targets = || {
            let body = api.object(self.convenience.player_body_updater?, player)?;
            let adsorber = api.object_field(self.convenience.ground_adsorber_field?, body)?;
            let cc_ty = api.runtime_type(VIA_CHARACTER_CONTROLLER)?;
            let cc =
                api.object_with_object(self.convenience.go_get_component?, player_body_go?, cc_ty)?;
            let pos = state.noclip_pos.or(snapshot.player_pos)?;
            Some((body, cc, adsorber, pos))
        };
        if snapshot.noclip_active
            && let Some((body, cc, adsorber, mut pos)) = flight_targets()
            && let Some(head) = head
            && let (Some(set_enabled), Some(set_ground)) = (
                self.convenience.controller_set_enabled,
                self.convenience.player_set_ground,
            )
            && api.set_bool(set_enabled, cc, false).is_some()
        {
            state.char_ctrl_disabled = true;
            state.noclip_player = Some(player.addr());
            hooks::set_noclip_overrides(Some((cc, body, head, adsorber)));
            let _ = api.set_bool(set_ground, player, true);
            let dt = state
                .noclip_last_tick
                .map_or(0.016, |prev| now.duration_since(prev).as_secs_f32())
                .clamp(0.001, 0.1);
            state.noclip_last_tick = Some(now);

            if !is_blocking_game_keyboard() && !settings.free_cam {
                let yaw = snapshot
                    .camera_yaw
                    .filter(|yaw| yaw.is_finite())
                    .unwrap_or(0.0);
                let (sin, cos) = yaw.sin_cos();
                let forward =
                    i32::from(async_key_down(b'W' as u16)) - i32::from(async_key_down(b'S' as u16));
                let strafe =
                    i32::from(async_key_down(b'D' as u16)) - i32::from(async_key_down(b'A' as u16));
                let ascend = async_key_down(VK_SPACE.0) || async_key_down(b'E' as u16);
                let descend = async_key_down(VK_CONTROL.0)
                    || async_key_down(b'Q' as u16)
                    || async_key_down(b'C' as u16);
                let delta = [
                    -(forward as f32) * sin + strafe as f32 * cos,
                    (i32::from(ascend) - i32::from(descend)) as f32,
                    -(forward as f32) * cos - strafe as f32 * sin,
                ];
                let len_sq = delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2];
                if len_sq > 1e-4 {
                    let inv = len_sq.sqrt().recip();
                    let mut speed = settings.noclip_speed;
                    if async_key_down(VK_SHIFT.0) {
                        speed *= 3.0;
                    }
                    pos[0] += delta[0] * inv * speed * dt;
                    pos[1] += delta[1] * inv * speed * dt;
                    pos[2] += delta[2] * inv * speed * dt;
                }
            }
            state.noclip_pos = Some(pos);
            self.set_character_position(api, player, Vec3::new(pos[0], pos[1], pos[2]), false);
            snapshot.player_pos = Some(pos);
        } else {
            hooks::set_noclip_overrides(None);
            snapshot.noclip_active = false;
            state.noclip_player = None;
            state.noclip_last_tick = None;
            state.noclip_pos = None;
        }

        // 8. Pose / Motion Layer 0 Scrubber
        if let Some(body_go) = player_body_go
            && let (Some(get_comp), Some(get_layer), Some(get_frame), Some(get_end)) = (
                self.convenience.go_get_component,
                self.convenience.motion_get_layer,
                self.convenience.layer_get_frame,
                self.convenience.layer_get_end_frame,
            )
            && let Some(motion_ty) = api.runtime_type(VIA_MOTION)
            && let Some(motion) = api.object_with_object(get_comp, body_go, motion_ty)
            && let Some(layer0) = api.object_with_i32(get_layer, motion, 0)
        {
            let end_frame = api
                .float(get_end, layer0)
                .filter(|v| v.is_finite() && *v > 0.0);
            if let Some(target_frame) = actions.set_player_motion_frame
                && target_frame.is_finite()
                && let Some(set_frame) = self.convenience.layer_set_frame
            {
                let clamped =
                    end_frame.map_or(target_frame.max(0.0), |ef| target_frame.clamp(0.0, ef));
                let _ = api.set_float(set_frame, layer0, clamped);
            }
            snapshot.player_motion_frame = api.float(get_frame, layer0).filter(|v| v.is_finite());
            snapshot.player_motion_end_frame = end_frame;
            if let Some(get_bank) = self.convenience.layer_get_bank_id {
                snapshot.player_motion_bank_id = api.integer(get_bank, layer0).map(|v| v as u32);
            }
            if let Some(get_mid) = self.convenience.layer_get_motion_id {
                snapshot.player_motion_id = api.integer(get_mid, layer0).map(|v| v as u32);
            }

            if snapshot.noclip_active
                && snapshot.player_motion_bank_id == Some(1000)
                && snapshot.player_motion_id == Some(310)
                && snapshot
                    .player_motion_frame
                    .zip(snapshot.player_motion_end_frame)
                    .is_some_and(|(frame, end)| frame >= end - 1.0)
                && self
                    .convenience
                    .player_get_state
                    .and_then(|get| api.u64(get, player))
                    .is_some_and(noclip_is_airborne_action)
                && let (Some(get_body_up), Some(get_mc), Some(change_motion)) = (
                    self.item_adder.char_body_updater,
                    self.convenience.body_get_motion_controller,
                    self.convenience.mc_change_motion,
                )
                && let Some(body_up) = api.object(get_body_up, player)
                && let Some(motion_controller) = api.object(get_mc, body_up)
            {
                let _ = api.call_void_i32_u32_u32_f32(
                    change_motion,
                    motion_controller,
                    0,
                    1000,
                    160,
                    0.0,
                );
            }
        }

        // 9. Freeze Hair / Cloth Physics (via.motion.Chain::set_Enabled)
        if let Some(body_go) = player_body_go
            && (settings.freeze_player_physics || !state.disabled_chain_components.is_empty())
        {
            self.sync_character_chain_physics(
                api,
                body_go,
                settings.freeze_player_physics,
                &mut state.disabled_chain_components,
            );
        }

        self.update_mesh_parts(
            api,
            &mut state.mesh_parts,
            player_body_go,
            actions.player_mesh_parts,
            actions.player_mesh_parts_batch.take(),
        );
        self.update_mesh_parts(
            api,
            &mut state.partner_mesh_parts,
            first_partner_for_swap.map(|(_, go)| go),
            actions.partner_mesh_parts,
            actions.partner_mesh_parts_batch.take(),
        );
        if let Some(partner) = partner_for_appearance.or(first_partner_for_swap) {
            state.pack_actors.partner = Some(partner.0.addr());
            // Restore the current body before submitting an outfit change that may rebuild it.
            let bank_request = if actions.partner_outfit.is_some()
                || matches!(
                    actions.partner_spawn,
                    Some(super::CharacterSpawnAction::Remove)
                ) {
                state.partner_motion_bank.restore_request()
            } else if !state.partner_outfit.pending() {
                actions.partner_motion_bank
            } else {
                None
            };
            self.sync_partner_motion_bank(
                api,
                &mut state.partner_motion_bank,
                partner,
                bank_request,
            );
            if bank_request.is_some() && state.motion_player.view().target.is_partner() {
                actions.motion_rescan = true;
            }
            if self
                .player_outfit
                .as_ref()
                .and_then(|methods| {
                    methods.update(
                        api,
                        partner.0,
                        &mut state.partner_outfit,
                        actions
                            .partner_outfit
                            .filter(|_| !state.partner_motion_bank.is_overridden()),
                        super::OutfitTarget::Partner,
                    )
                })
                .is_none()
            {
                state.partner_outfit.clear();
            }
        } else {
            state.partner_outfit.clear();
            state.partner_motion_bank.clear();
        }
        self.update_motion_player(
            api,
            &mut state.motion_player,
            player,
            player_body_go,
            first_partner_for_swap.map(|(ctx, _)| ctx),
            first_partner_for_swap.map(|(_, go)| go),
            actions.motion_select,
            actions.motion_rescan,
            actions.motion_play,
            actions.motion_lock,
            actions.motion_set_frame,
            actions.motion_step_frame,
            actions.motion_set_paused,
            actions.motion_set_speed,
            actions.motion_set_loop,
            actions.motion_reset,
            settings.free_cam,
        );

        // 11. LookAt Override (Auto / Disable / Camera / Partner)
        if let Some(get_body_up) = self.item_adder.char_body_updater
            && let Some(body_up) = api.object(get_body_up, player)
            && let Some(look_at_f) = self.convenience.body_player_look_at_field
            && let Some(look_at) = api.object_field(look_at_f, body_up)
        {
            match settings.look_at_mode {
                crate::config::LookAtMode::Auto => {
                    if state.look_at_disabled {
                        if let Some(set_en) = self.convenience.behavior_set_enabled {
                            let _ = api.set_bool(set_en, look_at, true);
                        }
                        state.look_at_disabled = false;
                    }
                }
                crate::config::LookAtMode::Disable => {
                    if let Some(set_en) = self.convenience.behavior_set_enabled {
                        let _ = api.set_bool(set_en, look_at, false);
                        state.look_at_disabled = true;
                    }
                }
                crate::config::LookAtMode::Camera | crate::config::LookAtMode::Partner => {
                    if state.look_at_disabled {
                        if let Some(set_en) = self.convenience.behavior_set_enabled {
                            let _ = api.set_bool(set_en, look_at, true);
                        }
                        state.look_at_disabled = false;
                    }
                    let target_pos = match settings.look_at_mode {
                        crate::config::LookAtMode::Camera => snapshot.camera_pos,
                        crate::config::LookAtMode::Partner => {
                            snapshot.partner_pos.map(|[x, y, z]| [x, y + 1.55, z])
                        }
                        _ => None,
                    };
                    if let (
                        Some([tx, ty, tz]),
                        Some(req_f),
                        Some(type_f),
                        Some(pos_f),
                        Some(req_fn),
                    ) = (
                        target_pos,
                        self.convenience.player_look_at_req_field,
                        self.convenience.look_at_req_type_field,
                        self.convenience.look_at_req_pos_field,
                        self.convenience.char_look_at_request,
                    ) && let Some(req) = api.object_field(req_f, look_at)
                    {
                        let _ = api.set_i32_field(type_f, req, 1);
                        let _ = api.set_vec3_field(pos_f, req, Vec3::new(tx, ty, tz));
                        let _ = api.call_object_bool(req_fn, look_at, req, true);
                    }
                }
            }
        }

        // 12. Injured / Danger Pose & Easy Perfect Parry (via PlayerCommonParamUserData)
        if (settings.injured_pose
            || settings.easy_perfect_parry
            || !state.danger_baselines.is_empty()
            || !state.parry_baselines.is_empty())
            && let Some(param_getter) = self.move_speed.character_parameter
            && let Some(param) = api.object(param_getter, player)
        {
            for field in self.move_speed.userdata_fields.into_iter().flatten() {
                let Some(userdata) = api.object_field(field, param) else {
                    continue;
                };
                let addr = userdata.addr();

                if let (Some(thresh_f), Some(hp_f)) = (
                    self.convenience.userdata_danger_thresh_field,
                    self.convenience.userdata_danger_hp_field,
                ) {
                    if settings.injured_pose {
                        let _ = state.danger_baselines.entry(addr).or_insert_with(|| {
                            let th = api.f32_field(thresh_f, userdata).unwrap_or(0.25);
                            let hp = api.i32_field(hp_f, userdata).unwrap_or(300);
                            (th, hp)
                        });
                        let _ = api.set_f32_field(thresh_f, userdata, 2.0);
                        let _ = api.set_i32_field(hp_f, userdata, 999_999);
                    } else if let Some((th, hp)) = state.danger_baselines.remove(&addr) {
                        let _ = api.set_f32_field(thresh_f, userdata, th);
                        let _ = api.set_i32_field(hp_f, userdata, hp);
                    }
                }

                if let (Some(parry_f), Some(accept_f), Some(ignore_f)) = (
                    self.convenience.userdata_parry_param_field,
                    self.convenience.parry_accept_time_field,
                    self.convenience.parry_ignore_time_field,
                ) && let Some(parry_obj) = api.object_field(parry_f, userdata)
                {
                    let p_addr = parry_obj.addr();
                    if settings.easy_perfect_parry || settings.auto_parry_dodge {
                        let _ = state.parry_baselines.entry(p_addr).or_insert_with(|| {
                            let acc = api.f32_field(accept_f, parry_obj).unwrap_or(0.2);
                            let ign = api.f32_field(ignore_f, parry_obj).unwrap_or(0.2);
                            (acc, ign)
                        });
                        let _ = api.set_f32_field(accept_f, parry_obj, 5.0);
                        let _ = api.set_f32_field(ignore_f, parry_obj, 0.0);
                    } else if let Some((acc, ign)) = state.parry_baselines.remove(&p_addr) {
                        let _ = api.set_f32_field(accept_f, parry_obj, acc);
                        let _ = api.set_f32_field(ignore_f, parry_obj, ign);
                    }
                }
            }
            if !settings.injured_pose {
                state.danger_baselines.clear();
            }
            if !settings.easy_perfect_parry && !settings.auto_parry_dodge {
                state.parry_baselines.clear();
            }
        }

        // 12b. Auto Parry / Dodge (PlayerHeadActionSign)
        if settings.auto_parry_dodge
            && let Some(head_obj) = head
            && let Some(sign_f) = self.convenience.head_action_sign_field
            && let Some(sign) = api.object_field(sign_f, head_obj)
        {
            let is_enable_parry = self
                .convenience
                .sign_is_enable_parry
                .and_then(|m| api.boolean(m, sign))
                .unwrap_or(false);
            if let Some(parry_info) = self
                .convenience
                .sign_get_parry_info
                .and_then(|m| api.object(m, sign))
            {
                let parry_active = is_enable_parry
                    || self
                        .convenience
                        .sign_info_is_enable_field
                        .and_then(|f| api.bool_field(f, parry_info))
                        .unwrap_or(false)
                    || self
                        .convenience
                        .sign_info_accepting_field
                        .and_then(|f| api.bool_field(f, parry_info))
                        .unwrap_or(false);
                if parry_active {
                    if let Some(f) = self.convenience.sign_info_just_timing_field {
                        let _ = api.set_bool_field(f, parry_info, true);
                    }
                    if let Some(f) = self.convenience.sign_info_input_trigger_field {
                        let _ = api.set_bool_field(f, parry_info, true);
                    }
                    if let Some(f) = self.convenience.sign_info_req_action_field {
                        let _ = api.set_bool_field(f, parry_info, true);
                    }
                    if let Some(m) = self.convenience.sign_set_req_parry {
                        let _ = api.set_bool(m, sign, true);
                    }
                    if let Some(m) = self.convenience.sign_req_reserve_parry {
                        let _ = api.call_void(m, sign);
                    }
                }
            }
            if let Some(avoid_info) = self
                .convenience
                .sign_get_avoid_info
                .and_then(|m| api.object(m, sign))
            {
                let avoid_active = self
                    .convenience
                    .sign_info_is_enable_field
                    .and_then(|f| api.bool_field(f, avoid_info))
                    .unwrap_or(false)
                    || self
                        .convenience
                        .sign_info_accepting_field
                        .and_then(|f| api.bool_field(f, avoid_info))
                        .unwrap_or(false);
                if avoid_active {
                    if let Some(f) = self.convenience.sign_info_input_trigger_field {
                        let _ = api.set_bool_field(f, avoid_info, true);
                    }
                    if let Some(f) = self.convenience.sign_info_req_action_field {
                        let _ = api.set_bool_field(f, avoid_info, true);
                    }
                    if let Some(f) = self.convenience.sign_info_req_reserve_field {
                        let _ = api.set_bool_field(f, avoid_info, true);
                    }
                    if let Some(m) = self.convenience.sign_req_reserve_avoid {
                        let _ = api.call_void(m, sign);
                    }
                }
            }
        }

        // 12c. Melee On Demand instant triggers (Kick / Knife / Stomp)
        // Try native enemy-locked finisher first; if no enemy is in range, play the character's
        // loaded melee motion directly via MotionController::changeMotion so it works in empty air too.
        if let Some(head_obj) = head {
            let play_fallback = |candidates: &[(u32, u32)]| {
                let (Some(get_body_up), Some(get_mc), Some(change_m), Some(body_go)) = (
                    self.item_adder.char_body_updater,
                    self.convenience.body_get_motion_controller,
                    self.convenience.mc_change_motion,
                    player_body_go,
                ) else {
                    return;
                };
                let Some(body_up) = api.object(get_body_up, player) else {
                    return;
                };
                let Some(mc) = api.object(get_mc, body_up) else {
                    return;
                };
                let mot = self.convenience.go_get_component.and_then(|get_comp| {
                    let ty = api.runtime_type(super::VIA_MOTION)?;
                    api.object_with_object(get_comp, body_go, ty)
                });
                for &(bank, id) in candidates {
                    let available = match (mot, self.convenience.motion_has_motion) {
                        (Some(m_obj), Some(has_m)) => api
                            .boolean_with_two_u32(has_m, m_obj, bank, id)
                            .unwrap_or(false),
                        _ => true,
                    };
                    if available {
                        let _ = api.call_void_i32_u32_u32_f32(change_m, mc, 0, bank, id, 0.0);
                        break;
                    }
                }
            };

            if actions.trigger_melee_kick {
                let ok = self
                    .convenience
                    .head_request_fatal
                    .and_then(|m| api.boolean(m, head_obj))
                    .unwrap_or(false);
                if !ok {
                    play_fallback(&[(1001, 500), (1000, 800), (105, 340)]);
                }
            }
            if actions.trigger_melee_spin_kick {
                play_fallback(&[(1001, 502), (1001, 500)]);
            }
            if actions.trigger_melee_knife {
                let ok = self
                    .convenience
                    .head_request_knife_fatal
                    .and_then(|m| api.boolean(m, head_obj))
                    .unwrap_or(false);
                if !ok {
                    play_fallback(&[(2, 600), (2, 630), (9999, 1101)]);
                }
            }
            if actions.trigger_melee_stomp {
                let ok = self
                    .convenience
                    .head_request_stomp_fatal
                    .and_then(|m| api.boolean(m, head_obj))
                    .unwrap_or(false);
                if !ok {
                    play_fallback(&[(1001, 530), (1001, 531), (105, 344)]);
                }
            }
        }

        // 13. No Stagger / Anti-Grab (PlayerBodyUpdater::_IsRejectGrapple + HitController::callbackCheckDamageHit)
        // Note: never force `<RequestCancelGrappleAction>k__BackingField = true` unconditionally;
        // doing so loops the grapple-break / recoil animation every frame even when not grabbed.
        // Keep `HitController.Enabled == true` so outgoing melee & firearm hitboxes continue to hit.
        let mut player_hc_addr = 0usize;
        if let Some(body_go) = player_body_go
            && let Some(get_comp) = self.convenience.go_get_component
            && let Some(hc_ty) = api.runtime_type(HIT_CONTROLLER)
            && let Some(hc) = api.object_with_object(get_comp, body_go, hc_ty)
        {
            player_hc_addr = hc.addr();
            if (settings.no_stagger_anti_grab || state.no_stagger_active)
                && let Some(set_en) = self.convenience.behavior_set_enabled
            {
                let _ = api.set_bool(set_en, hc, true);
            }
        }
        set_player_hit_controller_addr(player_hc_addr);

        if settings.no_stagger_anti_grab || state.no_stagger_active {
            if let Some(get_body_up) = self.item_adder.char_body_updater
                && let Some(body_up) = api.object(get_body_up, player)
                && let Some(reject_f) = self.convenience.body_is_reject_grapple_field
            {
                let _ = api.set_bool_field(reject_f, body_up, settings.no_stagger_anti_grab);
            }
            state.no_stagger_active = settings.no_stagger_anti_grab;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn sync_player_wallhack(
        &self,
        api: Api,
        state: &mut GameState,
        player: Object,
        player_body_go: Option<Object>,
        settings: &CheatSettings,
        actions: &ActionRequests,
        snapshot: &mut Snapshot,
        now: Instant,
    ) {
        const WALLHACK_FALL_LIMIT: f32 = 1_000_000_000.0;

        let teleported_this_tick = actions.blink_forward
            || actions.teleport_to.is_some()
            || actions.swap_player_partner
            || actions.teleport_player_to_partner;
        let was_yielding = matches!(
            state.player_wallhack,
            PlayerWallhackState::YieldingToTraversal
        );
        let native_traversal = self
            .convenience
            .player_get_state
            .and_then(|get| api.u64(get, player))
            .map_or(was_yielding, |flags| {
                wallhack_yields_to_traversal(flags, was_yielding)
            });
        let wallhack_requested = settings.wallhack && !settings.noclip && !settings.freeze_position;
        let recovering_ground = state.ground_recovery.in_progress();
        let want_active = wallhack_requested
            && !native_traversal
            && !recovering_ground
            && !self.is_timeline_event_active(api);
        let inactive_state = if wallhack_requested && native_traversal {
            PlayerWallhackState::YieldingToTraversal
        } else {
            PlayerWallhackState::Inactive
        };
        if !want_active {
            hooks::set_wallhack_ground_override(false);
            if !matches!(state.player_wallhack, PlayerWallhackState::Overriding(_)) {
                state.player_wallhack = inactive_state;
                return;
            }
        }

        let Some((body_go, get_comp, cc)) = player_body_go.and_then(|body_go| {
            let get_comp = self.convenience.go_get_component?;
            let cc_ty = api.runtime_type(VIA_CHARACTER_CONTROLLER)?;
            let cc = api.object_with_object(get_comp, body_go, cc_ty)?;
            Some((body_go, get_comp, cc))
        }) else {
            hooks::set_wallhack_ground_override(false);
            if !want_active && player_body_go.is_none() {
                state.player_wallhack = inactive_state;
            }
            return;
        };
        let adsorber = api
            .runtime_type(CHAINSAW_GROUND_ADSORBER)
            .and_then(|ty| api.object_with_object(get_comp, body_go, ty));

        let restore_wallhack = |wh: PlayerWallhackOverrides| {
            if wh.cc_addr == cc.addr() {
                if let Some(set_jump) = self.convenience.cc_set_jump {
                    let _ = api.set_bool(set_jump, cc, wh.orig_jump);
                }
                if let Some(set_grav) = self.convenience.cc_set_gravity_dir {
                    let [gx, gy, gz] = wh.orig_gravity_dir;
                    let _ = api.set_vec3(set_grav, cc, Vec3::new(gx, gy, gz));
                }
                if !snapshot.noclip_active && !settings.freeze_position {
                    if let Some(set_enabled) = self.convenience.controller_set_enabled {
                        let _ = api.set_bool(set_enabled, cc, wh.orig_enabled);
                    }
                    if !native_traversal
                        && !snapshot.noclip_waiting
                        && !recovering_ground
                        && let Some(warp) = self.convenience.controller_warp
                    {
                        let _ = api.call_void(warp, cc);
                    }
                }
            }
            if let (Some(ads), Some(saved_addr), Some(fall_f)) = (
                adsorber,
                wh.adsorber_addr,
                self.convenience.ground_adsorber_fall_limit_field,
            ) && ads.addr() == saved_addr
            {
                let _ = api.set_f32_field(fall_f, ads, wh.orig_fall_limit);
            }
        };

        if let PlayerWallhackState::Overriding(wh) = state.player_wallhack
            && (!want_active || wh.cc_addr != cc.addr())
        {
            restore_wallhack(wh);
            state.player_wallhack = inactive_state;
        }
        if !want_active {
            return;
        }

        let mut wh = if let PlayerWallhackState::Overriding(wh) = state.player_wallhack {
            wh
        } else {
            let orig_enabled = self
                .convenience
                .controller_get_enabled
                .and_then(|m| api.boolean(m, cc))
                .unwrap_or(true);
            let orig_jump = self
                .convenience
                .cc_get_jump
                .and_then(|m| api.boolean(m, cc))
                .unwrap_or(false);
            let orig_gravity_dir = self
                .convenience
                .cc_get_gravity_dir
                .and_then(|m| api.vec3(m, cc))
                .map_or([0.0, -1.0, 0.0], |v| [v.x, v.y, v.z]);
            let (adsorber_addr, orig_fall_limit) =
                match (adsorber, self.convenience.ground_adsorber_fall_limit_field) {
                    (Some(ads), Some(fall_f)) => {
                        let orig = api
                            .f32_field(fall_f, ads)
                            .filter(|v| v.is_finite() && *v > 0.0 && *v < 1_000.0)
                            .unwrap_or(1.0);
                        (Some(ads.addr()), orig)
                    }
                    _ => (None, 1.0),
                };
            PlayerWallhackOverrides {
                cc_addr: cc.addr(),
                orig_enabled,
                orig_jump,
                orig_gravity_dir,
                adsorber_addr,
                orig_fall_limit,
                flip_enabled: false,
                ground_y: None,
                descending: false,
                last_tick: None,
            }
        };

        hooks::set_wallhack_ground_override(true);
        // Alternate the character controller's enabled state each tick.
        // Disable jumping and gravity, and relax the ground adsorber's fall limit.
        if let Some(set_enabled) = self.convenience.controller_set_enabled {
            let _ = api.set_bool(set_enabled, cc, wh.flip_enabled);
            wh.flip_enabled = !wh.flip_enabled;
        }
        if let Some(set_jump) = self.convenience.cc_set_jump {
            let _ = api.set_bool(set_jump, cc, false);
        }
        if let Some(set_grav) = self.convenience.cc_set_gravity_dir {
            let _ = api.set_vec3(set_grav, cc, Vec3::new(0.0, 0.0, 0.0));
        }
        if let (Some(ads), Some(fall_f)) =
            (adsorber, self.convenience.ground_adsorber_fall_limit_field)
        {
            let _ = api.set_f32_field(fall_f, ads, WALLHACK_FALL_LIMIT);
        }

        if teleported_this_tick {
            wh.ground_y = None;
            wh.descending = false;
        }

        let mut warped = false;
        if !settings.freeze_pos_y
            && let Some(cur) = snapshot.player_pos
        {
            let dt = wh
                .last_tick
                .map_or(0.016, |prev| now.duration_since(prev).as_secs_f32())
                .clamp(0.001, 0.1);
            let nearby_floor = self.wallhack_ground_y(api, cur);
            let release_hover = actions.release_wallhack_hover
                && !teleported_this_tick
                && !settings.free_cam
                && !snapshot.game_cursor_active
                && !self.is_pause_menu_open(api);
            // Native free fall can start a terrain action that returns to the upper platform.
            // Follow the lower collision surface while keeping the Wallhack controller active.
            let lower_floor = if nearby_floor.is_none() && (wh.descending || release_hover) {
                wallhack_drop_floor(
                    cur[1],
                    self.cast_ray_world(api, cur, [0.0, -1.0, 0.0], WALLHACK_DROP_MAX_DISTANCE),
                )
            } else {
                None
            };
            let hit_y = nearby_floor.or(lower_floor);
            let manual_descent =
                (wh.descending || lower_floor.is_some()) && hit_y.is_some_and(|y| y < cur[1]);
            let (next_y, next_tracked) =
                step_wallhack_ground_y(cur[1], wh.ground_y, hit_y, dt, manual_descent);
            wh.ground_y = next_tracked;
            wh.descending =
                manual_descent && hit_y.is_some_and(|y| next_y - y >= WALLHACK_HEIGHT_EPSILON);
            if (next_y - cur[1]).abs() >= WALLHACK_HEIGHT_EPSILON {
                self.set_character_position(api, player, Vec3::new(cur[0], next_y, cur[2]), true);
                snapshot.player_pos = Some([cur[0], next_y, cur[2]]);
                warped = true;
            }
        } else {
            wh.descending = false;
        }
        wh.last_tick = Some(now);
        state.player_wallhack = PlayerWallhackState::Overriding(wh);

        if !warped && let Some(warp) = self.convenience.controller_warp {
            let _ = api.call_void(warp, cc);
        }
    }

    fn wallhack_ground_y(&self, api: Api, cur: [f32; 3]) -> Option<f32> {
        const RAY_UP: f32 = 0.50;
        let hits = self.cast_ray_world_all(
            api,
            [cur[0], cur[1] + RAY_UP, cur[2]],
            [0.0, -1.0, 0.0],
            RAY_UP + WALLHACK_GROUND_RANGE,
        );
        select_wallhack_ground_y(cur[1], &hits, WALLHACK_GROUND_RANGE)
    }

    fn sync_character_chain_physics(
        &self,
        api: Api,
        root_go: Object,
        freeze: bool,
        saved_enabled: &mut HashMap<usize, bool>,
    ) {
        let (Some(get_comp), Some(get_en), Some(set_en)) = (
            self.convenience.go_get_component,
            self.convenience.chain_get_enabled,
            self.convenience.chain_set_enabled,
        ) else {
            return;
        };
        let Some(chain_ty) = api.runtime_type(VIA_MOTION_CHAIN) else {
            return;
        };

        let mut stack = Vec::with_capacity(32);
        stack.push(root_go);
        let mut visited = 0usize;

        while let Some(go) = stack.pop() {
            if visited >= 256 {
                break;
            }
            visited += 1;

            if let Some(chain) = api.object_with_object(get_comp, go, chain_ty) {
                let addr = chain.addr();
                if freeze {
                    if let Some(cur) = api.boolean(get_en, chain) {
                        saved_enabled.entry(addr).or_insert(cur);
                        if cur {
                            let _ = api.set_bool(set_en, chain, false);
                        }
                    }
                } else if let Some(orig) = saved_enabled.remove(&addr) {
                    let _ = api.set_bool(set_en, chain, orig);
                }
            }

            if let (Some(get_tf), Some(get_child), Some(get_next), Some(get_go)) = (
                self.camera.go_get_transform,
                self.visibility_stealth.transform_get_child,
                self.visibility_stealth.transform_get_next,
                self.visibility_stealth.transform_get_game_object,
            ) && let Some(tf) = api.object(get_tf, go)
            {
                let mut child_tf = api.object(get_child, tf);
                let mut siblings = 0usize;
                while let Some(ctf) = child_tf {
                    if siblings >= 64 {
                        break;
                    }
                    siblings += 1;
                    if let Some(child_go) = api.object(get_go, ctf) {
                        stack.push(child_go);
                    }
                    child_tf = api.object(get_next, ctf);
                }
            }
        }

        if !freeze {
            saved_enabled.clear();
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_currency_singleton(
    api: Api,
    singleton_name: &CStr,
    getter: Option<Method>,
    primary_setter: Option<Method>,
    fallback_setter: Option<Method>,
    backing_field: Option<Field>,
    set_target: Option<i32>,
    add_delta: i32,
) -> Option<i32> {
    let manager = api.singleton(singleton_name)?;
    let getter = getter?;
    let mut cur = api.integer(getter, manager)?;
    let desired = set_target
        .map(|val| val.clamp(0, MAX_CURRENCY))
        .or_else(|| (add_delta != 0).then(|| cur.saturating_add(add_delta).clamp(0, MAX_CURRENCY)));
    if let Some(target) = desired
        && let Some(updated) = write_i32_with_fallbacks(
            api,
            manager,
            target,
            getter,
            primary_setter,
            fallback_setter,
            backing_field,
        )
    {
        cur = updated;
    }
    Some(cur)
}

pub(super) fn write_i32_with_fallbacks(
    api: Api,
    object: Object,
    target: i32,
    getter: Method,
    primary_setter: Option<Method>,
    fallback_setter: Option<Method>,
    field: Option<Field>,
) -> Option<i32> {
    if let Some(method) = primary_setter {
        let _ = api.set_integer(method, object, target);
        if let Some(cur) = api.integer(getter, object)
            && cur == target
        {
            return Some(cur);
        }
    }
    if let Some(method) = fallback_setter {
        let _ = api.set_integer(method, object, target);
        if let Some(cur) = api.integer(getter, object)
            && cur == target
        {
            return Some(cur);
        }
    }
    if let Some(field) = field {
        let _ = api.set_i32_field(field, object, target);
    }
    api.integer(getter, object)
}

pub(super) fn record_ammo_stage(api: Api, stage: u8) {
    if LOGGED_AMMO_STAGE.swap(stage, Ordering::Relaxed) == stage {
        return;
    }
    let message = match stage {
        STAGE_HEAD_MISSING => c"Ammo status: get_HeadUpdater returned null.",
        STAGE_INVENTORY_MISSING => c"Ammo status: get_InventoryController returned null.",
        STAGE_NO_FIREARM => c"Ammo status: no firearm WeaponItem with positive capacity found.",
        _ => return,
    };
    api.log(message);
}

pub(crate) fn is_infinite_item_id(item_id: i32) -> bool {
    if item_id == BROKEN_KNIFE_ITEM_ID {
        return false;
    }
    matches!(
        item_id,
        // sm70 (ammo/bolts), sm71 (herbs/sprays/eggs/vipers/fish), sm72 (gunpowder/resources), sm73 (consumables)
        112_320_000..=112_899_999
            | 114_080_000..=114_499_999
            | 116_000_000..=116_099_999
            | 117_600_000..=117_699_999
            // wp54xx throwables (Hand Grenade, Heavy Grenade, Flash Grenade, etc.)
            | 277_075_456..=277_088_256
    )
}

// chainsaw.PlayerDefine.State
const PLAYER_STATE_JUMP: u64 = 1 << 5;
const PLAYER_STATE_TERRAIN_ACTION: u64 = 1 << 14;
const PLAYER_STATE_FALL: u64 = 1 << 15;
const PLAYER_STATE_TERRAIN_ACTION_JUMP: u64 = 1 << 22;
const PLAYER_STATE_LANDING: u64 = 1 << 25;
const PLAYER_STATE_TERRAIN_UP_WITH_PARTNER: u64 = 1 << 32;
const PLAYER_STATE_TERRAIN_ACTION_2M: u64 = 1 << 34;
const PLAYER_STATE_TERRAIN_ACTION_WINDOW: u64 = 1 << 36;
const PLAYER_STATE_TERRAIN_UP_WITH_PARTNER_1M: u64 = 1 << 37;
const PLAYER_STATE_JACKED: u64 = 1 << 40;
const PLAYER_STATE_LADDER: u64 = 1 << 48;

fn noclip_is_airborne_action(state: u64) -> bool {
    state & (PLAYER_STATE_FALL | PLAYER_STATE_JUMP | PLAYER_STATE_TERRAIN_ACTION_JUMP) != 0
}

fn wallhack_yields_to_traversal(state: u64, was_yielding: bool) -> bool {
    // Vault Over uses TerrainAction, while Drop Down starts with Jacked.
    // Let the engine keep gravity and collision until any ensuing landing finishes.
    const TRAVERSAL_STATES: u64 = PLAYER_STATE_TERRAIN_ACTION
        | PLAYER_STATE_TERRAIN_ACTION_JUMP
        | PLAYER_STATE_TERRAIN_UP_WITH_PARTNER
        | PLAYER_STATE_TERRAIN_ACTION_2M
        | PLAYER_STATE_TERRAIN_ACTION_WINDOW
        | PLAYER_STATE_TERRAIN_UP_WITH_PARTNER_1M
        | PLAYER_STATE_JACKED
        | PLAYER_STATE_LADDER;
    state & TRAVERSAL_STATES != 0
        || (was_yielding && state & (PLAYER_STATE_FALL | PLAYER_STATE_LANDING) != 0)
}

pub(super) fn player_recovery_has_landed(state: u64) -> bool {
    state & PLAYER_STATE_JUMP == 0 && !wallhack_yields_to_traversal(state, true)
}

pub(super) fn noclip_can_take_control(has_control: bool, state: Option<u64>) -> bool {
    // Treat airborne flags as an entry guard. Relinquishing an active flight would
    // restore gravity at the exact point where the simulated footing is needed.
    has_control || state.is_some_and(player_recovery_has_landed)
}

#[cfg(test)]
#[test]
fn noclip_holds_altitude_on_airborne_flags_after_entry() {
    let edge_jump = PLAYER_STATE_TERRAIN_ACTION
        | PLAYER_STATE_TERRAIN_ACTION_JUMP
        | PLAYER_STATE_JUMP
        | PLAYER_STATE_FALL;
    assert!(noclip_can_take_control(false, Some(1))); // Idle
    assert!(!noclip_can_take_control(false, Some(edge_jump)));
    assert!(!noclip_can_take_control(false, None));
    assert!(noclip_can_take_control(true, Some(edge_jump)));
    assert!(noclip_can_take_control(true, Some(PLAYER_STATE_LANDING)));
}

#[cfg(test)]
#[test]
fn noclip_airborne_action_monitor_ignores_grounded_state() {
    assert!(!noclip_is_airborne_action(1));
    assert!(noclip_is_airborne_action(PLAYER_STATE_FALL));
    assert!(noclip_is_airborne_action(PLAYER_STATE_JUMP));
    assert!(noclip_is_airborne_action(PLAYER_STATE_TERRAIN_ACTION_JUMP));
}

const WALLHACK_STEP_UP_MAX: f32 = 0.45;
const WALLHACK_OBSTACLE_SPIKE_MIN: f32 = 0.30;
const WALLHACK_FLOOR_BAND_MIN: f32 = -0.15;
const WALLHACK_FLOOR_BAND_MAX: f32 = 0.12;
const WALLHACK_MAX_VERTICAL_SPEED: f32 = 8.0;
const WALLHACK_GROUND_RESPONSE_SECONDS: f32 = 0.08;
const WALLHACK_HEIGHT_EPSILON: f32 = 0.002;
const WALLHACK_GROUND_RANGE: f32 = 2.0;
const WALLHACK_DROP_MAX_DISTANCE: f32 = 20.0;

fn wallhack_drop_floor(current_y: f32, raycast: AimRaycast) -> Option<f32> {
    let [_, floor_y, _] = raycast.destination(None)?;
    let distance = current_y - floor_y;
    (distance > WALLHACK_GROUND_RANGE && distance <= WALLHACK_DROP_MAX_DISTANCE).then_some(floor_y)
}

/// Picks the walkable floor/stair surface height from downward `TerrainAll` contacts.
/// Rejects low walls/curbs (`+0.30..+0.45 m`) when continuous floor exists underneath.
pub(super) fn select_wallhack_ground_y(
    cur_y: f32,
    hits: &[[f32; 3]],
    max_drop: f32,
) -> Option<f32> {
    let min_y = cur_y - max_drop;
    let max_y = cur_y + WALLHACK_STEP_UP_MAX;
    let mut best_y: Option<f32> = None;
    let mut floor_band_y: Option<f32> = None;

    for hit in hits {
        let y = hit[1];
        if !y.is_finite() || y < min_y || y > max_y {
            continue;
        }
        best_y = Some(best_y.map_or(y, |prev| prev.max(y)));
        if y >= cur_y + WALLHACK_FLOOR_BAND_MIN && y <= cur_y + WALLHACK_FLOOR_BAND_MAX {
            floor_band_y = Some(floor_band_y.map_or(y, |prev| prev.max(y)));
        }
    }

    let top = best_y?;
    if top > cur_y + WALLHACK_OBSTACLE_SPIKE_MIN
        && let Some(floor_y) = floor_band_y
    {
        return Some(floor_y);
    }
    Some(top)
}

/// Blends tread changes over time. An explicit descent keeps its vertical speed limit.
pub(super) fn step_wallhack_ground_y(
    cur_y: f32,
    tracked_y: Option<f32>,
    hit_y: Option<f32>,
    dt: f32,
    manual_descent: bool,
) -> (f32, Option<f32>) {
    let Some(target_y) = hit_y else {
        return (cur_y, Some(cur_y));
    };
    let base_y = match tracked_y {
        Some(prev) if (prev - cur_y).abs() <= 0.75 => prev,
        _ => cur_y,
    };
    let dt = dt.clamp(0.001, 0.1);
    let max_step = WALLHACK_MAX_VERTICAL_SPEED * dt;
    let error = target_y - base_y;
    let response = if manual_descent || error.abs() <= WALLHACK_HEIGHT_EPSILON {
        1.0
    } else {
        -(-dt / WALLHACK_GROUND_RESPONSE_SECONDS).exp_m1()
    };
    let next_y = base_y + (error * response).clamp(-max_step, max_step);
    (next_y, Some(next_y))
}

#[cfg(test)]
mod wallhack_tests {
    use super::{
        AimRaycast, PLAYER_STATE_FALL, PLAYER_STATE_JACKED, PLAYER_STATE_LADDER,
        PLAYER_STATE_LANDING, PLAYER_STATE_TERRAIN_ACTION, PLAYER_STATE_TERRAIN_ACTION_2M,
        PLAYER_STATE_TERRAIN_ACTION_JUMP, PLAYER_STATE_TERRAIN_ACTION_WINDOW,
        PLAYER_STATE_TERRAIN_UP_WITH_PARTNER, PLAYER_STATE_TERRAIN_UP_WITH_PARTNER_1M,
        select_wallhack_ground_y, step_wallhack_ground_y, wallhack_drop_floor,
        wallhack_yields_to_traversal,
    };

    #[test]
    fn releasing_wallhack_hover_requires_a_floor_below_the_normal_tracking_range() {
        assert_eq!(
            wallhack_drop_floor(25.0, AimRaycast::Hit([0.0, 20.0, 0.0])),
            Some(20.0)
        );
        assert_eq!(
            wallhack_drop_floor(25.0, AimRaycast::Hit([0.0, 23.0, 0.0])),
            None
        );
        assert_eq!(
            wallhack_drop_floor(25.0, AimRaycast::Hit([0.0, 4.0, 0.0])),
            None
        );
        assert_eq!(wallhack_drop_floor(25.0, AimRaycast::Miss), None);
        assert_eq!(wallhack_drop_floor(25.0, AimRaycast::Unavailable), None);
    }

    #[test]
    fn wallhack_descent_reaches_the_floor_without_overshooting() {
        let floor_y = 20.95;
        let mut y = 24.45;
        let mut tracked = Some(y);
        while y > floor_y {
            let (next, next_tracked) =
                step_wallhack_ground_y(y, tracked, Some(floor_y), 0.016, true);
            assert!(next < y && next >= floor_y);
            y = next;
            tracked = next_tracked;
        }
        assert_eq!(y, floor_y);
    }

    #[test]
    fn wallhack_yields_to_native_traversal_through_landing() {
        for traversal in [
            PLAYER_STATE_TERRAIN_ACTION,
            PLAYER_STATE_TERRAIN_ACTION_JUMP,
            PLAYER_STATE_TERRAIN_UP_WITH_PARTNER,
            PLAYER_STATE_TERRAIN_ACTION_2M,
            PLAYER_STATE_TERRAIN_ACTION_WINDOW,
            PLAYER_STATE_TERRAIN_UP_WITH_PARTNER_1M,
            PLAYER_STATE_LADDER,
            PLAYER_STATE_JACKED,
        ] {
            let yielding = wallhack_yields_to_traversal(traversal, false);
            assert!(yielding, "Wallhack did not yield for {traversal:#x}");
            let falling = wallhack_yields_to_traversal(PLAYER_STATE_FALL, yielding);
            assert!(falling);
            let landing = wallhack_yields_to_traversal(PLAYER_STATE_LANDING, falling);
            assert!(landing);
            assert!(!wallhack_yields_to_traversal(1, landing)); // Idle
        }
        assert!(!wallhack_yields_to_traversal(PLAYER_STATE_FALL, false));
        assert!(!wallhack_yields_to_traversal(PLAYER_STATE_LANDING, false));
    }

    #[test]
    fn wallhack_climbs_normal_stairs_and_slopes() {
        // Ascending a 0.24 m stair tread: no continuous floor right below at cur_y.
        let hits = [[1.0, 10.24, 2.0], [1.0, 7.5, 2.0]];
        assert_eq!(select_wallhack_ground_y(10.0, &hits, 2.0), Some(10.24));

        let (next, tracked) = step_wallhack_ground_y(10.0, Some(10.0), Some(10.24), 0.016, false);
        assert!(next > 10.03 && next < 10.06);
        assert_eq!(tracked, Some(next));
        let (down, _) = step_wallhack_ground_y(10.24, Some(10.24), Some(10.0), 0.016, false);
        assert!(down > 10.18 && down < 10.21);
    }

    #[test]
    fn wallhack_tread_transition_depends_on_elapsed_time() {
        let (at_20ms, _) = step_wallhack_ground_y(10.0, Some(10.0), Some(10.24), 0.020, false);
        let (at_10ms, tracked) =
            step_wallhack_ground_y(10.0, Some(10.0), Some(10.24), 0.010, false);
        let (after_two_frames, _) =
            step_wallhack_ground_y(at_10ms, tracked, Some(10.24), 0.010, false);
        assert!((at_20ms - after_two_frames).abs() < 0.001);
    }

    #[test]
    fn wallhack_ignores_low_wall_top_over_continuous_floor() {
        // Walking into a 0.40 m curb / wall base while standing on flat 10.0 m floor.
        let hits = [[1.0, 10.40, 2.0], [1.0, 10.01, 2.0]];
        assert_eq!(select_wallhack_ground_y(10.0, &hits, 2.0), Some(10.01));
    }

    #[test]
    fn wallhack_hovers_over_void_without_falling() {
        // Nothing within 2.0 m downward: stays at current altitude (Option A).
        assert_eq!(
            select_wallhack_ground_y(10.0, &[[1.0, 5.0, 2.0]], 2.0),
            None
        );
        let (next, tracked) = step_wallhack_ground_y(10.0, Some(10.0), None, 0.016, false);
        assert_eq!(next, 10.0);
        assert_eq!(tracked, Some(10.0));
    }
}
