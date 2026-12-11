use std::collections::VecDeque;
use std::time::{Duration, Instant};

use egui::{
    Align2, Color32, Context, FontFamily, FontId, LayerId, Pos2, Rect, RichText, Sense, Shape,
    Slider, Stroke, StrokeKind, Ui, Vec2, epaint::PathShape,
};
use egui_plot::{HLine, Legend, Line, Plot, Points};

use super::CategoryTab::Stats;
use super::theme::{Palette, TrainerSlider};
use crate::config::{
    DisplaySettings, HudCorner, MAX_RADAR_RANGE, MIN_RADAR_RANGE, PerfChartMode, RadarOrientation,
};
use crate::{Phase, Snapshot};

const FRAME_HISTORY_CAP: usize = 3_600; // ~60s at 60 FPS, ~45s at 80 FPS
const SERIES_HISTORY_CAP: usize = FRAME_HISTORY_CAP;
const TRAIL_CAP: usize = 160;
const DPS_WINDOW: Duration = Duration::from_secs(2);
const FPS_DISPLAY_INTERVAL: Duration = Duration::from_millis(350);
const MIN_CHART_HEIGHT: f32 = 60.0;
const MAX_CHART_HEIGHT: f32 = 360.0;
const DEFAULT_CHART_SCALE: f32 = 1.0;
const CHART_KEYS: [&str; 5] = ["performance", "ap_ip", "rank", "dps", "hp"];

fn chart_scale_id(ui: &Ui) -> egui::Id {
    ui.make_persistent_id("re4r_stats_chart_height_scale")
}

fn chart_override_id(ui: &Ui, chart_key: &str) -> egui::Id {
    ui.make_persistent_id(("re4r_stats_chart_height", chart_key))
}

#[derive(Clone, Copy)]
struct PlotSample {
    seconds: f64,
    values: [Option<f32>; 6],
    break_before: bool,
}

pub(super) struct TelemetryHistory {
    pub(super) paused: bool,
    pub(super) perf_smooth: bool,
    last_frame_at: Option<Instant>,
    frame_times_ms: VecDeque<f32>,
    damage_events: VecDeque<(Instant, u64)>,
    last_total_damage: u64,
    peak_dps: f32,
    session_start: Instant,
    plot_frames: VecDeque<PlotSample>,
    plot_game: VecDeque<PlotSample>,
    plot_generation: u64,
    frame_gap: bool,
    game_gap: bool,
    start_kills: Option<i32>,
    start_damage: u64,
    trail_points: VecDeque<[f32; 2]>,
    last_fps_display_at: Option<Instant>,
    cached_display_fps: (f32, f32, f32, f32),
    ema_stage1_ms: Option<f32>,
    ema_frame_ms: Option<f32>,
}

impl Default for TelemetryHistory {
    fn default() -> Self {
        Self {
            paused: false,
            perf_smooth: true,
            last_frame_at: None,
            frame_times_ms: VecDeque::with_capacity(FRAME_HISTORY_CAP),
            damage_events: VecDeque::with_capacity(64),
            last_total_damage: 0,
            peak_dps: 0.0,
            session_start: Instant::now(),
            plot_frames: VecDeque::with_capacity(FRAME_HISTORY_CAP),
            plot_game: VecDeque::with_capacity(SERIES_HISTORY_CAP),
            plot_generation: 0,
            frame_gap: false,
            game_gap: false,
            start_kills: None,
            start_damage: 0,
            trail_points: VecDeque::with_capacity(TRAIL_CAP),
            last_fps_display_at: None,
            cached_display_fps: (0.0, 0.0, 0.0, 0.0),
            ema_stage1_ms: None,
            ema_frame_ms: None,
        }
    }
}

impl TelemetryHistory {
    pub(super) fn reset(&mut self, snapshot: Snapshot) {
        self.frame_times_ms.clear();
        self.damage_events.clear();
        self.trail_points.clear();
        self.peak_dps = 0.0;
        self.session_start = Instant::now();
        self.plot_frames.clear();
        self.plot_game.clear();
        self.plot_generation = self.plot_generation.wrapping_add(1);
        self.frame_gap = false;
        self.game_gap = false;
        self.start_kills = snapshot.kill_count;
        self.start_damage = snapshot.total_damage_dealt;
        self.last_total_damage = snapshot.total_damage_dealt;
        self.last_fps_display_at = None;
        self.cached_display_fps = (0.0, 0.0, 0.0, 0.0);
        self.ema_stage1_ms = None;
        self.ema_frame_ms = None;
    }

    pub(super) fn record_frame(&mut self, snapshot: Snapshot) {
        self.record_at(snapshot, Instant::now());
    }

    fn record_at(&mut self, snapshot: Snapshot, now: Instant) {
        let dt_secs = self
            .last_frame_at
            .map_or(0.016, |prev| now.duration_since(prev).as_secs_f32())
            .clamp(0.0005, 0.5);
        self.last_frame_at = Some(now);

        if self.paused {
            self.frame_gap = true;
            self.game_gap = true;
            return;
        }

        // 1. Frame time (ms) & instantaneous / 2-stage EMA-smoothed FPS
        let raw_ms = dt_secs * 1000.0;
        push_ring(&mut self.frame_times_ms, raw_ms, FRAME_HISTORY_CAP);
        let break_before = std::mem::take(&mut self.frame_gap);
        let (stage1_ms, ema_ms) = if break_before {
            (raw_ms, raw_ms)
        } else if let (Some(p1), Some(p2)) = (self.ema_stage1_ms, self.ema_frame_ms) {
            // Two-stage causal EMA (tau = 0.14s per stage): C1-smooth rounded peaks, zero wriggling.
            let alpha = 1.0 - (-dt_secs / 0.14).exp();
            let s1 = p1 + (raw_ms - p1) * alpha;
            let s2 = p2 + (s1 - p2) * alpha;
            (s1, s2)
        } else {
            (raw_ms, raw_ms)
        };
        self.ema_stage1_ms = Some(stage1_ms);
        self.ema_frame_ms = Some(ema_ms);
        if self
            .last_fps_display_at
            .is_none_or(|prev| now.saturating_duration_since(prev) >= FPS_DISPLAY_INTERVAL)
        {
            self.last_fps_display_at = Some(now);
            self.cached_display_fps = self.windowed_fps_stats();
        }
        let seconds = now
            .saturating_duration_since(self.session_start)
            .as_secs_f64();
        push_ring(
            &mut self.plot_frames,
            PlotSample {
                seconds,
                values: [
                    Some(raw_ms),
                    Some((1.0 / dt_secs).clamp(0.0, 999.0)),
                    Some(ema_ms),
                    Some((1000.0 / ema_ms).clamp(0.0, 999.0)),
                    None,
                    None,
                ],
                break_before,
            },
            FRAME_HISTORY_CAP,
        );

        if snapshot.phase != Phase::Ready {
            self.game_gap = true;
            return;
        }

        if self.start_kills.is_none() {
            self.start_kills = snapshot.kill_count;
            self.start_damage = snapshot.total_damage_dealt;
            self.last_total_damage = snapshot.total_damage_dealt;
        }

        // 2. Rolling damage events for live DPS
        if snapshot.total_damage_dealt > self.last_total_damage {
            let delta = snapshot.total_damage_dealt - self.last_total_damage;
            self.damage_events.push_back((now, delta));
        }
        self.last_total_damage = snapshot.total_damage_dealt;
        while let Some(&(ts, _)) = self.damage_events.front() {
            if now.duration_since(ts) > DPS_WINDOW {
                self.damage_events.pop_front();
            } else {
                break;
            }
        }
        let current_dps = self.current_dps();
        if current_dps > self.peak_dps {
            self.peak_dps = current_dps;
        }

        // 3. Movement trail (push only when moved > 0.35m)
        if let Some([px, _, pz]) = snapshot.player_pos {
            let should_push = self.trail_points.back().is_none_or(|&[lx, lz]| {
                let dx = px - lx;
                let dz = pz - lz;
                (dx * dx + dz * dz) > (0.35 * 0.35)
            });
            if should_push {
                push_ring(&mut self.trail_points, [px, pz], TRAIL_CAP);
            }
        }

        // 4. Per-frame gameplay series sampling (matches FPS chart scroll smoothness)
        let hp = snapshot
            .health
            .filter(|hp| hp.maximum > 0)
            .map(|hp| (hp.current as f32 / hp.maximum as f32).clamp(0.0, 1.0) * 100.0);
        push_ring(
            &mut self.plot_game,
            PlotSample {
                seconds,
                values: [
                    snapshot.rank_action_point,
                    snapshot.rank_item_point,
                    snapshot.game_rank.map(|rank| rank as f32),
                    Some(current_dps),
                    hp,
                    None,
                ],
                break_before: std::mem::take(&mut self.game_gap),
            },
            SERIES_HISTORY_CAP,
        );
    }

    pub(super) fn current_dps(&self) -> f32 {
        let sum: u64 = self.damage_events.iter().map(|&(_, dmg)| dmg).sum();
        sum as f32 / DPS_WINDOW.as_secs_f32()
    }

    pub(super) fn fps_stats(&self) -> (f32, f32, f32, f32) {
        if self.frame_times_ms.is_empty() {
            return (0.0, 0.0, 0.0, 0.0);
        }
        let latest_ms = *self.frame_times_ms.back().unwrap_or(&16.67);
        let latest_fps = if latest_ms > 0.01 {
            1000.0 / latest_ms
        } else {
            0.0
        };
        let avg_ms = self.frame_times_ms.iter().sum::<f32>() / self.frame_times_ms.len() as f32;
        let avg_fps = if avg_ms > 0.01 { 1000.0 / avg_ms } else { 0.0 };

        let mut sorted: Vec<f32> = self.frame_times_ms.iter().copied().collect();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let p99_idx = ((sorted.len() as f32 * 0.99).floor() as usize).min(sorted.len() - 1);
        let low_1pct_ms = sorted[p99_idx];
        let low_1pct_fps = if low_1pct_ms > 0.01 {
            1000.0 / low_1pct_ms
        } else {
            0.0
        };
        (latest_fps, avg_fps, low_1pct_fps, latest_ms)
    }

    /// Smoothed FPS/frame-time snapshot for readable text badges & Mini-HUD.
    pub(super) fn display_fps_stats(&self) -> (f32, f32, f32, f32) {
        if self.last_fps_display_at.is_some() {
            self.cached_display_fps
        } else {
            self.fps_stats()
        }
    }

    fn windowed_fps_stats(&self) -> (f32, f32, f32, f32) {
        let (_, avg_fps, low_1pct, _) = self.fps_stats();
        if self.frame_times_ms.is_empty() {
            return (0.0, 0.0, 0.0, 0.0);
        }
        let target_ms = FPS_DISPLAY_INTERVAL.as_secs_f32() * 1000.0;
        let mut sum_ms = 0.0_f32;
        let mut count = 0_usize;
        for &ms in self.frame_times_ms.iter().rev() {
            sum_ms += ms;
            count += 1;
            if sum_ms >= target_ms {
                break;
            }
        }
        let recent_ms = sum_ms / count.max(1) as f32;
        let recent_fps = if recent_ms > 0.01 {
            1000.0 / recent_ms
        } else {
            0.0
        };
        (recent_fps, avg_fps, low_1pct, recent_ms)
    }

    fn session_kills_per_min(&self, snapshot: Snapshot) -> (i32, f32) {
        let kills = match (snapshot.kill_count, self.start_kills) {
            (Some(cur), Some(start)) => (cur - start).max(0),
            _ => 0,
        };
        let mins = (self.session_start.elapsed().as_secs_f32() / 60.0).max(0.05);
        (kills, kills as f32 / mins)
    }
}

fn push_ring<T>(buf: &mut VecDeque<T>, value: T, cap: usize) {
    if buf.len() >= cap {
        buf.pop_front();
    }
    buf.push_back(value);
}

fn plot_segments(samples: &VecDeque<PlotSample>, index: usize) -> Vec<Vec<[f64; 2]>> {
    let mut segments = Vec::new();
    let mut current = Vec::new();
    for sample in samples {
        let value = sample.values[index].filter(|value| value.is_finite());
        if (sample.break_before || value.is_none()) && !current.is_empty() {
            segments.push(std::mem::take(&mut current));
        }
        if let Some(value) = value {
            current.push([sample.seconds, f64::from(value)]);
        }
    }
    if !current.is_empty() {
        segments.push(current);
    }
    segments
}

#[allow(clippy::too_many_arguments)]
fn interactive_plot(
    ui: &mut Ui,
    id: (&str, u64),
    samples: &VecDeque<PlotSample>,
    series: &[(usize, &str, Color32)],
    height: f32,
    reference: Option<f64>,
    range: Option<(f64, f64)>,
) {
    let scale = ui
        .ctx()
        .data_mut(|d| d.get_persisted::<f32>(chart_scale_id(ui)))
        .unwrap_or(DEFAULT_CHART_SCALE);
    let override_id = chart_override_id(ui, id.0);
    let override_h = ui.ctx().data_mut(|d| d.get_persisted::<f32>(override_id));
    let effective_height = override_h
        .unwrap_or(height * scale)
        .clamp(MIN_CHART_HEIGHT, MAX_CHART_HEIGHT);

    let allow_zoom = ui.input(|i| i.modifiers.ctrl);
    let reference_color = Palette::for_ui(ui).amber;
    let mut plot = Plot::new(id)
        .height(effective_height)
        .x_axis_label("Seconds since reset")
        .allow_scroll(false)
        .allow_zoom(allow_zoom);
    if series.len() > 1 {
        plot = plot.legend(Legend::default());
    }
    if let Some((min, max)) = range {
        plot = plot.include_y(min).include_y(max);
    }
    plot.show(ui, |plot_ui| {
        if let Some(y) = reference {
            plot_ui.hline(HLine::new("Reference", y).color(reference_color));
        }
        for &(index, name, color) in series {
            for points in plot_segments(samples, index) {
                if points.len() == 1 {
                    plot_ui.points(Points::new(name, points).color(color).radius(2.0));
                } else {
                    plot_ui.line(Line::new(name, points).color(color).width(1.75));
                }
            }
        }
    });

    let (handle_rect, handle) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), 6.0),
        Sense::click_and_drag(),
    );
    if handle.dragged() {
        let next =
            (effective_height + handle.drag_delta().y).clamp(MIN_CHART_HEIGHT, MAX_CHART_HEIGHT);
        ui.ctx().data_mut(|d| d.insert_persisted(override_id, next));
    }
    if handle.double_clicked() {
        ui.ctx().data_mut(|d| d.remove::<f32>(override_id));
    }
    if ui.is_rect_visible(handle_rect) {
        let active = handle.hovered() || handle.dragged();
        let line_color = if active {
            Color32::from_rgb(130, 195, 240)
        } else if override_h.is_some() {
            Color32::from_rgb(95, 130, 160)
        } else {
            Color32::from_rgb(55, 62, 74)
        };
        let cx = handle_rect.center().x;
        let cy = handle_rect.center().y;
        let half_w = if active { 26.0 } else { 16.0 };
        ui.painter().line_segment(
            [Pos2::new(cx - half_w, cy), Pos2::new(cx + half_w, cy)],
            Stroke::new(if active { 2.0 } else { 1.2 }, line_color),
        );
    }
    handle
        .on_hover_cursor(egui::CursorIcon::ResizeVertical)
        .on_hover_text(format!(
            "Height: {effective_height:.0} px\nDrag to resize · Double-click to reset"
        ));
}

fn hud_plot(
    ctx: &Context,
    rect: Rect,
    id: (&str, u64),
    samples: &VecDeque<PlotSample>,
    index: usize,
    color: Color32,
    interactive: bool,
) {
    egui::Area::new(egui::Id::unique(id))
        .order(egui::Order::Background)
        .fixed_pos(rect.min)
        .interactable(interactive)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            Plot::new(id)
                .min_size(Vec2::ZERO)
                .width(rect.width())
                .height(rect.height())
                .show_axes(false)
                .show_grid(false)
                .show_background(false)
                .show_crosshair(interactive)
                .allow_drag(interactive)
                .allow_zoom(interactive)
                .allow_scroll(interactive)
                .allow_boxed_zoom(interactive)
                .allow_double_click_reset(interactive)
                .show(ui, |plot_ui| {
                    for points in plot_segments(samples, index) {
                        if points.len() == 1 {
                            plot_ui.points(Points::new(id.0, points).color(color).radius(2.0));
                        } else {
                            plot_ui.line(Line::new(id.0, points).color(color));
                        }
                    }
                });
        });
}

pub(super) fn draw_stats_tab(
    ui: &mut Ui,
    history: &mut TelemetryHistory,
    display: &mut DisplaySettings,
    saved_waypoint: Option<[f32; 3]>,
    snapshot: Snapshot,
) {
    let palette = Palette::for_ui(ui);
    // Controls & Mini-HUD bar
    Stats.card(ui, "TELEMETRY & MINI-HUD", |ui| {
        ui.horizontal_wrapped(|ui| {
            let pause_label = if history.paused { "Resume" } else { "Pause" };
            if ui.button(pause_label).clicked() {
                history.paused = !history.paused;
            }
            if ui.button("Reset history").clicked() {
                history.reset(snapshot);
            }
            if ui.button("Follow latest").clicked() {
                history.plot_generation = history.plot_generation.wrapping_add(1);
            }
            ui.separator();
            ui.label("Mini-HUD:");
            ui.checkbox(&mut display.hud_fps, "FPS");
            ui.checkbox(&mut display.hud_da, "DA");
            ui.checkbox(&mut display.hud_dps, "DPS");
            ui.checkbox(&mut display.hud_radar, "Radar");
        });

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label("HUD corner:");
            for (corner, label) in [
                (HudCorner::TopLeft, "Top-Left"),
                (HudCorner::TopRight, "Top-Right"),
                (HudCorner::BottomLeft, "Bottom-Left"),
                (HudCorner::BottomRight, "Bottom-Right"),
            ] {
                if ui
                    .selectable_label(display.hud_corner == corner, label)
                    .clicked()
                {
                    display.hud_corner = corner;
                }
            }
            ui.separator();
            ui.label("Radar range");
            ui.add(
                Slider::new(&mut display.radar_range, MIN_RADAR_RANGE..=MAX_RADAR_RANGE)
                    .step_by(5.0)
                    .fixed_decimals(0)
                    .suffix("m")
                    .themed(),
            );
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Chart height");
            let scale_id = chart_scale_id(ui);
            let mut scale = ui
                .ctx()
                .data_mut(|d| d.get_persisted::<f32>(scale_id))
                .unwrap_or(DEFAULT_CHART_SCALE);
            let slider = ui.add(
                Slider::new(&mut scale, 0.6..=2.4)
                    .step_by(0.1)
                    .fixed_decimals(1)
                    .suffix("x")
                    .themed(),
            );
            if slider.changed() {
                ui.ctx().data_mut(|d| d.insert_persisted(scale_id, scale));
            }
            let has_override = ui.ctx().data_mut(|d| {
                CHART_KEYS
                    .iter()
                    .any(|key| d.get_persisted::<f32>(chart_override_id(ui, key)).is_some())
            });
            if ((scale - DEFAULT_CHART_SCALE).abs() > 0.01 || has_override)
                && ui.small_button("Reset").clicked()
            {
                ui.ctx().data_mut(|d| {
                    d.insert_persisted(scale_id, DEFAULT_CHART_SCALE);
                    for key in CHART_KEYS {
                        d.remove::<f32>(chart_override_id(ui, key));
                    }
                });
            }
        });
    });

    ui.add_space(6.0);

    // 1. Performance (FPS & Frame Time)
    Stats.card(ui, "PERFORMANCE (FPS & FRAME TIME)", |ui| {
        let (fps, avg_fps, low_1pct, latest_ms) = history.display_fps_stats();
        ui.horizontal_wrapped(|ui| {
            metric_badge(ui, "FPS", &format!("{fps:.0}"), palette.green);
            metric_badge(ui, "Avg", &format!("{avg_fps:.0}"), palette.cyan);
            metric_badge(
                ui,
                "1% Low",
                &format!("{low_1pct:.0}"),
                if low_1pct < 45.0 {
                    palette.red
                } else {
                    palette.amber
                },
            );
            metric_badge(ui, "Frame", &format!("{latest_ms:.1} ms"), palette.muted);
            ui.separator();
            if ui
                .selectable_label(display.perf_chart_mode == PerfChartMode::Fps, "FPS")
                .clicked()
            {
                display.perf_chart_mode = PerfChartMode::Fps;
            }
            if ui
                .selectable_label(
                    display.perf_chart_mode == PerfChartMode::FrameTimeMs,
                    "Frame Time",
                )
                .clicked()
            {
                display.perf_chart_mode = PerfChartMode::FrameTimeMs;
            }
            ui.checkbox(&mut history.perf_smooth, "Smooth");
        });
        ui.add_space(4.0);

        let (index, name, reference) = match (display.perf_chart_mode, history.perf_smooth) {
            (PerfChartMode::Fps, false) => (1, "FPS", 60.0),
            (PerfChartMode::Fps, true) => (3, "FPS", 60.0),
            (PerfChartMode::FrameTimeMs, false) => (0, "Frame time (ms)", 16.67),
            (PerfChartMode::FrameTimeMs, true) => (2, "Frame time (ms)", 16.67),
        };
        interactive_plot(
            ui,
            ("performance", history.plot_generation),
            &history.plot_frames,
            &[(index, name, palette.green)],
            120.0,
            Some(reference),
            None,
        );
    });

    ui.add_space(6.0);

    // 2. Dynamic Difficulty (DA / Game Rank)
    Stats.card(ui, "DYNAMIC DIFFICULTY (DA / GAME RANK)", |ui| {
        ui.horizontal_wrapped(|ui| {
            let rank_str = snapshot
                .game_rank
                .map_or_else(|| "—".to_string(), |r| format!("{r} / 11"));
            let ap_str = snapshot
                .rank_action_point
                .map_or_else(|| "—".to_string(), |v| format!("{v:.0}"));
            let ip_str = snapshot
                .rank_item_point
                .map_or_else(|| "—".to_string(), |v| format!("{v:.0}"));
            metric_badge(ui, "Rank", &rank_str, palette.orange);
            metric_badge(ui, "ActionPoint", &ap_str, palette.green);
            metric_badge(ui, "ItemPoint", &ip_str, palette.amber);
        });
        ui.add_space(4.0);

        ui.label("AP / IP");
        interactive_plot(
            ui,
            ("ap_ip", history.plot_generation),
            &history.plot_game,
            &[(0, "AP", palette.green), (1, "IP", palette.amber)],
            120.0,
            None,
            None,
        );
        ui.label("Rank (0–11)");
        interactive_plot(
            ui,
            ("rank", history.plot_generation),
            &history.plot_game,
            &[(2, "Rank", palette.orange)],
            100.0,
            None,
            Some((0.0, 11.0)),
        );
    });

    ui.add_space(6.0);

    // 3. Combat & Survival (DPS & Player HP)
    Stats.card(ui, "COMBAT & SURVIVAL (DPS & HP)", |ui| {
        let live_dps = history.current_dps();
        let session_dmg = snapshot
            .total_damage_dealt
            .saturating_sub(history.start_damage);
        let (session_kills, kpm) = history.session_kills_per_min(snapshot);
        ui.horizontal_wrapped(|ui| {
            metric_badge(ui, "DPS", &format!("{live_dps:.0}"), palette.orange);
            metric_badge(
                ui,
                "Peak DPS",
                &format!("{:.0}", history.peak_dps),
                palette.amber,
            );
            metric_badge(
                ui,
                "Max Hit",
                &format!("{}", snapshot.max_hit_damage),
                palette.red,
            );
            metric_badge(ui, "Session Dmg", &format!("{session_dmg}"), palette.muted);
            metric_badge(
                ui,
                "Kills",
                &format!("{session_kills} ({kpm:.1}/m)"),
                palette.green,
            );
        });
        ui.add_space(4.0);

        interactive_plot(
            ui,
            ("dps", history.plot_generation),
            &history.plot_game,
            &[(3, "DPS", palette.orange)],
            110.0,
            None,
            None,
        );
        ui.add_space(4.0);
        interactive_plot(
            ui,
            ("hp", history.plot_generation),
            &history.plot_game,
            &[(4, "HP %", palette.green)],
            110.0,
            Some(25.0),
            Some((0.0, 100.0)),
        );
    });

    ui.add_space(6.0);

    // 4. 2D Tactical Radar & Movement Trail
    Stats.card(ui, "2D TACTICAL RADAR & MOVEMENT TRAIL", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!(
                    "Range: {:.0}m  |  Active enemies: {}  |  Trail pts: {}",
                    display.radar_range,
                    snapshot.active_enemy_count,
                    history.trail_points.len()
                ))
                .small()
                .color(palette.muted),
            );
            ui.separator();
            if ui
                .selectable_label(
                    display.radar_orientation == RadarOrientation::Rotate,
                    "Rotate (Player-Up)",
                )
                .clicked()
            {
                display.radar_orientation = RadarOrientation::Rotate;
            }
            if ui
                .selectable_label(
                    display.radar_orientation == RadarOrientation::NorthUp,
                    "Fixed (North-Up)",
                )
                .clicked()
            {
                display.radar_orientation = RadarOrientation::NorthUp;
            }
        });
        ui.add_space(4.0);
        let legend = [
            (
                LegendIcon::Dot,
                Color32::from_rgb(120, 240, 210),
                "Player & View Cone",
            ),
            (
                LegendIcon::Line,
                Color32::from_rgb(95, 195, 225),
                "Movement Trail",
            ),
            (
                LegendIcon::Dot,
                Color32::from_rgb(245, 105, 105),
                "Enemy (HP color)",
            ),
            (
                LegendIcon::Ring,
                Color32::from_rgb(250, 215, 90),
                "Waypoint",
            ),
            (
                LegendIcon::Ring,
                Color32::from_rgb(135, 235, 255),
                "Studio Light",
            ),
        ];
        let available = ui.available_width().max(0.0);
        let spacing = ui.spacing().item_spacing.x;
        let font = egui::TextStyle::Small.resolve(ui.style());
        let legend_width = legend
            .iter()
            .map(|(_, color, label)| {
                LEGEND_ICON_SIZE
                    + spacing
                    + ui.painter()
                        .layout_no_wrap((*label).into(), font.clone(), *color)
                        .size()
                        .x
            })
            .fold(0.0, f32::max)
            .ceil();
        let gap = spacing * 3.0 + 8.0;
        let radar_room = available - legend_width - gap;
        let draw_radar = |ui: &mut Ui, side| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
            paint_radar(
                ui.painter(),
                rect,
                snapshot,
                &history.trail_points,
                saved_waypoint,
                display.radar_range,
                display.radar_orientation,
            );
        };
        let draw_legend = |ui: &mut Ui| {
            ui.label(RichText::new("Legend").strong().small());
            for (icon, color, label) in legend {
                draw_legend_item(ui, icon, color, label);
            }
        };
        if radar_room >= 120.0 {
            let side = radar_room.min(230.0);
            ui.horizontal(|ui| {
                ui.add_space((radar_room - side) * 0.5);
                draw_radar(ui, side);
                ui.add_space(8.0);
                ui.vertical(draw_legend);
            });
        } else {
            ui.vertical_centered(|ui| {
                draw_radar(ui, available.min(230.0));
                ui.allocate_ui_with_layout(
                    Vec2::new(legend_width.min(available), 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    draw_legend,
                );
            });
        }
    });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_mini_hud(
    ctx: &Context,
    history: &TelemetryHistory,
    display: &DisplaySettings,
    saved_waypoint: Option<[f32; 3]>,
    snapshot: Snapshot,
    width_px: f32,
    height_px: f32,
    effective_ppp: f32,
    window_visible: bool,
    hud_blocked: bool,
) -> Vec<Rect> {
    let mut hit_rects = Vec::new();
    if !display.any_mini_hud_enabled() {
        return hit_rects;
    }
    let painter = ctx.layer_painter(LayerId::background());
    let screen_w = width_px / effective_ppp.max(0.5);
    let screen_h = height_px / effective_ppp.max(0.5);

    let panel_w = 210.0f32;
    let mut panel_h = 12.0f32;
    if display.hud_fps {
        panel_h += 48.0;
    }
    if display.hud_da {
        panel_h += 46.0;
    }
    if display.hud_dps {
        panel_h += 46.0;
    }
    if display.hud_radar {
        panel_h += 126.0;
    }

    let margin = 14.0;
    let origin = match display.hud_corner {
        HudCorner::TopLeft => Pos2::new(margin, margin),
        HudCorner::TopRight => Pos2::new((screen_w - panel_w - margin).max(margin), margin),
        HudCorner::BottomLeft => Pos2::new(margin, (screen_h - panel_h - margin).max(margin)),
        HudCorner::BottomRight => Pos2::new(
            (screen_w - panel_w - margin).max(margin),
            (screen_h - panel_h - margin).max(margin),
        ),
    };

    let panel_rect = Rect::from_min_size(origin, Vec2::new(panel_w, panel_h));
    painter.rect_filled(
        panel_rect,
        7.0,
        Color32::from_rgba_unmultiplied(12, 16, 22, 195),
    );
    painter.rect_stroke(
        panel_rect,
        7.0,
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(95, 165, 185, 145)),
        StrokeKind::Inside,
    );

    let font = FontId::new(11.0, FontFamily::Monospace);
    let mut y = origin.y + 6.0;
    let inner_x = origin.x + 8.0;
    let inner_w = panel_w - 16.0;

    if display.hud_fps {
        let (fps, _, low_1pct, ms) = history.display_fps_stats();
        painter.text(
            Pos2::new(inner_x, y),
            Align2::LEFT_TOP,
            format!("FPS {fps:>3.0} | 1% {low_1pct:>3.0} | {ms:.1}ms"),
            font.clone(),
            Color32::from_rgb(130, 240, 180),
        );
        let spark_rect =
            Rect::from_min_size(Pos2::new(inner_x, y + 15.0), Vec2::new(inner_w, 26.0));

        let index = match (display.perf_chart_mode, history.perf_smooth) {
            (PerfChartMode::Fps, false) => 1,
            (PerfChartMode::Fps, true) => 3,
            (PerfChartMode::FrameTimeMs, false) => 0,
            (PerfChartMode::FrameTimeMs, true) => 2,
        };
        hud_plot(
            ctx,
            spark_rect,
            ("hud_performance", history.plot_generation),
            &history.plot_frames,
            index,
            Color32::from_rgb(110, 230, 175),
            window_visible && !hud_blocked,
        );
        if window_visible {
            hit_rects.push(spark_rect);
        }

        y += 48.0;
    }

    if display.hud_da {
        let rank = snapshot
            .game_rank
            .map_or_else(|| "—".to_string(), |r| r.to_string());
        let ap = snapshot.rank_action_point.unwrap_or(0.0);
        let ip = snapshot.rank_item_point.unwrap_or(0.0);
        painter.text(
            Pos2::new(inner_x, y),
            Align2::LEFT_TOP,
            format!("DA R{rank} | AP {ap:.0} | IP {ip:.0}"),
            font.clone(),
            Color32::from_rgb(245, 200, 110),
        );
        let spark_rect =
            Rect::from_min_size(Pos2::new(inner_x, y + 15.0), Vec2::new(inner_w, 24.0));
        hud_plot(
            ctx,
            spark_rect,
            ("hud_ap", history.plot_generation),
            &history.plot_game,
            0,
            Color32::from_rgb(110, 225, 210),
            window_visible && !hud_blocked,
        );
        if window_visible {
            hit_rects.push(spark_rect);
        }

        y += 46.0;
    }

    if display.hud_dps {
        let dps = history.current_dps();
        painter.text(
            Pos2::new(inner_x, y),
            Align2::LEFT_TOP,
            format!(
                "DPS {dps:>4.0} | Peak {:.0} | Max {}",
                history.peak_dps, snapshot.max_hit_damage
            ),
            font.clone(),
            Color32::from_rgb(250, 150, 115),
        );
        let spark_rect =
            Rect::from_min_size(Pos2::new(inner_x, y + 15.0), Vec2::new(inner_w, 24.0));

        hud_plot(
            ctx,
            spark_rect,
            ("hud_dps", history.plot_generation),
            &history.plot_game,
            3,
            Color32::from_rgb(245, 140, 105),
            window_visible && !hud_blocked,
        );
        if window_visible {
            hit_rects.push(spark_rect);
        }

        y += 46.0;
    }

    if display.hud_radar {
        let radar_size = 114.0;
        let radar_rect = Rect::from_min_size(
            Pos2::new(origin.x + (panel_w - radar_size) * 0.5, y + 4.0),
            Vec2::splat(radar_size),
        );
        paint_radar(
            &painter,
            radar_rect,
            snapshot,
            &history.trail_points,
            saved_waypoint,
            display.radar_range,
            display.radar_orientation,
        );
    }
    hit_rects
}

fn metric_badge(ui: &mut Ui, label: &str, value: &str, color: Color32) {
    let mut job = egui::text::LayoutJob::default();
    let small_font = egui::TextStyle::Small.resolve(ui.style());
    let body_font = egui::TextStyle::Body.resolve(ui.style());
    job.append(
        &format!("{label}: "),
        0.0,
        egui::TextFormat {
            font_id: small_font,
            color: Palette::for_ui(ui).muted,
            valign: egui::Align::Center,
            ..Default::default()
        },
    );
    job.append(
        value,
        0.0,
        egui::TextFormat {
            font_id: body_font,
            color,
            valign: egui::Align::Center,
            ..Default::default()
        },
    );
    ui.label(job);
    ui.add_space(6.0);
}

#[derive(Clone, Copy)]
enum LegendIcon {
    Dot,
    Line,
    Ring,
}

const LEGEND_ICON_SIZE: f32 = 12.0;

fn draw_legend_item(ui: &mut Ui, icon: LegendIcon, color: Color32, label: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(LEGEND_ICON_SIZE), Sense::hover());
        let p = ui.painter();
        let c = rect.center();
        match icon {
            LegendIcon::Dot => p.circle_filled(c, 3.5, color),
            LegendIcon::Line => p.line_segment(
                [
                    Pos2::new(rect.left() + 1.0, c.y),
                    Pos2::new(rect.right() - 1.0, c.y),
                ],
                Stroke::new(2.0, color),
            ),
            LegendIcon::Ring => p.circle_stroke(c, 3.5, Stroke::new(1.5, color)),
        };
        ui.label(RichText::new(label).small());
    });
}

/// Projects a world-space `(dx, dz)` offset relative to the player into
/// radar-screen `(sx, sy)` unit offsets (where `+sx` is right and `-sy` is up).
fn radar_offset_screen(
    dx: f32,
    dz: f32,
    orientation: RadarOrientation,
    camera_yaw: Option<f32>,
) -> (f32, f32) {
    match (orientation, camera_yaw) {
        (RadarOrientation::Rotate, Some(yaw)) => {
            // World forward = (-sin(yaw), -cos(yaw)); world right = (cos(yaw), -sin(yaw)).
            // Screen +X = right, Screen -Y = forward.
            let (s, c) = yaw.sin_cos();
            let right = dx * c - dz * s;
            let forward = -dx * s - dz * c;
            (right, -forward)
        }
        _ => (dx, dz),
    }
}

fn paint_radar(
    painter: &egui::Painter,
    rect: Rect,
    snapshot: Snapshot,
    trail: &VecDeque<[f32; 2]>,
    saved_waypoint: Option<[f32; 3]>,
    range_m: f32,
    orientation: RadarOrientation,
) {
    let center = rect.center();
    let radius = rect.width().min(rect.height()) * 0.48;
    let range = range_m.max(5.0);
    let scale = radius / range;

    // Radar background & rings
    painter.circle_filled(
        center,
        radius,
        Color32::from_rgba_unmultiplied(10, 15, 22, 225),
    );
    for frac in [0.33f32, 0.66, 1.0] {
        painter.circle_stroke(
            center,
            radius * frac,
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(90, 150, 165, 85)),
        );
    }
    painter.line_segment(
        [
            Pos2::new(center.x - radius, center.y),
            Pos2::new(center.x + radius, center.y),
        ],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(80, 120, 135, 50)),
    );
    painter.line_segment(
        [
            Pos2::new(center.x, center.y - radius),
            Pos2::new(center.x, center.y + radius),
        ],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(80, 120, 135, 50)),
    );

    // Compass "N" indicator (world -Z direction) on the outer ring
    let (nx, ny) = radar_offset_screen(0.0, -1.0, orientation, snapshot.camera_yaw);
    let n_pos = Pos2::new(
        center.x + nx * (radius - 7.0),
        center.y + ny * (radius - 7.0),
    );
    painter.text(
        n_pos,
        Align2::CENTER_CENTER,
        "N",
        FontId::new(9.5, FontFamily::Monospace),
        Color32::from_rgba_unmultiplied(185, 210, 225, 190),
    );

    let Some([px, _, pz]) = snapshot.player_pos else {
        painter.text(
            center,
            Align2::CENTER_CENTER,
            "No Player",
            FontId::new(11.0, FontFamily::Proportional),
            Color32::from_rgb(145, 155, 170),
        );
        return;
    };

    let to_radar = |wx: f32, wz: f32| -> Option<Pos2> {
        let (sx, sy) = radar_offset_screen(wx - px, wz - pz, orientation, snapshot.camera_yaw);
        let rx = sx * scale;
        let ry = sy * scale;
        if (rx * rx + ry * ry) <= radius * radius {
            Some(Pos2::new(center.x + rx, center.y + ry))
        } else {
            None
        }
    };

    // Camera view cone
    if let Some(yaw) = snapshot.camera_yaw {
        let (fwd_x, fwd_y) = match orientation {
            RadarOrientation::Rotate => (0.0f32, -1.0f32),
            RadarOrientation::NorthUp => (-yaw.sin(), -yaw.cos()),
        };
        let half_fov = 0.55f32;
        let (s, c) = half_fov.sin_cos();
        let lx = fwd_x * c - fwd_y * s;
        let ly = fwd_x * s + fwd_y * c;
        let rx = fwd_x * c + fwd_y * s;
        let ry = -fwd_x * s + fwd_y * c;
        let cone_len = radius * 0.52;
        painter.add(Shape::Path(PathShape::convex_polygon(
            vec![
                center,
                Pos2::new(center.x + lx * cone_len, center.y + ly * cone_len),
                Pos2::new(center.x + rx * cone_len, center.y + ry * cone_len),
            ],
            Color32::from_rgba_unmultiplied(120, 240, 210, 38),
            Stroke::NONE,
        )));
    }

    // Player movement trail
    if trail.len() >= 2 {
        let mut pts = Vec::with_capacity(trail.len());
        for &[tx, tz] in trail {
            if let Some(pt) = to_radar(tx, tz) {
                pts.push(pt);
            }
        }
        if pts.len() >= 2 {
            painter.add(Shape::line(
                pts,
                Stroke::new(1.5, Color32::from_rgba_unmultiplied(95, 195, 225, 175)),
            ));
        }
    }

    // Waypoint marker
    if let Some([wx, _, wz]) = saved_waypoint
        && let Some(pt) = to_radar(wx, wz)
    {
        painter.circle_stroke(pt, 4.5, Stroke::new(1.5, Color32::from_rgb(250, 215, 90)));
    }

    // Studio Light markers
    for light in snapshot
        .studio_lights
        .iter()
        .take(snapshot.studio_light_count)
    {
        if let Some(pt) = to_radar(light.pos[0], light.pos[2]) {
            painter.circle_filled(pt, 3.0, Color32::from_rgb(135, 235, 255));
        }
    }

    // Enemy dots (colored by HP ratio)
    for enemy in snapshot.esp_enemies.iter().take(snapshot.esp_enemy_count) {
        if let Some(pt) = to_radar(enemy.pos[0], enemy.pos[2]) {
            let ratio = (enemy.current_hp as f32 / enemy.max_hp.max(1) as f32).clamp(0.0, 1.0);
            let col = if ratio > 0.55 {
                Color32::from_rgb(245, 95, 95)
            } else if ratio > 0.25 {
                Color32::from_rgb(245, 185, 85)
            } else {
                Color32::from_rgb(255, 235, 120)
            };
            painter.circle_filled(pt, 3.2, col);
        }
    }

    // Center player dot
    painter.circle_filled(center, 3.8, Color32::from_rgb(120, 245, 210));
    painter.circle_stroke(center, 4.8, Stroke::new(1.0, Color32::BLACK));
}

#[cfg(test)]
mod tests {
    use super::TelemetryHistory;

    #[test]
    fn plots_keep_manual_bounds_until_follow_generation_changes() {
        let ctx = egui::Context::default();
        let mut plot_id = None;
        let render = |generation, plot_id: &mut Option<egui::Id>| {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                *plot_id =
                    Some(ui.make_persistent_id(egui::IdSalt::new(("test_plot", generation))));
                super::interactive_plot(
                    ui,
                    ("test_plot", generation),
                    &Default::default(),
                    &[(0, "empty", egui::Color32::WHITE)],
                    100.0,
                    None,
                    None,
                );
            });
            output.textures_delta.clear();
        };
        render(0, &mut plot_id);
        let id = plot_id.unwrap();
        let mut memory = egui_plot::PlotMemory::load(&ctx, id).unwrap();
        assert!(memory.auto_bounds.x && memory.auto_bounds.y);
        memory.auto_bounds = false.into();
        memory.store(&ctx, id);
        render(0, &mut plot_id);
        assert!(!egui_plot::PlotMemory::load(&ctx, id).unwrap().auto_bounds.x);
        render(1, &mut plot_id);
        assert!(
            egui_plot::PlotMemory::load(&ctx, plot_id.unwrap())
                .unwrap()
                .auto_bounds
                .x
        );
    }

    #[test]
    fn timed_samples_preserve_missing_and_paused_intervals() {
        use std::time::Duration;
        let mut h = TelemetryHistory::default();
        let start = h.session_start;
        let mut snapshot = crate::Snapshot {
            phase: crate::Phase::Ready,
            rank_action_point: Some(100.0),
            rank_item_point: Some(50.0),
            game_rank: Some(7),
            health: Some(crate::game::Meter {
                current: 25,
                maximum: 100,
            }),
            ..Default::default()
        };
        for tick in 1..=5 {
            h.record_at(snapshot, start + Duration::from_millis(tick * 100));
        }
        snapshot.rank_action_point = None;
        for tick in 6..=8 {
            h.record_at(snapshot, start + Duration::from_millis(tick * 100));
        }
        snapshot.rank_action_point = Some(200.0);
        for tick in 9..=11 {
            h.record_at(snapshot, start + Duration::from_millis(tick * 100));
        }
        let segments = super::plot_segments(&h.plot_game, 0);
        assert_eq!(segments.len(), 2);
        assert_eq!(segments[0][0][1], 100.0);
        assert_eq!(segments[1][0][1], 200.0);
        assert!(segments[1][0][0] > segments[0][0][0]);
        assert!(h.plot_game.iter().all(|sample| {
            sample.values[1] == Some(50.0)
                && sample.values[2] == Some(7.0)
                && sample.values[3] == Some(0.0)
                && sample.values[4] == Some(25.0)
        }));
        assert_eq!(
            h.frame_times_ms.iter().copied().collect::<Vec<_>>(),
            h.plot_frames
                .iter()
                .filter_map(|s| s.values[0])
                .collect::<Vec<_>>()
        );
        h.paused = true;
        let frame_count = h.plot_frames.len();
        h.record_at(snapshot, start + Duration::from_secs(5));
        assert_eq!(h.plot_frames.len(), frame_count);
        h.paused = false;
        h.record_at(snapshot, start + Duration::from_millis(5100));
        assert!(h.plot_frames.back().unwrap().break_before);
        assert!(h.plot_frames.back().unwrap().seconds >= 5.1);
        assert!(
            h.plot_frames
                .iter()
                .zip(h.plot_frames.iter().skip(1))
                .all(|(a, b)| a.seconds <= b.seconds)
        );
        for tick in 52..(super::FRAME_HISTORY_CAP as u64 + 100) {
            h.record_at(snapshot, start + Duration::from_millis(tick * 100));
        }
        assert_eq!(h.plot_frames.len(), super::FRAME_HISTORY_CAP);
        assert_eq!(h.plot_game.len(), super::SERIES_HISTORY_CAP);
        let generation = h.plot_generation;
        h.reset(snapshot);
        assert!(h.plot_frames.is_empty() && h.plot_game.is_empty());
        assert_ne!(h.plot_generation, generation);
    }

    #[test]
    fn plot_segments_handle_empty_single_and_non_finite_data() {
        use std::collections::VecDeque;
        let mut data = VecDeque::new();
        assert!(super::plot_segments(&data, 0).is_empty());
        data.push_back(super::PlotSample {
            seconds: 1.0,
            values: [Some(f32::MAX), None, None, None, None, None],
            break_before: false,
        });
        data.push_back(super::PlotSample {
            seconds: 2.0,
            values: [Some(f32::NAN), None, None, None, None, None],
            break_before: false,
        });
        data.push_back(super::PlotSample {
            seconds: 3.0,
            values: [Some(-1.0), None, None, None, None, None],
            break_before: false,
        });
        assert_eq!(
            super::plot_segments(&data, 0)
                .iter()
                .map(Vec::len)
                .collect::<Vec<_>>(),
            vec![1, 1]
        );
    }

    #[test]
    fn fps_stats_computes_avg_and_one_percent_low() {
        let mut h = TelemetryHistory::default();
        for _ in 0..99 {
            super::push_ring(&mut h.frame_times_ms, 10.0, super::FRAME_HISTORY_CAP);
        }
        super::push_ring(&mut h.frame_times_ms, 50.0, super::FRAME_HISTORY_CAP);
        let (latest, avg, low_1pct, latest_ms) = h.fps_stats();
        assert!((latest_ms - 50.0).abs() < 0.01);
        assert!((latest - 20.0).abs() < 0.1);
        assert!(avg > 90.0 && avg < 100.0);
        assert!((low_1pct - 20.0).abs() < 0.5);
    }

    #[test]
    fn radar_rotate_mode_places_forward_up_and_right_to_right() {
        use crate::config::RadarOrientation;
        let yaw = std::f32::consts::FRAC_PI_2; // facing world -X
        let (fx, fy) = super::radar_offset_screen(-10.0, 0.0, RadarOrientation::Rotate, Some(yaw));
        assert!(fx.abs() < 1e-4 && (fy + 10.0).abs() < 1e-4);

        let (rx, ry) = super::radar_offset_screen(0.0, -10.0, RadarOrientation::Rotate, Some(yaw));
        assert!((rx - 10.0).abs() < 1e-4 && ry.abs() < 1e-4);
    }
}
