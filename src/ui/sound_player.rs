use egui::{Button, DragValue, Id, ScrollArea, Slider, TextEdit, Ui};

use super::theme::TrainerSlider;
use crate::game::ActionRequests;
use crate::sound::{
    AmbienceCatalog, AmbienceSelection, BgmAction, BgmTrack, BgmView, DialogueCatalog,
    DialogueSelection, MenuSound, PlaybackPhase, SfxCatalog, SfxSelection, SfxSource, SoundAction,
    SoundFeedback, SoundPlayerView, SoundSelection,
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Menu,
    Sfx(SfxSource),
    Dialogue,
    Ambience,
    Bgm,
}

#[derive(Clone, Default)]
struct PlayerState {
    query: String,
    tab: Tab,
    previewable_only: bool,
    seek_drag: Option<(u32, u32)>,
}

pub(super) fn draw(ui: &mut Ui, view: &SoundPlayerView, actions: &mut ActionRequests) {
    let state_id = Id::unique("re4r_sound_player_state");
    let mut state = ui.data(|data| data.get_temp::<PlayerState>(state_id).unwrap_or_default());
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut state.tab, Tab::Menu, "Menu");
        ui.selectable_value(&mut state.tab, Tab::Sfx(SfxSource::Character), "Character");
        ui.selectable_value(&mut state.tab, Tab::Sfx(SfxSource::Weapon), "Weapon");
        ui.selectable_value(&mut state.tab, Tab::Dialogue, "Dialogue");
        ui.selectable_value(&mut state.tab, Tab::Ambience, "Ambience");
        ui.selectable_value(&mut state.tab, Tab::Bgm, "BGM");
        if ui
            .button("Rescan")
            .on_hover_text("Refresh the sound lists from the current game")
            .clicked()
        {
            actions.sound_action = Some(SoundAction::Rescan);
        }
    });
    draw_transport(ui, view, &mut state, actions);
    if state.tab != Tab::Bgm {
        ui.add(TextEdit::singleline(&mut state.query).hint_text("Search sounds by name or ID"));
    }
    if let Some(feedback) = view.feedback {
        match feedback {
            SoundFeedback::Rescanned => ui.small("Rescan finished"),
            SoundFeedback::Requested(name) => ui.small(format!("Requested {name}")),
            SoundFeedback::Updated(status) => ui.small(status),
            SoundFeedback::Failed(reason) => ui.small(reason),
        };
    }

    let query = state.query.trim().to_lowercase();
    match state.tab {
        Tab::Menu => draw_menu(ui, view, &query, actions),
        Tab::Dialogue => draw_dialogue(ui, view, &query, actions),
        Tab::Ambience => draw_ambience(ui, view, &query, actions),
        Tab::Bgm => draw_bgm(ui, view.bgm, actions),
        Tab::Sfx(source) => {
            if let Some(catalog) = view.catalogs[source as usize].as_deref() {
                ui.horizontal_wrapped(|ui| {
                    ui.small(format!("{} active events", catalog.entries.len()));
                    ui.checkbox(&mut state.previewable_only, "Previewable only");
                });
                draw_sfx(
                    ui,
                    (source, catalog),
                    view.selection,
                    &query,
                    state.previewable_only,
                    actions,
                );
            } else {
                ui.label(match source {
                    SfxSource::Character => "No loaded character audio.",
                    SfxSource::Weapon => "No loaded audio for the equipped weapon.",
                });
            }
        }
    }
    ui.data_mut(|data| data.insert_temp(state_id, state));
}

fn selected_label(view: &SoundPlayerView) -> Option<String> {
    match view.selection? {
        SoundSelection::Menu(sound) => Some(sound.label().into()),
        SoundSelection::Sfx(selection) => {
            let catalog = view.catalogs[selection.source as usize].as_ref()?;
            let entry = catalog
                .entries
                .iter()
                .find(|entry| entry.index == selection.index)?;
            Some(format!("{} · {}", entry.name(), entry.trigger_id))
        }
        SoundSelection::Dialogue(selection) => view
            .dialogue
            .as_ref()?
            .entries
            .iter()
            .find(|entry| entry.index == selection.index)
            .map(|entry| entry.label.clone()),
        SoundSelection::Ambience(selection) => view
            .ambience
            .as_ref()?
            .entries
            .get(selection.index)
            .map(|entry| format!("{} · {}", entry.emitter, entry.trigger)),
    }
}

fn draw_transport(
    ui: &mut Ui,
    view: &SoundPlayerView,
    state: &mut PlayerState,
    actions: &mut ActionRequests,
) {
    let playing = view.playback == PlaybackPhase::Playing;
    let busy = view.playback != PlaybackPhase::Idle;
    let selected = view.selection.is_some();
    ui.horizontal_wrapped(|ui| {
        if let Some(id) = view.event.playing_id.filter(|_| playing) {
            let label = if view.event.paused { "Resume" } else { "Pause" };
            if ui.button(label).clicked() {
                actions.sound_action = Some(SoundAction::SetPaused { playing_id: id, paused: !view.event.paused });
            }
        } else {
            let label = if playing { "Pause" } else { "Play" };
            if ui.add_enabled(selected && !busy, Button::new(label))
                .on_disabled_hover_text("Select an available sound to play. Pause is available for active audio events.")
                .clicked()
            {
                actions.sound_action = Some(SoundAction::Play);
            }
        }
        if ui.add_enabled(busy, Button::new("Stop")).clicked() {
            actions.sound_action = Some(SoundAction::StopPreview);
        }
        if ui.add_enabled(selected && playing, Button::new("Restart")).clicked() {
            actions.sound_action = Some(SoundAction::Restart);
        }
        let mut looping = view.looping;
        if ui.checkbox(&mut looping, "Loop").changed() {
            actions.sound_action = Some(SoundAction::SetLoop(looping));
        }
        ui.weak(selected_label(view).unwrap_or_else(|| "Select a sound".into()));
    });

    let position = view
        .event
        .playing_id
        .filter(|_| playing)
        .zip(view.event.position_ms);
    if let Some((id, position)) = position {
        let mut target = state
            .seek_drag
            .filter(|&(playing_id, _)| playing_id == id)
            .map_or(position, |(_, ms)| ms);
        ui.horizontal(|ui| {
            let response = if let Some(duration) = view.event.duration_ms.filter(|&ms| ms > 1) {
                target = target.min(duration - 1);
                let response = ui.add(
                    Slider::new(&mut target, 0..=duration - 1)
                        .show_value(false)
                        .text("Playback position")
                        .themed(),
                );
                ui.small(format!(
                    "{:.1}s / {:.1}s",
                    target as f64 / 1000.0,
                    duration as f64 / 1000.0
                ));
                response
            } else {
                let label = ui.label("Playback position");
                let mut seconds = target as f64 / 1000.0;
                let response = ui
                    .add(
                        DragValue::new(&mut seconds)
                            .speed(0.05)
                            .range(0.0..=i32::MAX as f64 / 1000.0)
                            .fixed_decimals(2)
                            .suffix(" s"),
                    )
                    .labelled_by(label.id)
                    .on_hover_text("Drag or enter a time. This event has no reported duration.");
                target = (seconds * 1000.0).round() as u32;
                response
            };
            if response.dragged() {
                state.seek_drag = Some((id, target));
            } else {
                if response.changed() || (response.drag_stopped() && state.seek_drag.is_some()) {
                    actions.sound_action = Some(SoundAction::Seek {
                        playing_id: id,
                        milliseconds: target,
                    });
                }
                state.seek_drag = None;
            }
        });
    } else {
        state.seek_drag = None;
    }
}

fn select_row(
    ui: &mut Ui,
    current: Option<SoundSelection>,
    entry: SoundSelection,
    label: &str,
    enabled: bool,
    actions: &mut ActionRequests,
) {
    if ui
        .add_enabled(enabled, Button::selectable(current == Some(entry), label))
        .clicked()
    {
        actions.sound_action = Some(SoundAction::Select(entry));
    }
}

fn draw_dialogue(ui: &mut Ui, view: &SoundPlayerView, query: &str, actions: &mut ActionRequests) {
    let Some(catalog) = view
        .dialogue
        .as_deref()
        .filter(|catalog: &&DialogueCatalog| !catalog.entries.is_empty())
    else {
        ui.label("No dialogue loaded for the current chapter.");
        return;
    };
    ui.weak(format!("Chapter {}", catalog.chapter));
    let rows: Vec<_> = catalog
        .entries
        .iter()
        .filter(|entry| entry.label.to_lowercase().contains(query) || entry.guid.contains(query))
        .collect();
    if rows.is_empty() {
        ui.label("No matching dialogue");
        return;
    }
    ScrollArea::vertical()
        .id_salt("sound_dialogue")
        .max_height(230.0)
        .show_rows(ui, ui.spacing().interact_size.y, rows.len(), |ui, range| {
            for entry in &rows[range] {
                ui.push_id((catalog.generation, entry.index), |ui| {
                    ui.horizontal(|ui| {
                        select_row(
                            ui,
                            view.selection,
                            SoundSelection::Dialogue(DialogueSelection {
                                generation: catalog.generation,
                                index: entry.index,
                            }),
                            &entry.label,
                            true,
                            actions,
                        );
                        ui.small(&entry.guid);
                    });
                });
            }
        });
}

fn draw_ambience(ui: &mut Ui, view: &SoundPlayerView, query: &str, actions: &mut ActionRequests) {
    let Some(catalog) = view
        .ambience
        .as_deref()
        .filter(|catalog: &&AmbienceCatalog| !catalog.entries.is_empty())
    else {
        ui.label("No ambience emitters loaded for the current area.");
        return;
    };
    let rows: Vec<_> = catalog
        .entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| {
            entry.emitter.to_lowercase().contains(query)
                || entry.trigger.to_string().contains(query)
                || entry.event.to_string().contains(query)
        })
        .collect();
    if rows.is_empty() {
        ui.label("No matching ambience");
        return;
    }
    ScrollArea::vertical()
        .id_salt("sound_ambience")
        .max_height(230.0)
        .show_rows(ui, ui.spacing().interact_size.y, rows.len(), |ui, range| {
            for (index, entry) in &rows[range] {
                ui.push_id((catalog.generation, index), |ui| {
                    ui.horizontal(|ui| {
                        select_row(
                            ui,
                            view.selection,
                            SoundSelection::Ambience(AmbienceSelection {
                                generation: catalog.generation,
                                index: *index,
                            }),
                            &entry.emitter,
                            true,
                            actions,
                        );
                        ui.small(format!("Trigger {} · Event {}", entry.trigger, entry.event));
                    });
                });
            }
        });
}

fn draw_bgm(ui: &mut Ui, view: BgmView, actions: &mut ActionRequests) {
    let Some(volume) = view.volume else {
        ui.label("Game music is unavailable.");
        return;
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(format!("BGM volume {volume}"));
        let label = if view.muted_by_trainer {
            "Restore BGM volume"
        } else {
            "Mute BGM"
        };
        if ui
            .add_enabled(view.muted_by_trainer || volume != 0, Button::new(label))
            .clicked()
        {
            actions.sound_action = Some(SoundAction::Bgm(BgmAction::Mute(!view.muted_by_trainer)));
        }
    });
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(
                view.selected.is_some(),
                Button::selectable(view.selected.is_none(), "Follow game"),
            )
            .clicked()
        {
            actions.sound_action = Some(SoundAction::Bgm(BgmAction::FollowGame));
        }
        for (index, track) in BgmTrack::ALL.into_iter().enumerate() {
            if ui
                .add_enabled(
                    view.tracks[index],
                    Button::selectable(view.selected == Some(track), track.label()),
                )
                .clicked()
            {
                actions.sound_action = Some(SoundAction::Bgm(BgmAction::Select(track)));
            }
        }
    });
}

fn draw_menu(ui: &mut Ui, view: &SoundPlayerView, query: &str, actions: &mut ActionRequests) {
    let available = view.menu_available;
    if !available {
        ui.label("Game menu audio is unavailable.");
    }
    let mut any_match = false;
    for sound in MenuSound::ALL {
        let id = sound.gui_id();
        if !sound.label().to_lowercase().contains(query) && !id.to_string().contains(query) {
            continue;
        }
        any_match = true;
        ui.push_id(id, |ui| {
            ui.horizontal(|ui| {
                select_row(
                    ui,
                    view.selection,
                    SoundSelection::Menu(sound),
                    sound.label(),
                    available,
                    actions,
                );
                ui.small(id.to_string());
            });
        });
    }
    if !any_match {
        ui.label("No matching sounds");
    }
}

fn draw_sfx(
    ui: &mut Ui,
    (source, catalog): (SfxSource, &SfxCatalog),
    current: Option<SoundSelection>,
    query: &str,
    previewable_only: bool,
    actions: &mut ActionRequests,
) {
    let rows: Vec<_> = catalog
        .entries
        .iter()
        .filter(|entry| {
            let previewable = !entry.muted;
            (!previewable_only || previewable)
                && (query.is_empty()
                    || entry.name().to_lowercase().contains(query)
                    || entry.trigger_id.to_string().contains(query)
                    || entry.event_id.to_string().contains(query))
        })
        .collect();
    if rows.is_empty() {
        ui.label("No matching sounds");
        return;
    }

    let row_height = ui.spacing().interact_size.y;
    ScrollArea::vertical()
        .id_salt(("re4r_sound_player_sfx", source as usize))
        .max_height(230.0)
        .show_rows(ui, row_height, rows.len(), |ui, range| {
            for entry in &rows[range] {
                ui.push_id((catalog.generation, entry.index), |ui| {
                    ui.horizontal(|ui| {
                        select_row(
                            ui,
                            current,
                            SoundSelection::Sfx(SfxSelection {
                                source,
                                generation: catalog.generation,
                                index: entry.index,
                            }),
                            entry.name(),
                            !entry.muted,
                            actions,
                        );
                        ui.small(format!(
                            "Trigger {} · Event {}",
                            entry.trigger_id, entry.event_id
                        ));
                    });
                });
            }
        });
}
