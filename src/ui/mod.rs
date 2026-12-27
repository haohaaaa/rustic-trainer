use std::path::PathBuf;
use std::sync::OnceLock;

use egui::{
    Button, Color32, Context, CornerRadius, FontFamily, FontId, Frame, Margin, Pos2, Rect,
    RichText, ScrollArea, Sense, Slider, Stroke, StrokeKind, TextEdit, TextFormat, TextStyle, Ui,
    Vec2, WidgetText, Window, text::LayoutJob,
};

use crate::abi::Api;
mod body_shape;

use crate::config::{
    CheatSettings, DEFAULT_SPEED, DisplaySettings, FontPreset, MAX_FONT_SIZE, MAX_IDLE_OPACITY,
    MAX_SPEED, MIN_FONT_SIZE, MIN_IDLE_OPACITY, MIN_SPEED, MotionFavorite, SceneEntry,
    TrainerConfig, UNBOUND_HOTKEY, UiTheme, WaypointEntry, WaypointStore, load_config,
    load_waypoints, save_config, save_waypoints, vk_label,
};
use crate::dx12::Dx12Renderer;
use crate::game::{
    ActionRequests, AimRaycast, MeshPartsView, Meter, MotionCatalogView, PlayerOutfitView,
};
use crate::input::{HotkeyCaptureResult, HotkeySlot, InputBridge};
use crate::items::ItemCategory;
use crate::{Phase, Snapshot};

const PLUGIN_VERSION: &str = env!("CARGO_PKG_VERSION");
const BUILD_DATE: &str = env!("RUSTIC_TRAINER_BUILD_DATE");

static LOADED_AT: OnceLock<(Option<i64>, String)> = OnceLock::new();

fn format_local_time_now() -> String {
    let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
    )
}

fn loaded_at() -> &'static (Option<i64>, String) {
    LOADED_AT.get_or_init(|| (current_unix_secs(), format_local_time_now()))
}

pub(crate) mod clipboard;
mod fonts;
mod hotkey_feedback;
mod i18n;
mod inventory_misc;
mod masonry;
mod overlay_3d;
mod pack_manager;
mod pack_path_picker;
mod pack_previews;
mod player_weapon;
mod sound_player;
mod stats;
mod theme;
mod world;

use fonts::{FontLoadStatus, apply_font_preset};
use hotkey_feedback::HotkeyFeedback;
use windows::Win32::System::Com::{COINIT, CoInitializeEx, CoUninitialize};

use inventory_misc::{
    draw_currency_card, draw_item_adder_card, draw_items_card, draw_minigame_helpers_card,
    draw_misc_card, draw_settings_tab,
};
use overlay_3d::{
    AXIS_X_COLOR, AXIS_Y_COLOR, AXIS_Z_COLOR, AimTargetKind, GizmoDragState,
    draw_aim_preview_laser, draw_enemy_esp, draw_item_esp, draw_light_debug_overlay,
    draw_player_axes, draw_terrain_support_overlay, draw_virtual_cursor, draw_waypoint_beacon,
    hit_test_player_axes, screen_to_world_ray,
};
use player_weapon::{
    draw_god_and_move_speed_card, draw_partner_controls_card, draw_scenes_card, draw_teleport_card,
    draw_visibility_stealth_card, draw_waypoints_card, draw_weapon_feel_card,
};
use stats::{TelemetryHistory, draw_mini_hud, draw_stats_tab};
use theme::{Palette, TrainerSlider};
use world::{
    draw_camera_card, draw_enemies_card, draw_free_cam_card, draw_game_speed_card,
    draw_lighting_card,
    draw_mercenaries_card, draw_progression_card, draw_utilities_card,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CategoryTab {
    #[default]
    All,
    Player,
    Weapon,
    Inventory,
    World,
    Stats,
    Misc,
    Packs,
    Settings,
    Debug,
}

impl CategoryTab {
    const ALL_TABS: [(Self, &str); 10] = [
        (Self::All, "All"),
        (Self::Player, "Player"),
        (Self::Weapon, "Weapon"),
        (Self::Inventory, "Inventory"),
        (Self::World, "World"),
        (Self::Stats, "Stats"),
        (Self::Misc, "Misc"),
        (Self::Packs, "Packs"),
        (Self::Settings, "Settings"),
        (Self::Debug, "Debug"),
    ];

    fn accent(self, palette: Palette) -> Color32 {
        match self {
            Self::Player => palette.green,
            Self::Weapon => palette.orange,
            Self::Inventory => palette.amber,
            Self::World => palette.cyan,
            _ => palette.blue,
        }
    }

    fn card(self, ui: &mut Ui, heading: &str, add_contents: impl FnOnce(&mut Ui)) {
        draw_card(ui, self, heading, None, add_contents);
    }
}

#[derive(Default)]
pub(crate) struct RenderOutcome {
    pub updated_cheats: Option<CheatSettings>,
    pub actions: ActionRequests,
    pub wants_keyboard: bool,
    pub block_escape: bool,
    pub block_mouse_buttons: bool,
    pub waypoint_beacon_active: bool,
    pub aim_preview_ray: Option<([f32; 3], [f32; 3])>,
    pub analytics_active: bool,
}

pub(super) fn selected_waypoint_pos(
    waypoints: &[WaypointEntry],
    selected_id: Option<u32>,
) -> Option<[f32; 3]> {
    selected_id
        .and_then(|id| waypoints.iter().find(|w| w.id == id))
        .or_else(|| waypoints.first())
        .map(|w| w.pos)
}

fn apply_aim_target(
    pos: [f32; 3],
    target_kind: AimTargetKind,
    snapshot: Snapshot,
    actions: &mut ActionRequests,
    waypoints: &mut Vec<WaypointEntry>,
    selected_waypoint_id: &mut Option<u32>,
    next_waypoint_id: &mut u32,
) {
    match target_kind {
        AimTargetKind::Player => {
            actions.teleport_to = Some([pos[0], pos[1] + 0.15, pos[2]]);
        }
        AimTargetKind::Partner => {
            actions.teleport_partner_to = Some([pos[0], pos[1] + 0.15, pos[2]]);
        }
        AimTargetKind::AddWaypoint => {
            let id = *next_waypoint_id;
            *next_waypoint_id = id.saturating_add(1);
            waypoints.push(WaypointEntry {
                id,
                name: format!("WP {id}"),
                pos: [pos[0], pos[1] + 0.05, pos[2]],
                yaw: snapshot.player_yaw,
            });
            *selected_waypoint_id = Some(id);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GizmoTarget {
    Player,
    Partner,
}

pub struct Overlay {
    ctx: Context,
    inspector: crate::debug::inspection::Inspector,
    renderer: Option<Dx12Renderer>,
    input: InputBridge,
    data_dir: Option<PathBuf>,
    query: String,
    active_tab: CategoryTab,
    display: DisplaySettings,
    applied_font_size: f32,
    applied_font_preset: FontPreset,
    applied_custom_font_path: String,
    font_status: FontLoadStatus,
    ptas_input: i32,
    spinels_input: i32,
    clock_minutes_input: i32,
    save_count_input: i32,
    kill_count_input: i32,
    ap_input: f32,
    ip_input: f32,
    quick_save_slot_input: i32,
    teleport_input: [f32; 3],
    player_yaw_deg_input: f32,
    partner_teleport_input: [f32; 3],
    partner_yaw_deg_input: f32,
    motion_frame_input: f32,
    live_drag_pos: bool,
    partner_live_drag_pos: bool,
    waypoints: Vec<WaypointEntry>,
    selected_waypoint_id: Option<u32>,
    next_waypoint_id: u32,
    scenes: Vec<SceneEntry>,
    next_scene_id: u32,
    show_waypoint_ring: bool,
    show_all_waypoint_rings: bool,
    aim_laser_preview: bool,
    aim_pick_on_screen: bool,
    aim_allow_sky: bool,
    mesh_parts_popped_out: bool,
    motion_player_popped_out: bool,
    sound_player_popped_out: bool,
    motion_favorites: Vec<MotionFavorite>,
    aim_target: AimTargetKind,
    show_player_axes: bool,
    show_partner_axes: bool,
    gizmo_drag: Option<(GizmoTarget, GizmoDragState)>,
    item_category: ItemCategory,
    item_search: String,
    item_qty_input: i32,
    custom_item_id_input: i32,
    config_feedback: Option<&'static str>,
    hotkey_warning: Option<(HotkeySlot, String)>,
    hotkey_feedback: HotkeyFeedback,
    telemetry: TelemetryHistory,
    pack_previews: pack_previews::PackPreviews,
    pack_path_picker: pack_path_picker::PackPathPicker,
    logged_unsupported_renderer: bool,
    logged_renderer_error: bool,
}

impl Overlay {
    pub(crate) fn new(data_dir: Option<PathBuf>, initial_config: TrainerConfig) -> Self {
        let ctx = Context::default();
        let display = initial_config.display.sanitized();
        theme::configure(&ctx, display.theme);
        let font_status = apply_font_preset(
            &ctx,
            display.font_preset,
            &display.custom_font_path,
            data_dir.as_deref(),
        );
        apply_font_size(&ctx, display.font_size);
        let mut input = InputBridge::default();
        input.set_toggle_key(display.toggle_key);
        input.set_free_cam_hotkeys(display.free_cam_toggle_key, display.free_cam_lock_key);
        input.set_player_hotkeys(
            display.hide_player_key,
            display.stealth_key,
            display.freeze_partner_key,
        );
        input.set_pose_hotkeys(display.freeze_player_anim_key, display.freeze_all_chars_key);
        input.set_mobility_hotkeys(display.noclip_key, display.blink_key);
        input.set_utility_hotkeys(
            display.restore_health_key,
            display.freeze_enemies_key,
            display.quick_save_key,
        );

        let applied_font_size = display.font_size;
        let applied_font_preset = display.font_preset;
        let applied_custom_font_path = display.custom_font_path.clone();
        let wp_store = load_waypoints(data_dir.as_deref());
        let selected_waypoint_id = wp_store.waypoints.first().map(|w| w.id);

        Self {
            ctx,
            inspector: crate::debug::inspection::Inspector::default(),
            renderer: None,
            input,
            data_dir,
            query: String::new(),
            active_tab: CategoryTab::All,
            pack_previews: pack_previews::PackPreviews::default(),
            pack_path_picker: pack_path_picker::PackPathPicker::default(),
            display,
            applied_font_size,
            applied_font_preset,
            applied_custom_font_path,
            font_status,
            ptas_input: 100_000,
            spinels_input: 100,
            clock_minutes_input: 0,
            save_count_input: 0,
            kill_count_input: 0,
            ap_input: 0.0,
            ip_input: 0.0,
            quick_save_slot_input: 0,
            teleport_input: [0.0, 0.0, 0.0],
            player_yaw_deg_input: 0.0,
            partner_teleport_input: [0.0, 0.0, 0.0],
            partner_yaw_deg_input: 0.0,
            motion_frame_input: 0.0,
            live_drag_pos: false,
            partner_live_drag_pos: false,
            waypoints: wp_store.waypoints,
            selected_waypoint_id,
            next_waypoint_id: wp_store.next_waypoint_id,
            scenes: wp_store.scenes,
            next_scene_id: wp_store.next_scene_id,
            show_waypoint_ring: true,
            show_all_waypoint_rings: true,
            aim_laser_preview: false,
            aim_pick_on_screen: false,
            aim_allow_sky: false,
            mesh_parts_popped_out: false,
            motion_player_popped_out: false,
            sound_player_popped_out: false,
            motion_favorites: initial_config.motion_favorites,
            aim_target: AimTargetKind::Player,
            show_player_axes: false,
            show_partner_axes: false,
            gizmo_drag: None,
            item_category: ItemCategory::All,
            item_search: String::new(),
            item_qty_input: 1,
            custom_item_id_input: 114_400_000,
            config_feedback: None,
            hotkey_warning: None,
            hotkey_feedback: HotkeyFeedback::default(),
            telemetry: TelemetryHistory::default(),
            logged_unsupported_renderer: false,
            logged_renderer_error: false,
        }
    }

    pub fn handle_message(
        &mut self,
        hwnd: usize,
        msg: u32,
        wparam: u64,
        lparam: i64,
        host_drawing_ui: bool,
    ) -> bool {
        let target = self.renderer.as_ref().map_or(
            windows::Win32::Foundation::HWND(hwnd as *mut _),
            Dx12Renderer::hwnd,
        );
        let was_visible = self.input.is_visible();
        let pass = self
            .input
            .handle_message(target, msg, wparam, lparam, host_drawing_ui);
        if was_visible && !self.input.is_visible() {
            self.hide_inspection();
        }
        pass
    }

    pub fn capture_flags(&mut self, host_drawing_ui: bool) -> (bool, bool, bool) {
        let flags = self.input.capture_flags(host_drawing_ui);
        if self.pack_path_picker.is_open() {
            (true, true, true)
        } else {
            flags
        }
    }

    pub fn on_device_reset(&mut self) {
        self.reset_renderer();
    }

    pub(crate) fn ready_to_unload(&self) -> bool {
        self.pack_previews.ready_to_unload()
            && self.pack_path_picker.ready_to_unload()
            && self.renderer.as_ref().is_none_or(Dx12Renderer::is_idle)
    }

    fn hide_inspection(&mut self) {
        self.inspector.invalidate();
        crate::debug::hide_inspection();
    }

    fn close_window(&mut self) {
        self.input.set_visible(false);
        self.pack_previews.close_viewer();
        self.hide_inspection();
        self.input.cancel_hotkey_capture();
        self.gizmo_drag = None;
        self.aim_pick_on_screen = false;
    }

    fn reset_renderer(&mut self) {
        self.hide_inspection();
        self.pack_previews.close();
        self.input.set_escape_closes_modal(false);
        self.renderer = None;
        // Recreate egui::Context so the fresh Dx12Renderer receives full font/texture uploads
        // in textures_delta.set on the next frame (prevents blank/missing window after HDR or resize).
        let ctx = Context::default();
        theme::configure(&ctx, self.display.theme);
        self.font_status = apply_font_preset(
            &ctx,
            self.display.font_preset,
            &self.display.custom_font_path,
            self.data_dir.as_deref(),
        );
        apply_font_size(&ctx, self.display.font_size);
        self.applied_font_size = self.display.font_size;
        self.applied_font_preset = self.display.font_preset;
        self.applied_custom_font_path = self.display.custom_font_path.clone();
        self.ctx = ctx;
        self.logged_renderer_error = false;
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render(
        &mut self,
        api: Api,
        game_hdr_enabled: bool,
        snapshot: Snapshot,
        body_shape_bones: &crate::game::body_shape::BoneCatalogs,
        mesh_parts: &MeshPartsView,
        partner_mesh_parts: &MeshPartsView,
        player_outfit: Option<&PlayerOutfitView>,
        partner_outfit: Option<&PlayerOutfitView>,
        partner_motion_bank: Option<crate::game::PartnerMotionBankView>,
        player_control: &crate::game::PlayerControlView,
        motion_catalog: &MotionCatalogView,
        sound_player: &crate::sound::SoundPlayerView,
        pack_view: &crate::pack::runtime::PackView,
        terrain_slabs: &[crate::terrain::SlabPose],
        cheats: CheatSettings,
        host_drawing_ui: bool,
    ) -> RenderOutcome {
        let _perf_ui = crate::debug::perf::scope("ui.render");
        let Some(pointers) = api.d3d12_renderer() else {
            self.hide_inspection();
            if !self.logged_unsupported_renderer {
                api.log(c"egui overlay currently requires the DirectX 12 renderer.");
                self.logged_unsupported_renderer = true;
            }
            return RenderOutcome::default();
        };

        if self
            .renderer
            .as_ref()
            .is_some_and(|renderer| !renderer.matches_live_swapchain(&pointers))
        {
            self.reset_renderer();
        }

        if let Some(renderer) = self.renderer.as_mut() {
            renderer.update_output_color_mode(api, game_hdr_enabled);
        } else {
            match Dx12Renderer::new(api, pointers, game_hdr_enabled) {
                Ok(renderer) => {
                    self.renderer = Some(renderer);
                    self.logged_renderer_error = false;
                }
                Err(err) => {
                    self.hide_inspection();
                    if !self.logged_renderer_error {
                        api.log_str(&format!(
                            "Failed to initialize the D3D12 egui renderer: {err}"
                        ));
                        self.logged_renderer_error = true;
                    }
                    return RenderOutcome::default();
                }
            }
        }

        if crate::screenshot::peek_pending_include_ui() == Some(false)
            && let Some(req) = crate::screenshot::take_pending()
            && let Some(renderer) = self.renderer.as_mut()
        {
            let res = capture_renderer_png(renderer, &req.path);
            crate::screenshot::finish_pending(req.id, res);
        }

        let Some(renderer_ref) = self.renderer.as_ref() else {
            self.hide_inspection();
            return RenderOutcome::default();
        };
        let window = renderer_ref.hwnd();
        self.pack_path_picker.poll();
        let (width_px, height_px) = renderer_ref.viewport_size();
        if width_px == 0 || height_px == 0 {
            self.hide_inspection();
            return RenderOutcome::default();
        }
        let native_ppp = renderer_ref.dpi_scale();

        let mut next_cheats = cheats.clone();
        let (toggle_free_cam_hotkey, toggle_free_cam_lock_hotkey) =
            self.input.take_free_cam_hotkey_toggles();
        let (toggle_hide_player_hotkey, toggle_stealth_hotkey, toggle_freeze_partner_hotkey) =
            self.input.take_player_hotkey_toggles();
        let (toggle_freeze_player_anim_hotkey, toggle_freeze_all_chars_hotkey) =
            self.input.take_pose_hotkey_toggles();
        let (toggle_noclip_hotkey, trigger_blink_hotkey) =
            self.input.take_mobility_hotkey_triggers();
        let (
            trigger_restore_health_hotkey,
            toggle_freeze_enemies_hotkey,
            trigger_quick_save_hotkey,
        ) = self.input.take_utility_hotkey_triggers();
        let trainer_hotkey_used = toggle_free_cam_hotkey
            || toggle_free_cam_lock_hotkey
            || toggle_hide_player_hotkey
            || toggle_stealth_hotkey
            || toggle_freeze_partner_hotkey
            || toggle_freeze_player_anim_hotkey
            || toggle_freeze_all_chars_hotkey
            || toggle_noclip_hotkey
            || trigger_blink_hotkey
            || trigger_restore_health_hotkey
            || toggle_freeze_enemies_hotkey
            || trigger_quick_save_hotkey;
        let mut actions = ActionRequests::default();
        if snapshot.phase == Phase::Ready && snapshot.capabilities.free_cam {
            if toggle_free_cam_hotkey {
                next_cheats.free_cam = !next_cheats.free_cam;
                if !next_cheats.free_cam {
                    next_cheats.free_cam_lock = false;
                }
            }
            if toggle_free_cam_lock_hotkey && next_cheats.free_cam {
                next_cheats.free_cam_lock = !next_cheats.free_cam_lock;
            }
        }
        if snapshot.phase == Phase::Ready {
            if toggle_hide_player_hotkey && snapshot.capabilities.hide_character {
                next_cheats.hide_player_model = !next_cheats.hide_player_model;
            }
            if toggle_stealth_hotkey && snapshot.capabilities.stealth {
                next_cheats.stealth_mode = !next_cheats.stealth_mode;
            }
            if toggle_freeze_partner_hotkey && snapshot.capabilities.teleport_partner {
                next_cheats.freeze_partner_position = !next_cheats.freeze_partner_position;
            }
            if toggle_freeze_player_anim_hotkey {
                next_cheats.freeze_player_animation = !next_cheats.freeze_player_animation;
            }
            if toggle_freeze_all_chars_hotkey {
                next_cheats.freeze_all_characters = !next_cheats.freeze_all_characters;
            }
            if toggle_noclip_hotkey && snapshot.capabilities.teleport {
                next_cheats.noclip = !next_cheats.noclip;
            }
            if trigger_blink_hotkey && snapshot.capabilities.teleport {
                if self.aim_laser_preview {
                    let sky_fallback = self
                        .aim_allow_sky
                        .then(|| {
                            let origin = snapshot.camera_pos.or(snapshot.player_pos)?;
                            let dir = snapshot.camera_forward?;
                            let d = next_cheats.blink_distance;
                            Some([
                                origin[0] + dir[0] * d,
                                origin[1] + dir[1] * d,
                                origin[2] + dir[2] * d,
                            ])
                        })
                        .flatten();
                    if let Some(pos) = snapshot.aim_raycast.destination(sky_fallback) {
                        apply_aim_target(
                            pos,
                            self.aim_target,
                            snapshot,
                            &mut actions,
                            &mut self.waypoints,
                            &mut self.selected_waypoint_id,
                            &mut self.next_waypoint_id,
                        );
                    }
                } else {
                    actions.blink_forward = true;
                }
            }
            if trigger_restore_health_hotkey {
                actions.restore_full_health = true;
            }
            if toggle_freeze_enemies_hotkey && snapshot.capabilities.enemies {
                next_cheats.freeze_enemies = !next_cheats.freeze_enemies;
            }
            if trigger_quick_save_hotkey && snapshot.capabilities.quick_save {
                actions.quick_save_slot = Some(self.quick_save_slot_input);
            }
        }

        if let Some(cue) = self.hotkey_feedback.update(
            &self.display,
            &[
                (
                    HotkeySlot::FreeCamLock,
                    cheats.free_cam_lock,
                    next_cheats.free_cam_lock,
                ),
                (
                    HotkeySlot::FreeCamToggle,
                    cheats.free_cam,
                    next_cheats.free_cam,
                ),
                (
                    HotkeySlot::HidePlayer,
                    cheats.hide_player_model,
                    next_cheats.hide_player_model,
                ),
                (
                    HotkeySlot::StealthMode,
                    cheats.stealth_mode,
                    next_cheats.stealth_mode,
                ),
                (
                    HotkeySlot::FreezePartner,
                    cheats.freeze_partner_position,
                    next_cheats.freeze_partner_position,
                ),
                (
                    HotkeySlot::FreezePlayerAnim,
                    cheats.freeze_player_animation,
                    next_cheats.freeze_player_animation,
                ),
                (
                    HotkeySlot::FreezeAllChars,
                    cheats.freeze_all_characters,
                    next_cheats.freeze_all_characters,
                ),
                (HotkeySlot::NoClip, cheats.noclip, next_cheats.noclip),
                (
                    HotkeySlot::FreezeEnemies,
                    cheats.freeze_enemies,
                    next_cheats.freeze_enemies,
                ),
            ],
        ) {
            actions.sound_action = Some(crate::sound::SoundAction::Hotkey {
                cue,
                preview: false,
            });
        }

        let inspection_mailbox = crate::debug::inspection_mailbox();
        if let Some(mailbox) = &inspection_mailbox {
            mailbox.apply_visibility(|visible| {
                if visible {
                    self.input.set_visible(true);
                } else {
                    self.close_window();
                }
            });
        }
        let window_visible = self.input.is_visible();
        if !window_visible {
            self.pack_previews.close_viewer();
        }
        let inspection_mailbox = inspection_mailbox.as_deref().filter(|_| window_visible);
        if inspection_mailbox.is_none() {
            self.hide_inspection();
        }
        self.input
            .set_game_cursor_active(snapshot.phase != Phase::Ready || snapshot.game_cursor_active);
        self.input.set_free_cam_state(
            next_cheats.free_cam && !next_cheats.free_cam_lock && snapshot.phase == Phase::Ready,
            next_cheats.free_cam_freeze_player,
        );
        self.telemetry.record_frame(snapshot);

        let active_wp_pos = selected_waypoint_pos(&self.waypoints, self.selected_waypoint_id);
        let show_beacon = self.show_waypoint_ring && active_wp_pos.is_some();
        let show_aim_preview = (self.aim_laser_preview
            || (self.aim_pick_on_screen && window_visible))
            && snapshot.phase == Phase::Ready;
        let show_axes = (self.show_player_axes && snapshot.player_pos.is_some())
            || (self.show_partner_axes && snapshot.partner_pos.is_some());
        let show_esp =
            next_cheats.enemy_esp && !snapshot.game_cursor_active && snapshot.esp_enemy_count > 0;
        let show_item_esp =
            next_cheats.item_esp && !snapshot.game_cursor_active && snapshot.esp_item_count > 0;
        let show_light_debug = next_cheats.light_debug_overlay;
        let show_terrain_overlay =
            next_cheats.terrain_support_visualize && !terrain_slabs.is_empty();
        let show_mini_hud = self.display.any_mini_hud_enabled();
        let laser = snapshot
            .laser_beam
            .filter(|_| next_cheats.laser_beam && !next_cheats.free_cam && !next_cheats.hide_ui);
        let show_marker = self.display.center_marker != crate::config::CenterMarker::Off;
        if !window_visible
            && laser.is_none()
            && !show_marker
            && !show_beacon
            && !show_aim_preview
            && !show_axes
            && !show_esp
            && !show_item_esp
            && !show_light_debug
            && !show_terrain_overlay
            && !show_mini_hud
            && !self.hotkey_feedback.is_active()
        {
            let (wants_keyboard, block_escape, block_mouse_buttons) =
                self.capture_flags(host_drawing_ui);
            let sanitized_cheats = next_cheats.sanitized();
            return RenderOutcome {
                updated_cheats: (sanitized_cheats != cheats).then_some(sanitized_cheats),
                actions,
                wants_keyboard,
                block_escape,
                block_mouse_buttons,
                aim_preview_ray: None,
                analytics_active: show_mini_hud,
                ..RenderOutcome::default()
            };
        }

        self.ctx.set_zoom_factor(self.display.scale);
        if (self.applied_font_size - self.display.font_size).abs() > f32::EPSILON {
            apply_font_size(&self.ctx, self.display.font_size);
            self.applied_font_size = self.display.font_size;
        }

        let effective_ppp = native_ppp * self.display.scale;
        let raw_input = self
            .input
            .take_raw_input(width_px, height_px, native_ppp, effective_ppp);
        let raw_mouse_delta = self.input.take_mouse_delta_points();

        let mut save_clicked = false;
        let mut reset_clicked = false;
        let mut reload_clicked = false;
        let mut apply_font_clicked = false;
        let mut bind_hotkey_slot: Option<HotkeySlot> = None;
        let mut cancel_bind_clicked = false;
        let mut open = true;

        if let Some(result) = self.input.take_captured_hotkey() {
            match result {
                HotkeyCaptureResult::Bound { slot, vk } => {
                    match slot {
                        HotkeySlot::OverlayToggle => {
                            self.display.toggle_key = vk;
                            self.config_feedback =
                                Some("Overlay hotkey updated (click Save config to persist)");
                        }
                        HotkeySlot::FreeCamToggle => {
                            self.display.free_cam_toggle_key = vk;
                            self.config_feedback =
                                Some("FreeCam hotkey updated (click Save config to persist)");
                        }
                        HotkeySlot::FreeCamLock => {
                            self.display.free_cam_lock_key = vk;
                            self.config_feedback =
                                Some("Lock camera hotkey updated (click Save config to persist)");
                        }
                        HotkeySlot::HidePlayer => {
                            self.display.hide_player_key = vk;
                            self.config_feedback =
                                Some("Hide player hotkey updated (click Save config to persist)");
                        }
                        HotkeySlot::StealthMode => {
                            self.display.stealth_key = vk;
                            self.config_feedback =
                                Some("Stealth hotkey updated (click Save config to persist)");
                        }
                        HotkeySlot::FreezePartner => {
                            self.display.freeze_partner_key = vk;
                            self.config_feedback = Some(
                                "Freeze partner hotkey updated (click Save config to persist)",
                            );
                        }
                        HotkeySlot::FreezePlayerAnim => {
                            self.display.freeze_player_anim_key = vk;
                            self.config_feedback = Some(
                                "Freeze player anim hotkey updated (click Save config to persist)",
                            );
                        }
                        HotkeySlot::FreezeAllChars => {
                            self.display.freeze_all_chars_key = vk;
                            self.config_feedback = Some(
                                "Freeze all chars hotkey updated (click Save config to persist)",
                            );
                        }
                        HotkeySlot::NoClip => {
                            self.display.noclip_key = vk;
                            self.config_feedback =
                                Some("NoClip hotkey updated (click Save config to persist)");
                        }
                        HotkeySlot::BlinkForward => {
                            self.display.blink_key = vk;
                            self.config_feedback =
                                Some("Blink hotkey updated (click Save config to persist)");
                        }
                        HotkeySlot::RestoreHealth => {
                            self.display.restore_health_key = vk;
                            self.config_feedback = Some(
                                "Restore health hotkey updated (click Save config to persist)",
                            );
                        }
                        HotkeySlot::FreezeEnemies => {
                            self.display.freeze_enemies_key = vk;
                            self.config_feedback = Some(
                                "Freeze enemies hotkey updated (click Save config to persist)",
                            );
                        }
                        HotkeySlot::QuickSave => {
                            self.display.quick_save_key = vk;
                            self.config_feedback =
                                Some("Quick save hotkey updated (click Save config to persist)");
                        }
                    }
                    self.hotkey_warning = None;
                }
                HotkeyCaptureResult::Conflict { slot, existing, vk } => {
                    self.hotkey_warning = Some((
                        slot,
                        format!(
                            "Key {} is already bound to {}",
                            vk_label(vk),
                            existing.label()
                        ),
                    ));
                }
            }
        }
        let capturing_hotkey = self.input.capturing_hotkey();
        let hotkey_warning_ref = self
            .hotkey_warning
            .as_ref()
            .map(|(slot, msg)| (*slot, msg.as_str()));
        let previous_display = self.display.clone();
        let pointer_pos = self.input.pointer_pos();
        let focused = self.input.is_focused();
        let mut window_rect: Option<Rect> = None;
        let mut extra_overlay_rects: Vec<Rect> = Vec::new();
        let mut gizmo_hovered = false;
        let previous_search = inspection_mailbox.map(|_| egui::Id::unique(self.query.as_str()));
        let mut query = std::mem::take(&mut self.query);
        let mut telemetry = std::mem::take(&mut self.telemetry);
        let mut active_tab = self.active_tab;
        let mut display = self.display.clone();
        i18n::set_lang(&self.ctx, &display.language);
        let font_status_ref = &self.font_status;
        let mut ptas_input = self.ptas_input;
        let mut spinels_input = self.spinels_input;
        let mut clock_minutes_input = self.clock_minutes_input;
        let mut save_count_input = self.save_count_input;
        let mut kill_count_input = self.kill_count_input;
        let mut ap_input = self.ap_input;
        let mut ip_input = self.ip_input;
        let mut quick_save_slot_input = self.quick_save_slot_input;
        let mut teleport_input = self.teleport_input;
        let mut player_yaw_deg_input = self.player_yaw_deg_input;
        let mut partner_teleport_input = self.partner_teleport_input;
        let mut partner_yaw_deg_input = self.partner_yaw_deg_input;
        let mut motion_frame_input = self.motion_frame_input;
        let mut live_drag_pos = self.live_drag_pos;
        let mut partner_live_drag_pos = self.partner_live_drag_pos;
        let mut waypoints = std::mem::take(&mut self.waypoints);
        let prev_waypoints = waypoints.clone();
        let mut selected_waypoint_id = self.selected_waypoint_id;
        let mut next_waypoint_id = self.next_waypoint_id;
        let mut scenes = std::mem::take(&mut self.scenes);
        let prev_scenes = scenes.clone();
        let mut next_scene_id = self.next_scene_id;
        let mut show_waypoint_ring = self.show_waypoint_ring;
        let mut show_all_waypoint_rings = self.show_all_waypoint_rings;
        let mut aim_laser_preview = self.aim_laser_preview;
        let mut aim_pick_on_screen = self.aim_pick_on_screen;
        let mut aim_allow_sky = self.aim_allow_sky;
        let mut mesh_parts_popped_out = self.mesh_parts_popped_out;
        let mut motion_player_popped_out = self.motion_player_popped_out;
        let mut sound_player_popped_out = self.sound_player_popped_out;
        let mut motion_favorites = self.motion_favorites.clone();
        let prev_motion_favorites = self.motion_favorites.clone();
        let mut aim_target = self.aim_target;
        let mut aim_apply_clicked = false;
        let mut aim_preview_ray: Option<([f32; 3], [f32; 3])> = None;
        let mut show_player_axes = self.show_player_axes;
        let mut show_partner_axes = self.show_partner_axes;
        let mut gizmo_drag = self.gizmo_drag;
        let mut gizmo_dragging = false;
        let mut item_category = self.item_category;
        let mut item_search = std::mem::take(&mut self.item_search);
        let mut item_qty_input = self.item_qty_input;
        let mut custom_item_id_input = self.custom_item_id_input;
        let feedback = self.config_feedback;

        let mut inspection_frame = inspection_mailbox.and_then(|mailbox| {
            self.inspector.begin(
                mailbox,
                &self.ctx,
                &raw_input,
                capturing_hotkey.is_some() || gizmo_drag.is_some() || trainer_hotkey_used,
            )
        });
        let mut full_output = self.ctx.run_ui(raw_input, |ui| {
            let ctx = ui.ctx().clone();
            if let (Some(beam), Some(vp)) = (laser, snapshot.view_proj) {
                overlay_3d::draw_laser_beam(
                    &ctx,
                    beam,
                    &vp,
                    next_cheats.laser_color,
                    next_cheats.laser_rainbow,
                );
            }
            if show_marker {
                overlay_3d::draw_center_marker(&ctx, display.center_marker);
            }
            let mut highlighted_axis: Option<usize> = None;
            let mut partner_highlighted_axis: Option<usize> = None;
            if show_waypoint_ring && let Some(view_proj) = snapshot.view_proj {
                let active_id = selected_waypoint_id.or_else(|| waypoints.first().map(|w| w.id));
                for wp in &waypoints {
                    let is_selected = active_id == Some(wp.id);
                    if !show_all_waypoint_rings && !is_selected {
                        continue;
                    }
                    let label = format!("#{} {}", wp.id, wp.name);
                    draw_waypoint_beacon(
                        &ctx,
                        wp.pos,
                        &label,
                        is_selected,
                        snapshot.player_pos,
                        view_proj,
                        width_px as f32,
                        height_px as f32,
                        effective_ppp,
                    );
                }
            }
            if next_cheats.enemy_esp
                && !snapshot.game_cursor_active
                && snapshot.esp_enemy_count > 0
                && let Some(view_proj) = snapshot.view_proj
            {
                draw_enemy_esp(
                    &ctx,
                    &snapshot.esp_enemies[..snapshot.esp_enemy_count],
                    snapshot.player_pos,
                    view_proj,
                    width_px as f32,
                    height_px as f32,
                    effective_ppp,
                );
            }
            if next_cheats.item_esp
                && !snapshot.game_cursor_active
                && snapshot.esp_item_count > 0
                && let Some(view_proj) = snapshot.view_proj
            {
                draw_item_esp(
                    &ctx,
                    &snapshot.esp_items[..snapshot.esp_item_count],
                    snapshot.player_pos,
                    view_proj,
                    width_px as f32,
                    height_px as f32,
                    effective_ppp,
                );
            }

            if window_visible {
                self.pack_previews.refresh(&pack_view.packs, &ctx);
                let viewport_w = width_px as f32 / effective_ppp;
                let viewport_h = height_px as f32 / effective_ppp;
                let available_w = (viewport_w - 48.0).max(400.0);
                let idle_opacity = display
                    .idle_opacity
                    .clamp(MIN_IDLE_OPACITY, MAX_IDLE_OPACITY);
                let target_opacity = if !focused || gizmo_drag.is_some() {
                    idle_opacity
                } else {
                    1.0
                };
                let window_opacity = ctx.animate_value_with_time(
                    egui::Id::unique("trainer_window_opacity"),
                    target_opacity,
                    0.12,
                );
                let style = ui.style();
                let mut frame = egui::Frame::window(style);
                if window_opacity < 0.999 {
                    frame.fill = frame.fill.gamma_multiply(window_opacity);
                    frame.stroke.color = frame.stroke.color.gamma_multiply(window_opacity);
                    frame.shadow.color = frame.shadow.color.gamma_multiply(window_opacity);
                }

                let default_w =
                    default_window_width(&ctx, style, &frame, available_w, &display.language);
                let default_h = (viewport_h * 0.72).clamp(460.0, (viewport_h - 96.0).max(460.0));
                let default_x = (viewport_w - default_w - 24.0).max(24.0);
                let default_y = ((viewport_h - default_h) * 0.5).max(32.0);

                let mut close_clicked = false;
                let win_resp = Window::new("Rustic Trainer")
                    .id(egui::Id::unique("re4r_rust_trainer_window"))
                    .open(&mut open)
                    .title_bar(false)
                    .frame(frame)
                    .default_pos(Pos2::new(default_x, default_y))
                    .default_size(Vec2::new(default_w, default_h))
                    .min_width(400.0)
                    .min_height(300.0)
                    .resizable(true)
                    .show(&ctx, |ui| {
                        if window_opacity < 0.999 {
                            ui.multiply_opacity(window_opacity);
                        }
                        draw_contents(
                            ui,
                            &mut close_clicked,
                            &mut UiState {
                                body_shape_bones,
                                query: &mut query,
                                active_tab: &mut active_tab,
                                display: &mut display,
                                cheats: &mut next_cheats,
                                actions: &mut actions,
                                mesh_parts,
                                partner_mesh_parts,
                                player_outfit,
                                partner_outfit,
                                partner_motion_bank,
                                player_control,
                                motion_catalog,
                                sound_player,
                                pack_view,
                                pack_previews: &mut self.pack_previews,
                                pack_path_picker: &mut self.pack_path_picker,
                                window,
                                mesh_parts_popped_out: &mut mesh_parts_popped_out,
                                motion_player_popped_out: &mut motion_player_popped_out,
                                sound_player_popped_out: &mut sound_player_popped_out,
                                motion_favorites: &mut motion_favorites,
                                ptas_input: &mut ptas_input,
                                spinels_input: &mut spinels_input,
                                clock_minutes_input: &mut clock_minutes_input,
                                save_count_input: &mut save_count_input,
                                kill_count_input: &mut kill_count_input,
                                ap_input: &mut ap_input,
                                ip_input: &mut ip_input,
                                quick_save_slot_input: &mut quick_save_slot_input,
                                teleport_input: &mut teleport_input,
                                player_yaw_deg_input: &mut player_yaw_deg_input,
                                partner_teleport_input: &mut partner_teleport_input,
                                partner_yaw_deg_input: &mut partner_yaw_deg_input,
                                motion_frame_input: &mut motion_frame_input,
                                live_drag_pos: &mut live_drag_pos,
                                partner_live_drag_pos: &mut partner_live_drag_pos,
                                waypoints: &mut waypoints,
                                selected_waypoint_id: &mut selected_waypoint_id,
                                next_waypoint_id: &mut next_waypoint_id,
                                scenes: &mut scenes,
                                next_scene_id: &mut next_scene_id,
                                show_waypoint_ring: &mut show_waypoint_ring,
                                show_all_waypoint_rings: &mut show_all_waypoint_rings,
                                aim_laser_preview: &mut aim_laser_preview,
                                aim_pick_on_screen: &mut aim_pick_on_screen,
                                aim_allow_sky: &mut aim_allow_sky,
                                aim_target: &mut aim_target,
                                aim_apply_clicked: &mut aim_apply_clicked,
                                show_player_axes: &mut show_player_axes,
                                show_partner_axes: &mut show_partner_axes,
                                highlighted_axis: &mut highlighted_axis,
                                partner_highlighted_axis: &mut partner_highlighted_axis,
                                item_category: &mut item_category,
                                item_search: &mut item_search,
                                item_qty_input: &mut item_qty_input,
                                custom_item_id_input: &mut custom_item_id_input,
                                save_clicked: &mut save_clicked,
                                reset_clicked: &mut reset_clicked,
                                reload_clicked: &mut reload_clicked,
                                apply_font_clicked: &mut apply_font_clicked,
                                font_status: font_status_ref,
                                capturing_hotkey,
                                bind_hotkey_slot: &mut bind_hotkey_slot,
                                cancel_bind_clicked: &mut cancel_bind_clicked,
                                hotkey_warning: hotkey_warning_ref,
                                feedback,
                                telemetry: &mut telemetry,
                            },
                            snapshot,
                        );
                    });

                if close_clicked {
                    open = false;
                }
                window_rect = win_resp.as_ref().map(|r| r.response.rect);

                if mesh_parts_popped_out
                    && (!mesh_parts.meshes.is_empty() || !partner_mesh_parts.meshes.is_empty())
                {
                    let mut mp_open = true;
                    let mut dock_clicked = false;
                    let title_str = player_weapon::mesh_parts_window_title(
                        &ctx,
                        mesh_parts,
                        partner_mesh_parts,
                    );
                    let mp_title = if window_opacity < 0.999 {
                        RichText::new(title_str)
                            .color(style.visuals.text_color().gamma_multiply(window_opacity))
                    } else {
                        RichText::new(title_str)
                    };
                    let mp_w = 460.0_f32.min((viewport_w - 40.0).max(320.0));
                    let mp_h = 380.0_f32.min((viewport_h - 40.0).max(240.0));
                    let mp_x = (viewport_w - mp_w - 24.0).max(24.0);
                    let mp_y = 24.0_f32.min((viewport_h - mp_h).max(0.0));
                    let mp_resp = Window::new(mp_title)
                        .id(egui::Id::unique("re4r_mesh_parts_window"))
                        .open(&mut mp_open)
                        .frame(frame)
                        .default_pos(Pos2::new(mp_x, mp_y))
                        .default_size(Vec2::new(mp_w, mp_h))
                        .min_width(320.0)
                        .min_height(220.0)
                        .resizable(true)
                        .show(&ctx, |ui| {
                            if window_opacity < 0.999 {
                                ui.multiply_opacity(window_opacity);
                            }
                            let mut still_popped = true;
                            player_weapon::draw_mesh_parts_body(
                                ui,
                                mesh_parts,
                                partner_mesh_parts,
                                &mut actions,
                                &mut still_popped,
                                snapshot.phase == Phase::Ready,
                                true,
                            );
                            if !still_popped {
                                dock_clicked = true;
                            }
                        });
                    if let Some(resp) = mp_resp {
                        extra_overlay_rects.push(resp.response.rect);
                    }
                    if !mp_open || dock_clicked {
                        mesh_parts_popped_out = false;
                    }
                }

                if motion_player_popped_out
                    && (motion_catalog.has_player || motion_catalog.has_partner)
                {
                    let mut mp_open = true;
                    let mut dock_clicked = false;
                    let title_str = player_weapon::motion_player_window_title(motion_catalog);
                    let mp_title = if window_opacity < 0.999 {
                        RichText::new(title_str)
                            .color(style.visuals.text_color().gamma_multiply(window_opacity))
                    } else {
                        RichText::new(title_str)
                    };
                    let mp_w = 480.0_f32.min((viewport_w - 40.0).max(340.0));
                    let mp_h = 400.0_f32.min((viewport_h - 40.0).max(260.0));
                    let mp_x = (viewport_w - mp_w - 24.0).max(24.0);
                    let mp_y = 48.0_f32.min((viewport_h - mp_h).max(0.0));
                    let mp_resp = Window::new(mp_title)
                        .id(egui::Id::unique("re4r_motion_player_window"))
                        .open(&mut mp_open)
                        .frame(frame)
                        .default_pos(Pos2::new(mp_x, mp_y))
                        .default_size(Vec2::new(mp_w, mp_h))
                        .min_width(340.0)
                        .min_height(240.0)
                        .resizable(true)
                        .show(&ctx, |ui| {
                            if window_opacity < 0.999 {
                                ui.multiply_opacity(window_opacity);
                            }
                            let mut still_popped = true;
                            player_weapon::draw_motion_player_body(
                                ui,
                                motion_catalog,
                                &mut motion_favorites,
                                &mut actions,
                                &mut still_popped,
                                snapshot.phase == Phase::Ready,
                                true,
                            );
                            if !still_popped {
                                dock_clicked = true;
                            }
                        });
                    if let Some(resp) = mp_resp {
                        extra_overlay_rects.push(resp.response.rect);
                    }
                    if !mp_open || dock_clicked {
                        motion_player_popped_out = false;
                    }
                }
                if sound_player_popped_out {
                    let mut sound_open = true;
                    let mut dock_clicked = false;
                    let sound_response = Window::new("Sound player")
                        .id(egui::Id::unique("re4r_sound_player_window"))
                        .open(&mut sound_open)
                        .frame(frame)
                        .default_width(380.0)
                        .show(&ctx, |ui| {
                            if window_opacity < 0.999 {
                                ui.multiply_opacity(window_opacity);
                            }
                            dock_clicked = ui.button("Dock").clicked();
                            sound_player::draw(ui, sound_player, &mut actions);
                        });
                    if let Some(response) = sound_response {
                        extra_overlay_rects.push(response.response.rect);
                    }
                    sound_player_popped_out = sound_open && !dock_clicked;
                }
                if open
                    && self.pack_previews.viewer_is_open()
                    && let Some(rect) = self.pack_previews.show_viewer(&ctx)
                {
                    extra_overlay_rects.push(rect);
                }
            }

            let mut player_gizmo_active_axis = None;
            let mut partner_gizmo_active_axis = None;
            let mut gizmo_hit = false;
            let player_axes_ready =
                show_player_axes && snapshot.capabilities.teleport && snapshot.player_pos.is_some();
            let partner_axes_ready = show_partner_axes
                && snapshot.capabilities.teleport_partner
                && snapshot.partner_pos.is_some();
            if window_visible
                && (player_axes_ready || partner_axes_ready)
                && snapshot.phase == Phase::Ready
                && let Some(view_proj) = snapshot.view_proj
            {
                let (hover_pos, primary_pressed, primary_down) = ctx.input(|i| {
                    (
                        i.pointer.hover_pos(),
                        i.pointer.primary_pressed(),
                        i.pointer.primary_down(),
                    )
                });
                let ui_wants_pointer = ctx.egui_wants_pointer_input();

                if focused && let Some((target_kind, mut drag)) = gizmo_drag {
                    let target_still_enabled = match target_kind {
                        GizmoTarget::Player => player_axes_ready,
                        GizmoTarget::Partner => partner_axes_ready,
                    };
                    if primary_down && target_still_enabled {
                        let step = if raw_mouse_delta.length_sq() > 0.0 {
                            raw_mouse_delta
                        } else if let Some(cur_ptr) = hover_pos {
                            cur_ptr - drag.last_pointer
                        } else {
                            Vec2::ZERO
                        };
                        if let Some(cur_ptr) = hover_pos {
                            drag.last_pointer = cur_ptr;
                        }
                        drag.accumulated_delta += step;
                        let target = drag.target_position();
                        gizmo_drag = Some((target_kind, drag));
                        match target_kind {
                            GizmoTarget::Player => {
                                actions.teleport_to = Some(target);
                                if live_drag_pos {
                                    teleport_input = target;
                                }
                                player_gizmo_active_axis = Some(drag.axis);
                            }
                            GizmoTarget::Partner => {
                                actions.teleport_partner_to = Some(target);
                                if partner_live_drag_pos {
                                    partner_teleport_input = target;
                                }
                                partner_gizmo_active_axis = Some(drag.axis);
                            }
                        }
                        gizmo_hit = true;
                        gizmo_dragging = true;
                    } else {
                        gizmo_drag = None;
                    }
                } else if !ui_wants_pointer && let Some(ptr) = hover_pos {
                    let hit = player_axes_ready
                        .then_some(snapshot.player_pos)
                        .flatten()
                        .and_then(|pos| {
                            hit_test_player_axes(
                                ptr,
                                pos,
                                view_proj,
                                width_px as f32,
                                height_px as f32,
                                effective_ppp,
                            )
                            .map(|h| (GizmoTarget::Player, pos, h))
                        })
                        .or_else(|| {
                            partner_axes_ready
                                .then_some(snapshot.partner_pos)
                                .flatten()
                                .and_then(|pos| {
                                    hit_test_player_axes(
                                        ptr,
                                        pos,
                                        view_proj,
                                        width_px as f32,
                                        height_px as f32,
                                        effective_ppp,
                                    )
                                    .map(|h| (GizmoTarget::Partner, pos, h))
                                })
                        });
                    if let Some((target_kind, start_pos, (axis_idx, screen_dir, px_per_meter))) =
                        hit
                    {
                        match target_kind {
                            GizmoTarget::Player => player_gizmo_active_axis = Some(axis_idx),
                            GizmoTarget::Partner => partner_gizmo_active_axis = Some(axis_idx),
                        }
                        gizmo_hit = true;
                        if focused && primary_pressed {
                            gizmo_drag = Some((
                                target_kind,
                                GizmoDragState {
                                    axis: axis_idx,
                                    start_pos,
                                    last_pointer: ptr,
                                    accumulated_delta: Vec2::ZERO,
                                    screen_dir,
                                    px_per_meter: px_per_meter.max(20.0),
                                },
                            ));
                            gizmo_dragging = true;
                        }
                    }
                }
            } else {
                gizmo_drag = None;
            }
            gizmo_hovered = gizmo_hit;

            if window_visible
                && capturing_hotkey.is_none()
                && ctx.input(|i| i.key_pressed(egui::Key::Escape))
            {
                ctx.memory_mut(|m| {
                    if let Some(id) = m.focused() {
                        m.surrender_focus(id);
                    }
                });
                gizmo_drag = None;
                gizmo_dragging = false;
                aim_pick_on_screen = false;
            }

            // 3D Aim Laser Preview & Click-on-Screen Placement
            if snapshot.phase == Phase::Ready {
                let mut current_ray_dir: Option<[f32; 3]> = None;
                let mut current_ray_origin: Option<[f32; 3]> = None;
                let mut pick_clicked_apply = false;

                if aim_pick_on_screen && window_visible && !gizmo_dragging {
                    let (hover_pos, primary_pressed, secondary_pressed) = ctx.input(|i| {
                        (
                            i.pointer.hover_pos(),
                            i.pointer.primary_pressed(),
                            i.pointer.secondary_pressed(),
                        )
                    });
                    let ui_wants_pointer = ctx.egui_wants_pointer_input();
                    if !ui_wants_pointer {
                        gizmo_hovered = true;
                        if focused && secondary_pressed {
                            aim_pick_on_screen = false;
                        } else if let (Some(ptr), Some(cam_pos), Some(view_proj)) =
                            (hover_pos, snapshot.camera_pos, snapshot.view_proj)
                            && let Some(dir) = screen_to_world_ray(
                                ptr,
                                cam_pos,
                                &view_proj,
                                width_px as f32,
                                height_px as f32,
                                effective_ppp,
                            )
                        {
                            current_ray_origin = Some(cam_pos);
                            current_ray_dir = Some(dir);
                            aim_preview_ray = Some((cam_pos, dir));
                            if focused && primary_pressed {
                                pick_clicked_apply = true;
                            }
                        }
                    }
                } else if aim_laser_preview
                    && let (Some(cam_pos), Some(dir)) =
                        (snapshot.camera_pos, snapshot.camera_forward)
                {
                    current_ray_origin = Some(cam_pos);
                    current_ray_dir = Some(dir);
                    aim_preview_ray = Some((cam_pos, dir));
                }

                let sky_fallback = if aim_allow_sky
                    && let (Some(origin), Some(dir)) = (current_ray_origin, current_ray_dir)
                {
                    let d = next_cheats.blink_distance;
                    Some([
                        origin[0] + dir[0] * d,
                        origin[1] + dir[1] * d,
                        origin[2] + dir[2] * d,
                    ])
                } else {
                    None
                };
                let preview_pos = snapshot.aim_raycast.destination(sky_fallback);
                let is_sky = snapshot.aim_raycast == AimRaycast::Miss && preview_pos.is_some();

                if (pick_clicked_apply || aim_apply_clicked)
                    && let Some(pos) = preview_pos
                {
                    apply_aim_target(
                        pos,
                        aim_target,
                        snapshot,
                        &mut actions,
                        &mut waypoints,
                        &mut selected_waypoint_id,
                        &mut next_waypoint_id,
                    );
                }

                if (aim_laser_preview || (aim_pick_on_screen && window_visible))
                    && let Some(view_proj) = snapshot.view_proj
                {
                    draw_aim_preview_laser(
                        &ctx,
                        preview_pos,
                        is_sky,
                        snapshot.aim_raycast,
                        aim_target,
                        aim_pick_on_screen && window_visible,
                        snapshot.player_pos,
                        view_proj,
                        width_px as f32,
                        height_px as f32,
                        effective_ppp,
                    );
                }
            }

            if show_player_axes
                && let Some(player_pos) = snapshot.player_pos
                && let Some(view_proj) = snapshot.view_proj
            {
                draw_player_axes(
                    &ctx,
                    player_pos,
                    view_proj,
                    width_px as f32,
                    height_px as f32,
                    effective_ppp,
                    if window_visible {
                        player_gizmo_active_axis.or(highlighted_axis)
                    } else {
                        None
                    },
                );
            }
            if show_partner_axes
                && let Some(partner_pos) = snapshot.partner_pos
                && let Some(view_proj) = snapshot.view_proj
            {
                draw_player_axes(
                    &ctx,
                    partner_pos,
                    view_proj,
                    width_px as f32,
                    height_px as f32,
                    effective_ppp,
                    if window_visible {
                        partner_gizmo_active_axis.or(partner_highlighted_axis)
                    } else {
                        None
                    },
                );
            }
            if next_cheats.light_debug_overlay {
                draw_light_debug_overlay(
                    &ctx,
                    snapshot,
                    width_px as f32,
                    height_px as f32,
                    effective_ppp,
                );
            }
            if next_cheats.terrain_support_visualize
                && !terrain_slabs.is_empty()
                && let Some(view_proj) = snapshot.view_proj
            {
                draw_terrain_support_overlay(
                    &ctx,
                    terrain_slabs,
                    view_proj,
                    width_px as f32,
                    height_px as f32,
                    effective_ppp,
                );
            }
            if display.any_mini_hud_enabled() {
                let hud_wp = selected_waypoint_pos(&waypoints, selected_waypoint_id);
                let hud_blocked = pointer_pos.is_some_and(|pos| {
                    window_rect.is_some_and(|rect| rect.contains(pos))
                        || extra_overlay_rects.iter().any(|rect| rect.contains(pos))
                });
                extra_overlay_rects.extend(draw_mini_hud(
                    &ctx,
                    &telemetry,
                    &display,
                    hud_wp,
                    snapshot,
                    width_px as f32,
                    height_px as f32,
                    effective_ppp,
                    window_visible,
                    hud_blocked,
                ));
            }
            if display.hotkey_notifications {
                self.hotkey_feedback.draw(&ctx);
            }
            if window_visible
                && !host_drawing_ui
                && !gizmo_dragging
                && let Some(pos) = pointer_pos
            {
                let cursor_icon = ctx.output(|output| output.cursor_icon);
                draw_virtual_cursor(&ctx, pos, cursor_icon, display.cursor_scale);
            }
            if let Some(frame) = &mut inspection_frame {
                frame.after_draw(&ctx);
            }
        });

        if self.active_tab != active_tab
            || previous_search.is_some_and(|previous| previous != egui::Id::unique(query.as_str()))
        {
            self.inspector.invalidate();
        }
        self.query = query;
        self.telemetry = telemetry;
        self.active_tab = active_tab;
        self.display = display.sanitized();
        self.ptas_input = ptas_input.max(0);
        self.spinels_input = spinels_input.max(0);
        self.clock_minutes_input = clock_minutes_input.clamp(0, 59_999);
        self.save_count_input = save_count_input.clamp(0, 99_999);
        self.kill_count_input = kill_count_input.clamp(0, 999_999);
        self.ap_input = ap_input.clamp(-50_000.0, 50_000.0);
        self.ip_input = ip_input.clamp(-50_000.0, 50_000.0);
        self.quick_save_slot_input = quick_save_slot_input.clamp(0, 19);
        self.teleport_input = teleport_input;
        self.player_yaw_deg_input = player_yaw_deg_input.clamp(-180.0, 180.0);
        self.partner_teleport_input = partner_teleport_input;
        self.partner_yaw_deg_input = partner_yaw_deg_input.clamp(-180.0, 180.0);
        self.motion_frame_input = motion_frame_input.max(0.0);
        self.live_drag_pos = live_drag_pos;
        self.partner_live_drag_pos = partner_live_drag_pos;
        let waypoints_changed = prev_waypoints != waypoints || prev_scenes != scenes;
        self.waypoints = waypoints;
        self.selected_waypoint_id = selected_waypoint_id;
        self.next_waypoint_id = next_waypoint_id;
        self.scenes = scenes;
        self.next_scene_id = next_scene_id;
        if waypoints_changed {
            let store = WaypointStore {
                waypoints: self.waypoints.clone(),
                scenes: self.scenes.clone(),
                next_waypoint_id: self.next_waypoint_id,
                next_scene_id: self.next_scene_id,
            };
            let _ = save_waypoints(self.data_dir.as_deref(), &store);
        }
        self.show_waypoint_ring = show_waypoint_ring;
        self.show_all_waypoint_rings = show_all_waypoint_rings;
        self.aim_laser_preview = aim_laser_preview;
        self.aim_pick_on_screen = aim_pick_on_screen;
        self.aim_allow_sky = aim_allow_sky;
        self.mesh_parts_popped_out = mesh_parts_popped_out;
        self.motion_player_popped_out = motion_player_popped_out;
        self.sound_player_popped_out = sound_player_popped_out;
        self.motion_favorites = motion_favorites;
        self.aim_target = aim_target;
        self.show_player_axes = show_player_axes;
        self.show_partner_axes = show_partner_axes;
        self.gizmo_drag = gizmo_drag;
        self.item_category = item_category;
        self.item_search = item_search;
        self.item_qty_input = item_qty_input.clamp(1, 999);
        self.custom_item_id_input = custom_item_id_input.max(0);

        if reset_clicked {
            let defaults = TrainerConfig::default();
            self.display = defaults.display.clone();
            next_cheats = defaults.cheats.clone();
            self.motion_favorites = defaults.motion_favorites.clone();
            self.config_feedback = match save_config(self.data_dir.as_deref(), defaults) {
                Ok(()) => Some("Reset to defaults (all cheats off) & saved"),
                Err(err) => Some(err),
            };
        } else if save_clicked {
            let to_save = TrainerConfig {
                display: self.display.clone(),
                cheats: next_cheats.sanitized(),
                motion_favorites: self.motion_favorites.clone(),
            };
            self.config_feedback = match save_config(self.data_dir.as_deref(), to_save) {
                Ok(()) => Some("Saved to config.json"),
                Err(err) => Some(err),
            };
        } else if reload_clicked {
            let loaded = load_config(self.data_dir.as_deref());
            self.display = loaded.display;
            next_cheats = loaded.cheats;
            self.motion_favorites = loaded.motion_favorites;
            self.config_feedback = Some("Reloaded config.json");
        } else if self.motion_favorites != prev_motion_favorites
            || matches!(
                actions.pack_action,
                Some(crate::pack::runtime::PackAction::SetLibraryDir(_))
            )
            || self.display.pack_library_favorites != previous_display.pack_library_favorites
        {
            let to_save = TrainerConfig {
                display: self.display.clone(),
                cheats: next_cheats.sanitized(),
                motion_favorites: self.motion_favorites.clone(),
            };
            let _ = save_config(self.data_dir.as_deref(), to_save);
        }

        if self.display.theme != previous_display.theme {
            theme::select(&self.ctx, self.display.theme);
        }

        if self.display != previous_display || reset_clicked || reload_clicked {
            self.ctx.set_zoom_factor(self.display.scale);
            if reset_clicked || reload_clicked {
                crate::debug::apply_settings(
                    self.display.debug_log_level,
                    self.display.debug_rpc_enabled,
                );
            }
            if (self.applied_font_size - self.display.font_size).abs() > f32::EPSILON {
                apply_font_size(&self.ctx, self.display.font_size);
                self.applied_font_size = self.display.font_size;
            }
        }

        let preset_changed = self.display.font_preset != self.applied_font_preset;
        let custom_reloaded = (reset_clicked || reload_clicked)
            && self.display.custom_font_path != self.applied_custom_font_path;
        let should_reload_fonts = apply_font_clicked
            || custom_reloaded
            || (preset_changed
                && (self.display.font_preset != FontPreset::Custom
                    || !self.display.custom_font_path.is_empty()));
        if should_reload_fonts {
            self.font_status = apply_font_preset(
                &self.ctx,
                self.display.font_preset,
                &self.display.custom_font_path,
                self.data_dir.as_deref(),
            );
            self.applied_font_preset = self.display.font_preset;
            self.applied_custom_font_path = self.display.custom_font_path.clone();
            if self.display.font_preset != FontPreset::Custom || apply_font_clicked {
                let to_save = TrainerConfig {
                    display: self.display.clone(),
                    cheats: next_cheats.sanitized(),
                    motion_favorites: self.motion_favorites.clone(),
                };
                let _ = save_config(self.data_dir.as_deref(), to_save);
            }
        } else if preset_changed && self.display.font_preset == FontPreset::Custom {
            self.applied_font_preset = FontPreset::Custom;
        }

        if !open {
            self.close_window();
        } else if let Some(slot) = bind_hotkey_slot {
            self.hotkey_warning = None;
            self.input.start_hotkey_capture(slot);
        } else if cancel_bind_clicked {
            self.input.cancel_hotkey_capture();
        }
        self.input.set_overlay_bounds(window_rect, gizmo_hovered);
        self.input.set_extra_overlay_rects(extra_overlay_rects);
        let image_viewer_open = window_visible && self.pack_previews.viewer_is_open();
        self.input.set_escape_closes_modal(image_viewer_open);
        self.input.set_toggle_key(self.display.toggle_key);
        self.input.set_free_cam_hotkeys(
            self.display.free_cam_toggle_key,
            self.display.free_cam_lock_key,
        );
        self.input.set_player_hotkeys(
            self.display.hide_player_key,
            self.display.stealth_key,
            self.display.freeze_partner_key,
        );
        self.input.set_pose_hotkeys(
            self.display.freeze_player_anim_key,
            self.display.freeze_all_chars_key,
        );
        self.input
            .set_mobility_hotkeys(self.display.noclip_key, self.display.blink_key);
        self.input.set_utility_hotkeys(
            self.display.restore_health_key,
            self.display.freeze_enemies_key,
            self.display.quick_save_key,
        );
        self.input.set_freeze_pointer(gizmo_dragging);
        let is_resize_cursor = matches!(
            full_output.platform_output.cursor_icon,
            egui::CursorIcon::ResizeHorizontal
                | egui::CursorIcon::ResizeVertical
                | egui::CursorIcon::ResizeNwSe
                | egui::CursorIcon::ResizeNeSw
        );
        let wants_pointer = self.input.is_focused()
            && (self.ctx.egui_wants_pointer_input() || gizmo_dragging || is_resize_cursor);
        let egui_wants_kb =
            self.input.is_focused() && (self.ctx.egui_wants_keyboard_input() || image_viewer_open);
        self.input.update_capture(wants_pointer, egui_wants_kb);
        self.input.set_free_cam_state(
            next_cheats.free_cam && !next_cheats.free_cam_lock && snapshot.phase == Phase::Ready,
            next_cheats.free_cam_freeze_player,
        );
        let (wants_keyboard, block_escape, block_mouse_buttons) =
            self.capture_flags(host_drawing_ui);

        if let Err(error) =
            clipboard::apply_commands(&self.ctx, window, &full_output.platform_output.commands)
        {
            api.log_str(&format!(
                "Could not copy text to the Windows clipboard: {error}"
            ));
        }
        let primitives = self
            .ctx
            .tessellate(full_output.shapes, full_output.pixels_per_point);
        let render_failed = self.renderer.as_mut().is_some_and(|renderer| {
            renderer
                .render(
                    full_output.pixels_per_point,
                    &full_output.textures_delta,
                    &primitives,
                )
                .is_err()
        });
        full_output.textures_delta.clear();
        if render_failed {
            let should_log = !self.logged_renderer_error;
            self.reset_renderer();
            if should_log {
                api.log(c"D3D12 egui frame render failed; resetting renderer.");
                self.logged_renderer_error = true;
            }
        } else {
            if let Some((mailbox, frame)) = inspection_mailbox.zip(inspection_frame) {
                self.inspector.finish(
                    mailbox,
                    &self.ctx,
                    frame,
                    full_output.platform_output.accesskit_update.take(),
                );
            }
            if crate::screenshot::peek_pending_include_ui() == Some(true)
                && let Some(req) = crate::screenshot::take_pending()
                && let Some(renderer) = self.renderer.as_mut()
            {
                let res = capture_renderer_png(renderer, &req.path);
                crate::screenshot::finish_pending(req.id, res);
            }
        }

        let has_active_wp =
            selected_waypoint_pos(&self.waypoints, self.selected_waypoint_id).is_some();
        let sanitized_cheats = next_cheats.sanitized();
        RenderOutcome {
            updated_cheats: (sanitized_cheats != cheats).then(|| sanitized_cheats.clone()),
            actions,
            wants_keyboard,
            block_escape,
            block_mouse_buttons,
            waypoint_beacon_active: (self.show_waypoint_ring && has_active_wp)
                || self.aim_laser_preview
                || self.aim_pick_on_screen
                || self.show_player_axes
                || self.show_partner_axes
                || sanitized_cheats.enemy_esp
                || sanitized_cheats.item_esp
                || sanitized_cheats.light_debug_overlay
                || (sanitized_cheats.terrain_support_visualize && sanitized_cheats.terrain_support),
            aim_preview_ray,
            analytics_active: self.display.any_mini_hud_enabled()
                || (window_visible && self.active_tab == CategoryTab::Stats),
        }
    }
}

struct ComApartment(std::marker::PhantomData<*mut ()>);

impl ComApartment {
    fn initialize(model: COINIT) -> windows::core::Result<Self> {
        unsafe { CoInitializeEx(None, model) }.ok()?;
        Ok(Self(std::marker::PhantomData))
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        // The guard is created after successful initialization on the calling thread.
        unsafe { CoUninitialize() };
    }
}

fn capture_renderer_png(
    renderer: &mut Dx12Renderer,
    path: &std::path::Path,
) -> Result<crate::screenshot::ScreenshotInfo, String> {
    let (w, h, row_pitch, format, raw) = renderer
        .capture_backbuffer()
        .map_err(|e| format!("D3D12 backbuffer readback failed: {e}"))?;
    crate::screenshot::save_raw_backbuffer_png(path, w, h, row_pitch, format, &raw)
}

pub(super) struct UiState<'a> {
    pub(super) body_shape_bones: &'a crate::game::body_shape::BoneCatalogs,
    pub(super) mesh_parts: &'a MeshPartsView,
    pub(super) partner_mesh_parts: &'a MeshPartsView,
    pub(super) player_outfit: Option<&'a PlayerOutfitView>,
    pub(super) partner_outfit: Option<&'a PlayerOutfitView>,
    pub(super) partner_motion_bank: Option<crate::game::PartnerMotionBankView>,
    pub(super) player_control: &'a crate::game::PlayerControlView,
    pub(super) motion_catalog: &'a MotionCatalogView,
    sound_player: &'a crate::sound::SoundPlayerView,
    pub(super) pack_view: &'a crate::pack::runtime::PackView,
    pack_previews: &'a mut pack_previews::PackPreviews,
    pack_path_picker: &'a mut pack_path_picker::PackPathPicker,
    window: windows::Win32::Foundation::HWND,
    pub(super) mesh_parts_popped_out: &'a mut bool,
    pub(super) motion_player_popped_out: &'a mut bool,
    sound_player_popped_out: &'a mut bool,
    pub(super) motion_favorites: &'a mut Vec<MotionFavorite>,
    pub(super) query: &'a mut String,
    pub(super) active_tab: &'a mut CategoryTab,
    pub(super) display: &'a mut DisplaySettings,
    pub(super) cheats: &'a mut CheatSettings,
    pub(super) actions: &'a mut ActionRequests,
    pub(super) ptas_input: &'a mut i32,
    pub(super) spinels_input: &'a mut i32,
    pub(super) clock_minutes_input: &'a mut i32,
    pub(super) save_count_input: &'a mut i32,
    pub(super) kill_count_input: &'a mut i32,
    pub(super) ap_input: &'a mut f32,
    pub(super) ip_input: &'a mut f32,
    pub(super) quick_save_slot_input: &'a mut i32,
    pub(super) teleport_input: &'a mut [f32; 3],
    pub(super) player_yaw_deg_input: &'a mut f32,
    pub(super) partner_teleport_input: &'a mut [f32; 3],
    pub(super) partner_yaw_deg_input: &'a mut f32,
    pub(super) motion_frame_input: &'a mut f32,
    pub(super) live_drag_pos: &'a mut bool,
    pub(super) partner_live_drag_pos: &'a mut bool,
    pub(super) waypoints: &'a mut Vec<WaypointEntry>,
    pub(super) selected_waypoint_id: &'a mut Option<u32>,
    pub(super) next_waypoint_id: &'a mut u32,
    pub(super) scenes: &'a mut Vec<SceneEntry>,
    pub(super) next_scene_id: &'a mut u32,
    pub(super) show_waypoint_ring: &'a mut bool,
    pub(super) show_all_waypoint_rings: &'a mut bool,
    pub(super) aim_laser_preview: &'a mut bool,
    pub(super) aim_pick_on_screen: &'a mut bool,
    pub(super) aim_allow_sky: &'a mut bool,
    pub(super) aim_target: &'a mut AimTargetKind,
    pub(super) aim_apply_clicked: &'a mut bool,
    pub(super) show_player_axes: &'a mut bool,
    pub(super) show_partner_axes: &'a mut bool,
    pub(super) highlighted_axis: &'a mut Option<usize>,
    pub(super) partner_highlighted_axis: &'a mut Option<usize>,
    pub(super) item_category: &'a mut ItemCategory,
    pub(super) item_search: &'a mut String,
    pub(super) item_qty_input: &'a mut i32,
    pub(super) custom_item_id_input: &'a mut i32,
    pub(super) save_clicked: &'a mut bool,
    pub(super) reset_clicked: &'a mut bool,
    pub(super) reload_clicked: &'a mut bool,
    pub(super) apply_font_clicked: &'a mut bool,
    pub(super) font_status: &'a FontLoadStatus,
    pub(super) capturing_hotkey: Option<HotkeySlot>,
    pub(super) bind_hotkey_slot: &'a mut Option<HotkeySlot>,
    pub(super) cancel_bind_clicked: &'a mut bool,
    pub(super) hotkey_warning: Option<(HotkeySlot, &'a str)>,
    pub(super) feedback: Option<&'static str>,
    telemetry: &'a mut TelemetryHistory,
}

fn draw_contents(
    ui: &mut Ui,
    close_clicked: &mut bool,
    state: &mut UiState<'_>,
    snapshot: Snapshot,
) {
    let palette = Palette::for_ui(ui);
    Frame::new()
        .fill(palette.chrome)
        .stroke(Stroke::new(1.0, palette.border))
        .inner_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            draw_title_bar(ui, close_clicked);
            draw_header(
                ui,
                snapshot.phase,
                &mut state.display.theme,
                &mut state.display.language,
            );
            draw_search_and_tabs(ui, state);
        });
    ui.add_space(4.0);

    let trimmed_query = state.query.trim().to_ascii_lowercase();
    let searching = !trimmed_query.is_empty();
    ui.ctx().data_mut(|d| {
        d.insert_temp(
            egui::Id::unique("trainer_search_query"),
            trimmed_query.clone(),
        );
    });

    let tab = *state.active_tab;
    if tab == CategoryTab::Debug {
        if crate::debug::draw(ui, state.display) {
            *state.save_clicked = true;
        }
        return;
    }
    if !searching && tab == CategoryTab::Settings {
        ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                draw_settings_tab(ui, state);
            });
        return;
    }
    if !searching && tab == CategoryTab::Stats {
        ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let active_wp = selected_waypoint_pos(state.waypoints, *state.selected_waypoint_id);
                draw_stats_tab(ui, state.telemetry, state.display, active_wp, snapshot);
            });
        return;
    }
    if !searching && tab == CategoryTab::Packs {
        let interactive = snapshot.phase != Phase::Incompatible;
        pack_manager::draw_tab(ui, state, interactive);
        return;
    }

    let interactive = snapshot.phase != Phase::Incompatible;
    let query = state.query.as_str();

    let lang_owned = i18n::lang_code(ui);
    let lang = lang_owned.as_str();
    let show_health = feature_score_loc(
        lang,
        tab,
        CategoryTab::Player,
        query,
        "player health hp keep full restore",
        "health",
    );
    let show_partner = feature_score_loc(
        lang,
        tab,
        CategoryTab::Player,
        query,
        "player partner ashley luis health hp god mode invincible no damage",
        "partner",
    );
    let show_partner_controls = feature_score_loc(
        lang,
        tab,
        CategoryTab::Player,
        query,
        "player partner ashley luis spawn summon control outfit costume freeze position x y z axis live drag axes animation pose step speed size scale ignore enemies kidnap rescue yaw rotation face camera beside swap each other teleport dirty wet",
        "partner",
    );
    let show_god_speed = feature_score_loc(
        lang,
        tab,
        CategoryTab::Player,
        query,
        "player god mode invincible no damage move speed run walk multiplier mayhem size scale tiny giant no stagger super armor anti grab parry perfect auto parry dodge evade melee on demand kick knife stomp instant stagger",
        "god",
    );
    let show_visibility_stealth = feature_score_loc(
        lang,
        tab,
        CategoryTab::Player,
        query,
        "player partner invisible hide model outfit costume apparel visibility stealth undetectable enemy aggro holster equipped weapon gun dirty clean wet physics hair cloth chain mesh parts jacket injured danger pose lookat look at eyes head skeleton proportions body shape bodyslide shoulder width torso arm leg motion bank action voice character voice languages dialogue 声音 语音 语言 对白 sbnk leon ada ashley luis cha8 animation",
        "visibility",
    );
    let show_teleport = feature_score_loc(
        lang,
        tab,
        CategoryTab::Player,
        query,
        "player coords coordinates position teleport warp noclip fly wallhack terrain support visualize slabs stairs aim raycast blink dash live drag axes partner ashley swap to partner freeze x y z axis animation pose motion frame scrub bank step time scale all characters yaw rotation face camera",
        "teleport",
    );
    let show_waypoint = feature_score_loc(
        lang,
        tab,
        CategoryTab::Player,
        query,
        "player partner waypoint marker beacon 3d ring save teleport add list",
        "waypoint",
    );
    let show_scenes = feature_score_loc(
        lang,
        tab,
        CategoryTab::Player,
        query,
        "player partner scene preset bind waypoint apply capture",
        "scenes",
    );
    let show_ammo = feature_score_loc(
        lang,
        tab,
        CategoryTab::Weapon,
        query,
        "weapon gun magazine refill keep full infinite ammo",
        "ammo",
    );
    let show_weapon_feel = feature_score_loc(
        lang,
        tab,
        CategoryTab::Weapon,
        query,
        "weapon gun recoil no recoil crosshair reticle focus fit spread laser fire rate shooting speed rapid full auto reload speed damage multiplier penetration piercing critical headshot magazine capacity",
        "weapon_feel",
    );
    let show_durability = feature_score_loc(
        lang,
        tab,
        CategoryTab::Inventory,
        query,
        "inventory knife melee durability repair infinite durability",
        "durability",
    );
    let show_vest = feature_score_loc(
        lang,
        tab,
        CategoryTab::Inventory,
        query,
        "inventory armor vest durability repair infinite vest",
        "vest",
    );
    let show_items = feature_score_loc(
        lang,
        tab,
        CategoryTab::Inventory,
        query,
        "inventory infinite items grenades ammo herbs resources item esp upgrade all exclusive weapons merchant shop free crafting attache case xxl charms unlock refill stacks",
        "items",
    );
    let show_currency = feature_score_loc(
        lang,
        tab,
        CategoryTab::Inventory,
        query,
        "inventory pesetas ptas money spinels shop currency",
        "currency",
    );
    let show_item_adder = feature_score_loc(
        lang,
        tab,
        CategoryTab::Inventory,
        query,
        "inventory item adder spawner give remove delete weapon gun knife ammo herb spray grenade gunpowder rocket launcher",
        "item_adder",
    );
    let show_game_speed = feature_score_loc(
        lang,
        tab,
        CategoryTab::World,
        query,
        "world game speed time scale global speed slow fast",
        "game_speed",
    );
    let show_enemies = feature_score_loc(
        lang,
        tab,
        CategoryTab::World,
        query,
        "world enemy enemies spawn spawner zealot armadura esp health bar wallhack one hit kill instant kill freeze enemies speed scale hp modifier invisible move to player kind filter",
        "enemies",
    );
    let show_progression = feature_score_loc(
        lang,
        tab,
        CategoryTab::World,
        query,
        "world s+ rank campaign clock play time freeze timer save count difficulty assisted standard hardcore professional game rank da dynamic difficulty action point item point kill count",
        "progression",
    );
    let show_utilities = feature_score_loc(
        lang,
        tab,
        CategoryTab::World,
        query,
        "world quick save auto save autosave professional skip cutscenes comms radio wireless call timeline flashlight light hide ui hud blackout pause menu screenshot",
        "utilities",
    );
    let show_mercenaries = feature_score_loc(
        lang,
        tab,
        CategoryTab::World,
        query,
        "world mercenaries merc timer time left spent score combo max mayhem bullet rush gauge kills",
        "mercenaries",
    );
    let show_camera = feature_score_loc(
        lang,
        tab,
        CategoryTab::World,
        query,
        "world camera fov field of view multiplier offset distance shoulder aiming always same third person rifle aim scope laser beam color rainbow sight",
        "camera",
    );
    let show_free_cam = feature_score_loc(
        lang,
        tab,
        CategoryTab::World,
        query,
        "world camera free cam freecam fly photo mode lock freeze roll teleport speed sens",
        "freecam",
    );
    let show_lighting = feature_score_loc(
        lang,
        tab,
        CategoryTab::World,
        query,
        "world light lighting exposure ev contrast vignette brightness tonemap flashlight backlight tint range cone darkroom sun directional studio point spot place spawn debug shadow coarseness distance lantern moon star",
        "lighting",
    );
    let show_extra_points = feature_score_loc(
        lang,
        tab,
        CategoryTab::Misc,
        query,
        "misc extra content shop points cp bonus unlock challenge record config json",
        "misc",
    );
    let show_minigame_helpers = feature_score_loc(
        lang,
        tab,
        CategoryTab::Misc,
        query,
        "misc gameplay minigame helpers loot vacuum drop item reload checkpoint vehicle god mode boat minecart jet ski shooting range gallery timer score cutscene freecam",
        "minigame_helpers",
    );
    let show_sound_player = feature_score_loc(
        lang,
        tab,
        CategoryTab::Misc,
        query,
        "sound audio sfx sound player play preview rescan wwise voice weapon menu cursor confirm attaché case 音效",
        "sound",
    );
    let show_stats_in_search = searching
        && matches_query(
            query,
            "stats telemetry mini hud fps frame time da dynamic difficulty dps hp radar rotate north up trail",
        );
    let show_settings_in_search = searching
        && matches_query(
            query,
            "settings hotkey toggle sound audio cue scale font family segoe yahei consolas custom opacity config json save reload reset",
        );

    let mut scored_cards: Vec<(u32, String, FeatureCard)> = [
        (show_health, FeatureCard::Health),
        (show_partner, FeatureCard::PartnerHealth),
        (show_partner_controls, FeatureCard::PartnerControls),
        (show_god_speed, FeatureCard::GodSpeed),
        (show_visibility_stealth, FeatureCard::VisibilityStealth),
        (show_teleport, FeatureCard::Teleport),
        (show_waypoint, FeatureCard::Waypoints),
        (show_scenes, FeatureCard::Scenes),
        (show_ammo, FeatureCard::Ammo),
        (show_weapon_feel, FeatureCard::WeaponFeel),
        (show_durability, FeatureCard::Durability),
        (show_vest, FeatureCard::Vest),
        (show_items, FeatureCard::Items),
        (show_currency, FeatureCard::Currency),
        (show_item_adder, FeatureCard::ItemAdder),
        (show_game_speed, FeatureCard::GameSpeed),
        (show_enemies, FeatureCard::Enemies),
        (show_camera, FeatureCard::Camera),
        (show_free_cam, FeatureCard::FreeCam),
        (show_lighting, FeatureCard::Lighting),
        (show_progression, FeatureCard::Progression),
        (show_utilities, FeatureCard::Utilities),
        (show_mercenaries, FeatureCard::Mercenaries),
        (show_extra_points, FeatureCard::ExtraPoints),
        (show_minigame_helpers, FeatureCard::MinigameHelpers),
        (show_sound_player, FeatureCard::SoundPlayer),
    ]
    .into_iter()
    .filter_map(|(hit, card)| hit.map(|(s, r)| (s, r, card)))
    .collect();
    if searching {
        // Stable sort keeps natural category order for ties while floating best matches to top.
        scored_cards.sort_by_key(|a| std::cmp::Reverse(a.0));
    }
    let card_reasons: std::collections::HashMap<FeatureCard, String> = scored_cards
        .iter()
        .map(|(_, reason, card)| (*card, reason.clone()))
        .collect();
    let cards: Vec<FeatureCard> = scored_cards.into_iter().map(|(_, _, card)| card).collect();

    if searching {
        let total_matches = cards.len()
            + usize::from(show_stats_in_search)
            + usize::from(show_settings_in_search);
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!(
                    "Searching all categories for \"{}\" ({total_matches})",
                    state.query.trim()
                ))
                .small()
                .color(palette.amber),
            );
        });
        ui.add_space(4.0);
    }

    ScrollArea::both()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if cards.is_empty() && !show_stats_in_search && !show_settings_in_search {
                ui.label("No matching controls.");
                return;
            }

            let column_count = masonry::column_count(ui, cards.len());
            if column_count == 1 {
                let show_sections = tab == CategoryTab::All || searching;
                let mut prev_section = None;
                for &card in &cards {
                    if show_sections && prev_section != Some(card.section()) {
                        draw_section_header(ui, card.section(), prev_section.is_some());
                        prev_section = Some(card.section());
                    }
                    let reason = if searching {
                        card_reasons.get(&card).cloned().unwrap_or_default()
                    } else {
                        String::new()
                    };
                    set_active_match_reason(ui, reason);
                    masonry::card_scope(ui, card, |ui| card.draw(ui, state, snapshot, interactive));
                    set_active_match_reason(ui, String::new());
                }
            } else {
                masonry::show(ui, column_count, &cards, |ui, card| {
                    let reason = if searching {
                        card_reasons.get(&card).cloned().unwrap_or_default()
                    } else {
                        String::new()
                    };
                    set_active_match_reason(ui, reason);
                    card.draw(ui, state, snapshot, interactive);
                    set_active_match_reason(ui, String::new());
                });
            }

            let mut has_prev_section = !cards.is_empty();

            if show_stats_in_search {
                draw_section_header(ui, "STATS", has_prev_section);
                has_prev_section = true;
                let active_wp = selected_waypoint_pos(state.waypoints, *state.selected_waypoint_id);
                draw_stats_tab(ui, state.telemetry, state.display, active_wp, snapshot);
            }

            if show_settings_in_search {
                draw_section_header(ui, "SETTINGS", has_prev_section);
                draw_settings_tab(ui, state);
            }
        });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum FeatureCard {
    Health,
    PartnerHealth,
    PartnerControls,
    GodSpeed,
    VisibilityStealth,
    Teleport,
    Waypoints,
    Scenes,
    Ammo,
    WeaponFeel,
    Durability,
    Vest,
    Items,
    Currency,
    ItemAdder,
    GameSpeed,
    Enemies,
    Camera,
    FreeCam,
    Lighting,
    Progression,
    Utilities,
    Mercenaries,
    ExtraPoints,
    MinigameHelpers,
    SoundPlayer,
}

impl FeatureCard {
    fn section(self) -> &'static str {
        match self {
            Self::Health
            | Self::PartnerHealth
            | Self::PartnerControls
            | Self::GodSpeed
            | Self::VisibilityStealth
            | Self::Teleport
            | Self::Waypoints
            | Self::Scenes => "PLAYER",
            Self::Ammo | Self::WeaponFeel => "WEAPON",
            Self::Durability | Self::Vest | Self::Items | Self::Currency | Self::ItemAdder => {
                "INVENTORY"
            }
            Self::GameSpeed
            | Self::Enemies
            | Self::Camera
            | Self::FreeCam
            | Self::Lighting
            | Self::Progression
            | Self::Utilities
            | Self::Mercenaries => "WORLD",
            Self::ExtraPoints | Self::MinigameHelpers | Self::SoundPlayer => "MISC",
        }
    }

    fn draw(self, ui: &mut Ui, state: &mut UiState<'_>, snapshot: Snapshot, interactive: bool) {
        let caps = snapshot.capabilities;
        match self {
            Self::Health => {
                let locked = state.cheats.keep_health_full || state.cheats.god_mode;
                let restore_hotkey = MeterHotkey {
                    slot: HotkeySlot::RestoreHealth,
                    vk: &mut state.display.restore_health_key,
                    capturing: state.capturing_hotkey,
                    bind_slot: state.bind_hotkey_slot,
                    cancel_bind: state.cancel_bind_clicked,
                    warning: state.hotkey_warning,
                };
                draw_meter_card(
                    ui,
                    CategoryTab::Player,
                    "HEALTH",
                    "Keep health full",
                    snapshot.health,
                    1,
                    locked,
                    &mut state.cheats.keep_health_full,
                    &mut state.actions.set_health,
                    interactive,
                    Some((
                        "Restore full health",
                        &mut state.actions.restore_full_health,
                    )),
                    Some(restore_hotkey),
                );
            }
            Self::PartnerHealth => {
                let locked = state.cheats.partner_god_mode;
                draw_meter_card(
                    ui,
                    CategoryTab::Player,
                    "PARTNER (ASHLEY & LUIS)",
                    "Partner God mode (Invincible + Keep health full)",
                    snapshot.partner_health,
                    1,
                    locked,
                    &mut state.cheats.partner_god_mode,
                    &mut state.actions.set_partner_health,
                    interactive && caps.partner_health,
                    None,
                    None,
                );
            }
            Self::PartnerControls => draw_partner_controls_card(ui, state, snapshot, interactive),
            Self::GodSpeed => draw_god_and_move_speed_card(ui, state, snapshot, interactive),
            Self::VisibilityStealth => {
                draw_visibility_stealth_card(ui, state, snapshot, interactive)
            }
            Self::Teleport => draw_teleport_card(ui, state, snapshot, interactive),
            Self::Waypoints => draw_waypoints_card(ui, state, snapshot, interactive),
            Self::Scenes => draw_scenes_card(ui, state, snapshot, interactive),
            Self::Ammo => {
                let locked = state.cheats.infinite_ammo;
                draw_meter_card(
                    ui,
                    CategoryTab::Weapon,
                    "MAGAZINE",
                    "Keep magazine full",
                    snapshot.ammo,
                    0,
                    locked,
                    &mut state.cheats.infinite_ammo,
                    &mut state.actions.set_ammo,
                    interactive,
                    Some(("Refill magazine", &mut state.actions.refill_ammo)),
                    None,
                );
            }
            Self::WeaponFeel => draw_weapon_feel_card(ui, state, snapshot, interactive),
            Self::Durability => {
                let locked = state.cheats.infinite_durability;
                draw_meter_card(
                    ui,
                    CategoryTab::Inventory,
                    "DURABILITY (KNIVES)",
                    "Infinite durability",
                    snapshot.knife_durability,
                    0,
                    locked,
                    &mut state.cheats.infinite_durability,
                    &mut state.actions.set_durability,
                    interactive && caps.durability,
                    Some(("Repair knives", &mut state.actions.repair_durability)),
                    None,
                );
            }
            Self::Vest => {
                let locked = state.cheats.infinite_vest;
                draw_meter_card(
                    ui,
                    CategoryTab::Inventory,
                    "BODY ARMOR (VEST)",
                    "Infinite vest",
                    snapshot.armor_durability,
                    0,
                    locked,
                    &mut state.cheats.infinite_vest,
                    &mut state.actions.set_vest,
                    interactive && caps.vest,
                    Some(("Repair vest", &mut state.actions.repair_vest)),
                    None,
                );
            }
            Self::Items => draw_items_card(ui, state, snapshot, interactive),
            Self::Currency => draw_currency_card(ui, state, snapshot, interactive),
            Self::ItemAdder => draw_item_adder_card(ui, state, snapshot, interactive),
            Self::GameSpeed => draw_game_speed_card(ui, state, snapshot, interactive),
            Self::Enemies => draw_enemies_card(ui, state, snapshot, interactive),
            Self::Camera => draw_camera_card(ui, state, snapshot, interactive),
            Self::FreeCam => draw_free_cam_card(ui, state, snapshot, interactive),
            Self::Lighting => draw_lighting_card(ui, state, snapshot, interactive),
            Self::Progression => draw_progression_card(ui, state, snapshot, interactive),
            Self::Utilities => draw_utilities_card(ui, state, snapshot, interactive),
            Self::Mercenaries => draw_mercenaries_card(ui, state, snapshot, interactive),
            Self::ExtraPoints => draw_misc_card(ui, state, snapshot, interactive),
            Self::MinigameHelpers => draw_minigame_helpers_card(ui, state, snapshot, interactive),
            Self::SoundPlayer => {
                CategoryTab::Misc.card(ui, "SOUND PLAYER", |ui| {
                    if *state.sound_player_popped_out {
                        ui.label("Open in a separate window");
                    } else {
                        if ui.button("Pop out").clicked() {
                            *state.sound_player_popped_out = true;
                        }
                        sound_player::draw(ui, state.sound_player, state.actions);
                    }
                });
            }
        }
    }
}

fn current_unix_secs() -> Option<i64> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
}

fn format_relative_age(age_secs: i64) -> String {
    if age_secs < 5 {
        return "just now".to_owned();
    }
    if age_secs < 60 {
        return format!("{age_secs}s ago");
    }
    let mins = age_secs / 60;
    if mins < 60 {
        return format!("{mins}m ago");
    }
    let hours = mins / 60;
    if hours < 24 {
        return format!("{hours}h ago");
    }
    let days = hours / 24;
    format!("{days}d ago")
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix =
        |x: u8, y: u8| -> u8 { ((f32::from(x) * (1.0 - t)) + (f32::from(y) * t)).round() as u8 };
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

fn build_freshness_visual(age_secs: i64) -> (Color32, f32) {
    let age = age_secs.max(0) as f32;
    let effective_age = (age - 60.0).max(0.0);
    let max_age = (7 * 24 * 3600) as f32;
    let decay = (1.0 + effective_age / 60.0).ln() / (1.0 + max_age / 60.0).ln();
    let ratio = (1.0 - decay).clamp(0.12, 1.0);

    let fresh = Color32::from_rgb(72, 224, 168);
    let recent = Color32::from_rgb(88, 196, 240);
    let warm = Color32::from_rgb(235, 190, 95);
    let stale = Color32::from_rgb(140, 150, 165);

    let color = if age <= 300.0 {
        lerp_color(fresh, recent, age / 300.0)
    } else if age <= 7200.0 {
        lerp_color(recent, warm, (age - 300.0) / (7200.0 - 300.0))
    } else if age <= 86400.0 {
        lerp_color(warm, stale, (age - 7200.0) / (86400.0 - 7200.0))
    } else {
        stale
    };
    (color, ratio)
}

fn draw_build_badge(ui: &mut Ui) {
    let (loaded_ts, loaded_date) = loaded_at();
    let age_secs = loaded_ts.and_then(|ts| current_unix_secs().map(|now| now.saturating_sub(ts)));

    let toggle_id = ui.make_persistent_id("re4r_build_date_absolute");
    let mut show_absolute = ui
        .ctx()
        .data_mut(|d| *d.get_persisted_mut_or_default::<bool>(toggle_id));

    let relative_label = age_secs.map(format_relative_age);
    let label_text = match (&relative_label, show_absolute) {
        (Some(rel), false) => format!("Loaded {rel}"),
        _ => format!("Loaded {loaded_date}"),
    };
    let palette = Palette::for_ui(ui);
    let (accent, ratio) = age_secs
        .map(build_freshness_visual)
        .unwrap_or((palette.muted, 0.35));

    let font_id = TextStyle::Small.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(label_text, font_id, palette.text);
    let pad = Vec2::new(7.0, 2.0);
    let desired = galley.size() + pad * 2.0;
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());

    if response.clicked() {
        show_absolute = !show_absolute;
        ui.ctx()
            .data_mut(|d| d.insert_persisted(toggle_id, show_absolute));
    }

    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let radius = CornerRadius::ZERO;
        let painter = ui.painter();
        let bg_alpha = if hovered { 64 } else { 38 };
        painter.rect_filled(
            rect,
            radius,
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), bg_alpha),
        );
        let bar_h = 2.0;
        let bar_rect = Rect::from_min_max(
            Pos2::new(rect.min.x + 2.0, rect.max.y - bar_h),
            Pos2::new(
                (rect.min.x + 2.0 + (rect.width() - 4.0) * ratio).min(rect.max.x - 2.0),
                rect.max.y,
            ),
        );
        painter.rect_filled(
            bar_rect,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 200),
        );
        let border_alpha = if hovered { 0.85 } else { 0.45 };
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, accent.gamma_multiply(border_alpha)),
            StrokeKind::Inside,
        );
        let text_pos = Pos2::new(rect.min.x + pad.x, rect.center().y - galley.size().y * 0.5);
        painter.galley(text_pos, galley, accent);
    }

    let hover_tip = match (&relative_label, show_absolute) {
        (Some(_), false) => {
            format!("Loaded {loaded_date}\nBuild {BUILD_DATE}\nClick to show absolute time")
        }
        (Some(rel), true) => {
            format!("Loaded {rel}\nBuild {BUILD_DATE}\nClick to show relative time")
        }
        (None, _) => format!("Loaded {loaded_date}\nBuild {BUILD_DATE}"),
    };
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(hover_tip);
}

fn draw_title_bar(ui: &mut Ui, close_clicked: &mut bool) {
    let palette = Palette::for_ui(ui);
    ui.horizontal(|ui| {
        let (accent, _) = ui.allocate_exact_size(Vec2::new(3.0, 14.0), egui::Sense::hover());
        ui.painter()
            .rect_filled(accent, CornerRadius::ZERO, palette.blue);
        ui.label(
            RichText::new("Rustic Trainer")
                .strong()
                .color(palette.bright),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(Button::new(RichText::new("×").strong()).frame(false))
                .on_hover_text("Close")
                .clicked()
            {
                *close_clicked = true;
            }
        });
    });
    ui.add_space(2.0);
    ui.separator();
    ui.add_space(2.0);
}

fn draw_header(ui: &mut Ui, phase: Phase, theme: &mut UiTheme, language: &mut String) {
    let palette = Palette::for_ui(ui);
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(format!("v{PLUGIN_VERSION}"))
                .small()
                .color(palette.muted),
        );
        draw_build_badge(ui);
        let (label, color, fill, border) = match phase {
            Phase::Starting => (
                i18n::t(ui, "Connecting to runtime..."),
                palette.amber,
                palette.badge,
                palette.border,
            ),
            Phase::Waiting => (
                i18n::t(ui, "Waiting for playable character"),
                palette.amber,
                palette.badge,
                palette.border,
            ),
            Phase::Ready => (
                i18n::t(ui, "Player connected"),
                palette.green,
                palette.ready_fill,
                palette.ready_border,
            ),
            Phase::Incompatible => (
                i18n::t(ui, "Game SDK mismatch (see REFramework log)"),
                palette.red,
                palette.badge,
                palette.border,
            ),
        };
        Frame::new()
            .fill(fill)
            .stroke(Stroke::new(1.0, border))
            .inner_margin(Margin::symmetric(6, 2))
            .show(ui, |ui| ui.label(RichText::new(label).small().color(color)));

        let (next, label) = match *theme {
            UiTheme::Light => (
                UiTheme::Dark,
                format!("{} {}", egui_phosphor::regular::MOON, i18n::t(ui, "Dark")),
            ),
            UiTheme::Dark => (
                UiTheme::Light,
                format!("{} {}", egui_phosphor::regular::SUN, i18n::t(ui, "Light")),
            ),
        };
        if ui
            .button(label)
            .on_hover_text(i18n::t(ui, "Switch appearance"))
            .clicked()
        {
            *theme = next;
        }
        egui::ComboBox::from_id_salt("header_language")
            .selected_text(format!(
                "{} {}",
                egui_phosphor::regular::TRANSLATE,
                i18n::short_label_for(language)
            ))
            .width(82.0)
            .show_ui(ui, |ui| {
                for opt in i18n::language_options() {
                    if ui
                        .selectable_value(language, opt.code.clone(), opt.name)
                        .clicked()
                    {
                        i18n::set_lang(ui.ctx(), language);
                    }
                }
                ui.separator();
                let copied_id = ui.make_persistent_id("header_translate_prompt_copied");
                let copied_at = ui.ctx().data(|d| d.get_temp::<f64>(copied_id));
                let now = ui.ctx().input(|i| i.time);
                let recently_copied = copied_at.is_some_and(|t| now - t < 2.0);
                let prompt_label = if recently_copied {
                    i18n::t(ui, "Copied translation prompt")
                } else {
                    i18n::t(ui, "Copy AI translation prompt")
                };
                if ui.button(prompt_label).clicked() {
                    let prompt = i18n::export_template_and_prompt(language);
                    ui.ctx().copy_text(prompt);
                    ui.ctx().data_mut(|d| d.insert_temp(copied_id, now));
                    i18n::refresh_locales();
                }
            })
            .response
            .on_hover_text(i18n::t(ui, "Switch language"));
    });
    ui.add_space(4.0);
}

pub(super) fn draw_inline_hotkey_control(
    ui: &mut Ui,
    slot: HotkeySlot,
    key_value: &mut u16,
    allow_clear: bool,
    capturing: Option<HotkeySlot>,
    bind_slot: &mut Option<HotkeySlot>,
    cancel_bind: &mut bool,
) {
    let palette = Palette::for_ui(ui);
    let is_capturing_this = capturing == Some(slot);
    if is_capturing_this {
        let resp = ui
            .add(
                egui::Button::new(RichText::new(i18n::t(ui, "Press key...")).color(palette.amber))
                    .stroke(Stroke::new(1.0, palette.amber)),
            )
            .on_hover_text(i18n::t(
                ui,
                "Press any key to bind, or Esc / click to cancel",
            ));
        if resp.clicked() {
            *cancel_bind = true;
        }
    } else if *key_value == UNBOUND_HOTKEY {
        let resp = ui
            .add(egui::Button::new(
                RichText::new(i18n::t(ui, "Bind"))
                    .small()
                    .color(palette.muted),
            ))
            .on_hover_text("Click to bind a hotkey");
        if resp.clicked() {
            *bind_slot = Some(slot);
        }
    } else {
        let resp = ui
            .add(egui::Button::new(
                RichText::new(vk_label(*key_value))
                    .strong()
                    .color(palette.green),
            ))
            .on_hover_text("Click to rebind hotkey");
        if resp.clicked() {
            *bind_slot = Some(slot);
        }
        if allow_clear
            && ui
                .add(egui::Button::new(
                    RichText::new("x").small().color(palette.red),
                ))
                .on_hover_text("Clear hotkey")
                .clicked()
        {
            *key_value = UNBOUND_HOTKEY;
        }
    }
}

pub(super) fn draw_hotkey_warning(
    ui: &mut Ui,
    warning: Option<(HotkeySlot, &str)>,
    slots: &[HotkeySlot],
) {
    if let Some((slot, msg)) = warning
        && slots.contains(&slot)
    {
        ui.add_space(3.0);
        ui.label(
            RichText::new(format!("Conflict: {msg}"))
                .small()
                .color(Palette::for_ui(ui).orange),
        );
    }
}

pub(super) fn draw_speed_control(
    ui: &mut Ui,
    label: &str,
    value: &mut f32,
    live_note: Option<&str>,
    enabled: bool,
) {
    ui.add_enabled_ui(enabled, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(hl(ui, label));
            ui.add(
                Slider::new(value, MIN_SPEED..=MAX_SPEED)
                    .step_by(0.05)
                    .fixed_decimals(2)
                    .suffix("x")
                    .themed(),
            );
            if (*value - DEFAULT_SPEED).abs() > 0.01 && ui.button("1.0x").clicked() {
                *value = DEFAULT_SPEED;
            }
            if let Some(note) = live_note {
                ui.label(RichText::new(note).small().color(Palette::for_ui(ui).muted));
            }
        });
    });
}

pub(super) fn draw_section_header(ui: &mut Ui, title: &str, add_top_space: bool) {
    if add_top_space {
        ui.add_space(4.0);
    }
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(title)
                .small()
                .strong()
                .color(Palette::for_ui(ui).muted),
        );
        ui.separator();
    });
    ui.add_space(2.0);
}

fn active_match_reason(ui: &Ui) -> String {
    ui.ctx()
        .data(|d| d.get_temp::<String>(egui::Id::unique("trainer_card_match_reason")))
        .unwrap_or_default()
}

fn set_active_match_reason(ui: &Ui, reason: String) {
    ui.ctx().data_mut(|d| {
        d.insert_temp(egui::Id::unique("trainer_card_match_reason"), reason);
    });
}

pub(super) fn active_search_query(ui: &Ui) -> String {
    ui.ctx()
        .data(|d| d.get_temp::<String>(egui::Id::unique("trainer_search_query")))
        .unwrap_or_default()
}

pub(super) fn build_highlighted_job(
    text: &str,
    query_lower: &str,
    base_color: Color32,
    font_id: FontId,
) -> Option<LayoutJob> {
    if query_lower.is_empty() {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    let ranges = find_highlight_ranges(&lower, text.len(), query_lower);
    if ranges.is_empty() {
        return None;
    }
    let base_fmt = TextFormat {
        font_id: font_id.clone(),
        color: base_color,
        ..Default::default()
    };
    let hl_fmt = TextFormat {
        font_id,
        color: Color32::from_rgb(18, 22, 28),
        background: Color32::from_rgb(250, 210, 85),
        ..Default::default()
    };
    let mut job = LayoutJob::default();
    let mut cursor = 0usize;
    for (start, end) in ranges {
        if start < cursor {
            continue;
        }
        if start > cursor {
            job.append(&text[cursor..start], 0.0, base_fmt.clone());
        }
        job.append(&text[start..end], 0.0, hl_fmt.clone());
        cursor = end;
    }
    if cursor < text.len() {
        job.append(&text[cursor..], 0.0, base_fmt);
    }
    Some(job)
}

fn find_highlight_ranges(lower: &str, orig_len: usize, query_lower: &str) -> Vec<(usize, usize)> {
    if lower.len() != orig_len {
        return Vec::new();
    }
    let mut ranges = Vec::new();
    let mut cursor = 0usize;
    while let Some(pos) = lower[cursor..].find(query_lower) {
        let start = cursor + pos;
        let end = start + query_lower.len();
        ranges.push((start, end));
        cursor = end;
    }
    if !ranges.is_empty() {
        return ranges;
    }
    // Compact fallback: ignore spaces/hyphens/underscores so "freecam" highlights "Free Cam"
    // and "autosave" highlights "Auto-save".
    let q_compact: Vec<char> = query_lower
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    if q_compact.is_empty() {
        return Vec::new();
    }
    let mut t_chars = Vec::new();
    let mut t_spans = Vec::new();
    for (byte_idx, ch) in lower.char_indices() {
        if ch.is_alphanumeric() {
            t_chars.push(ch);
            t_spans.push((byte_idx, byte_idx + ch.len_utf8()));
        }
    }
    if t_chars.len() < q_compact.len() {
        return Vec::new();
    }
    let mut i = 0usize;
    while i + q_compact.len() <= t_chars.len() {
        if t_chars[i..i + q_compact.len()] == q_compact[..] {
            let start = t_spans[i].0;
            let end = t_spans[i + q_compact.len() - 1].1;
            ranges.push((start, end));
            i += q_compact.len();
        } else {
            i += 1;
        }
    }
    if !ranges.is_empty() {
        return ranges;
    }
    // Fuzzy fallback: highlight matched letters on single words (e.g. "freecm" -> "FreeCam")
    // or a 1-typo word/pair span (e.g. "freecan" -> "FreeCam" / "Free Cam").
    let q_bytes = q_compact
        .iter()
        .filter(|c| c.is_ascii())
        .map(|c| *c as u8)
        .collect::<Vec<_>>();
    if q_bytes.len() < 3 || q_bytes.len() != q_compact.len() {
        return Vec::new();
    }
    let mut word_spans: Vec<(usize, usize, &[u8])> = Vec::new();
    let mut start_opt: Option<usize> = None;
    for (idx, b) in lower.bytes().enumerate() {
        if b.is_ascii_alphanumeric() {
            start_opt.get_or_insert(idx);
        } else if let Some(s) = start_opt.take() {
            word_spans.push((s, idx, &lower.as_bytes()[s..idx]));
        }
    }
    if let Some(s) = start_opt {
        word_spans.push((s, lower.len(), &lower.as_bytes()[s..]));
    }
    let q_str = String::from_utf8_lossy(&q_bytes);
    // 1. Single-word subsequence highlight (exact matched characters).
    for &(ws, _we, wb) in &word_spans {
        if q_bytes.len() * 2 >= wb.len()
            && q_bytes[0] == wb.first().copied().unwrap_or_default()
            && let Some(hit_indices) = subsequence_indices(&q_bytes, wb)
        {
            for rel in hit_indices {
                ranges.push((ws + rel, ws + rel + 1));
            }
            return ranges;
        }
    }
    // 2. Single-word typo highlight.
    for &(ws, we, wb) in &word_spans {
        if typo_distance_score(&q_str, &String::from_utf8_lossy(wb), true).is_some() {
            ranges.push((ws, we));
            return ranges;
        }
    }
    // 3. Joined 2-word subsequence/typo highlight (e.g. "freecm" -> "Free Cam", "freecem" -> "Free Cam").
    for pair in word_spans.windows(2) {
        let gap = &lower.as_bytes()[pair[0].1..pair[1].0];
        if !gap.iter().all(|b| *b == b' ' || *b == b'-' || *b == b'_') {
            continue;
        }
        let mut joined = Vec::with_capacity(pair[0].2.len() + pair[1].2.len());
        joined.extend_from_slice(pair[0].2);
        joined.extend_from_slice(pair[1].2);
        let first_len = pair[0].2.len();
        if q_bytes.len() * 2 >= joined.len()
            && q_bytes[0] == joined[0]
            && let Some(hit_indices) = subsequence_indices(&q_bytes, &joined)
        {
            for rel in hit_indices {
                let abs = if rel < first_len {
                    pair[0].0 + rel
                } else {
                    pair[1].0 + (rel - first_len)
                };
                ranges.push((abs, abs + 1));
            }
            return ranges;
        }
        let joined_str = String::from_utf8_lossy(&joined);
        if typo_distance_score(&q_str, &joined_str, false).is_some() {
            ranges.push((pair[0].0, pair[1].1));
            return ranges;
        }
        if q_bytes.len() >= 5
            && joined.len() > q_bytes.len()
            && damerau_levenshtein(&q_bytes, &joined[..q_bytes.len()]) <= 1
        {
            let second_take = q_bytes.len().saturating_sub(first_len);
            let end = if second_take == 0 {
                pair[0].0 + q_bytes.len()
            } else {
                pair[1].0 + second_take.min(pair[1].2.len())
            };
            ranges.push((pair[0].0, end));
            return ranges;
        }
    }
    ranges
}

fn subsequence_indices(needle: &[u8], haystack: &[u8]) -> Option<Vec<usize>> {
    let mut out = Vec::with_capacity(needle.len());
    let mut ni = 0usize;
    for (hi, &b) in haystack.iter().enumerate() {
        if ni < needle.len() && b == needle[ni] {
            out.push(hi);
            ni += 1;
        }
    }
    (ni == needle.len()).then_some(out)
}

pub(super) fn hl(ui: &Ui, text: &str) -> WidgetText {
    let text = i18n::tr(&i18n::lang_code(ui), text);
    let query = active_search_query(ui);
    if query.is_empty() {
        return WidgetText::from(text);
    }
    let font_id = TextStyle::Body.resolve(ui.style());
    match build_highlighted_job(&text, &query, ui.visuals().text_color(), font_id) {
        Some(job) => WidgetText::from(job),
        None => WidgetText::from(text),
    }
}

/// Highlights `text` normally when `query` matches it directly, or highlights the whole label
/// when `query` matches one of its hidden semantic `aliases` (e.g. "spawn" -> "Studio Lights").
pub(super) fn hl_alias(ui: &Ui, text: &str, aliases: &[&str]) -> WidgetText {
    let text = i18n::tr(&i18n::lang_code(ui), text);
    let query = active_search_query(ui);
    if query.is_empty() {
        return WidgetText::from(text);
    }
    let font_id = TextStyle::Body.resolve(ui.style());
    if let Some(job) = build_highlighted_job(&text, &query, ui.visuals().text_color(), font_id.clone())
    {
        return WidgetText::from(job);
    }
    if aliases.iter().any(|alias| matches_query(&query, alias)) {
        let mut job = LayoutJob::default();
        job.append(
            &text,
            0.0,
            TextFormat {
                font_id,
                color: Color32::from_rgb(18, 22, 28),
                background: Color32::from_rgb(250, 210, 85),
                ..Default::default()
            },
        );
        return WidgetText::from(job);
    }
    WidgetText::from(text)
}

fn draw_card(
    ui: &mut Ui,
    category: CategoryTab,
    heading: &str,
    badge: Option<&str>,
    add_contents: impl FnOnce(&mut Ui),
) {
    let heading = i18n::tr(&i18n::lang_code(ui), heading);
    let palette = Palette::for_ui(ui);
    let query = active_search_query(ui);
    let border = if query.is_empty() {
        palette.border
    } else {
        palette.amber
    };
    Frame::new()
        .fill(palette.card)
        .stroke(Stroke::new(1.0, border))
        .shadow(egui::epaint::Shadow {
            offset: [0, 1],
            blur: 1,
            spread: 0,
            color: Color32::from_black_alpha(26),
        })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let header = Frame::new()
                .fill(palette.card_header)
                .inner_margin(Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        let font_id = TextStyle::Small.resolve(ui.style());
                        if let Some(job) =
                            build_highlighted_job(&heading, &query, palette.bright, font_id)
                        {
                            ui.label(job);
                        } else {
                            ui.label(
                                RichText::new(heading)
                                    .small()
                                    .strong()
                                    .color(palette.bright),
                            );
                            let reason = active_match_reason(ui);
                            if !query.is_empty() && !reason.is_empty() {
                                let badge_font = TextStyle::Small.resolve(ui.style());
                                Frame::new()
                                    .fill(palette.badge)
                                    .stroke(Stroke::new(1.0, palette.amber.gamma_multiply(0.6)))
                                    .inner_margin(Margin::symmetric(5, 1))
                                    .show(ui, |ui| {
                                        let mut job = LayoutJob::default();
                                        job.append(
                                            "match: ",
                                            0.0,
                                            TextFormat {
                                                font_id: badge_font.clone(),
                                                color: palette.amber,
                                                ..Default::default()
                                            },
                                        );
                                        if let Some(hl_reason) = build_highlighted_job(
                                            &reason,
                                            &query,
                                            palette.amber,
                                            badge_font.clone(),
                                        ) {
                                            for section in hl_reason.sections {
                                                let text = &hl_reason.text[section.byte_range.start.0..section.byte_range.end.0];
                                                job.append(text, 0.0, section.format);
                                            }
                                        } else {
                                            job.append(
                                                &reason,
                                                0.0,
                                                TextFormat {
                                                    font_id: badge_font,
                                                    color: palette.amber,
                                                    ..Default::default()
                                                },
                                            );
                                        }
                                        ui.label(job);
                                    });
                            }
                        }
                        if let Some(badge) = badge {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    Frame::new()
                                        .fill(palette.badge)
                                        .stroke(Stroke::new(1.0, palette.divider))
                                        .inner_margin(Margin::symmetric(5, 1))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(badge).small().color(palette.muted),
                                            )
                                        });
                                },
                            );
                        }
                    });
                })
                .response
                .rect;
            ui.painter().hline(
                header.x_range(),
                header.bottom(),
                Stroke::new(1.0, palette.divider),
            );
            ui.painter().rect_filled(
                Rect::from_min_size(header.min, Vec2::new(3.0, header.height())),
                CornerRadius::ZERO,
                category.accent(palette),
            );
            Frame::new()
                .inner_margin(Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    add_contents(ui);
                });
        });
}

#[allow(clippy::too_many_arguments)]
pub(super) struct MeterHotkey<'a> {
    slot: HotkeySlot,
    vk: &'a mut u16,
    capturing: Option<HotkeySlot>,
    bind_slot: &'a mut Option<HotkeySlot>,
    cancel_bind: &'a mut bool,
    warning: Option<(HotkeySlot, &'a str)>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_meter_card(
    ui: &mut Ui,
    category: CategoryTab,
    heading: &str,
    toggle_label: &str,
    meter: Option<Meter>,
    min_value: i32,
    locked_full: bool,
    enabled: &mut bool,
    set_target: &mut Option<i32>,
    interactive: bool,
    action: Option<(&str, &mut bool)>,
    hotkey: Option<MeterHotkey<'_>>,
) {
    let badge = meter
        .filter(|meter| meter.current >= 0 && meter.maximum > 0)
        .map(|meter| format!("{} / {}", meter.current, meter.maximum));
    draw_card(ui, category, heading, badge.as_deref(), |ui| {
        match meter {
            Some(meter) if meter.current >= 0 && meter.maximum > 0 => {
                let min_val = min_value.min(meter.maximum);
                let mut value = meter.current.clamp(min_val, meter.maximum);
                let slider_enabled = interactive && !locked_full;
                ui.horizontal(|ui| {
                    let suffix = format!(" / {}", meter.maximum);
                    let value_font = TextStyle::Monospace.resolve(ui.style());
                    let value_width = [min_val, meter.maximum]
                        .map(|limit| {
                            ui.painter()
                                .layout_no_wrap(
                                    format!("{limit}{suffix}"),
                                    value_font.clone(),
                                    ui.visuals().text_color(),
                                )
                                .size()
                                .x
                        })
                        .into_iter()
                        .fold(0.0, f32::max);
                    let spacing = ui.spacing();
                    let field_width =
                        (value_width + 2.0 * spacing.button_padding.x).max(spacing.interact_size.x);
                    ui.spacing_mut().slider_width =
                        (ui.available_width() - field_width - spacing.item_spacing.x).max(0.0);
                    let resp = ui.add_enabled(
                        slider_enabled,
                        Slider::new(&mut value, min_val..=meter.maximum)
                            .trailing_fill(true)
                            .suffix(suffix)
                            .themed(),
                    );
                    if resp.changed() {
                        *set_target = Some(value);
                    }
                });
            }
            _ => {
                ui.label(
                    RichText::new(i18n::t(ui, "Unavailable")).color(Palette::for_ui(ui).muted),
                );
            }
        }

        ui.add_space(4.0);
        let warning_info = hotkey
            .as_ref()
            .and_then(|hk| hk.warning.map(|w| (hk.slot, w)));
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(interactive, |ui| {
                if let Some((label, clicked)) = action
                    && ui.button(label).clicked()
                {
                    *clicked = true;
                }
            });
            if let Some(hk) = hotkey {
                draw_inline_hotkey_control(
                    ui,
                    hk.slot,
                    hk.vk,
                    true,
                    hk.capturing,
                    hk.bind_slot,
                    hk.cancel_bind,
                );
            }
            ui.add_enabled_ui(interactive, |ui| {
                ui.checkbox(enabled, hl(ui, toggle_label));
            });
        });
        if let Some((slot, warning)) = warning_info {
            draw_hotkey_warning(ui, Some(warning), &[slot]);
        }
    });
}

fn default_window_width(
    ctx: &Context,
    style: &egui::Style,
    window_frame: &egui::Frame,
    available_w: f32,
    language: &str,
) -> f32 {
    let font_id = TextStyle::Button.resolve(style);
    let button_pad_x = style.spacing.button_padding.x * 2.0;
    let tabs_width: f32 = ctx.fonts_mut(|fonts| {
        CategoryTab::ALL_TABS
            .iter()
            .map(|(_, label)| {
                let text = i18n::tr(language, label);
                fonts
                    .layout_no_wrap(text, font_id.clone(), Color32::WHITE)
                    .size()
                    .x
                    + button_pad_x
            })
            .sum()
    });
    let gaps = 5.0 * (CategoryTab::ALL_TABS.len().saturating_sub(1)) as f32;
    let chrome_and_tab_margins = 24.0;
    let window_margin = window_frame.total_margin().sum().x;
    let fit_w = (tabs_width + gaps + chrome_and_tab_margins + window_margin + 8.0).ceil();
    fit_w.clamp(400.0, available_w)
}

fn draw_search_and_tabs(ui: &mut Ui, state: &mut UiState<'_>) {
    let palette = Palette::for_ui(ui);
    ui.horizontal_wrapped(|ui| {
        let search = ui.add(
            TextEdit::singleline(state.query)
                .desired_width(220.0)
                .hint_text(i18n::t(ui, "Search all features...")),
        );
        ui.ctx().accesskit_node_builder(search.id, |node| {
            node.set_label("Search all features");
        });
        if !state.query.is_empty() && ui.button(i18n::t(ui, "Clear")).clicked() {
            state.query.clear();
        }
        if state.cheats.any_enabled() && ui.button(i18n::t(ui, "Disable all")).clicked() {
            *state.cheats = CheatSettings::default();
        }
    });

    ui.add_space(4.0);
    let searching = !state.query.trim().is_empty();
    let hover_fill = palette.blue.gamma_multiply(0.18);
    let hover_stroke = Stroke::new(1.0, palette.blue.gamma_multiply(0.55));
    let hover_text = palette.bright;

    Frame::new()
        .fill(palette.badge)
        .corner_radius(CornerRadius::ZERO)
        .stroke(Stroke::new(1.0, palette.divider))
        .inner_margin(Margin::same(2))
        .show(ui, |ui| {
            let avail = ui.available_width();
            ui.set_min_width(avail);
            let font_id = TextStyle::Button.resolve(ui.style());
            let pad_x = ui.spacing().button_padding.x * 2.0;
            let lang = i18n::lang_code(ui);
            let natural_widths: Vec<f32> = ui.fonts_mut(|fonts| {
                CategoryTab::ALL_TABS
                    .iter()
                    .map(|(_, label)| {
                        let text = i18n::tr(&lang, label);
                        fonts
                            .layout_no_wrap(text, font_id.clone(), Color32::WHITE)
                            .size()
                            .x
                            + pad_x
                            + 2.0
                    })
                    .collect()
            });
            let count = CategoryTab::ALL_TABS.len();
            let gaps = 5.0 * count.saturating_sub(1) as f32;
            let total_natural = natural_widths.iter().sum::<f32>() + gaps;
            let extra_per_tab = if avail > total_natural {
                ((avail - total_natural) / count as f32 - 0.25).max(0.0)
            } else {
                0.0
            };

            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;

                let visuals = ui.visuals_mut();
                visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
                visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
                visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::TRANSPARENT);
                visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, palette.muted);
                visuals.widgets.inactive.corner_radius = CornerRadius::ZERO;
                visuals.widgets.inactive.expansion = 0.0;

                visuals.widgets.hovered.weak_bg_fill = hover_fill;
                visuals.widgets.hovered.bg_fill = hover_fill;
                visuals.widgets.hovered.bg_stroke = hover_stroke;
                visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, hover_text);
                visuals.widgets.hovered.corner_radius = CornerRadius::ZERO;
                visuals.widgets.hovered.expansion = 0.0;

                visuals.widgets.active.weak_bg_fill = hover_fill;
                visuals.widgets.active.bg_fill = hover_fill;
                visuals.widgets.active.bg_stroke = hover_stroke;
                visuals.widgets.active.fg_stroke = Stroke::new(1.0, hover_text);
                visuals.widgets.active.corner_radius = CornerRadius::ZERO;
                visuals.widgets.active.expansion = 0.0;

                let mut prev_tab: Option<(Rect, bool)> = None;
                for ((tab, label), nat_w) in CategoryTab::ALL_TABS.into_iter().zip(natural_widths) {
                    let active = !searching && *state.active_tab == tab;
                    let mut rich = RichText::new(i18n::tr(&lang, label));
                    if active {
                        rich = rich.color(Color32::WHITE).strong();
                    }

                    let tab_w = if extra_per_tab > 0.0 {
                        nat_w + extra_per_tab
                    } else {
                        0.0
                    };
                    let mut button = Button::new(rich)
                        .corner_radius(CornerRadius::ZERO)
                        .min_size(Vec2::new(tab_w, 24.0));
                    if active {
                        button = button
                            .fill(palette.blue)
                            .stroke(Stroke::new(1.0, palette.blue));
                    }

                    let response = ui.add(button);
                    if let Some((prev_r, prev_active)) = prev_tab {
                        let same_row = (prev_r.center().y - response.rect.center().y).abs() < 4.0;
                        if same_row && !prev_active && !active {
                            let x = (prev_r.right() + response.rect.left()) * 0.5;
                            ui.painter().vline(
                                x,
                                response.rect.y_range(),
                                Stroke::new(1.0, palette.border),
                            );
                        }
                    }
                    prev_tab = Some((response.rect, active));

                    if response.clicked() {
                        state.query.clear();
                        *state.active_tab = tab;
                    }
                }
            });
        });
}

fn apply_font_size(ctx: &Context, body_size: f32) {
    let body = body_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
    ctx.all_styles_mut(|style| {
        style.text_styles.insert(
            TextStyle::Small,
            FontId::new((body * 0.82).max(9.0), FontFamily::Proportional),
        );
        style
            .text_styles
            .insert(TextStyle::Body, FontId::new(body, FontFamily::Proportional));
        style.text_styles.insert(
            TextStyle::Button,
            FontId::new(body, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Monospace,
            FontId::new((body * 0.95).max(10.0), FontFamily::Monospace),
        );
        style.text_styles.insert(
            TextStyle::Heading,
            FontId::new(body * 1.35, FontFamily::Proportional),
        );
    });
}

fn fold_latin_diacritics(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars().flat_map(char::to_lowercase) {
        let mapped = match ch {
            'a' | 'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ă' | 'ą' | 'ạ' | 'ả' | 'ấ' | 'ầ' | 'ẩ'
            | 'ẫ' | 'ậ' | 'ắ' | 'ằ' | 'ẳ' | 'ẵ' | 'ặ' => 'a',
            'c' | 'ç' | 'ć' | 'č' => 'c',
            'd' | 'đ' | 'ð' => 'd',
            'e' | 'é' | 'è' | 'ê' | 'ë' | 'ę' | 'ě' | 'ẹ' | 'ẻ' | 'ẽ' | 'ế' | 'ề' | 'ể' | 'ễ'
            | 'ệ' => 'e',
            'i' | 'í' | 'ì' | 'î' | 'ï' | 'ĩ' | 'ị' | 'ỉ' => 'i',
            'l' | 'ł' => 'l',
            'n' | 'ñ' | 'ń' | 'ň' => 'n',
            'o' | 'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' | 'ơ' | 'ọ' | 'ỏ' | 'ố' | 'ồ' | 'ổ' | 'ỗ'
            | 'ộ' | 'ớ' | 'ờ' | 'ở' | 'ỡ' | 'ợ' => 'o',
            'r' | 'ř' => 'r',
            's' | 'ś' | 'š' | 'ş' => 's',
            't' | 'ť' | 'ț' => 't',
            'u' | 'ú' | 'ù' | 'û' | 'ü' | 'ư' | 'ů' | 'ụ' | 'ủ' | 'ũ' | 'ứ' | 'ừ' | 'ử' | 'ữ'
            | 'ự' => 'u',
            'y' | 'ý' | 'ỳ' | 'ỷ' | 'ỹ' | 'ỵ' => 'y',
            'z' | 'ź' | 'ż' | 'ž' => 'z',
            'ß' => {
                out.push_str("ss");
                continue;
            }
            other => other,
        };
        out.push(mapped);
    }
    out
}

pub(super) fn matches_query(query: &str, candidate: &str) -> bool {
    score_query(query, candidate).is_some()
}

pub(super) fn score_query(query: &str, candidate: &str) -> Option<u32> {
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(fold_latin_diacritics)
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.is_empty() {
        return Some(0);
    }
    let candidate_lower = fold_latin_diacritics(candidate);
    let words: Vec<&str> = candidate_lower
        .split(|c: char| !c.is_alphanumeric() && c.is_ascii())
        .filter(|w| !w.is_empty())
        .collect();
    let candidate_compact: String = candidate_lower
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    let mut total = 0u32;
    for q in &tokens {
        let q_compact: String = q.chars().filter(|c| c.is_alphanumeric()).collect();
        let q_match = if q_compact.is_empty() {
            q.as_str()
        } else {
            q_compact.as_str()
        };
        let mut best = 0u32;

        for &w in &words {
            if w == q_match {
                best = best.max(100);
            } else if w.starts_with(q_match) {
                best = best.max(85);
            } else if let Some(s) = fuzzy_word_score(q_match, w) {
                best = best.max(s);
            }
        }
        if best < 95 && q_match.len() >= 4 {
            for pair in words.windows(2) {
                let mut joined = String::with_capacity(pair[0].len() + pair[1].len());
                joined.push_str(pair[0]);
                joined.push_str(pair[1]);
                if joined == q_match {
                    best = best.max(95);
                } else if let Some(s) = typo_distance_score(q_match, &joined, false) {
                    best = best.max(s.saturating_sub(5));
                }
            }
        }
        if best < 70
            && (candidate_lower.contains(q.as_str())
                || (!q_compact.is_empty() && candidate_compact.contains(q_compact.as_str())))
        {
            best = best.max(70);
        }
        if best == 0 {
            return None;
        }
        total += best;
    }
    Some(total)
}

fn typo_distance_score(query: &str, word: &str, allow_prefix: bool) -> Option<u32> {
    if !query.is_ascii() || !word.is_ascii() {
        return None;
    }
    let q = query.as_bytes();
    let w = word.as_bytes();
    let max_dist = match q.len() {
        4..=7 => 1,
        8.. => 2,
        _ => return None,
    };
    if q.len().abs_diff(w.len()) <= max_dist {
        let dist = damerau_levenshtein(q, w);
        if dist == 1 {
            return Some(60);
        }
        if dist == 2 && max_dist >= 2 {
            return Some(42);
        }
    }
    if allow_prefix && q.len() >= 4 && w.len() > q.len() && damerau_levenshtein(q, &w[..q.len()]) <= 1
    {
        return Some(48);
    }
    None
}

fn fuzzy_word_score(query: &str, word: &str) -> Option<u32> {
    if let Some(s) = typo_distance_score(query, word, true) {
        return Some(s);
    }
    if !query.is_ascii() || !word.is_ascii() {
        return None;
    }
    let q = query.as_bytes();
    let w = word.as_bytes();
    // Single-word subsequence only (e.g. "fcam" -> "freecam"), requiring >= 50% coverage so
    // distant unrelated words cannot match accidentally.
    if q.len() >= 3
        && q.len() * 2 >= w.len()
        && q[0] == w.first().copied().unwrap_or_default()
        && is_subsequence(q, w)
    {
        return Some(30);
    }
    None
}

fn is_subsequence(needle: &[u8], haystack: &[u8]) -> bool {
    let mut i = 0;
    for &b in haystack {
        if i < needle.len() && b == needle[i] {
            i += 1;
        }
    }
    i == needle.len()
}

fn damerau_levenshtein(a: &[u8], b: &[u8]) -> usize {
    let n = b.len();
    let mut prev_prev = vec![0usize; n + 1];
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr = vec![0usize; n + 1];
    for (i, &ca) in a.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            let mut best = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
            if i > 0 && j > 0 && ca == b[j - 1] && a[i - 1] == cb {
                best = best.min(prev_prev[j - 1] + 1);
            }
            curr[j + 1] = best;
        }
        std::mem::swap(&mut prev_prev, &mut prev);
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[n]
}

#[cfg(test)]
fn feature_visible(
    active_tab: CategoryTab,
    feature_category: CategoryTab,
    query: &str,
    keywords: &str,
) -> bool {
    if !query.trim().is_empty() {
        return matches_query(query, keywords);
    }
    active_tab == CategoryTab::All || active_tab == feature_category
}

fn best_matched_term(query: &str, candidate: &str) -> Option<String> {
    let token = query
        .split_whitespace()
        .map(fold_latin_diacritics)
        .find(|t| !t.is_empty())?;
    let lower = fold_latin_diacritics(candidate);
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric() && c.is_ascii())
        .filter(|w| !w.is_empty())
        .collect();
    if let Some(&w) = words.iter().find(|&&w| w == token) {
        return Some(w.to_string());
    }
    if let Some(&w) = words.iter().find(|&&w| w.starts_with(&token)) {
        return Some(w.to_string());
    }
    for pair in words.windows(2) {
        let mut joined = String::with_capacity(pair[0].len() + pair[1].len());
        joined.push_str(pair[0]);
        joined.push_str(pair[1]);
        if joined == token || typo_distance_score(&token, &joined, false).is_some() {
            return Some(format!("{} {}", pair[0], pair[1]));
        }
    }
    words
        .iter()
        .find(|&&w| fuzzy_word_score(&token, w).is_some())
        .map(|&w| w.to_string())
        .or_else(|| lower.contains(&token).then_some(token))
}

fn feature_score_loc(
    lang: &str,
    active_tab: CategoryTab,
    feature_category: CategoryTab,
    query: &str,
    keywords: &str,
    search_key: &str,
) -> Option<(u32, String)> {
    if !query.trim().is_empty() {
        let mut best: Option<(u32, String)> = score_query(query, keywords)
            .map(|s| (s, best_matched_term(query, keywords).unwrap_or_default()));
        for kw in i18n::search_aliases(lang, search_key) {
            if let Some(s) = score_query(query, &kw) {
                let reason = best_matched_term(query, &kw).unwrap_or(kw);
                if best.as_ref().is_none_or(|(cur, _)| s > *cur) {
                    best = Some((s, reason));
                }
            }
        }
        return best;
    }
    (active_tab == CategoryTab::All || active_tab == feature_category)
        .then_some((0, String::new()))
}

#[cfg(test)]
mod tests {
    use super::overlay_3d::{GizmoDragState, distance_to_segment, world_to_screen};
    use super::{CategoryTab, feature_visible, matches_query};
    use egui::{Pos2, Vec2};

    #[test]
    fn feature_cards_fit_without_horizontal_scrolling() {
        use super::{FeatureCard, Phase, Snapshot, UiState, apply_font_size, theme};
        use crate::{config::UiTheme, game::Capabilities};

        let mut state = UiState {
            body_shape_bones: &Default::default(),
            mesh_parts: &Default::default(),
            partner_mesh_parts: &Default::default(),
            player_control: &Default::default(),
            motion_catalog: &Default::default(),
            sound_player: &Default::default(),
            pack_view: &Default::default(),
            font_status: &Default::default(),
            player_outfit: None,
            partner_outfit: None,
            partner_motion_bank: None,
            capturing_hotkey: None,
            hotkey_warning: None,
            feedback: None,
            pack_previews: &mut Default::default(),
            pack_path_picker: &mut Default::default(),
            mesh_parts_popped_out: &mut Default::default(),
            motion_player_popped_out: &mut Default::default(),
            sound_player_popped_out: &mut Default::default(),
            motion_favorites: &mut Default::default(),
            query: &mut Default::default(),
            display: &mut Default::default(),
            cheats: &mut super::CheatSettings {
                enemy_esp: true,
                item_esp: true,
                esp_max_distance: crate::config::MAX_ESP_DISTANCE,
                item_esp_max_distance: crate::config::MAX_ESP_DISTANCE,
                flashlight_tint_enabled: true,
                player_backlight_tint_enabled: true,
                sun_tint_enabled: true,
                manual_exposure: true,
                ..Default::default()
            },
            actions: &mut Default::default(),
            ptas_input: &mut Default::default(),
            spinels_input: &mut Default::default(),
            clock_minutes_input: &mut Default::default(),
            save_count_input: &mut Default::default(),
            kill_count_input: &mut Default::default(),
            ap_input: &mut Default::default(),
            ip_input: &mut Default::default(),
            quick_save_slot_input: &mut Default::default(),
            teleport_input: &mut Default::default(),
            player_yaw_deg_input: &mut Default::default(),
            partner_teleport_input: &mut Default::default(),
            partner_yaw_deg_input: &mut Default::default(),
            motion_frame_input: &mut Default::default(),
            live_drag_pos: &mut Default::default(),
            partner_live_drag_pos: &mut Default::default(),
            waypoints: &mut Default::default(),
            selected_waypoint_id: &mut Default::default(),
            next_waypoint_id: &mut Default::default(),
            scenes: &mut Default::default(),
            next_scene_id: &mut Default::default(),
            show_waypoint_ring: &mut Default::default(),
            show_all_waypoint_rings: &mut Default::default(),
            aim_laser_preview: &mut Default::default(),
            aim_pick_on_screen: &mut Default::default(),
            aim_allow_sky: &mut Default::default(),
            aim_target: &mut Default::default(),
            aim_apply_clicked: &mut Default::default(),
            show_player_axes: &mut Default::default(),
            show_partner_axes: &mut Default::default(),
            highlighted_axis: &mut Default::default(),
            partner_highlighted_axis: &mut Default::default(),
            item_category: &mut Default::default(),
            item_search: &mut Default::default(),
            item_qty_input: &mut 999,
            custom_item_id_input: &mut 114_400_000,
            save_clicked: &mut Default::default(),
            reset_clicked: &mut Default::default(),
            reload_clicked: &mut Default::default(),
            apply_font_clicked: &mut Default::default(),
            bind_hotkey_slot: &mut Default::default(),
            cancel_bind_clicked: &mut Default::default(),
            telemetry: &mut Default::default(),
            window: Default::default(),
            active_tab: &mut CategoryTab::All,
        };
        let meter = Some(crate::game::Meter {
            current: 1920,
            maximum: 2400,
        });
        let snapshot = Snapshot {
            phase: Phase::Ready,
            capabilities: Capabilities {
                move_speed: true,
                teleport: true,
                teleport_partner: true,
                partner_health: true,
                enemies: true,
                item_adder: true,
                item_esp: true,
                remove_item: true,
                game_rank: true,
                game_clock: true,
                save_count: true,
                kill_count: true,
                difficulty: true,
                camera_fov: true,
                third_person_rifle_aim: true,
                laser_beam: true,
                camera_offset: true,
                free_cam: true,
                lighting_tonemap: true,
                lighting_flashlight: true,
                lighting_scene: true,
                lighting_studio: true,
                wet_dirty: true,
                holster_hide: true,
                ..Capabilities::default()
            },
            health: meter,
            partner_health: meter,
            ammo: meter,
            knife_durability: meter,
            armor_durability: meter,
            player_pos: Some([52.94, 52.05, -18.61]),
            partner_pos: Some([52.94, 52.05, -18.61]),
            game_rank: Some(8),
            rank_action_point: Some(-12345.0),
            rank_item_point: Some(12345.0),
            current_fov: Some(35.0),
            ..Snapshot::default()
        };
        let ctx = egui::Context::default();
        theme::configure(&ctx, UiTheme::Light);
        let cards = [
            FeatureCard::Health,
            FeatureCard::PartnerHealth,
            FeatureCard::PartnerControls,
            FeatureCard::GodSpeed,
            FeatureCard::VisibilityStealth,
            FeatureCard::Teleport,
            FeatureCard::Waypoints,
            FeatureCard::Scenes,
            FeatureCard::Ammo,
            FeatureCard::WeaponFeel,
            FeatureCard::Durability,
            FeatureCard::Vest,
            FeatureCard::Items,
            FeatureCard::Currency,
            FeatureCard::ItemAdder,
            FeatureCard::GameSpeed,
            FeatureCard::Enemies,
            FeatureCard::Camera,
            FeatureCard::FreeCam,
            FeatureCard::Lighting,
            FeatureCard::Progression,
            FeatureCard::Utilities,
            FeatureCard::Mercenaries,
            FeatureCard::ExtraPoints,
            FeatureCard::MinigameHelpers,
            FeatureCard::SoundPlayer,
        ];
        let mut overflowing = Vec::new();
        for (font_size, widths) in [
            (11.0, 320..=490),
            (15.0, 320..=490),
            (20.0, 400..=600),
            (26.0, 400..=730),
        ] {
            apply_font_size(&ctx, font_size);
            for width in widths.step_by(10) {
                ctx.run_ui(Default::default(), |ui| {
                    for card in cards {
                        let overflow = ui
                            .push_id(card, |ui| {
                                ui.set_width(width as f32);
                                let right = ui.max_rect().right();
                                card.draw(ui, &mut state, snapshot, true);
                                ui.min_rect().right() - right
                            })
                            .inner;
                        if overflow > 1.0 {
                            overflowing.push(format!(
                                "{card:?} at {width} pt with {font_size} pt font: {overflow:.1} pt"
                            ));
                        }
                    }
                })
                .drop_without_applying_deltas();
            }
        }
        assert!(overflowing.is_empty(), "{}", overflowing.join("\n"));
    }
    #[test]
    fn health_card_paints_category_accent_and_both_slider_segments_after_theme_switch() {
        use super::theme::{self, TrainerSlider};
        use crate::config::UiTheme;
        use egui::{Color32, Context, Slider, epaint::Shape};

        let ctx = Context::default();
        theme::configure(&ctx, UiTheme::Light);
        for (mode, track, fill, accent) in [
            (
                UiTheme::Light,
                Color32::from_rgb(0xD6, 0xEB, 0xFF),
                Color32::from_rgb(0x00, 0x78, 0xD4),
                Color32::from_rgb(0x1E, 0x7E, 0x56),
            ),
            (
                UiTheme::Dark,
                Color32::from_rgb(0x19, 0x1C, 0x22),
                Color32::from_rgb(0x09, 0x47, 0x71),
                Color32::from_rgb(0x4E, 0xC9, 0xB0),
            ),
        ] {
            theme::select(&ctx, mode);
            let output = ctx.run_ui(Default::default(), |ui| {
                assert_eq!(ui.visuals().dark_mode, mode == UiTheme::Dark);
                let original_fill = ui.visuals().widgets.inactive.bg_fill;
                super::draw_card(
                    ui,
                    CategoryTab::Player,
                    "HEALTH",
                    Some("1920 / 2400"),
                    |ui| {
                        let mut hp = 1920;
                        ui.add(Slider::new(&mut hp, 0..=2400).themed());
                        assert_eq!(ui.visuals().widgets.inactive.bg_fill, original_fill);
                    },
                );
            });
            let rail_height = ctx.global_style().spacing.slider_rail_height;
            let painted_width = |color, height: Option<f32>| {
                output
                    .shapes
                    .iter()
                    .find_map(|clipped| match &clipped.shape {
                        Shape::Rect(rect)
                            if rect.fill == color
                                && height.is_none_or(|h| rect.rect.height() == h) =>
                        {
                            Some(rect.rect.width())
                        }
                        _ => None,
                    })
            };
            assert_eq!(painted_width(accent, None), Some(3.0));
            let track_width = painted_width(track, Some(rail_height)).expect("slider track");
            let progress_width = painted_width(fill, Some(rail_height)).expect("slider progress");
            assert!(track_width > progress_width && progress_width > 0.0);
            output.drop_without_applying_deltas();
        }
    }

    #[test]
    fn gizmo_segment_distance_and_drag_projection_work() {
        assert!(
            (distance_to_segment(Pos2::new(5.0, 3.0), Pos2::ZERO, Pos2::new(10.0, 0.0)) - 3.0)
                .abs()
                < 0.01
        );
        assert!(
            (distance_to_segment(Pos2::new(14.0, 0.0), Pos2::ZERO, Pos2::new(10.0, 0.0)) - 4.0)
                .abs()
                < 0.01
        );

        let mut drag = GizmoDragState {
            axis: 1,
            start_pos: [1.0, 2.0, 3.0],
            last_pointer: Pos2::new(100.0, 200.0),
            accumulated_delta: Vec2::ZERO,
            screen_dir: Vec2::new(0.0, -1.0),
            px_per_meter: 50.0,
        };
        drag.accumulated_delta += Vec2::new(20.0, -100.0);
        let moved = drag.target_position();
        assert!((moved[0] - 1.0).abs() < 0.01);
        assert!((moved[1] - 4.0).abs() < 0.01);
        assert!((moved[2] - 3.0).abs() < 0.01);
    }

    #[test]
    fn world_to_screen_projects_center_and_rejects_behind_camera() {
        // Identity ViewProj maps origin (0,0,0) with w=1 to screen center.
        let identity = [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        let center = world_to_screen([0.0, 0.0, 0.0], &identity, 1920.0, 1080.0, 1.0)
            .expect("center projection");
        assert!((center.x - 960.0).abs() < 0.01);
        assert!((center.y - 540.0).abs() < 0.01);

        // Negative w (behind camera) must return None.
        let behind = [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, -1.0,
        ];
        assert!(world_to_screen([0.0, 0.0, 0.0], &behind, 1920.0, 1080.0, 1.0).is_none());
    }

    #[test]
    fn search_filter_is_case_insensitive_and_cross_category() {
        assert!(matches_query("", "player health keep full"));
        assert!(matches_query("  ", "player health keep full"));
        assert!(matches_query("HEALTH", "player health keep full"));
        assert!(!matches_query("ammo", "player health keep full"));

        // Empty query respects the active category tab.
        assert!(feature_visible(
            CategoryTab::All,
            CategoryTab::Player,
            "",
            "god mode"
        ));
        assert!(feature_visible(
            CategoryTab::Player,
            CategoryTab::Player,
            "",
            "god mode"
        ));
        assert!(!feature_visible(
            CategoryTab::Weapon,
            CategoryTab::Player,
            "",
            "god mode"
        ));

        // Non-empty query searches across all categories regardless of selected tab.
        assert!(feature_visible(
            CategoryTab::Weapon,
            CategoryTab::Player,
            "GOD",
            "player god mode invincible"
        ));
        assert!(!feature_visible(
            CategoryTab::Weapon,
            CategoryTab::Player,
            "spinel",
            "player god mode invincible"
        ));
        assert!(matches_query("fcam", "player freecam camera"));
        assert!(matches_query("infinate", "weapon infinite ammo"));
        assert!(matches_query("wudii", "wudi"));
        assert!(matches_query("god invincble", "player god mode invincible"));
        assert!(matches_query("terra", "noclip terrain support"));
        assert!(matches_query("terrian", "noclip terrain support"));
        assert!(matches_query("terai", "noclip terrain support"));
        assert!(matches_query("atuo", "world auto save professional"));
        assert!(matches_query("autosave", "world auto save professional"));
        assert!(matches_query("autosve", "world auto save professional"));
        assert!(matches_query("freecan", "world camera free cam freecam"));
        assert!(matches_query("freecem", "world camera free cam freecam"));
        assert!(!matches_query("freecem", "player partner freeze position"));
        assert!(!matches_query("freecan", "inventory free crafting attache case"));
        assert!(super::find_highlight_ranges("free camera", 11, "freecem") == vec![(0, 8)]);
        assert!(matches_query("bat tu", "Bất tử"));
        assert!(matches_query("municion", "Munición infinita"));
        assert!(matches_query("predkosc", "Prędkość gry"));
    }

    #[test]
    fn build_badge_formats_relative_age_and_decays_freshness() {
        assert_eq!(super::format_relative_age(-3), "just now");
        assert_eq!(super::format_relative_age(2), "just now");
        assert_eq!(super::format_relative_age(45), "45s ago");
        assert_eq!(super::format_relative_age(900), "15m ago");
        assert_eq!(super::format_relative_age(7200), "2h ago");
        assert_eq!(super::format_relative_age(172_800), "2d ago");

        let (fresh_color, fresh_ratio) = super::build_freshness_visual(0);
        let (mid_color, mid_ratio) = super::build_freshness_visual(3600);
        let (old_color, old_ratio) = super::build_freshness_visual(14 * 86400);

        assert!((fresh_ratio - 1.0).abs() < 1e-4);
        assert!(fresh_ratio > mid_ratio && mid_ratio > old_ratio);
        assert!((old_ratio - 0.12).abs() < 1e-4);
        assert_ne!(fresh_color, mid_color);
        assert_ne!(mid_color, old_color);
    }

    #[test]
    fn search_does_not_expand_narrow_window_width() {
        use super::{Phase, Snapshot, UiState, draw_contents, theme};
        use crate::{config::UiTheme, game::Capabilities};

        let ctx = egui::Context::default();
        theme::configure(&ctx, UiTheme::Light);
        super::apply_font_size(&ctx, crate::config::DEFAULT_FONT_SIZE);
        let mut query = String::new();
        let mut active_tab = CategoryTab::Player;
        let mut display = Default::default();
        let mut cheats = Default::default();
        let mut actions = Default::default();
        let mut state = UiState {
            body_shape_bones: &Default::default(),
            mesh_parts: &Default::default(),
            partner_mesh_parts: &Default::default(),
            player_control: &Default::default(),
            motion_catalog: &Default::default(),
            sound_player: &Default::default(),
            pack_view: &Default::default(),
            font_status: &Default::default(),
            player_outfit: None,
            partner_outfit: None,
            partner_motion_bank: None,
            capturing_hotkey: None,
            hotkey_warning: None,
            feedback: None,
            pack_previews: &mut Default::default(),
            pack_path_picker: &mut Default::default(),
            mesh_parts_popped_out: &mut Default::default(),
            motion_player_popped_out: &mut Default::default(),
            sound_player_popped_out: &mut Default::default(),
            motion_favorites: &mut Default::default(),
            query: &mut query,
            display: &mut display,
            cheats: &mut cheats,
            actions: &mut actions,
            active_tab: &mut active_tab,
            ptas_input: &mut Default::default(),
            spinels_input: &mut Default::default(),
            clock_minutes_input: &mut Default::default(),
            save_count_input: &mut Default::default(),
            kill_count_input: &mut Default::default(),
            ap_input: &mut Default::default(),
            ip_input: &mut Default::default(),
            quick_save_slot_input: &mut Default::default(),
            teleport_input: &mut Default::default(),
            player_yaw_deg_input: &mut Default::default(),
            partner_teleport_input: &mut Default::default(),
            partner_yaw_deg_input: &mut Default::default(),
            motion_frame_input: &mut Default::default(),
            live_drag_pos: &mut Default::default(),
            partner_live_drag_pos: &mut Default::default(),
            waypoints: &mut Default::default(),
            selected_waypoint_id: &mut Default::default(),
            next_waypoint_id: &mut Default::default(),
            scenes: &mut Default::default(),
            next_scene_id: &mut Default::default(),
            show_waypoint_ring: &mut Default::default(),
            show_all_waypoint_rings: &mut Default::default(),
            aim_laser_preview: &mut Default::default(),
            aim_pick_on_screen: &mut Default::default(),
            aim_allow_sky: &mut Default::default(),
            aim_target: &mut Default::default(),
            aim_apply_clicked: &mut Default::default(),
            show_player_axes: &mut Default::default(),
            show_partner_axes: &mut Default::default(),
            highlighted_axis: &mut Default::default(),
            partner_highlighted_axis: &mut Default::default(),
            item_category: &mut Default::default(),
            item_search: &mut Default::default(),
            item_qty_input: &mut Default::default(),
            custom_item_id_input: &mut Default::default(),
            save_clicked: &mut Default::default(),
            reset_clicked: &mut Default::default(),
            reload_clicked: &mut Default::default(),
            apply_font_clicked: &mut Default::default(),
            bind_hotkey_slot: &mut Default::default(),
            cancel_bind_clicked: &mut Default::default(),
            window: Default::default(),
            telemetry: &mut Default::default(),
        };
        let snapshot = Snapshot {
            phase: Phase::Ready,
            capabilities: Capabilities {
                god_mode: true,
                partner_health: true,
                move_speed: true,
                hide_character: true,
                stealth: true,
                teleport: true,
                teleport_partner: true,
                durability: true,
                vest: true,
                item_adder: true,
                remove_item: true,
                item_esp: true,
                game_speed: true,
                enemies: true,
                free_cam: true,
                quick_save: true,
                auto_save_on_pro: true,
                extra_points: true,
                ..Capabilities::default()
            },
            ..Snapshot::default()
        };

        let mut raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                Vec2::new(1920.0, 1080.0),
            )),
            ..Default::default()
        };
        let mut widths = Vec::new();
        for frame in 0..5 {
            if frame == 2 {
                *state.query = "a".to_owned();
            }
            let out = ctx.run_ui(raw.clone(), |ui| {
                let mut open = true;
                let mut close_clicked = false;
                let resp = egui::Window::new("Rustic Trainer")
                    .id(egui::Id::unique("test_search_window"))
                    .open(&mut open)
                    .title_bar(false)
                    .default_size(Vec2::new(500.0, 700.0))
                    .min_width(400.0)
                    .resizable(true)
                    .show(ui.ctx(), |ui| {
                        draw_contents(ui, &mut close_clicked, &mut state, snapshot);
                    });
                if let Some(r) = resp {
                    widths.push(r.response.rect.width());
                }
            });
            raw = Default::default();
            out.drop_without_applying_deltas();
        }
        assert!(widths[4] <= 505.0, "window expanded on search: {widths:?}");
    }
}
