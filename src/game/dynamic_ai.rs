//! Runtime Dynamic AI controls: Las Plagas spawn rate & limit, plus enemy attack cooldown scaling.
//!
//! Hooks RE4R's managed entry points lazily on first activation and passes through unmodified
//! return values when disabled:
//! - `chainsaw.Ch1c0z0Manager.lotteryParasiteAppearance` (`bool`)
//! - `chainsaw.Ch1c0z0Manager.ParasiteLotteryMachine.getRestrictNum` (`int`)
//! - `chainsaw.EnemyCommonRankParamUserData.getRankAttackHitNoAttackTime` (`float`)
//! - `chainsaw.EnemyCommonRankParamUserData.getRankSignActionNoAttackTime` (`float`)

use std::ffi::{CStr, c_void};
use std::ptr;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};

use crate::abi::{Api, TypeDefinitionHandle};
use crate::config::{CheatSettings, PlagasMode};

const CH1C0_MANAGER: &CStr = c"chainsaw.Ch1c0z0Manager";
const PARASITE_LOTTERY: &CStr = c"chainsaw.Ch1c0z0Manager.ParasiteLotteryMachine";
const ENEMY_RANK_PARAM: &CStr = c"chainsaw.EnemyCommonRankParamUserData";
const UNLIMITED_PLAGAS_COUNT: usize = 99;
const MAX_COOLDOWN_SECONDS: f32 = 60.0;

static PLAGAS_MODE: AtomicU8 = AtomicU8::new(0); // 0 = Default, 1 = Never, 2 = Always
static UNLIMITED_PLAGAS: AtomicBool = AtomicBool::new(false);
static ATTACK_COOLDOWN_SCALE_BITS: AtomicU32 = AtomicU32::new(1.0f32.to_bits());
static HOOKS_INSTALLED: OnceLock<bool> = OnceLock::new();

fn encode_plagas_mode(mode: PlagasMode) -> u8 {
    match mode {
        PlagasMode::Default => 0,
        PlagasMode::Never => 1,
        PlagasMode::Always => 2,
    }
}

fn scale_cooldown_value(original: f32, scale: f32) -> Option<f32> {
    if !original.is_finite() || !scale.is_finite() || (scale - 1.0).abs() < 0.001 {
        return None;
    }
    Some((original * scale.clamp(0.0, 4.0)).clamp(0.0, MAX_COOLDOWN_SECONDS))
}

pub(super) fn sync(api: Api, settings: &CheatSettings) {
    let mode_byte = encode_plagas_mode(settings.plagas_mode);
    let unlimited = settings.unlimited_plagas;
    let scale = settings.enemy_attack_cooldown_scale.clamp(0.0, 4.0);

    PLAGAS_MODE.store(mode_byte, Ordering::Relaxed);
    UNLIMITED_PLAGAS.store(unlimited, Ordering::Relaxed);
    ATTACK_COOLDOWN_SCALE_BITS.store(scale.to_bits(), Ordering::Relaxed);

    let active =
        settings.plagas_mode != PlagasMode::Default || unlimited || (scale - 1.0).abs() >= 0.001;
    if active {
        HOOKS_INSTALLED.get_or_init(|| install_hooks(api));
    }
}

fn install_hooks(api: Api) -> bool {
    let mut installed = 0usize;

    if let Ok(m) = api.method(
        CH1C0_MANAGER,
        c"lotteryParasiteAppearance",
        c"System.Boolean",
        3,
    ) && api
        .add_hook(m, None, Some(post_lottery_parasite_appearance), false)
        .is_some()
    {
        installed += 1;
    }

    if let Ok(m) = api.method(PARASITE_LOTTERY, c"getRestrictNum", c"System.Int32", 1)
        && api
            .add_hook(m, None, Some(post_get_restrict_num), false)
            .is_some()
    {
        installed += 1;
    }

    if let Ok(m) = api.method(
        ENEMY_RANK_PARAM,
        c"getRankAttackHitNoAttackTime",
        c"System.Single",
        3,
    ) && api
        .add_hook(m, None, Some(post_scale_no_attack_time), false)
        .is_some()
    {
        installed += 1;
    }

    if let Ok(m) = api.method(
        ENEMY_RANK_PARAM,
        c"getRankSignActionNoAttackTime",
        c"System.Single",
        2,
    ) && api
        .add_hook(m, None, Some(post_scale_no_attack_time), false)
        .is_some()
    {
        installed += 1;
    }

    api.log_str(&format!("DynamicAI: installed {installed}/4 hook(s)."));
    installed > 0
}

unsafe extern "C" fn post_lottery_parasite_appearance(
    ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    if ret_val.is_null() {
        return;
    }
    let override_val = match PLAGAS_MODE.load(Ordering::Relaxed) {
        1 => Some(0usize), // Never
        2 => Some(1usize), // Always
        _ => None,
    };
    if let Some(val) = override_val {
        unsafe {
            *ret_val = ptr::without_provenance_mut(val);
        }
    }
}

unsafe extern "C" fn post_get_restrict_num(
    ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    if ret_val.is_null() {
        return;
    }
    let unlimited =
        UNLIMITED_PLAGAS.load(Ordering::Relaxed) || PLAGAS_MODE.load(Ordering::Relaxed) == 2;
    if unlimited {
        unsafe {
            *ret_val = ptr::without_provenance_mut(UNLIMITED_PLAGAS_COUNT);
        }
    }
}

unsafe extern "C" fn post_scale_no_attack_time(
    ret_val: *mut *mut c_void,
    _ret_ty: TypeDefinitionHandle,
    _ret_addr: u64,
) {
    if ret_val.is_null() {
        return;
    }
    let scale = f32::from_bits(ATTACK_COOLDOWN_SCALE_BITS.load(Ordering::Relaxed));
    let original = f32::from_bits(unsafe { *ret_val }.addr() as u32);
    if let Some(scaled) = scale_cooldown_value(original, scale) {
        unsafe {
            *ret_val = ptr::without_provenance_mut(scaled.to_bits() as usize);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cooldown_scaling_and_plagas_encoding() {
        assert_eq!(encode_plagas_mode(PlagasMode::Default), 0);
        assert_eq!(encode_plagas_mode(PlagasMode::Never), 1);
        assert_eq!(encode_plagas_mode(PlagasMode::Always), 2);

        assert_eq!(scale_cooldown_value(2.0, 1.0), None);
        assert_eq!(scale_cooldown_value(2.0, 0.0), Some(0.0));
        assert_eq!(scale_cooldown_value(2.0, 0.25), Some(0.5));
        assert_eq!(scale_cooldown_value(2.0, 2.5), Some(5.0));
        assert_eq!(scale_cooldown_value(30.0, 4.0), Some(MAX_COOLDOWN_SECONDS));
        assert_eq!(scale_cooldown_value(f32::NAN, 2.0), None);
    }
}
