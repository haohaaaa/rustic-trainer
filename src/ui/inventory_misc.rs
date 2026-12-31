use egui::{
    Button, Color32, ComboBox, DragValue, Modal, RichText, ScrollArea, Slider, TextEdit, Ui,
};

use super::CategoryTab::{Inventory, Misc, Settings};
use super::theme::{Palette, TrainerSlider};
use crate::config::{
    CheatSettings, DisplaySettings, FontPreset, MAX_CURSOR_SCALE, MAX_ESP_DISTANCE, MAX_FONT_SIZE,
    MAX_IDLE_OPACITY, MIN_CURSOR_SCALE, MIN_ESP_DISTANCE, MIN_FONT_SIZE, MIN_IDLE_OPACITY, UiTheme,
};
use crate::game::ActionRequests;
use crate::input::HotkeySlot;
use crate::items::{ITEM_CATALOG, ItemCategory, matches_item_filter};
use crate::sound::{HotkeyCue, MenuSound, SoundAction};
use crate::{Phase, Snapshot};

use super::{UiState, draw_hotkey_warning, draw_inline_hotkey_control, hl, i18n};

pub(super) fn draw_settings_tab(ui: &mut Ui, state: &mut UiState<'_>) {
    Settings.card(ui, "HOTKEY", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label("Focus / toggle overlay:");
            draw_inline_hotkey_control(
                ui,
                HotkeySlot::OverlayToggle,
                &mut state.display.toggle_key,
                false,
                state.capturing_hotkey,
                state.bind_hotkey_slot,
                state.cancel_bind_clicked,
            );
        });
        draw_hotkey_warning(ui, state.hotkey_warning, &[HotkeySlot::OverlayToggle]);
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(
                &mut state.display.hotkey_notifications,
                "Hotkey notifications",
            )
            .on_hover_text("Show when a hotkey turns a feature on or off");
            ui.checkbox(&mut state.display.hotkey_sound, "Hotkey sound")
                .on_hover_text("Play the selected sound when a hotkey turns a feature on or off");
        });
        draw_hotkey_cue(
            ui,
            "On sound",
            &mut state.display.hotkey_sound_on,
            state.sound_player.menu_available,
            state.actions,
        );
        draw_hotkey_cue(
            ui,
            "Off sound",
            &mut state.display.hotkey_sound_off,
            state.sound_player.menu_available,
            state.actions,
        );
        ui.small("In-game sounds follow the game's audio mix.");
        if let Some(preview) = state.sound_player.hotkey_preview {
            match preview {
                Ok(label) => ui.small(format!("Requested {label}")),
                Err(reason) => ui.small(reason),
            };
        }
    });

    ui.add_space(6.0);
    Settings.card(ui, "DISPLAY", |ui| {
        let palette = Palette::for_ui(ui);
        ui.horizontal_wrapped(|ui| {
            use crate::config::CenterMarker;
            ui.label(i18n::t(ui, "Screen center marker"));
            for (style, label) in [
                (CenterMarker::Off, "Marker off"),
                (CenterMarker::Cross, "Thin cross"),
                (CenterMarker::Dot, "Center dot"),
                (CenterMarker::Ring, "Hollow circle"),
            ] {
                ui.selectable_value(&mut state.display.center_marker, style, i18n::t(ui, label));
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(i18n::t(ui, "Theme"));
            ui.selectable_value(
                &mut state.display.theme,
                UiTheme::Light,
                format!("{} {}", egui_phosphor::regular::SUN, i18n::t(ui, "Light")),
            );
            ui.selectable_value(
                &mut state.display.theme,
                UiTheme::Dark,
                format!("{} {}", egui_phosphor::regular::MOON, i18n::t(ui, "Dark")),
            );
            ui.separator();
            ui.label(format!(
                "{} {}",
                egui_phosphor::regular::TRANSLATE,
                i18n::t(ui, "Language")
            ));
            for opt in i18n::language_options() {
                if ui
                    .selectable_value(&mut state.display.language, opt.code.clone(), opt.name)
                    .clicked()
                {
                    i18n::set_lang(ui.ctx(), &state.display.language);
                }
            }
            ui.separator();
            let copied_id = ui.make_persistent_id("settings_translate_prompt_copied");
            let copied_at = ui.ctx().data(|d| d.get_temp::<f64>(copied_id));
            let now = ui.ctx().input(|i| i.time);
            let recently_copied = copied_at.is_some_and(|t| now - t < 2.0);
            let prompt_label = if recently_copied {
                i18n::t(ui, "Copied translation prompt")
            } else {
                i18n::t(ui, "Copy AI translation prompt")
            };
            if ui.button(prompt_label).clicked() {
                let prompt = i18n::export_template_and_prompt(&state.display.language);
                ui.ctx().copy_text(prompt);
                ui.ctx().data_mut(|d| d.insert_temp(copied_id, now));
                i18n::refresh_locales();
            }
            if ui.button(i18n::t(ui, "Rescan languages")).clicked() {
                i18n::refresh_locales();
            }
        });
        ui.horizontal_wrapped(|ui| {
            let scale_label = ui.label("Scale");
            if ui.button("-").clicked() {
                state.display.scale = ((state.display.scale - 0.1) * 100.0).round() / 100.0;
            }
            let mut pct = (state.display.scale * 100.0).round();
            if ui
                .add(
                    DragValue::new(&mut pct)
                        .range(75.0..=250.0)
                        .speed(1.0)
                        .suffix("%"),
                )
                .labelled_by(scale_label.id)
                .changed()
            {
                state.display.scale = pct / 100.0;
            }
            if ui.button("+").clicked() {
                state.display.scale = ((state.display.scale + 0.1) * 100.0).round() / 100.0;
            }

            ui.separator();
            let font_label = ui.label("Font");
            if ui.button(" - ").clicked() {
                state.display.font_size = (state.display.font_size - 1.0).round();
            }
            ui.add(
                DragValue::new(&mut state.display.font_size)
                    .range(MIN_FONT_SIZE..=MAX_FONT_SIZE)
                    .speed(0.25)
                    .fixed_decimals(0)
                    .suffix("pt"),
            )
            .labelled_by(font_label.id);
            if ui.button(" + ").clicked() {
                state.display.font_size = (state.display.font_size + 1.0).round();
            }
        });

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let opacity_label = ui.label("Idle opacity");
            let mut opacity_pct = (state.display.idle_opacity * 100.0).round();
            if ui
                .add(
                    DragValue::new(&mut opacity_pct)
                        .range((MIN_IDLE_OPACITY * 100.0)..=(MAX_IDLE_OPACITY * 100.0))
                        .speed(1.0)
                        .suffix("%"),
                )
                .labelled_by(opacity_label.id)
                .on_hover_text("Window opacity when the trainer window is not focused")
                .changed()
            {
                state.display.idle_opacity = opacity_pct / 100.0;
            }

            ui.separator();
            let cursor_label = ui.label("Cursor");
            if ui
                .button(" - ")
                .on_hover_text("Decrease virtual cursor size")
                .clicked()
            {
                state.display.cursor_scale =
                    ((state.display.cursor_scale - 0.1) * 100.0).round() / 100.0;
            }
            let mut cursor_pct = (state.display.cursor_scale * 100.0).round();
            if ui
                .add(
                    DragValue::new(&mut cursor_pct)
                        .range((MIN_CURSOR_SCALE * 100.0)..=(MAX_CURSOR_SCALE * 100.0))
                        .speed(1.0)
                        .suffix("%"),
                )
                .labelled_by(cursor_label.id)
                .on_hover_text("Virtual cursor size when the trainer draws its own pointer")
                .changed()
            {
                state.display.cursor_scale = cursor_pct / 100.0;
            }
            if ui
                .button(" + ")
                .on_hover_text("Increase virtual cursor size")
                .clicked()
            {
                state.display.cursor_scale =
                    ((state.display.cursor_scale + 0.1) * 100.0).round() / 100.0;
            }

            if *state.display != DisplaySettings::default() && ui.button("Reset UI").clicked() {
                *state.display = DisplaySettings::default();
            }
        });

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label("Font family:");
            for (preset, label) in FontPreset::ALL {
                if ui
                    .selectable_label(state.display.font_preset == preset, label)
                    .clicked()
                {
                    state.display.font_preset = preset;
                }
            }
        });
        if state.display.font_preset == FontPreset::Custom {
            ui.add_space(3.0);
            ui.horizontal_wrapped(|ui| {
                let edit = ui.add(
                    TextEdit::singleline(&mut state.display.custom_font_path)
                        .desired_width(260.0)
                        .hint_text(
                            r"Font file (e.g. JetBrainsMono-Regular.ttf or C:\...\font.ttf)",
                        ),
                );
                let enter_pressed =
                    edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button("Apply").clicked() || enter_pressed {
                    *state.apply_font_clicked = true;
                }
            });
        }
        let status_color = if state.font_status.is_error {
            palette.red
        } else {
            palette.muted
        };
        ui.label(
            RichText::new(&state.font_status.summary)
                .small()
                .color(status_color),
        );
    });

    ui.add_space(6.0);
    Settings.card(ui, "CONFIG", |ui| {
        draw_disable_all(ui, state.cheats);
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if ui.button("Save config").clicked() {
                *state.save_clicked = true;
            }
            if ui.button("Reload config").clicked() {
                *state.reload_clicked = true;
            }
            if ui
                .button("Reset config (all off)")
                .on_hover_text("Turn off all cheats, reset speeds to 1.0x and display settings, and save defaults to config.json")
                .clicked()
            {
                *state.reset_clicked = true;
            }
        });
        if let Some(msg) = state.feedback {
            ui.add_space(4.0);
            ui.label(
                RichText::new(msg)
                    .small()
                    .color(Color32::from_rgb(165, 220, 175)),
            );
        }
    });
}

fn draw_disable_all(ui: &mut Ui, cheats: &mut CheatSettings) {
    let id = ui.make_persistent_id("disable_all_confirmation");
    let enabled = cheats.any_enabled();
    let label = i18n::t(ui, "Disable all");
    let clicked = ui
        .add_enabled(enabled, Button::new(format!("{label}…")))
        .clicked();
    let pending = ui.data(|data| data.get_temp::<bool>(id).unwrap_or(false));
    if enabled && (clicked || pending) {
        let dialog = Modal::new(id).show(ui.ctx(), |ui| {
            ui.heading(&label);
            ui.label(i18n::t(
                ui,
                "Reset all gameplay settings to their defaults?",
            ));
            ui.horizontal_wrapped(|ui| {
                let cancel = ui.button(i18n::t(ui, "Cancel")).clicked();
                let confirm = ui.button(&label).clicked();
                (cancel, confirm)
            })
            .inner
        });
        let (cancel, confirm) = dialog.inner;
        if confirm {
            *cheats = CheatSettings::default();
        }
        let keep_open = !(cancel || confirm || dialog.should_close());
        ui.data_mut(|data| data.insert_temp(id, keep_open));
    } else if pending {
        ui.data_mut(|data| data.remove::<bool>(id));
    }
}

fn draw_hotkey_cue(
    ui: &mut Ui,
    label: &'static str,
    cue: &mut HotkeyCue,
    menu_available: bool,
    actions: &mut ActionRequests,
) {
    ui.horizontal_wrapped(|ui| {
        let field_label = ui.label(label);
        ComboBox::from_id_salt(("hotkey_cue", label))
            .selected_text(cue.label())
            .show_ui(ui, |ui| {
                ui.selectable_value(cue, HotkeyCue::Silent, HotkeyCue::Silent.label());
                for sound in MenuSound::ALL {
                    ui.selectable_value(cue, HotkeyCue::Game(sound), sound.label());
                }
            })
            .response
            .labelled_by(field_label.id);
        if ui
            .add_enabled(
                cue.available(menu_available),
                Button::new("Preview").small(),
            )
            .on_hover_text(label)
            .on_disabled_hover_text(if *cue == HotkeyCue::Silent {
                "No sound is selected."
            } else {
                "Game menu audio is unavailable."
            })
            .clicked()
        {
            actions.sound_action = Some(SoundAction::Hotkey {
                cue: *cue,
                preview: true,
            });
        }
    });
}

pub(super) fn draw_items_card(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    snapshot: Snapshot,
    interactive: bool,
) {
    let caps = snapshot.capabilities;
    Inventory.card(ui, "ITEMS, UPGRADES & ITEM ESP", |ui| {
        ui.add_enabled_ui(interactive && caps.items, |ui| {
            ui.checkbox(
                &mut state.cheats.infinite_items,
                hl(
                    ui,
                    "Infinite items (ammo, grenades, herbs & resources -> 999)",
                ),
            );
        });

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let upg_enabled = interactive && caps.weapon_upgrades && snapshot.phase == Phase::Ready;
            if ui
                .add_enabled(
                    upg_enabled,
                    egui::Button::new(hl(ui, "All Weapon Upgrades (Max)")),
                )
                .on_hover_text("Max out standard upgrade levels on all weapons in attaché case")
                .clicked()
            {
                state.actions.upgrade_all_weapons = true;
            }
            if ui
                .add_enabled(
                    upg_enabled,
                    egui::Button::new(hl(ui, "Unlock Exclusive Upgrades")),
                )
                .on_hover_text(
                    "Unlock exclusive limit-break upgrade on all weapons in attaché case",
                )
                .clicked()
            {
                state.actions.unlock_exclusive_upgrades = true;
            }
            if ui
                .add_enabled(
                    interactive && snapshot.phase == Phase::Ready,
                    egui::Button::new(hl(ui, "Refill All Stacks")),
                )
                .on_hover_text("Top up every stackable ammo, herb & grenade in attaché case to max")
                .clicked()
            {
                state.actions.refill_all_stacks = true;
            }
        });

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled(
                interactive,
                egui::Checkbox::new(
                    &mut state.cheats.free_shop,
                    hl(ui, "Free shop, upgrades & infinite stock"),
                ),
            )
            .on_hover_text(
                "Zeroes Merchant purchase & repair prices and skips PTAS, Spinel & stock deductions",
            );
            ui.add_enabled(
                interactive,
                egui::Checkbox::new(&mut state.cheats.free_crafting, hl(ui, "Free crafting")),
            )
            .on_hover_text("Allows crafting any ammo/grenade recipe even with zero materials");
        });

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let ready = interactive && snapshot.phase == Phase::Ready;
            if ui
                .add_enabled(ready, egui::Button::new(hl(ui, "Open Merchant Anywhere")))
                .on_hover_text("Opens the Merchant shop & storage UI immediately from anywhere")
                .clicked()
            {
                state.actions.open_merchant = true;
            }
            if ui
                .add_enabled(ready, egui::Button::new(hl(ui, "Max Attaché Case (XXL)")))
                .on_hover_text("Expands your attaché case to the maximum XXL grid size")
                .clicked()
            {
                state.actions.max_attache_case = true;
            }
            if ui
                .add_enabled(ready, egui::Button::new(hl(ui, "Unlock All 37 Charms")))
                .on_hover_text("Adds all 37 native attaché case charms into your charm inventory")
                .clicked()
            {
                state.actions.unlock_all_charms = true;
            }
        });

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let esp_enabled = interactive && caps.item_esp;
            ui.add_enabled(
                esp_enabled,
                egui::Checkbox::new(&mut state.cheats.item_esp, hl(ui, "3D Item ESP")),
            );
            ui.end_row();
            ui.label(hl(ui, "Max range"));
            ui.add_enabled(
                esp_enabled && state.cheats.item_esp,
                Slider::new(
                    &mut state.cheats.item_esp_max_distance,
                    MIN_ESP_DISTANCE..=MAX_ESP_DISTANCE,
                )
                .fixed_decimals(0)
                .suffix("m")
                .themed(),
            );
        });
    });
}

pub(super) fn draw_currency_card(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    snapshot: Snapshot,
    interactive: bool,
) {
    let caps = snapshot.capabilities;
    Inventory.card(ui, "CURRENCY", |ui| {
        let (set_p, add_p) = draw_currency_row(
            ui,
            "Pesetas (PTAS)",
            snapshot.ptas,
            interactive && caps.ptas,
            state.ptas_input,
            (10_000, "+10k"),
            (100_000, "+100k"),
        );
        if let Some(val) = set_p {
            state.actions.set_ptas = Some(val);
        }
        if add_p != 0 {
            state.actions.add_ptas = state.actions.add_ptas.saturating_add(add_p);
        }

        ui.add_space(4.0);
        let (set_s, add_s) = draw_currency_row(
            ui,
            "Spinels",
            snapshot.spinels,
            interactive && caps.spinels,
            state.spinels_input,
            (10, "+10"),
            (100, "+100"),
        );
        if let Some(val) = set_s {
            state.actions.set_spinels = Some(val);
        }
        if add_s != 0 {
            state.actions.add_spinels = state.actions.add_spinels.saturating_add(add_s);
        }
    });
}

pub(super) fn draw_currency_row(
    ui: &mut Ui,
    label: &str,
    live: Option<i32>,
    enabled: bool,
    input: &mut i32,
    quick_a: (i32, &str),
    quick_b: (i32, &str),
) -> (Option<i32>, i32) {
    let mut set_value = None;
    let mut add_value = 0;
    ui.add_enabled_ui(enabled && live.is_some(), |ui| {
        ui.horizontal_wrapped(|ui| {
            let value_str = live.map_or_else(|| "—".to_string(), |v| v.to_string());
            ui.label(format!("{label}: {value_str}"));
            ui.add(DragValue::new(input).range(0..=999_999_999).speed(100.0));
            if ui.button("Set").clicked() {
                set_value = Some(*input);
            }
            if ui.button(quick_a.1).clicked() {
                add_value += quick_a.0;
            }
            if ui.button(quick_b.1).clicked() {
                add_value += quick_b.0;
            }
        });
    });
    (set_value, add_value)
}

pub(super) fn draw_item_adder_card(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    snapshot: Snapshot,
    interactive: bool,
) {
    let enabled = interactive && snapshot.capabilities.item_adder && snapshot.phase == Phase::Ready;
    Inventory.card(ui, "ITEM ADDER (SPAWNER)", |ui| {
        ui.add_enabled_ui(enabled, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (cat, label) in ItemCategory::ALL {
                    if ui
                        .selectable_label(*state.item_category == cat, label)
                        .clicked()
                    {
                        *state.item_category = cat;
                    }
                }
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    TextEdit::singleline(state.item_search)
                        .desired_width(180.0)
                        .hint_text("Filter items or ID..."),
                );
                if !state.item_search.is_empty() && ui.button("Clear").clicked() {
                    state.item_search.clear();
                }
                ui.label("Qty:");
                ui.add(DragValue::new(state.item_qty_input).range(1..=999).speed(1));
            });
            ui.add_space(4.0);
            ScrollArea::vertical()
                .id_salt("item_adder_list")
                .max_height(180.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let mut count = 0usize;
                    for item in ITEM_CATALOG {
                        if !matches_item_filter(item, *state.item_category, state.item_search) {
                            continue;
                        }
                        count += 1;
                        ui.horizontal_wrapped(|ui| {
                            let qty = if item.category == ItemCategory::Weapons {
                                1
                            } else {
                                (*state.item_qty_input).max(1)
                            };
                            if ui.button(format!("+ Add (x{qty})")).clicked() {
                                state.actions.spawn_item = Some((item.id, qty));
                            }
                            if snapshot.capabilities.remove_item
                                && ui
                                    .button(
                                        RichText::new("- Del")
                                            .color(Color32::from_rgb(235, 145, 135)),
                                    )
                                    .on_hover_text("Remove/reduce this item from inventory")
                                    .clicked()
                            {
                                state.actions.remove_item = Some((item.id, qty));
                            }
                            if item.default_count > 1
                                && item.default_count != qty
                                && ui.button(format!("x{}", item.default_count)).clicked()
                            {
                                state.actions.spawn_item = Some((item.id, item.default_count));
                            }
                            ui.label(item.name);
                            ui.label(
                                RichText::new(format!("#{}", item.id))
                                    .small()
                                    .color(Color32::from_rgb(140, 150, 160)),
                            );
                        });
                    }
                    if count == 0 {
                        ui.label("No matching items.");
                    }
                });

            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.label("Custom ItemID:");
                ui.add(
                    DragValue::new(state.custom_item_id_input)
                        .range(0..=i32::MAX)
                        .speed(1),
                );
                if ui.button("Add custom ID").clicked() {
                    state.actions.spawn_item =
                        Some((*state.custom_item_id_input, (*state.item_qty_input).max(1)));
                }
                if snapshot.capabilities.remove_item
                    && ui.button(hl(ui, "Remove custom ID")).clicked()
                {
                    state.actions.remove_item =
                        Some((*state.custom_item_id_input, (*state.item_qty_input).max(1)));
                }
            });
        });
    });
}

pub(super) fn draw_misc_card(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    snapshot: Snapshot,
    interactive: bool,
) {
    Misc.card(ui, "EXTRA CONTENT SHOP (CP & BONUSES)", |ui| {
        ui.add_enabled_ui(
            interactive && snapshot.capabilities.extra_points && snapshot.extra_points.is_some(),
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    let value_str = snapshot
                        .extra_points
                        .map_or_else(|| "—".to_string(), |v| v.to_string());
                    ui.label(format!("Extra points (CP): {value_str}"));
                    if ui.button("+1,000").clicked() {
                        state.actions.add_extra_points += 1_000;
                    }
                    if ui.button("+10,000").clicked() {
                        state.actions.add_extra_points += 10_000;
                    }
                });
            },
        );
        ui.add_space(4.0);
        ui.add_enabled_ui(interactive && snapshot.capabilities.unlock_bonus, |ui| {
            if ui
                .button("Unlock all Extra Content Shop bonuses")
                .on_hover_text(
                    "Sets _IsUnlock = true on every entry in GameRecordManager.ExShopDataList",
                )
                .clicked()
            {
                state.actions.unlock_all_bonuses = true;
            }
        });
    });
}

pub(super) fn draw_minigame_helpers_card(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    snapshot: Snapshot,
    interactive: bool,
) {
    Misc.card(ui, "GAMEPLAY & MINIGAME HELPERS", |ui| {
        ui.horizontal_wrapped(|ui| {
            let ready = interactive && snapshot.phase == Phase::Ready;
            if ui
                .add_enabled(ready, egui::Button::new(hl(ui, "Loot Vacuum (60m)")))
                .on_hover_text("Pulls all nearby dropped items, pesetas & treasures to your feet")
                .clicked()
            {
                state.actions.vacuum_loot = true;
            }
            if ui
                .add_enabled(interactive, egui::Button::new(hl(ui, "Reload Checkpoint")))
                .on_hover_text("Immediately reloads the latest AutoSave checkpoint (slot 0)")
                .clicked()
            {
                state.actions.reload_checkpoint = true;
            }
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled(
                interactive,
                egui::Checkbox::new(
                    &mut state.cheats.vehicle_god_mode,
                    hl(ui, "Vehicle God mode (Boat / Minecart / Jet Ski)"),
                ),
            )
            .on_hover_text("Prevents all damage to the lake boat, minecart, and escape jet ski");
            ui.add_enabled(
                interactive,
                egui::Checkbox::new(
                    &mut state.cheats.cutscene_free_cam,
                    hl(ui, "Cutscene FreeCam unlock"),
                ),
            )
            .on_hover_text(
                "Keeps FreeCam active during cutscenes by overriding the scene's active PrimaryCamera",
            );
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled(
                interactive,
                egui::Checkbox::new(
                    &mut state.cheats.shooting_range_freeze_timer,
                    hl(ui, "Shooting Range: Freeze timer"),
                ),
            )
            .on_hover_text("Locks Shooting Gallery timer and bonus-wave timer at 99s");
            if ui
                .add_enabled(
                    interactive,
                    egui::Button::new(hl(ui, "Shooting Range: Max Score (99,999)")),
                )
                .on_hover_text("Sets active Shooting Gallery score to 99,999 for instant S-Rank")
                .clicked()
            {
                state.actions.shooting_range_max_score = true;
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::accesskit::{Action, ActionRequest, NodeId, Role, TreeId, TreeUpdate};

    fn button(tree: &TreeUpdate, label: &str) -> NodeId {
        tree.nodes
            .iter()
            .find(|(_, node)| node.role() == Role::Button && node.label() == Some(label))
            .unwrap_or_else(|| panic!("Missing button {label}"))
            .0
    }

    #[test]
    fn disable_all_applies_only_after_confirmation() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let frame = |cheats: &mut CheatSettings, click: Option<NodeId>| {
            let events = click
                .map(|target_node| {
                    egui::Event::AccessKitActionRequest(ActionRequest {
                        action: Action::Click,
                        target_node,
                        target_tree: TreeId::ROOT,
                        data: None,
                    })
                })
                .into_iter()
                .collect();
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| draw_disable_all(ui, cheats));
            output.textures_delta.clear();
            output.platform_output.accesskit_update.unwrap()
        };

        let mut cheats = CheatSettings {
            keep_health_full: true,
            ..Default::default()
        };
        let trigger = button(&frame(&mut cheats, None), "Disable all…");
        frame(&mut cheats, Some(trigger));
        let dialog = frame(&mut cheats, None);
        assert!(cheats.keep_health_full);
        frame(&mut cheats, Some(button(&dialog, "Cancel")));
        frame(&mut cheats, None);
        assert!(cheats.keep_health_full);

        frame(&mut cheats, Some(trigger));
        let dialog = frame(&mut cheats, None);
        frame(&mut cheats, Some(button(&dialog, "Disable all")));
        assert_eq!(cheats, CheatSettings::default());
    }
}
