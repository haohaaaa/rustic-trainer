//! Custom Motion & Facial Player (`Body` & `Face` for Player & Partner).
//!
//! # CRITICAL ENGINE INVARIANTS — DO NOT DELETE OR WEAKEN THESE COMMENTS
//! Future agents refactoring, splitting, or extending this module MUST preserve these invariants
//! and equivalent documentation comments verbatim:
//!
//! 1. **Pause + `changeMotion` blend (`pending_pause_frames` / `pulse_frames`)**:
//!    `MotionController::changeMotion` queues a cross-fade blend. If `GameObject::TimeScale` is
//!    `0.0` or `TreeLayer::Speed` is `0.0` when `changeMotion` runs, the blend weight stays near
//!    `0%` and the skeleton remains frozen in the old idle pose even though `get_MotionID()` /
//!    `get_Frame()` update (making `Frame` scrubbing appear dead). When `Pause` is clicked before
//!    picking a motion—or when picking a new motion while paused—always let the motion run at
//!    `1.0x` for `pending_pause_frames` (~10 frames) before resetting to frame `0` and freezing.
//!    Likewise, during `pulse_frames` for frame scrubbing/stepping, keep `TreeLayer::Speed = 1.0`
//!    so `via.motion.Motion` evaluates the new skeleton pose.
//! 2. **`LateUpdateBehavior` overwrite (`reapply_motion_player_late` + `GameObject::TimeScale`)**:
//!    RE4R's `MotionController` resets `TreeLayer::Speed` inside `LateUpdateBehavior`, so
//!    `TreeLayer::set_Speed` alone in `UpdateBehavior` has no effect. Both `GameObject::set_TimeScale`
//!    (for `Layer 0` and `Face`) and `reapply_motion_player_late` (called in `on_late_update`) are
//!    required, and `MotionPlayerState::has_active_overrides()` must stay wired into
//!    `GameState::needs_sync()` so ticks run every frame rather than every `150ms`.
//! 3. **Upper-body idle fidgets during `Body` `Lock` (`layer_set_blend_rate(0.0)`)**:
//!    RE4R runs parallel overwrite layers (e.g. `Layer 1` / `Layer 6`, `BlendMode = 0`) for idle
//!    fidgets (touching face, looking at hand). Locking `Layer 0` alone still allows those layers
//!    to overwrite the upper body. While `Lock` is active on a `Body` target, mute `idx != layer`
//!    via `TreeLayer::set_BlendRate(0.0)` in both `update_motion_player` and `reapply_motion_player_late`.
//! 4. **Replaying the same `(BankID, MotionID)` (`play.map(|req| req.start_frame)`)**:
//!    `MotionController::changeMotion` treats re-selecting the already-active `(bank_id, motion_id)`
//!    as a no-op; `Play` must also reset `TreeLayer::set_Frame(req.start_frame)`.
//! 5. **`get_FacialController` declaring type & UI availability**:
//!    `get_FacialController` is declared on `chainsaw.PlayerBodyUpdater` and
//!    `chainsaw.PartnerBodyUpdater` returning `chainsaw.FacialController_Base` (not
//!    `chainsaw.CharacterBodyUpdater` / `chainsaw.FacialController`). On sub-target resolution
//!    failure, preserve `has_player` / `has_partner` in `MotionCatalogView` so the UI never vanishes.

use std::collections::BTreeSet;
use std::sync::Arc;

use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

use crate::abi::{Api, Method, Object};

use super::{Game, VIA_MOTION};

const MOTION_BANK: &std::ffi::CStr = c"via.motion.MotionBank";
const MOTION_INFO: &std::ffi::CStr = c"via.motion.MotionInfo";
const TREE_LAYER: &std::ffi::CStr = c"via.motion.TreeLayer";
const COMPONENT: &std::ffi::CStr = c"via.Component";
const PLAYER_BODY_UPDATER: &std::ffi::CStr = c"chainsaw.PlayerBodyUpdater";
const PARTNER_BODY_UPDATER: &std::ffi::CStr = c"chainsaw.PartnerBodyUpdater";
const FACIAL_CONTROLLER_BASE: &std::ffi::CStr = c"chainsaw.FacialController_Base";
const STRING: &std::ffi::CStr = c"System.String";

const MAX_BANKS: u32 = 128;
const MAX_MOTIONS_PER_BANK: u32 = 512;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MotionTarget {
    #[default]
    PlayerBody,
    PlayerFace,
    PartnerBody,
    PartnerFace,
}

impl MotionTarget {
    pub const ALL: [(Self, &'static str); 4] = [
        (Self::PlayerBody, "Player Body"),
        (Self::PlayerFace, "Player Face"),
        (Self::PartnerBody, "Partner Body"),
        (Self::PartnerFace, "Partner Face"),
    ];

    pub const fn is_partner(self) -> bool {
        matches!(self, Self::PartnerBody | Self::PartnerFace)
    }

    pub const fn is_face(self) -> bool {
        matches!(self, Self::PlayerFace | Self::PartnerFace)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MotionPlayRequest {
    pub target: MotionTarget,
    pub layer: u32,
    pub bank_id: u32,
    pub motion_id: u32,
    pub start_frame: f32,
}

#[derive(Clone, Debug)]
pub struct MotionCatalogEntry {
    pub bank_id: u32,
    pub motion_id: u32,
    pub name: String,
    pub end_frame: f32,
}

#[derive(Clone, Debug, Default)]
pub struct MotionCatalogView {
    pub target: MotionTarget,
    pub layer: u32,
    pub layer_count: u32,
    pub banks: Vec<u32>,
    pub entries: Vec<MotionCatalogEntry>,
    pub active_bank_id: Option<u32>,
    pub active_motion_id: Option<u32>,
    pub active_frame: Option<f32>,
    pub active_end_frame: Option<f32>,
    pub active_speed: f32,
    pub speed_override: Option<f32>,
    pub paused: bool,
    pub loop_enabled: bool,
    pub locked: bool,
    pub has_player: bool,
    pub has_partner: bool,
}

#[derive(Default)]
pub(crate) struct MotionPlayerState {
    pub target: MotionTarget,
    pub layer: u32,
    root_addr: Option<usize>,
    scanned: bool,
    pub locked: Option<MotionPlayRequest>,
    pub paused: bool,
    has_played_motion: bool,
    pending_pause_frames: u8,
    pending_pause_reset_zero: bool,
    pub speed_override: Option<f32>,
    pub loop_enabled: bool,
    speed_dirty: bool,
    loop_dirty: bool,
    muted_other_layers: bool,
    timescale_dirty: Option<usize>,
    last_motion_go: Option<usize>,
    pulse_frames: u8,
    pulse_ts: f32,
    view: Arc<MotionCatalogView>,
}

impl MotionPlayerState {
    pub(crate) fn has_active_overrides(&self) -> bool {
        self.paused
            || self.pending_pause_frames > 0
            || self.speed_override.is_some()
            || self.loop_enabled
            || self.locked.is_some()
            || self.speed_dirty
            || self.loop_dirty
            || self.muted_other_layers
            || self.timescale_dirty.is_some()
            || self.pulse_frames > 0
    }

    pub(crate) fn clear(&mut self) {
        if self.root_addr.take().is_some()
            || self.scanned
            || self.locked.is_some()
            || self.paused
            || self.has_played_motion
            || self.pending_pause_frames > 0
            || self.speed_override.is_some()
            || self.loop_enabled
        {
            self.scanned = false;
            self.locked = None;
            self.paused = false;
            self.has_played_motion = false;
            self.pending_pause_frames = 0;
            self.pending_pause_reset_zero = false;
            self.speed_override = None;
            self.loop_enabled = false;
            self.speed_dirty = false;
            self.loop_dirty = false;
            self.muted_other_layers = false;
            self.timescale_dirty = None;
            self.last_motion_go = None;
            self.pulse_frames = 0;
            self.pulse_ts = 0.05;
            self.view = Arc::new(MotionCatalogView {
                target: self.target,
                layer: self.layer,
                active_speed: 1.0,
                ..MotionCatalogView::default()
            });
        }
    }

    pub(crate) fn view(&self) -> Arc<MotionCatalogView> {
        Arc::clone(&self.view)
    }
}

pub(super) struct MotionPlayerMethods {
    player_get_facial_controller: Option<Method>,
    partner_get_facial_controller: Option<Method>,
    component_get_game_object: Option<Method>,
    motion_get_layer_count: Option<Method>,
    motion_get_active_bank_count: Option<Method>,
    motion_get_active_bank: Option<Method>,
    motion_get_count: Option<Method>,
    motion_get_info_by_index: Option<Method>,
    bank_get_id: Option<Method>,
    info_get_motion_id: Option<Method>,
    info_get_motion_name: Option<Method>,
    info_get_end_frame: Option<Method>,
    layer_change_motion: Option<Method>,
    layer_get_speed: Option<Method>,
    layer_set_speed: Option<Method>,
    layer_set_wrap_mode: Option<Method>,
    layer_set_blend_rate: Option<Method>,
    string_length: Option<Method>,
    string_chars: Option<Method>,
}

impl MotionPlayerMethods {
    pub(super) fn resolve(api: Api) -> Self {
        Self {
            player_get_facial_controller: api
                .method(
                    PLAYER_BODY_UPDATER,
                    c"get_FacialController",
                    FACIAL_CONTROLLER_BASE,
                    0,
                )
                .ok(),
            partner_get_facial_controller: api
                .method(
                    PARTNER_BODY_UPDATER,
                    c"get_FacialController",
                    FACIAL_CONTROLLER_BASE,
                    0,
                )
                .ok(),
            component_get_game_object: api
                .method(COMPONENT, c"get_GameObject", super::VIA_GAME_OBJECT, 0)
                .ok(),
            motion_get_layer_count: api
                .method(VIA_MOTION, c"getLayerCount", c"System.UInt32", 0)
                .ok(),
            motion_get_active_bank_count: api
                .method(VIA_MOTION, c"getActiveMotionBankCount", c"System.UInt32", 0)
                .ok(),
            motion_get_active_bank: api
                .method(
                    VIA_MOTION,
                    c"getActiveMotionBank(System.UInt32)",
                    MOTION_BANK,
                    1,
                )
                .ok(),
            motion_get_count: api
                .method(
                    VIA_MOTION,
                    c"getMotionCount(System.UInt32)",
                    c"System.UInt32",
                    1,
                )
                .ok(),
            motion_get_info_by_index: api
                .method(
                    VIA_MOTION,
                    c"getMotionInfoByIndex(System.UInt32, System.UInt32, via.motion.MotionInfo)",
                    c"System.Boolean",
                    3,
                )
                .ok(),
            bank_get_id: api
                .method(MOTION_BANK, c"get_BankID", c"System.UInt32", 0)
                .ok(),
            info_get_motion_id: api
                .method(MOTION_INFO, c"get_MotionID", c"System.UInt32", 0)
                .ok(),
            info_get_motion_name: api.method(MOTION_INFO, c"get_MotionName", STRING, 0).ok(),
            info_get_end_frame: api
                .method(MOTION_INFO, c"get_MotionEndFrame", c"System.Single", 0)
                .ok(),
            layer_change_motion: api
                .method(
                    TREE_LAYER,
                    c"changeMotion(System.UInt32, System.UInt32, System.Single)",
                    c"System.Void",
                    3,
                )
                .ok(),
            layer_get_speed: api
                .method(TREE_LAYER, c"get_Speed", c"System.Single", 0)
                .ok(),
            layer_set_speed: api
                .method(TREE_LAYER, c"set_Speed(System.Single)", c"System.Void", 1)
                .ok(),
            layer_set_wrap_mode: api
                .method(
                    TREE_LAYER,
                    c"set_WrapMode(via.motion.WrapMode)",
                    c"System.Void",
                    1,
                )
                .ok(),
            layer_set_blend_rate: api
                .method(
                    TREE_LAYER,
                    c"set_BlendRate(System.Single)",
                    c"System.Void",
                    1,
                )
                .ok(),
            string_length: api.method(STRING, c"get_Length", c"System.Int32", 0).ok(),
            string_chars: api
                .method(STRING, c"get_Chars(System.Int32)", c"System.Char", 1)
                .ok(),
        }
    }
}

impl Game {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn update_motion_player(
        &self,
        api: Api,
        state: &mut MotionPlayerState,
        player_ctx: Object,
        player_body_go: Option<Object>,
        partner_ctx: Option<Object>,
        partner_body_go: Option<Object>,
        select: Option<(MotionTarget, u32)>,
        rescan: bool,
        play: Option<MotionPlayRequest>,
        lock_action: Option<Option<MotionPlayRequest>>,
        set_frame: Option<f32>,
        step_frame: Option<f32>,
        set_paused: Option<bool>,
        set_speed: Option<Option<f32>>,
        set_loop: Option<bool>,
        reset: bool,
        free_cam_active: bool,
    ) {
        let has_player = player_body_go.is_some();
        let has_partner = partner_ctx.is_some() && partner_body_go.is_some();

        if let Some((target, layer)) = select {
            if state.target != target || state.layer != layer {
                state.paused = false;
                state.has_played_motion = false;
                state.pending_pause_frames = 0;
                state.pending_pause_reset_zero = false;
                state.speed_override = None;
                state.loop_enabled = false;
                state.speed_dirty = false;
                state.loop_dirty = false;
                state.locked = None;
            }
            if state.target != target {
                state.target = target;
                state.scanned = false;
            }
            state.layer = layer;
        }
        if state.target.is_partner() && !has_partner {
            state.target = MotionTarget::PlayerBody;
            state.scanned = false;
            state.locked = None;
            state.paused = false;
            state.has_played_motion = false;
            state.pending_pause_frames = 0;
            state.pending_pause_reset_zero = false;
            state.speed_override = None;
            state.loop_enabled = false;
        }
        if rescan {
            state.scanned = false;
        }
        if reset {
            state.locked = None;
            state.paused = false;
            state.has_played_motion = false;
            state.pending_pause_frames = 0;
            state.pending_pause_reset_zero = false;
            state.speed_override = None;
            state.loop_enabled = false;
        } else {
            if let Some(lock_req) = lock_action {
                state.locked = lock_req;
            }
            if let Some(p) = set_paused {
                state.paused = p;
                if !p {
                    state.pending_pause_frames = 0;
                    state.pending_pause_reset_zero = false;
                }
            }
            if let Some(spd) = set_speed {
                state.speed_override = spd.map(|s| s.clamp(0.0, 5.0));
            }
            if let Some(lp) = set_loop {
                state.loop_enabled = lp;
            }
        }

        // Pressing WASD to move the character while game keyboard is active cancels Pause.
        if state.paused
            && !state.target.is_partner()
            && !free_cam_active
            && !super::is_blocking_game_keyboard()
            && wasd_pressed()
        {
            state.paused = false;
            state.pending_pause_frames = 0;
            state.pending_pause_reset_zero = false;
        }

        let (ctx, body_go) = if state.target.is_partner() {
            (partner_ctx, partner_body_go)
        } else {
            (Some(player_ctx), player_body_go)
        };

        let Some((motion_go, motion_ctrl)) =
            self.resolve_motion_target(api, state.target, ctx, body_go)
        else {
            state.clear();
            let view = Arc::make_mut(&mut state.view);
            view.has_player = has_player;
            view.has_partner = has_partner;
            return;
        };

        let Some(motion) = self.convenience.go_get_component.and_then(|get_comp| {
            let ty = api.runtime_type(VIA_MOTION)?;
            api.object_with_object(get_comp, motion_go, ty)
        }) else {
            state.clear();
            let view = Arc::make_mut(&mut state.view);
            view.has_player = has_player;
            view.has_partner = has_partner;
            return;
        };

        if state.root_addr != Some(motion_go.addr()) {
            if let Some(prev_addr) = state.timescale_dirty.take()
                && prev_addr != motion_go.addr()
                && let Some(set_ts) = self.convenience.go_set_time_scale
            {
                let _ = api.set_float(set_ts, Object::from_addr(prev_addr), -1.0);
            }
            state.root_addr = Some(motion_go.addr());
            state.scanned = false;
            state.locked = None;
        }
        state.last_motion_go = Some(motion_go.addr());
        // PITFALL (do NOT violate):
        // RE4R's MotionController::changeMotion queues a cross-fade blend. If GameObject::TimeScale
        // is already 0.0 (or TreeLayer::Speed is 0.0) when changeMotion is called, the blend weight
        // never advances out of the previous idle motion, leaving the skeleton frozen in the old
        // pose even though get_MotionID() / get_Frame() update and Frame scrubbing stops working
        // visually. Always let the new motion run at 1.0x for `pending_pause_frames` (~10 frames)
        // before resetting to frame 0 and freezing; similarly, during `pulse_frames` for frame
        // scrubbing, keep TreeLayer::Speed = 1.0 so Motion actually evaluates the new skeleton pose.
        if play.is_some() {
            state.has_played_motion = true;
            if state.paused {
                // Play in background for 10 frames at 1.0x so MotionController finishes blending,
                // then reset frame to 0 and engage real pause.
                state.pending_pause_frames = 10;
                state.pending_pause_reset_zero = true;
            }
        } else if state.pending_pause_frames > 0 {
            state.pending_pause_frames = state.pending_pause_frames.saturating_sub(1);
        } else if set_frame.is_some() || step_frame.is_some() {
            state.pulse_frames = state.pulse_frames.max(1);
            state.pulse_ts = 0.05;
        } else {
            state.pulse_frames = state.pulse_frames.saturating_sub(1);
        }

        let layer_count = self
            .motion_player
            .motion_get_layer_count
            .and_then(|m| api.integer(m, motion))
            .map(|v| (v as u32).max(1))
            .unwrap_or(1);
        let layer_idx = state.layer.min(layer_count.saturating_sub(1));
        state.layer = layer_idx;

        if !state.scanned {
            let (banks, entries) = self.scan_motion_catalog(api, motion);
            state.scanned = true;
            state.view = Arc::new(MotionCatalogView {
                target: state.target,
                layer: layer_idx,
                layer_count,
                banks,
                entries,
                active_bank_id: None,
                active_motion_id: None,
                active_frame: None,
                active_end_frame: None,
                locked: state.locked.is_some(),
                has_player,
                has_partner,
                ..MotionCatalogView::default()
            });
        }

        // Handle explicit play request
        if let Some(req) = play {
            self.apply_motion_change(api, motion, motion_ctrl, req);
            if state.locked.is_some() {
                state.locked = Some(req);
            }
        }

        // Read current layer state and enforce locked motion if active
        let layer_obj = self
            .convenience
            .motion_get_layer
            .and_then(|get_l| api.object_with_i32(get_l, motion, layer_idx as i32));

        let mut cur_bank = layer_obj.and_then(|l| {
            self.convenience
                .layer_get_bank_id
                .and_then(|m| api.integer(m, l))
                .map(|v| v as u32)
        });
        let mut cur_id = layer_obj.and_then(|l| {
            self.convenience
                .layer_get_motion_id
                .and_then(|m| api.integer(m, l))
                .map(|v| v as u32)
        });

        if let Some(locked_req) = state.locked
            && locked_req.target == state.target
            && locked_req.layer == layer_idx
            && (cur_bank != Some(locked_req.bank_id) || cur_id != Some(locked_req.motion_id))
        {
            self.apply_motion_change(api, motion, motion_ctrl, locked_req);
            cur_bank = Some(locked_req.bank_id);
            cur_id = Some(locked_req.motion_id);
        }

        let end_frame = layer_obj.and_then(|l| {
            self.convenience
                .layer_get_end_frame
                .and_then(|m| api.float(m, l))
                .filter(|v| v.is_finite() && *v > 0.0)
        });

        // When Lock is active on a Body motion, mute upper/additive layers (Layer 1..N)
        // so idle fidgets (touching face, looking at hand) on other layers don't overwrite it.
        if let (Some(get_l), Some(set_br)) = (
            self.convenience.motion_get_layer,
            self.motion_player.layer_set_blend_rate,
        ) {
            let should_mute = state.locked.is_some() && !state.target.is_face();
            if should_mute {
                for idx in 0..layer_count.min(16) {
                    if idx != layer_idx
                        && let Some(other_l) = api.object_with_i32(get_l, motion, idx as i32)
                    {
                        let _ = api.set_float(set_br, other_l, 0.0);
                    }
                }
                state.muted_other_layers = true;
            } else if state.muted_other_layers {
                for idx in 0..layer_count.min(16) {
                    if idx != layer_idx
                        && let Some(other_l) = api.object_with_i32(get_l, motion, idx as i32)
                    {
                        let _ = api.set_float(set_br, other_l, 1.0);
                    }
                }
                state.muted_other_layers = false;
            }
        }

        // Effective pause: do not freeze until a motion has been played AND any background blend finishes.
        let effectively_paused =
            state.paused && state.has_played_motion && state.pending_pause_frames == 0;

        // Apply GameObject::set_TimeScale when pausing or scaling Layer 0 / Face
        if let Some(set_ts) = self.convenience.go_set_time_scale {
            let apply_ts = (effectively_paused || state.speed_override.is_some())
                && (layer_idx == 0 || state.target.is_face());
            if apply_ts {
                let ts = if effectively_paused {
                    if state.pulse_frames > 0 {
                        state.pulse_ts
                    } else {
                        0.0
                    }
                } else {
                    state.speed_override.unwrap_or(1.0)
                };
                let _ = api.set_float(set_ts, motion_go, ts);
                state.timescale_dirty = Some(motion_go.addr());
            } else if let Some(prev_addr) = state.timescale_dirty.take() {
                let _ = api.set_float(set_ts, Object::from_addr(prev_addr), -1.0);
            }
        }

        // Apply Speed / Pause override on this TreeLayer
        if let (Some(l), Some(set_spd)) = (layer_obj, self.motion_player.layer_set_speed) {
            if effectively_paused && state.pulse_frames == 0 {
                let _ = api.set_float(set_spd, l, 0.0);
                state.speed_dirty = true;
            } else if effectively_paused {
                let _ = api.set_float(set_spd, l, 1.0);
                state.speed_dirty = true;
            } else if let Some(spd) = state.speed_override {
                let _ = api.set_float(set_spd, l, spd);
                state.speed_dirty = true;
            } else if state.speed_dirty {
                let _ = api.set_float(set_spd, l, 1.0);
                state.speed_dirty = false;
            }
        }

        // Apply WrapMode::Loop (2) / WrapMode::Default (0) override on this TreeLayer
        if let (Some(l), Some(set_wm)) = (layer_obj, self.motion_player.layer_set_wrap_mode) {
            if state.loop_enabled {
                let _ = api.set_integer(set_wm, l, 2);
                state.loop_dirty = true;
            } else if state.loop_dirty {
                let _ = api.set_integer(set_wm, l, 0);
                state.loop_dirty = false;
            }
        }

        let live_frame = layer_obj.and_then(|l| {
            self.convenience
                .layer_get_frame
                .and_then(|m| api.float(m, l))
                .filter(|v| v.is_finite())
        });

        let target_frame_to_apply = if effectively_paused && state.pending_pause_reset_zero {
            state.pending_pause_reset_zero = false;
            state.pulse_frames = state.pulse_frames.max(1);
            state.pulse_ts = 0.05;
            Some(0.0)
        } else if let Some(f) = set_frame {
            Some(f)
        } else if let Some(delta) = step_frame {
            live_frame.map(|cur| cur + delta)
        } else {
            play.map(|req| req.start_frame)
        };

        if let Some(target_frame) = target_frame_to_apply
            && target_frame.is_finite()
            && let (Some(l), Some(set_f)) = (layer_obj, self.convenience.layer_set_frame)
        {
            let clamped = end_frame.map_or(target_frame.max(0.0), |ef| target_frame.clamp(0.0, ef));
            let _ = api.set_float(set_f, l, clamped);
        }

        let cur_frame = if target_frame_to_apply.is_some() {
            layer_obj.and_then(|l| {
                self.convenience
                    .layer_get_frame
                    .and_then(|m| api.float(m, l))
                    .filter(|v| v.is_finite())
            })
        } else {
            live_frame
        };

        let cur_speed = layer_obj
            .and_then(|l| {
                self.motion_player
                    .layer_get_speed
                    .and_then(|m| api.float(m, l))
                    .filter(|v| v.is_finite())
            })
            .unwrap_or(if state.paused {
                0.0
            } else {
                state.speed_override.unwrap_or(1.0)
            });

        let view = Arc::make_mut(&mut state.view);
        view.target = state.target;
        view.layer = layer_idx;
        view.layer_count = layer_count;
        view.active_bank_id = cur_bank;
        view.active_motion_id = cur_id;
        view.active_frame = cur_frame;
        view.active_end_frame = end_frame;
        view.active_speed = cur_speed;
        view.speed_override = state.speed_override;
        view.paused = state.paused;
        view.loop_enabled = state.loop_enabled;
        view.locked = state.locked.is_some();
        view.has_player = has_player;
        view.has_partner = has_partner;
    }

    pub(crate) fn reapply_motion_player_late(&self, api: Api, state: &mut super::GameState) {
        let mp = &state.motion_player;
        let effectively_paused = mp.paused && mp.has_played_motion && mp.pending_pause_frames == 0;
        if !effectively_paused && mp.speed_override.is_none() && !mp.loop_enabled {
            return;
        }
        let Some(go_addr) = mp.last_motion_go else {
            return;
        };
        let motion_go = Object::from_addr(go_addr);
        if (effectively_paused || mp.speed_override.is_some())
            && (mp.layer == 0 || mp.target.is_face())
            && let Some(set_ts) = self.convenience.go_set_time_scale
        {
            let ts = if effectively_paused {
                if mp.pulse_frames > 0 {
                    mp.pulse_ts
                } else {
                    0.0
                }
            } else {
                mp.speed_override.unwrap_or(1.0)
            };
            let _ = api.set_float(set_ts, motion_go, ts);
        }
        let Some(motion) = self.convenience.go_get_component.and_then(|get_comp| {
            let ty = api.runtime_type(VIA_MOTION)?;
            api.object_with_object(get_comp, motion_go, ty)
        }) else {
            return;
        };
        let Some(layer_obj) = self
            .convenience
            .motion_get_layer
            .and_then(|get_l| api.object_with_i32(get_l, motion, mp.layer as i32))
        else {
            return;
        };
        if let Some(set_spd) = self.motion_player.layer_set_speed {
            if effectively_paused && mp.pulse_frames == 0 {
                let _ = api.set_float(set_spd, layer_obj, 0.0);
            } else if effectively_paused {
                let _ = api.set_float(set_spd, layer_obj, 1.0);
            } else if let Some(spd) = mp.speed_override {
                let _ = api.set_float(set_spd, layer_obj, spd);
            }
        }
        if mp.loop_enabled
            && let Some(set_wm) = self.motion_player.layer_set_wrap_mode
        {
            let _ = api.set_integer(set_wm, layer_obj, 2);
        }
        if mp.locked.is_some()
            && !mp.target.is_face()
            && let (Some(get_l), Some(set_br)) = (
                self.convenience.motion_get_layer,
                self.motion_player.layer_set_blend_rate,
            )
        {
            for idx in 0..mp.view.layer_count.min(16) {
                if idx != mp.layer
                    && let Some(other_l) = api.object_with_i32(get_l, motion, idx as i32)
                {
                    let _ = api.set_float(set_br, other_l, 0.0);
                }
            }
        }
    }

    fn resolve_motion_target(
        &self,
        api: Api,
        target: MotionTarget,
        ctx: Option<Object>,
        body_go: Option<Object>,
    ) -> Option<(Object, Option<Object>)> {
        let ctx = ctx?;
        let body_go = body_go?;
        let body_up = self
            .item_adder
            .char_body_updater
            .and_then(|m| api.object(m, ctx));
        if !target.is_face() {
            let mc = body_up.and_then(|bu| {
                self.convenience
                    .body_get_motion_controller
                    .and_then(|m| api.object(m, bu))
            });
            return Some((body_go, mc));
        }
        let get_facial = if target.is_partner() {
            self.motion_player.partner_get_facial_controller
        } else {
            self.motion_player.player_get_facial_controller
        };
        let face_ctrl = body_up.and_then(|bu| get_facial.and_then(|m| api.object(m, bu)))?;
        let face_go = self
            .motion_player
            .component_get_game_object
            .and_then(|m| api.object(m, face_ctrl))?;
        Some((face_go, None))
    }

    fn apply_motion_change(
        &self,
        api: Api,
        motion: Object,
        motion_ctrl: Option<Object>,
        req: MotionPlayRequest,
    ) {
        if let (Some(mc), Some(change_m)) = (motion_ctrl, self.convenience.mc_change_motion) {
            let _ = api.call_void_i32_u32_u32_f32(
                change_m,
                mc,
                req.layer as i32,
                req.bank_id,
                req.motion_id,
                req.start_frame,
            );
            return;
        }
        if let (Some(get_l), Some(change_l)) = (
            self.convenience.motion_get_layer,
            self.motion_player.layer_change_motion,
        ) && let Some(layer_obj) = api.object_with_i32(get_l, motion, req.layer as i32)
        {
            let _ = api.call_void_u32_u32_f32(
                change_l,
                layer_obj,
                req.bank_id,
                req.motion_id,
                req.start_frame,
            );
        }
    }

    fn scan_motion_catalog(&self, api: Api, motion: Object) -> (Vec<u32>, Vec<MotionCatalogEntry>) {
        let Some(bank_count) = self
            .motion_player
            .motion_get_active_bank_count
            .and_then(|m| api.integer(m, motion))
        else {
            return (Vec::new(), Vec::new());
        };
        let Some(get_bank) = self.motion_player.motion_get_active_bank else {
            return (Vec::new(), Vec::new());
        };
        let Some(bank_get_id) = self.motion_player.bank_get_id else {
            return (Vec::new(), Vec::new());
        };

        let mut unique_banks = BTreeSet::new();
        for idx in 0..(bank_count as u32).min(MAX_BANKS) {
            if let Some(bank) = api.object_with_u32(get_bank, motion, idx)
                && let Some(bank_id) = api.integer(bank_get_id, bank)
            {
                unique_banks.insert(bank_id as u32);
            }
        }

        let banks: Vec<u32> = unique_banks.into_iter().collect();
        let mut entries = Vec::new();
        let (
            Some(get_count),
            Some(get_info),
            Some(info_id),
            Some(info_name),
            Some(info_end),
            Some(str_len),
            Some(str_chars),
        ) = (
            self.motion_player.motion_get_count,
            self.motion_player.motion_get_info_by_index,
            self.motion_player.info_get_motion_id,
            self.motion_player.info_get_motion_name,
            self.motion_player.info_get_end_frame,
            self.motion_player.string_length,
            self.motion_player.string_chars,
        )
        else {
            return (banks, entries);
        };

        let Some(mi) = api.create_instance(MOTION_INFO) else {
            return (banks, entries);
        };

        for &bank_id in &banks {
            let Some(m_count) = api.u32_with_u32(get_count, motion, bank_id) else {
                continue;
            };
            for idx in 0..m_count.min(MAX_MOTIONS_PER_BANK) {
                if api
                    .boolean_with_u32_u32_object(get_info, motion, bank_id, idx, mi)
                    .unwrap_or(false)
                    && let Some(motion_id) = api.integer(info_id, mi).map(|v| v as u32)
                {
                    let name = api
                        .object(info_name, mi)
                        .and_then(|s| api.string_value(str_len, str_chars, s))
                        .unwrap_or_else(|| format!("motion_{motion_id}"));
                    let end_frame = api
                        .float(info_end, mi)
                        .filter(|v| v.is_finite())
                        .unwrap_or(0.0);
                    entries.push(MotionCatalogEntry {
                        bank_id,
                        motion_id,
                        name,
                        end_frame,
                    });
                }
            }
        }

        (banks, entries)
    }
}

fn wasd_pressed() -> bool {
    const WASD_VKS: [i32; 4] = [0x57, 0x41, 0x53, 0x44];
    WASD_VKS.iter().any(|&vk| {
        // SAFETY: `GetAsyncKeyState` reads physical key state with no pointer arguments.
        unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
    })
}
