use std::mem::size_of;
use std::time::{Duration, Instant};

use egui::{
    Event, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, RawInput, Rect, TouchPhase, Vec2,
};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_ADD, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME,
    VK_INSERT, VK_LEFT, VK_MENU, VK_NEXT, VK_OEM_MINUS, VK_OEM_PERIOD, VK_OEM_PLUS, VK_PRIOR,
    VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_SUBTRACT, VK_TAB, VK_UP,
};
use windows::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, MOUSE_MOVE_ABSOLUTE, RAWINPUT, RAWINPUTHEADER, RID_INPUT,
    RIM_TYPEKEYBOARD, RIM_TYPEMOUSE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, RI_KEY_BREAK, RIM_INPUT, WM_CHAR, WM_INPUT, WM_KEYDOWN, WM_KEYUP, WM_KILLFOCUS,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDBLCLK, WM_MBUTTONDOWN, WM_MBUTTONUP,
    WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDBLCLK, WM_RBUTTONDOWN, WM_RBUTTONUP,
    WM_SETFOCUS, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use crate::config::{
    DEFAULT_TOGGLE_KEY, UNBOUND_HOTKEY, is_valid_toggle_key, sanitize_optional_hotkey,
    sanitize_toggle_key,
};

const WHEEL_DELTA: f32 = 120.0;
const WHEEL_POINTS_PER_NOTCH: f32 = 36.0;
const ESCAPE_RELEASE_GRACE: Duration = Duration::from_millis(160);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeySlot {
    OverlayToggle,
    FreeCamToggle,
    FreeCamLock,
    HidePlayer,
    StealthMode,
    FreezePartner,
    FreezePlayerAnim,
    FreezeAllChars,
    NoClip,
    BlinkForward,
    RestoreHealth,
    FreezeEnemies,
    QuickSave,
}

impl HotkeySlot {
    pub fn label(self) -> &'static str {
        match self {
            Self::OverlayToggle => "Overlay toggle",
            Self::FreeCamToggle => "Free Camera",
            Self::FreeCamLock => "Lock camera",
            Self::HidePlayer => "Hide player model",
            Self::StealthMode => "Stealth / Undetectable",
            Self::FreezePartner => "Freeze partner",
            Self::FreezePlayerAnim => "Freeze player animation",
            Self::FreezeAllChars => "Freeze all characters",
            Self::NoClip => "NoClip / Fly",
            Self::BlinkForward => "Teleport to aim",
            Self::RestoreHealth => "Restore full health",
            Self::FreezeEnemies => "Freeze enemies",
            Self::QuickSave => "Quick Save",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyCaptureResult {
    Bound {
        slot: HotkeySlot,
        vk: u16,
    },
    Conflict {
        slot: HotkeySlot,
        existing: HotkeySlot,
        vk: u16,
    },
}

pub struct InputBridge {
    visible: bool,
    focused: bool,
    toggle_vk: u16,
    free_cam_toggle_vk: u16,
    free_cam_lock_vk: u16,
    hide_player_vk: u16,
    stealth_vk: u16,
    freeze_partner_vk: u16,
    freeze_player_anim_vk: u16,
    freeze_all_chars_vk: u16,
    noclip_vk: u16,
    blink_vk: u16,
    restore_health_vk: u16,
    freeze_enemies_vk: u16,
    quick_save_vk: u16,
    pending_free_cam_toggle: bool,
    pending_free_cam_lock_toggle: bool,
    pending_hide_player_toggle: bool,
    pending_stealth_toggle: bool,
    pending_freeze_partner_toggle: bool,
    pending_freeze_player_anim_toggle: bool,
    pending_freeze_all_chars_toggle: bool,
    pending_noclip_toggle: bool,
    pending_blink_trigger: bool,
    pending_restore_health_trigger: bool,
    pending_freeze_enemies_toggle: bool,
    pending_quick_save_trigger: bool,
    capturing_hotkey: Option<HotkeySlot>,
    captured_hotkey: Option<HotkeyCaptureResult>,
    swallowing_escape: bool,
    escape_physically_down: bool,
    escape_released_at: Option<Instant>,
    swallowing_mouse_click: bool,
    mouse_click_physically_down: bool,
    mouse_click_released_at: Option<Instant>,
    window_rect_points: Option<Rect>,
    extra_overlay_rects_points: Vec<Rect>,
    gizmo_hovered: bool,
    pointer_pos_px: Option<Pos2>,
    last_client_cursor_px: Option<Pos2>,
    game_cursor_active: bool,
    raw_mouse_delta_px: Vec2,
    viewport_px: Vec2,
    pixels_per_point: f32,
    wants_pointer: bool,
    wants_keyboard: bool,
    escape_closes_modal: bool,
    freeze_pointer: bool,
    free_cam_flying: bool,
    free_cam_freeze_player: bool,
    pending_surrogate: Option<u16>,
    events: Vec<Event>,
    started: Instant,
}

impl Default for InputBridge {
    fn default() -> Self {
        Self {
            visible: false,
            focused: false,
            toggle_vk: DEFAULT_TOGGLE_KEY,
            free_cam_toggle_vk: UNBOUND_HOTKEY,
            free_cam_lock_vk: UNBOUND_HOTKEY,
            hide_player_vk: UNBOUND_HOTKEY,
            stealth_vk: UNBOUND_HOTKEY,
            freeze_partner_vk: UNBOUND_HOTKEY,
            freeze_player_anim_vk: UNBOUND_HOTKEY,
            freeze_all_chars_vk: UNBOUND_HOTKEY,
            noclip_vk: UNBOUND_HOTKEY,
            blink_vk: UNBOUND_HOTKEY,
            restore_health_vk: UNBOUND_HOTKEY,
            freeze_enemies_vk: UNBOUND_HOTKEY,
            quick_save_vk: UNBOUND_HOTKEY,
            pending_free_cam_toggle: false,
            pending_free_cam_lock_toggle: false,
            pending_hide_player_toggle: false,
            pending_stealth_toggle: false,
            pending_freeze_partner_toggle: false,
            pending_freeze_player_anim_toggle: false,
            pending_freeze_all_chars_toggle: false,
            pending_noclip_toggle: false,
            pending_blink_trigger: false,
            pending_restore_health_trigger: false,
            pending_freeze_enemies_toggle: false,
            pending_quick_save_trigger: false,
            capturing_hotkey: None,
            captured_hotkey: None,
            swallowing_escape: false,
            escape_physically_down: false,
            escape_released_at: None,
            swallowing_mouse_click: false,
            mouse_click_physically_down: false,
            mouse_click_released_at: None,
            window_rect_points: None,
            extra_overlay_rects_points: Vec::new(),
            gizmo_hovered: false,
            pointer_pos_px: None,
            last_client_cursor_px: None,
            game_cursor_active: true,
            raw_mouse_delta_px: Vec2::ZERO,
            viewport_px: Vec2::new(1280.0, 720.0),
            pixels_per_point: 1.0,
            wants_pointer: false,
            wants_keyboard: false,
            escape_closes_modal: false,
            freeze_pointer: false,
            free_cam_flying: false,
            free_cam_freeze_player: true,
            pending_surrogate: None,
            events: Vec::new(),
            started: Instant::now(),
        }
    }
}

impl InputBridge {
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn is_focused(&self) -> bool {
        self.visible && self.focused
    }

    pub fn set_visible(&mut self, visible: bool) {
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        self.focused = visible;
        self.pending_surrogate = None;
        self.freeze_pointer = false;
        if visible {
            let pos_px = self.ensure_pointer_px();
            self.events
                .push(Event::PointerMoved(self.to_points(pos_px)));
        } else {
            self.wants_pointer = false;
            self.wants_keyboard = false;
            self.escape_closes_modal = false;
            self.window_rect_points = None;
            self.extra_overlay_rects_points.clear();
            self.gizmo_hovered = false;
            self.events.push(Event::PointerGone);
        }
    }

    pub fn set_focused(&mut self, focused: bool) {
        let next = self.visible && focused;
        if self.focused == next {
            return;
        }
        self.focused = next;
        self.pending_surrogate = None;
        self.freeze_pointer = false;
        if next {
            let pos_px = self.ensure_pointer_px();
            self.events
                .push(Event::PointerMoved(self.to_points(pos_px)));
        } else {
            self.wants_pointer = false;
            self.wants_keyboard = false;
        }
    }

    pub fn set_overlay_bounds(&mut self, window_rect_points: Option<Rect>, gizmo_hovered: bool) {
        self.window_rect_points = window_rect_points;
        self.gizmo_hovered = gizmo_hovered;
    }

    pub fn set_extra_overlay_rects(&mut self, rects: Vec<Rect>) {
        self.extra_overlay_rects_points = rects;
    }

    pub fn set_escape_closes_modal(&mut self, open: bool) {
        self.escape_closes_modal = open;
    }

    fn is_pointer_over_overlay(&self, pos_px: Pos2) -> bool {
        // egui's resizable Window grab handles extend resize_grab_radius_side (3 pt)
        // plus interact_radius (5 pt) = 8 pt outside the window rect.
        const RESIZE_GRAB_MARGIN_PT: f32 = 10.0;
        let pos_pt = self.to_points(pos_px);
        self.wants_pointer
            || self.gizmo_hovered
            || self
                .window_rect_points
                .is_some_and(|rect| rect.expand(RESIZE_GRAB_MARGIN_PT).contains(pos_pt))
            || self
                .extra_overlay_rects_points
                .iter()
                .any(|rect| rect.expand(RESIZE_GRAB_MARGIN_PT).contains(pos_pt))
    }

    pub fn pointer_pos(&self) -> Option<Pos2> {
        self.pointer_pos_px.map(|px| self.to_points(px))
    }

    pub fn set_toggle_key(&mut self, vk: u16) {
        self.toggle_vk = sanitize_toggle_key(vk);
    }

    pub fn set_free_cam_hotkeys(&mut self, toggle_vk: u16, lock_vk: u16) {
        self.free_cam_toggle_vk = sanitize_optional_hotkey(toggle_vk);
        self.free_cam_lock_vk = sanitize_optional_hotkey(lock_vk);
    }

    pub fn set_player_hotkeys(
        &mut self,
        hide_player_vk: u16,
        stealth_vk: u16,
        freeze_partner_vk: u16,
    ) {
        self.hide_player_vk = sanitize_optional_hotkey(hide_player_vk);
        self.stealth_vk = sanitize_optional_hotkey(stealth_vk);
        self.freeze_partner_vk = sanitize_optional_hotkey(freeze_partner_vk);
    }

    pub fn set_pose_hotkeys(&mut self, freeze_player_anim_vk: u16, freeze_all_chars_vk: u16) {
        self.freeze_player_anim_vk = sanitize_optional_hotkey(freeze_player_anim_vk);
        self.freeze_all_chars_vk = sanitize_optional_hotkey(freeze_all_chars_vk);
    }

    pub fn set_mobility_hotkeys(&mut self, noclip_vk: u16, blink_vk: u16) {
        self.noclip_vk = sanitize_optional_hotkey(noclip_vk);
        self.blink_vk = sanitize_optional_hotkey(blink_vk);
    }

    pub fn set_utility_hotkeys(
        &mut self,
        restore_health_vk: u16,
        freeze_enemies_vk: u16,
        quick_save_vk: u16,
    ) {
        self.restore_health_vk = sanitize_optional_hotkey(restore_health_vk);
        self.freeze_enemies_vk = sanitize_optional_hotkey(freeze_enemies_vk);
        self.quick_save_vk = sanitize_optional_hotkey(quick_save_vk);
    }

    pub fn take_free_cam_hotkey_toggles(&mut self) -> (bool, bool) {
        let toggle = std::mem::take(&mut self.pending_free_cam_toggle);
        let lock = std::mem::take(&mut self.pending_free_cam_lock_toggle);
        (toggle, lock)
    }

    pub fn take_player_hotkey_toggles(&mut self) -> (bool, bool, bool) {
        let hide = std::mem::take(&mut self.pending_hide_player_toggle);
        let stealth = std::mem::take(&mut self.pending_stealth_toggle);
        let freeze_partner = std::mem::take(&mut self.pending_freeze_partner_toggle);
        (hide, stealth, freeze_partner)
    }

    pub fn take_pose_hotkey_toggles(&mut self) -> (bool, bool) {
        let freeze_player_anim = std::mem::take(&mut self.pending_freeze_player_anim_toggle);
        let freeze_all_chars = std::mem::take(&mut self.pending_freeze_all_chars_toggle);
        (freeze_player_anim, freeze_all_chars)
    }

    pub fn take_mobility_hotkey_triggers(&mut self) -> (bool, bool) {
        let noclip = std::mem::take(&mut self.pending_noclip_toggle);
        let blink = std::mem::take(&mut self.pending_blink_trigger);
        (noclip, blink)
    }

    pub fn take_utility_hotkey_triggers(&mut self) -> (bool, bool, bool) {
        let restore_health = std::mem::take(&mut self.pending_restore_health_trigger);
        let freeze_enemies = std::mem::take(&mut self.pending_freeze_enemies_toggle);
        let quick_save = std::mem::take(&mut self.pending_quick_save_trigger);
        (restore_health, freeze_enemies, quick_save)
    }

    pub fn start_hotkey_capture(&mut self, slot: HotkeySlot) {
        self.capturing_hotkey = Some(slot);
        self.captured_hotkey = None;
    }

    pub fn cancel_hotkey_capture(&mut self) {
        self.capturing_hotkey = None;
    }

    pub fn capturing_hotkey(&self) -> Option<HotkeySlot> {
        self.capturing_hotkey
    }

    pub fn take_captured_hotkey(&mut self) -> Option<HotkeyCaptureResult> {
        self.captured_hotkey.take()
    }

    fn conflicting_slot(&self, target: HotkeySlot, vk: u16) -> Option<HotkeySlot> {
        if vk == UNBOUND_HOTKEY {
            return None;
        }
        [
            (HotkeySlot::OverlayToggle, self.toggle_vk),
            (HotkeySlot::FreeCamToggle, self.free_cam_toggle_vk),
            (HotkeySlot::FreeCamLock, self.free_cam_lock_vk),
            (HotkeySlot::HidePlayer, self.hide_player_vk),
            (HotkeySlot::StealthMode, self.stealth_vk),
            (HotkeySlot::FreezePartner, self.freeze_partner_vk),
            (HotkeySlot::FreezePlayerAnim, self.freeze_player_anim_vk),
            (HotkeySlot::FreezeAllChars, self.freeze_all_chars_vk),
            (HotkeySlot::NoClip, self.noclip_vk),
            (HotkeySlot::BlinkForward, self.blink_vk),
            (HotkeySlot::RestoreHealth, self.restore_health_vk),
            (HotkeySlot::FreezeEnemies, self.freeze_enemies_vk),
            (HotkeySlot::QuickSave, self.quick_save_vk),
        ]
        .into_iter()
        .find_map(|(slot, existing_vk)| {
            (slot != target && existing_vk != UNBOUND_HOTKEY && existing_vk == vk).then_some(slot)
        })
    }

    pub fn set_freeze_pointer(&mut self, freeze: bool) {
        self.freeze_pointer = freeze;
    }

    pub fn take_mouse_delta_points(&mut self) -> Vec2 {
        let delta_px = std::mem::replace(&mut self.raw_mouse_delta_px, Vec2::ZERO);
        let ppp = self.pixels_per_point.max(0.5);
        Vec2::new(delta_px.x / ppp, delta_px.y / ppp)
    }

    pub fn set_game_cursor_active(&mut self, active: bool) {
        self.game_cursor_active = active;
    }

    pub fn set_free_cam_state(&mut self, flying: bool, freeze_player: bool) {
        self.free_cam_flying = flying;
        self.free_cam_freeze_player = freeze_player;
    }

    fn is_free_cam_capturing(&self, host_drawing_ui: bool) -> bool {
        self.free_cam_flying && !self.is_focused() && !self.uses_os_cursor(host_drawing_ui)
    }

    pub fn uses_os_cursor(&self, host_drawing_ui: bool) -> bool {
        host_drawing_ui || self.game_cursor_active
    }

    pub fn update_capture(&mut self, wants_pointer: bool, wants_keyboard: bool) {
        self.wants_pointer = self.is_focused() && wants_pointer;
        self.wants_keyboard = self.is_focused() && wants_keyboard;
    }

    pub fn is_swallowing_escape(&mut self) -> bool {
        if !self.swallowing_escape {
            return false;
        }
        if !self.escape_physically_down
            && let Some(released_at) = self.escape_released_at
            && released_at.elapsed() >= ESCAPE_RELEASE_GRACE
        {
            self.swallowing_escape = false;
            self.escape_released_at = None;
            return false;
        }
        true
    }

    pub fn is_swallowing_mouse_click(&mut self) -> bool {
        if !self.swallowing_mouse_click {
            return false;
        }
        if !self.mouse_click_physically_down
            && let Some(released_at) = self.mouse_click_released_at
            && released_at.elapsed() >= ESCAPE_RELEASE_GRACE
        {
            self.swallowing_mouse_click = false;
            self.mouse_click_released_at = None;
            return false;
        }
        true
    }

    /// Returns `(block_all_keyboard, block_escape_when_visible, block_mouse_buttons)`.
    pub fn capture_flags(&mut self, host_drawing_ui: bool) -> (bool, bool, bool) {
        let swallowing_esc = self.is_swallowing_escape();
        let swallowing_click = self.is_swallowing_mouse_click();
        let focused = self.is_focused();
        let os_cursor = self.uses_os_cursor(host_drawing_ui);
        let free_cam_active = self.is_free_cam_capturing(host_drawing_ui);
        crate::game::set_free_cam_flying_active(free_cam_active);
        let free_cam_freeze = free_cam_active && self.free_cam_freeze_player;
        let over_overlay = self.visible
            && self
                .pointer_pos_px
                .is_some_and(|pos_px| self.is_pointer_over_overlay(pos_px));
        let block_all = (focused && (self.wants_keyboard || self.capturing_hotkey.is_some()))
            || swallowing_esc
            || free_cam_freeze;
        let block_esc = self.visible || swallowing_esc;
        let block_mouse = (self.visible
            && (over_overlay || self.freeze_pointer || (focused && !os_cursor)))
            || swallowing_click
            || free_cam_freeze;
        (block_all, block_esc, block_mouse)
    }

    fn latch_escape_down(&mut self) {
        self.swallowing_escape = true;
        self.escape_physically_down = true;
        self.escape_released_at = None;
    }

    fn latch_escape_up(&mut self) {
        if self.swallowing_escape {
            self.escape_physically_down = false;
            if self.escape_released_at.is_none() {
                self.escape_released_at = Some(Instant::now());
            }
        }
    }

    fn clear_escape_latch(&mut self) {
        self.swallowing_escape = false;
        self.escape_physically_down = false;
        self.escape_released_at = None;
    }

    fn latch_mouse_click_down(&mut self) {
        self.swallowing_mouse_click = true;
        self.mouse_click_physically_down = true;
        self.mouse_click_released_at = None;
    }

    fn latch_mouse_click_up(&mut self) {
        if self.swallowing_mouse_click {
            self.mouse_click_physically_down = false;
            if self.mouse_click_released_at.is_none() {
                self.mouse_click_released_at = Some(Instant::now());
            }
        }
    }

    fn clear_mouse_click_latch(&mut self) {
        self.swallowing_mouse_click = false;
        self.mouse_click_physically_down = false;
        self.mouse_click_released_at = None;
    }

    pub fn take_raw_input(
        &mut self,
        width_px: u32,
        height_px: u32,
        native_pixels_per_point: f32,
        effective_pixels_per_point: f32,
    ) -> RawInput {
        let _ = self.is_swallowing_escape();
        let _ = self.is_swallowing_mouse_click();
        let native_ppp = native_pixels_per_point.max(0.5);
        let ppp = effective_pixels_per_point.max(0.5);
        let scale_changed = (self.pixels_per_point - ppp).abs() > f32::EPSILON;
        self.pixels_per_point = ppp;
        self.viewport_px = Vec2::new((width_px as f32).max(1.0), (height_px as f32).max(1.0));
        if self.visible {
            let clamped_px = self
                .ensure_pointer_px()
                .clamp(Pos2::ZERO, self.viewport_px.to_pos2());
            self.pointer_pos_px = Some(clamped_px);
            if scale_changed {
                self.events
                    .push(Event::PointerMoved(self.to_points(clamped_px)));
            }
        }

        let viewport_points = Vec2::new(
            (self.viewport_px.x / ppp).max(1.0),
            (self.viewport_px.y / ppp).max(1.0),
        );
        let mut events = Vec::with_capacity(self.events.len() + 1);
        events.push(Event::ModifiersChanged(current_modifiers()));
        events.append(&mut self.events);

        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, viewport_points)),
            time: Some(self.started.elapsed().as_secs_f64()),
            events,
            ..Default::default()
        };
        if let Some(viewport) = input.viewports.get_mut(&input.viewport_id) {
            viewport.native_pixels_per_point = Some(native_ppp);
        }
        input
    }

    /// Processes a Win32 window message. Returns `true` to pass the message to the game.
    pub fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: u64,
        lparam: i64,
        host_drawing_ui: bool,
    ) -> bool {
        let _ = self.is_swallowing_escape();
        let _ = self.is_swallowing_mouse_click();

        if msg == WM_KILLFOCUS {
            self.clear_escape_latch();
            self.clear_mouse_click_latch();
        }

        if msg == WM_MOUSEMOVE && self.uses_os_cursor(host_drawing_ui) {
            let pos_px = self.client_pos_px(hwnd, lparam);
            self.last_client_cursor_px = Some(pos_px);
            if !self.visible {
                self.pointer_pos_px = Some(pos_px);
            }
        }

        // Intercept raw keyboard packets for the toggle key, hotkey capture, and Esc lifecycle
        // across Focused -> Standby -> Hidden transitions.
        if msg == WM_INPUT
            && let RawInputPacket::Keyboard { vkey, is_break } = read_raw_input_packet(lparam)
        {
            if vkey == self.toggle_vk {
                return false;
            }
            if !(self.is_focused() && self.wants_keyboard)
                && ((self.free_cam_toggle_vk != UNBOUND_HOTKEY && vkey == self.free_cam_toggle_vk)
                    || (self.free_cam_lock_vk != UNBOUND_HOTKEY && vkey == self.free_cam_lock_vk)
                    || (self.hide_player_vk != UNBOUND_HOTKEY && vkey == self.hide_player_vk)
                    || (self.stealth_vk != UNBOUND_HOTKEY && vkey == self.stealth_vk)
                    || (self.freeze_partner_vk != UNBOUND_HOTKEY && vkey == self.freeze_partner_vk)
                    || (self.freeze_player_anim_vk != UNBOUND_HOTKEY
                        && vkey == self.freeze_player_anim_vk)
                    || (self.freeze_all_chars_vk != UNBOUND_HOTKEY
                        && vkey == self.freeze_all_chars_vk)
                    || (self.noclip_vk != UNBOUND_HOTKEY && vkey == self.noclip_vk)
                    || (self.blink_vk != UNBOUND_HOTKEY && vkey == self.blink_vk))
            {
                return false;
            }
            if self.capturing_hotkey.is_some() && self.is_focused() {
                if vkey == VK_ESCAPE.0 {
                    if is_break {
                        self.latch_escape_up();
                    } else {
                        self.swallowing_escape = true;
                        self.escape_released_at = None;
                    }
                }
                return false;
            }
            if vkey == VK_ESCAPE.0 {
                if self.visible {
                    if is_break {
                        self.latch_escape_up();
                    } else {
                        self.swallowing_escape = true;
                        self.escape_released_at = None;
                    }
                    return false;
                } else if self.swallowing_escape {
                    if is_break {
                        self.latch_escape_up();
                        return false;
                    } else if self.escape_physically_down {
                        return false;
                    } else {
                        self.clear_escape_latch();
                        return true;
                    }
                }
            }
        }

        if let Some(slot) = self.capturing_hotkey
            && self.is_focused()
        {
            match msg {
                WM_KEYDOWN | WM_SYSKEYDOWN => {
                    if (lparam & (1 << 30)) == 0 {
                        let vk = wparam as u16;
                        if vk == VK_ESCAPE.0 {
                            self.capturing_hotkey = None;
                            self.latch_escape_down();
                        } else if is_valid_toggle_key(vk) {
                            if let Some(existing) = self.conflicting_slot(slot, vk) {
                                self.captured_hotkey =
                                    Some(HotkeyCaptureResult::Conflict { slot, existing, vk });
                            } else {
                                match slot {
                                    HotkeySlot::OverlayToggle => self.toggle_vk = vk,
                                    HotkeySlot::FreeCamToggle => self.free_cam_toggle_vk = vk,
                                    HotkeySlot::FreeCamLock => self.free_cam_lock_vk = vk,
                                    HotkeySlot::HidePlayer => self.hide_player_vk = vk,
                                    HotkeySlot::StealthMode => self.stealth_vk = vk,
                                    HotkeySlot::FreezePartner => self.freeze_partner_vk = vk,
                                    HotkeySlot::FreezePlayerAnim => self.freeze_player_anim_vk = vk,
                                    HotkeySlot::FreezeAllChars => self.freeze_all_chars_vk = vk,
                                    HotkeySlot::NoClip => self.noclip_vk = vk,
                                    HotkeySlot::BlinkForward => self.blink_vk = vk,
                                    HotkeySlot::RestoreHealth => self.restore_health_vk = vk,
                                    HotkeySlot::FreezeEnemies => self.freeze_enemies_vk = vk,
                                    HotkeySlot::QuickSave => self.quick_save_vk = vk,
                                }
                                self.captured_hotkey =
                                    Some(HotkeyCaptureResult::Bound { slot, vk });
                            }
                            self.capturing_hotkey = None;
                        }
                    }
                    return false;
                }
                WM_KEYUP | WM_SYSKEYUP => {
                    if wparam == u64::from(VK_ESCAPE.0) {
                        self.latch_escape_up();
                    }
                    return false;
                }
                WM_CHAR => return false,
                _ => {}
            }
        }

        if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP)
            && wparam == u64::from(self.toggle_vk)
        {
            if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN) && (lparam & (1 << 30)) == 0 {
                if !self.visible {
                    self.set_visible(true);
                } else if !self.focused {
                    self.set_focused(true);
                } else {
                    self.set_visible(false);
                }
            }
            return false;
        }

        if !(self.is_focused() && self.wants_keyboard)
            && matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP)
        {
            if self.free_cam_toggle_vk != UNBOUND_HOTKEY
                && wparam == u64::from(self.free_cam_toggle_vk)
            {
                if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN) && (lparam & (1 << 30)) == 0 {
                    self.pending_free_cam_toggle = true;
                }
                return false;
            }
            if self.free_cam_lock_vk != UNBOUND_HOTKEY && wparam == u64::from(self.free_cam_lock_vk)
            {
                if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN) && (lparam & (1 << 30)) == 0 {
                    self.pending_free_cam_lock_toggle = true;
                }
                return false;
            }
            if self.hide_player_vk != UNBOUND_HOTKEY && wparam == u64::from(self.hide_player_vk) {
                if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN) && (lparam & (1 << 30)) == 0 {
                    self.pending_hide_player_toggle = true;
                }
                return false;
            }
            if self.stealth_vk != UNBOUND_HOTKEY && wparam == u64::from(self.stealth_vk) {
                if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN) && (lparam & (1 << 30)) == 0 {
                    self.pending_stealth_toggle = true;
                }
                return false;
            }
            if self.freeze_partner_vk != UNBOUND_HOTKEY
                && wparam == u64::from(self.freeze_partner_vk)
            {
                if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN) && (lparam & (1 << 30)) == 0 {
                    self.pending_freeze_partner_toggle = true;
                }
                return false;
            }
            if self.freeze_player_anim_vk != UNBOUND_HOTKEY
                && wparam == u64::from(self.freeze_player_anim_vk)
            {
                if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN) && (lparam & (1 << 30)) == 0 {
                    self.pending_freeze_player_anim_toggle = true;
                }
                return false;
            }
            if self.freeze_all_chars_vk != UNBOUND_HOTKEY
                && wparam == u64::from(self.freeze_all_chars_vk)
            {
                if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN) && (lparam & (1 << 30)) == 0 {
                    self.pending_freeze_all_chars_toggle = true;
                }
                return false;
            }
            if self.noclip_vk != UNBOUND_HOTKEY && wparam == u64::from(self.noclip_vk) {
                if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN) && (lparam & (1 << 30)) == 0 {
                    self.pending_noclip_toggle = true;
                }
                return false;
            }
            if self.blink_vk != UNBOUND_HOTKEY && wparam == u64::from(self.blink_vk) {
                if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN) && (lparam & (1 << 30)) == 0 {
                    self.pending_blink_trigger = true;
                }
                return false;
            }
            if self.restore_health_vk != UNBOUND_HOTKEY
                && wparam == u64::from(self.restore_health_vk)
            {
                if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN) && (lparam & (1 << 30)) == 0 {
                    self.pending_restore_health_trigger = true;
                }
                return false;
            }
            if self.freeze_enemies_vk != UNBOUND_HOTKEY
                && wparam == u64::from(self.freeze_enemies_vk)
            {
                if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN) && (lparam & (1 << 30)) == 0 {
                    self.pending_freeze_enemies_toggle = true;
                }
                return false;
            }
            if self.quick_save_vk != UNBOUND_HOTKEY && wparam == u64::from(self.quick_save_vk) {
                if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN) && (lparam & (1 << 30)) == 0 {
                    self.pending_quick_save_trigger = true;
                }
                return false;
            }
        }

        // Two-step Escape progression:
        // 1st Esc while Focused -> Standby (translucent window, cursor stays visible, game controllable).
        // 2nd Esc while Standby -> Hidden (window & cursor closed).
        if wparam == u64::from(VK_ESCAPE.0) {
            if self.visible {
                match msg {
                    WM_KEYDOWN | WM_SYSKEYDOWN => {
                        let is_repeat = (lparam & (1 << 30)) != 0;
                        if !is_repeat && !self.escape_physically_down {
                            self.latch_escape_down();
                            if self.focused {
                                self.events.push(Event::Key {
                                    key: Key::Escape,
                                    physical_key: Some(Key::Escape),
                                    pressed: true,
                                    repeat: false,
                                    modifiers: current_modifiers(),
                                });
                                if !self.escape_closes_modal {
                                    self.set_focused(false);
                                }
                            } else {
                                self.set_visible(false);
                            }
                        }
                        return false;
                    }
                    WM_KEYUP | WM_SYSKEYUP => {
                        self.latch_escape_up();
                        if self.focused {
                            self.events.push(Event::Key {
                                key: Key::Escape,
                                physical_key: Some(Key::Escape),
                                pressed: false,
                                repeat: false,
                                modifiers: current_modifiers(),
                            });
                        }
                        return false;
                    }
                    WM_CHAR => return false,
                    _ => {}
                }
            } else if self.swallowing_escape {
                match msg {
                    WM_KEYDOWN | WM_SYSKEYDOWN => {
                        let is_repeat = (lparam & (1 << 30)) != 0;
                        if is_repeat || self.escape_physically_down {
                            return false;
                        }
                        self.clear_escape_latch();
                        return true;
                    }
                    WM_KEYUP | WM_SYSKEYUP => {
                        self.latch_escape_up();
                        return false;
                    }
                    WM_CHAR => return false,
                    _ => {}
                }
            }
        }

        let free_cam_capturing = self.is_free_cam_capturing(host_drawing_ui);
        let free_cam_freeze = free_cam_capturing && self.free_cam_freeze_player;

        if !self.visible {
            if free_cam_capturing {
                if msg == WM_INPUT {
                    match read_raw_input_packet(lparam) {
                        RawInputPacket::Mouse { delta, .. } => {
                            if ((wparam & 0xff) as u32) == RIM_INPUT
                                && let Some((dx, dy)) = delta
                            {
                                crate::game::push_free_cam_mouse_delta(dx as i32, dy as i32);
                            }
                            return !free_cam_freeze;
                        }
                        RawInputPacket::Keyboard { .. } => return !free_cam_freeze,
                        RawInputPacket::Other => {}
                    }
                } else if free_cam_freeze
                    && matches!(
                        msg,
                        WM_KEYDOWN
                            | WM_KEYUP
                            | WM_SYSKEYDOWN
                            | WM_SYSKEYUP
                            | WM_CHAR
                            | WM_LBUTTONDOWN
                            | WM_LBUTTONUP
                            | WM_RBUTTONDOWN
                            | WM_RBUTTONUP
                            | WM_MBUTTONDOWN
                            | WM_MBUTTONUP
                    )
                {
                    return false;
                }
            }
            return true;
        }

        let modifiers = current_modifiers();
        let os_cursor = self.uses_os_cursor(host_drawing_ui);
        let over_overlay = self
            .pointer_pos_px
            .is_some_and(|pos| self.is_pointer_over_overlay(pos));
        let pass_mouse = (!self.focused && !free_cam_freeze)
            || (os_cursor && !self.wants_pointer && !over_overlay && !self.swallowing_mouse_click);
        match msg {
            WM_KILLFOCUS => {
                self.pending_surrogate = None;
                self.wants_pointer = false;
                self.wants_keyboard = false;
                self.events.push(Event::WindowFocused(false));
                self.events.push(Event::PointerGone);
                true
            }
            WM_SETFOCUS => {
                self.events.push(Event::WindowFocused(true));
                true
            }
            WM_INPUT => match read_raw_input_packet(lparam) {
                RawInputPacket::Mouse {
                    delta,
                    button_flags,
                } => {
                    let os_cursor = self.uses_os_cursor(host_drawing_ui);
                    if ((wparam & 0xff) as u32) == RIM_INPUT
                        && let Some((dx, dy)) = delta
                    {
                        if free_cam_capturing {
                            crate::game::push_free_cam_mouse_delta(dx as i32, dy as i32);
                        }
                        self.raw_mouse_delta_px += Vec2::new(dx, dy);
                        if !self.freeze_pointer && !os_cursor {
                            let base_px = self.ensure_pointer_px();
                            let next_px = Pos2::new(base_px.x + dx, base_px.y + dy)
                                .clamp(Pos2::ZERO, self.viewport_px.to_pos2());
                            self.pointer_pos_px = Some(next_px);
                            self.events
                                .push(Event::PointerMoved(self.to_points(next_px)));
                        }
                    }
                    let pos_px = self.ensure_pointer_px();
                    let over_overlay = self.is_pointer_over_overlay(pos_px);
                    // Any raw mouse button-down (L/R/M/X1/X2)
                    if (button_flags & 0x0155) != 0
                        && (over_overlay
                            || (self.focused && (self.freeze_pointer || !os_cursor))
                            || free_cam_freeze)
                    {
                        self.latch_mouse_click_down();
                        return false;
                    }
                    // Any raw mouse button-up (L/R/M/X1/X2)
                    if (button_flags & 0x02AA) != 0 {
                        if self.swallowing_mouse_click {
                            self.latch_mouse_click_up();
                            return false;
                        }
                        if (self.focused && (over_overlay || self.freeze_pointer || !os_cursor))
                            || free_cam_freeze
                        {
                            return false;
                        }
                    }
                    // Raw mouse wheel
                    if (button_flags & 0x0C00) != 0 && self.focused && (over_overlay || !os_cursor)
                    {
                        return false;
                    }
                    (!self.focused && !free_cam_freeze)
                        || (os_cursor
                            && !over_overlay
                            && !self.freeze_pointer
                            && !self.swallowing_mouse_click)
                }
                RawInputPacket::Keyboard { .. } | RawInputPacket::Other => {
                    !(self.focused && self.wants_keyboard) && !free_cam_freeze
                }
            },
            WM_MOUSEMOVE => {
                if !self.freeze_pointer && os_cursor {
                    let pos_px = self.client_pos_px(hwnd, lparam);
                    self.pointer_pos_px = Some(pos_px);
                    self.events
                        .push(Event::PointerMoved(self.to_points(pos_px)));
                }
                pass_mouse
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => self.handle_mouse_button(
                hwnd,
                PointerButton::Primary,
                true,
                modifiers,
                lparam,
                os_cursor,
            ),
            WM_LBUTTONUP => self.handle_mouse_button(
                hwnd,
                PointerButton::Primary,
                false,
                modifiers,
                lparam,
                os_cursor,
            ),
            WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => self.handle_mouse_button(
                hwnd,
                PointerButton::Secondary,
                true,
                modifiers,
                lparam,
                os_cursor,
            ),
            WM_RBUTTONUP => self.handle_mouse_button(
                hwnd,
                PointerButton::Secondary,
                false,
                modifiers,
                lparam,
                os_cursor,
            ),
            WM_MBUTTONDOWN | WM_MBUTTONDBLCLK => self.handle_mouse_button(
                hwnd,
                PointerButton::Middle,
                true,
                modifiers,
                lparam,
                os_cursor,
            ),
            WM_MBUTTONUP => self.handle_mouse_button(
                hwnd,
                PointerButton::Middle,
                false,
                modifiers,
                lparam,
                os_cursor,
            ),
            WM_MOUSEWHEEL => {
                if self.focused {
                    let delta =
                        ((wparam >> 16) as i16) as f32 / WHEEL_DELTA * WHEEL_POINTS_PER_NOTCH;
                    self.events.push(Event::MouseWheel {
                        unit: MouseWheelUnit::Point,
                        delta: Vec2::new(0.0, delta),
                        phase: TouchPhase::Move,
                        source: egui::MouseWheelSource::Wheel,
                        modifiers,
                    });
                }
                pass_mouse
            }
            WM_MOUSEHWHEEL => {
                if self.focused {
                    let delta =
                        ((wparam >> 16) as i16) as f32 / WHEEL_DELTA * WHEEL_POINTS_PER_NOTCH;
                    self.events.push(Event::MouseWheel {
                        unit: MouseWheelUnit::Point,
                        delta: Vec2::new(-delta, 0.0),
                        phase: TouchPhase::Move,
                        source: egui::MouseWheelSource::Wheel,
                        modifiers,
                    });
                }
                pass_mouse
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                if !self.focused {
                    return !free_cam_freeze;
                }
                if let Some(key) = map_virtual_key(wparam) {
                    if modifiers.ctrl && key == Key::C {
                        self.events.push(Event::Copy);
                    } else if modifiers.ctrl && key == Key::X {
                        self.events.push(Event::Cut);
                    } else if modifiers.ctrl
                        && key == Key::V
                        && let Some(text) = crate::ui::clipboard::read_text(hwnd)
                    {
                        self.events.push(Event::Paste(text));
                    }
                    self.events.push(Event::Key {
                        key,
                        physical_key: Some(key),
                        pressed: true,
                        repeat: (lparam & (1 << 30)) != 0,
                        modifiers,
                    });
                }
                !self.wants_keyboard
            }
            WM_KEYUP | WM_SYSKEYUP => {
                if !self.focused {
                    return !free_cam_freeze;
                }
                if let Some(key) = map_virtual_key(wparam) {
                    self.events.push(Event::Key {
                        key,
                        physical_key: Some(key),
                        pressed: false,
                        repeat: false,
                        modifiers,
                    });
                }
                !self.wants_keyboard
            }
            WM_CHAR => {
                if !self.focused {
                    return !free_cam_freeze;
                }
                if let Some(ch) = decode_utf16_char(&mut self.pending_surrogate, wparam as u16)
                    && !ch.is_control()
                {
                    self.events.push(Event::Text(ch.to_string()));
                }
                !self.wants_keyboard
            }
            _ => true,
        }
    }

    fn ensure_pointer_px(&mut self) -> Pos2 {
        *self.pointer_pos_px.get_or_insert_with(|| {
            self.last_client_cursor_px
                .unwrap_or_else(|| Pos2::new(self.viewport_px.x * 0.5, self.viewport_px.y * 0.5))
        })
    }

    fn to_points(&self, pos_px: Pos2) -> Pos2 {
        Pos2::new(
            pos_px.x / self.pixels_per_point,
            pos_px.y / self.pixels_per_point,
        )
    }

    fn handle_mouse_button(
        &mut self,
        hwnd: HWND,
        button: PointerButton,
        pressed: bool,
        modifiers: Modifiers,
        lparam: i64,
        os_cursor: bool,
    ) -> bool {
        let pos_px = if os_cursor {
            let pos_px = self.client_pos_px(hwnd, lparam);
            self.pointer_pos_px = Some(pos_px);
            pos_px
        } else {
            self.ensure_pointer_px()
        };
        let over_overlay = self.is_pointer_over_overlay(pos_px);

        if pressed {
            if self.focused {
                if over_overlay || self.freeze_pointer {
                    self.latch_mouse_click_down();
                    self.events.push(Event::PointerButton {
                        pos: self.to_points(pos_px),
                        button,
                        pressed: true,
                        modifiers,
                    });
                    false
                } else {
                    // Clicked outside the Trainer window while Focused -> enter Standby!
                    self.set_focused(false);
                    if os_cursor {
                        // In game menus, let the click pass through directly to the menu item.
                        true
                    } else {
                        // In 3D gameplay, only exit focus into Standby without firing a weapon.
                        self.latch_mouse_click_down();
                        false
                    }
                }
            } else if over_overlay {
                // Clicked inside the Trainer window (or 3D gizmo) while in Standby -> restore Focused!
                self.latch_mouse_click_down();
                self.set_focused(true);
                self.events.push(Event::PointerButton {
                    pos: self.to_points(pos_px),
                    button,
                    pressed: true,
                    modifiers,
                });
                false
            } else {
                // Clicked in the game area while in Standby -> control the game!
                true
            }
        } else {
            if self.swallowing_mouse_click {
                self.latch_mouse_click_up();
                if self.focused {
                    self.events.push(Event::PointerButton {
                        pos: self.to_points(pos_px),
                        button,
                        pressed: false,
                        modifiers,
                    });
                }
                return false;
            }
            if self.focused {
                self.events.push(Event::PointerButton {
                    pos: self.to_points(pos_px),
                    button,
                    pressed: false,
                    modifiers,
                });
                false
            } else {
                true
            }
        }
    }

    fn client_pos_px(&self, hwnd: HWND, lparam: i64) -> Pos2 {
        let x = ((lparam & 0xFFFF) as u16 as i16) as f32;
        let y = (((lparam >> 16) & 0xFFFF) as u16 as i16) as f32;
        if !hwnd.is_invalid() {
            let mut rect = RECT::default();
            // SAFETY: `rect` is a valid stack pointer and `GetClientRect` only reads `hwnd`.
            if unsafe { GetClientRect(hwnd, &mut rect) }.is_ok() {
                let cw = (rect.right - rect.left) as f32;
                let ch = (rect.bottom - rect.top) as f32;
                if cw > 1.0 && ch > 1.0 {
                    return Pos2::new(x * (self.viewport_px.x / cw), y * (self.viewport_px.y / ch));
                }
            }
        }
        Pos2::new(x, y)
    }
}

enum RawInputPacket {
    Mouse {
        delta: Option<(f32, f32)>,
        button_flags: u16,
    },
    Keyboard {
        vkey: u16,
        is_break: bool,
    },
    Other,
}

fn read_raw_input_packet(lparam: i64) -> RawInputPacket {
    let handle = HRAWINPUT(lparam as usize as *mut _);
    let mut raw = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    // SAFETY: `raw` is a stack-allocated `RAWINPUT` struct sized by `size_of::<RAWINPUT>()`.
    let read = unsafe {
        GetRawInputData(
            handle,
            RID_INPUT,
            Some((&raw mut raw).cast()),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if read == u32::MAX {
        return RawInputPacket::Other;
    }
    if raw.header.dwType == RIM_TYPEMOUSE.0 {
        // SAFETY: `dwType == RIM_TYPEMOUSE` guarantees `raw.data.mouse` is active.
        let mouse = unsafe { raw.data.mouse };
        let button_flags = unsafe { mouse.Anonymous.Anonymous.usButtonFlags };
        let delta = if (mouse.usFlags.0 & MOUSE_MOVE_ABSOLUTE.0) != 0
            || (mouse.lLastX == 0 && mouse.lLastY == 0)
        {
            None
        } else {
            Some((mouse.lLastX as f32, mouse.lLastY as f32))
        };
        return RawInputPacket::Mouse {
            delta,
            button_flags,
        };
    }
    if raw.header.dwType == RIM_TYPEKEYBOARD.0 {
        // SAFETY: `dwType == RIM_TYPEKEYBOARD` guarantees `raw.data.keyboard` is active.
        let kb = unsafe { raw.data.keyboard };
        let is_break = (u32::from(kb.Flags) & RI_KEY_BREAK) != 0
            || matches!(kb.Message, WM_KEYUP | WM_SYSKEYUP);
        return RawInputPacket::Keyboard {
            vkey: kb.VKey,
            is_break,
        };
    }
    RawInputPacket::Other
}

fn key_down(vk: u16) -> bool {
    // SAFETY: `GetKeyState` reads thread message key state and requires no pointer arguments.
    unsafe { (GetKeyState(i32::from(vk)) as u16 & 0x8000) != 0 }
}

fn current_modifiers() -> Modifiers {
    let ctrl = key_down(VK_CONTROL.0);
    let alt = key_down(VK_MENU.0);
    let shift = key_down(VK_SHIFT.0);
    Modifiers {
        alt,
        ctrl,
        shift,
        mac_cmd: false,
        command: ctrl,
    }
}

fn decode_utf16_char(pending_surrogate: &mut Option<u16>, code_unit: u16) -> Option<char> {
    if (0xD800..=0xDBFF).contains(&code_unit) {
        *pending_surrogate = Some(code_unit);
        return None;
    }
    if (0xDC00..=0xDFFF).contains(&code_unit) {
        let high = pending_surrogate.take()?;
        let combined =
            0x10000 + ((u32::from(high) - 0xD800) << 10) + (u32::from(code_unit) - 0xDC00);
        return char::from_u32(combined);
    }
    *pending_surrogate = None;
    char::from_u32(u32::from(code_unit))
}

fn map_virtual_key(wparam: u64) -> Option<Key> {
    let vk = u16::try_from(wparam).ok()?;
    Some(match vk {
        x if x == VK_DOWN.0 => Key::ArrowDown,
        x if x == VK_LEFT.0 => Key::ArrowLeft,
        x if x == VK_RIGHT.0 => Key::ArrowRight,
        x if x == VK_UP.0 => Key::ArrowUp,
        x if x == VK_ESCAPE.0 => Key::Escape,
        x if x == VK_TAB.0 => Key::Tab,
        x if x == VK_BACK.0 => Key::Backspace,
        x if x == VK_RETURN.0 => Key::Enter,
        x if x == VK_SPACE.0 => Key::Space,
        x if x == VK_INSERT.0 => Key::Insert,
        x if x == VK_DELETE.0 => Key::Delete,
        x if x == VK_HOME.0 => Key::Home,
        x if x == VK_END.0 => Key::End,
        x if x == VK_PRIOR.0 => Key::PageUp,
        x if x == VK_NEXT.0 => Key::PageDown,
        x if x == VK_OEM_PLUS.0 || x == VK_ADD.0 => Key::Plus,
        x if x == VK_OEM_MINUS.0 || x == VK_SUBTRACT.0 => Key::Minus,
        x if x == VK_OEM_PERIOD.0 => Key::Period,
        0x30 => Key::Num0,
        0x31 => Key::Num1,
        0x32 => Key::Num2,
        0x33 => Key::Num3,
        0x34 => Key::Num4,
        0x35 => Key::Num5,
        0x36 => Key::Num6,
        0x37 => Key::Num7,
        0x38 => Key::Num8,
        0x39 => Key::Num9,
        0x41 => Key::A,
        0x42 => Key::B,
        0x43 => Key::C,
        0x44 => Key::D,
        0x45 => Key::E,
        0x46 => Key::F,
        0x47 => Key::G,
        0x48 => Key::H,
        0x49 => Key::I,
        0x4A => Key::J,
        0x4B => Key::K,
        0x4C => Key::L,
        0x4D => Key::M,
        0x4E => Key::N,
        0x4F => Key::O,
        0x50 => Key::P,
        0x51 => Key::Q,
        0x52 => Key::R,
        0x53 => Key::S,
        0x54 => Key::T,
        0x55 => Key::U,
        0x56 => Key::V,
        0x57 => Key::W,
        0x58 => Key::X,
        0x59 => Key::Y,
        0x5A => Key::Z,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::{HotkeyCaptureResult, HotkeySlot, InputBridge, decode_utf16_char};
    use crate::config::DEFAULT_TOGGLE_KEY;
    use egui::{Event, Pos2};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_F4, VK_F5, VK_F6};
    use windows::Win32::UI::WindowsAndMessaging::{
        WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    };

    #[test]
    fn hud_plot_captures_clicks_and_wheel_only_when_visible_and_focused() {
        let mut bridge = InputBridge::default();
        bridge.set_game_cursor_active(true);
        let rect = egui::Rect::from_min_max(Pos2::new(100.0, 100.0), Pos2::new(300.0, 150.0));
        let inside = (120i64 << 16) | 120;
        bridge.set_visible(true);
        bridge.set_overlay_bounds(Some(rect), false);
        bridge.set_extra_overlay_rects(vec![rect]);
        bridge.set_focused(false);
        assert!(!bridge.handle_message(HWND::default(), WM_LBUTTONDOWN, 0, inside, true));
        assert!(bridge.is_focused());
        let outside = (400i64 << 16) | 400;
        assert!(!bridge.handle_message(HWND::default(), WM_MOUSEMOVE, 0, outside, true));
        assert!(!bridge.handle_message(HWND::default(), WM_MOUSEMOVE, 0, outside, true));
        assert!(!bridge.handle_message(HWND::default(), WM_LBUTTONUP, 0, outside, true));
        bridge.handle_message(HWND::default(), WM_MOUSEMOVE, 0, inside, true);
        assert!(!bridge.handle_message(HWND::default(), WM_MOUSEWHEEL, 120 << 16, inside, true));
        bridge.set_visible(false);
        assert!(bridge.handle_message(HWND::default(), WM_LBUTTONDOWN, 0, inside, true));
        assert!(bridge.handle_message(HWND::default(), WM_MOUSEWHEEL, 120 << 16, inside, true));
    }

    #[test]
    fn toggle_key_focuses_and_closes_without_repeating_and_supports_rebinding() {
        let mut bridge = InputBridge::default();
        assert!(!bridge.is_visible());
        assert!(!bridge.is_focused());

        // Closed -> default F3 opens & focuses.
        assert!(!bridge.handle_message(
            HWND::default(),
            WM_KEYDOWN,
            u64::from(DEFAULT_TOGGLE_KEY),
            0,
            false
        ));
        assert!(bridge.is_visible());
        assert!(bridge.is_focused());

        // Auto-repeat keydown has bit 30 set and must not toggle back.
        assert!(!bridge.handle_message(
            HWND::default(),
            WM_KEYDOWN,
            u64::from(DEFAULT_TOGGLE_KEY),
            1 << 30,
            false,
        ));
        assert!(bridge.is_visible());
        assert!(bridge.is_focused());

        // Rebind to F4 via capture mode.
        bridge.start_hotkey_capture(HotkeySlot::OverlayToggle);
        assert_eq!(bridge.capturing_hotkey(), Some(HotkeySlot::OverlayToggle));
        assert!(!bridge.handle_message(HWND::default(), WM_KEYDOWN, u64::from(VK_F4.0), 0, false));
        assert_eq!(bridge.capturing_hotkey(), None);
        assert_eq!(
            bridge.take_captured_hotkey(),
            Some(HotkeyCaptureResult::Bound {
                slot: HotkeySlot::OverlayToggle,
                vk: VK_F4.0,
            })
        );

        // Attempting to bind FreeCamToggle to F4 (already bound to OverlayToggle) must report a conflict.
        bridge.start_hotkey_capture(HotkeySlot::FreeCamToggle);
        assert!(!bridge.handle_message(HWND::default(), WM_KEYDOWN, u64::from(VK_F4.0), 0, false));
        assert_eq!(
            bridge.take_captured_hotkey(),
            Some(HotkeyCaptureResult::Conflict {
                slot: HotkeySlot::FreeCamToggle,
                existing: HotkeySlot::OverlayToggle,
                vk: VK_F4.0,
            })
        );

        // Bind FreeCam toggle (F5) and lock (F6) and verify they fire even when hidden.
        bridge.start_hotkey_capture(HotkeySlot::FreeCamToggle);
        assert!(!bridge.handle_message(HWND::default(), WM_KEYDOWN, u64::from(VK_F5.0), 0, false));
        assert_eq!(
            bridge.take_captured_hotkey(),
            Some(HotkeyCaptureResult::Bound {
                slot: HotkeySlot::FreeCamToggle,
                vk: VK_F5.0,
            })
        );
        bridge.set_free_cam_hotkeys(VK_F5.0, VK_F6.0);
        bridge.set_visible(false);
        assert!(!bridge.handle_message(HWND::default(), WM_KEYDOWN, u64::from(VK_F5.0), 0, false));
        assert!(!bridge.handle_message(HWND::default(), WM_KEYDOWN, u64::from(VK_F6.0), 0, false));
        assert_eq!(bridge.take_free_cam_hotkey_toggles(), (true, true));
        assert_eq!(bridge.take_free_cam_hotkey_toggles(), (false, false));
        bridge.set_visible(true);

        // Unfocused -> new toggle key (F4) refocuses without closing.
        bridge.set_focused(false);
        assert!(bridge.is_visible());
        assert!(!bridge.is_focused());
        assert!(!bridge.handle_message(HWND::default(), WM_KEYDOWN, u64::from(VK_F4.0), 0, false));
        assert!(bridge.is_visible());
        assert!(bridge.is_focused());

        // Focused -> F4 closes.
        assert!(!bridge.handle_message(HWND::default(), WM_KEYDOWN, u64::from(VK_F4.0), 0, false));
        assert!(!bridge.is_visible());
        assert!(!bridge.is_focused());
    }

    #[test]
    fn mouse_and_escape_follow_window_focus() {
        let mut bridge = InputBridge::default();
        bridge.set_game_cursor_active(false);
        assert!(bridge.handle_message(HWND::default(), WM_LBUTTONDOWN, 0, 0, true));
        assert!(bridge.handle_message(HWND::default(), WM_MOUSEMOVE, 0, 0, true));
        assert!(bridge.handle_message(
            HWND::default(),
            WM_KEYDOWN,
            u64::from(VK_ESCAPE.0),
            0,
            true
        ));

        let win_rect = egui::Rect::from_min_max(Pos2::new(700.0, 100.0), Pos2::new(1200.0, 600.0));
        bridge.set_visible(true);
        bridge.set_overlay_bounds(Some(win_rect), false);
        assert!(bridge.is_visible());
        assert!(bridge.is_focused());

        // 1st Esc while Focused -> transitions to Standby (visible && !focused) and swallows Esc.
        assert!(!bridge.handle_message(
            HWND::default(),
            WM_KEYDOWN,
            u64::from(VK_ESCAPE.0),
            0,
            false
        ));
        assert!(bridge.is_visible());
        assert!(!bridge.is_focused());
        // Auto-repeat while holding 1st Esc must not close the window.
        assert!(!bridge.handle_message(
            HWND::default(),
            WM_KEYDOWN,
            u64::from(VK_ESCAPE.0),
            1 << 30,
            false
        ));
        assert!(bridge.is_visible());
        assert!(!bridge.handle_message(
            HWND::default(),
            WM_KEYUP,
            u64::from(VK_ESCAPE.0),
            0,
            false
        ));

        // In Standby, clicking outside the window passes through to the game.
        let outside_lparam = (200i64 << 16) | 200i64;
        assert!(bridge.handle_message(HWND::default(), WM_LBUTTONDOWN, 0, outside_lparam, true));
        assert!(!bridge.is_focused());

        // In Standby, clicking inside the window intercepts the click and restores Focused!
        let inside_lparam = (250i64 << 16) | 850i64;
        assert!(!bridge.handle_message(HWND::default(), WM_LBUTTONDOWN, 0, inside_lparam, true));
        assert!(bridge.is_focused());
        assert!(!bridge.handle_message(HWND::default(), WM_LBUTTONUP, 0, inside_lparam, true));

        // In 3D gameplay (os_cursor = false), clicking outside while Focused enters Standby
        // and swallows that first click (and its button-up) so the player does not fire a shot.
        bridge.handle_message(HWND::default(), WM_MOUSEMOVE, 0, outside_lparam, true);
        assert!(!bridge.handle_message(HWND::default(), WM_LBUTTONDOWN, 0, outside_lparam, false));
        assert!(bridge.is_visible());
        assert!(!bridge.is_focused());
        assert!(!bridge.handle_message(HWND::default(), WM_LBUTTONUP, 0, outside_lparam, false));
        // Subsequent clicks in Standby pass through to the game normally.
        assert!(bridge.handle_message(HWND::default(), WM_LBUTTONDOWN, 0, outside_lparam, false));

        // 2nd Esc while in Standby -> closes the window to Hidden (!visible) and swallows Esc.
        assert!(!bridge.handle_message(
            HWND::default(),
            WM_KEYDOWN,
            u64::from(VK_ESCAPE.0),
            0,
            false
        ));
        assert!(!bridge.is_visible());
        assert!(!bridge.is_focused());
        assert!(!bridge.handle_message(
            HWND::default(),
            WM_KEYUP,
            u64::from(VK_ESCAPE.0),
            0,
            false
        ));

        // Once Hidden and the 2nd Esc is released, a 3rd Esc passes straight through to the game.
        assert!(bridge.handle_message(
            HWND::default(),
            WM_KEYDOWN,
            u64::from(VK_ESCAPE.0),
            0,
            false
        ));
    }

    #[test]
    fn pointer_tracks_physical_pixels_across_scale_changes() {
        let mut bridge = InputBridge::default();
        bridge.set_visible(true);
        let lparam = (300i64 << 16) | 150i64;
        bridge.handle_message(HWND::default(), WM_MOUSEMOVE, 0, lparam, true);
        let raw = bridge.take_raw_input(1920, 1080, 1.0, 1.5);
        assert_eq!(bridge.pointer_pos(), Some(Pos2::new(100.0, 200.0)));
        assert!(
            raw.events
                .contains(&Event::PointerMoved(Pos2::new(100.0, 200.0)))
        );
    }

    #[test]
    fn utf16_decoder_combines_surrogate_pairs() {
        let mut pending = None;
        assert_eq!(decode_utf16_char(&mut pending, 0xD83D), None);
        assert_eq!(decode_utf16_char(&mut pending, 0xDE00), Some('😀'));
        assert_eq!(decode_utf16_char(&mut pending, b'A' as u16), Some('A'));
    }
}
