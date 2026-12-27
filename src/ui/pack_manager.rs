use std::{borrow::Cow, collections::BTreeMap};

use egui::{
    Align, Button, CollapsingHeader, ComboBox, CornerRadius, Frame, Id, Label, Layout, Margin,
    Modal, PopupCloseBehavior, RichText, ScrollArea, Stroke, TextEdit, Ui, Vec2,
};

use super::CategoryTab::Packs;
use crate::pack::composition::{CUSTOM_OUTFIT_ID, PartRef};
use crate::pack::runtime::{
    ComponentPatch, PackAction, PackUse, PackValidation, PackView, PresentationItem, SavedOutfit,
};
use crate::pack::user_presets::PresetEdit;
use crate::pack::{
    GroupMode, GroupSpec, OptionSpec, OutfitSpec, OutfitTarget, PackKind, PackManifest,
    PackSelection,
};

use super::{
    UiState, i18n, masonry, pack_path_picker::PackPathKind, pack_previews::PackPreviews,
    theme::Palette,
};

const PACK_PREVIEW: Vec2 = Vec2::new(200.0, 176.0);
const OPTION_PREVIEW: Vec2 = Vec2::new(106.0, 96.0);
const OPTION_CARD_WIDTH: f32 = 138.0;
const REUSABLE_PART_CARD_WIDTH: f32 = 176.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum PackPage {
    Outfits,
    Resources,
}

pub(super) fn draw_tab(ui: &mut Ui, state: &mut UiState<'_>, interactive: bool) {
    let view = state.pack_view;
    if let Some(notice) = &view.unsafe_notice {
        let dialog = Modal::new(ui.scope_id().with("unsafe_outfit")).show(ui.ctx(), |ui| {
            ui.heading("Force this outfit?");
            ui.label(notice);
            ui.horizontal(|ui| {
                let cancel = ui.button("Cancel").clicked();
                if ui.button("Force this time").clicked() {
                    Some(true)
                } else {
                    cancel.then_some(false)
                }
            })
            .inner
        });
        if let Some(confirm) = dialog
            .inner
            .or_else(|| dialog.should_close().then_some(false))
        {
            state.actions.pack_action = Some(PackAction::ConfirmUnsafe(confirm));
        }
    }
    let has_combinations = !view.custom_outfits.is_empty()
        || view
            .packs
            .iter()
            .any(|pack| pack.components().next().is_some());
    let has_outfits = |target| {
        view.active_outfits.contains_key(&target)
            || view
                .active_patches
                .iter()
                .any(|pick| pick.target == Some(target))
            || view.restore_pending.contains(&target)
            || view
                .packs
                .iter()
                .any(|pack| pack.supports_outfit_target(target))
    };
    let player = has_outfits(OutfitTarget::Player);
    let partner = has_outfits(OutfitTarget::Partner);
    let pages = [
        (
            PackPage::Outfits,
            "Outfits",
            player || partner || has_combinations,
        ),
        (
            PackPage::Resources,
            "Resource mods",
            !view.active_overlays.is_empty()
                || view.packs.iter().any(|pack| pack.kind == PackKind::Overlay),
        ),
    ];
    let page_id = ui.scope_id().with("pack_page");
    let mut page: Option<PackPage> =
        pages
            .iter()
            .find(|(_, _, enabled)| *enabled)
            .map(|(first, _, _)| {
                ui.data(|data| data.get_temp(page_id))
                    .filter(|current| {
                        pages
                            .iter()
                            .any(|(page, _, enabled)| current == page && *enabled)
                    })
                    .unwrap_or(*first)
            });

    let wearer_id = ui.scope_id().with("pack_wearer");
    let sticky_id = ui.scope_id().with("packs_sticky_restore");
    let sticky_visible = ui
        .data(|data| data.get_temp::<bool>(sticky_id))
        .unwrap_or(false);
    let sticky_target = selected_wearer(
        ui,
        wearer_id,
        view,
        player || has_combinations,
        partner || has_combinations,
    );
    let (active, pending, patched) = outfit_status(view, sticky_target);
    let mut scroll_to_top = false;
    if sticky_visible
        && page == Some(PackPage::Outfits)
        && (active.is_some() || pending || patched > 0)
    {
        draw_sticky_restore_bar(
            ui,
            state,
            view,
            interactive,
            sticky_target,
            active,
            pending,
            patched,
            &mut scroll_to_top,
        );
    }

    let mut scroll = ScrollArea::both().auto_shrink([false, false]);
    if scroll_to_top {
        scroll = scroll.vertical_scroll_offset(0.0);
    }
    let scroll_output = scroll.show(ui, |ui| {
        let content_top = ui.cursor().top();
        draw_library_header(ui, state, view);
        CollapsingHeader::new("Import outfit…").show(ui, |ui| {
            let id = ui.scope_id().with("import_outfit_path");
            let mut path = ui
                .data(|data| data.get_temp::<String>(id))
                .unwrap_or_default();
            ui.horizontal(|ui| {
                ui.add(TextEdit::singleline(&mut path).hint_text("Outfit JSON file path"));
                if ui
                    .add_enabled(
                        interactive && !view.busy && !path.trim().is_empty(),
                        Button::new("Import"),
                    )
                    .clicked()
                {
                    state.actions.pack_action = Some(PackAction::ImportOutfit(
                        path.trim().trim_matches('"').into(),
                    ));
                }
            });
            ui.data_mut(|data| data.insert_temp(id, path));
        });

        let active_page = page.as_mut()?;
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            for (item, label, available) in pages {
                ui.add_enabled_ui(available, |ui| {
                    ui.selectable_value(active_page, item, i18n::t(ui, label))
                });
            }
        });
        ui.data_mut(|data| data.insert_temp(page_id, *active_page));
        ui.add_space(5.0);

        if *active_page == PackPage::Resources {
            let needle =
                draw_pack_search(ui, "resource_search", &i18n::t(ui, "Search resource mods"));
            draw_overlay_packs(ui, state, view, interactive, &needle);
            return None;
        }
        let target = draw_wearer(
            ui,
            wearer_id,
            state,
            view,
            interactive,
            player || has_combinations,
            partner || has_combinations,
        );
        let wearer_bottom = ui.cursor().top() - content_top;
        draw_current_outfit(ui, state, view, interactive, target, has_combinations);
        let needle = draw_pack_search(ui, "outfit_search", &i18n::t(ui, "Search outfit packs"));
        draw_outfit_packs(ui, state, view, interactive, target, &needle);
        Some(wearer_bottom)
    });
    let scrolled_past = scroll_output
        .inner
        .is_some_and(|wearer_bottom| scroll_output.state.clamped_offset().y > wearer_bottom);
    ui.data_mut(|data| data.insert_temp(sticky_id, scrolled_past));
}

fn ai_pack_prompt(lang: &str, library_dir: &str) -> String {
    let authoring = crate::config::resolve_data_dir()
        .map(|dir| dir.join("pack-authoring"))
        .unwrap_or_else(|| {
            std::path::PathBuf::from("reframework/data/rustic-trainer/pack-authoring")
        });
    let mut prompt = i18n::ai_pack_prompt(lang, &authoring.display().to_string(), library_dir);
    if !authoring.join("re4r-pack.exe").is_file() {
        prompt.push_str(
            "\n\nNote: re4r-pack.exe is omitted in the Nexus Mods package; validate generated manifests against the bundled schemas under docs/ (pack-protocol-v3.schema.json and character-outfit-v5.schema.json), or download the full archive from https://github.com/haohaaaa/rustic-trainer/releases/latest for re4r-pack.exe.",
        );
    }
    prompt
}

fn draw_library_header(ui: &mut Ui, state: &mut UiState<'_>, view: &PackView) {
    let empty = view.packs.is_empty();
    let issues = view.scan_errors.len() + view.unavailable_packs.len();
    let folder = std::path::Path::new(&view.library_dir)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(&view.library_dir);
    Packs.card(ui, "PACK LIBRARY", |ui| {
        ui.horizontal_wrapped(|ui| {
            if !view.library_dir.is_empty() {
                let count = view
                    .packs
                    .iter()
                    .filter(|pack| pack.source_id.is_none())
                    .count();
                ui.strong(i18n::packs_count(&i18n::lang_code(ui), folder, count))
                    .on_hover_text(&view.library_dir);
            }
            let copied_id = ui.scope_id().with("ai_prompt_copied_until");
            let now = ui.input(|i| i.time);
            let copied = ui
                .data(|d| d.get_temp::<f64>(copied_id))
                .is_some_and(|until| now < until);
            let label = if copied {
                i18n::t(ui, "Copied AI prompt")
            } else {
                i18n::t(ui, "Copy AI pack prompt")
            };
            if ui
                .add(Button::new((egui_phosphor::regular::COPY, label)))
                .on_hover_text(
                    "Copy a ready-to-paste prompt pointing AI agents to the bundled pack-authoring docs, schemas, examples, and CLI.",
                )
                .clicked()
            {
                ui.ctx()
                    .copy_text(ai_pack_prompt(&i18n::lang_code(ui), &view.library_dir));
                ui.data_mut(|d| d.insert_temp(copied_id, now + 2.0));
            }
        });
        CollapsingHeader::new(i18n::t(ui, "Library settings"))
            .default_open(empty)
            .show(ui, |ui| {
                ui.add_enabled_ui(!view.busy, |ui| draw_library_bar(ui, state, view));
                draw_pack_validation(ui, state, view);
                if view.vfs_mapped_files > 0 {
                    ui.small(i18n::resource_files_mounted(
                        &i18n::lang_code(ui),
                        view.vfs_mapped_files,
                    ));
                }
                for error in view.scan_errors.iter() {
                    ui.small(error);
                }
                for error in view.unavailable_packs.values() {
                    ui.small(error);
                }
            });
        if empty {
            ui.label(i18n::t(
                ui,
                "Choose the library with your pack folders and ZIP files, then click Apply & Scan.",
            ));
        }
        if let Some(status) = &view.status {
            if status.starts_with("Activation failed") || status.contains("cleanup failed") {
                ui.colored_label(ui.visuals().error_fg_color, status);
            } else if view.busy {
                ui.small("Changing outfit…").on_hover_text(status);
            } else if !status.starts_with("Found ") && !status.ends_with("outfit active.") {
                ui.small(status);
            }
        }
        if let Some(notice) = &view.preset_notice {
            ui.small(notice);
        }
        if issues > 0 {
            ui.weak(format!("{issues} library issues · See Library settings"));
        }
    });
}

fn draw_pack_validation(ui: &mut Ui, state: &mut UiState<'_>, view: &PackView) {
    let picker = &mut state.pack_path_picker;
    let checking = matches!(view.validation, Some(PackValidation::Checking));
    ui.add_enabled_ui(!checking && !view.busy && !picker.is_open(), |ui| {
        ui.horizontal_wrapped(|ui| {
            let label = ui.label("Pack path");
            let response = ui.add(
                TextEdit::singleline(&mut picker.path)
                    .id_salt("pack_validation_path")
                    .hint_text("Pack folder or ZIP"),
            );
            let response = response.labelled_by(label.id);
            if response.changed() {
                picker.error = None;
            }
            ui.menu_button("Browse…", |ui| {
                if ui.button("Choose ZIP…").clicked() {
                    picker.open(state.window, PackPathKind::Zip);
                    ui.close();
                }
                if ui.button("Choose folder…").clicked() {
                    picker.open(state.window, PackPathKind::Folder);
                    ui.close();
                }
            });
            let value = picker.path.trim();
            let value = value
                .strip_prefix('"')
                .and_then(|path| path.strip_suffix('"'))
                .unwrap_or(value);
            let enter =
                response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            if ui
                .add_enabled(!value.is_empty(), Button::new("Validate pack"))
                .clicked()
                || enter && !value.is_empty()
            {
                state.actions.pack_action = Some(PackAction::ValidateSource(value.into()));
            }
        });
    });
    if let Some(error) = &picker.error {
        ui.colored_label(
            ui.visuals().error_fg_color,
            format!("Could not choose pack path · {error}"),
        );
    }
    match &view.validation {
        Some(PackValidation::Checking) => {
            ui.small("Validating pack…");
        }
        Some(PackValidation::Finished(Ok(pack))) => {
            ui.label(format!("Pack validation passed · {pack}"));
        }
        Some(PackValidation::Finished(Err(error))) => {
            ui.colored_label(
                ui.visuals().error_fg_color,
                format!("Pack validation failed · {error}"),
            );
        }
        None => (),
    }
}

fn draw_pack_search(ui: &mut Ui, key: &'static str, label: &str) -> String {
    let id = ui.scope_id().with(key);
    let mut text: String = ui.data(|data| data.get_temp(id)).unwrap_or_default();
    ui.horizontal_wrapped(|ui| {
        let label_response = ui.label(label);
        ui.add(TextEdit::singleline(&mut text).desired_width(195.0).id(id))
            .labelled_by(label_response.id);
        if !text.is_empty() && ui.button("Clear search").clicked() {
            text.clear();
        }
    });
    let needle = text.trim().to_lowercase();
    ui.data_mut(|data| data.insert_temp(id, text));
    needle
}

fn selected_wearer(ui: &Ui, id: Id, view: &PackView, player: bool, partner: bool) -> OutfitTarget {
    match (player, partner) {
        (true, false) => OutfitTarget::Player,
        (false, true) => OutfitTarget::Partner,
        _ => ui
            .data(|data| data.get_temp(id))
            .unwrap_or(if view.partner_available {
                OutfitTarget::Partner
            } else {
                OutfitTarget::Player
            }),
    }
}

fn outfit_status(view: &PackView, target: OutfitTarget) -> (Option<&String>, bool, usize) {
    let active = view.active_outfits.get(&target);
    let pending = view.restore_pending.contains(&target);
    let patched = view
        .active_patches
        .iter()
        .filter(|pick| pick.target == Some(target))
        .count();
    (active, pending, patched)
}

fn draw_outfit_status(
    ui: &mut Ui,
    view: &PackView,
    target: OutfitTarget,
    active: Option<&String>,
    pending: bool,
    patched: usize,
) {
    if let Some(id) = active {
        let name = view
            .packs
            .iter()
            .find(|pack| &pack.id == id)
            .map_or_else(|| outfit_name(id), |pack| pack.name.as_str());
        ui.strong(i18n::wearing_outfit(&i18n::lang_code(ui), name));
    } else if pending {
        ui.strong(i18n::t(ui, "Restore required"));
    } else if target == OutfitTarget::Partner && !view.partner_available {
        ui.weak(i18n::t(
            ui,
            "Bring a partner into the scene to equip an outfit.",
        ));
    } else if patched == 0 {
        ui.weak(i18n::t(ui, "No pack outfit equipped"));
    }
    if patched > 0 {
        ui.strong(i18n::part_replacements_active(
            &i18n::lang_code(ui),
            patched,
        ));
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "Sticky bar mirrors the wearer status and restore actions"
)]
fn draw_sticky_restore_bar(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    view: &PackView,
    interactive: bool,
    target: OutfitTarget,
    active: Option<&String>,
    pending: bool,
    patched: usize,
    scroll_to_top: &mut bool,
) {
    let palette = Palette::for_ui(ui);
    Frame::new()
        .fill(palette.card_header)
        .stroke(Stroke::new(1.0, palette.border))
        .inner_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                let wearer_label = match target {
                    OutfitTarget::Player => i18n::t(ui, "Player"),
                    OutfitTarget::Partner => i18n::t(ui, "Partner"),
                };
                ui.weak(wearer_label);
                draw_outfit_status(ui, view, target, active, pending, patched);
                if ui
                    .add_enabled(
                        interactive && !view.busy,
                        Button::new(i18n::t(ui, "Restore original")),
                    )
                    .clicked()
                {
                    state.actions.pack_action = Some(PackAction::UnequipOutfit(target));
                }
                if ui.button(i18n::t(ui, "Back to top")).clicked() {
                    *scroll_to_top = true;
                }
            });
        });
    ui.add_space(4.0);
}

fn draw_wearer(
    ui: &mut Ui,
    id: Id,
    state: &mut UiState<'_>,
    view: &PackView,
    interactive: bool,
    player: bool,
    partner: bool,
) -> OutfitTarget {
    let mut target = selected_wearer(ui, id, view, player, partner);
    Packs.card(ui, "CHARACTER", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(i18n::t(ui, "Equip on"));
            for (item, label, available) in [
                (OutfitTarget::Player, i18n::t(ui, "Player"), player),
                (OutfitTarget::Partner, i18n::t(ui, "Partner"), partner),
            ] {
                ui.add_enabled_ui(available, |ui| {
                    ui.selectable_value(&mut target, item, label)
                });
            }
        });
        ui.horizontal_wrapped(|ui| {
            let (active, pending, patched) = outfit_status(view, target);
            draw_outfit_status(ui, view, target, active, pending, patched);
            if (active.is_some() || pending || patched > 0)
                && ui
                    .add_enabled(
                        interactive && !view.busy,
                        Button::new(i18n::t(ui, "Restore original")),
                    )
                    .clicked()
            {
                state.actions.pack_action = Some(PackAction::UnequipOutfit(target));
            }
        });
    });
    ui.data_mut(|data| data.insert_temp(id, target));
    ui.add_space(5.0);
    target
}

fn matches_filter(pack: &PackManifest, needle: &str) -> bool {
    needle.is_empty()
        || super::matches_query(needle, &pack.id)
        || super::matches_query(needle, &pack.name)
        || pack
            .author
            .as_ref()
            .is_some_and(|author| super::matches_query(needle, author))
}

fn outfit_name(id: &str) -> &str {
    if id == CUSTOM_OUTFIT_ID {
        "Custom outfit"
    } else {
        id
    }
}

struct PartChoice<'a> {
    reference: PartRef,
    name: &'a str,
    pack: &'a PackManifest,
}

fn available_parts(view: &PackView) -> Vec<PartChoice<'_>> {
    let mut available: Vec<_> = view
        .packs
        .iter()
        .flat_map(|pack| {
            pack.components().map(move |(id, part)| PartChoice {
                reference: PartRef {
                    pack: pack.id.clone(),
                    part: id.to_owned(),
                },
                name: part.label.as_deref().unwrap_or(id),
                pack,
            })
        })
        .collect();
    available.sort_unstable_by_key(|choice| (&choice.pack.name, choice.name));
    available
}

fn draw_current_outfit(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    view: &PackView,
    interactive: bool,
    target: OutfitTarget,
    show_editor: bool,
) {
    let editor_id = ui.scope_id().with(("current_outfit", target.name()));
    let ready =
        interactive && !view.busy && (target == OutfitTarget::Player || view.partner_available);
    let worn = view.current_parts.get(&target);
    let available = available_parts(view);
    Packs.card(ui, "CURRENT OUTFIT", |ui| {
        ui.push_id(editor_id, |ui| {
            if let Some(parts) = worn {
                for (index, part) in parts.iter().enumerate() {
                    ui.push_id(index, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            let source = view
                                .packs
                                .iter()
                                .find(|pack| pack.id == part.source.pack)
                                .map_or(part.source.pack.as_str(), |pack| pack.name.as_str());
                            ui.label(part.model.label.as_deref().unwrap_or(&part.source.part));
                            ui.weak(source);
                            if !part.model.pfb.is_empty() {
                                let key = part.slot_key;
                                let replacement_id = ui.scope_id().with("replace_current");
                                if let Some(replacement) = ui
                                    .scope(|ui| {
                                        if !ready {
                                            ui.disable();
                                        }
                                        pick_part_for_slot(
                                            ui,
                                            replacement_id,
                                            "Replace part",
                                            &available,
                                            std::slice::from_ref(&part.source),
                                            view,
                                            Some((key, target)),
                                        )
                                    })
                                    .inner
                                {
                                    state.actions.pack_action = Some(PackAction::ApplyPart {
                                        target,
                                        replacement: ComponentPatch {
                                            part: replacement,
                                            match_pfb: Some(part.model.pfb.clone()),
                                            slot_key: Some(key),
                                        },
                                    });
                                }
                            }
                            if let Some(pick) = &part.replacement
                                && ui
                                    .add_enabled(ready, Button::new("Undo replacement"))
                                    .clicked()
                            {
                                state.actions.pack_action = Some(PackAction::UndoPatch {
                                    pack_id: pick.id.clone(),
                                    target,
                                });
                            }
                        });
                    });
                }
            }
            if worn.is_none_or(Vec::is_empty) {
                ui.weak("Game outfit");
            }
            ui.horizontal_wrapped(|ui| {
                if let Some(action) = saved_outfit_menu(ui, view, interactive, target, ready) {
                    state.actions.pack_action = Some(action);
                }
                if worn.is_some() {
                    let id = editor_id.with("save_name");
                    let mut name: String = ui.data(|data| data.get_temp(id)).unwrap_or_default();
                    let label = ui.label("Outfit name");
                    ui.add(TextEdit::singleline(&mut name).desired_width(155.0))
                        .labelled_by(label.id);
                    let trimmed = name.trim();
                    let replace = view.custom_outfits.contains_key(trimmed);
                    if ui
                        .add_enabled(
                            ready && !trimmed.is_empty(),
                            Button::new(if replace {
                                "Update saved outfit"
                            } else {
                                "Save current outfit"
                            }),
                        )
                        .clicked()
                    {
                        state.actions.pack_action = Some(PackAction::SaveCurrentOutfit {
                            target,
                            name: trimmed.to_owned(),
                            replace,
                        });
                    }
                    ui.data_mut(|data| data.insert_temp(id, name));
                }
            });
            if show_editor {
                CollapsingHeader::new("Edit outfit parts").show(ui, |ui| {
                    draw_combinations(ui, state, view, interactive, target, &available);
                });
            }
        });
    });
}

fn saved_outfit_menu(
    ui: &mut Ui,
    view: &PackView,
    interactive: bool,
    target: OutfitTarget,
    can_equip: bool,
) -> Option<PackAction> {
    let id = ui.scope_id().with("saved_outfit_delete");
    let export_id = ui.scope_id().with("saved_outfit_export");
    let mut export = ui.data(|data| data.get_temp::<(String, String)>(export_id));
    let mut pending = ui
        .data(|data| data.get_temp::<String>(id))
        .filter(|name| view.custom_outfits.contains_key(name));
    let can_manage = interactive && !view.busy;
    let mut action = None;
    if !view.custom_outfits.is_empty() {
        ComboBox::from_id_salt("saved_outfits")
            .selected_text("Saved outfits")
            .show_ui(ui, |ui| {
                for name in view.custom_outfits.keys() {
                    ui.push_id(name, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(name);
                            if ui.add_enabled(can_equip, Button::new("Equip")).clicked() {
                                action = Some(PackAction::EquipSavedOutfit {
                                    target,
                                    name: name.clone(),
                                });
                                ui.close();
                            }
                            if ui.add_enabled(can_manage, Button::new("Delete…")).clicked() {
                                pending = Some(name.clone());
                                ui.close();
                            }
                            if ui.add_enabled(can_manage, Button::new("Export…")).clicked() {
                                export = Some((name.clone(), String::new()));
                                ui.close();
                            }
                        });
                    });
                }
            });
    }
    if let Some(name) = &pending {
        let modal = Modal::new(id).show(ui.ctx(), |ui| {
            ui.heading("Delete saved outfit?");
            ui.label(name);
            ui.horizontal(|ui| {
                let cancel = ui.button("Cancel").clicked();
                let delete = ui.add_enabled(can_manage, Button::new("Delete")).clicked();
                if delete {
                    action = Some(PackAction::DeleteSavedOutfit(name.clone()));
                }
                cancel || delete
            })
            .inner
        });
        if modal.inner || modal.should_close() {
            pending = None;
        }
    }
    if let Some((name, path)) = &mut export {
        let modal = Modal::new(export_id).show(ui.ctx(), |ui| {
            ui.heading(format!("Export {name}"));
            ui.add(TextEdit::singleline(path).hint_text("Destination JSON file path"));
            ui.horizontal(|ui| {
                let cancel = ui.button("Cancel").clicked();
                let save = ui
                    .add_enabled(can_manage && !path.trim().is_empty(), Button::new("Export"))
                    .clicked();
                if save {
                    action = Some(PackAction::ExportSavedOutfit {
                        name: name.clone(),
                        path: path.trim().trim_matches('"').into(),
                    });
                }
                cancel || save
            })
            .inner
        });
        if modal.inner || modal.should_close() {
            export = None;
        }
    }
    ui.data_mut(|data| {
        if let Some(name) = pending {
            data.insert_temp(id, name);
        } else {
            data.remove::<String>(id);
        }
        if let Some(export) = export {
            data.insert_temp(export_id, export);
        } else {
            data.remove::<(String, String)>(export_id);
        }
    });
    action
}

#[derive(Clone, Default)]
struct CombinationDraft {
    name: String,
    parts: Vec<PartRef>,
}

fn draw_combinations(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    view: &PackView,
    interactive: bool,
    target: OutfitTarget,
    available: &[PartChoice<'_>],
) {
    let draft_id = ui.scope_id().with(("outfit_combination", target.name()));
    let mut draft: CombinationDraft = ui.data(|data| data.get_temp(draft_id)).unwrap_or_default();
    let can_equip = target == OutfitTarget::Player || view.partner_available;
    let starting_outfits: Vec<_> = view
        .packs
        .iter()
        .filter_map(|pack| {
            if !pack.supports_outfit_target(target) || view.unavailable_packs.contains_key(&pack.id)
            {
                return None;
            }
            let pick = PackUse {
                id: pack.id.clone(),
                target: Some(target),
            };
            let defaults = PackSelection::from_defaults(pack);
            let selection = view.selections.get(&pick).unwrap_or(&defaults);
            let parts = pack.outfit_part_refs(selection)?;
            (!parts.is_empty()).then_some((&pack.name, parts))
        })
        .collect();

    ui.add_space(6.0);
    Packs.card(ui, "OUTFIT BUILDER", |ui| {
        ui.add_enabled_ui(interactive && !view.busy, |ui| {
            ui.horizontal_wrapped(|ui| {
                if let Some(parts) = view
                    .current_parts
                    .get(&target)
                    .filter(|parts| !parts.is_empty())
                    && ui.button("Copy current parts").clicked()
                {
                    draft.parts = parts.iter().map(|part| part.source.clone()).collect();
                    draft.name.clear();
                }
                if !starting_outfits.is_empty() {
                    ComboBox::from_id_salt(draft_id.with("start_from"))
                        .selected_text("Start from an outfit")
                        .show_ui(ui, |ui| {
                            if !draft.parts.is_empty() {
                                ui.weak("Choosing an outfit replaces the draft below.");
                            }
                            for (name, parts) in &starting_outfits {
                                if ui.button(*name).clicked() {
                                    draft.parts.clone_from(parts);
                                    draft.name.clear();
                                    ui.close();
                                }
                            }
                        })
                        .response
                        .on_hover_text("Copy the outfit's reusable parts into the builder");
                }
                if view
                    .custom_outfits
                    .values()
                    .any(|outfit| matches!(outfit, SavedOutfit::Parts(_)))
                {
                    ComboBox::from_id_salt(draft_id.with("saved"))
                        .selected_text("Open saved outfit")
                        .show_ui(ui, |ui| {
                            if !draft.parts.is_empty() {
                                ui.weak("Opening a saved outfit replaces the draft below.");
                            }
                            for (name, outfit) in view.custom_outfits.iter() {
                                if let SavedOutfit::Parts(parts) = outfit
                                    && ui.button(name).clicked()
                                {
                                    draft.name.clone_from(name);
                                    draft.parts.clone_from(parts);
                                    ui.close();
                                }
                            }
                        });
                }
            });
            ui.add_space(4.0);

            if draft.parts.is_empty() && available.is_empty() {
                ui.weak("This library has no reusable outfit parts.");
            } else if draft.parts.is_empty() {
                ui.weak("Choose a starting outfit or add parts to build your own.");
            } else {
                ui.strong(format!("Your outfit · {} parts", draft.parts.len()));
            }
            let len = draft.parts.len();
            let mut swap = None;
            let mut remove = None;
            let mut replacement = None;
            let mut unavailable_part = false;
            for (index, part) in draft.parts.iter().enumerate() {
                ui.push_id(index, |ui| {
                    let choice = available.iter().find(|choice| &choice.reference == part);
                    if let Some(choice) = choice {
                        ui.label(choice.name).on_hover_text(&choice.pack.name);
                        if let Some(error) = view.unavailable_packs.get(&part.pack) {
                            unavailable_part = true;
                            ui.colored_label(ui.visuals().error_fg_color, error);
                        }
                    } else {
                        unavailable_part = true;
                        ui.colored_label(
                            ui.visuals().error_fg_color,
                            format!("Missing part · {} / {}", part.pack, part.part),
                        );
                    }
                    ui.horizontal_wrapped(|ui| {
                        if let Some(part) = pick_part(
                            ui,
                            draft_id.with(("replace", index)),
                            "Replace part",
                            available,
                            &draft.parts,
                            view,
                        ) {
                            replacement = Some((index, part));
                        }
                        if ui
                            .add_enabled(index > 0, Button::new("↑"))
                            .on_hover_text("Move part up")
                            .clicked()
                        {
                            swap = Some((index, index - 1));
                        }
                        if ui
                            .add_enabled(index + 1 < len, Button::new("↓"))
                            .on_hover_text("Move part down")
                            .clicked()
                        {
                            swap = Some((index, index + 1));
                        }
                        if ui.small_button("Remove").clicked() {
                            remove = Some(index);
                        }
                    });
                    ui.add_space(3.0);
                });
            }
            if let Some((index, part)) = replacement {
                draft.parts[index] = part;
            }
            if let Some((a, b)) = swap {
                draft.parts.swap(a, b);
            }
            if let Some(index) = remove {
                draft.parts.remove(index);
            }
            if let Some(part) = pick_part(
                ui,
                draft_id.with("add"),
                "Add part",
                available,
                &draft.parts,
                view,
            ) {
                draft.parts.push(part);
            }

            ui.separator();
            ui.horizontal_wrapped(|ui| {
                let ready = !draft.parts.is_empty() && !unavailable_part;
                if ui
                    .add_enabled(ready && can_equip, Button::new("Equip this outfit"))
                    .clicked()
                {
                    state.actions.pack_action = Some(PackAction::EquipCustom {
                        target,
                        parts: draft.parts.clone(),
                    });
                }
                let label = ui.label("Outfit name");
                ui.add(TextEdit::singleline(&mut draft.name).desired_width(155.0))
                    .labelled_by(label.id);
                let name = draft.name.trim();
                let replace = view.custom_outfits.contains_key(name);
                if ui
                    .add_enabled(
                        ready && !name.is_empty(),
                        Button::new(if replace {
                            "Update saved outfit"
                        } else {
                            "Save outfit"
                        }),
                    )
                    .clicked()
                {
                    state.actions.pack_action = Some(PackAction::SaveCustom {
                        name: name.to_owned(),
                        parts: draft.parts.clone(),
                        replace,
                    });
                }
            });
        });
    });
    ui.data_mut(|data| data.insert_temp(draft_id, draft));
}

fn pick_part(
    ui: &mut Ui,
    id: Id,
    label: &str,
    available: &[PartChoice<'_>],
    selected: &[PartRef],
    view: &PackView,
) -> Option<PartRef> {
    pick_part_for_slot(ui, id, label, available, selected, view, None)
}

fn pick_part_for_slot(
    ui: &mut Ui,
    id: Id,
    label: &str,
    available: &[PartChoice<'_>],
    selected: &[PartRef],
    view: &PackView,
    slot: Option<(u32, OutfitTarget)>,
) -> Option<PartRef> {
    let mut picked = None;
    ui.add_enabled_ui(!available.is_empty(), |ui| {
        ComboBox::from_id_salt(id)
            .selected_text(label)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show_ui(ui, |ui| {
                ui.set_min_width(370.0);
                let needle = draw_pack_search(ui, "part_search", "Search parts");
                let mut found = false;
                for choice in available {
                    if let Some((key, target)) = slot
                        && (!choice.pack.provides_components_for(target)
                            || choice
                                .pack
                                .component(&choice.reference.part)
                                .and_then(|part| part.key)
                                != Some(key))
                    {
                        continue;
                    }
                    if !matches_filter(choice.pack, &needle)
                        && !choice.name.to_lowercase().contains(&needle)
                    {
                        continue;
                    }
                    found = true;
                    let issue = view.unavailable_packs.get(&choice.reference.pack);
                    let already_added = selected.contains(&choice.reference);
                    let label = format!("{} · {}", choice.name, choice.pack.name);
                    let response =
                        ui.add_enabled(!already_added && issue.is_none(), Button::new(label));
                    let response = if let Some(issue) = issue {
                        response.on_disabled_hover_text(issue)
                    } else if already_added {
                        response.on_disabled_hover_text("Already in this outfit")
                    } else {
                        response
                    };
                    if response.clicked() {
                        picked = Some(choice.reference.clone());
                        ui.close();
                    }
                }
                if !found {
                    ui.weak("No parts match your search.");
                }
            });
    });
    picked
}

fn draw_library_bar(ui: &mut Ui, state: &mut UiState<'_>, view: &PackView) {
    ui.horizontal(|ui| {
        ui.label("Library folder");
        let resp = ui.add(
            TextEdit::singleline(&mut state.display.pack_library_dir)
                .desired_width(250.0)
                .hint_text("D:\\path_to_library"),
        );
        let trimmed = state.display.pack_library_dir.trim().to_owned();
        let dir_changed = trimmed != view.library_dir;
        if (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
            || ui
                .button(if dir_changed {
                    "Apply & Scan"
                } else {
                    "Rescan"
                })
                .clicked()
        {
            state.actions.pack_action = Some(if dir_changed {
                PackAction::SetLibraryDir(trimmed.clone())
            } else {
                PackAction::Rescan
            });
        }

        let is_fav = !trimmed.is_empty()
            && state
                .display
                .pack_library_favorites
                .iter()
                .any(|f| f.eq_ignore_ascii_case(&trimmed));
        let fav_btn = ui
            .add_enabled(
                !trimmed.is_empty(),
                Button::selectable(is_fav, if is_fav { "Saved" } else { "+ Fav" }),
            )
            .on_hover_text(if is_fav {
                "Remove this folder from favorites"
            } else {
                "Save this folder to favorites"
            });
        if fav_btn.clicked() {
            if is_fav {
                state
                    .display
                    .pack_library_favorites
                    .retain(|f| !f.eq_ignore_ascii_case(&trimmed));
            } else {
                state.display.pack_library_favorites.push(trimmed);
            }
        }
    });

    if !state.display.pack_library_favorites.is_empty() {
        let favs = state.display.pack_library_favorites.clone();
        ui.horizontal_wrapped(|ui| {
            ui.weak("Favorites:");
            for fav in favs {
                let is_current = view.library_dir.eq_ignore_ascii_case(&fav);
                let short_label = std::path::Path::new(&fav)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&fav);
                if ui
                    .add(Button::selectable(is_current, short_label))
                    .on_hover_text(&fav)
                    .clicked()
                {
                    state.display.pack_library_dir = fav.clone();
                    state.actions.pack_action = Some(PackAction::SetLibraryDir(fav));
                }
            }
        });
    }
}

fn draw_disclosure(
    ui: &mut Ui,
    label: &str,
    contents: &str,
    description: Option<&str>,
    expanded: bool,
) -> bool {
    let rotation = if expanded {
        0.0
    } else {
        -std::f32::consts::FRAC_PI_2
    };
    let arrow = egui::Atom::paint(Vec2::splat(10.0), move |ui, args| {
        ui.painter().add(egui::Shape::rotated_triangle(
            args.rect.shrink(1.0),
            rotation,
            args.fallback_text_color,
        ));
    });
    let response = ui
        .add(Button::new((arrow, RichText::new(label).strong())).frame_when_inactive(false))
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let expanded = if response.clicked() {
        !expanded
    } else {
        expanded
    };
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::DisclosureTriangle, ui.is_enabled(), label)
    });
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_expanded(expanded));

    response.on_hover_ui(|ui| {
        let verb = if expanded { "Collapse" } else { "Expand" };
        ui.label(format!("{verb} {contents}"));
        if let Some(description) = description {
            ui.label(description);
        }
    });
    expanded
}

fn draw_mod_card(ui: &mut Ui, id: &str, active: bool, contents: impl FnOnce(&mut Ui)) {
    let palette = Palette::for_ui(ui);
    let border = if active {
        palette.green
    } else {
        palette.border
    };
    ui.add_space(5.0);
    ui.push_id(id, |ui| {
        Frame::new()
            .fill(palette.card)
            .stroke(Stroke::new(1.0, border))
            .inner_margin(Margin::symmetric(8, 7))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                contents(ui);
            });
    });
}

fn draw_mod_title_accent(ui: &mut Ui, active: bool) {
    let palette = Palette::for_ui(ui);
    let accent = if active { palette.green } else { palette.blue };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(3.0, 14.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::ZERO, accent);
}

fn draw_outfit_packs(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    view: &PackView,
    interactive: bool,
    target: OutfitTarget,
    needle: &str,
) {
    let active = view.active_outfits.get(&target);
    let providers = view.outfit_providers.get(&target);
    let supplies_outfit = |id: &str| providers.is_some_and(|packs| packs.contains(id));
    let merged_sources: BTreeMap<_, _> = view
        .packs
        .iter()
        .filter(|pack| {
            pack.kind == PackKind::Components
                && (pack.components().next().is_none()
                    || pack.has_single_same_name_entry_for(target))
        })
        .map(|pack| (pack.id.as_str(), pack))
        .collect();
    let outfits: Vec<_> = view
        .packs
        .iter()
        .filter(|pack| {
            pack.provides_components_for(target) && !merged_sources.contains_key(pack.id.as_str())
        })
        .filter_map(|pack| {
            let source = pack
                .source_id
                .as_deref()
                .and_then(|id| merged_sources.get(id).copied());
            let parts_pack = source.unwrap_or(pack);
            let title_matches = matches_filter(pack, needle) || matches_filter(parts_pack, needle);
            (title_matches
                || parts_pack.components().any(|(id, part)| {
                    id.contains(needle)
                        || part
                            .label
                            .as_ref()
                            .is_some_and(|label| label.to_lowercase().contains(needle))
                })
                || pack.groups.iter().any(|group| {
                    group.label.to_lowercase().contains(needle)
                        || group
                            .options
                            .iter()
                            .any(|option| option.label.to_lowercase().contains(needle))
                }))
            .then_some((pack, source, title_matches))
        })
        .collect();
    let enable_equip =
        interactive && !view.busy && (target == OutfitTarget::Player || view.partner_available);
    ui.add_space(6.0);
    ui.push_id(target.name(), |ui| {
        Packs.card(ui, "OUTFITS AND PART REPLACEMENTS", |ui| {
            if outfits.is_empty() {
                ui.weak(if needle.is_empty() {
                    "No outfits for this character."
                } else {
                    "No outfits match your search."
                });
            }
            for (pack, source, title_matches) in outfits {
                let patch = pack.outfit.as_ref().is_some_and(OutfitSpec::is_patch);
                let pick = PackUse {
                    id: pack.id.clone(),
                    target: Some(target),
                };
                let patch_active = view.active_patches.contains(&pick);
                let is_active = active == Some(&pack.id) || patch_active;
                draw_mod_card(ui, &pack.id, is_active, |ui| {
                    let issue = view.unavailable_packs.get(&pack.id);
                    let source_issue = source
                        .and_then(|source| view.unavailable_packs.get(&source.id))
                        .filter(|message| Some(*message) != issue);
                    let parts_pack = source.unwrap_or(pack);
                    let mut previews = Cow::Borrowed(pack.previews.as_slice());
                    if let Some(source) = source {
                        for image in &source.previews {
                            if !previews.contains(image) {
                                previews.to_mut().push(image.clone());
                            }
                        }
                    }
                    let preview = ui.scope_id().with("pack_preview");
                    let filter = if title_matches { "" } else { needle };
                    let details_id = ui.scope_id().with(("pack_details", filter));
                    let has_details = !pack.groups.is_empty()
                        || !pack.presets.is_empty()
                        || parts_pack.components().next().is_some();
                    let mut expanded = ui
                        .data(|data| data.get_temp(details_id))
                        .unwrap_or(is_active || !filter.is_empty());
                    let mut equip = None;
                    ui.horizontal_wrapped(|ui| {
                        draw_mod_title_accent(ui, is_active);
                        if has_details {
                            let next = draw_disclosure(
                                ui,
                                &pack.name,
                                "details",
                                pack.description.as_deref(),
                                expanded,
                            );
                            if next != expanded {
                                expanded = next;
                                ui.data_mut(|data| data.insert_temp(details_id, expanded));
                            }
                        } else {
                            let title = ui.strong(&pack.name);
                            if let Some(description) = &pack.description {
                                title.on_hover_text(description);
                            }
                        }
                        if patch_active {
                            ui.weak("Applied");
                            if ui
                                .add_enabled(enable_equip, Button::new("Undo replacement"))
                                .clicked()
                            {
                                state.actions.pack_action = Some(PackAction::UndoPatch {
                                    pack_id: pack.id.clone(),
                                    target,
                                });
                            }
                        } else if is_active {
                            ui.weak("Equipped");
                        } else {
                            let is_provider = supplies_outfit(&pack.id)
                                || source.is_some_and(|source| supplies_outfit(&source.id));
                            if is_provider {
                                ui.label("Used by current outfit").on_hover_text(
                                    "This pack supplies parts or resources to the current outfit.",
                                );
                            }
                            let label = if patch {
                                "Apply to current outfit"
                            } else if is_provider {
                                "Equip on its own"
                            } else {
                                "Equip outfit"
                            };
                            if pack.supports_outfit_target(target)
                                && ui
                                    .add_enabled(
                                        enable_equip && issue.is_none(),
                                        Button::new(label),
                                    )
                                    .clicked()
                            {
                                equip = Some(None);
                            }
                            if let Some(OutfitSpec::BranchPatch(variants)) = &pack.outfit {
                                ui.add_enabled_ui(enable_equip && issue.is_none(), |ui| {
                                    ComboBox::from_id_salt(("patch_variant", target.name()))
                                        .selected_text("Choose variant")
                                        .show_ui(ui, |ui| {
                                            for variant in variants {
                                                let reason =
                                                    view.scope_issues.get(&pack.id).and_then(
                                                        |issues| issues.variants.get(&variant.id),
                                                    );
                                                let button = ui.add_enabled(
                                                    reason.is_none(),
                                                    Button::new(&variant.label),
                                                );
                                                if let Some(reason) = reason {
                                                    button.on_disabled_hover_text(reason);
                                                } else if button.clicked() {
                                                    equip = Some(Some(variant.id.clone()));
                                                    ui.close();
                                                }
                                            }
                                        });
                                });
                            }
                        }
                        if filter.is_empty() {
                            PackPreviews::button(ui, preview, &previews);
                        }
                    });
                    let version = pack.version.as_ref().map(|version| format!("v{version}"));
                    let details = [pack.author.as_deref(), version.as_deref()]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>();
                    if !details.is_empty() {
                        ui.label(RichText::new(details.join(" · ")).small());
                    }
                    if let Some(issue) = issue {
                        ui.weak(issue);
                    }
                    if let Some(issue) = source_issue {
                        ui.weak(issue);
                    }
                    if !is_active {
                        let presentation =
                            presentation_choices(ui, pack, target, enable_equip && issue.is_none());
                        if let Some(variant) = equip {
                            state.actions.pack_action = Some(PackAction::EquipOutfit {
                                pack_id: pack.id.clone(),
                                target,
                                variant,
                                presentation,
                            });
                        }
                    }
                    if filter.is_empty() {
                        state
                            .pack_previews
                            .draw(ui, preview, &previews, &pack.name, PACK_PREVIEW);
                    }
                    if expanded && has_details {
                        ui.add_space(4.0);
                        ui.separator();
                        ui.add_space(2.0);
                        ui.indent("outfit_details", |ui| {
                            let components: Vec<_> = parts_pack
                                .components()
                                .filter(|(id, part)| {
                                    id.contains(filter)
                                        || part.label.as_ref().is_some_and(|label| {
                                            label.to_lowercase().contains(filter)
                                        })
                                })
                                .collect();
                            if !components.is_empty() {
                                let has_matching_option = pack.groups.iter().any(|group| {
                                    group.label.to_lowercase().contains(filter)
                                        || group.options.iter().any(|option| {
                                            option.label.to_lowercase().contains(filter)
                                        })
                                });
                                let palette = Palette::for_ui(ui);
                                Frame::new()
                                    .fill(palette.card_header)
                                    .stroke(Stroke::new(1.0, palette.border))
                                    .inner_margin(Margin::same(8))
                                    .show(ui, |ui| {
                                        ui.set_min_width(ui.available_width());
                                        let header = RichText::new(i18n::reusable_parts_title(
                                            &i18n::lang_code(ui),
                                            components.len(),
                                        ))
                                        .strong()
                                        .color(palette.bright);
                                        CollapsingHeader::new(header)
                                            .default_open(!filter.is_empty() && !has_matching_option)
                                            .show(ui, |ui| {
                                                let row = ui.scope_id().with("reusable_parts_grid");
                                                let columns = masonry::column_count_for_width(
                                                    ui,
                                                    REUSABLE_PART_CARD_WIDTH,
                                                    components.len(),
                                                    components.len(),
                                                );
                                                masonry::show_grid_keyed(
                                                    ui,
                                                    columns,
                                                    &components,
                                                    |&(id, _)| (row, id),
                                                    |ui, &(id, part)| {
                                                        let part_ref = PartRef {
                                                            pack: parts_pack.id.clone(),
                                                            part: id.to_owned(),
                                                        };
                                                        let is_current = view
                                                            .current_parts
                                                            .get(&target)
                                                            .is_some_and(|parts| {
                                                                parts.iter().any(|current| {
                                                                    current.source == part_ref
                                                                })
                                                            });
                                                        let label =
                                                            part.label.as_deref().unwrap_or(id);
                                                        let gallery =
                                                            parts_pack.component_previews(id);
                                                        let preview =
                                                            ui.scope_id().with("part_preview");
                                                        let mut open = false;
                                                        option_card_frame(palette, is_current).show(
                                                            ui,
                                                            |ui| {
                                                                ui.set_min_width(
                                                                    ui.available_width(),
                                                                );
                                                                ui.with_layout(
                                                                    Layout::right_to_left(
                                                                        Align::Center,
                                                                    ),
                                                                    |ui| {
                                                                        if part.key.is_some() {
                                                                            draw_apply_part_icon(
                                                                                ui,
                                                                                &mut state
                                                                                    .actions
                                                                                    .pack_action,
                                                                                view,
                                                                                target,
                                                                                part_ref,
                                                                                enable_equip,
                                                                            );
                                                                        }
                                                                        if !gallery.is_empty() {
                                                                            let was_open = ui
                                                                                .data(|data| {
                                                                                    data.get_temp(
                                                                                        preview,
                                                                                    )
                                                                                })
                                                                                .unwrap_or(false);
                                                                            let tip = if was_open {
                                                                                "Hide preview"
                                                                            } else {
                                                                                "Show preview"
                                                                            };
                                                                            if ui
                                                                                .add(Button::selectable(
                                                                                    was_open,
                                                                                    egui_phosphor::regular::IMAGE,
                                                                                ))
                                                                                .on_hover_text(tip)
                                                                                .clicked()
                                                                            {
                                                                                open = !was_open;
                                                                                ui.data_mut(|data| {
                                                                                    data.insert_temp(
                                                                                        preview,
                                                                                        open,
                                                                                    );
                                                                                });
                                                                            } else {
                                                                                open = was_open;
                                                                            }
                                                                        }
                                                                        ui.with_layout(
                                                                            Layout::left_to_right(
                                                                                Align::Center,
                                                                            ),
                                                                            |ui| {
                                                                                ui.add(
                                                                                    Label::new(
                                                                                        RichText::new(
                                                                                            label,
                                                                                        )
                                                                                        .color(
                                                                                            palette
                                                                                                .text,
                                                                                        ),
                                                                                    )
                                                                                    .truncate(),
                                                                                )
                                                                                .on_hover_text(
                                                                                    label,
                                                                                );
                                                                            },
                                                                        );
                                                                    },
                                                                );
                                                                if open {
                                                                    ui.add_space(3.0);
                                                                    state.pack_previews.draw(
                                                                        ui,
                                                                        preview,
                                                                        gallery,
                                                                        label,
                                                                        OPTION_PREVIEW,
                                                                    );
                                                                }
                                                            },
                                                        );
                                                    },
                                                );
                                            })
                                            .header_response
                                            .on_hover_text(
                                                "Apply individual parts onto the current outfit.",
                                            );
                                    });
                                ui.add_space(5.0);
                            }
                            draw_pack_controls(ui, state, view, pack, &pick, interactive, filter);
                        });
                    }
                });
            }
        });
    });
}

fn draw_pack_controls(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    view: &PackView,
    pack: &PackManifest,
    pick: &PackUse,
    interactive: bool,
    filter: &str,
) {
    let equipped = pick.target.is_none_or(|target| {
        view.active_outfits.get(&target) == Some(&pick.id) || view.active_patches.contains(pick)
    });
    let enabled = interactive
        && !view.busy
        && !view.unavailable_packs.contains_key(&pack.id)
        && pick
            .target
            .map_or(pack.kind == PackKind::Overlay, |target| {
                pack.supports_outfit_target(target)
            });
    if !pack.presets.is_empty() && filter.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.weak("Presets:");
            for preset in &pack.presets {
                if ui
                    .add_enabled(enabled, Button::new(&preset.label))
                    .clicked()
                {
                    state.actions.pack_action = Some(PackAction::ApplyPreset {
                        pack: pick.clone(),
                        preset_id: preset.id.clone(),
                    });
                }
            }
        });
        ui.add_space(4.0);
    }

    let fallback = PackSelection::from_defaults(pack);
    let sel = view.selections.get(pick).unwrap_or(&fallback);

    for group in &pack.groups {
        let include_group = group.label.to_lowercase().contains(filter);
        let options: Vec<_> = group
            .options
            .iter()
            .filter(|option| include_group || option.label.to_lowercase().contains(filter))
            .collect();
        if options.is_empty() {
            continue;
        }
        let has_previews = options.iter().any(|option| !option.previews.is_empty());
        let mut draw_option = |ui: &mut Ui, option: &OptionSpec, fill_width: bool| {
            let active = sel.is_option_active(group, &option.id);
            let issue = view
                .scope_issues
                .get(&pack.id)
                .and_then(|issues| issues.choices.get(&group.id))
                .and_then(|options| options.get(&option.id));
            ui.push_id(&option.id, |ui| {
                let has_images = !option.previews.is_empty();
                let preview = ui.scope_id().with("option_gallery");
                let apply_part = if !equipped
                    && let (Some(target), [raw]) = (pick.target, option.parts.as_slice())
                    && let Some(reference) = pack.part_reference(raw)
                    && view.packs.iter().any(|provider| {
                        provider.id == reference.pack
                            && provider.provides_components_for(target)
                            && provider
                                .component(&reference.part)
                                .is_some_and(|part| part.key.is_some())
                    })
                    && issue.is_none()
                {
                    Some((target, reference))
                } else {
                    None
                };
                option_card_frame(Palette::for_ui(ui), active).show(ui, |ui| {
                    if fill_width || has_images {
                        ui.set_min_width(ui.available_width());
                    }
                    let ready = interactive
                        && !view.busy
                        && apply_part.as_ref().is_some_and(|(target, _)| {
                            *target == OutfitTarget::Player || view.partner_available
                        });
                    let option_enabled =
                        enabled && (issue.is_none() || (active && group.mode == GroupMode::Multi));
                    if fill_width && (apply_part.is_some() || has_images) {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if let Some((target, reference)) = apply_part {
                                draw_apply_part_icon(
                                    ui,
                                    &mut state.actions.pack_action,
                                    view,
                                    target,
                                    reference,
                                    ready,
                                );
                            }
                            if has_images {
                                PackPreviews::icon_button(ui, preview, &option.previews);
                            }
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                draw_pack_option(
                                    ui,
                                    &mut state.actions.pack_action,
                                    pick,
                                    group,
                                    option,
                                    active,
                                    option_enabled,
                                );
                            });
                        });
                    } else if apply_part.is_some() {
                        ui.horizontal(|ui| {
                            draw_pack_option(
                                ui,
                                &mut state.actions.pack_action,
                                pick,
                                group,
                                option,
                                active,
                                option_enabled,
                            );
                            if let Some((target, reference)) = apply_part {
                                draw_apply_part_icon(
                                    ui,
                                    &mut state.actions.pack_action,
                                    view,
                                    target,
                                    reference,
                                    ready,
                                );
                            }
                        });
                    } else {
                        draw_pack_option(
                            ui,
                            &mut state.actions.pack_action,
                            pick,
                            group,
                            option,
                            active,
                            option_enabled,
                        );
                    }
                    if let Some(issue) = issue {
                        ui.weak(issue);
                    }
                    if has_images {
                        state.pack_previews.draw(
                            ui,
                            preview,
                            &option.previews,
                            &option.label,
                            OPTION_PREVIEW,
                        );
                    }
                });
            });
        };
        let mut draw_options = |ui: &mut Ui| {
            let (plain_options, preview_options): (Vec<_>, Vec<_>) = options
                .iter()
                .copied()
                .partition(|option| option.previews.is_empty());
            if !plain_options.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for option in &plain_options {
                        draw_option(ui, option, false);
                    }
                });
                if !preview_options.is_empty() {
                    ui.add_space(4.0);
                }
            }
            if !preview_options.is_empty() {
                let row = ui.scope_id().with("options_waterfall");
                let columns = masonry::column_count_for_width(
                    ui,
                    OPTION_CARD_WIDTH,
                    preview_options.len(),
                    preview_options.len(),
                );
                masonry::show_keyed(
                    ui,
                    columns,
                    &preview_options,
                    |option| (row, &option.id),
                    |ui, &option| draw_option(ui, option, true),
                );
            }
        };
        ui.push_id(&group.id, |ui| {
            let palette = Palette::for_ui(ui);
            Frame::new()
                .fill(palette.card_header)
                .stroke(Stroke::new(1.0, palette.border))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    let title = RichText::new(&group.label).strong().color(palette.bright);
                    if has_previews {
                        CollapsingHeader::new(title)
                            .default_open(true)
                            .show(ui, |ui| {
                                ui.add_space(2.0);
                                draw_options(ui);
                            });
                    } else {
                        ui.label(title);
                        ui.add_space(3.0);
                        draw_options(ui);
                    }
                });
        });
        ui.add_space(5.0);
    }
    if equipped && !pack.groups.is_empty() && filter.is_empty() {
        CollapsingHeader::new("My saved presets").show(ui, |ui| {
            draw_user_presets(ui, state, view, pick, enabled);
        });
    }
}

fn draw_apply_part_icon(
    ui: &mut Ui,
    action: &mut Option<PackAction>,
    view: &PackView,
    target: OutfitTarget,
    part: PartRef,
    ready: bool,
) {
    let current = view
        .current_parts
        .get(&target)
        .and_then(|parts| parts.iter().find(|current| current.source == part));
    if let Some(current) = current {
        if let Some(pick) = &current.replacement {
            if ui
                .add_enabled(
                    ready,
                    Button::new(egui_phosphor::regular::ARROW_COUNTER_CLOCKWISE),
                )
                .on_hover_text(i18n::t(ui, "In current outfit — undo replacement"))
                .clicked()
            {
                *action = Some(PackAction::UndoPatch {
                    pack_id: pick.id.clone(),
                    target,
                });
            }
        } else {
            let palette = Palette::for_ui(ui);
            ui.label(RichText::new(egui_phosphor::regular::CHECK).color(palette.blue))
                .on_hover_text(i18n::t(ui, "In current outfit"));
        }
    } else if ui
        .add_enabled(
            ready && !view.unavailable_packs.contains_key(&part.pack),
            Button::new(egui_phosphor::regular::PLUS),
        )
        .on_hover_text(i18n::t(ui, "Apply to current outfit"))
        .clicked()
    {
        *action = Some(PackAction::ApplyPart {
            target,
            replacement: ComponentPatch {
                part,
                match_pfb: None,
                slot_key: None,
            },
        });
    }
}

fn option_card_frame(palette: Palette, active: bool) -> Frame {
    let (fill, outline, width) = if active {
        (palette.selected, palette.blue, 1.5)
    } else {
        (palette.card, palette.border, 1.0)
    };
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(width, outline))
        .inner_margin(Margin::same(6))
}

fn draw_pack_option(
    ui: &mut Ui,
    action: &mut Option<PackAction>,
    pick: &PackUse,
    group: &GroupSpec,
    option: &OptionSpec,
    mut active: bool,
    enabled: bool,
) {
    match group.mode {
        GroupMode::Single => {
            let palette = Palette::for_ui(ui);
            let title = RichText::new(&option.label).color(palette.text);
            let (title, fill, border) = if active {
                (title.strong(), palette.selected, palette.blue)
            } else {
                (title, palette.card, palette.border)
            };
            let button = Button::selectable(active, title)
                .fill(fill)
                .stroke(Stroke::new(1.0, border));
            if ui.add_enabled(enabled, button).clicked() && !active {
                *action = Some(PackAction::SetSingle {
                    pack: pick.clone(),
                    group_id: group.id.clone(),
                    option_id: option.id.clone(),
                });
            }
        }
        GroupMode::Multi => {
            if ui
                .add_enabled(enabled, egui::Checkbox::new(&mut active, &option.label))
                .changed()
            {
                *action = Some(PackAction::SetMulti {
                    pack: pick.clone(),
                    group_id: group.id.clone(),
                    option_id: option.id.clone(),
                    enabled: active,
                });
            }
        }
    }
}

#[derive(Clone, Default)]
struct PresetFields {
    selected: String,
    name: String,
}

fn draw_user_presets(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    view: &PackView,
    pick: &PackUse,
    enabled: bool,
) {
    let id = ui.scope_id().with("user_presets");
    let mut fields = ui
        .data(|data| data.get_temp::<PresetFields>(id))
        .unwrap_or_default();
    let presets = view
        .user_presets
        .get(&pick.id)
        .filter(|presets| !presets.is_empty());
    if let Some(presets) = presets
        && !presets.contains_key(&fields.selected)
    {
        fields.selected = presets.keys().next().cloned().unwrap_or_default();
    }
    ui.add_enabled_ui(enabled, |ui| {
        if let Some(presets) = presets {
            ui.horizontal_wrapped(|ui| {
                ui.weak("My presets");
                ComboBox::from_id_salt(id)
                    .selected_text(&fields.selected)
                    .show_ui(ui, |ui| {
                        for name in presets.keys() {
                            ui.selectable_value(&mut fields.selected, name.clone(), name);
                        }
                    });
                if ui.button("Apply preset").clicked() {
                    state.actions.pack_action = Some(PackAction::ApplyUserPreset {
                        pack: pick.clone(),
                        name: fields.selected.clone(),
                    });
                }
            });
        }

        ui.horizontal_wrapped(|ui| {
            let label = ui.weak("Preset name");
            ui.add(TextEdit::singleline(&mut fields.name).desired_width(135.0))
                .labelled_by(label.id);
            let name = fields.name.trim();
            let edit = if ui
                .add_enabled(!name.is_empty(), Button::new("Save current"))
                .clicked()
            {
                Some(PresetEdit::Save(name.to_owned()))
            } else if presets.is_some() {
                if ui
                    .add_enabled(
                        !name.is_empty() && name != fields.selected,
                        Button::new("Rename preset"),
                    )
                    .clicked()
                {
                    Some(PresetEdit::Rename {
                        from: fields.selected.clone(),
                        to: name.to_owned(),
                    })
                } else if ui
                    .button("Overwrite preset")
                    .on_hover_text("Save the current options to the selected preset")
                    .clicked()
                {
                    Some(PresetEdit::Overwrite(fields.selected.clone()))
                } else if ui.button("Delete preset").clicked() {
                    Some(PresetEdit::Delete(fields.selected.clone()))
                } else {
                    None
                }
            } else {
                None
            };
            if let Some(edit) = edit {
                state.actions.pack_action = Some(PackAction::EditUserPreset {
                    pack: pick.clone(),
                    edit,
                });
            }
        });
    });
    ui.data_mut(|data| data.insert_temp(id, fields));
    ui.add_space(2.0);
}

fn draw_overlay_packs(
    ui: &mut Ui,
    state: &mut UiState<'_>,
    view: &PackView,
    interactive: bool,
    needle: &str,
) {
    let overlays: Vec<&PackManifest> = view
        .packs
        .iter()
        .filter(|p| {
            p.kind == PackKind::Overlay
                && (matches_filter(p, needle) || view.active_overlays.contains(&p.id))
        })
        .collect();
    let orphaned: Vec<_> = view
        .active_overlays
        .iter()
        .filter(|id| !overlays.iter().any(|pack| &pack.id == *id))
        .collect();
    ui.add_space(6.0);
    Packs.card(ui, "GAME-WIDE REPLACEMENTS", |ui| {
        ui.weak("Enable a mod here to replace game assets. Reload the scene if the appearance stays the same.");
        if overlays.is_empty() && orphaned.is_empty() {
            ui.weak(if needle.is_empty() {
                "No resource mods in this library."
            } else {
                "No resource mods match your search."
            });
        }
        for id in orphaned {
            draw_mod_card(ui, id, true, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!("Active outside this library · {id}"));
                    if ui
                        .add_enabled(interactive && !view.busy, Button::new("Disable"))
                        .clicked()
                    {
                        state.actions.pack_action = Some(PackAction::ToggleOverlay {
                            pack_id: id.clone(),
                            enabled: false,
                        });
                    }
                });
            });
        }
        for pack in overlays {
            let enabled = view.active_overlays.iter().any(|id| id == &pack.id);
            draw_mod_card(ui, &pack.id, enabled, |ui| {
                let issue = view.unavailable_packs.get(&pack.id);
                let preview = ui.scope_id().with("pack_preview");
                ui.horizontal_wrapped(|ui| {
                    draw_mod_title_accent(ui, enabled);
                    let title = ui.strong(&pack.name);
                    let details = [pack.author.as_deref(), pack.description.as_deref()]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>();
                    if !details.is_empty() {
                        title.on_hover_text(details.join("\n"));
                    }
                    if ui
                        .add_enabled(
                            interactive && !view.busy && (enabled || issue.is_none()),
                            Button::selectable(enabled, if enabled { "Disable" } else { "Enable" }),
                        )
                        .clicked()
                    {
                        state.actions.pack_action = Some(PackAction::ToggleOverlay {
                            pack_id: pack.id.clone(),
                            enabled: !enabled,
                        });
                    }
                    PackPreviews::button(ui, preview, &pack.previews);
                });
                if let Some(issue) = issue {
                    ui.weak(issue);
                }
                state
                    .pack_previews
                    .draw(ui, preview, &pack.previews, &pack.name, PACK_PREVIEW);
                if enabled && (!pack.presets.is_empty() || !pack.groups.is_empty()) {
                    let pick = PackUse {
                        id: pack.id.clone(),
                        target: None,
                    };
                    ui.indent("pack_opts", |ui| {
                        draw_pack_controls(ui, state, view, pack, &pick, interactive, "");
                    });
                }
            });
        }
    });
}

fn presentation_choices(
    ui: &mut Ui,
    pack: &PackManifest,
    target: OutfitTarget,
    editable: bool,
) -> Vec<PresentationItem> {
    let Some(rig) = &pack.recommended else {
        return Vec::new();
    };
    let choices = [
        (PresentationItem::Skeleton, rig.skeleton.as_deref()),
        (PresentationItem::MotionBank, rig.motion_bank.as_deref()),
        (PresentationItem::ActionVoice, rig.action_voice.as_deref()),
    ];
    let id = ui.scope_id().with("presentation_choices");
    let mut selected = ui
        .data(|data| data.get_temp::<Vec<PresentationItem>>(id))
        .unwrap_or_default();
    if choices.iter().any(|(_, value)| value.is_some()) {
        ui.horizontal_wrapped(|ui| {
            for (item, value) in choices {
                let Some(value) = value else { continue };
                let supported =
                    target == OutfitTarget::Player || item == PresentationItem::MotionBank;
                let mut checked = selected.contains(&item);
                let checkbox = ui.add_enabled(
                    editable && supported,
                    egui::Checkbox::new(&mut checked, item.label()),
                );
                let tooltip = if supported {
                    value
                } else {
                    "Unavailable for this character target"
                };
                if checkbox
                    .on_disabled_hover_text(tooltip)
                    .on_hover_text(tooltip)
                    .changed()
                {
                    selected.retain(|entry| *entry != item);
                    if checked {
                        selected.push(item);
                    }
                }
            }
        });
    }
    ui.data_mut(|data| data.insert_temp(id, selected.clone()));
    selected
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Role, pos2};

    #[test]
    fn clicking_and_typing_in_part_search_keeps_the_picker_open() {
        let dir = std::env::temp_dir().join(format!("re4r-part-picker-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let manifest = dir.join("pack.json");
        std::fs::write(&manifest, r#"{"schema":3,"id":"test","name":"Test"}"#).unwrap();
        let pack = crate::pack::LoadedPack::load_dir(&dir).unwrap();
        std::fs::remove_file(manifest).unwrap();
        std::fs::remove_dir(dir).unwrap();
        let available = [PartChoice {
            reference: PartRef {
                pack: "test".into(),
                part: "hair".into(),
            },
            name: "Twin Tails",
            pack: &pack.manifest,
        }];
        let view = PackView::default();
        let ctx = Context::default();
        ctx.enable_accesskit();
        let picker_id = Id::unique("test_picker");
        let frame = |events| {
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    pick_part(ui, picker_id, "Replace part", &available, &[], &view);
                },
            );
            output.textures_delta.clear();
            output.platform_output.accesskit_update.unwrap().nodes
        };
        let center = |nodes: &[(egui::accesskit::NodeId, egui::accesskit::Node)], role| {
            let bounds = nodes
                .iter()
                .find(|(_, node)| node.role() == role)
                .unwrap()
                .1
                .bounds()
                .unwrap();
            pos2(
                (bounds.x0 + bounds.x1) as f32 / 2.0,
                (bounds.y0 + bounds.y1) as f32 / 2.0,
            )
        };
        let click = |pos| {
            for pressed in [true, false] {
                frame(vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ]);
            }
        };

        click(center(&frame(vec![]), Role::ComboBox));
        click(center(&frame(vec![]), Role::TextInput));
        let filtered = frame(vec![Event::Text("Twin".into())]);
        assert!(
            filtered
                .iter()
                .any(|(_, node)| node.role() == Role::TextInput && node.value() == Some("Twin"))
        );
    }
}
