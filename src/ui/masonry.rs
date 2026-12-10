use std::{fmt::Debug, hash::Hash};

use egui::{Align, Id, Layout, Rect, TextStyle, Ui, UiBuilder, pos2, vec2};

const MIN_COLUMN_WIDTH: f32 = 320.0;
const MAX_COLUMNS: usize = 3;
const CARD_SPACING: f32 = 6.0;

pub(super) fn column_count(ui: &Ui, cards: usize) -> usize {
    column_count_for_width(ui, MIN_COLUMN_WIDTH, MAX_COLUMNS, cards)
}

pub(super) fn column_count_for_width(
    ui: &Ui,
    min_column_width: f32,
    max_columns: usize,
    cards: usize,
) -> usize {
    let body_size = TextStyle::Body.resolve(ui.style()).size;
    let font_scale = (body_size / crate::config::DEFAULT_FONT_SIZE).max(1.0);
    columns_that_fit_with(
        ui.available_width(),
        font_scale,
        min_column_width,
        max_columns,
        cards,
    )
}

#[cfg(test)]
fn columns_that_fit(width: f32, font_scale: f32, cards: usize) -> usize {
    columns_that_fit_with(width, font_scale, MIN_COLUMN_WIDTH, MAX_COLUMNS, cards)
}

fn columns_that_fit_with(
    width: f32,
    font_scale: f32,
    min_column_width: f32,
    max_columns: usize,
    cards: usize,
) -> usize {
    let column_pitch = min_column_width * font_scale + CARD_SPACING;
    (((width + CARD_SPACING) / column_pitch).floor() as usize)
        .clamp(1, max_columns.max(1))
        .min(cards.max(1))
}

pub(super) fn card_scope<T: Debug + Hash>(ui: &mut Ui, card_id: T, draw: impl FnOnce(&mut Ui)) {
    let bounds = ui.available_rect_before_wrap();
    // A card may move between columns on resize, search or when another card expands.
    // Keep its widget IDs independent of its current parent and render it exactly once.
    let mut child =
        ui.new_child(UiBuilder::new().scope_id(Id::unique(("trainer_feature_card", card_id))));
    // The layout bounds move with vertical scrolling. Preserve the outer viewport's
    // vertical clip and constrain the card horizontally to its own column.
    let mut clip = ui.clip_rect();
    clip.min.x = clip.min.x.max(bounds.left());
    clip.max.x = clip.max.x.min(bounds.right());
    child.set_clip_rect(clip);
    draw(&mut child);
    let mut used = child.min_rect();
    used.max.x = used.max.x.min(bounds.right());
    ui.advance_cursor_after_rect(used);
    ui.add_space(CARD_SPACING);
}

pub(super) fn show<T: Copy + Debug + Hash>(
    ui: &mut Ui,
    column_count: usize,
    cards: &[T],
    mut draw: impl FnMut(&mut Ui, T),
) {
    show_keyed(
        ui,
        column_count,
        cards,
        |&card| card,
        |ui, &card| draw(ui, card),
    );
}

fn make_column(ui: &mut Ui, bounds: Rect, index: usize, column_width: f32) -> Ui {
    let left = bounds.left() + index as f32 * (column_width + CARD_SPACING);
    let rect = Rect::from_min_max(
        pos2(left, bounds.top()),
        pos2(left + column_width, bounds.bottom()),
    );
    let mut column = ui.new_child(
        UiBuilder::new()
            .id_salt(("masonry_column", index))
            .max_rect(rect)
            .layout(Layout::top_down_justified(Align::LEFT)),
    );
    column.set_width(column_width);
    column
}

pub(super) fn show_keyed<T, K: Debug + Hash>(
    ui: &mut Ui,
    column_count: usize,
    items: &[T],
    mut card_id: impl FnMut(&T) -> K,
    mut draw: impl FnMut(&mut Ui, &T),
) {
    let column_count = column_count.max(1);
    let bounds = ui.available_rect_before_wrap();
    let column_width =
        (bounds.width() - CARD_SPACING * (column_count - 1) as f32) / column_count as f32;
    let mut columns: Vec<_> = (0..column_count)
        .map(|index| make_column(ui, bounds, index, column_width))
        .collect();

    for item in items {
        // Measure the actual wrapped/expanded height without re-running interactive controls.
        let column = columns
            .iter_mut()
            .min_by(|a, b| a.cursor().top().total_cmp(&b.cursor().top()))
            .expect("masonry has at least one column");
        card_scope(column, card_id(item), |ui| draw(ui, item));
    }

    // Unlike Ui::columns, do not feed the largest child's width back into the window size.
    let height = columns.iter().map(|ui| ui.min_size().y).fold(0.0, f32::max);
    ui.advance_cursor_after_rect(Rect::from_min_size(
        bounds.min,
        vec2(bounds.width(), height),
    ));
}

pub(super) fn show_grid_keyed<T, K: Debug + Hash>(
    ui: &mut Ui,
    column_count: usize,
    items: &[T],
    mut card_id: impl FnMut(&T) -> K,
    mut draw: impl FnMut(&mut Ui, &T),
) {
    let column_count = column_count.max(1);
    for row in items.chunks(column_count) {
        let bounds = ui.available_rect_before_wrap();
        let column_width =
            (bounds.width() - CARD_SPACING * (column_count - 1) as f32) / column_count as f32;
        let mut row_height = 0.0_f32;
        for (index, item) in row.iter().enumerate() {
            let mut column = make_column(ui, bounds, index, column_width);
            card_scope(&mut column, card_id(item), |ui| draw(ui, item));
            row_height = row_height.max(column.min_size().y);
        }
        ui.advance_cursor_after_rect(Rect::from_min_size(
            bounds.min,
            vec2(bounds.width(), row_height),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, FontDefinitions, Rect, ScrollArea, Vec2};

    #[test]
    fn only_create_columns_that_fit_the_width_font_and_card_count() {
        assert_eq!(columns_that_fit(645.0, 1.0, 10), 1);
        assert_eq!(columns_that_fit(646.0, 1.0, 10), 2);
        assert_eq!(columns_that_fit(971.0, 1.0, 10), 2);
        assert_eq!(columns_that_fit(972.0, 1.0, 10), 3);
        assert_eq!(columns_that_fit(2000.0, 1.0, 2), 2);
        assert_eq!(columns_that_fit(2000.0, 1.0, 0), 1);
        assert_eq!(columns_that_fit(972.0, 1.5, 10), 2);
    }

    #[test]
    fn fill_the_shortest_column_without_row_gaps_and_keep_card_identity() {
        let ctx = Context::default();
        ctx.set_fonts(FontDefinitions::empty());
        let mut moved_id = Id::NULL;
        ctx.run_ui(Default::default(), |ui| {
            ui.set_max_width(800.0);
            let mut rects = [Rect::NOTHING; 3];
            show(ui, 2, &[0, 1, 2], |ui, card| {
                if card == 2 {
                    moved_id = ui.next_auto_id();
                }
                let height = [200.0, 40.0, 30.0][card];
                rects[card] = ui.allocate_space(Vec2::new(10.0, height)).1;
            });
            assert_eq!(rects[0].top(), rects[1].top());
            assert!(rects[1].left() > rects[0].left());
            assert_eq!(rects[1].left(), rects[2].left());
            assert!(rects[2].top() >= rects[1].bottom() + CARD_SPACING);
            assert!(rects[2].top() < rects[0].bottom());
            assert!(ui.next_widget_position().y >= rects[0].bottom());
        })
        .drop_without_applying_deltas();
        ctx.run_ui(Default::default(), |ui| {
            card_scope(ui, 2_usize, |ui| {
                assert_eq!(ui.next_auto_id(), moved_id);
            });
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn releasing_the_resize_handle_keeps_a_narrow_window_single_column() {
        use egui::{Event, Modifiers, PointerButton, RawInput, Window};

        let ctx = Context::default();
        let screen_rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0));
        let frame = |events| {
            let mut window_rect = Rect::NOTHING;
            let mut columns = 0;
            ctx.run_ui(
                RawInput {
                    screen_rect: Some(screen_rect),
                    events,
                    ..Default::default()
                },
                |root| {
                    window_rect = Window::new("Trainer")
                        .default_pos(pos2(40.0, 40.0))
                        .default_size(vec2(760.0, 450.0))
                        .min_width(400.0)
                        .show(root.ctx(), |ui| {
                            ScrollArea::vertical()
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    let cards = [0, 1];
                                    columns = column_count(ui, cards.len());
                                    let draw = |ui: &mut Ui, card| {
                                        // Overflow near the breakpoint, but use a compact
                                        // row during the minimum-width sizing pass.
                                        let width = if card == 0 && ui.available_width() > 500.0 {
                                            710.0
                                        } else {
                                            220.0
                                        };
                                        ui.allocate_space(vec2(width, 32.0));
                                    };
                                    if columns == 1 {
                                        for card in cards {
                                            card_scope(ui, card, |ui| draw(ui, card));
                                        }
                                    } else {
                                        show(ui, columns, &cards, draw);
                                    }
                                });
                        })
                        .expect("trainer window is visible")
                        .response
                        .rect;
                },
            )
            .drop_without_applying_deltas();
            (window_rect, columns)
        };

        frame(vec![]);
        let (initial, columns) = frame(vec![]);
        assert_eq!(columns, 2);
        let start = initial.right_bottom() - vec2(2.0, 2.0);
        let drag_width = 200.0;
        let end = start - vec2(drag_width, 0.0);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(vec![Event::PointerMoved(start)]);
        frame(vec![button(start, true)]);
        let (_, dragging) = frame(vec![Event::PointerMoved(end)]);
        assert_eq!(dragging, 1);
        let (_, released) = frame(vec![button(end, false)]);
        let (settled, columns) = frame(vec![]);
        assert_eq!((released, columns), (1, 1));
        assert!((settled.width() - (initial.width() - drag_width)).abs() <= 4.0);
    }

    #[test]
    fn scrolled_columns_show_cards_through_the_bottom_of_the_viewport() {
        let ctx = Context::default();
        ctx.run_ui(Default::default(), |ui| {
            ui.set_max_width(760.0);
            let scroll = ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(260.0)
                .vertical_scroll_offset(110.0)
                .show(ui, |ui| {
                    let viewport = ui.clip_rect();
                    let mut visible_lower_cards = 0;
                    let cards = core::array::from_fn::<_, 14, _>(|i| i);
                    show(ui, 2, &cards, |ui, card| {
                        let rect = ui.allocate_space(vec2(20.0, 64.0)).1;
                        let probe = rect.left_center() + vec2(5.0, 0.0);
                        if viewport.contains(probe) && probe.y > viewport.center().y {
                            assert!(
                                ui.clip_rect().contains(probe),
                                "visible card {card} at {probe:?} was clipped by {:?}",
                                ui.clip_rect(),
                            );
                            assert!(ui.clip_rect().bottom() <= viewport.bottom());
                            visible_lower_cards += 1;
                        }
                    });
                    assert!(visible_lower_cards >= 2);
                });
            assert!(scroll.state.clamped_offset().y > 0.0);
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn an_oversized_card_does_not_widen_other_cards() {
        use egui::{Event, Modifiers, MouseWheelSource, MouseWheelUnit, RawInput, TouchPhase};

        let ctx = Context::default();
        ctx.set_fonts(FontDefinitions::empty());
        let frame = |events| {
            let mut first = Rect::NOTHING;
            ctx.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.set_max_width(760.0);
                    let width = ui.available_width();
                    let mut clips = [Rect::NOTHING; 3];
                    let mut widths = [0.0; 3];
                    show(ui, 2, &[0, 1, 2], |ui, card| {
                        clips[card] = ui.clip_rect();
                        widths[card] = ui.available_width();
                        let size = Vec2::new(if card == 0 { 500.0 } else { 20.0 }, 20.0);
                        let rect = ui.allocate_space(size).1;
                        if card == 0 {
                            first = rect;
                        }
                    });
                    assert_eq!(ui.min_rect().width(), width);
                    assert!(clips[0].right() < clips[1].left());
                    assert_eq!(clips[0], clips[2]);
                    assert_eq!(widths[0], widths[2]);
                },
            )
            .drop_without_applying_deltas();
            first
        };
        let first = frame(vec![]);
        frame(vec![
            Event::PointerMoved(first.left_center() + vec2(20.0, 0.0)),
            Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: vec2(-80.0, 0.0),
                phase: TouchPhase::Move,
                source: MouseWheelSource::Wheel,
                modifiers: Modifiers::NONE,
            },
        ]);
        assert_eq!(frame(vec![]).left(), first.left());
    }
}
