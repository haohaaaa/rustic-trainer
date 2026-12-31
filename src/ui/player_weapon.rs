use egui::{Color32, DragValue, RichText, Slider, Ui};

use super::CategoryTab::{Player, Weapon};
use super::theme::TrainerSlider;
use crate::Snapshot;
use crate::config::{
    ActionVoiceLanguage, ActionVoicePreset, CheatSettings, DEFAULT_CHAR_SCALE,
    DEFAULT_PLAYER_TIME_SCALE, DEFAULT_SPEED, DEFAULT_WEAPON_RATE, LookAtMode, MAX_BLINK_DISTANCE,
    MAX_CHAR_SCALE, MAX_NOCLIP_SPEED, MAX_PLAYER_TIME_SCALE, MAX_SPEED, MAX_WEAPON_RATE,
    MIN_BLINK_DISTANCE, MIN_CHAR_SCALE, MIN_NOCLIP_SPEED, MIN_PARTNER_SPEED, MIN_PLAYER_TIME_SCALE,
    MIN_SPEED, MIN_WEAPON_RATE, MotionBankPreset, MotionFavorite, SkeletonPreset,
};
use crate::game::{
    ActionRequests, CharacterSpawnAction, CharacterSpawnStatus, GroundRecoveryStatus,
    MeshPartsAction, MeshPartsBatchAction, MeshPartsChange, MeshPartsView, MotionPlayRequest,
    MotionTarget, OutfitStatus, PartnerControlStatus, PlayerControlAction, PlayerControlStatus,
    PlayerControlView, PlayerOutfitView, SpawnCharacter, playable_kind_label,
};
use crate::input::HotkeySlot;

use super::{
    AXIS_X_COLOR, AXIS_Y_COLOR, AXIS_Z_COLOR, AimTargetKind, SceneEntry, UiState, WaypointEntry,
    draw_hotkey_warning, draw_inline_hotkey_control, draw_speed_control, hl,
};

pub(super) fn draw_god_and_move_speed_card(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    snapshot: Snapshot,
    interactive: bool,
) {
    let caps = snapshot.capabilities;
    Player.card(ui, "SURVIVABILITY & MOVEMENT", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled(
                interactive && caps.god_mode,
                egui::Checkbox::new(
                    &mut state.cheats.god_mode,
                    hl(ui, "God mode (Invincible + No damage)"),
                ),
            );
            ui.separator();
            ui.add_enabled(
                interactive,
                egui::Checkbox::new(&mut state.cheats.player_mayhem, hl(ui, "Player Mayhem")),
            )
            .on_hover_text(
                "Mayhem overdrive: +35% move speed, +50% fire & reload rate, infinite ammo",
            );
        });
        ui.add_space(3.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled(
                interactive,
                egui::Checkbox::new(
                    &mut state.cheats.no_stagger_anti_grab,
                    hl(ui, "No stagger / Anti-grab"),
                ),
            )
            .on_hover_text("Super armor: disables hit flinch/knockback and rejects enemy grabs");
            ui.add_enabled(
                interactive && caps.move_speed,
                egui::Checkbox::new(
                    &mut state.cheats.easy_perfect_parry,
                    hl(ui, "Easy perfect parry"),
                ),
            )
            .on_hover_text("Extends parry accept window to 5.0s and removes parry cooldown");
            ui.add_enabled(
                interactive && caps.enemies,
                egui::Checkbox::new(
                    &mut state.cheats.instant_stagger,
                    hl(ui, "Instant stagger (Melee)"),
                ),
            )
            .on_hover_text("Drops enemy wince/stopping resistance so any hit enables melee kick");
        });
        ui.add_space(3.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled(
                interactive,
                egui::Checkbox::new(
                    &mut state.cheats.auto_parry_dodge,
                    hl(ui, "Auto Parry / Dodge"),
                ),
            )
            .on_hover_text(
                "Automatically triggers perfect parry and evade whenever an incoming attack sign activates",
            );
            ui.add_enabled(
                interactive,
                egui::Checkbox::new(
                    &mut state.cheats.melee_on_demand,
                    hl(ui, "Melee on demand"),
                ),
            )
            .on_hover_text(
                "Forces nearby enemies to show the native F melee prompt (RoundKick / Kick) without staggering first",
            );
            for (kind, label) in [
                (crate::config::MeleeOnDemandType::RoundKick, "RoundKick"),
                (crate::config::MeleeOnDemandType::Kick, "Kick"),
            ] {
                if ui
                    .add_enabled(
                        interactive && state.cheats.melee_on_demand,
                        egui::Button::selectable(state.cheats.melee_on_demand_type == kind, label),
                    )
                    .clicked()
                {
                    state.cheats.melee_on_demand_type = kind;
                }
            }
            ui.add_enabled(
                interactive && state.cheats.melee_on_demand,
                egui::Checkbox::new(
                    &mut state.cheats.melee_on_demand_include_dead,
                    hl(ui, "Include dead"),
                ),
            )
            .on_hover_text("Also allow melee prompt on dead enemy bodies (default off)");
        });
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            ui.weak("Pose / air:");
            if ui
                .add_enabled(interactive, egui::Button::new("Kick").small())
                .on_hover_text("Trigger melee kick (locks nearby enemy or plays in air)")
                .clicked()
            {
                state.actions.trigger_melee_kick = true;
            }
            if ui
                .add_enabled(interactive, egui::Button::new("Spin Kick").small())
                .on_hover_text("Play alternate spinning back kick motion in place")
                .clicked()
            {
                state.actions.trigger_melee_spin_kick = true;
            }
            if ui
                .add_enabled(interactive, egui::Button::new("Knife").small())
                .on_hover_text("Immediately request a knife finisher")
                .clicked()
            {
                state.actions.trigger_melee_knife = true;
            }
            if ui
                .add_enabled(interactive, egui::Button::new("Stomp").small())
                .on_hover_text("Immediately request a ground stomp finisher")
                .clicked()
            {
                state.actions.trigger_melee_stomp = true;
            }
            ui.separator();
            ui.weak("Nearby enemies:");
            if ui
                .add_enabled(
                    interactive && caps.enemies,
                    egui::Button::new("Stagger").small(),
                )
                .on_hover_text(
                    "Put enemies within 8m into native stagger/wince (safe for Suplex / RoundKick)",
                )
                .clicked()
            {
                state.actions.stagger_nearby_enemies = true;
            }
            if ui
                .add_enabled(
                    interactive && caps.enemies,
                    egui::Button::new("Kneel / Down").small(),
                )
                .on_hover_text(
                    "Put enemies within 8m into native full stopping / kneel / down (safe for Suplex / Knife / Stomp)",
                )
                .clicked()
            {
                state.actions.knockdown_nearby_enemies = true;
            }
        });
        ui.add_space(4.0);
        draw_speed_control(
            ui,
            "Move speed",
            &mut state.cheats.move_speed,
            None,
            interactive && caps.move_speed,
        );
        ui.add_space(3.0);
        ui.add_enabled_ui(interactive && caps.move_speed, |ui| {
            draw_run_walk_speeds(ui, state.cheats);
        });

        ui.add_space(3.0);
        ui.add_enabled_ui(interactive, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(hl(ui, "Player size"));
                ui.add(
                    Slider::new(
                        &mut state.cheats.player_scale,
                        MIN_CHAR_SCALE..=MAX_CHAR_SCALE,
                    )
                    .step_by(0.05)
                    .fixed_decimals(2)
                    .suffix("x")
                    .themed(),
                );
                if ui.button("Tiny").on_hover_text("0.4x size").clicked() {
                    state.cheats.player_scale = 0.4;
                }
                if (state.cheats.player_scale - DEFAULT_CHAR_SCALE).abs() > 0.01
                    && ui.button("1.0x").clicked()
                {
                    state.cheats.player_scale = DEFAULT_CHAR_SCALE;
                }
                if ui.button("Giant").on_hover_text("2.0x size").clicked() {
                    state.cheats.player_scale = 2.0;
                }
            });
        });
    });
}

fn draw_run_walk_speeds(ui: &mut Ui, cheats: &mut CheatSettings) {
    ui.horizontal_wrapped(|ui| {
        let draw_speed = |ui: &mut Ui, label, value| {
            ui.label(hl(ui, label));
            ui.add(
                Slider::new(value, MIN_SPEED..=MAX_SPEED)
                    .step_by(0.05)
                    .fixed_decimals(2)
                    .suffix("x")
                    .themed(),
            );
        };
        draw_speed(ui, "Run speed", &mut cheats.player_run_speed);
        // egui lays out the rail and editable value together without wrapping.
        ui.end_row();
        draw_speed(ui, "Walk speed", &mut cheats.player_walk_speed);

        if ((cheats.player_run_speed - DEFAULT_SPEED).abs() > 0.01
            || (cheats.player_walk_speed - DEFAULT_SPEED).abs() > 0.01)
            && ui.button("1.0x").clicked()
        {
            cheats.player_run_speed = DEFAULT_SPEED;
            cheats.player_walk_speed = DEFAULT_SPEED;
        }
    });
}

#[cfg(test)]
#[test]
fn run_and_walk_controls_fit_each_column() {
    let ctx = egui::Context::default();
    super::theme::configure(&ctx, crate::config::UiTheme::Dark);
    super::apply_font_size(&ctx, crate::config::DEFAULT_FONT_SIZE);
    let mut cheats = CheatSettings {
        player_run_speed: 1.25,
        player_walk_speed: 0.75,
        ..CheatSettings::default()
    };

    for (width, columns) in [(680.0, 2), (760.0, 2), (1030.0, 3), (1140.0, 3)] {
        let mut overflow = 0.0_f32;
        ctx.run_ui(Default::default(), |ui| {
            ui.set_max_width(width);
            let cards = &[0, 1, 2, 3][..columns + 1];
            assert_eq!(super::masonry::column_count(ui, cards.len()), columns);
            super::masonry::show(ui, columns, cards, |ui, _| {
                Player.card(ui, "SURVIVABILITY & MOVEMENT", |ui| {
                    let right = ui.max_rect().right();
                    draw_run_walk_speeds(ui, &mut cheats);
                    overflow = overflow.max(ui.min_rect().right() - right);
                });
            });
        })
        .drop_without_applying_deltas();
        assert!(
            overflow <= 1.0,
            "controls extend {overflow} pt past a column at width {width}"
        );
    }
}

pub(super) fn draw_partner_controls_card(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    snapshot: Snapshot,
    interactive: bool,
) {
    let caps = snapshot.capabilities;
    let partner_ok = interactive && caps.partner_health;
    let partner_tp_ok = interactive && caps.teleport_partner;
    Player.card(ui, "PARTNER CONTROLS & POSING", |ui| {
        ui.horizontal_wrapped(|ui| {
            use CharacterSpawnStatus as Status;
            let status = snapshot.partner_spawn;
            let can_spawn = interactive
                && !snapshot.game_cursor_active
                && matches!(status, Status::Ready | Status::Failed(_));
            for (kind, label) in [
                (SpawnCharacter::Ashley, "Spawn Ashley"),
                (SpawnCharacter::Luis, "Spawn Luis"),
            ] {
                if ui
                    .add_enabled(can_spawn, egui::Button::new(hl(ui, label)))
                    .clicked()
                {
                    state.actions.partner_spawn = Some(CharacterSpawnAction::Spawn(kind));
                }
            }
            match status {
                Status::Unavailable => {
                    ui.weak(super::i18n::t(ui, "Unavailable in this area"));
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
                    ui.weak("Removing partner…");
                }
                Status::Failed(message) => {
                    ui.colored_label(Color32::LIGHT_RED, message);
                }
            }
            if matches!(status, Status::Active(_) | Status::Loading(_))
                && ui
                    .add_enabled(
                        interactive && !state.player_control.partner_engaged(),
                        egui::Button::new("Remove spawned partner"),
                    )
                    .clicked()
            {
                state.actions.partner_spawn = Some(CharacterSpawnAction::Remove);
            }
        });
        if let Some(status) = state.player_control.partner {
            ui.horizontal_wrapped(|ui| match status {
                PartnerControlStatus::Available | PartnerControlStatus::Failed(_) => {
                    if ui
                        .add_enabled(
                            interactive && !snapshot.game_cursor_active,
                            egui::Button::new(hl(ui, "Control current Ashley (experimental)")),
                        )
                        .clicked()
                    {
                        state.actions.player_control = Some(PlayerControlAction::TakeOverPartner);
                    }
                    if let PartnerControlStatus::Failed(error) = status {
                        ui.colored_label(Color32::LIGHT_RED, error);
                    }
                }
                PartnerControlStatus::TakingControl
                | PartnerControlStatus::Active
                | PartnerControlStatus::Returning => {
                    ui.label(match status {
                        PartnerControlStatus::TakingControl => "Switching to Ashley…",
                        PartnerControlStatus::Active => "Controlling current Ashley",
                        _ => "Returning control…",
                    });
                    if ui
                        .add_enabled(
                            interactive,
                            egui::Button::new(hl(ui, "Return to original player")),
                        )
                        .clicked()
                    {
                        state.actions.player_control = Some(PlayerControlAction::Restore);
                    }
                }
            });
        }
        if snapshot.partner_health.is_some()
            || state.partner_outfit.is_some()
            || state.partner_motion_bank.is_some()
        {
            ui.add_space(4.0);
            draw_outfit(
                ui,
                "Partner outfit",
                state.partner_outfit,
                &mut state.actions.partner_outfit,
                interactive && !state.pack_view.partner_outfit_owned,
            );
            if state.pack_view.partner_outfit_owned {
                ui.weak("Current outfit is managed in Packs.");
            }
            if let Some(bank) = state.partner_motion_bank {
                ui.horizontal_wrapped(|ui| {
                    ui.label(hl(ui, "Partner motion bank")).on_hover_text(
                        "Change the partner's body motion bank. Original partner motions remain available.",
                    );
                    let enabled = interactive && !state.partner_outfit.is_some_and(|outfit| outfit.busy);
                    for preset in MotionBankPreset::ALL {
                        if ui
                            .add_enabled(enabled, egui::Button::selectable(bank.preset == preset, preset.label()))
                            .clicked()
                        {
                            state.actions.partner_motion_bank = Some(bank.request(preset));
                        }
                    }
                    if let Some(error) = bank.error {
                        ui.colored_label(Color32::LIGHT_RED, error);
                    }
                });
            }
        }
        ui.add_space(3.0);
        // Row 1: Freeze position (+ hotkey), Freeze animation, Enemies ignore partner, Rescue
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled(
                partner_tp_ok,
                egui::Checkbox::new(
                    &mut state.cheats.freeze_partner_position,
                    hl(ui, "Freeze position"),
                ),
            );
            draw_inline_hotkey_control(
                ui,
                HotkeySlot::FreezePartner,
                &mut state.display.freeze_partner_key,
                true,
                state.capturing_hotkey,
                state.bind_hotkey_slot,
                state.cancel_bind_clicked,
            );
            ui.separator();
            ui.add_enabled(
                partner_ok,
                egui::Checkbox::new(
                    &mut state.cheats.freeze_partner_animation,
                    hl(ui, "Freeze animation"),
                ),
            )
            .on_hover_text("Sets partner TimeScale to 0.0x to freeze pose & expression");
            let partner_anim_frozen =
                state.cheats.freeze_partner_animation || state.cheats.freeze_all_characters;
            if ui
                .add_enabled(
                    partner_ok && partner_anim_frozen,
                    egui::Button::new(hl(ui, "Step +1")),
                )
                .on_hover_text("Advance partner animation slightly (~45ms) to fine-tune pose")
                .clicked()
            {
                state.actions.step_partner_pose = true;
            }
        });

        draw_hotkey_warning(ui, state.hotkey_warning, &[HotkeySlot::FreezePartner]);

        ui.add_space(3.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled(
                partner_ok && caps.stealth,
                egui::Checkbox::new(
                    &mut state.cheats.partner_ignore_enemies,
                    hl(ui, "Enemies ignore partner (anti-kidnap)"),
                ),
            );
            if ui
                .add_enabled(partner_tp_ok, egui::Button::new(hl(ui, "Rescue partner")))
                .on_hover_text("Cancel kidnap state and teleport partner 1.5m in front of player")
                .clicked()
            {
                state.actions.rescue_partner = true;
            }
            if snapshot.partner_kidnapped {
                ui.label(
                    RichText::new("KIDNAPPED!")
                        .strong()
                        .color(Color32::from_rgb(245, 95, 95)),
                );
            }
        });

        // Row 2: Partner size & speed (0.0x..=5.0x)
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(hl(ui, "Partner size"));
            ui.add_enabled(
                partner_ok,
                Slider::new(
                    &mut state.cheats.partner_scale,
                    MIN_CHAR_SCALE..=MAX_CHAR_SCALE,
                )
                .step_by(0.05)
                .fixed_decimals(2)
                .suffix("x")
                .themed(),
            );
            ui.end_row();
            ui.label(hl(ui, "Partner speed"));
            ui.add_enabled(
                partner_ok
                    && !state.cheats.freeze_partner_animation
                    && !state.cheats.freeze_all_characters,
                Slider::new(
                    &mut state.cheats.partner_speed,
                    MIN_PARTNER_SPEED..=MAX_SPEED,
                )
                .step_by(0.05)
                .fixed_decimals(2)
                .suffix("x")
                .themed(),
            );
            if ui
                .add_enabled(partner_ok, egui::Button::new("Tiny"))
                .on_hover_text("0.4x partner size")
                .clicked()
            {
                state.cheats.partner_scale = 0.4;
            }
            if ui
                .add_enabled(partner_ok, egui::Button::new("Giant"))
                .on_hover_text("2.0x partner size")
                .clicked()
            {
                state.cheats.partner_scale = 2.0;
            }
            if ((state.cheats.partner_scale - DEFAULT_CHAR_SCALE).abs() > 0.01
                || (state.cheats.partner_speed - DEFAULT_SPEED).abs() > 0.01)
                && ui
                    .add_enabled(partner_ok, egui::Button::new("Reset"))
                    .clicked()
            {
                state.cheats.partner_scale = DEFAULT_CHAR_SCALE;
                state.cheats.partner_speed = DEFAULT_SPEED;
            }
        });

        // Row 3: Position & Teleport (full parity with Player)
        ui.add_space(4.0);
        let pos_text = snapshot.partner_pos.map_or_else(
            || "—".to_string(),
            |[x, y, z]| format!("X {x:.2}  Y {y:.2}  Z {z:.2}"),
        );
        ui.label(format!("Partner pos: {pos_text}"));
        ui.horizontal_wrapped(|ui| {
            if let Some(pos) = snapshot.partner_pos
                && !*state.partner_live_drag_pos
                && ui.button("Copy").clicked()
            {
                *state.partner_teleport_input = pos;
            }
            if ui
                .add_enabled(partner_tp_ok, egui::Button::new(hl(ui, "To me (1.5m)")))
                .on_hover_text("Teleport partner 1.5m in front of player (avoids overlap)")
                .clicked()
            {
                state.actions.teleport_partner = true;
            }
            if ui
                .add_enabled(partner_tp_ok, egui::Button::new(hl(ui, "Beside me")))
                .on_hover_text(
                    "Place partner 0.85m beside player facing the same direction (duo photo pose)",
                )
                .clicked()
            {
                state.actions.partner_beside_player = true;
            }
            if ui
                .add_enabled(
                    partner_tp_ok && snapshot.partner_pos.is_some(),
                    egui::Button::new(hl(ui, "Swap")),
                )
                .on_hover_text("Swap positions and facing direction between player and partner")
                .clicked()
            {
                state.actions.swap_player_partner = true;
            }
        });

        ui.add_space(3.0);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    partner_tp_ok,
                    egui::Checkbox::new(state.partner_live_drag_pos, hl(ui, "Live drag")),
                )
                .changed()
                && *state.partner_live_drag_pos
                && let Some(pos) = snapshot.partner_pos
            {
                *state.partner_teleport_input = pos;
            }
            ui.add_enabled(
                partner_tp_ok && !state.cheats.freeze_partner_position,
                egui::Checkbox::new(&mut state.cheats.freeze_partner_x, hl(ui, "Freeze X")),
            );
            ui.add_enabled(
                partner_tp_ok && !state.cheats.freeze_partner_position,
                egui::Checkbox::new(&mut state.cheats.freeze_partner_y, hl(ui, "Freeze Y")),
            );
            ui.add_enabled(
                partner_tp_ok && !state.cheats.freeze_partner_position,
                egui::Checkbox::new(&mut state.cheats.freeze_partner_z, hl(ui, "Freeze Z")),
            );
        });

        ui.add_space(3.0);
        ui.horizontal_wrapped(|ui| {
            let mut dragged = false;
            let mut any_active = false;
            let mut active_drag_axis = None;
            let mut hovered_axis = None;
            for (idx, ((label, color), axis)) in [
                ("X", AXIS_X_COLOR),
                ("Y", AXIS_Y_COLOR),
                ("Z", AXIS_Z_COLOR),
            ]
            .into_iter()
            .zip(state.partner_teleport_input.iter_mut())
            .enumerate()
            {
                let label_resp = ui.label(RichText::new(label).strong().color(color));
                let resp = ui.add_enabled(
                    partner_tp_ok,
                    DragValue::new(axis).speed(0.05).fixed_decimals(2),
                );
                dragged |= resp.changed();
                let is_active = resp.dragged() || resp.has_focus();
                any_active |= is_active;
                if is_active {
                    active_drag_axis = Some(idx);
                }
                if resp.hovered() || label_resp.hovered() {
                    hovered_axis = Some(idx);
                }
            }
            *state.partner_highlighted_axis = active_drag_axis.or(hovered_axis);

            if *state.partner_live_drag_pos {
                if dragged {
                    state.actions.teleport_partner_to = Some(*state.partner_teleport_input);
                } else if !any_active && let Some(pos) = snapshot.partner_pos {
                    *state.partner_teleport_input = pos;
                }
            } else {
                if dragged && state.cheats.freeze_partner_position {
                    state.actions.teleport_partner_to = Some(*state.partner_teleport_input);
                }
                if ui
                    .add_enabled(partner_tp_ok, egui::Button::new(hl(ui, "Teleport")))
                    .clicked()
                {
                    state.actions.teleport_partner_to = Some(*state.partner_teleport_input);
                }
            }
            ui.add_enabled(
                partner_tp_ok,
                egui::Checkbox::new(state.show_partner_axes, hl(ui, "Show XYZ axes")),
            );
        });

        // Row 4: Orientation (Yaw & Face player)
        ui.add_space(3.0);
        ui.horizontal_wrapped(|ui| {
            let live_deg = snapshot.partner_yaw.map(|r| r.to_degrees().round());
            ui.label(hl(ui, "Yaw"));
            let slider_resp = ui.add_enabled(
                partner_tp_ok,
                Slider::new(state.partner_yaw_deg_input, -180.0..=180.0)
                    .step_by(1.0)
                    .fixed_decimals(0)
                    .suffix("°")
                    .themed(),
            );
            let user_editing_yaw = slider_resp.clicked()
                || slider_resp.dragged()
                || slider_resp.drag_stopped()
                || slider_resp.has_focus()
                || slider_resp.lost_focus();
            if slider_resp.dragged() || (slider_resp.changed() && user_editing_yaw) {
                state.actions.set_partner_yaw = Some(state.partner_yaw_deg_input.to_radians());
            } else if !user_editing_yaw && let Some(deg) = live_deg {
                *state.partner_yaw_deg_input = deg.clamp(-180.0, 180.0);
            }
            if ui
                .add_enabled(partner_tp_ok, egui::Button::new(hl(ui, "Face player")))
                .clicked()
            {
                state.actions.face_partner_to_player = true;
            }
            if ui
                .add_enabled(partner_tp_ok, egui::Button::new(hl(ui, "Face camera")))
                .on_hover_text("Rotate partner to face the current camera (supports FreeCam)")
                .clicked()
            {
                state.actions.face_partner_to_camera = true;
            }
            if ui
                .add_enabled(partner_tp_ok, egui::Button::new(hl(ui, "Face each other")))
                .on_hover_text("Rotate both player and partner to face each other")
                .clicked()
            {
                state.actions.face_each_other = true;
            }
        });

        // Row 5: Partner Never Dirty / Wet Value
        ui.add_space(3.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled(
                partner_ok && caps.wet_dirty,
                egui::Checkbox::new(&mut state.cheats.partner_never_dirty, hl(ui, "Never dirty")),
            );
            ui.end_row();
            ui.add_enabled(
                partner_ok && caps.wet_dirty,
                egui::Checkbox::new(&mut state.cheats.partner_wet_override, hl(ui, "Wet value")),
            );
            ui.add_enabled(
                partner_ok && caps.wet_dirty && state.cheats.partner_wet_override,
                Slider::new(&mut state.cheats.partner_wet_value, 0.0..=1.0)
                    .step_by(0.05)
                    .fixed_decimals(2)
                    .themed(),
            );
        });
    });
}

pub(super) fn draw_visibility_stealth_card(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    snapshot: Snapshot,
    interactive: bool,
) {
    let caps = snapshot.capabilities;
    Player.card(ui, "VISIBILITY & STEALTH", |ui| {
        draw_player_control(ui, state.player_control, state.actions, interactive);
        ui.add_space(4.0);
        draw_outfit(
            ui,
            "Player outfit",
            state.player_outfit,
            &mut state.actions.player_outfit,
            interactive && !state.pack_view.player_outfit_owned,
        );
        if state.pack_view.player_outfit_owned {
            ui.weak("Current outfit is managed in Packs.");
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let label = ui.label(hl(ui, "Skeleton proportions"));
            for preset in [
                SkeletonPreset::Original,
                SkeletonPreset::Ada,
                SkeletonPreset::AdaFlat,
                SkeletonPreset::AshleyHeels,
                SkeletonPreset::Ashley,
            ] {
                ui.add_enabled(
                    interactive,
                    egui::Button::selectable(
                        state.cheats.skeleton_preset == preset,
                        preset.label(),
                    ),
                )
                .clicked()
                .then(|| {
                    state.cheats.skeleton_preset = preset;
                });
            }
            label.on_hover_text(
                "Remap player bone lengths & shoulder width after animation update. Pair with Cross-Character Outfit Swap to play as Ada/Ashley with female proportions while keeping full shooting, aiming, inventory & interactions.",
            );
        });
        super::body_shape::draw(
            ui,
            &mut state.cheats.body_shapes,
            snapshot.body_shape_characters,
            state.body_shape_bones,
            interactive,
        );
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let label = ui.label(hl(ui, "Motion bank"));
            for preset in MotionBankPreset::ALL {
                ui.add_enabled(
                    interactive,
                    egui::Button::selectable(
                        state.cheats.motion_bank_preset == preset,
                        preset.label(),
                    ),
                )
                .clicked()
                .then(|| {
                    state.cheats.motion_bank_preset = preset;
                });
            }
            label.on_hover_text(
                "Swap player DynamicMotionBank[0] at runtime to vanilla Ada (cha8.motbank) or Ashley (cha1.motbank) — true female animations + skeleton proportions while keeping Leon's weapon motbanks, shooting, aiming, inventory & story interactions.",
            );
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let label = ui.label(hl(ui, "Action voice"));
            for preset in ActionVoicePreset::ALL {
                ui.add_enabled(
                    interactive,
                    egui::Button::selectable(
                        state.cheats.action_voice_preset == preset,
                        preset.label(),
                    ),
                )
                .clicked()
                .then(|| {
                    state.cheats.action_voice_preset = preset;
                });
            }
            label.on_hover_text(
                "Remap Leon's effort, melee, hurt & breathing voice triggers (ch_cha0_voice.sbnk) to Ada or Ashley while keeping Leon's emitter, weapons, footsteps & story dialogue untouched.",
            );
        });
        ui.add_space(4.0);
        ui.label(hl(ui, "Character voice languages"));
        let languages = &mut state.cheats.character_voice_languages;
        ui.add_enabled_ui(interactive, |ui| {
            egui::Grid::new("character_voice_languages").show(ui, |ui| {
                for (name, language) in [
                    ("Leon", &mut languages.leon),
                    ("Ashley", &mut languages.ashley),
                    ("Ada", &mut languages.ada),
                    ("Luis", &mut languages.luis),
                ] {
                    let label = ui.label(name);
                    egui::ComboBox::from_id_salt(name)
                        .selected_text(super::i18n::t(ui, language.label()))
                        .show_ui(ui, |ui| {
                            for choice in ActionVoiceLanguage::ALL {
                                let text = super::i18n::t(ui, choice.label());
                                ui.selectable_value(language, choice, text);
                            }
                        })
                        .response
                        .labelled_by(label.id);
                    ui.end_row();
                }
            });
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled(
                interactive && caps.hide_character,
                egui::Checkbox::new(
                    &mut state.cheats.hide_player_model,
                    hl(ui, "Hide player model"),
                ),
            );
            draw_inline_hotkey_control(
                ui,
                HotkeySlot::HidePlayer,
                &mut state.display.hide_player_key,
                true,
                state.capturing_hotkey,
                state.bind_hotkey_slot,
                state.cancel_bind_clicked,
            );
            ui.separator();
            ui.add_enabled(
                interactive && caps.hide_character && caps.partner_health,
                egui::Checkbox::new(
                    &mut state.cheats.hide_partner_model,
                    hl(ui, "Hide partner (Ashley / Luis)"),
                ),
            );
        });

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled(
                interactive && caps.stealth,
                egui::Checkbox::new(
                    &mut state.cheats.stealth_mode,
                    hl(ui, "Stealth / Undetectable (AI ignores player)"),
                ),
            );
            draw_inline_hotkey_control(
                ui,
                HotkeySlot::StealthMode,
                &mut state.display.stealth_key,
                true,
                state.capturing_hotkey,
                state.bind_hotkey_slot,
                state.cancel_bind_clicked,
            );
        });

        draw_hotkey_warning(
            ui,
            state.hotkey_warning,
            &[HotkeySlot::HidePlayer, HotkeySlot::StealthMode],
        );

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled(
                interactive && caps.holster_hide,
                egui::Checkbox::new(
                    &mut state.cheats.hide_holstered_weapons,
                    hl(ui, "Hide holstered weapons"),
                ),
            );
            ui.add_enabled(
                interactive && caps.hide_character,
                egui::Checkbox::new(
                    &mut state.cheats.hide_equipped_weapon,
                    hl(ui, "Hide equipped weapon"),
                ),
            );
            ui.separator();
            ui.add_enabled(
                interactive && caps.wet_dirty,
                egui::Checkbox::new(&mut state.cheats.player_never_dirty, hl(ui, "Never dirty")),
            );
            ui.end_row();
            ui.add_enabled(
                interactive && caps.wet_dirty,
                egui::Checkbox::new(&mut state.cheats.player_wet_override, hl(ui, "Wet value")),
            );
            ui.add_enabled(
                interactive && caps.wet_dirty && state.cheats.player_wet_override,
                Slider::new(&mut state.cheats.player_wet_value, 0.0..=1.0)
                    .step_by(0.05)
                    .fixed_decimals(2)
                    .themed(),
            );
        });

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled(
                interactive,
                egui::Checkbox::new(
                    &mut state.cheats.freeze_player_physics,
                    hl(ui, "Freeze hair / cloth physics"),
                ),
            )
            .on_hover_text("Disables via.motion.Chain components on player for wind-free posing");
            ui.separator();
            ui.add_enabled(
                interactive && caps.move_speed,
                egui::Checkbox::new(
                    &mut state.cheats.injured_pose,
                    hl(ui, "Injured / Danger pose"),
                ),
            )
            .on_hover_text("Triggers wounded/danger stance without actually losing HP");
        });

        ui.add_space(3.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(hl(ui, "LookAt"));
            for (mode, label) in LookAtMode::ALL {
                if ui
                    .add_enabled(
                        interactive,
                        egui::Button::selectable(state.cheats.look_at_mode == mode, label),
                    )
                    .clicked()
                {
                    state.cheats.look_at_mode = mode;
                }
            }
        });

        draw_mesh_parts_section(
            ui,
            state.mesh_parts,
            state.partner_mesh_parts,
            state.actions,
            state.mesh_parts_popped_out,
            interactive,
        );
    });
}

fn draw_player_control(
    ui: &mut Ui,
    control: &PlayerControlView,
    actions: &mut ActionRequests,
    interactive: bool,
) {
    if matches!(control.status, PlayerControlStatus::Unavailable) {
        return;
    }

    let busy = control.partner_engaged()
        || matches!(
            control.status,
            PlayerControlStatus::Loading(_)
                | PlayerControlStatus::Linking(_)
                | PlayerControlStatus::Releasing
                | PlayerControlStatus::Removing
        );
    let swapped = matches!(control.status, PlayerControlStatus::Active(_));
    let base_label = control.base_kind.map_or("Original", playable_kind_label);

    ui.horizontal_wrapped(|ui| {
        let label = ui.label(hl(ui, "Control character"));
        let active_text = match control.status {
            PlayerControlStatus::Active(kind) => format!("{} [Swapped]", playable_kind_label(kind)),
            _ => format!("{base_label} (Original)"),
        };

        if !swapped && !control.options.is_empty() {
            ui.add_enabled_ui(interactive && !busy, |ui| {
                for opt in control.options.iter() {
                    if ui
                        .button(format!("Switch to {}", opt.label))
                        .on_hover_text(
                            "Spawn native playable character with real skeleton & animations and transfer control + camera",
                        )
                        .clicked()
                    {
                        actions.player_control = Some(PlayerControlAction::SwitchTo(opt.kind_id));
                    }
                }
            });
        } else if swapped {
            ui.label(RichText::new(active_text).color(Color32::from_rgb(130, 225, 165)));
            if ui
                .add_enabled(interactive && !busy, egui::Button::new("Warp to original"))
                .on_hover_text("Warp controlled character back to original player's position")
                .clicked()
            {
                actions.player_control = Some(PlayerControlAction::WarpToBase);
            }
            if ui
                .add_enabled(interactive && !busy, egui::Button::new("Restore original"))
                .on_hover_text(
                    "Return control & camera to original player and cleanly remove the spawned character",
                )
                .clicked()
            {
                actions.player_control = Some(PlayerControlAction::Restore);
            }
        } else {
            ui.label(RichText::new(format!("{base_label} (no other playable character in chapter)")).weak());
        }

        match control.status {
            PlayerControlStatus::Loading(k) => {
                ui.label(RichText::new(format!("Loading {}...", playable_kind_label(k))).weak());
            }
            PlayerControlStatus::Linking(k) => {
                ui.label(RichText::new(format!("Spawning {}...", playable_kind_label(k))).weak());
            }
            PlayerControlStatus::Releasing => {
                ui.label(RichText::new("Returning control & camera...").weak());
            }
            PlayerControlStatus::Removing => {
                ui.label(RichText::new("Removing spawned character...").weak());
            }
            PlayerControlStatus::Failed(msg) => {
                ui.label(RichText::new(msg).color(Color32::from_rgb(235, 120, 120)));
            }
            _ => {}
        }

        label.on_hover_text(
            "Switch full control, skeleton, animations, and camera to another playable character available in this chapter.",
        );
    });
}

fn draw_outfit(
    ui: &mut Ui,
    name: &'static str,
    outfit: Option<&PlayerOutfitView>,
    request: &mut Option<crate::game::OutfitRequest>,
    interactive: bool,
) {
    let Some(outfit) = outfit else {
        ui.weak(format!("{name} unavailable"));
        return;
    };

    // Collect distinct character groups in catalog order.
    let mut characters: Vec<(u32, &str, usize)> = Vec::new();
    for preset in outfit.presets.iter() {
        if let Some(entry) = characters.iter_mut().find(|(k, _, _)| *k == preset.kind) {
            entry.2 += 1;
        } else {
            characters.push((preset.kind, preset.character.as_str(), 1));
        }
    }

    let char_sel_id = egui::Id::unique((name, "selected_kind"));
    let mut selected_kind = ui
        .data(|d| d.get_temp::<u32>(char_sel_id))
        .unwrap_or(outfit.current_kind);
    if !characters.is_empty() && !characters.iter().any(|(k, _, _)| *k == selected_kind) {
        selected_kind = outfit.current_kind;
        if !characters.iter().any(|(k, _, _)| *k == selected_kind) {
            selected_kind = characters[0].0;
        }
    }

    ui.horizontal_wrapped(|ui| {
        let label = ui.label(hl(ui, name));
        let enabled = interactive && !outfit.busy;

        if characters.len() > 1 {
            let selected_char_name = characters
                .iter()
                .find(|(k, _, _)| *k == selected_kind)
                .map_or_else(
                    || format!("Kind {selected_kind}"),
                    |(_, name, count)| format!("{name} ({count})"),
                );
            ui.end_row();
            ui.add_enabled_ui(enabled, |ui| {
                egui::ComboBox::from_id_salt((name, "character"))
                    .selected_text(selected_char_name)
                    .width(135.0)
                    .wrap()
                    .show_ui(ui, |ui| {
                        for &(kind, name, count) in &characters {
                            let text = if kind == outfit.player_kind {
                                format!("{name} ({count})")
                            } else {
                                format!("{name} ({count}) [Cross]")
                            };
                            if ui.selectable_label(selected_kind == kind, text).clicked() {
                                selected_kind = kind;
                            }
                        }
                    });
            });
        }

        let current_text = outfit
            .presets
            .iter()
            .find(|p| p.kind == outfit.current_kind && p.id == outfit.current)
            .map_or_else(
                || format!("Preset {}", outfit.current),
                |p| {
                    if p.kind == outfit.player_kind {
                        p.label.clone()
                    } else {
                        format!("{} · {}", p.character, p.label)
                    }
                },
            );
        ui.end_row();
        ui.add_enabled_ui(enabled && !outfit.presets.is_empty(), |ui| {
            egui::ComboBox::from_id_salt(name)
                .selected_text(current_text)
                .wrap()
                .show_ui(ui, |ui| {
                    for preset in outfit.presets.iter().filter(|p| p.kind == selected_kind) {
                        let is_current =
                            outfit.current_kind == preset.kind && outfit.current == preset.id;
                        if ui.selectable_label(is_current, &preset.label).clicked() && !is_current {
                            *request = Some(outfit.request(preset.kind, preset.id));
                        }
                    }
                })
                .response
                .labelled_by(label.id);
        });
        if let Some((orig_kind, orig_preset)) = outfit.restore
            && ui
                .add_enabled(enabled, egui::Button::new("Restore original outfit"))
                .clicked()
        {
            selected_kind = orig_kind;
            *request = Some(outfit.request(orig_kind, orig_preset));
        }
        match outfit.status {
            OutfitStatus::Failed(message) => {
                ui.colored_label(Color32::LIGHT_RED, message);
            }
            _ if outfit.busy => {
                ui.label(RichText::new("Changing outfit…").weak());
            }
            OutfitStatus::Applied => {
                ui.label(RichText::new("Outfit applied").weak());
            }
            _ if outfit.presets.is_empty() => {
                ui.label(RichText::new("Costume catalog unavailable").weak());
            }
            _ => {}
        }
    });
    ui.data_mut(|d| d.insert_temp(char_sel_id, selected_kind));
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MeshPartsTarget {
    Player,
    Partner,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MeshPartsFilterMode {
    All,
    Visible,
    Hidden,
    Changed,
}

pub(super) fn mesh_parts_window_title(
    ctx: &egui::Context,
    player_view: &MeshPartsView,
    partner_view: &MeshPartsView,
) -> String {
    let has_player = !player_view.meshes.is_empty();
    let has_partner = !partner_view.meshes.is_empty();
    let target_id = egui::Id::unique("mesh_parts_target");
    let mut target = ctx
        .data(|data| data.get_temp::<MeshPartsTarget>(target_id))
        .unwrap_or(MeshPartsTarget::Player);
    if target == MeshPartsTarget::Partner && !has_partner {
        target = MeshPartsTarget::Player;
    } else if target == MeshPartsTarget::Player && !has_player {
        target = MeshPartsTarget::Partner;
    }
    let (who, view) = match target {
        MeshPartsTarget::Player => ("Player", player_view),
        MeshPartsTarget::Partner => ("Partner", partner_view),
    };
    let changed: usize = view
        .meshes
        .iter()
        .flat_map(|m| &m.parts)
        .filter(|p| p.changed())
        .count();
    if changed > 0 {
        format!("Mesh Parts — {who} · {changed} changed")
    } else {
        format!("Mesh Parts — {who}")
    }
}

fn mesh_display_name(
    mesh_index: usize,
    labels: &crate::game::MeshLabel,
) -> (String, String, String) {
    let owner = labels
        .object
        .clone()
        .unwrap_or_else(|| format!("Mesh {}", mesh_index + 1));
    let primary = if labels.materials.is_empty() {
        owner.clone()
    } else {
        let mut display = labels.materials[..labels.materials.len().min(2)].join(" / ");
        if labels.materials.len() > 2 {
            display.push_str(&format!(" +{}", labels.materials.len() - 2));
        }
        display
    };
    let secondary = if labels.materials.is_empty() {
        String::new()
    } else {
        owner.clone()
    };
    let tooltip = if labels.materials.is_empty() {
        owner
    } else {
        format!("{owner}\nMaterials:\n  {}", labels.materials.join("\n  "))
    };
    (primary, secondary, tooltip)
}

pub(super) fn motion_player_window_title(catalog: &crate::game::MotionCatalogView) -> String {
    let target_label = MotionTarget::ALL
        .iter()
        .find(|(t, _)| *t == catalog.target)
        .map_or("Player Body", |(_, l)| *l);
    if catalog.locked {
        format!("Motion Player — {target_label} · Locked")
    } else {
        format!("Motion Player — {target_label}")
    }
}

fn draw_motion_player_section(ui: &mut Ui, state: &mut UiState<'_>, interactive: bool) {
    let catalog = state.motion_catalog;
    if !catalog.has_player && !catalog.has_partner {
        return;
    }

    let header = if catalog.locked {
        format!(
            "Motion & facial player  (Locked · {} entries)",
            catalog.entries.len()
        )
    } else {
        format!("Motion & facial player  ({} loaded)", catalog.entries.len())
    };

    ui.add_space(4.0);
    if *state.motion_player_popped_out {
        ui.horizontal_wrapped(|ui| {
            ui.weak(format!("{header} — floating window"));
            if ui.small_button("Dock back").clicked() {
                *state.motion_player_popped_out = false;
            }
        });
        return;
    }

    let id = ui.make_persistent_id("custom_motion_player");
    egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false)
        .show_header(ui, |ui| {
            ui.label(hl(ui, &header));
            if ui
                .small_button("Pop out")
                .on_hover_text(
                    "Open Motion & facial player in an independent resizable floating window",
                )
                .clicked()
            {
                *state.motion_player_popped_out = true;
            }
        })
        .body(|ui| {
            draw_motion_player_body(
                ui,
                catalog,
                state.motion_favorites,
                state.actions,
                state.motion_player_popped_out,
                interactive,
                false,
            );
        });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_motion_player_body(
    ui: &mut Ui,
    catalog: &crate::game::MotionCatalogView,
    favorites: &mut Vec<MotionFavorite>,
    actions: &mut ActionRequests,
    popped_out: &mut bool,
    interactive: bool,
    is_floating: bool,
) {
    if !catalog.has_player && !catalog.has_partner {
        ui.weak("No character motions loaded.");
        return;
    }

    // 1. Target & Layer selector + Pop out / Dock
    let mut sel_target = catalog.target;
    let mut sel_layer = catalog.layer;
    let mut select_changed = false;

    ui.horizontal_wrapped(|ui| {
        for (t, label) in MotionTarget::ALL {
            let enabled = interactive && (!t.is_partner() || catalog.has_partner);
            if ui
                .add_enabled(enabled, egui::Button::selectable(sel_target == t, label))
                .clicked()
            {
                sel_target = t;
                sel_layer = 0;
                select_changed = true;
            }
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label("Layer");
            let max_layer = catalog.layer_count.saturating_sub(1);
            if ui
                .add_enabled(
                    interactive && max_layer > 0,
                    DragValue::new(&mut sel_layer).range(0..=max_layer),
                )
                .changed()
            {
                select_changed = true;
            }
        });
        if ui
            .add_enabled(interactive, egui::Button::new("Rescan").small())
            .on_hover_text("Rescan loaded motion banks and animations for this target")
            .clicked()
        {
            actions.motion_rescan = true;
        }
        ui.separator();
        if is_floating {
            if ui
                .small_button("Dock")
                .on_hover_text("Dock back into PLAYER POSITION & POSING")
                .clicked()
            {
                *popped_out = false;
            }
        } else if ui
            .small_button("Pop out")
            .on_hover_text(
                "Open Motion & facial player in an independent resizable floating window",
            )
            .clicked()
        {
            *popped_out = true;
        }
    });
    if select_changed {
        actions.motion_select = Some((sel_target, sel_layer));
    }

    // 2. Manual Bank/ID + Play / Pause / Loop / Lock / Reset
    let inputs_id = egui::Id::unique(("motion_player_inputs", catalog.target));
    let (mut bank_input, mut id_input) = ui
        .data(|d| d.get_temp::<(u32, u32)>(inputs_id))
        .unwrap_or_else(|| {
            (
                catalog.active_bank_id.unwrap_or(1000),
                catalog.active_motion_id.unwrap_or(0),
            )
        });

    ui.horizontal_wrapped(|ui| {
        ui.label("Bank");
        ui.add_enabled(
            interactive,
            DragValue::new(&mut bank_input).range(0..=999_999),
        );
        ui.label("ID");
        ui.add_enabled(
            interactive,
            DragValue::new(&mut id_input).range(0..=999_999),
        );

        let req = MotionPlayRequest {
            target: catalog.target,
            layer: catalog.layer,
            bank_id: bank_input,
            motion_id: id_input,
            start_frame: 0.0,
        };
        if ui
            .add_enabled(interactive, egui::Button::new("Play"))
            .on_hover_text(
                "Play the specified Bank ID / Motion ID on the selected target and layer",
            )
            .clicked()
        {
            actions.motion_play = Some(req);
        }
        if ui
            .add_enabled(
                interactive,
                egui::Button::selectable(
                    catalog.paused,
                    if catalog.paused { "Resume" } else { "Pause" },
                ),
            )
            .on_hover_text("Pause or resume only this target layer (via TreeLayer::set_Speed)")
            .clicked()
        {
            actions.motion_set_paused = Some(!catalog.paused);
        }
        if ui
            .add_enabled(
                interactive,
                egui::Button::selectable(catalog.loop_enabled, "Loop"),
            )
            .on_hover_text("Force WrapMode::Loop on this layer")
            .clicked()
        {
            actions.motion_set_loop = Some(!catalog.loop_enabled);
        }
        if ui
            .add_enabled(
                interactive,
                egui::Button::selectable(catalog.locked, "Lock"),
            )
            .on_hover_text("Keep re-applying this motion if the game state machine switches away")
            .clicked()
        {
            actions.motion_lock = Some(if catalog.locked { None } else { Some(req) });
        }
        let has_overrides = catalog.locked
            || catalog.paused
            || catalog.loop_enabled
            || catalog.speed_override.is_some();
        if ui
            .add_enabled(
                interactive && has_overrides,
                egui::Button::new("Reset").small(),
            )
            .on_hover_text("Release Lock, Pause, Loop, and Speed overrides back to game control")
            .clicked()
        {
            actions.motion_reset = true;
        }
    });

    // 3. Layer Speed + Live Readout + Frame Scrubber & Stepper
    let mut speed_val = catalog
        .speed_override
        .unwrap_or(catalog.active_speed)
        .clamp(0.0, 3.0);
    ui.horizontal_wrapped(|ui| {
        ui.label("Speed");
        let spd_resp = ui.add_enabled(
            interactive && !catalog.paused,
            Slider::new(&mut speed_val, 0.0..=3.0)
                .step_by(0.05)
                .fixed_decimals(2)
                .suffix("x")
                .themed(),
        );
        let spd_interacting = spd_resp.clicked()
            || spd_resp.dragged()
            || spd_resp.drag_stopped()
            || spd_resp.has_focus()
            || spd_resp.lost_focus();
        if spd_resp.dragged() || (spd_resp.changed() && spd_interacting) {
            actions.motion_set_speed = Some(Some(speed_val));
        }
        if catalog.speed_override.is_some()
            && ui
                .add_enabled(interactive, egui::Button::new("1.0x").small())
                .clicked()
        {
            actions.motion_set_speed = Some(None);
        }
        if let (Some(b), Some(m)) = (catalog.active_bank_id, catalog.active_motion_id) {
            let frame_str = match (catalog.active_frame, catalog.active_end_frame) {
                (Some(f), Some(ef)) => format!(" ({f:.0}/{ef:.0})"),
                _ => String::new(),
            };
            ui.weak(format!("Now: {b}:{m}{frame_str}"));
        }
    });

    if let Some(end_f) = catalog.active_end_frame
        && end_f > 0.0
    {
        let scrub_id = egui::Id::unique("motion_player_scrub_frame");
        let mut scrub_val = ui
            .data(|d| d.get_temp::<f32>(scrub_id))
            .unwrap_or(0.0)
            .clamp(0.0, end_f);
        ui.horizontal_wrapped(|ui| {
            ui.label("Frame");
            if ui
                .add_enabled(interactive, egui::Button::new("|<").small())
                .on_hover_text("Jump to frame 0")
                .clicked()
            {
                actions.motion_set_frame = Some(0.0);
            }
            if step_button_with_hold(ui, interactive, "-5", "Step back 5 frames (hold to repeat)") {
                actions.motion_step_frame = Some(-5.0);
            }
            if step_button_with_hold(
                ui,
                interactive,
                "-1",
                "Previous frame (-1f, hold to repeat · Shortcut: ,)",
            ) {
                actions.motion_step_frame = Some(-1.0);
            }
            let resp = ui.add_enabled(
                interactive,
                Slider::new(&mut scrub_val, 0.0..=end_f)
                    .step_by(0.5)
                    .fixed_decimals(1)
                    .themed(),
            );
            let scrubbing = resp.clicked()
                || resp.dragged()
                || resp.drag_stopped()
                || resp.has_focus()
                || resp.lost_focus();
            if resp.dragged() || (resp.changed() && scrubbing) {
                actions.motion_set_frame = Some(scrub_val);
            } else if !scrubbing && let Some(live_f) = catalog.active_frame {
                scrub_val = live_f.clamp(0.0, end_f);
            }
            if step_button_with_hold(
                ui,
                interactive,
                "+1",
                "Next frame (+1f, hold to repeat · Shortcut: .)",
            ) {
                actions.motion_step_frame = Some(1.0);
            }
            if step_button_with_hold(
                ui,
                interactive,
                "+5",
                "Step forward 5 frames (hold to repeat)",
            ) {
                actions.motion_step_frame = Some(5.0);
            }
            if ui
                .add_enabled(interactive, egui::Button::new(">|").small())
                .on_hover_text("Jump to end frame")
                .clicked()
            {
                actions.motion_set_frame = Some(end_f);
            }
        });
        ui.data_mut(|d| d.insert_temp(scrub_id, scrub_val));

        // Keyboard shortcuts: ',' = previous frame (-1f), '.' = next frame (+1f) (hold to repeat)
        if interactive && !ui.ctx().egui_wants_keyboard_input() {
            let (comma_pressed, comma_down, period_pressed, period_down) = ui.input(|i| {
                (
                    i.key_pressed(egui::Key::Comma),
                    i.key_down(egui::Key::Comma),
                    i.key_pressed(egui::Key::Period),
                    i.key_down(egui::Key::Period),
                )
            });
            if hold_repeat_trigger(
                ui.ctx(),
                egui::Id::unique("motion_key_prev_frame"),
                comma_pressed,
                comma_down,
            ) {
                actions.motion_step_frame = Some(actions.motion_step_frame.unwrap_or(0.0) - 1.0);
            }
            if hold_repeat_trigger(
                ui.ctx(),
                egui::Id::unique("motion_key_next_frame"),
                period_pressed,
                period_down,
            ) {
                actions.motion_step_frame = Some(actions.motion_step_frame.unwrap_or(0.0) + 1.0);
            }
        }
    }

    // 4. Loaded Motion Catalog Browser & Favorites
    let is_face = catalog.target.is_face();
    let fav_count = favorites.iter().filter(|f| f.is_face == is_face).count();

    if !catalog.entries.is_empty() || fav_count > 0 {
        let bank_filter_id = egui::Id::unique(("motion_bank_filter", catalog.target));
        let fav_only_id = egui::Id::unique(("motion_fav_only", catalog.target));
        let search_id = egui::Id::unique(("motion_search_filter", catalog.target));
        let mut bank_filter = ui
            .data(|d| d.get_temp::<Option<u32>>(bank_filter_id))
            .flatten();
        let mut fav_only = ui
            .data(|d| d.get_temp::<bool>(fav_only_id))
            .unwrap_or(false);
        let mut search = ui
            .data(|d| d.get_temp::<String>(search_id))
            .unwrap_or_default();

        ui.add_space(3.0);
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut search)
                    .hint_text("Search motion name or ID…")
                    .desired_width(175.0),
            );
            if !search.is_empty() && ui.small_button("×").clicked() {
                search.clear();
            }
            ui.separator();
            if ui
                .add(egui::Button::selectable(
                    fav_only,
                    format!("Favs ({fav_count})"),
                ))
                .on_hover_text("Show only bookmarked motions for Body / Face")
                .clicked()
            {
                fav_only = !fav_only;
            }
            if ui
                .add(egui::Button::selectable(
                    !fav_only && bank_filter.is_none(),
                    "All banks",
                ))
                .clicked()
            {
                fav_only = false;
                bank_filter = None;
            }
            for &b in &catalog.banks {
                if ui
                    .add(egui::Button::selectable(
                        !fav_only && bank_filter == Some(b),
                        format!("{b}"),
                    ))
                    .clicked()
                {
                    fav_only = false;
                    bank_filter = Some(b);
                }
            }
        });

        let q = search.trim().to_lowercase();
        let scroll_max_h = if is_floating {
            (ui.available_height() - 8.0).max(140.0)
        } else {
            170.0
        };
        egui::Frame::group(ui.style())
            .inner_margin(egui::Margin::same(5))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(("motion_catalog_list", catalog.target, is_floating))
                    .max_height(scroll_max_h)
                    .auto_shrink([false, !is_floating])
                    .show(ui, |ui| {
                        let mut shown = 0_usize;
                        let mut toggle_fav: Option<(u32, u32, String)> = None;

                        if fav_only {
                            for fav in favorites.iter().filter(|f| f.is_face == is_face) {
                                if !q.is_empty() {
                                    let id_str = format!("{}:{}", fav.bank_id, fav.motion_id);
                                    let mid_str = format!("{}", fav.motion_id);
                                    if !super::matches_query(&q, &fav.name)
                                        && !id_str.contains(&q)
                                        && mid_str != q
                                    {
                                        continue;
                                    }
                                }
                                shown += 1;
                                let is_active = catalog.active_bank_id == Some(fav.bank_id)
                                    && catalog.active_motion_id == Some(fav.motion_id);
                                let display_name = if fav.name.is_empty() {
                                    format!("{}:{}", fav.bank_id, fav.motion_id)
                                } else {
                                    format!("{}:{}  {}", fav.bank_id, fav.motion_id, fav.name)
                                };
                                let row = egui::Id::unique((
                                    "motion_fav_row",
                                    is_floating,
                                    catalog.target,
                                    catalog.layer,
                                    fav.bank_id,
                                    fav.motion_id,
                                ));
                                ui.scope_builder(egui::UiBuilder::new().scope_id(row), |ui| {
                                    ui.horizontal(|ui| {
                                        if ui
                                            .small_button("*")
                                            .on_hover_text("Remove from favorites")
                                            .clicked()
                                        {
                                            toggle_fav = Some((
                                                fav.bank_id,
                                                fav.motion_id,
                                                fav.name.clone(),
                                            ));
                                        }
                                        if ui
                                            .add_enabled(
                                                interactive,
                                                egui::Button::selectable(is_active, display_name),
                                            )
                                            .clicked()
                                        {
                                            bank_input = fav.bank_id;
                                            id_input = fav.motion_id;
                                            actions.motion_play = Some(MotionPlayRequest {
                                                target: catalog.target,
                                                layer: catalog.layer,
                                                bank_id: fav.bank_id,
                                                motion_id: fav.motion_id,
                                                start_frame: 0.0,
                                            });
                                        }
                                    })
                                });
                            }
                        } else {
                            for entry in &catalog.entries {
                                if let Some(bf) = bank_filter
                                    && entry.bank_id != bf
                                {
                                    continue;
                                }
                                if !q.is_empty() {
                                    let id_str = format!("{}:{}", entry.bank_id, entry.motion_id);
                                    let mid_str = format!("{}", entry.motion_id);
                                    if !super::matches_query(&q, &entry.name)
                                        && !id_str.contains(&q)
                                        && mid_str != q
                                    {
                                        continue;
                                    }
                                }
                                shown += 1;
                                let is_fav = favorites.iter().any(|f| {
                                    f.is_face == is_face
                                        && f.bank_id == entry.bank_id
                                        && f.motion_id == entry.motion_id
                                });
                                let is_active = catalog.active_bank_id == Some(entry.bank_id)
                                    && catalog.active_motion_id == Some(entry.motion_id);
                                let label = if entry.end_frame > 0.0 {
                                    format!(
                                        "{}:{}  {}  ({:.0}f)",
                                        entry.bank_id, entry.motion_id, entry.name, entry.end_frame
                                    )
                                } else {
                                    format!("{}:{}  {}", entry.bank_id, entry.motion_id, entry.name)
                                };
                                let row = egui::Id::unique((
                                    "motion_catalog_row",
                                    is_floating,
                                    catalog.target,
                                    catalog.layer,
                                    entry.bank_id,
                                    entry.motion_id,
                                ));
                                ui.scope_builder(egui::UiBuilder::new().scope_id(row), |ui| {
                                    ui.horizontal(|ui| {
                                        if ui
                                            .add(egui::Button::selectable(is_fav, "*").small())
                                            .on_hover_text(if is_fav {
                                                "Remove from favorites"
                                            } else {
                                                "Add to favorites"
                                            })
                                            .clicked()
                                        {
                                            toggle_fav = Some((
                                                entry.bank_id,
                                                entry.motion_id,
                                                entry.name.clone(),
                                            ));
                                        }
                                        if ui
                                            .add_enabled(
                                                interactive,
                                                egui::Button::selectable(is_active, label),
                                            )
                                            .clicked()
                                        {
                                            bank_input = entry.bank_id;
                                            id_input = entry.motion_id;
                                            actions.motion_play = Some(MotionPlayRequest {
                                                target: catalog.target,
                                                layer: catalog.layer,
                                                bank_id: entry.bank_id,
                                                motion_id: entry.motion_id,
                                                start_frame: 0.0,
                                            });
                                        }
                                    })
                                });
                            }
                        }

                        if let Some((b, m, name)) = toggle_fav {
                            if let Some(pos) = favorites.iter().position(|f| {
                                f.is_face == is_face && f.bank_id == b && f.motion_id == m
                            }) {
                                favorites.remove(pos);
                            } else {
                                favorites.push(MotionFavorite {
                                    is_face,
                                    bank_id: b,
                                    motion_id: m,
                                    name,
                                });
                            }
                        }

                        if shown == 0 {
                            ui.weak(if fav_only {
                                "No favorite motions yet (click * on any row to bookmark)"
                            } else {
                                "No matching motions"
                            });
                        }
                    });
            });

        ui.data_mut(|d| {
            d.insert_temp(bank_filter_id, bank_filter);
            d.insert_temp(fav_only_id, fav_only);
            d.insert_temp(search_id, search);
        });
    }

    ui.data_mut(|d| d.insert_temp(inputs_id, (bank_input, id_input)));
}

fn step_button_with_hold(ui: &mut Ui, interactive: bool, label: &str, tooltip: &str) -> bool {
    let resp = ui
        .add_enabled(
            interactive,
            egui::Button::new(label)
                .small()
                .sense(egui::Sense::click_and_drag()),
        )
        .on_hover_text(tooltip);
    if !interactive {
        return false;
    }
    let held = resp.is_pointer_button_down_on();
    let initial = resp.clicked();
    hold_repeat_trigger(ui.ctx(), resp.id.with("hold_repeat"), initial, held)
}

fn hold_repeat_trigger(
    ctx: &egui::Context,
    id: egui::Id,
    initial_trigger: bool,
    is_held: bool,
) -> bool {
    const INITIAL_DELAY_SECS: f64 = 0.25;
    const REPEAT_INTERVAL_SECS: f64 = 0.05;

    let now = ctx.input(|i| i.time);
    let prev = ctx.data(|d| d.get_temp::<(f64, f64)>(id));

    if !is_held {
        if prev.is_some() {
            ctx.data_mut(|d| d.remove::<(f64, f64)>(id));
        }
        return initial_trigger;
    }

    ctx.request_repaint();
    match prev {
        None => {
            ctx.data_mut(|d| d.insert_temp(id, (now, now)));
            true
        }
        Some((start, last)) => {
            if now - start >= INITIAL_DELAY_SECS && now - last >= REPEAT_INTERVAL_SECS {
                ctx.data_mut(|d| d.insert_temp(id, (start, now)));
                true
            } else {
                false
            }
        }
    }
}

fn draw_part_chip(
    ui: &mut Ui,
    interactive: bool,
    visible: bool,
    changed: bool,
    label: &str,
    sublabel: &str,
    tooltip: &str,
) -> egui::Response {
    let (fill, text_color, stroke_color) = if visible {
        (
            egui::Color32::from_rgba_unmultiplied(36, 66, 48, 235),
            egui::Color32::from_rgb(225, 245, 230),
            if changed {
                egui::Color32::from_rgb(240, 180, 70)
            } else {
                egui::Color32::from_rgb(72, 130, 92)
            },
        )
    } else {
        (
            egui::Color32::from_rgba_unmultiplied(34, 34, 38, 220),
            egui::Color32::from_gray(135),
            if changed {
                egui::Color32::from_rgb(240, 180, 70)
            } else {
                egui::Color32::from_gray(72)
            },
        )
    };

    let mut text = if sublabel.is_empty() {
        egui::RichText::new(label).color(text_color)
    } else {
        egui::RichText::new(format!("{label}  [{sublabel}]")).color(text_color)
    };
    if !visible {
        text = text.strikethrough();
    }

    let button = egui::Button::new(text)
        .fill(fill)
        .stroke(egui::Stroke::new(
            if changed { 1.5 } else { 1.0 },
            stroke_color,
        ))
        .corner_radius(4.0);
    ui.add_enabled(interactive, button).on_hover_text(tooltip)
}

#[allow(clippy::too_many_arguments)]
fn handle_part_chip_interaction(
    resp: egui::Response,
    view_revision: u64,
    mesh_index: usize,
    part_id: u8,
    visible: bool,
    changed: bool,
    copy_text: String,
    action_slot: &mut Option<MeshPartsAction>,
) {
    if resp.clicked() {
        *action_slot = Some(MeshPartsAction {
            revision: view_revision,
            change: MeshPartsChange::Set {
                mesh: mesh_index,
                id: part_id,
                visible: !visible,
            },
        });
    }
    resp.context_menu(|ui| {
        if ui
            .button(if visible { "Hide part" } else { "Show part" })
            .clicked()
        {
            *action_slot = Some(MeshPartsAction {
                revision: view_revision,
                change: MeshPartsChange::Set {
                    mesh: mesh_index,
                    id: part_id,
                    visible: !visible,
                },
            });
            ui.close();
        }
        if ui
            .add_enabled(changed, egui::Button::new("Restore original"))
            .clicked()
        {
            *action_slot = Some(MeshPartsAction {
                revision: view_revision,
                change: MeshPartsChange::Set {
                    mesh: mesh_index,
                    id: part_id,
                    visible: !visible,
                },
            });
            ui.close();
        }
        if ui
            .button("Solo (hide all others)")
            .on_hover_text("Show only this part and hide every other part on this character")
            .clicked()
        {
            *action_slot = Some(MeshPartsAction {
                revision: view_revision,
                change: MeshPartsChange::Solo {
                    mesh: mesh_index,
                    id: part_id,
                },
            });
            ui.close();
        }
        ui.separator();
        if ui.button("Copy label").clicked() {
            ui.ctx().copy_text(copy_text);
            ui.close();
        }
    });
}

fn draw_mesh_parts_section(
    ui: &mut Ui,
    player_view: &MeshPartsView,
    partner_view: &MeshPartsView,
    actions: &mut ActionRequests,
    popped_out: &mut bool,
    interactive: bool,
) {
    let has_player = !player_view.meshes.is_empty();
    let has_partner = !partner_view.meshes.is_empty();
    if !has_player && !has_partner {
        return;
    }

    let total_hidden: usize = player_view
        .meshes
        .iter()
        .chain(&partner_view.meshes)
        .flat_map(|m| &m.parts)
        .filter(|p| !p.visible)
        .count();

    let header_title = match (has_player, has_partner, total_hidden) {
        (true, true, 0) => format!(
            "Mesh parts  (Player: {} | Partner: {})",
            player_view.meshes.len(),
            partner_view.meshes.len()
        ),
        (true, true, h) => format!(
            "Mesh parts  (Player: {} | Partner: {} | {h} hidden)",
            player_view.meshes.len(),
            partner_view.meshes.len()
        ),
        (true, false, 0) => format!("Mesh parts  (Player: {})", player_view.meshes.len()),
        (true, false, h) => format!(
            "Mesh parts  (Player: {} | {h} hidden)",
            player_view.meshes.len()
        ),
        (false, true, 0) => format!("Mesh parts  (Partner: {})", partner_view.meshes.len()),
        (false, true, h) => format!(
            "Mesh parts  (Partner: {} | {h} hidden)",
            partner_view.meshes.len()
        ),
        (false, false, _) => unreachable!(),
    };

    ui.add_space(4.0);
    if *popped_out {
        ui.horizontal_wrapped(|ui| {
            ui.weak(format!("{header_title} — floating window"));
            if ui.small_button("Dock back").clicked() {
                *popped_out = false;
            }
        });
        return;
    }

    let id = ui.make_persistent_id("character_mesh_parts");
    egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false)
        .show_header(ui, |ui| {
            ui.label(header_title);
            if ui
                .small_button("Pop out")
                .on_hover_text("Open Mesh Parts in an independent resizable floating window")
                .clicked()
            {
                *popped_out = true;
            }
        })
        .body(|ui| {
            draw_mesh_parts_body(
                ui,
                player_view,
                partner_view,
                actions,
                popped_out,
                interactive,
                false,
            );
        });
}

pub(super) fn draw_mesh_parts_body(
    ui: &mut Ui,
    player_view: &MeshPartsView,
    partner_view: &MeshPartsView,
    actions: &mut ActionRequests,
    popped_out: &mut bool,
    interactive: bool,
    is_floating: bool,
) {
    let has_player = !player_view.meshes.is_empty();
    let has_partner = !partner_view.meshes.is_empty();
    if !has_player && !has_partner {
        ui.weak("No character meshes loaded.");
        return;
    }

    let target_id = egui::Id::unique("mesh_parts_target");
    let mut target = ui
        .data(|data| data.get_temp::<MeshPartsTarget>(target_id))
        .unwrap_or(MeshPartsTarget::Player);
    if target == MeshPartsTarget::Partner && !has_partner {
        target = MeshPartsTarget::Player;
    } else if target == MeshPartsTarget::Player && !has_player {
        target = MeshPartsTarget::Partner;
    }

    // 1. Character switcher + batch actions + Pop out / Dock
    let (view, action_slot, batch_slot, salt_prefix) = match target {
        MeshPartsTarget::Player => (
            player_view,
            &mut actions.player_mesh_parts,
            &mut actions.player_mesh_parts_batch,
            "player",
        ),
        MeshPartsTarget::Partner => (
            partner_view,
            &mut actions.partner_mesh_parts,
            &mut actions.partner_mesh_parts_batch,
            "partner",
        ),
    };

    let total_parts = view.meshes.iter().map(|m| m.parts.len()).sum::<usize>();
    let hidden_count = view
        .meshes
        .iter()
        .flat_map(|m| &m.parts)
        .filter(|p| !p.visible)
        .count();
    let visible_count = total_parts.saturating_sub(hidden_count);
    let changed_count = view
        .meshes
        .iter()
        .flat_map(|m| &m.parts)
        .filter(|p| p.changed())
        .count();

    ui.horizontal_wrapped(|ui| {
        if has_player
            && ui
                .add(egui::Button::selectable(
                    target == MeshPartsTarget::Player,
                    format!("Player ({})", player_view.meshes.len()),
                ))
                .clicked()
        {
            target = MeshPartsTarget::Player;
        }
        if has_partner
            && ui
                .add(egui::Button::selectable(
                    target == MeshPartsTarget::Partner,
                    format!("Partner ({})", partner_view.meshes.len()),
                ))
                .clicked()
        {
            target = MeshPartsTarget::Partner;
        }
        ui.separator();
        if ui
            .add_enabled(
                interactive && hidden_count > 0,
                egui::Button::new("Show all").small(),
            )
            .clicked()
        {
            *action_slot = Some(MeshPartsAction {
                revision: view.revision,
                change: MeshPartsChange::SetAll { visible: true },
            });
        }
        if ui
            .add_enabled(
                interactive && hidden_count < total_parts,
                egui::Button::new("Hide all").small(),
            )
            .clicked()
        {
            *action_slot = Some(MeshPartsAction {
                revision: view.revision,
                change: MeshPartsChange::SetAll { visible: false },
            });
        }
        let restore_label = if changed_count > 0 {
            egui::RichText::new(format!("Restore ({changed_count})"))
                .color(egui::Color32::from_rgb(245, 190, 80))
        } else {
            egui::RichText::new("Restore")
        };
        if ui
            .add_enabled(
                interactive && changed_count > 0,
                egui::Button::new(restore_label).small(),
            )
            .on_hover_text("Restore visibility for all modified parts")
            .clicked()
        {
            *action_slot = Some(MeshPartsAction {
                revision: view.revision,
                change: MeshPartsChange::Restore,
            });
        }
        ui.separator();
        if is_floating {
            if ui
                .small_button("Dock")
                .on_hover_text("Dock back into VISIBILITY & STEALTH")
                .clicked()
            {
                *popped_out = false;
            }
        } else if ui
            .small_button("Pop out")
            .on_hover_text("Open Mesh Parts in an independent resizable floating window")
            .clicked()
        {
            *popped_out = true;
        }
    });
    ui.data_mut(|data| data.insert_temp(target_id, target));

    // 2. Search + quick state filter pills
    let filter_id = egui::Id::unique(("mesh_parts_filter", salt_prefix));
    let mode_id = egui::Id::unique(("mesh_parts_mode", salt_prefix));
    let mut filter = ui
        .data(|data| data.get_temp::<String>(filter_id))
        .unwrap_or_default();
    let mut mode = ui
        .data(|data| data.get_temp::<MeshPartsFilterMode>(mode_id))
        .unwrap_or(MeshPartsFilterMode::All);

    ui.horizontal_wrapped(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut filter)
                .hint_text("Filter name / material / part…")
                .desired_width(175.0),
        );
        if !filter.is_empty() && ui.small_button("×").on_hover_text("Clear filter").clicked() {
            filter.clear();
        }
        ui.separator();
        for (m, label) in [
            (MeshPartsFilterMode::All, format!("All ({total_parts})")),
            (
                MeshPartsFilterMode::Visible,
                format!("Visible ({visible_count})"),
            ),
            (
                MeshPartsFilterMode::Hidden,
                format!("Hidden ({hidden_count})"),
            ),
            (
                MeshPartsFilterMode::Changed,
                format!("Changed ({changed_count})"),
            ),
        ] {
            if ui.add(egui::Button::selectable(mode == m, label)).clicked() {
                mode = m;
            }
        }
    });

    let query = filter.trim().to_lowercase();
    ui.data_mut(|data| {
        data.insert_temp(filter_id, filter);
        data.insert_temp(mode_id, mode);
    });

    // 3. Framed scrollable container with chip grid (single-part) + compact rows (multi-part)
    let matches_mode = |visible: bool, changed: bool| match mode {
        MeshPartsFilterMode::All => true,
        MeshPartsFilterMode::Visible => visible,
        MeshPartsFilterMode::Hidden => !visible,
        MeshPartsFilterMode::Changed => changed,
    };

    let mut single_entries = Vec::new();
    let mut multi_entries = Vec::new();
    let mut filtered_targets: Vec<(usize, u8)> = Vec::new();
    let mut filtered_hidden = 0_usize;
    let mut filtered_visible = 0_usize;

    for (mesh_index, mesh) in view.meshes.iter().enumerate() {
        let labels = &mesh.label;
        let matches_name = query.is_empty()
            || labels
                .object
                .as_ref()
                .is_some_and(|n| super::matches_query(&query, n))
            || labels
                .materials
                .iter()
                .any(|n| super::matches_query(&query, n));
        let matches_id = |id: u8| {
            let num = format!("{id}");
            query == num || query == format!("p{num}") || query == format!("part {num}")
        };
        let mut any_part_visible_in_filter = false;
        for p in &mesh.parts {
            if (matches_name || matches_id(p.id)) && matches_mode(p.visible, p.changed()) {
                any_part_visible_in_filter = true;
                filtered_targets.push((mesh_index, p.id));
                if p.visible {
                    filtered_visible += 1;
                } else {
                    filtered_hidden += 1;
                }
            }
        }
        if !any_part_visible_in_filter {
            continue;
        }
        if mesh.parts.len() == 1 {
            single_entries.push((mesh_index, mesh));
        } else {
            multi_entries.push((mesh_index, mesh, matches_name));
        }
    }

    let filter_active = !query.is_empty() || mode != MeshPartsFilterMode::All;
    if filter_active && !filtered_targets.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.weak(format!("Filtered ({}):", filtered_targets.len()));
            if ui
                .add_enabled(
                    interactive && filtered_hidden > 0,
                    egui::Button::new("Show filtered").small(),
                )
                .clicked()
            {
                *batch_slot = Some(MeshPartsBatchAction {
                    revision: view.revision,
                    targets: filtered_targets.clone(),
                    visible: true,
                });
            }
            if ui
                .add_enabled(
                    interactive && filtered_visible > 0,
                    egui::Button::new("Hide filtered").small(),
                )
                .clicked()
            {
                *batch_slot = Some(MeshPartsBatchAction {
                    revision: view.revision,
                    targets: filtered_targets.clone(),
                    visible: false,
                });
            }
        });
    }

    let scroll_max_h = if is_floating {
        (ui.available_height() - 8.0).max(140.0)
    } else {
        320.0
    };

    egui::Frame::group(ui.style())
        .inner_margin(egui::Margin::same(6))
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(("mesh_parts_rows", salt_prefix, is_floating))
                .max_height(scroll_max_h)
                .auto_shrink([false, !is_floating])
                .show(ui, |ui| {
                    if single_entries.is_empty() && multi_entries.is_empty() {
                        ui.weak("No matching mesh parts");
                        return;
                    }

                    if !single_entries.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                            for &(mesh_index, mesh) in &single_entries {
                                let part = &mesh.parts[0];
                                let (primary, secondary, tooltip) =
                                    mesh_display_name(mesh_index, &mesh.label);
                                let state_line = if part.visible {
                                    "Visible (click to hide · right-click for menu)"
                                } else {
                                    "Hidden (click to show · right-click for menu)"
                                };
                                let full_tip = format!(
                                    "#{mesh_index} · {tooltip}\nPart {} · {state_line}",
                                    part.id
                                );
                                let copy_name = if secondary.is_empty() {
                                    format!("{primary} (Part {})", part.id)
                                } else {
                                    format!("{primary} [{secondary}] (Part {})", part.id)
                                };
                                let resp = draw_part_chip(
                                    ui,
                                    interactive,
                                    part.visible,
                                    part.changed(),
                                    &primary,
                                    &secondary,
                                    &full_tip,
                                );
                                handle_part_chip_interaction(
                                    resp,
                                    view.revision,
                                    mesh_index,
                                    part.id,
                                    part.visible,
                                    part.changed(),
                                    copy_name,
                                    action_slot,
                                );
                            }
                        });
                    }

                    if !single_entries.is_empty() && !multi_entries.is_empty() {
                        ui.add_space(4.0);
                        ui.separator();
                    }

                    for (mesh_index, mesh, matches_name) in multi_entries {
                        let (primary, secondary, tooltip) =
                            mesh_display_name(mesh_index, &mesh.label);
                        let vis_cnt = mesh.parts.iter().filter(|p| p.visible).count();
                        let tot_cnt = mesh.parts.len();
                        let mesh_changed = mesh.parts.iter().filter(|p| p.changed()).count();
                        let matches_id = |id: u8| {
                            let num = format!("{id}");
                            query == num
                                || query == format!("p{num}")
                                || query == format!("part {num}")
                        };

                        ui.push_id((view.revision, salt_prefix, mesh_index), |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(5.0, 4.0);
                                let title = if secondary.is_empty() {
                                    primary.clone()
                                } else {
                                    format!("{primary} [{secondary}]")
                                };
                                ui.strong(&title)
                                    .on_hover_text(format!("#{mesh_index} · {tooltip}"));
                                ui.weak(format!("{vis_cnt}/{tot_cnt}"));
                                if ui
                                    .add_enabled(
                                        interactive && vis_cnt < tot_cnt,
                                        egui::Button::new("On").small(),
                                    )
                                    .on_hover_text("Show all parts of this mesh")
                                    .clicked()
                                {
                                    *action_slot = Some(MeshPartsAction {
                                        revision: view.revision,
                                        change: MeshPartsChange::SetMesh {
                                            mesh: mesh_index,
                                            visible: true,
                                        },
                                    });
                                }
                                if ui
                                    .add_enabled(
                                        interactive && vis_cnt > 0,
                                        egui::Button::new("Off").small(),
                                    )
                                    .on_hover_text("Hide all parts of this mesh")
                                    .clicked()
                                {
                                    *action_slot = Some(MeshPartsAction {
                                        revision: view.revision,
                                        change: MeshPartsChange::SetMesh {
                                            mesh: mesh_index,
                                            visible: false,
                                        },
                                    });
                                }
                                if mesh_changed > 0
                                    && ui
                                        .add_enabled(
                                            interactive,
                                            egui::Button::new(
                                                egui::RichText::new("Restore")
                                                    .color(egui::Color32::from_rgb(245, 190, 80)),
                                            )
                                            .small(),
                                        )
                                        .on_hover_text("Restore modified parts of this mesh")
                                        .clicked()
                                {
                                    *action_slot = Some(MeshPartsAction {
                                        revision: view.revision,
                                        change: MeshPartsChange::RestoreMesh { mesh: mesh_index },
                                    });
                                }
                                for part in &mesh.parts {
                                    if !(matches_name || matches_id(part.id))
                                        || !matches_mode(part.visible, part.changed())
                                    {
                                        continue;
                                    }
                                    let state_line = if part.visible {
                                        "Visible (click to hide · right-click for menu)"
                                    } else {
                                        "Hidden (click to show · right-click for menu)"
                                    };
                                    let full_tip = format!(
                                        "#{mesh_index} · {tooltip}\nPart {} · {state_line}",
                                        part.id
                                    );
                                    let resp = draw_part_chip(
                                        ui,
                                        interactive,
                                        part.visible,
                                        part.changed(),
                                        &format!("P{}", part.id),
                                        "",
                                        &full_tip,
                                    );
                                    handle_part_chip_interaction(
                                        resp,
                                        view.revision,
                                        mesh_index,
                                        part.id,
                                        part.visible,
                                        part.changed(),
                                        format!("{title} (Part {})", part.id),
                                        action_slot,
                                    );
                                }
                            });
                        });
                    }
                });
        });
}

pub(super) fn draw_weapon_feel_card(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    snapshot: Snapshot,
    interactive: bool,
) {
    let caps = snapshot.capabilities;
    Weapon.card(ui, "HANDLING & COMBAT FEEL", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled(
                interactive && caps.no_recoil,
                egui::Checkbox::new(&mut state.cheats.no_recoil, hl(ui, "No recoil")),
            );
            ui.add_enabled(
                interactive && caps.fit_crosshair,
                egui::Checkbox::new(
                    &mut state.cheats.fit_crosshair,
                    hl(ui, "Instant crosshair focus (Fit crosshair)"),
                ),
            );
            ui.add_enabled(
                interactive && caps.full_auto,
                egui::Checkbox::new(
                    &mut state.cheats.full_auto,
                    hl(ui, "Full-auto fire (all guns)"),
                ),
            );
        });
        ui.add_space(3.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled(
                interactive,
                egui::Checkbox::new(
                    &mut state.cheats.infinite_penetration,
                    hl(ui, "Bullet penetration (99x)"),
                ),
            )
            .on_hover_text(
                "Overrides ThroughNum to 99 so every gun pierces through lines of enemies",
            );
            ui.add_enabled(
                interactive,
                egui::Checkbox::new(
                    &mut state.cheats.always_critical,
                    hl(ui, "100% Critical / Headshot"),
                ),
            )
            .on_hover_text("Forces 100% critical hit rate on all player weapon & melee attacks");
            ui.add_enabled(
                interactive,
                egui::Checkbox::new(&mut state.cheats.no_spread, hl(ui, "No spread (Laser)")),
            )
            .on_hover_text("Zeroes bullet random spread radius for pinpoint accuracy on every gun");
        });
        ui.add_space(4.0);
        draw_weapon_rate_control(
            ui,
            "Weapon damage",
            &mut state.cheats.weapon_damage_multiplier,
            interactive,
        );
        ui.add_space(2.0);
        draw_weapon_rate_control(
            ui,
            "Magazine size",
            &mut state.cheats.magazine_multiplier,
            interactive,
        );
        ui.add_space(2.0);
        draw_weapon_rate_control(
            ui,
            "Fire rate",
            &mut state.cheats.fire_rate,
            interactive && caps.fire_rate,
        );
        ui.add_space(2.0);
        draw_weapon_rate_control(
            ui,
            "Reload speed",
            &mut state.cheats.reload_speed,
            interactive && caps.reload_speed,
        );
    });
}

pub(super) fn draw_weapon_rate_control(ui: &mut Ui, label: &str, value: &mut f32, enabled: bool) {
    ui.add_enabled_ui(enabled, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(label);
            ui.add(
                Slider::new(value, MIN_WEAPON_RATE..=MAX_WEAPON_RATE)
                    .logarithmic(true)
                    .step_by(0.1)
                    .fixed_decimals(1)
                    .suffix("x")
                    .themed(),
            );
            if (*value - DEFAULT_WEAPON_RATE).abs() > 0.01 && ui.button("1.0x").clicked() {
                *value = DEFAULT_WEAPON_RATE;
            }
        });
    });
}

pub(super) fn draw_teleport_card(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    snapshot: Snapshot,
    interactive: bool,
) {
    let caps = snapshot.capabilities;
    Player.card(ui, "PLAYER POSITION & POSING", |ui| {
        ui.horizontal_wrapped(|ui| {
            let pos_text = snapshot.player_pos.map_or_else(
                || "—".to_string(),
                |[x, y, z]| format!("X {x:.2}  Y {y:.2}  Z {z:.2}"),
            );
            ui.label(format!("Player pos: {pos_text}"));
            if let Some(pos) = snapshot.player_pos
                && !*state.live_drag_pos
                && ui.button("Copy").clicked()
            {
                *state.teleport_input = pos;
            }
            if ui
                .add_enabled(
                    interactive && caps.teleport_partner && snapshot.partner_pos.is_some(),
                    egui::Button::new(hl(ui, "To partner")),
                )
                .on_hover_text("Teleport player 1.2m in front of partner")
                .clicked()
            {
                state.actions.teleport_player_to_partner = true;
            }
            if ui
                .add_enabled(
                    interactive && caps.teleport_partner && snapshot.partner_pos.is_some(),
                    egui::Button::new(hl(ui, "Swap")),
                )
                .on_hover_text("Swap positions and facing direction with partner")
                .clicked()
            {
                state.actions.swap_player_partner = true;
            }
        });

        ui.add_space(4.0);
        ui.add_enabled_ui(interactive && caps.teleport, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .checkbox(state.live_drag_pos, hl(ui, "Live drag"))
                    .changed()
                    && *state.live_drag_pos
                    && let Some(pos) = snapshot.player_pos
                {
                    *state.teleport_input = pos;
                }
                ui.checkbox(&mut state.cheats.freeze_position, hl(ui, "Freeze position"));
                ui.add_enabled(
                    !state.cheats.freeze_position,
                    egui::Checkbox::new(&mut state.cheats.freeze_pos_x, hl(ui, "Freeze X")),
                );
                ui.add_enabled(
                    !state.cheats.freeze_position,
                    egui::Checkbox::new(&mut state.cheats.freeze_pos_y, hl(ui, "Freeze Y")),
                );
                ui.add_enabled(
                    !state.cheats.freeze_position,
                    egui::Checkbox::new(&mut state.cheats.freeze_pos_z, hl(ui, "Freeze Z")),
                );
            });

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let mut dragged = false;
                let mut any_active = false;
                let mut active_drag_axis = None;
                let mut hovered_axis = None;
                for (idx, ((label, color), axis)) in [
                    ("X", AXIS_X_COLOR),
                    ("Y", AXIS_Y_COLOR),
                    ("Z", AXIS_Z_COLOR),
                ]
                .into_iter()
                .zip(state.teleport_input.iter_mut())
                .enumerate()
                {
                    let label_resp = ui.label(RichText::new(label).strong().color(color));
                    let resp = ui.add(DragValue::new(axis).speed(0.1).fixed_decimals(2));
                    dragged |= resp.changed();
                    let is_active = resp.dragged() || resp.has_focus();
                    any_active |= is_active;
                    if is_active {
                        active_drag_axis = Some(idx);
                    }
                    if resp.hovered() || label_resp.hovered() {
                        hovered_axis = Some(idx);
                    }
                }
                *state.highlighted_axis = active_drag_axis.or(hovered_axis);

                if *state.live_drag_pos {
                    if dragged {
                        state.actions.teleport_to = Some(*state.teleport_input);
                    } else if !any_active && let Some(pos) = snapshot.player_pos {
                        *state.teleport_input = pos;
                    }
                } else if ui.button("Teleport").clicked() {
                    state.actions.teleport_to = Some(*state.teleport_input);
                }
                ui.checkbox(state.show_player_axes, "Show XYZ axes");
            });

            // Player Yaw & Face Partner
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let live_deg = snapshot.player_yaw.map(|r| r.to_degrees().round());
                ui.label(hl(ui, "Player Yaw"));
                let slider_resp = ui.add(
                    Slider::new(state.player_yaw_deg_input, -180.0..=180.0)
                        .step_by(1.0)
                        .fixed_decimals(0)
                        .suffix("°")
                        .themed(),
                );
                let user_editing_yaw = slider_resp.clicked()
                    || slider_resp.dragged()
                    || slider_resp.drag_stopped()
                    || slider_resp.has_focus()
                    || slider_resp.lost_focus();
                if slider_resp.dragged() || (slider_resp.changed() && user_editing_yaw) {
                    state.actions.set_player_yaw = Some(state.player_yaw_deg_input.to_radians());
                } else if !user_editing_yaw && let Some(deg) = live_deg {
                    *state.player_yaw_deg_input = deg.clamp(-180.0, 180.0);
                }
                if ui
                    .add_enabled(
                        caps.partner_health && snapshot.partner_pos.is_some(),
                        egui::Button::new(hl(ui, "Face partner")),
                    )
                    .clicked()
                {
                    state.actions.face_player_to_partner = true;
                }
                if ui
                    .button(hl(ui, "Face camera"))
                    .on_hover_text("Rotate player to face the current camera (supports FreeCam)")
                    .clicked()
                {
                    state.actions.face_player_to_camera = true;
                }
            });
        });

        // Player Pose / Animation Freeze & Freeze All Characters
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled(
                interactive,
                egui::Checkbox::new(
                    &mut state.cheats.freeze_player_animation,
                    hl(ui, "Freeze player animation"),
                ),
            )
            .on_hover_text("Sets player TimeScale to 0.0x to freeze pose & expression");
            draw_inline_hotkey_control(
                ui,
                HotkeySlot::FreezePlayerAnim,
                &mut state.display.freeze_player_anim_key,
                true,
                state.capturing_hotkey,
                state.bind_hotkey_slot,
                state.cancel_bind_clicked,
            );
            let player_anim_frozen =
                state.cheats.freeze_player_animation || state.cheats.freeze_all_characters;
            if ui
                .add_enabled(
                    interactive && player_anim_frozen,
                    egui::Button::new(hl(ui, "Step +1")),
                )
                .on_hover_text("Advance player animation slightly (~45ms) to fine-tune pose")
                .clicked()
            {
                state.actions.step_player_pose = true;
            }
        });

        ui.add_space(3.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled(
                interactive,
                egui::Checkbox::new(
                    &mut state.cheats.freeze_all_characters,
                    hl(ui, "Freeze all characters (Player + Partner + Enemies)"),
                ),
            )
            .on_hover_text("Freezes Player, Partner, and all Enemies at 0.0x TimeScale while keeping FreeCam & Lights responsive");
            draw_inline_hotkey_control(
                ui,
                HotkeySlot::FreezeAllChars,
                &mut state.display.freeze_all_chars_key,
                true,
                state.capturing_hotkey,
                state.bind_hotkey_slot,
                state.cancel_bind_clicked,
            );
        });

        draw_hotkey_warning(
            ui,
            state.hotkey_warning,
            &[
                HotkeySlot::FreezePlayerAnim,
                HotkeySlot::FreezeAllChars,
                HotkeySlot::NoClip,
                HotkeySlot::BlinkForward,
            ],
        );

        // NoClip / Fly, Wallhack (Stairs-Safe) & Teleport to Aim (Raycast)
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled(
                interactive && caps.noclip,
                egui::Checkbox::new(&mut state.cheats.noclip, hl(ui, "NoClip / Fly")),
            )
            .on_hover_text(super::i18n::t(ui,
                "Walk through walls and stand in midair. WASD moves horizontally, Space/E rises, Ctrl/Q/C descends, and Shift moves faster.",
            ));
            draw_inline_hotkey_control(
                ui,
                HotkeySlot::NoClip,
                &mut state.display.noclip_key,
                true,
                state.capturing_hotkey,
                state.bind_hotkey_slot,
                state.cancel_bind_clicked,
            );
            ui.separator();
            ui.add_enabled(
                interactive && caps.teleport && !state.cheats.noclip,
                egui::Checkbox::new(&mut state.cheats.wallhack, hl(ui, "Wallhack (stairs-safe)")),
            )
            .on_hover_text(
                "Pass through barriers while tracking slopes and stairs. Press E while hovering to descend to terrain below.",
            );
            if state.cheats.noclip && snapshot.noclip_waiting {
                ui.small(super::i18n::t(ui, "Waiting for normal movement..."));
            }
        });

        ui.horizontal_wrapped(|ui| {
            ui
                .add_enabled(
                    interactive && caps.teleport,
                    egui::Checkbox::new(
                        &mut state.cheats.terrain_support,
                        hl(ui, "Terrain support"),
                    ),
                )
                .on_hover_text(
                    "Generate approximate walkable collision on nearby environment meshes. Turn on near the surface; gaps and steep slopes can still occur.",
                );
            ui.add_enabled(
                interactive && caps.teleport && state.cheats.terrain_support,
                egui::Checkbox::new(
                    &mut state.cheats.terrain_support_visualize,
                    hl(ui, "Visualize"),
                ),
            )
            .on_hover_text(
                "Draw the active sloped collision slabs and surface normals in 3D (green = gentle, yellow = moderate, orange = steep).",
            );
        });
        ui.add_space(3.0);
        ui.horizontal_wrapped(|ui| {
            ui.label("Fly speed");
            ui.add_enabled(
                interactive && caps.teleport,
                Slider::new(
                    &mut state.cheats.noclip_speed,
                    MIN_NOCLIP_SPEED..=MAX_NOCLIP_SPEED,
                )
                .step_by(0.5)
                .fixed_decimals(1)
                .suffix(" m/s")
                .themed(),
            );
        });

        ui.horizontal_wrapped(|ui| {
            use GroundRecoveryStatus as Status;

            let blocked = state.cheats.ground_recovery_blocked();
            if ui
                .add_enabled(
                    interactive
                        && caps.ground_recovery
                        && snapshot.player_pos.is_some()
                        && !blocked
                        && snapshot.ground_recovery != Status::Landing,
                    egui::Button::new(hl(ui, "Recover footing")),
                )
                .on_hover_text(super::i18n::t(
                    ui,
                    "Find solid ground below you or return to the game's last recovery point.",
                ))
                .on_disabled_hover_text(super::i18n::t(
                    ui,
                    if blocked {
                        "Disable flight and position or animation locks to recover."
                    } else {
                        "Unavailable"
                    },
                ))
                .clicked()
            {
                state.actions.recover_ground = true;
            }
            let message = match snapshot.ground_recovery {
                Status::Idle => return,
                Status::Landing => "Landing...",
                Status::Recovered => "Footing restored.",
                Status::NoGround => "No safe ground found. Pick a landing point with Aim target.",
                Status::Blocked => "Resume player control to recover.",
                Status::Failed => "Could not confirm a landing.",
            };
            ui.small(super::i18n::t(ui, message));
        });

        // 3D Aim Laser Preview & Click-on-Screen Placement
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(hl(ui, "Aim target"));
            for (kind, label) in AimTargetKind::ALL {
                let enabled = match kind {
                    AimTargetKind::Player => interactive && caps.teleport,
                    AimTargetKind::Partner => interactive && caps.teleport_partner,
                    AimTargetKind::AddWaypoint => interactive,
                };
                if ui
                    .add_enabled(
                        enabled,
                        egui::Button::selectable(*state.aim_target == kind, label),
                    )
                    .clicked()
                {
                    *state.aim_target = kind;
                }
            }
        });

        ui.add_space(3.0);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    interactive && caps.teleport,
                    egui::Checkbox::new(state.aim_laser_preview, hl(ui, "Laser preview")),
                )
                .on_hover_text(
                    "Shows live 3D laser beam + target ring under crosshair; click Apply or press hotkey to execute",
                )
                .changed()
                && *state.aim_laser_preview
            {
                *state.aim_pick_on_screen = false;
            }
            if ui
                .add_enabled(
                    interactive && caps.teleport,
                    egui::Checkbox::new(state.aim_pick_on_screen, hl(ui, "Pick on screen")),
                )
                .on_hover_text(
                    "Hover over the 3D game world and Left-Click to place continuously (Right-Click or Esc to exit)",
                )
                .changed()
                && *state.aim_pick_on_screen
            {
                *state.aim_laser_preview = false;
            }
            let can_apply = interactive
                && caps.teleport
                && (*state.aim_laser_preview || *state.aim_pick_on_screen)
                && (matches!(snapshot.aim_raycast, super::AimRaycast::Hit(_))
                    || (*state.aim_allow_sky && snapshot.aim_raycast == super::AimRaycast::Miss));
            if ui
                .add_enabled(can_apply, egui::Button::new(hl(ui, "Apply")))
                .on_hover_text("Apply selected target action at the previewed 3D point")
                .clicked()
            {
                *state.aim_apply_clicked = true;
            }
            draw_inline_hotkey_control(
                ui,
                HotkeySlot::BlinkForward,
                &mut state.display.blink_key,
                true,
                state.capturing_hotkey,
                state.bind_hotkey_slot,
                state.cancel_bind_clicked,
            );
        });

        ui.add_space(3.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled(
                interactive && caps.teleport,
                egui::Checkbox::new(state.aim_allow_sky, hl(ui, "Allow sky")),
            )
            .on_hover_text("When aiming at open sky (no surface hit), fall back to Sky dist");
            ui.end_row();
            ui.label("Sky dist");
            ui.add_enabled(
                interactive && caps.teleport && *state.aim_allow_sky,
                Slider::new(
                    &mut state.cheats.blink_distance,
                    MIN_BLINK_DISTANCE..=MAX_BLINK_DISTANCE,
                )
                .step_by(0.5)
                .fixed_decimals(1)
                .suffix("m")
                .themed(),
            );
        });

        // Motion Layer 0 Frame Scrubber
        if let Some(end_frame) = snapshot.player_motion_end_frame
            && end_frame > 0.0
        {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(hl(ui, "Motion frame"));
                let slider_resp = ui.add_enabled(
                    interactive,
                    Slider::new(state.motion_frame_input, 0.0..=end_frame)
                        .step_by(0.5)
                        .fixed_decimals(1)
                        .themed(),
                );
                let user_scrubbing = slider_resp.clicked()
                    || slider_resp.dragged()
                    || slider_resp.drag_stopped()
                    || slider_resp.has_focus()
                    || slider_resp.lost_focus();
                if slider_resp.dragged() || (slider_resp.changed() && user_scrubbing) {
                    state.actions.set_player_motion_frame = Some(*state.motion_frame_input);
                } else if !user_scrubbing && let Some(live_f) = snapshot.player_motion_frame {
                    *state.motion_frame_input = live_f.clamp(0.0, end_frame);
                }
                if let (Some(bank), Some(mid)) =
                    (snapshot.player_motion_bank_id, snapshot.player_motion_id)
                {
                    ui.label(
                        RichText::new(format!("Bank {bank} / ID {mid} (max {end_frame:.0})"))
                            .small()
                            .color(Color32::from_rgb(155, 165, 180)),
                    );
                }
            });
        }

        draw_motion_player_section(ui, state, interactive);

        ui.add_space(3.0);
        ui.horizontal_wrapped(|ui| {
            let player_anim_frozen =
                state.cheats.freeze_player_animation || state.cheats.freeze_all_characters;
            ui.label(hl(ui, "Player time scale"));
            ui.add_enabled(
                interactive && !player_anim_frozen,
                Slider::new(
                    &mut state.cheats.player_time_scale,
                    MIN_PLAYER_TIME_SCALE..=MAX_PLAYER_TIME_SCALE,
                )
                .step_by(0.05)
                .fixed_decimals(2)
                .suffix("x")
                .themed(),
            );
            if (state.cheats.player_time_scale - DEFAULT_PLAYER_TIME_SCALE).abs() > 0.01
                && ui
                    .add_enabled(interactive, egui::Button::new("1.0x"))
                    .clicked()
            {
                state.cheats.player_time_scale = DEFAULT_PLAYER_TIME_SCALE;
            }
        });
    });
}

pub(super) fn draw_waypoints_card(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    snapshot: Snapshot,
    interactive: bool,
) {
    let caps = snapshot.capabilities;
    Player.card(
        ui,
        &format!("WAYPOINTS ({})", state.waypoints.len()),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        snapshot.player_pos.is_some(),
                        egui::Button::new(hl(ui, "+ From Player")),
                    )
                    .clicked()
                    && let Some(pos) = snapshot.player_pos
                {
                    let id = *state.next_waypoint_id;
                    *state.next_waypoint_id = id.saturating_add(1);
                    state.waypoints.push(WaypointEntry {
                        id,
                        name: format!("WP {id}"),
                        pos,
                        yaw: snapshot.player_yaw,
                    });
                    *state.selected_waypoint_id = Some(id);
                }
                if ui
                    .add_enabled(
                        snapshot.partner_pos.is_some(),
                        egui::Button::new(hl(ui, "+ From Partner")),
                    )
                    .clicked()
                    && let Some(pos) = snapshot.partner_pos
                {
                    let id = *state.next_waypoint_id;
                    *state.next_waypoint_id = id.saturating_add(1);
                    state.waypoints.push(WaypointEntry {
                        id,
                        name: format!("WP {id}"),
                        pos,
                        yaw: snapshot.partner_yaw,
                    });
                    *state.selected_waypoint_id = Some(id);
                }
                ui.checkbox(state.show_waypoint_ring, hl(ui, "Show 3D rings"));
                if *state.show_waypoint_ring {
                    if ui
                        .add(egui::Button::selectable(
                            *state.show_all_waypoint_rings,
                            "All",
                        ))
                        .clicked()
                    {
                        *state.show_all_waypoint_rings = true;
                    }
                    if ui
                        .add(egui::Button::selectable(
                            !*state.show_all_waypoint_rings,
                            "Selected",
                        ))
                        .clicked()
                    {
                        *state.show_all_waypoint_rings = false;
                    }
                }
            });

            if state.waypoints.is_empty() {
                ui.add_space(3.0);
                ui.label(
                    RichText::new("No waypoints yet. Add from Player or Partner above.")
                        .small()
                        .color(Color32::from_rgb(155, 165, 180)),
                );
                return;
            }

            let mut delete_id: Option<u32> = None;
            ui.add_space(4.0);
            for wp in state.waypoints.iter_mut() {
                let is_selected = *state.selected_waypoint_id == Some(wp.id);
                let row = egui::Id::unique(("waypoint_row", wp.id));
                ui.scope_builder(egui::UiBuilder::new().scope_id(row), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add(egui::Button::selectable(is_selected, format!("#{}", wp.id)))
                            .on_hover_text("Highlight this waypoint on the 3D ring & radar")
                            .clicked()
                        {
                            *state.selected_waypoint_id = Some(wp.id);
                        }
                        ui.add(
                            egui::TextEdit::singleline(&mut wp.name)
                                .desired_width(88.0)
                                .hint_text("Name"),
                        );
                        let [x, y, z] = wp.pos;
                        ui.label(
                            RichText::new(format!("{x:.1}, {y:.1}, {z:.1}"))
                                .small()
                                .color(Color32::from_rgb(155, 165, 180)),
                        );
                        if ui
                            .add_enabled(
                                interactive && caps.teleport,
                                egui::Button::new("-> Player"),
                            )
                            .clicked()
                        {
                            state.actions.teleport_to = Some(wp.pos);
                            state.actions.set_player_yaw = wp.yaw;
                        }
                        if ui
                            .add_enabled(
                                interactive && caps.teleport_partner,
                                egui::Button::new("-> Partner"),
                            )
                            .clicked()
                        {
                            state.actions.teleport_partner_to = Some(wp.pos);
                            state.actions.set_partner_yaw = wp.yaw;
                        }
                        if ui.button("x").on_hover_text("Delete waypoint").clicked() {
                            delete_id = Some(wp.id);
                        }
                    })
                });
            }

            if let Some(id) = delete_id {
                state.waypoints.retain(|w| w.id != id);
                if *state.selected_waypoint_id == Some(id) {
                    *state.selected_waypoint_id = state.waypoints.first().map(|w| w.id);
                }
                for scene in state.scenes.iter_mut() {
                    if scene.player_wp_id == Some(id) {
                        scene.player_wp_id = None;
                    }
                    if scene.partner_wp_id == Some(id) {
                        scene.partner_wp_id = None;
                    }
                }
            }
        },
    );
}

pub(super) fn draw_scenes_card(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    snapshot: Snapshot,
    interactive: bool,
) {
    let caps = snapshot.capabilities;
    Player.card(ui, &format!("SCENES ({})", state.scenes.len()), |ui| {
        ui.horizontal_wrapped(|ui| {
            if ui.button(hl(ui, "+ New Scene")).clicked() {
                let id = *state.next_scene_id;
                *state.next_scene_id = id.saturating_add(1);
                state.scenes.push(SceneEntry {
                    id,
                    name: format!("Scene {id}"),
                    player_wp_id: state.waypoints.first().map(|w| w.id),
                    partner_wp_id: state.waypoints.get(1).map(|w| w.id),
                });
            }
            if ui
                .add_enabled(
                    snapshot.player_pos.is_some() || snapshot.partner_pos.is_some(),
                    egui::Button::new(hl(ui, "+ Capture Current")),
                )
                .on_hover_text(
                    "Creates Waypoints for current Player & Partner positions and binds them into a new Scene",
                )
                .clicked()
            {
                let scene_id = *state.next_scene_id;
                *state.next_scene_id = scene_id.saturating_add(1);
                let player_wp_id = snapshot.player_pos.map(|pos| {
                    let wp_id = *state.next_waypoint_id;
                    *state.next_waypoint_id = wp_id.saturating_add(1);
                    state.waypoints.push(WaypointEntry {
                        id: wp_id,
                        name: format!("S{scene_id} Player"),
                        pos,
                        yaw: snapshot.player_yaw,
                    });
                    wp_id
                });
                let partner_wp_id = snapshot.partner_pos.map(|pos| {
                    let wp_id = *state.next_waypoint_id;
                    *state.next_waypoint_id = wp_id.saturating_add(1);
                    state.waypoints.push(WaypointEntry {
                        id: wp_id,
                        name: format!("S{scene_id} Partner"),
                        pos,
                        yaw: snapshot.partner_yaw,
                    });
                    wp_id
                });
                if let Some(wp_id) = player_wp_id.or(partner_wp_id) {
                    *state.selected_waypoint_id = Some(wp_id);
                }
                state.scenes.push(SceneEntry {
                    id: scene_id,
                    name: format!("Scene {scene_id}"),
                    player_wp_id,
                    partner_wp_id,
                });
            }
        });

        if state.scenes.is_empty() {
            ui.add_space(3.0);
            ui.label(
                RichText::new(
                    "No scenes yet. Bind any Waypoint to Player and Partner for reusable photo setups.",
                )
                .small()
                .color(Color32::from_rgb(155, 165, 180)),
            );
            return;
        }

        let wp_label = |waypoints: &[WaypointEntry], wp_id: Option<u32>| -> String {
            match wp_id.and_then(|id| waypoints.iter().find(|w| w.id == id)) {
                Some(w) => format!("#{} {}", w.id, w.name),
                None => "None".to_string(),
            }
        };

        let mut delete_scene_id: Option<u32> = None;
        let waypoints_snapshot = &*state.waypoints;
        ui.add_space(4.0);
        for scene in state.scenes.iter_mut() {
            let row = egui::Id::unique(("scene_row", scene.id));
            ui.scope_builder(egui::UiBuilder::new().scope_id(row), |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut scene.name)
                            .desired_width(82.0)
                            .hint_text("Scene"),
                    );

                    ui.label("P:");
                    egui::ComboBox::from_id_salt(("scene_p_wp", scene.id))
                        .width(92.0)
                        .selected_text(wp_label(waypoints_snapshot, scene.player_wp_id))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut scene.player_wp_id, None, "None");
                            for wp in waypoints_snapshot {
                                ui.selectable_value(
                                    &mut scene.player_wp_id,
                                    Some(wp.id),
                                    format!("#{} {}", wp.id, wp.name),
                                );
                            }
                        });

                    ui.label("A:");
                    egui::ComboBox::from_id_salt(("scene_a_wp", scene.id))
                        .width(92.0)
                        .selected_text(wp_label(waypoints_snapshot, scene.partner_wp_id))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut scene.partner_wp_id, None, "None");
                            for wp in waypoints_snapshot {
                                ui.selectable_value(
                                    &mut scene.partner_wp_id,
                                    Some(wp.id),
                                    format!("#{} {}", wp.id, wp.name),
                                );
                            }
                        });

                    let can_apply = interactive
                        && ((caps.teleport && scene.player_wp_id.is_some())
                            || (caps.teleport_partner && scene.partner_wp_id.is_some()));
                    if ui
                        .add_enabled(can_apply, egui::Button::new(hl(ui, "Apply")))
                        .clicked()
                    {
                        if caps.teleport
                            && let Some(wp) = scene
                                .player_wp_id
                                .and_then(|id| waypoints_snapshot.iter().find(|w| w.id == id))
                        {
                            state.actions.teleport_to = Some(wp.pos);
                            state.actions.set_player_yaw = wp.yaw;
                        }
                        if caps.teleport_partner
                            && let Some(wp) = scene
                                .partner_wp_id
                                .and_then(|id| waypoints_snapshot.iter().find(|w| w.id == id))
                        {
                            state.actions.teleport_partner_to = Some(wp.pos);
                            state.actions.set_partner_yaw = wp.yaw;
                        }
                    }
                    if ui.button("x").on_hover_text("Delete scene").clicked() {
                        delete_scene_id = Some(scene.id);
                    }
                })
            });
        }

        if let Some(id) = delete_scene_id {
            state.scenes.retain(|s| s.id != id);
        }
    });
}
