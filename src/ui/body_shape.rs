use std::sync::Arc;

use egui::{CollapsingHeader, DragValue, ScrollArea, Slider, SliderClamping, TextEdit, Ui};

use super::{hl, i18n, theme::TrainerSlider};
use crate::config::{
    BODY_SHAPE_MAX, BODY_SHAPE_MIN, BODY_SLIDER_MAX, BodyShape, BodyShapeCharacter, BodyShapes,
    NEUTRAL_SCALE,
};
use crate::game::body_shape::{
    BoneCatalogs,
    sliders::{SLIDER_GROUPS, mirror_name},
};

pub(super) fn draw(
    ui: &mut Ui,
    profiles: &mut BodyShapes,
    characters: [Option<BodyShapeCharacter>; 2],
    catalog: &BoneCatalogs,
    interactive: bool,
) {
    ui.collapsing(hl(ui, "Body shape"), |ui| {
        for (slot, (role, character)) in ["Player", "Partner"]
            .into_iter()
            .zip(characters)
            .enumerate()
        {
            let Some(character) = character else {
                ui.label(hl(ui, role)).on_hover_text(hl(ui, "Unavailable"));
                continue;
            };
            CollapsingHeader::new(format!("{} · {}", i18n::t(ui, role), character.label()))
                .id_salt((slot, character))
                .default_open(slot == 0)
                .show(ui, |ui| {
                    ui.add_enabled_ui(interactive, |ui| {
                        let profile = profiles.profile_mut(character);
                        let mut shape = profile.as_ref().clone();
                        draw_profile(ui, &mut shape, &catalog[slot]);
                        if shape != **profile {
                            *profile = Arc::new(shape);
                        }
                    })
                });
        }
    });
}

fn draw_profile(ui: &mut Ui, shape: &mut BodyShape, bones: &[String]) {
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut shape.paused, hl(ui, "Pause body shape"));
        ui.checkbox(
            &mut shape.keep_children_size,
            hl(ui, "Preserve child bone sizes"),
        );
        ui.checkbox(
            &mut shape.preview_original,
            hl(ui, "Preview original shape"),
        );
        if ui
            .add_enabled(
                shape.has_adjustments(),
                egui::Button::new(hl(ui, "Reset body shape")),
            )
            .clicked()
        {
            let preserve = shape.keep_children_size;
            let paused = shape.paused;
            *shape = BodyShape::default();
            shape.keep_children_size = preserve;
            shape.paused = paused;
        }
    });
    for &(group, sliders) in SLIDER_GROUPS {
        CollapsingHeader::new(hl(ui, group))
            .id_salt(group)
            .show(ui, |ui| {
                for slider in sliders {
                    let mut value = shape.scale(slider.id);
                    if ui
                        .push_id(slider.id, |ui| {
                            draw_scale(ui, slider.label, &mut value, BODY_SLIDER_MAX)
                        })
                        .inner
                    {
                        shape.set_scale(slider.id, value);
                    }
                }
            });
    }
    ui.collapsing(hl(ui, "Bone editor"), |ui| {
        draw_bone_editor(ui, shape, bones)
    });
}

fn draw_scale(ui: &mut Ui, label: &str, scale: &mut f32, slider_max: f32) -> bool {
    ui.horizontal_wrapped(|ui| {
        ui.label(hl(ui, label));
        let slider = ui.add(
            Slider::new(scale, BODY_SHAPE_MIN..=slider_max)
                .clamping(SliderClamping::Never)
                .step_by(0.001)
                .show_value(false)
                .themed(),
        );
        let value = ui.add(
            DragValue::new(scale)
                .range(BODY_SHAPE_MIN..=BODY_SHAPE_MAX)
                .speed(0.001)
                .fixed_decimals(3)
                .suffix("×"),
        );
        slider.changed() || value.changed()
    })
    .inner
}

#[derive(Clone)]
struct BoneEditor {
    query: String,
    selected: String,
    edited_only: bool,
    symmetry: bool,
}

impl Default for BoneEditor {
    fn default() -> Self {
        Self {
            query: String::new(),
            selected: "Hip".into(),
            edited_only: false,
            symmetry: true,
        }
    }
}

fn draw_bone_editor(ui: &mut Ui, shape: &mut BodyShape, bones: &[String]) {
    if bones.is_empty() {
        ui.weak(i18n::t(ui, "No bones available"));
        return;
    }
    let id = ui.scope_id().with("bone_editor");
    let mut editor: BoneEditor = ui.data(|data| data.get_temp(id)).unwrap_or_default();
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut editor.symmetry, hl(ui, "Mirror bone edits"));
        ui.checkbox(&mut editor.edited_only, hl(ui, "Edited bones only"));
        for (left, label) in [(true, "Copy left to right"), (false, "Copy right to left")] {
            if ui.button(hl(ui, label)).clicked() {
                let mirrored: Vec<_> = shape
                    .bones
                    .iter()
                    .filter_map(|(name, &scale)| {
                        let (other, from_left) = mirror_name(name)?;
                        (left == from_left && bones.binary_search(&other).is_ok())
                            .then_some((other, scale))
                    })
                    .collect();
                for (name, scale) in mirrored {
                    shape.set_bone(&name, scale);
                }
            }
        }
    });
    ui.add(TextEdit::singleline(&mut editor.query).hint_text(hl(ui, "Find bone")));
    let query = editor.query.to_ascii_lowercase();
    let matching: Vec<_> = bones
        .iter()
        .filter(|name| {
            (!editor.edited_only || shape.bones.contains_key(name.as_str()))
                && name.to_ascii_lowercase().contains(&query)
        })
        .collect();
    if !matching.iter().any(|name| **name == editor.selected) {
        editor.selected = matching
            .first()
            .map_or_else(String::new, |name| (*name).clone());
    }
    if matching.is_empty() {
        ui.weak(i18n::t(ui, "No matching bones"));
    } else {
        ScrollArea::vertical()
            .id_salt("body_shape_bones")
            .max_height(140.0)
            .show_rows(
                ui,
                ui.spacing().interact_size.y,
                matching.len(),
                |ui, range| {
                    for name in &matching[range] {
                        if ui
                            .selectable_label(**name == editor.selected, name.as_str())
                            .clicked()
                        {
                            editor.selected.clone_from(name);
                        }
                    }
                },
            );
        let name = &editor.selected;
        ui.strong(name);
        let mut factors = shape.bones.get(name).copied().unwrap_or(NEUTRAL_SCALE);
        let initial = factors;
        let mut uniform = factors.iter().sum::<f32>() / 3.0;
        if draw_scale(ui, "Uniform scale", &mut uniform, BODY_SHAPE_MAX) {
            factors.fill(uniform);
        }
        for (axis, factor) in ["X", "Y", "Z"].into_iter().zip(&mut factors) {
            draw_scale(ui, axis, factor, BODY_SHAPE_MAX);
        }
        if ui
            .add_enabled(
                initial != NEUTRAL_SCALE,
                egui::Button::new(hl(ui, "Reset bone")),
            )
            .clicked()
        {
            factors = NEUTRAL_SCALE;
        }
        if initial != factors {
            shape.set_bone(name, factors);
            if editor.symmetry
                && let Some((other, _)) = mirror_name(name)
                && bones.binary_search(&other).is_ok()
            {
                shape.set_bone(&other, factors);
            }
        }
    }
    ui.data_mut(|data| data.insert_temp(id, editor));
}
