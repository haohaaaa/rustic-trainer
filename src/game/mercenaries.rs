use std::ffi::CStr;
use std::time::{Duration, Instant};

use crate::abi::{Api, Field, Method, Object};
use crate::config::CheatSettings;

use super::{ActionRequests, Game, GameState};

const BOOL: &CStr = c"System.Boolean";
const F32: &CStr = c"System.Single";
const I32: &CStr = c"System.Int32";
const VOID: &CStr = c"System.Void";
const MERC_CTRL: &CStr = c"chainsaw.MercenariesModeController";
const MERC_TIMER: &CStr = c"chainsaw.MercenariesTimer";
const MERC_SCORE: &CStr = c"chainsaw.MercenariesScoreCounter";
const MERC_COMBO: &CStr = c"chainsaw.MercenariesComboCounter";
const MERC_RUSH: &CStr = c"chainsaw.MercenariesBulletRushMultiCounter";
const SCAN_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MercenariesSnapshot {
    pub active: bool,
    pub is_game_active: bool,
    pub time_left: f32,
    pub time_spent: f32,
    pub score: i32,
    pub combo_count: i32,
    pub max_combo_count: i32,
    pub combo_timer: f32,
    pub combo_limit: f32,
    pub is_combo: bool,
    pub mayhem_active: bool,
    pub mayhem_timer: f32,
    pub mayhem_limit: f32,
    pub mayhem_gauges: i32,
    pub mayhem_max_gauges: i32,
    pub mayhem_points: i32,
    pub mayhem_points_max: i32,
    pub kills: i32,
    pub spawn_max: i32,
}

#[derive(Default)]
pub(crate) struct MercenariesState {
    pub(crate) last_scan: Option<Instant>,
    pub(crate) cached_ctrl_addr: Option<usize>,
    pub(crate) frozen_time_left: Option<f32>,
    pub(crate) frozen_combo_timer: Option<f32>,
    pub(crate) last_combo_count: i32,
    pub(crate) frozen_mayhem_timer: Option<f32>,
    pub(crate) was_mayhem_active: bool,
}

impl MercenariesState {
    pub(crate) fn clear(&mut self) {
        self.last_scan = None;
        self.cached_ctrl_addr = None;
        self.frozen_time_left = None;
        self.frozen_combo_timer = None;
        self.last_combo_count = 0;
        self.frozen_mayhem_timer = None;
        self.was_mayhem_active = false;
    }
}

pub(super) struct MercenariesTargets {
    pub(super) ctrl_play_timer: Option<Field>,
    pub(super) ctrl_score_counter: Option<Field>,
    pub(super) ctrl_combo_counter: Option<Field>,
    pub(super) ctrl_rush_counter: Option<Field>,
    pub(super) ctrl_dead_enemy_count: Option<Field>,
    pub(super) ctrl_spawn_enemy_max: Option<Field>,
    pub(super) ctrl_is_game_active: Option<Method>,
    pub(super) ctrl_start_bullet_rush: Option<Method>,
    pub(super) ctrl_force_end_bullet_rush: Option<Method>,

    pub(super) timer_elapsed: Option<Field>,
    pub(super) timer_remain: Option<Field>,
    pub(super) timer_get_elapsed: Option<Method>,
    pub(super) timer_get_remain: Option<Method>,

    pub(super) score_get: Option<Method>,

    pub(super) combo_timer: Option<Field>,
    pub(super) combo_cnt: Option<Field>,
    pub(super) combo_max_cnt: Option<Field>,
    pub(super) combo_is_combo: Option<Method>,
    pub(super) combo_acception_time: Option<Method>,
    pub(super) combo_acception_limit: Option<Method>,

    pub(super) rush_now_point: Option<Field>,
    pub(super) rush_full_gauge_num: Option<Field>,
    pub(super) rush_one_gauge_max: Option<Field>,
    pub(super) rush_max_gauge_num: Option<Field>,
    pub(super) rush_timer: Option<Field>,
    pub(super) rush_limit_time: Option<Field>,
    pub(super) rush_is_busy: Option<Method>,
    pub(super) rush_all_full: Option<Method>,
    pub(super) rush_request_add_point: Option<Method>,
}

impl MercenariesTargets {
    pub(super) fn resolve(api: Api) -> Self {
        Self {
            ctrl_play_timer: api.field(MERC_CTRL, c"_PlayTimer", MERC_TIMER),
            ctrl_score_counter: api.field(MERC_CTRL, c"_ScoreCounter", MERC_SCORE),
            ctrl_combo_counter: api.field(MERC_CTRL, c"_ComboCounter", MERC_COMBO),
            ctrl_rush_counter: api.field(MERC_CTRL, c"_BulletRushMultiCounter", MERC_RUSH),
            ctrl_dead_enemy_count: api.field(MERC_CTRL, c"_DeadEnemyCount", I32),
            ctrl_spawn_enemy_max: api.field(MERC_CTRL, c"_SpawnEnemyMax", I32),
            ctrl_is_game_active: api.method(MERC_CTRL, c"get_IsGameActive", BOOL, 0).ok(),
            ctrl_start_bullet_rush: api.method(MERC_CTRL, c"startBulletRush", VOID, 0).ok(),
            ctrl_force_end_bullet_rush: api
                .method(MERC_CTRL, c"forceEndBulletRushTime", VOID, 0)
                .ok(),

            timer_elapsed: api.field(MERC_TIMER, c"_Timer", F32),
            timer_remain: api.field(MERC_TIMER, c"_RemainTimer", F32),
            timer_get_elapsed: api.method(MERC_TIMER, c"get_ElapsedTime", F32, 0).ok(),
            timer_get_remain: api.method(MERC_TIMER, c"get_RemainTime", F32, 0).ok(),

            score_get: api.method(MERC_SCORE, c"get_Score", I32, 0).ok(),

            combo_timer: api.field(MERC_COMBO, c"_Timer", F32),
            combo_cnt: api.field(MERC_COMBO, c"_ComboCnt", I32),
            combo_max_cnt: api.field(MERC_COMBO, c"_MaxComboCnt", I32),
            combo_is_combo: api.method(MERC_COMBO, c"get_IsCombo", BOOL, 0).ok(),
            combo_acception_time: api.method(MERC_COMBO, c"get_AcceptionTime", F32, 0).ok(),
            combo_acception_limit: api
                .method(MERC_COMBO, c"get_AcceptionLimitTime", F32, 0)
                .ok(),

            rush_now_point: api.field(MERC_RUSH, c"_NowRushPoint", I32),
            rush_full_gauge_num: api.field(MERC_RUSH, c"_FullGaugeNum", I32),
            rush_one_gauge_max: api.field(MERC_RUSH, c"_OneGaugeRushPointMax", I32),
            rush_max_gauge_num: api.field(MERC_RUSH, c"_MaxGaugeNum", I32),
            rush_timer: api.field(MERC_RUSH, c"_RushTimer", F32),
            rush_limit_time: api.field(MERC_RUSH, c"_RushLimitTime", F32),
            rush_is_busy: api.method(MERC_RUSH, c"get_IsRushTimeBusy", BOOL, 0).ok(),
            rush_all_full: api.method(MERC_RUSH, c"get_AllFullGauge", BOOL, 0).ok(),
            rush_request_add_point: api
                .method(MERC_RUSH, c"requestAddRushPoint(System.Int32)", VOID, 1)
                .or_else(|_| api.method(MERC_RUSH, c"requestAddRushPoint", VOID, 1))
                .ok(),
        }
    }
}

impl Game {
    fn find_mercenaries_controller(&self, api: Api) -> Option<Object> {
        let get_scene = self.lighting.get_current_scene?;
        let find_components = self.lighting.scene_find_components?;
        let comp_get = self.lighting.comp_array_get?;
        let comp_len = self.progression.array_get_length?;
        let scene = api.static_object(get_scene)?;
        let ctrl_type = api.runtime_type(MERC_CTRL)?;
        let arr = api.object_with_object(find_components, scene, ctrl_type)?;
        let len = api.integer(comp_len, arr).unwrap_or(0);
        if len <= 0 {
            return None;
        }
        api.object_with_i32(comp_get, arr, 0)
    }

    pub(super) fn update_mercenaries(
        &self,
        api: Api,
        settings: &CheatSettings,
        actions: &ActionRequests,
        state: &mut GameState,
    ) -> MercenariesSnapshot {
        let now = Instant::now();
        let needs_rescan = state.mercenaries.cached_ctrl_addr.is_none()
            || state
                .mercenaries
                .last_scan
                .is_none_or(|last| now.duration_since(last) >= SCAN_INTERVAL);

        let ctrl = if needs_rescan {
            state.mercenaries.last_scan = Some(now);
            let found = self.find_mercenaries_controller(api);
            let new_addr = found.map(Object::addr);
            if new_addr != state.mercenaries.cached_ctrl_addr {
                state.mercenaries.frozen_time_left = None;
                state.mercenaries.frozen_combo_timer = None;
                state.mercenaries.last_combo_count = 0;
                state.mercenaries.frozen_mayhem_timer = None;
                state.mercenaries.was_mayhem_active = false;
                state.mercenaries.cached_ctrl_addr = new_addr;
            }
            found
        } else {
            self.find_mercenaries_controller(api)
        };

        let Some(ctrl) = ctrl else {
            state.mercenaries.cached_ctrl_addr = None;
            return MercenariesSnapshot::default();
        };

        let m = &self.mercenaries;
        let mut snap = MercenariesSnapshot {
            active: true,
            is_game_active: m
                .ctrl_is_game_active
                .and_then(|method| api.boolean(method, ctrl))
                .unwrap_or(false),
            ..MercenariesSnapshot::default()
        };

        // 1. Timer (Time Left / Time Spent)
        if let Some(timer) = m.ctrl_play_timer.and_then(|f| api.object_field(f, ctrl)) {
            let mut remain = m
                .timer_remain
                .and_then(|f| api.f32_field(f, timer))
                .or_else(|| m.timer_get_remain.and_then(|mt| api.float(mt, timer)))
                .unwrap_or(0.0);
            let mut elapsed = m
                .timer_elapsed
                .and_then(|f| api.f32_field(f, timer))
                .or_else(|| m.timer_get_elapsed.and_then(|mt| api.float(mt, timer)))
                .unwrap_or(0.0);

            if let Some(target) = actions.merc_set_time_left {
                let clamped = target.clamp(0.0, 5999.0);
                if let Some(f) = m.timer_remain {
                    let _ = api.set_f32_field(f, timer, clamped);
                }
                remain = clamped;
                if settings.merc_freeze_timer {
                    state.mercenaries.frozen_time_left = Some(clamped);
                }
            } else if let Some(delta) = actions.merc_add_time_left {
                let updated = (remain + delta).clamp(0.0, 5999.0);
                if let Some(f) = m.timer_remain {
                    let _ = api.set_f32_field(f, timer, updated);
                }
                remain = updated;
                if settings.merc_freeze_timer {
                    state.mercenaries.frozen_time_left = Some(updated);
                }
            } else if settings.merc_freeze_timer {
                let anchor = *state.mercenaries.frozen_time_left.get_or_insert(remain);
                if let Some(f) = m.timer_remain {
                    let _ = api.set_f32_field(f, timer, anchor);
                }
                remain = anchor;
            } else {
                state.mercenaries.frozen_time_left = None;
            }

            if let Some(target) = actions.merc_set_time_spent {
                let clamped = target.clamp(0.0, 5999.0);
                if let Some(f) = m.timer_elapsed {
                    let _ = api.set_f32_field(f, timer, clamped);
                }
                elapsed = clamped;
            }

            snap.time_left = remain;
            snap.time_spent = elapsed;
        }

        // 2. Score display
        if let Some(score_counter) = m.ctrl_score_counter.and_then(|f| api.object_field(f, ctrl)) {
            snap.score = m
                .score_get
                .and_then(|mt| api.integer(mt, score_counter))
                .unwrap_or(0);
        }

        // 3. Combo Counter
        if let Some(combo) = m.ctrl_combo_counter.and_then(|f| api.object_field(f, ctrl)) {
            let mut combo_cnt = m
                .combo_cnt
                .and_then(|f| api.i32_field(f, combo))
                .unwrap_or(0);
            let mut max_combo = m
                .combo_max_cnt
                .and_then(|f| api.i32_field(f, combo))
                .unwrap_or(0);
            let is_combo = m
                .combo_is_combo
                .and_then(|mt| api.boolean(mt, combo))
                .unwrap_or(combo_cnt > 0);
            let mut combo_raw_timer = m
                .combo_timer
                .and_then(|f| api.f32_field(f, combo))
                .unwrap_or(0.0);
            let combo_limit = m
                .combo_acception_limit
                .and_then(|mt| api.float(mt, combo))
                .unwrap_or(0.0);

            if let Some(val) = actions.merc_set_combo {
                let clamped = val.clamp(0, 9999);
                if let Some(f) = m.combo_cnt {
                    let _ = api.set_i32_field(f, combo, clamped);
                    combo_cnt = clamped;
                }
                if clamped > max_combo
                    && let Some(f) = m.combo_max_cnt
                {
                    let _ = api.set_i32_field(f, combo, clamped);
                    max_combo = clamped;
                }
            }
            if let Some(val) = actions.merc_set_max_combo {
                let clamped = val.clamp(0, 9999);
                if let Some(f) = m.combo_max_cnt {
                    let _ = api.set_i32_field(f, combo, clamped);
                    max_combo = clamped;
                }
            }

            if settings.merc_freeze_combo_timer && is_combo {
                // Refresh anchor whenever combo increases so a fresh kill resets to full window
                if combo_cnt > state.mercenaries.last_combo_count
                    || state.mercenaries.frozen_combo_timer.is_none()
                {
                    state.mercenaries.frozen_combo_timer = Some(combo_raw_timer);
                }
                if let Some(anchor) = state.mercenaries.frozen_combo_timer
                    && let Some(f) = m.combo_timer
                {
                    let _ = api.set_f32_field(f, combo, anchor);
                    combo_raw_timer = anchor;
                }
            } else {
                state.mercenaries.frozen_combo_timer = None;
            }
            state.mercenaries.last_combo_count = combo_cnt;

            let combo_display_timer = m
                .combo_acception_time
                .and_then(|mt| api.float(mt, combo))
                .unwrap_or(combo_raw_timer);

            snap.combo_count = combo_cnt;
            snap.max_combo_count = max_combo;
            snap.is_combo = is_combo;
            snap.combo_timer = combo_display_timer;
            snap.combo_limit = combo_limit;
        }

        // 4. Mayhem (Bullet Rush Multi Counter)
        if let Some(rush) = m.ctrl_rush_counter.and_then(|f| api.object_field(f, ctrl)) {
            let is_busy = m
                .rush_is_busy
                .and_then(|mt| api.boolean(mt, rush))
                .unwrap_or(false);
            let max_gauges = m
                .rush_max_gauge_num
                .and_then(|f| api.i32_field(f, rush))
                .unwrap_or(1);
            let one_max = m
                .rush_one_gauge_max
                .and_then(|f| api.i32_field(f, rush))
                .unwrap_or(100);
            let mut full_gauges = m
                .rush_full_gauge_num
                .and_then(|f| api.i32_field(f, rush))
                .unwrap_or(0);
            let mut now_points = m
                .rush_now_point
                .and_then(|f| api.i32_field(f, rush))
                .unwrap_or(0);
            let mut rush_timer = m
                .rush_timer
                .and_then(|f| api.f32_field(f, rush))
                .unwrap_or(0.0);
            let rush_limit = m
                .rush_limit_time
                .and_then(|f| api.f32_field(f, rush))
                .unwrap_or(0.0);

            let want_fill = actions.merc_fill_mayhem
                || (settings.merc_max_mayhem_gauge
                    && !m
                        .rush_all_full
                        .and_then(|mt| api.boolean(mt, rush))
                        .unwrap_or(false));
            if want_fill {
                if let Some(add_pt) = m.rush_request_add_point {
                    let needed = one_max.saturating_mul(max_gauges.max(1));
                    let _ = api.set_integer(add_pt, rush, needed);
                }
                if let Some(f) = m.rush_full_gauge_num {
                    let _ = api.set_i32_field(f, rush, max_gauges);
                    full_gauges = max_gauges;
                }
                if let Some(f) = m.rush_now_point {
                    let _ = api.set_i32_field(f, rush, one_max);
                    now_points = one_max;
                }
            }

            if actions.merc_start_mayhem
                && let Some(start_fn) = m.ctrl_start_bullet_rush
            {
                let _ = api.call_void(start_fn, ctrl);
            }
            if actions.merc_end_mayhem
                && let Some(end_fn) = m.ctrl_force_end_bullet_rush
            {
                let _ = api.call_void(end_fn, ctrl);
            }

            if settings.merc_freeze_mayhem_timer && is_busy {
                if !state.mercenaries.was_mayhem_active
                    || state.mercenaries.frozen_mayhem_timer.is_none()
                {
                    state.mercenaries.frozen_mayhem_timer = Some(rush_timer);
                }
                if let Some(anchor) = state.mercenaries.frozen_mayhem_timer
                    && let Some(f) = m.rush_timer
                {
                    let _ = api.set_f32_field(f, rush, anchor);
                    rush_timer = anchor;
                }
            } else {
                state.mercenaries.frozen_mayhem_timer = None;
            }
            state.mercenaries.was_mayhem_active = is_busy;

            snap.mayhem_active = is_busy;
            snap.mayhem_timer = rush_timer;
            snap.mayhem_limit = rush_limit;
            snap.mayhem_gauges = full_gauges;
            snap.mayhem_max_gauges = max_gauges;
            snap.mayhem_points = now_points;
            snap.mayhem_points_max = one_max;
        }

        // 5. Kills
        let mut kills = m
            .ctrl_dead_enemy_count
            .and_then(|f| api.i32_field(f, ctrl))
            .unwrap_or(0);
        let spawn_max = m
            .ctrl_spawn_enemy_max
            .and_then(|f| api.i32_field(f, ctrl))
            .unwrap_or(150);
        if let Some(val) = actions.merc_set_kills {
            let clamped = val.clamp(0, spawn_max.max(9999));
            if let Some(f) = m.ctrl_dead_enemy_count {
                let _ = api.set_i32_field(f, ctrl, clamped);
                kills = clamped;
            }
        }
        snap.kills = kills;
        snap.spawn_max = spawn_max;

        snap
    }
}
