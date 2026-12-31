use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::UI::WindowsAndMessaging::WM_KEYDOWN;

use crate::abi::{Api, Initialize, Method};
use crate::config::{CheatSettings, load_config, resolve_data_dir};
use crate::game::{
    ActionRequests, AimRaycast, Capabilities, DebugLightEntry, DebugLightStats, EnemyEspEntry,
    EnemyKindEntry, Game, GameState, ItemEspEntry, MAX_DEBUG_LIGHTS, MAX_ENEMY_KINDS,
    MAX_ESP_ENEMIES, MAX_ESP_ITEMS, MAX_STUDIO_LIGHTS, MeshPartsView, Meter, MotionCatalogView,
    PlayerOutfitView, StudioLightConfig,
};
use crate::reload_api::{CoreApi, HostApi, RELOAD_ABI};
use crate::ui::Overlay;
use crate::{debug, game, screenshot, sound, terrain};

const READ_INTERVAL: Duration = Duration::from_millis(150);
const PREFLIGHT_MAX_SAMPLE_AGE_MS: u64 = 1_500;

static HOST: Mutex<Option<Arc<Host>>> = Mutex::new(None);
static RELOAD_HOST: OnceLock<HostApi> = OnceLock::new();

fn host() -> Option<Arc<Host>> {
    HOST.lock().ok()?.clone()
}

pub(crate) fn request_reload() -> bool {
    RELOAD_HOST
        .get()
        .is_some_and(|host| (host.request_reload)())
}

pub(crate) fn reload_staging_path() -> Option<PathBuf> {
    RELOAD_HOST.get()?;
    let exe = std::env::current_exe().ok()?;
    let source = exe.parent()?.join(crate::reload_api::CORE_PATH);
    Some(crate::reload_api::staged_core_path(&source))
}

pub(crate) fn reload_status() -> (u64, &'static str, bool) {
    RELOAD_HOST.get().map_or((0, "inactive", false), |host| {
        (
            (host.generation)(),
            (host.status)().label(),
            (host.previous_unloaded)(),
        )
    })
}
struct Host {
    api: Api,
    cheats: Mutex<CheatSettings>,
    actions: Mutex<ActionRequests>,
    snapshot: Mutex<PresentedFrame>,
    runtime: Mutex<Runtime>,
    overlay: Mutex<Overlay>,
}

#[derive(Clone, Default)]
struct PresentedFrame {
    sampled_at: Option<Instant>,
    game_hdr_enabled: bool,
    snapshot: Snapshot,
    body_shape_bones: game::body_shape::BoneCatalogs,
    mesh_parts: Arc<MeshPartsView>,
    partner_mesh_parts: Arc<MeshPartsView>,
    player_outfit: Option<PlayerOutfitView>,
    partner_outfit: Option<PlayerOutfitView>,
    partner_motion_bank: Option<game::PartnerMotionBankView>,
    player_control: game::PlayerControlView,
    motion_catalog: Arc<MotionCatalogView>,
    sound_player: sound::SoundPlayerView,
    pack_view: crate::pack::runtime::PackView,
    terrain_slabs: Vec<terrain::SlabPose>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Phase {
    #[default]
    Starting,
    Waiting,
    Ready,
    Incompatible,
}

impl Phase {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Starting => "starting",
            Self::Waiting => "waiting",
            Self::Ready => "ready",
            Self::Incompatible => "incompatible",
        }
    }
}

fn preflight_blocker(
    s: &Snapshot,
    age_ms: Option<u64>,
    bridge_ready: bool,
) -> Option<&'static str> {
    use game::GamePhase;

    if s.phase == Phase::Incompatible {
        return Some("trainer_incompatible");
    }
    match age_ms {
        None => return Some("snapshot_pending"),
        Some(age) if age > PREFLIGHT_MAX_SAMPLE_AGE_MS => return Some("snapshot_stale"),
        Some(_) => {}
    }
    match s.debug.phase {
        GamePhase::Unknown => return Some("game_phase_unknown"),
        GamePhase::Title | GamePhase::MainMenu => return Some("at_main_menu"),
        GamePhase::Loading => return Some("game_loading"),
        GamePhase::Cutscene => return Some("cutscene"),
        GamePhase::Paused => return Some("game_paused"),
        GamePhase::GameOver => return Some("game_over"),
        GamePhase::Playing => {}
    }
    if s.phase != Phase::Ready || s.player_pos.is_none() {
        return Some("player_unavailable");
    }
    match s.debug.gui_input_level {
        Some(0) => {}
        Some(level) if level > 0 => return Some("game_menu_open"),
        _ => return Some("game_menu_state_unknown"),
    }
    match s.debug.operation_enabled {
        Some(false) => return Some("player_operation_disabled"),
        None => return Some("player_operation_unknown"),
        Some(true) => {}
    }
    if s.debug.stage.is_none() {
        return Some("stage_unknown");
    }
    (!bridge_ready).then_some("lua_bridge_unavailable")
}

pub(crate) fn game_snapshot(bridge_ready: bool) -> Option<serde_json::Value> {
    use serde_json::json;
    let host = host()?;
    let generation = reload_status().0;
    let frame = host.snapshot.lock().ok()?;
    let s = &frame.snapshot;
    let age_ms = frame
        .sampled_at
        .map(|time| u64::try_from(time.elapsed().as_millis()).unwrap_or(u64::MAX));
    let blocker = preflight_blocker(s, age_ms, bridge_ready);
    let meter = |m: Option<Meter>| m.map(|m| json!({"current": m.current, "maximum": m.maximum}));
    let spawn = |status| match status {
        game::CharacterSpawnStatus::Unavailable => json!({"state":"unavailable"}),
        game::CharacterSpawnStatus::Ready => json!({"state":"ready"}),
        game::CharacterSpawnStatus::Blocked(message) => {
            json!({"state":"blocked","message":message})
        }
        game::CharacterSpawnStatus::Failed(message) => json!({"state":"failed","message":message}),
        game::CharacterSpawnStatus::Loading(character) => {
            json!({"state":"loading","character":character.name()})
        }
        game::CharacterSpawnStatus::Active(character) => {
            json!({"state":"active","character":character.name()})
        }
        game::CharacterSpawnStatus::Removing => json!({"state":"removing"}),
    };
    Some(json!({
        "generation": generation,
        "age_ms": age_ms,
        "trainer_phase": s.phase.label(),
        "phase": s.debug.phase,
        "gui_input_level": s.debug.gui_input_level,
        "bridge_ready": bridge_ready,
        "preflight": {"ready": blocker.is_none(), "reason": blocker},
        "campaign_id": s.debug.campaign,
        "chapter_id": s.debug.chapter,
        "stage_id": s.debug.stage,
        "last_loaded_slot": s.debug.last_loaded_slot,
        "game_speed": s.game_speed,
        "player": {
            "present": s.phase == Phase::Ready,
            "operation_enabled": s.debug.operation_enabled,
            "position": s.player_pos, "hp": meter(s.health),
            "kind_id": s.debug.player_kind, "weapon_id": s.debug.weapon_id,
            "yaw": s.player_yaw, "ammo": meter(s.ammo), "timescale": s.player_time_scale,
        },
        "partner": {"present": s.partner_pos.is_some() || s.partner_health.is_some(),
            "position": s.partner_pos, "hp": meter(s.partner_health), "kidnapped":s.partner_kidnapped,
            "spawn":spawn(s.partner_spawn)},
        "enemies": {"active":s.active_enemy_count,"spawned":s.spawned_enemy_count,
            "spawn":spawn(s.enemy_spawn)},
    }))
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct Snapshot {
    pub phase: Phase,
    pub debug: game::DebugSample,
    pub capabilities: Capabilities,
    pub health: Option<Meter>,
    pub partner_health: Option<Meter>,
    pub body_shape_characters: [Option<crate::config::BodyShapeCharacter>; 2],
    pub ammo: Option<Meter>,
    pub knife_durability: Option<Meter>,
    pub armor_durability: Option<Meter>,
    pub ptas: Option<i32>,
    pub spinels: Option<i32>,
    pub extra_points: Option<i32>,
    pub game_speed: Option<f32>,
    pub play_time_secs: Option<u64>,
    pub save_count: Option<i32>,
    pub difficulty: Option<i32>,
    pub game_rank: Option<i32>,
    pub rank_action_point: Option<f32>,
    pub rank_item_point: Option<f32>,
    pub kill_count: Option<i32>,
    pub player_pos: Option<[f32; 3]>,
    pub noclip_active: bool,
    pub noclip_waiting: bool,
    pub ground_recovery: game::GroundRecoveryStatus,
    pub player_yaw: Option<f32>,
    pub player_time_scale: Option<f32>,
    pub partner_pos: Option<[f32; 3]>,
    pub partner_yaw: Option<f32>,
    pub partner_kidnapped: bool,
    pub partner_spawn: game::CharacterSpawnStatus,
    pub enemy_spawn: game::CharacterSpawnStatus,
    pub spawned_enemy_count: usize,
    pub enemy_spawn_catalog: game::EnemySpawnCatalog,
    pub view_proj: Option<[f32; 16]>,
    pub game_cursor_active: bool,
    pub laser_beam: Option<game::LaserBeam>,
    pub active_enemy_count: usize,
    pub esp_enemies: [EnemyEspEntry; MAX_ESP_ENEMIES],
    pub esp_enemy_count: usize,
    pub enemy_kinds: [EnemyKindEntry; MAX_ENEMY_KINDS],
    pub enemy_kind_count: usize,
    pub esp_items: [ItemEspEntry; MAX_ESP_ITEMS],
    pub esp_item_count: usize,
    pub current_fov: Option<f32>,
    pub camera_yaw: Option<f32>,
    pub camera_pos: Option<[f32; 3]>,
    pub camera_forward: Option<[f32; 3]>,
    pub aim_raycast: AimRaycast,
    pub free_cam_pos: Option<[f32; 3]>,
    pub player_motion_bank_id: Option<u32>,
    pub player_motion_id: Option<u32>,
    pub player_motion_frame: Option<f32>,
    pub player_motion_end_frame: Option<f32>,
    pub total_damage_dealt: u64,
    pub max_hit_damage: i32,
    pub studio_lights: [StudioLightConfig; MAX_STUDIO_LIGHTS],
    pub studio_light_count: usize,
    pub light_debug_stats: DebugLightStats,
    pub debug_lights: [DebugLightEntry; MAX_DEBUG_LIGHTS],
    pub debug_light_count: usize,
    pub mercenaries: game::MercenariesSnapshot,
}

#[derive(Default)]
struct GameHdrState {
    last_poll: Option<Instant>,
    getter: Option<Method>,
    enabled: bool,
}

impl GameHdrState {
    fn poll(&mut self, api: Api, now: Instant) {
        if self
            .last_poll
            .is_some_and(|last| now - last < READ_INTERVAL)
        {
            return;
        }
        self.last_poll = Some(now);
        if !api.game_thread_ready() {
            return;
        }
        // The game's native renderer exposes its live mode even at the title screen.
        // Do not infer it from the 10-bit swapchain format or the saved game settings.
        self.getter = self.getter.or_else(|| {
            api.static_method(c"via.render.Renderer", c"get_HDRMode", c"System.Boolean", 0)
                .ok()
        });
        if let Some(enabled) = self.getter.and_then(|getter| api.static_boolean(getter)) {
            self.enabled = enabled;
        }
    }
}

#[derive(Default)]
struct Runtime {
    last_sample: Option<Instant>,
    game_hdr: GameHdrState,
    game: OnceLock<Option<Game>>,
    state: GameState,
    terrain: terrain::TerrainSupport,
    sound: sound::SoundPlayback,
    packs: crate::pack::runtime::PackRuntime,
}

unsafe extern "C" fn start(parameters: *const c_void, loader: HostApi) -> bool {
    let Some(api) = (unsafe { Api::from_host(parameters.cast::<Initialize>()) }) else {
        return false;
    };
    if !api.can_remove_hooks() {
        return false;
    }

    let data_dir = resolve_data_dir();
    if debug::initialize(data_dir.as_deref()).is_err() {
        api.log(c"Trainer logger registration failed; core startup canceled.");
        return false;
    }
    screenshot::initialize(data_dir.as_deref());
    crate::pack::vfs::clear_mappings();
    let initial_config = load_config(data_dir.as_deref());
    debug::apply_settings(
        initial_config.display.debug_log_level,
        initial_config.display.debug_rpc_enabled,
    );
    game::sync_hook_settings(&initial_config.cheats);

    let mut runtime = Runtime::default();
    runtime.packs.set_data_dir(data_dir.as_deref());
    runtime
        .packs
        .set_library_dir(&initial_config.display.pack_library_dir);
    let _ = RELOAD_HOST.set(loader);
    *HOST.lock().expect("core host") = Some(Arc::new(Host {
        api,
        cheats: Mutex::new(initial_config.cheats.clone()),
        actions: Mutex::new(ActionRequests::default()),
        snapshot: Mutex::new(PresentedFrame::default()),
        runtime: Mutex::new(runtime),
        overlay: Mutex::new(Overlay::new(data_dir.clone(), initial_config)),
    }));
    api.log(c"Initialized egui overlay (default hotkey: F2).");
    true
}

#[unsafe(no_mangle)]
extern "C" fn rustic_trainer_core_api() -> *const CoreApi {
    static API: CoreApi = CoreApi {
        abi: RELOAD_ABI,
        size: std::mem::size_of::<CoreApi>() as u32,
        start,
        prepare_reload,
        cancel_reload,
        shutdown,
        on_update,
        on_late_update,
        on_pre_begin_rendering,
        on_present,
        on_device_reset,
        on_message,
    };
    &API
}

extern "C" fn prepare_reload() -> bool {
    let Some(host) = host() else { return true };
    let Ok(mut runtime) = host.runtime.lock() else {
        return false;
    };
    if !debug::idle_for_reload() {
        return false;
    }
    let defaults = CheatSettings::default();
    game::sync_hook_settings(&defaults);
    game::set_block_game_input(false, false, false);
    let runtime = &mut *runtime;
    let actors = runtime.state.pack_actors;
    if !runtime.packs.restore_for_reload(host.api, actors, |actor| {
        suspend_partner_motion_bank(host.api, runtime.game.get(), &mut runtime.state, actor)
    }) {
        return false;
    }
    if host.api.game_thread_ready() {
        if let Some(Some(game)) = runtime.game.get() {
            game.restore_for_reload(host.api, &mut runtime.state, &defaults);
        }
        runtime.terrain.update(host.api, false, None);
    }
    let audio_restored = runtime.sound.restore_for_reload(host.api);
    audio_restored
        && runtime.state.is_clean_for_reload(&defaults)
        && !runtime.terrain.has_tiles()
        && host
            .overlay
            .lock()
            .is_ok_and(|overlay| overlay.ready_to_unload())
}

extern "C" fn shutdown() {
    let old = HOST.lock().expect("core host").take();
    if let Some(host) = old {
        crate::pack::vfs::uninstall();
        host.api.remove_registered_hooks();
        debug::shutdown();
        screenshot::shutdown();
    }
}

extern "C" fn cancel_reload() {
    debug::resume_after_reload();
    if let Some(host) = host() {
        let settings = host
            .cheats
            .lock()
            .map(|value| value.clone())
            .unwrap_or_default();
        game::sync_hook_settings(&settings);
    }
}

fn guard_callback<R>(name: &str, default: R, f: impl FnOnce() -> R) -> R {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(value) => value,
        Err(_) => {
            if let Some(host) = host() {
                host.api
                    .log_str(&format!("Caught panic in {name}; see crash-latest.json"));
            }
            default
        }
    }
}

extern "C" fn on_update() {
    guard_callback("on_update", (), on_update_inner);
}

fn on_update_inner() {
    let _perf = debug::perf::scope("game.update");
    let Some(host) = host() else { return };
    let Ok(mut runtime) = host.runtime.try_lock() else {
        return;
    };
    let settings = host
        .cheats
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_default();
    game::sync_hook_settings(&settings);
    let mut pending_actions = host
        .actions
        .lock()
        .map(|mut guard| std::mem::take(&mut *guard))
        .unwrap_or_default();

    let now = Instant::now();
    let active_work = settings.any_enabled()
        || runtime.terrain.has_tiles()
        || pending_actions.any_pending()
        || runtime.state.needs_sync(&settings)
        || game::is_blocking_game_keyboard()
        || game::is_waypoint_beacon_active()
        || game::is_aim_preview_active()
        || game::is_analytics_active();
    if !active_work
        && runtime
            .last_sample
            .is_some_and(|last| now.duration_since(last) < READ_INTERVAL)
    {
        return;
    }

    runtime.last_sample = Some(now);
    runtime.game_hdr.poll(host.api, now);
    if runtime.packs.owns_actor(runtime.state.pack_actors.player) {
        pending_actions.player_outfit = None;
    }
    if runtime.packs.owns_actor(runtime.state.pack_actors.partner) {
        pending_actions.partner_outfit = None;
    }
    if runtime
        .state
        .partner_motion_bank
        .view()
        .is_some_and(|view| runtime.packs.changing_outfit_for(view.actor))
    {
        pending_actions.partner_motion_bank = None;
    }
    let sound_action = pending_actions.sound_action;
    let pack_action = pending_actions.pack_action.clone();
    let sample = {
        let _perf = debug::perf::scope("game.sample");
        runtime.sample(host.api, &settings, pending_actions)
    };
    let sound_player = runtime.sound.update(
        host.api,
        sound_action,
        now,
        sample.phase == Phase::Ready && sample.player_pos.is_some(),
    );
    let runtime = &mut *runtime;
    let actors = runtime.state.pack_actors;
    let pack_view = runtime
        .packs
        .update(host.api, pack_action, actors, now, |actor| {
            suspend_partner_motion_bank(host.api, runtime.game.get(), &mut runtime.state, actor)
        });
    let partner_view = runtime.state.partner_motion_bank.view();
    let pack_bank = host
        .cheats
        .lock()
        .ok()
        .and_then(|mut settings| runtime.packs.sync_presentation(&mut settings, partner_view));
    if let Some(request) = pack_bank
        && let Ok(mut actions) = host.actions.lock()
        && actions.partner_motion_bank.is_none()
    {
        actions.partner_motion_bank = Some(request);
    }
    runtime
        .terrain
        .update(host.api, settings.terrain_support, sample.player_pos);
    let terrain_slabs = if settings.terrain_support_visualize && runtime.terrain.has_tiles() {
        runtime.terrain.active_slabs()
    } else {
        Vec::new()
    };
    debug::sample_phase(sample.phase);
    if let Ok(mut snapshot) = host.snapshot.try_lock() {
        *snapshot = PresentedFrame {
            sampled_at: Some(now),
            game_hdr_enabled: runtime.game_hdr.enabled,
            snapshot: sample,
            body_shape_bones: runtime.state.body_shapes.catalog(),
            mesh_parts: runtime.state.mesh_parts.view(),
            partner_mesh_parts: runtime.state.partner_mesh_parts.view(),
            player_outfit: runtime.state.player_outfit.view(),
            partner_outfit: runtime.state.partner_outfit.view(),
            partner_motion_bank: runtime.state.partner_motion_bank.view(),
            player_control: runtime.state.player_control.view(),
            motion_catalog: runtime.state.motion_player.view(),
            sound_player,
            pack_view,
            terrain_slabs,
        };
    }
}

extern "C" fn on_late_update() {
    guard_callback("on_late_update", (), || {
        let _perf = debug::perf::scope("game.late_update");
        apply_free_cam_hook(true);
        reapply_player_lights_hook();
        reapply_motion_player_hook();
    });
}

fn reapply_motion_player_hook() {
    let Some(host) = host() else { return };
    let Ok(mut runtime) = host.runtime.try_lock() else {
        return;
    };
    let runtime = &mut *runtime;
    if let Some(Some(game)) = runtime.game.get() {
        if runtime.state.motion_player.has_active_overrides() {
            game.reapply_motion_player_late(host.api, &mut runtime.state);
        }
        game.reapply_body_shapes_late(host.api, &mut runtime.state);
    }
}

extern "C" fn on_pre_begin_rendering() {
    guard_callback("on_pre_begin_rendering", (), || {
        let _perf = debug::perf::scope("game.pre_render");
        apply_free_cam_hook(false);
        reapply_player_lights_hook();
    });
}

fn reapply_player_lights_hook() {
    let Some(host) = host() else { return };
    let settings = host
        .cheats
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_default();
    if !settings.lighting_overrides_active() {
        return;
    }
    let Ok(mut runtime) = host.runtime.try_lock() else {
        return;
    };
    let runtime = &mut *runtime;
    if let Some(Some(game)) = runtime.game.get() {
        game.reapply_player_lights_late(host.api, &mut runtime.state, &settings);
    }
}

fn apply_free_cam_hook(step_input: bool) {
    let Some(host) = host() else { return };
    let settings = host
        .cheats
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_default();
    if !settings.free_cam {
        return;
    }
    let Ok(mut runtime) = host.runtime.try_lock() else {
        return;
    };
    let runtime = &mut *runtime;
    if let Some(Some(game)) = runtime.game.get()
        && let Some(pos) =
            game.apply_free_cam_late(host.api, &mut runtime.state, &settings, step_input)
        && let Ok(mut snapshot) = host.snapshot.try_lock()
    {
        snapshot.snapshot.free_cam_pos = Some(pos);
    }
}

extern "C" fn on_present() {
    guard_callback("on_present", (), on_present_inner);
}

fn on_present_inner() {
    let _perf = debug::perf::scope("render.present");
    let Some(host) = host() else { return };
    let frame = host
        .snapshot
        .lock()
        .map(|value| value.clone())
        .unwrap_or_default();
    let current_cheats = host
        .cheats
        .lock()
        .map(|value| value.clone())
        .unwrap_or_default();
    let host_drawing_ui = host.api.is_drawing_ui();

    let Ok(mut overlay) = host.overlay.lock() else {
        return;
    };
    let outcome = overlay.render(
        host.api,
        frame.game_hdr_enabled,
        frame.snapshot,
        &frame.body_shape_bones,
        &frame.mesh_parts,
        &frame.partner_mesh_parts,
        frame.player_outfit.as_ref(),
        frame.partner_outfit.as_ref(),
        frame.partner_motion_bank,
        &frame.player_control,
        &frame.motion_catalog,
        &frame.sound_player,
        &frame.pack_view,
        &frame.terrain_slabs,
        current_cheats,
        host_drawing_ui,
    );
    game::set_block_game_input(
        outcome.wants_keyboard,
        outcome.block_escape,
        outcome.block_mouse_buttons,
    );
    game::set_waypoint_beacon_active(outcome.waypoint_beacon_active);
    game::set_aim_preview_ray(outcome.aim_preview_ray);
    game::set_analytics_active(outcome.analytics_active);

    if let Some(updated_cheats) = outcome.updated_cheats
        && let Ok(mut cheats) = host.cheats.lock()
    {
        game::sync_hook_settings(&updated_cheats);
        *cheats = updated_cheats;
    }
    if outcome.actions.any_pending()
        && let Ok(mut actions) = host.actions.lock()
    {
        actions.merge_from(outcome.actions);
    }
}

extern "C" fn on_device_reset() {
    guard_callback("on_device_reset", (), || {
        let Some(host) = host() else { return };
        if let Ok(mut overlay) = host.overlay.lock() {
            overlay.on_device_reset();
        }
    });
}

extern "C" fn on_message(hwnd: *mut c_void, msg: u32, wparam: u64, lparam: i64) -> bool {
    guard_callback("on_message", true, || {
        on_message_inner(hwnd, msg, wparam, lparam)
    })
}

fn on_message_inner(hwnd: *mut c_void, msg: u32, wparam: u64, lparam: i64) -> bool {
    let Some(host) = host() else {
        return true;
    };
    let host_drawing_ui = host.api.is_drawing_ui();
    let Ok(mut overlay) = host.overlay.lock() else {
        return true;
    };
    let pass = overlay.handle_message(hwnd as usize, msg, wparam, lparam, host_drawing_ui);
    let (block_keyboard, block_escape, block_mouse) = overlay.capture_flags(host_drawing_ui);
    game::set_block_game_input(block_keyboard, block_escape, block_mouse);
    drop(overlay);
    if pass
        && !block_keyboard
        && !host_drawing_ui
        && msg == WM_KEYDOWN
        && wparam == u64::from(b'E')
        && lparam & (1 << 30) == 0
        && host.cheats.lock().is_ok_and(|settings| settings.wallhack)
        && let Ok(mut actions) = host.actions.lock()
    {
        actions.release_wallhack_hover = true;
    }
    pass
}

impl Runtime {
    fn sample(&mut self, api: Api, settings: &CheatSettings, actions: ActionRequests) -> Snapshot {
        self.state.pack_actors = Default::default();
        if !api.game_thread_ready() {
            self.state.mesh_parts.clear();
            self.state.partner_mesh_parts.clear();
            self.state.player_outfit.clear();
            self.state.partner_outfit.clear();
            self.state.partner_motion_bank.clear();
            self.state.player_control.clear_spawned();
            self.state.motion_player.clear();
            self.state.mercenaries.clear();
            return Snapshot::default();
        }
        let Some(game) = self.game.get_or_init(|| match Game::resolve(api) {
            Ok(game) => Some(game),
            Err(method) => {
                api.log(c"Required game method missing or incompatible:");
                api.log(method);
                None
            }
        }) else {
            return Snapshot {
                phase: Phase::Incompatible,
                ..Snapshot::default()
            };
        };

        game.tick(api, &mut self.state, settings, actions)
    }
}

fn suspend_partner_motion_bank(
    api: Api,
    game: Option<&Option<Game>>,
    state: &mut GameState,
    actor: crate::abi::Object,
) -> Result<Option<crate::config::MotionBankPreset>, &'static str> {
    match game {
        Some(Some(game)) => game.suspend_partner_motion_bank(api, state, actor),
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::{Phase, Snapshot, preflight_blocker};
    use crate::game::{DebugSample, GamePhase};

    #[test]
    fn preflight_rejects_stale_samples_menus_and_unavailable_lua() {
        let mut sample = Snapshot {
            phase: Phase::Ready,
            debug: DebugSample {
                phase: GamePhase::Playing,
                stage: Some(51_101),
                operation_enabled: Some(true),
                gui_input_level: Some(0),
                ..DebugSample::default()
            },
            player_pos: Some([1.0, 2.0, 3.0]),
            ..Snapshot::default()
        };
        assert_eq!(
            preflight_blocker(&sample, None, true),
            Some("snapshot_pending")
        );
        assert_eq!(
            preflight_blocker(&sample, Some(1_501), true),
            Some("snapshot_stale")
        );
        assert_eq!(
            preflight_blocker(&sample, Some(50), false),
            Some("lua_bridge_unavailable")
        );
        assert_eq!(preflight_blocker(&sample, Some(50), true), None);

        sample.debug.gui_input_level = None;
        assert_eq!(
            preflight_blocker(&sample, Some(50), true),
            Some("game_menu_state_unknown")
        );
        sample.debug.gui_input_level = Some(4);
        assert_eq!(
            preflight_blocker(&sample, Some(50), true),
            Some("game_menu_open")
        );
        sample.debug.phase = GamePhase::Paused;
        assert_eq!(
            preflight_blocker(&sample, Some(50), true),
            Some("game_paused")
        );
    }
}
