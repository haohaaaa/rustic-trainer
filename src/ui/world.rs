use egui::{Color32, DragValue, RichText, Slider, Ui};

use super::CategoryTab::World;
use super::theme::TrainerSlider;
use crate::Snapshot;
use crate::config::{
    DEFAULT_BACKLIGHT_INTENSITY, DEFAULT_CAMERA_DISTANCE_OFFSET, DEFAULT_CHAR_SCALE,
    DEFAULT_ENEMY_HP_MULT, DEFAULT_ENEMY_SPEED, DEFAULT_EXPOSURE_EV, DEFAULT_FLASHLIGHT_INTENSITY,
    DEFAULT_FLASHLIGHT_RANGE, DEFAULT_FOV_MULTIPLIER, DEFAULT_FOV_OFFSET,
    DEFAULT_LIGHTING_DISTANCE, DEFAULT_SHADOW_COARSENESS, DEFAULT_SUN_INTENSITY,
    DEFAULT_TONE_CONTRAST, DEFAULT_VIGNETTE_BRIGHTNESS, FlashlightMode, LanternStyle,
    MAX_BACKLIGHT_INTENSITY, MAX_CAMERA_AXIS_OFFSET, MAX_CAMERA_DISTANCE_OFFSET, MAX_CHAR_SCALE,
    MAX_ENEMY_HP_MULT, MAX_ENEMY_SPEED, MAX_ESP_DISTANCE, MAX_EXPOSURE_EV, MAX_FLASHLIGHT_CONE,
    MAX_FLASHLIGHT_INTENSITY, MAX_FLASHLIGHT_RANGE, MAX_FOV_MULTIPLIER, MAX_FOV_OFFSET,
    MAX_FREECAM_SENSITIVITY, MAX_FREECAM_SPEED, MAX_GAME_RANK, MAX_LIGHTING_DISTANCE,
    MAX_SHADOW_COARSENESS, MAX_SUN_INTENSITY, MAX_TONE_CONTRAST, MAX_VIGNETTE_BRIGHTNESS,
    MIN_BACKLIGHT_INTENSITY, MIN_CAMERA_AXIS_OFFSET, MIN_CAMERA_DISTANCE_OFFSET, MIN_CHAR_SCALE,
    MIN_ENEMY_HP_MULT, MIN_ENEMY_SPEED, MIN_ESP_DISTANCE, MIN_EXPOSURE_EV,
    MIN_FLASHLIGHT_INTENSITY, MIN_FLASHLIGHT_RANGE, MIN_FOV_MULTIPLIER, MIN_FOV_OFFSET,
    MIN_FREECAM_SENSITIVITY, MIN_FREECAM_SPEED, MIN_GAME_RANK, MIN_LIGHTING_DISTANCE,
    MIN_SHADOW_COARSENESS, MIN_SUN_INTENSITY, MIN_TONE_CONTRAST, MIN_VIGNETTE_BRIGHTNESS,
};
use crate::game::{
    CharacterSpawnAction, CharacterSpawnStatus, DIFFICULTY_ASSISTED, DIFFICULTY_HARDCORE,
    DIFFICULTY_PROFESSIONAL, DIFFICULTY_STANDARD, MAX_STUDIO_LIGHTS, SpawnCharacter,
    StudioLightAction, StudioLightKind, StudioLightOrigin, difficulty_label, enemy_name,
    format_play_time,
};
use crate::input::HotkeySlot;

use super::{
    AXIS_X_COLOR, AXIS_Y_COLOR, AXIS_Z_COLOR, UiState, draw_hotkey_warning,
    draw_inline_hotkey_control, draw_speed_control, hl,
};

pub(super) fn draw_game_speed_card(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    snapshot: Snapshot,
    interactive: bool,
) {
    let live = snapshot.game_speed.map(|val| format!("Current: {val:.2}x"));
    World.card(ui, "TIME SCALE", |ui| {
        draw_speed_control(
            ui,
            "Game speed",
            &mut state.cheats.game_speed,
            live.as_deref(),
            interactive && snapshot.capabilities.game_speed,
        );
    });
}

pub(super) fn draw_progression_card(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    snapshot: Snapshot,
    interactive: bool,
) {
    let caps = snapshot.capabilities;
    World.card(ui, "CAMPAIGN & S+ ASSISTS", |ui| {
        // 1. Game Clock
        ui.add_enabled_ui(interactive && caps.game_clock, |ui| {
            ui.horizontal_wrapped(|ui| {
                let clock_text = snapshot
                    .play_time_secs
                    .map_or_else(|| "—".to_string(), format_play_time);
                ui.label(format!("Play time: {clock_text}"));
                ui.checkbox(&mut state.cheats.freeze_game_clock, "Freeze clock");
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Set (min):");
                ui.add(
                    DragValue::new(state.clock_minutes_input)
                        .range(0..=59_999)
                        .speed(1),
                );
                if ui.button("Set").clicked() {
                    state.actions.set_play_time_secs =
                        Some((*state.clock_minutes_input).max(0) as u64 * 60);
                }
                if ui.button("00:00:00").clicked() {
                    state.actions.set_play_time_secs = Some(0);
                }
                if ui.button("-30m").clicked() {
                    state.actions.add_play_time_secs =
                        state.actions.add_play_time_secs.saturating_sub(1800);
                }
                if ui.button("-1h").clicked() {
                    state.actions.add_play_time_secs =
                        state.actions.add_play_time_secs.saturating_sub(3600);
                }
            });
        });

        ui.separator();

        // 2. Save Count
        ui.add_enabled_ui(interactive && caps.save_count, |ui| {
            ui.horizontal_wrapped(|ui| {
                let save_text = snapshot
                    .save_count
                    .map_or_else(|| "—".to_string(), |v| v.to_string());
                ui.label(format!("Saves: {save_text}"));
                ui.checkbox(
                    &mut state.cheats.lock_save_count_zero,
                    "Lock save count to 0",
                );
                ui.add(
                    DragValue::new(state.save_count_input)
                        .range(0..=99_999)
                        .speed(1),
                );
                if ui.button("Set").clicked() {
                    state.actions.set_save_count = Some((*state.save_count_input).max(0));
                }
                if ui.button("Reset 0").clicked() {
                    state.actions.set_save_count = Some(0);
                }
            });
        });

        ui.separator();

        // 3. Difficulty
        ui.add_enabled_ui(interactive && caps.difficulty, |ui| {
            ui.horizontal_wrapped(|ui| {
                let diff_text = snapshot.difficulty.map_or("—", difficulty_label);
                ui.label(format!("Difficulty: {diff_text}"));
                for (code, label) in [
                    (DIFFICULTY_ASSISTED, "Assisted"),
                    (DIFFICULTY_STANDARD, "Standard"),
                    (DIFFICULTY_HARDCORE, "Hardcore"),
                    (DIFFICULTY_PROFESSIONAL, "Professional"),
                ] {
                    let selected = snapshot.difficulty == Some(code);
                    if ui.selectable_label(selected, label).clicked() {
                        state.actions.set_difficulty = Some(code);
                    }
                }
            });
        });

        ui.separator();

        // 4. Dynamic AI & Difficulty (Game Rank / DA, Las Plagas, Attack Cooldown)
        ui.add_enabled_ui(interactive, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(hl(ui, "Dynamic AI & Difficulty"));
                if ui.small_button("Chill").clicked() {
                    state.cheats.lock_game_rank = true;
                    state.cheats.target_game_rank = MIN_GAME_RANK;
                    state.cheats.plagas_mode = crate::config::PlagasMode::Never;
                    state.cheats.unlimited_plagas = false;
                    state.cheats.enemy_attack_cooldown_scale = 2.5;
                }
                if ui.small_button("Vanilla").clicked() {
                    state.cheats.lock_game_rank = false;
                    state.cheats.plagas_mode = crate::config::PlagasMode::Default;
                    state.cheats.unlimited_plagas = false;
                    state.cheats.enemy_attack_cooldown_scale = 1.0;
                }
                if ui.small_button("Nightmare").clicked() {
                    state.cheats.lock_game_rank = true;
                    state.cheats.target_game_rank = MAX_GAME_RANK;
                    state.cheats.plagas_mode = crate::config::PlagasMode::Always;
                    state.cheats.unlimited_plagas = true;
                    state.cheats.enemy_attack_cooldown_scale = 0.25;
                }
            });
            ui.add_space(3.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(hl(ui, "Las Plagas:"));
                for mode in crate::config::PlagasMode::ALL {
                    if ui
                        .selectable_label(state.cheats.plagas_mode == mode, mode.label())
                        .clicked()
                    {
                        state.cheats.plagas_mode = mode;
                    }
                }
                ui.checkbox(&mut state.cheats.unlimited_plagas, "No limit");
            });
            ui.add_space(3.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(hl(ui, "Attack CD:"));
                ui.add(
                    Slider::new(&mut state.cheats.enemy_attack_cooldown_scale, 0.0..=4.0)
                        .step_by(0.05)
                        .suffix("x")
                        .themed(),
                )
                .on_hover_text(
                    "Scale enemy post-hit and sign-action no-attack cooldowns (0.0x = relentless, 1.0x = vanilla, 2.5x+ = relaxed).",
                );
            });
        });
        ui.add_space(3.0);
        ui.add_enabled_ui(interactive && caps.game_rank, |ui| {
            ui.horizontal_wrapped(|ui| {
                let rank_text = snapshot
                    .game_rank
                    .map_or_else(|| "—".to_string(), |v| v.to_string());
                let ap = snapshot
                    .rank_action_point
                    .map_or_else(|| "—".to_string(), |v| format!("{v:.0}"));
                let ip = snapshot
                    .rank_item_point
                    .map_or_else(|| "—".to_string(), |v| format!("{v:.0}"));
                ui.label(format!("DA Rank: {rank_text}  (AP {ap} / IP {ip})"));
                ui.end_row();
                ui.checkbox(&mut state.cheats.lock_game_rank, "Lock DA rank");
                ui.add(
                    Slider::new(
                        &mut state.cheats.target_game_rank,
                        MIN_GAME_RANK..=MAX_GAME_RANK,
                    )
                    .step_by(1.0)
                    .themed(),
                );
            });
            ui.add_space(3.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(hl(ui, "ActionPoint:"));
                ui.add(
                    DragValue::new(state.ap_input)
                        .range(-50_000.0..=50_000.0)
                        .speed(25.0)
                        .fixed_decimals(0),
                );
                if ui.button("Set AP").clicked() {
                    state.actions.set_action_point = Some(*state.ap_input);
                }
                ui.separator();
                ui.label(hl(ui, "ItemPoint:"));
                ui.add(
                    DragValue::new(state.ip_input)
                        .range(-50_000.0..=50_000.0)
                        .speed(25.0)
                        .fixed_decimals(0),
                );
                if ui.button("Set IP").clicked() {
                    state.actions.set_item_point = Some(*state.ip_input);
                }
            });
        });

        ui.separator();

        // 5. Kill Count
        ui.add_enabled_ui(interactive && caps.kill_count, |ui| {
            ui.horizontal_wrapped(|ui| {
                let kills_text = snapshot
                    .kill_count
                    .map_or_else(|| "—".to_string(), |v| v.to_string());
                ui.label(format!("Kill count: {kills_text}"));
                ui.add(
                    DragValue::new(state.kill_count_input)
                        .range(0..=999_999)
                        .speed(1),
                );
                if ui.button("Set").clicked() {
                    state.actions.set_kill_count = Some((*state.kill_count_input).max(0));
                }
                if ui.button("Reset 0").clicked() {
                    state.actions.set_kill_count = Some(0);
                }
            });
        });
    });
}

pub(super) fn draw_utilities_card(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    snapshot: Snapshot,
    interactive: bool,
) {
    let caps = snapshot.capabilities;
    World.card(ui, "CONVENIENCE & UTILITIES", |ui| {
        ui.horizontal_wrapped(|ui| {
            let quick_save_enabled = interactive && caps.quick_save;
            ui.add_enabled(quick_save_enabled, egui::Label::new("Quick save slot:"));
            ui.add_enabled(
                quick_save_enabled,
                DragValue::new(state.quick_save_slot_input)
                    .range(0..=19)
                    .speed(1),
            );
            if ui
                .add_enabled(quick_save_enabled, egui::Button::new("Quick Save"))
                .clicked()
            {
                state.actions.quick_save_slot = Some(*state.quick_save_slot_input);
            }
            draw_inline_hotkey_control(
                ui,
                HotkeySlot::QuickSave,
                &mut state.display.quick_save_key,
                true,
                state.capturing_hotkey,
                state.bind_hotkey_slot,
                state.cancel_bind_clicked,
            );
            ui.separator();
            ui.add_enabled(
                interactive && caps.auto_save_on_pro,
                egui::Checkbox::new(
                    &mut state.cheats.auto_save_on_pro,
                    hl(ui, "Auto-save on Professional"),
                ),
            );
        });
        draw_hotkey_warning(ui, state.hotkey_warning, &[HotkeySlot::QuickSave]);

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let skip_enabled = interactive && caps.skip_cutscenes;
            if ui
                .add_enabled(
                    skip_enabled,
                    egui::Button::new(hl(ui, "Skip current cutscene")),
                )
                .clicked()
            {
                state.actions.skip_cutscene_now = true;
            }
            ui.add_enabled(
                skip_enabled,
                egui::Checkbox::new(
                    &mut state.cheats.auto_skip_cutscenes,
                    hl(ui, "Auto-skip cutscenes"),
                ),
            );
            let skip_comms_enabled = interactive && caps.skip_comms;
            if ui
                .add_enabled(skip_comms_enabled, egui::Button::new(hl(ui, "Skip comms")))
                .clicked()
            {
                state.actions.skip_comms_now = true;
            }
            ui.add_enabled(
                skip_comms_enabled,
                egui::Checkbox::new(
                    &mut state.cheats.auto_skip_comms,
                    hl(ui, "Auto-skip comms"),
                ),
            );
            ui.separator();
            ui.add_enabled(
                interactive && caps.hide_ui,
                egui::Checkbox::new(&mut state.cheats.hide_ui, hl(ui, "Hide game HUD")),
            );
            ui.add_enabled(
                interactive && caps.blackout_pause_menu,
                egui::Checkbox::new(
                    &mut state.cheats.blackout_pause_menu,
                    hl(ui, "Blackout scene in Pause Menu"),
                ),
            );
        });
        ui.add_space(4.0);
        let inc_ui_id = egui::Id::unique("screenshot_include_ui");
        let mut include_ui = ui.data(|d| d.get_temp::<bool>(inc_ui_id)).unwrap_or(false);
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(hl(ui, "Screenshot"))
                .on_hover_text("Capture the current game frame to a PNG file")
                .clicked()
            {
                crate::screenshot::request_async(None, include_ui);
            }
            ui.checkbox(&mut include_ui, "Include UI")
                .on_hover_text("Include the Trainer overlay in the screenshot");
            if let Some(res) = crate::screenshot::last_result() {
                match res {
                    Ok(info) => {
                        let name = info
                            .path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("screenshot.png");
                        ui.weak(format!("{name} ({}x{})", info.width, info.height));
                        if ui
                            .small_button("Copy path")
                            .on_hover_text(info.path.to_string_lossy().as_ref())
                            .clicked()
                        {
                            ui.ctx().copy_text(info.path.to_string_lossy().into_owned());
                        }
                    }
                    Err(err) => {
                        ui.colored_label(
                            egui::Color32::from_rgb(235, 110, 110),
                            format!("Error: {err}"),
                        );
                    }
                }
            }
        });
        ui.data_mut(|d| d.insert_temp(inc_ui_id, include_ui));
    });
}

pub(super) fn draw_enemies_card(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    snapshot: Snapshot,
    interactive: bool,
) {
    let caps = snapshot.capabilities;
    World.card(ui, "ENEMIES & 3D ESP", |ui| {
        ui.horizontal_wrapped(|ui| {
            use CharacterSpawnStatus as Status;
            let status = snapshot.enemy_spawn;
            let blocked = if snapshot.game_cursor_active {
                Some("Close the game menu to spawn an enemy")
            } else {
                match status {
                    Status::Loading(_) | Status::Active(_) => {
                        Some("Wait for the current spawn to finish")
                    }
                    Status::Removing => Some("Wait for the current enemy to be removed"),
                    Status::Blocked(reason) => Some(reason),
                    Status::Unavailable => Some("Spawning is unavailable"),
                    Status::Ready | Status::Failed(_) => None,
                }
            };
            ui.menu_button(hl(ui, "Spawn enemy"), |ui| {
                let search_id = ui.make_persistent_id("enemy_spawn_search");
                let available_id = ui.make_persistent_id("enemy_spawn_available_only");
                let mut search = ui
                    .data(|data| data.get_temp::<String>(search_id))
                    .unwrap_or_default();
                let mut available_only = ui
                    .data(|data| data.get_temp::<bool>(available_id))
                    .unwrap_or(false);
                ui.set_min_width(260.0);
                ui.add(egui::TextEdit::singleline(&mut search).hint_text("Search name or code"));
                ui.checkbox(&mut available_only, "Available in this area only");
                ui.data_mut(|data| {
                    data.insert_temp(search_id, search.clone());
                    data.insert_temp(available_id, available_only);
                });
                let query = search.trim().to_lowercase();
                let available = snapshot
                    .enemy_spawn_catalog
                    .choices()
                    .filter(|(.., availability)| availability.disabled_reason().is_none())
                    .count();
                ui.weak(format!("{available} types available in this area"));
                ui.weak(
                    "Gray: unavailable here or requires a specific encounter. Hover for details.",
                );
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(340.0)
                    .show(ui, |ui| {
                        let mut shown = 0;
                        for (kind, code, name, availability) in
                            snapshot.enemy_spawn_catalog.choices()
                        {
                            if available_only && availability.disabled_reason().is_some() {
                                continue;
                            }
                            if !query.is_empty()
                                && !name.to_lowercase().contains(&query)
                                && !code.contains(&query)
                            {
                                continue;
                            }
                            shown += 1;
                            let label = format!("{name} ({code})");
                            let reason = availability.disabled_reason().or(blocked);
                            let response = ui.add_enabled(
                                interactive && reason.is_none(),
                                egui::Button::new(label),
                            );
                            let response = match reason {
                                Some(reason) => response.on_disabled_hover_text(reason),
                                None => response,
                            };
                            if response.clicked() {
                                state.actions.enemy_spawn =
                                    Some(CharacterSpawnAction::Spawn(SpawnCharacter::Enemy(kind)));
                                ui.close();
                            }
                        }
                        if shown == 0 {
                            ui.weak("No matching types");
                        }
                    });
            });
            match status {
                Status::Unavailable => {
                    ui.weak("Spawning unavailable");
                }
                Status::Blocked(reason) => {
                    ui.weak(reason);
                }
                Status::Ready => {}
                Status::Loading(kind) => {
                    ui.weak(format!("Spawning {}…", kind.name()));
                }
                Status::Active(kind) => {
                    ui.weak(format!("{} spawned", kind.name()));
                }
                Status::Removing => {
                    ui.weak("Removing enemy…");
                }
                Status::Failed(message) => {
                    ui.colored_label(Color32::LIGHT_RED, message);
                }
            }
            if snapshot.spawned_enemy_count > 0 {
                ui.weak(format!("{} spawned", snapshot.spawned_enemy_count));
            }
            if (snapshot.spawned_enemy_count > 0
                || matches!(status, Status::Active(_) | Status::Loading(_)))
                && ui
                    .add_enabled(interactive, egui::Button::new("Remove all spawned enemies"))
                    .clicked()
            {
                state.actions.enemy_spawn = Some(CharacterSpawnAction::Remove);
            }
        });
        ui.add_space(3.0);
        ui.add_enabled_ui(interactive && caps.enemies, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("Active enemies: {}", snapshot.active_enemy_count));
                ui.separator();
                ui.checkbox(
                    &mut state.cheats.one_hit_kill,
                    hl(ui, "One-hit kill (lock enemy HP to 1)"),
                );
                ui.checkbox(
                    &mut state.cheats.freeze_enemies,
                    hl(ui, "Freeze enemies in place"),
                );
                draw_inline_hotkey_control(
                    ui,
                    HotkeySlot::FreezeEnemies,
                    &mut state.display.freeze_enemies_key,
                    true,
                    state.capturing_hotkey,
                    state.bind_hotkey_slot,
                    state.cancel_bind_clicked,
                );
                if ui.button(hl(ui, "Set all enemies to 1 HP")).clicked() {
                    state.actions.weaken_all_enemies = true;
                }
            });
            draw_hotkey_warning(ui, state.hotkey_warning, &[HotkeySlot::FreezeEnemies]);

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(
                    &mut state.cheats.enemy_esp,
                    hl(ui, "3D Enemy ESP & Health Bars"),
                );
                ui.end_row();
                ui.label("Max range");
                ui.add_enabled(
                    state.cheats.enemy_esp,
                    Slider::new(
                        &mut state.cheats.esp_max_distance,
                        MIN_ESP_DISTANCE..=MAX_ESP_DISTANCE,
                    )
                    .fixed_decimals(0)
                    .suffix("m")
                    .themed(),
                );
            });

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(hl(ui, "Target:"));
                if ui
                    .selectable_label(state.cheats.enemy_kind_filter.is_none(), "All Enemies")
                    .clicked()
                {
                    state.cheats.enemy_kind_filter = None;
                }
                for entry in snapshot.enemy_kinds.iter().take(snapshot.enemy_kind_count) {
                    let selected = state.cheats.enemy_kind_filter == Some(entry.kind_id);
                    let label = match enemy_name(entry.kind_id as u32) {
                        Some(name) => format!("{name} ({})", entry.count),
                        None => format!("Kind #{} ({})", entry.kind_id, entry.count),
                    };
                    if ui.selectable_label(selected, label).clicked() {
                        state.cheats.enemy_kind_filter = Some(entry.kind_id);
                    }
                }
            });

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut state.cheats.enemy_invisible, hl(ui, "Enemy invisible"));
                if ui
                    .add_enabled(
                        caps.teleport,
                        egui::Button::new(hl(ui, "Move enemies to player")),
                    )
                    .clicked()
                {
                    state.actions.move_enemies_to_player = true;
                }
            });

            ui.add_space(3.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(hl(ui, "Enemy speed"));
                ui.add(
                    Slider::new(
                        &mut state.cheats.enemy_speed,
                        MIN_ENEMY_SPEED..=MAX_ENEMY_SPEED,
                    )
                    .step_by(0.05)
                    .fixed_decimals(2)
                    .suffix("x")
                    .themed(),
                );
                ui.end_row();
                ui.label(hl(ui, "Scale"));
                ui.add(
                    Slider::new(
                        &mut state.cheats.enemy_scale,
                        MIN_CHAR_SCALE..=MAX_CHAR_SCALE,
                    )
                    .step_by(0.05)
                    .fixed_decimals(2)
                    .suffix("x")
                    .themed(),
                );
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(hl(ui, "Enemy HP mult"));
                ui.add(
                    Slider::new(
                        &mut state.cheats.enemy_hp_multiplier,
                        MIN_ENEMY_HP_MULT..=MAX_ENEMY_HP_MULT,
                    )
                    .step_by(0.05)
                    .fixed_decimals(2)
                    .suffix("x")
                    .themed(),
                );
                if state.cheats.enemy_modifiers_active() && ui.button("Reset modifiers").clicked() {
                    state.cheats.enemy_speed = DEFAULT_ENEMY_SPEED;
                    state.cheats.enemy_scale = DEFAULT_CHAR_SCALE;
                    state.cheats.enemy_hp_multiplier = DEFAULT_ENEMY_HP_MULT;
                    state.cheats.enemy_invisible = false;
                }
            });
        });
    });
}

pub(super) fn draw_camera_card(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    snapshot: Snapshot,
    interactive: bool,
) {
    let caps = snapshot.capabilities;
    World.card(ui, "CAMERA (FOV, OFFSET & LASER)", |ui| {
        ui.add_enabled_ui(interactive && caps.laser_beam, |ui| {
            ui.checkbox(&mut state.cheats.laser_beam, hl(ui, "Laser beam"));
            if state.cheats.laser_beam {
                use crate::config::LaserMode;
                ui.horizontal_wrapped(|ui| {
                    let mode = &mut state.cheats.laser_mode;
                    ui.label(hl(ui, "Laser mode"));
                    ui.selectable_value(mode, LaserMode::Muzzle, hl(ui, "Muzzle"));
                    ui.selectable_value(mode, LaserMode::Scope, hl(ui, "Scope (experimental)"));
                    ui.selectable_value(mode, LaserMode::PureScope, hl(ui, "Pure Scope"));
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(hl(ui, "Laser color"));
                    ui.add_enabled_ui(!state.cheats.laser_rainbow, |ui| {
                        ui.color_edit_button_srgb(&mut state.cheats.laser_color);
                    });
                    ui.checkbox(&mut state.cheats.laser_rainbow, hl(ui, "Rainbow cycle"));
                });
            }
        });
        ui.add_enabled_ui(interactive && caps.third_person_rifle_aim, |ui| {
            ui.checkbox(
                &mut state.cheats.third_person_rifle_aim,
                hl(ui, "Third-person rifle aim"),
            );
        });
        // 1. FOV multiplier & offset
        ui.add_enabled_ui(interactive && caps.camera_fov, |ui| {
            ui.horizontal_wrapped(|ui| {
                let live_fov = snapshot
                    .current_fov
                    .map_or_else(|| "—".to_string(), |v| format!("{v:.1}°"));
                ui.label(format!("Live FOV: {live_fov}"));
                ui.end_row();
                ui.label(hl(ui, "FOV mult"));
                ui.add(
                    Slider::new(
                        &mut state.cheats.fov_multiplier,
                        MIN_FOV_MULTIPLIER..=MAX_FOV_MULTIPLIER,
                    )
                    .step_by(0.05)
                    .fixed_decimals(2)
                    .suffix("x")
                    .themed(),
                );
                ui.end_row();
                ui.label("FOV offset");
                ui.add(
                    Slider::new(
                        &mut state.cheats.fov_offset,
                        MIN_FOV_OFFSET..=MAX_FOV_OFFSET,
                    )
                    .step_by(1.0)
                    .fixed_decimals(0)
                    .suffix("°")
                    .themed(),
                );
                let fov_modified = (state.cheats.fov_multiplier - DEFAULT_FOV_MULTIPLIER).abs()
                    > 0.001
                    || (state.cheats.fov_offset - DEFAULT_FOV_OFFSET).abs() > 0.01;
                if ui
                    .add_enabled(fov_modified, egui::Button::new("Reset FOV"))
                    .clicked()
                {
                    state.cheats.fov_multiplier = DEFAULT_FOV_MULTIPLIER;
                    state.cheats.fov_offset = DEFAULT_FOV_OFFSET;
                }
            });
        });

        ui.separator();

        // 2. Camera distance & shoulder X/Y/Z offset
        ui.add_enabled_ui(interactive && caps.camera_offset, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Distance offset");
                ui.add(
                    Slider::new(
                        &mut state.cheats.camera_distance_offset,
                        MIN_CAMERA_DISTANCE_OFFSET..=MAX_CAMERA_DISTANCE_OFFSET,
                    )
                    .step_by(0.05)
                    .fixed_decimals(2)
                    .suffix("m")
                    .themed(),
                );
                let offset_modified =
                    (state.cheats.camera_distance_offset - DEFAULT_CAMERA_DISTANCE_OFFSET).abs()
                        > 0.001
                        || state.cheats.camera_offset.iter().any(|v| v.abs() > 0.001);
                if ui
                    .add_enabled(offset_modified, egui::Button::new("Reset offset"))
                    .clicked()
                {
                    state.cheats.camera_distance_offset = DEFAULT_CAMERA_DISTANCE_OFFSET;
                    state.cheats.camera_offset = [0.0, 0.0, 0.0];
                }
            });

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Shoulder offset:");
                for ((label, color), axis) in [
                    ("X", AXIS_X_COLOR),
                    ("Y", AXIS_Y_COLOR),
                    ("Z", AXIS_Z_COLOR),
                ]
                .into_iter()
                .zip(state.cheats.camera_offset.iter_mut())
                {
                    ui.label(RichText::new(label).strong().color(color));
                    ui.add(
                        DragValue::new(axis)
                            .range(MIN_CAMERA_AXIS_OFFSET..=MAX_CAMERA_AXIS_OFFSET)
                            .speed(0.02)
                            .fixed_decimals(2)
                            .suffix("m"),
                    );
                }
            });

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(
                    &mut state.cheats.camera_always_same,
                    hl(ui, "Always same settings while aiming"),
                );
            });
            ui.add_enabled_ui(!state.cheats.camera_always_same, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(hl(ui, "Aim FOV"));
                    ui.add(
                        Slider::new(
                            &mut state.cheats.aim_fov_offset,
                            MIN_FOV_OFFSET..=MAX_FOV_OFFSET,
                        )
                        .step_by(1.0)
                        .fixed_decimals(0)
                        .suffix("°")
                        .themed(),
                    );
                    ui.end_row();
                    ui.label(hl(ui, "Aim dist"));
                    ui.add(
                        Slider::new(
                            &mut state.cheats.aim_camera_distance_offset,
                            MIN_CAMERA_DISTANCE_OFFSET..=MAX_CAMERA_DISTANCE_OFFSET,
                        )
                        .step_by(0.05)
                        .fixed_decimals(2)
                        .suffix("m")
                        .themed(),
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(hl(ui, "Aim offset:"));
                    for ((label, color), axis) in [
                        ("X", AXIS_X_COLOR),
                        ("Y", AXIS_Y_COLOR),
                        ("Z", AXIS_Z_COLOR),
                    ]
                    .into_iter()
                    .zip(state.cheats.aim_camera_offset.iter_mut())
                    {
                        ui.label(RichText::new(label).strong().color(color));
                        ui.add(
                            DragValue::new(axis)
                                .range(MIN_CAMERA_AXIS_OFFSET..=MAX_CAMERA_AXIS_OFFSET)
                                .speed(0.02)
                                .fixed_decimals(2)
                                .suffix("m"),
                        );
                    }
                    let aim_modified = (state.cheats.aim_fov_offset - DEFAULT_FOV_OFFSET).abs()
                        > 0.01
                        || (state.cheats.aim_camera_distance_offset
                            - DEFAULT_CAMERA_DISTANCE_OFFSET)
                            .abs()
                            > 0.001
                        || state
                            .cheats
                            .aim_camera_offset
                            .iter()
                            .any(|v| v.abs() > 0.001);
                    if aim_modified && ui.button("Reset aim").clicked() {
                        state.cheats.aim_fov_offset = DEFAULT_FOV_OFFSET;
                        state.cheats.aim_camera_distance_offset = DEFAULT_CAMERA_DISTANCE_OFFSET;
                        state.cheats.aim_camera_offset = [0.0, 0.0, 0.0];
                    }
                });
            });
        });
    });
}

pub(super) fn draw_free_cam_card(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    snapshot: Snapshot,
    interactive: bool,
) {
    let caps = snapshot.capabilities;
    World.card(ui, "FREE CAMERA", |ui| {
        ui.add_enabled_ui(interactive && caps.free_cam, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut state.cheats.free_cam, hl(ui, "Free Camera"));
                draw_inline_hotkey_control(
                    ui,
                    HotkeySlot::FreeCamToggle,
                    &mut state.display.free_cam_toggle_key,
                    true,
                    state.capturing_hotkey,
                    state.bind_hotkey_slot,
                    state.cancel_bind_clicked,
                );
                ui.separator();
                ui.add_enabled(
                    state.cheats.free_cam,
                    egui::Checkbox::new(&mut state.cheats.free_cam_lock, "Lock camera"),
                );
                draw_inline_hotkey_control(
                    ui,
                    HotkeySlot::FreeCamLock,
                    &mut state.display.free_cam_lock_key,
                    true,
                    state.capturing_hotkey,
                    state.bind_hotkey_slot,
                    state.cancel_bind_clicked,
                );
                ui.separator();
                ui.add_enabled(
                    state.cheats.free_cam,
                    egui::Checkbox::new(
                        &mut state.cheats.free_cam_freeze_player,
                        "Freeze player while flying",
                    ),
                );
            });
            draw_hotkey_warning(
                ui,
                state.hotkey_warning,
                &[HotkeySlot::FreeCamToggle, HotkeySlot::FreeCamLock],
            );

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Fly speed");
                ui.add(
                    Slider::new(
                        &mut state.cheats.free_cam_speed,
                        MIN_FREECAM_SPEED..=MAX_FREECAM_SPEED,
                    )
                    .step_by(0.5)
                    .fixed_decimals(1)
                    .suffix(" m/s")
                    .themed(),
                );
                ui.end_row();
                ui.label("Look sens");
                ui.add(
                    Slider::new(
                        &mut state.cheats.free_cam_sensitivity,
                        MIN_FREECAM_SENSITIVITY..=MAX_FREECAM_SENSITIVITY,
                    )
                    .step_by(0.01)
                    .fixed_decimals(2)
                    .themed(),
                );
            });

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(state.cheats.free_cam, egui::Button::new("Reset roll"))
                    .clicked()
                {
                    state.actions.reset_free_cam_roll = true;
                }
                if ui
                    .add_enabled(
                        state.cheats.free_cam && caps.teleport,
                        egui::Button::new("Teleport player to FreeCam"),
                    )
                    .clicked()
                {
                    state.actions.teleport_player_to_free_cam = true;
                }
                if ui
                    .add_enabled(
                        state.cheats.free_cam && caps.teleport_partner,
                        egui::Button::new("Teleport partner to FreeCam"),
                    )
                    .clicked()
                {
                    state.actions.teleport_partner_to_free_cam = true;
                }
                if let Some([x, y, z]) = snapshot.free_cam_pos {
                    ui.label(
                        RichText::new(format!("Cam: {x:.1}, {y:.1}, {z:.1}"))
                            .small()
                            .color(Color32::from_rgb(160, 175, 190)),
                    );
                }
            });

            ui.add_space(2.0);
            ui.label(
                RichText::new(
                    "Controls (unfocused / hidden): WASD move | E/Space up | Q/C down | Shift fast | Ctrl slow | Mouse look | RMB+Mouse roll",
                )
                .small()
                .color(Color32::from_rgb(145, 155, 170)),
            );
        });
    });
}

pub(super) fn draw_lighting_card(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    snapshot: Snapshot,
    interactive: bool,
) {
    let caps = snapshot.capabilities;
    World.card(ui, "LIGHTING & STUDIO LIGHTS", |ui| {
        // 1. Exposure & ToneMapping
        ui.add_enabled_ui(interactive && caps.lighting_tonemap, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut state.cheats.manual_exposure, hl(ui, "Manual EV"));
                ui.add_enabled(
                    state.cheats.manual_exposure,
                    Slider::new(
                        &mut state.cheats.exposure_ev,
                        MIN_EXPOSURE_EV..=MAX_EXPOSURE_EV,
                    )
                    .step_by(0.1)
                    .fixed_decimals(1)
                    .suffix(" EV")
                    .themed(),
                );
                ui.checkbox(
                    &mut state.cheats.disable_vignette,
                    hl(ui, "Disable vignette"),
                )
                .on_hover_text("Remove screen-edge darkening (lens vignette)");
            });

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(hl(ui, "Vignette brightness"));
                ui.end_row();
                ui.add_enabled(
                    !state.cheats.disable_vignette,
                    Slider::new(
                        &mut state.cheats.vignette_brightness,
                        MIN_VIGNETTE_BRIGHTNESS..=MAX_VIGNETTE_BRIGHTNESS,
                    )
                    .step_by(0.05)
                    .fixed_decimals(2)
                    .themed(),
                )
                .on_hover_text(
                    "Adjust vignette strength (-1.0 dark edges, 0.0 default, +1.0 bright edges)",
                );
                ui.end_row();
                ui.label(hl(ui, "Contrast"));
                ui.add(
                    Slider::new(
                        &mut state.cheats.tone_contrast,
                        MIN_TONE_CONTRAST..=MAX_TONE_CONTRAST,
                    )
                    .step_by(0.05)
                    .fixed_decimals(2)
                    .themed(),
                );
                let tm_modified = state.cheats.manual_exposure
                    || (state.cheats.tone_contrast - DEFAULT_TONE_CONTRAST).abs() > 0.01
                    || state.cheats.disable_vignette
                    || (state.cheats.vignette_brightness - DEFAULT_VIGNETTE_BRIGHTNESS).abs()
                        > 0.01;
                if ui
                    .add_enabled(tm_modified, egui::Button::new("Reset exposure"))
                    .clicked()
                {
                    state.cheats.manual_exposure = false;
                    state.cheats.exposure_ev = DEFAULT_EXPOSURE_EV;
                    state.cheats.tone_contrast = DEFAULT_TONE_CONTRAST;
                    state.cheats.disable_vignette = false;
                    state.cheats.vignette_brightness = DEFAULT_VIGNETTE_BRIGHTNESS;
                }
            });
        });

        ui.separator();

        // 2. Flashlight Mode & Enhancer
        ui.add_enabled_ui(interactive && caps.flashlight, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(hl(ui, "Flashlight:"));
                for (mode, label) in [
                    (FlashlightMode::Auto, "Auto"),
                    (FlashlightMode::ForceOn, "Force On"),
                    (FlashlightMode::ForceOff, "Force Off"),
                ] {
                    if ui
                        .selectable_label(state.cheats.flashlight == mode, label)
                        .clicked()
                    {
                        state.cheats.flashlight = mode;
                    }
                }
            });
        });

        ui.add_space(4.0);
        ui.add_enabled_ui(interactive && caps.lighting_flashlight, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Intensity");
                ui.add(
                    Slider::new(
                        &mut state.cheats.flashlight_intensity,
                        MIN_FLASHLIGHT_INTENSITY..=MAX_FLASHLIGHT_INTENSITY,
                    )
                    .step_by(0.1)
                    .fixed_decimals(1)
                    .suffix("x")
                    .themed(),
                );
                ui.end_row();
                ui.label("Range");
                ui.add(
                    Slider::new(
                        &mut state.cheats.flashlight_range,
                        MIN_FLASHLIGHT_RANGE..=MAX_FLASHLIGHT_RANGE,
                    )
                    .step_by(0.1)
                    .fixed_decimals(1)
                    .suffix("x")
                    .themed(),
                );
            });

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Cone (0=auto)");
                ui.add(
                    Slider::new(&mut state.cheats.flashlight_cone, 0.0..=MAX_FLASHLIGHT_CONE)
                        .step_by(1.0)
                        .fixed_decimals(0)
                        .suffix("°")
                        .themed(),
                );
                ui.checkbox(&mut state.cheats.flashlight_tint_enabled, "Tint");
                if state.cheats.flashlight_tint_enabled {
                    ui.color_edit_button_rgb(&mut state.cheats.flashlight_color);
                }
                if ui
                    .add_enabled(
                        state.cheats.flashlight_overrides_active(),
                        egui::Button::new("Reset"),
                    )
                    .clicked()
                {
                    state.cheats.flashlight_intensity = DEFAULT_FLASHLIGHT_INTENSITY;
                    state.cheats.flashlight_range = DEFAULT_FLASHLIGHT_RANGE;
                    state.cheats.flashlight_cone = 0.0;
                    state.cheats.flashlight_tint_enabled = false;
                    state.cheats.flashlight_color = [1.0, 1.0, 1.0];
                }
            });

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(hl(ui, "Player Backlight:"));
                ui.checkbox(&mut state.cheats.player_backlight_disable, "Disable");
                ui.end_row();
                ui.add_enabled(
                    !state.cheats.player_backlight_disable,
                    Slider::new(
                        &mut state.cheats.player_backlight_intensity,
                        MIN_BACKLIGHT_INTENSITY..=MAX_BACKLIGHT_INTENSITY,
                    )
                    .step_by(0.1)
                    .fixed_decimals(1)
                    .suffix("x")
                    .themed(),
                );
                ui.add_enabled(
                    !state.cheats.player_backlight_disable,
                    egui::Checkbox::new(&mut state.cheats.player_backlight_tint_enabled, "Tint"),
                );
                if state.cheats.player_backlight_tint_enabled
                    && !state.cheats.player_backlight_disable
                {
                    ui.color_edit_button_rgb(&mut state.cheats.player_backlight_color);
                }
                if ui
                    .add_enabled(
                        state.cheats.player_backlight_overrides_active(),
                        egui::Button::new("Reset"),
                    )
                    .clicked()
                {
                    state.cheats.player_backlight_disable = false;
                    state.cheats.player_backlight_intensity = DEFAULT_BACKLIGHT_INTENSITY;
                    state.cheats.player_backlight_tint_enabled = false;
                    state.cheats.player_backlight_color = [1.0, 1.0, 1.0];
                }
            });
        });

        ui.separator();

        // 3. Scene Lights & Darkroom
        ui.add_enabled_ui(interactive && caps.lighting_scene, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut state.cheats.darkroom_mode, hl(ui, "Darkroom mode"))
                    .on_hover_text("Turn off the scene lights");
                ui.end_row();
                ui.label("Sun");
                ui.add_enabled(
                    !state.cheats.darkroom_mode,
                    Slider::new(
                        &mut state.cheats.sun_intensity,
                        MIN_SUN_INTENSITY..=MAX_SUN_INTENSITY,
                    )
                    .step_by(0.05)
                    .fixed_decimals(2)
                    .suffix("x")
                    .themed(),
                );
                ui.add_enabled(
                    !state.cheats.darkroom_mode,
                    egui::Checkbox::new(&mut state.cheats.sun_tint_enabled, "Tint"),
                );
                if state.cheats.sun_tint_enabled && !state.cheats.darkroom_mode {
                    ui.color_edit_button_rgb(&mut state.cheats.sun_color);
                }
                if ui
                    .add_enabled(
                        state.cheats.sun_overrides_active(),
                        egui::Button::new("Reset sun"),
                    )
                    .clicked()
                {
                    state.cheats.sun_intensity = DEFAULT_SUN_INTENSITY;
                    state.cheats.sun_tint_enabled = false;
                    state.cheats.sun_color = [1.0, 1.0, 1.0];
                }
            });

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(hl(ui, "Shadow coarseness"));
                ui.end_row();
                ui.add(
                    Slider::new(
                        &mut state.cheats.shadow_coarseness,
                        MIN_SHADOW_COARSENESS..=MAX_SHADOW_COARSENESS,
                    )
                    .step_by(0.05)
                    .fixed_decimals(2)
                    .suffix("x")
                    .themed(),
                );
                ui.end_row();
                ui.label(hl(ui, "Lighting distance"));
                ui.add(
                    Slider::new(
                        &mut state.cheats.lighting_distance,
                        MIN_LIGHTING_DISTANCE..=MAX_LIGHTING_DISTANCE,
                    )
                    .step_by(0.1)
                    .fixed_decimals(1)
                    .suffix("x")
                    .themed(),
                );
                if ((state.cheats.shadow_coarseness - DEFAULT_SHADOW_COARSENESS).abs() > 0.01
                    || (state.cheats.lighting_distance - DEFAULT_LIGHTING_DISTANCE).abs() > 0.01)
                    && ui.button("Reset").clicked()
                {
                    state.cheats.shadow_coarseness = DEFAULT_SHADOW_COARSENESS;
                    state.cheats.lighting_distance = DEFAULT_LIGHTING_DISTANCE;
                }
            });

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(hl(ui, "Lantern:"));
                for (style, label) in LanternStyle::ALL {
                    if ui
                        .add_enabled(
                            caps.lantern,
                            egui::Button::selectable(state.cheats.lantern_style == style, label),
                        )
                        .clicked()
                    {
                        state.cheats.lantern_style = style;
                    }
                }
            });
        });

        ui.separator();

        // 4. Studio Light Placer
        ui.add_enabled_ui(interactive && caps.lighting_studio, |ui| {
            let count = snapshot.studio_light_count;
            let can_spawn = count < MAX_STUDIO_LIGHTS;
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    super::hl_alias(
                        ui,
                        &format!("Studio Lights ({count}/{MAX_STUDIO_LIGHTS})"),
                        &["spawn", "place", "add light", "create light"],
                    ),
                );
                if ui
                    .add_enabled(can_spawn, egui::Button::new("+ Point (Cam)"))
                    .clicked()
                {
                    state.actions.studio_light = Some(StudioLightAction::Spawn {
                        kind: StudioLightKind::Point,
                        origin: StudioLightOrigin::Camera,
                    });
                }
                if ui
                    .add_enabled(can_spawn, egui::Button::new("+ Spot (Cam)"))
                    .clicked()
                {
                    state.actions.studio_light = Some(StudioLightAction::Spawn {
                        kind: StudioLightKind::Spot,
                        origin: StudioLightOrigin::Camera,
                    });
                }
                if ui
                    .add_enabled(can_spawn, egui::Button::new("+ Point (Player)"))
                    .clicked()
                {
                    state.actions.studio_light = Some(StudioLightAction::Spawn {
                        kind: StudioLightKind::Point,
                        origin: StudioLightOrigin::Player,
                    });
                }
                if ui
                    .add_enabled(can_spawn, egui::Button::new("+ Spot (Player)"))
                    .clicked()
                {
                    state.actions.studio_light = Some(StudioLightAction::Spawn {
                        kind: StudioLightKind::Spot,
                        origin: StudioLightOrigin::Player,
                    });
                }
                if ui
                    .add_enabled(count > 0, egui::Button::new("Clear all"))
                    .clicked()
                {
                    state.actions.studio_light = Some(StudioLightAction::ClearAll);
                }
            });

            for &original in snapshot.studio_lights.iter().take(count) {
                let mut light = original;
                let kind_tag = match light.kind {
                    StudioLightKind::Point => "Point",
                    StudioLightKind::Spot => "Spot",
                };

                ui.add_space(4.0);
                ui.group(|ui| {
                    ui.push_id(light.id, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.checkbox(&mut light.enabled, format!("#{} {kind_tag}", light.id));
                            ui.color_edit_button_rgb(&mut light.color);
                            ui.checkbox(&mut light.shadow, "Shadow");
                            if ui.button("-> Cam").clicked() {
                                state.actions.studio_light = Some(StudioLightAction::MoveTo {
                                    id: light.id,
                                    origin: StudioLightOrigin::Camera,
                                });
                            }
                            if ui.button("-> Player").clicked() {
                                state.actions.studio_light = Some(StudioLightAction::MoveTo {
                                    id: light.id,
                                    origin: StudioLightOrigin::Player,
                                });
                            }
                            if ui
                                .add(egui::Button::new(
                                    RichText::new("x").color(Color32::from_rgb(235, 130, 130)),
                                ))
                                .on_hover_text("Delete light")
                                .clicked()
                            {
                                state.actions.studio_light =
                                    Some(StudioLightAction::Remove(light.id));
                            }
                        });

                        ui.horizontal_wrapped(|ui| {
                            ui.label("Int");
                            ui.add(
                                DragValue::new(&mut light.intensity)
                                    .range(0.0..=500.0)
                                    .speed(0.5)
                                    .fixed_decimals(1),
                            );
                            ui.label("Radius");
                            ui.add(
                                DragValue::new(&mut light.radius)
                                    .range(0.5..=80.0)
                                    .speed(0.2)
                                    .fixed_decimals(1)
                                    .suffix("m"),
                            );
                            if light.kind == StudioLightKind::Spot {
                                ui.label("Cone");
                                ui.add(
                                    DragValue::new(&mut light.cone)
                                        .range(10.0..=150.0)
                                        .speed(1.0)
                                        .fixed_decimals(0)
                                        .suffix("°"),
                                );
                            }
                            for ((axis_lbl, color), axis) in [
                                ("X", AXIS_X_COLOR),
                                ("Y", AXIS_Y_COLOR),
                                ("Z", AXIS_Z_COLOR),
                            ]
                            .into_iter()
                            .zip(light.pos.iter_mut())
                            {
                                ui.label(RichText::new(axis_lbl).strong().color(color));
                                ui.add(DragValue::new(axis).speed(0.05).fixed_decimals(2));
                            }
                        });
                    });
                });

                if light != original && state.actions.studio_light.is_none() {
                    state.actions.studio_light = Some(StudioLightAction::Update(light));
                }
            }
        });

        ui.separator();

        // 5. Light Diagnostics
        ui.add_enabled_ui(interactive, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(
                    &mut state.cheats.light_debug_overlay,
                    "Debug lights (3D + HUD)",
                );
                if ui.button("Dump lights to log").clicked() {
                    state.actions.dump_lights_to_log = true;
                }
            });
        });
    });
}

fn format_merc_secs(secs: f32) -> String {
    let clamped = secs.max(0.0);
    let mins = (clamped / 60.0).floor() as u32;
    let rem = clamped - (mins as f32) * 60.0;
    format!("{mins:02}:{rem:04.1}")
}

pub(super) fn draw_mercenaries_card(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    snapshot: Snapshot,
    interactive: bool,
) {
    let merc = snapshot.mercenaries;
    let can_act = interactive && merc.active;

    World.card(ui, "THE MERCENARIES", |ui| {
        ui.horizontal_wrapped(|ui| {
            if merc.active {
                let status_text = if merc.is_game_active {
                    "Active"
                } else {
                    "Loaded (Paused / Standby)"
                };
                ui.colored_label(Color32::from_rgb(110, 220, 130), status_text);
                ui.colored_label(
                    Color32::from_gray(170),
                    format!(
                        "| Left: {}  |  Score: {}  |  Combo: {} (Max {})  |  Kills: {}/{}",
                        format_merc_secs(merc.time_left),
                        merc.score,
                        merc.combo_count,
                        merc.max_combo_count,
                        merc.kills,
                        merc.spawn_max,
                    ),
                );
            } else {
                ui.colored_label(
                    Color32::from_gray(150),
                    "Not in Mercenaries mode (toggles below can be pre-armed)",
                );
            }
        });

        // Persistent toggles (always editable even before starting a Mercenaries run)
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(
                &mut state.cheats.merc_freeze_timer,
                hl(ui, "Freeze time left"),
            );
            ui.checkbox(
                &mut state.cheats.merc_freeze_combo_timer,
                hl(ui, "Freeze combo timer"),
            );
            ui.checkbox(
                &mut state.cheats.merc_freeze_mayhem_timer,
                hl(ui, "Freeze Mayhem timer"),
            );
            ui.checkbox(
                &mut state.cheats.merc_max_mayhem_gauge,
                hl(ui, "Max Mayhem gauge"),
            );
        });

        if !merc.active {
            return;
        }

        ui.separator();

        // 1. Timer controls
        let left_id = egui::Id::unique("merc_time_left_in");
        let spent_id = egui::Id::unique("merc_time_spent_in");
        let mut left_in = ui.data(|d| d.get_temp::<f32>(left_id)).unwrap_or(180.0);
        let mut spent_in = ui.data(|d| d.get_temp::<f32>(spent_id)).unwrap_or(0.0);

        ui.horizontal_wrapped(|ui| {
            ui.label(hl(ui, "Time Left"));
            ui.monospace(format_merc_secs(merc.time_left));
            if ui
                .add_enabled(can_act, egui::Button::new("+30s").small())
                .clicked()
            {
                state.actions.merc_add_time_left = Some(30.0);
            }
            if ui
                .add_enabled(can_act, egui::Button::new("+60s").small())
                .clicked()
            {
                state.actions.merc_add_time_left = Some(60.0);
            }
            ui.add_enabled(
                can_act,
                egui::DragValue::new(&mut left_in)
                    .range(0.0..=5999.0)
                    .speed(1.0)
                    .suffix(" s"),
            );
            if ui
                .add_enabled(can_act, egui::Button::new("Set").small())
                .clicked()
            {
                state.actions.merc_set_time_left = Some(left_in);
            }
            ui.separator();
            ui.label(hl(ui, "Spent"));
            ui.monospace(format_merc_secs(merc.time_spent));
            ui.add_enabled(
                can_act,
                egui::DragValue::new(&mut spent_in)
                    .range(0.0..=5999.0)
                    .speed(1.0)
                    .suffix(" s"),
            );
            if ui
                .add_enabled(can_act, egui::Button::new("Set").small())
                .clicked()
            {
                state.actions.merc_set_time_spent = Some(spent_in);
            }
        });
        ui.data_mut(|d| {
            d.insert_temp(left_id, left_in);
            d.insert_temp(spent_id, spent_in);
        });

        // 2. Kill count
        let kills_id = egui::Id::unique("merc_kills_in");
        let mut kills_in = ui
            .data(|d| d.get_temp::<i32>(kills_id))
            .unwrap_or(merc.kills);

        ui.horizontal_wrapped(|ui| {
            ui.label(hl(ui, "Kills"));
            ui.add_enabled(
                can_act,
                egui::DragValue::new(&mut kills_in)
                    .range(0..=merc.spawn_max.max(999))
                    .speed(1.0),
            );
            if ui
                .add_enabled(can_act, egui::Button::new("Set").small())
                .clicked()
            {
                state.actions.merc_set_kills = Some(kills_in);
            }
        });
        ui.data_mut(|d| d.insert_temp(kills_id, kills_in));

        // 3. Combo
        let combo_id = egui::Id::unique("merc_combo_in");
        let max_combo_id = egui::Id::unique("merc_max_combo_in");
        let mut combo_in = ui.data(|d| d.get_temp::<i32>(combo_id)).unwrap_or(150);
        let mut max_combo_in = ui.data(|d| d.get_temp::<i32>(max_combo_id)).unwrap_or(150);

        ui.horizontal_wrapped(|ui| {
            ui.label(hl(ui, "Combo"));
            if merc.is_combo {
                ui.monospace(format!(
                    "{} ({:.1}/{:.1}s)",
                    merc.combo_count, merc.combo_timer, merc.combo_limit
                ));
            }
            ui.add_enabled(
                can_act,
                egui::DragValue::new(&mut combo_in)
                    .range(0..=9999)
                    .speed(1.0),
            );
            if ui
                .add_enabled(can_act, egui::Button::new("Set").small())
                .clicked()
            {
                state.actions.merc_set_combo = Some(combo_in);
            }
            ui.separator();
            ui.label(hl(ui, "Max combo"));
            ui.add_enabled(
                can_act,
                egui::DragValue::new(&mut max_combo_in)
                    .range(0..=9999)
                    .speed(1.0),
            );
            if ui
                .add_enabled(can_act, egui::Button::new("Set").small())
                .clicked()
            {
                state.actions.merc_set_max_combo = Some(max_combo_in);
            }
        });
        ui.data_mut(|d| {
            d.insert_temp(combo_id, combo_in);
            d.insert_temp(max_combo_id, max_combo_in);
        });

        // 4. Mayhem (Bullet Rush)
        ui.horizontal_wrapped(|ui| {
            ui.label(hl(ui, "Mayhem"));
            ui.monospace(format!(
                "Gauge {}/{} ({}/{})",
                merc.mayhem_gauges,
                merc.mayhem_max_gauges,
                merc.mayhem_points,
                merc.mayhem_points_max,
            ));
            if merc.mayhem_active {
                ui.colored_label(
                    Color32::from_rgb(255, 190, 90),
                    format!("ACTIVE {:.1}/{:.1}s", merc.mayhem_timer, merc.mayhem_limit),
                );
            }
            if ui
                .add_enabled(can_act, egui::Button::new("Fill gauge").small())
                .clicked()
            {
                state.actions.merc_fill_mayhem = true;
            }
            if !merc.mayhem_active {
                if ui
                    .add_enabled(can_act, egui::Button::new("Start Mayhem").small())
                    .clicked()
                {
                    state.actions.merc_start_mayhem = true;
                }
            } else if ui
                .add_enabled(can_act, egui::Button::new("End Mayhem").small())
                .clicked()
            {
                state.actions.merc_end_mayhem = true;
            }
        });
    });
}
