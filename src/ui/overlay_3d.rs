use egui::{
    Align2, Color32, Context, CornerRadius, CursorIcon, FontFamily, FontId, LayerId, Order, Pos2,
    Rect, Stroke, StrokeKind, Vec2, epaint::PathShape,
};

use crate::Snapshot;
use crate::game::{
    AimRaycast, DEBUG_LIGHT_TAG_BACKLIGHT, DEBUG_LIGHT_TAG_FLASHLIGHT, DEBUG_LIGHT_TAG_PLAYER_TREE,
    DEBUG_LIGHT_TAG_STUDIO, EnemyEspEntry, ItemEspEntry,
};
use crate::items::ITEM_CATALOG;

pub(super) fn draw_laser_beam(
    ctx: &Context,
    beam: crate::game::LaserBeam,
    vp: &[f32; 16],
    [r, g, b]: [u8; 3],
    rainbow: bool,
) {
    let rect = ctx.content_rect();
    let project = |p| world_to_screen(p, vp, rect.width(), rect.height(), 1.0);
    let Some(end) = project(beam.end) else {
        return;
    };
    let color = if rainbow {
        const CYCLE_SECONDS: f64 = 4.0;
        let hue = ctx.input(|input| (input.time / CYCLE_SECONDS).rem_euclid(1.0) as f32);
        Color32::from(egui::ecolor::Hsva::new(hue, 1.0, 1.0, 1.0))
    } else {
        Color32::from_rgb(r, g, b)
    };
    let tint = |alpha| Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha);
    let painter = ctx.layer_painter(LayerId::background());
    // In first-person iron sights, the visible camera can be the beam origin.
    if let Some(start) = project(beam.start) {
        for (width, alpha) in [(7.0, 22), (3.5, 60), (1.2, 215)] {
            painter.line_segment([start, end], Stroke::new(width, tint(alpha)));
        }
    }
    if beam.hit {
        for (radius, alpha) in [(8.0, 32), (5.0, 75), (3.0, 240)] {
            painter.circle_filled(end, radius, tint(alpha));
        }
        painter.circle_filled(end, 1.4, super::lerp_color(color, Color32::WHITE, 0.85));
    }
}

#[test]
fn laser_beam_and_hit_dot_share_fixed_and_cycling_colors() {
    let ctx = Context::default();
    let vp = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    let beam = crate::game::LaserBeam {
        start: [0.0, 0.0, 0.0],
        end: [0.5, 0.0, 0.0],
        hit: true,
    };
    let rgb = [32, 192, 255];
    let render = |time, rainbow| {
        let input = egui::RawInput {
            time: Some(time),
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            draw_laser_beam(ui.ctx(), beam, &vp, rgb, rainbow);
        });
        output.textures_delta.clear();
        output
            .shapes
            .into_iter()
            .filter_map(|shape| match shape.shape {
                egui::Shape::LineSegment { stroke, .. } if stroke.width == 1.2 => {
                    Some(stroke.color)
                }
                egui::Shape::Circle(dot) if dot.radius == 3.0 => Some(dot.fill),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let colors_for = |[r, g, b]: [u8; 3]| {
        [215, 240].map(|alpha| Color32::from_rgba_unmultiplied(r, g, b, alpha))
    };
    assert_eq!(render(0.0, false), colors_for(rgb));
    assert_eq!(render(4.0, true), colors_for([255, 0, 0]));
    let orange = render(4.0 + 1.0 / 3.0, true);
    assert_eq!(orange.len(), 2);
    assert!(
        orange
            .iter()
            .all(|color| color.r() > color.g() && color.g() > 0 && color.b() == 0)
    );
    assert_eq!(render(4.0 + 4.0 / 3.0, true), colors_for([0, 255, 0]));
    assert_eq!(render(8.0, true), colors_for([255, 0, 0]));
    assert_eq!(render(8.1, false), colors_for(rgb));
}

#[test]
fn laser_hit_dot_is_visible_when_the_origin_is_at_the_camera() {
    let ctx = Context::default();
    // Set clip W to world Z, so the eye cannot be projected but the hit can.
    let vp = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0,
    ];
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
        ..Default::default()
    };
    let beam = crate::game::LaserBeam {
        start: [0.0; 3],
        end: [0.0, 0.0, 10.0],
        hit: true,
    };
    let mut output = ctx.run_ui(input, |ui| {
        draw_laser_beam(ui.ctx(), beam, &vp, [255, 24, 16], false);
    });
    output.textures_delta.clear();
    assert!(output.shapes.iter().any(|shape| {
        matches!(&shape.shape, egui::Shape::Circle(dot) if dot.center == Pos2::new(400.0, 300.0))
    }));
    assert!(
        output
            .shapes
            .iter()
            .all(|shape| !matches!(shape.shape, egui::Shape::LineSegment { .. }))
    );
}

pub(super) fn draw_center_marker(ctx: &Context, style: crate::config::CenterMarker) {
    use crate::config::CenterMarker;
    let painter = ctx.layer_painter(LayerId::background());
    let center = ctx.content_rect().center();
    for (width, color) in [(3.5, Color32::BLACK), (1.5, Color32::WHITE)] {
        let stroke = Stroke::new(width, color);
        match style {
            CenterMarker::Cross => {
                for axis in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
                    painter.line_segment([center + axis * 3.0, center + axis * 10.0], stroke);
                }
            }
            CenterMarker::Dot => {
                painter.circle_filled(center, 1.25 + width * 0.5, color);
            }
            CenterMarker::Ring => {
                painter.circle_stroke(center, 6.0, stroke);
            }
            CenterMarker::Off => return,
        }
    }
}

#[test]
fn center_marker_styles_are_centered_or_hidden() {
    use crate::config::CenterMarker;
    let ctx = Context::default();
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1920.0, 1080.0));
    for style in [
        CenterMarker::Cross,
        CenterMarker::Dot,
        CenterMarker::Ring,
        CenterMarker::Off,
    ] {
        let input = egui::RawInput {
            screen_rect: Some(rect),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| draw_center_marker(ui.ctx(), style));
        output.textures_delta.clear();
        let bounds = output.shapes.iter().fold(Rect::NOTHING, |bounds, shape| {
            bounds.union(shape.shape.visual_bounding_rect())
        });
        if style == CenterMarker::Off {
            assert_eq!(bounds, Rect::NOTHING);
        } else {
            assert_eq!(bounds.center(), rect.center());
            assert!(bounds.is_positive());
        }
    }
}

pub(super) fn draw_virtual_cursor(ctx: &Context, pos: Pos2, icon: CursorIcon, scale: f32) {
    let scale = scale.clamp(
        crate::config::MIN_CURSOR_SCALE,
        crate::config::MAX_CURSOR_SCALE,
    );
    let painter = ctx.layer_painter(LayerId::new(
        Order::Tooltip,
        egui::Id::unique("virtual_cursor"),
    ));
    match icon {
        CursorIcon::ResizeHorizontal
        | CursorIcon::ResizeEast
        | CursorIcon::ResizeWest
        | CursorIcon::ResizeColumn => draw_double_arrow(&painter, pos, Vec2::new(1.0, 0.0), scale),
        CursorIcon::ResizeVertical
        | CursorIcon::ResizeNorth
        | CursorIcon::ResizeSouth
        | CursorIcon::ResizeRow => draw_double_arrow(&painter, pos, Vec2::new(0.0, 1.0), scale),
        CursorIcon::ResizeNwSe | CursorIcon::ResizeNorthWest | CursorIcon::ResizeSouthEast => {
            draw_double_arrow(&painter, pos, Vec2::new(1.0, 1.0).normalized(), scale);
        }
        CursorIcon::ResizeNeSw | CursorIcon::ResizeNorthEast | CursorIcon::ResizeSouthWest => {
            draw_double_arrow(&painter, pos, Vec2::new(1.0, -1.0).normalized(), scale);
        }
        CursorIcon::Text => draw_text_ibeam(&painter, pos, scale),
        _ => draw_arrow_cursor(&painter, pos, scale),
    }
}

fn draw_arrow_cursor(painter: &egui::Painter, pos: Pos2, scale: f32) {
    let points = vec![
        pos,
        pos + Vec2::new(0.0, 16.0 * scale),
        pos + Vec2::new(4.5 * scale, 12.0 * scale),
        pos + Vec2::new(11.0 * scale, 12.0 * scale),
    ];
    painter.add(PathShape::convex_polygon(
        points,
        Color32::WHITE,
        Stroke::new((1.5 * scale).clamp(1.25, 3.0), Color32::BLACK),
    ));
}

fn draw_double_arrow(painter: &egui::Painter, center: Pos2, dir: Vec2, scale: f32) {
    let perp = Vec2::new(-dir.y, dir.x);
    let half_len = 9.0 * scale;
    let head_len = 4.5 * scale;
    let head_half_w = 4.0 * scale;
    let tip_a = center - dir * half_len;
    let tip_b = center + dir * half_len;
    let base_a = tip_a + dir * head_len;
    let base_b = tip_b - dir * head_len;
    let outline = (1.5 * scale).clamp(1.25, 3.0);

    // Two-pass shaft + convex triangles so concave notches never create convex_polygon artifacts.
    painter.line_segment([base_a, base_b], Stroke::new(4.2 * scale, Color32::BLACK));
    for (tip, base) in [(tip_a, base_a), (tip_b, base_b)] {
        painter.add(PathShape::convex_polygon(
            vec![tip, base + perp * head_half_w, base - perp * head_half_w],
            Color32::BLACK,
            Stroke::new(outline, Color32::BLACK),
        ));
    }

    painter.line_segment(
        [
            tip_a + dir * (head_len * 0.6),
            tip_b - dir * (head_len * 0.6),
        ],
        Stroke::new(1.8 * scale, Color32::WHITE),
    );
    for (tip, base) in [(tip_a, base_a), (tip_b, base_b)] {
        painter.add(PathShape::convex_polygon(
            vec![tip, base + perp * head_half_w, base - perp * head_half_w],
            Color32::WHITE,
            Stroke::NONE,
        ));
    }
}

fn draw_text_ibeam(painter: &egui::Painter, center: Pos2, scale: f32) {
    let half_h = 8.0 * scale;
    let serif_w = 3.5 * scale;
    let top = center - Vec2::new(0.0, half_h);
    let bottom = center + Vec2::new(0.0, half_h);
    for stroke in [
        Stroke::new(3.5 * scale, Color32::BLACK),
        Stroke::new(1.5 * scale, Color32::WHITE),
    ] {
        painter.line_segment([top, bottom], stroke);
        painter.line_segment(
            [top - Vec2::new(serif_w, 0.0), top + Vec2::new(serif_w, 0.0)],
            stroke,
        );
        painter.line_segment(
            [
                bottom - Vec2::new(serif_w, 0.0),
                bottom + Vec2::new(serif_w, 0.0),
            ],
            stroke,
        );
    }
}

pub(super) fn world_to_screen(
    world: [f32; 3],
    vp: &[f32; 16],
    width_px: f32,
    height_px: f32,
    effective_ppp: f32,
) -> Option<Pos2> {
    let [wx, wy, wz] = world;
    let clip_x = vp[0] * wx + vp[4] * wy + vp[8] * wz + vp[12];
    let clip_y = vp[1] * wx + vp[5] * wy + vp[9] * wz + vp[13];
    let clip_w = vp[3] * wx + vp[7] * wy + vp[11] * wz + vp[15];
    if clip_w <= 0.01 || !clip_w.is_finite() || effective_ppp <= 0.0 {
        return None;
    }
    let inv_w = 1.0 / clip_w;
    let ndc_x = clip_x * inv_w;
    let ndc_y = clip_y * inv_w;
    let sx = (ndc_x * 0.5 + 0.5) * width_px / effective_ppp;
    let sy = (0.5 - ndc_y * 0.5) * height_px / effective_ppp;
    (sx.is_finite() && sy.is_finite()).then_some(Pos2::new(sx, sy))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum AimTargetKind {
    #[default]
    Player,
    Partner,
    AddWaypoint,
}

impl AimTargetKind {
    pub(super) const ALL: [(Self, &'static str); 3] = [
        (Self::Player, "Player"),
        (Self::Partner, "Partner"),
        (Self::AddWaypoint, "+ Waypoint"),
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Player => "PLAYER",
            Self::Partner => "PARTNER",
            Self::AddWaypoint => "+ WAYPOINT",
        }
    }

    pub(super) fn colors(self) -> (Color32, Color32) {
        match self {
            Self::Player => (
                Color32::from_rgb(80, 245, 155),
                Color32::from_rgb(175, 255, 210),
            ),
            Self::Partner => (
                Color32::from_rgb(245, 110, 215),
                Color32::from_rgb(255, 190, 240),
            ),
            Self::AddWaypoint => (
                Color32::from_rgb(255, 208, 72),
                Color32::from_rgb(255, 238, 160),
            ),
        }
    }
}

/// Invert a column-major 4x4 matrix (returns `None` if singular).
pub(super) fn invert_mat4(m: &[f32; 16]) -> Option<[f32; 16]> {
    let mut inv = [0.0f32; 16];
    inv[0] = m[5] * m[10] * m[15] - m[5] * m[11] * m[14] - m[9] * m[6] * m[15]
        + m[9] * m[7] * m[14]
        + m[13] * m[6] * m[11]
        - m[13] * m[7] * m[10];
    inv[4] = -m[4] * m[10] * m[15] + m[4] * m[11] * m[14] + m[8] * m[6] * m[15]
        - m[8] * m[7] * m[14]
        - m[12] * m[6] * m[11]
        + m[12] * m[7] * m[10];
    inv[8] = m[4] * m[9] * m[15] - m[4] * m[11] * m[13] - m[8] * m[5] * m[15]
        + m[8] * m[7] * m[13]
        + m[12] * m[5] * m[11]
        - m[12] * m[7] * m[9];
    inv[12] = -m[4] * m[9] * m[14] + m[4] * m[10] * m[13] + m[8] * m[5] * m[14]
        - m[8] * m[6] * m[13]
        - m[12] * m[5] * m[10]
        + m[12] * m[6] * m[9];

    inv[1] = -m[1] * m[10] * m[15] + m[1] * m[11] * m[14] + m[9] * m[2] * m[15]
        - m[9] * m[3] * m[14]
        - m[13] * m[2] * m[11]
        + m[13] * m[3] * m[10];
    inv[5] = m[0] * m[10] * m[15] - m[0] * m[11] * m[14] - m[8] * m[2] * m[15]
        + m[8] * m[3] * m[14]
        + m[12] * m[2] * m[11]
        - m[12] * m[3] * m[10];
    inv[9] = -m[0] * m[9] * m[15] + m[0] * m[11] * m[13] + m[8] * m[1] * m[15]
        - m[8] * m[3] * m[13]
        - m[12] * m[1] * m[11]
        + m[12] * m[3] * m[9];
    inv[13] = m[0] * m[9] * m[14] - m[0] * m[10] * m[13] - m[8] * m[1] * m[14]
        + m[8] * m[2] * m[13]
        + m[12] * m[1] * m[10]
        - m[12] * m[2] * m[9];

    inv[2] = m[1] * m[6] * m[15] - m[1] * m[7] * m[14] - m[5] * m[2] * m[15]
        + m[5] * m[3] * m[14]
        + m[13] * m[2] * m[7]
        - m[13] * m[3] * m[6];
    inv[6] = -m[0] * m[6] * m[15] + m[0] * m[7] * m[14] + m[4] * m[2] * m[15]
        - m[4] * m[3] * m[14]
        - m[12] * m[2] * m[7]
        + m[12] * m[3] * m[6];
    inv[10] = m[0] * m[5] * m[15] - m[0] * m[7] * m[13] - m[4] * m[1] * m[15]
        + m[4] * m[3] * m[13]
        + m[12] * m[1] * m[7]
        - m[12] * m[3] * m[5];
    inv[14] = -m[0] * m[5] * m[14] + m[0] * m[6] * m[13] + m[4] * m[1] * m[14]
        - m[4] * m[2] * m[13]
        - m[12] * m[1] * m[6]
        + m[12] * m[2] * m[5];

    inv[3] = -m[1] * m[6] * m[11] + m[1] * m[7] * m[10] + m[5] * m[2] * m[11]
        - m[5] * m[3] * m[10]
        - m[9] * m[2] * m[7]
        + m[9] * m[3] * m[6];
    inv[7] = m[0] * m[6] * m[11] - m[0] * m[7] * m[10] - m[4] * m[2] * m[11]
        + m[4] * m[3] * m[10]
        + m[8] * m[2] * m[7]
        - m[8] * m[3] * m[6];
    inv[11] = -m[0] * m[5] * m[11] + m[0] * m[7] * m[9] + m[4] * m[1] * m[11]
        - m[4] * m[3] * m[9]
        - m[8] * m[1] * m[7]
        + m[8] * m[3] * m[5];
    inv[15] = m[0] * m[5] * m[10] - m[0] * m[6] * m[9] - m[4] * m[1] * m[10]
        + m[4] * m[2] * m[9]
        + m[8] * m[1] * m[6]
        - m[8] * m[2] * m[5];

    let det = m[0] * inv[0] + m[1] * inv[4] + m[2] * inv[8] + m[3] * inv[12];
    if !det.is_finite() || det.abs() < 1e-8 {
        return None;
    }
    let inv_det = 1.0 / det;
    for slot in &mut inv {
        *slot *= inv_det;
    }
    Some(inv)
}

/// Unproject a screen point (in egui points) into a normalized world-space ray direction from `cam_pos`.
pub(super) fn screen_to_world_ray(
    screen_pt: Pos2,
    cam_pos: [f32; 3],
    vp: &[f32; 16],
    width_px: f32,
    height_px: f32,
    effective_ppp: f32,
) -> Option<[f32; 3]> {
    if width_px <= 0.0 || height_px <= 0.0 || effective_ppp <= 0.0 {
        return None;
    }
    let inv = invert_mat4(vp)?;
    let ndc_x = (screen_pt.x * effective_ppp / width_px) * 2.0 - 1.0;
    let ndc_y = 1.0 - (screen_pt.y * effective_ppp / height_px) * 2.0;
    // Z = 0.5 is strictly in front of the camera in both standard-Z and reverse-Z projections.
    let ndc_z = 0.5f32;
    let wx = inv[0] * ndc_x + inv[4] * ndc_y + inv[8] * ndc_z + inv[12];
    let wy = inv[1] * ndc_x + inv[5] * ndc_y + inv[9] * ndc_z + inv[13];
    let wz = inv[2] * ndc_x + inv[6] * ndc_y + inv[10] * ndc_z + inv[14];
    let ww = inv[3] * ndc_x + inv[7] * ndc_y + inv[11] * ndc_z + inv[15];
    if !ww.is_finite() || ww.abs() < 1e-6 {
        return None;
    }
    let inv_w = 1.0 / ww;
    let dx = wx * inv_w - cam_pos[0];
    let dy = wy * inv_w - cam_pos[1];
    let dz = wz * inv_w - cam_pos[2];
    let len = (dx * dx + dy * dy + dz * dz).sqrt();
    if !len.is_finite() || len < 1e-5 {
        return None;
    }
    Some([dx / len, dy / len, dz / len])
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_aim_preview_laser(
    ctx: &Context,
    target_pos: Option<[f32; 3]>,
    is_sky_fallback: bool,
    raycast: AimRaycast,
    target_kind: AimTargetKind,
    pick_mode: bool,
    player_pos: Option<[f32; 3]>,
    view_proj: [f32; 16],
    width_px: f32,
    height_px: f32,
    effective_ppp: f32,
) {
    let painter = ctx.layer_painter(LayerId::background());
    let (base_col, bright_col) = if is_sky_fallback {
        (
            Color32::from_rgb(180, 195, 220),
            Color32::from_rgb(220, 232, 250),
        )
    } else {
        target_kind.colors()
    };

    let Some(hit) = target_pos else {
        let center = Pos2::new(
            (width_px / effective_ppp) * 0.5,
            (height_px / effective_ppp) * 0.5 + 22.0,
        );
        let msg = match raycast {
            AimRaycast::Unavailable => "Terrain raycast unavailable",
            _ if pick_mode => "Click mode: aim at surface (RMB / Esc to exit)",
            AimRaycast::Pending => return,
            _ => "Laser preview: No surface (sky)",
        };
        painter.text(
            center,
            Align2::CENTER_TOP,
            msg,
            FontId::new(12.5, FontFamily::Proportional),
            Color32::from_rgba_unmultiplied(235, 140, 140, 220),
        );
        return;
    };

    let t = ctx.input(|i| i.time) as f32;
    let pulse = (t * 4.0).sin() * 0.5 + 0.5;
    let ground = [hit[0], hit[1] + 0.04, hit[2]];

    // Laser beam from player torso to target hit point
    if let Some([px, py, pz]) = player_pos
        && let (Some(a), Some(b)) = (
            world_to_screen(
                [px, py + 1.25, pz],
                &view_proj,
                width_px,
                height_px,
                effective_ppp,
            ),
            world_to_screen(ground, &view_proj, width_px, height_px, effective_ppp),
        )
    {
        painter.line_segment(
            [a, b],
            Stroke::new(
                4.5,
                Color32::from_rgba_unmultiplied(base_col.r(), base_col.g(), base_col.b(), 65),
            ),
        );
        painter.line_segment(
            [a, b],
            Stroke::new(
                1.6,
                Color32::from_rgba_unmultiplied(
                    bright_col.r(),
                    bright_col.g(),
                    bright_col.b(),
                    230,
                ),
            ),
        );
    }

    // 3D ground ring at hit point
    let ring = project_ground_ring(
        ground,
        0.48 + pulse * 0.1,
        32,
        &view_proj,
        width_px,
        height_px,
        effective_ppp,
    );
    if ring.len() >= 3 {
        painter.add(PathShape::convex_polygon(
            ring.clone(),
            Color32::from_rgba_unmultiplied(base_col.r(), base_col.g(), base_col.b(), 40),
            Stroke::NONE,
        ));
        painter.add(PathShape::closed_line(ring, Stroke::new(2.2, bright_col)));
    }

    if let Some(hit_scr) = world_to_screen(ground, &view_proj, width_px, height_px, effective_ppp) {
        painter.circle_filled(hit_scr, 4.0, bright_col);
        let dist_str = player_pos.map_or_else(String::new, |[px, py, pz]| {
            let dx = hit[0] - px;
            let dy = hit[1] - py;
            let dz = hit[2] - pz;
            format!("  {:.1}m", (dx * dx + dy * dy + dz * dz).sqrt())
        });
        let suffix = if is_sky_fallback { " (SKY)" } else { "" };
        let hint = if pick_mode {
            "\nLMB: Apply  |  RMB / Esc: Exit"
        } else {
            ""
        };
        let label = format!("AIM -> {}{dist_str}{suffix}{hint}", target_kind.label());
        let text_pos = Pos2::new(hit_scr.x, hit_scr.y - 16.0);
        painter.text(
            Pos2::new(text_pos.x + 1.0, text_pos.y + 1.0),
            Align2::CENTER_BOTTOM,
            &label,
            FontId::new(13.0, FontFamily::Proportional),
            Color32::from_rgba_unmultiplied(0, 0, 0, 200),
        );
        painter.text(
            text_pos,
            Align2::CENTER_BOTTOM,
            label,
            FontId::new(13.0, FontFamily::Proportional),
            bright_col,
        );
    }
}

pub(super) fn project_ground_ring(
    center: [f32; 3],
    radius: f32,
    segments: usize,
    vp: &[f32; 16],
    width_px: f32,
    height_px: f32,
    effective_ppp: f32,
) -> Vec<Pos2> {
    let mut points = Vec::with_capacity(segments);
    for i in 0..segments {
        let angle = (i as f32 / segments as f32) * std::f32::consts::TAU;
        let world = [
            center[0] + angle.cos() * radius,
            center[1],
            center[2] + angle.sin() * radius,
        ];
        let Some(pos) = world_to_screen(world, vp, width_px, height_px, effective_ppp) else {
            return Vec::new();
        };
        points.push(pos);
    }
    points
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_waypoint_beacon(
    ctx: &Context,
    waypoint: [f32; 3],
    label_prefix: &str,
    highlighted: bool,
    player_pos: Option<[f32; 3]>,
    view_proj: [f32; 16],
    width_px: f32,
    height_px: f32,
    effective_ppp: f32,
) {
    let painter = ctx.layer_painter(LayerId::background());
    let t = ctx.input(|i| i.time) as f32;
    let pulse = (t * 2.6).sin() * 0.5 + 0.5;
    let ground = [waypoint[0], waypoint[1] + 0.05, waypoint[2]];

    let (base_r, base_g, base_b) = if highlighted {
        (255, 208, 72)
    } else {
        (64, 240, 215)
    };
    let (bright_r, bright_g, bright_b) = if highlighted {
        (255, 236, 150)
    } else {
        (165, 255, 238)
    };

    let outer_ring = project_ground_ring(
        ground,
        0.65 + pulse * 0.12,
        36,
        &view_proj,
        width_px,
        height_px,
        effective_ppp,
    );
    if outer_ring.len() >= 3 {
        let halo_alpha = (60.0 + pulse * 55.0) as u8;
        painter.add(PathShape::closed_line(
            outer_ring,
            Stroke::new(
                4.5,
                Color32::from_rgba_unmultiplied(base_r, base_g, base_b, halo_alpha),
            ),
        ));
    }

    let inner_ring = project_ground_ring(
        ground,
        0.52,
        36,
        &view_proj,
        width_px,
        height_px,
        effective_ppp,
    );
    if inner_ring.len() >= 3 {
        painter.add(PathShape::convex_polygon(
            inner_ring.clone(),
            Color32::from_rgba_unmultiplied(base_r, base_g, base_b, 32),
            Stroke::NONE,
        ));
        painter.add(PathShape::closed_line(
            inner_ring,
            Stroke::new(
                2.0,
                Color32::from_rgba_unmultiplied(bright_r, bright_g, bright_b, 230),
            ),
        ));
    }

    if let (Some(base), Some(top)) = (
        world_to_screen(ground, &view_proj, width_px, height_px, effective_ppp),
        world_to_screen(
            [waypoint[0], waypoint[1] + 2.1, waypoint[2]],
            &view_proj,
            width_px,
            height_px,
            effective_ppp,
        ),
    ) {
        painter.line_segment(
            [base, top],
            Stroke::new(
                5.0,
                Color32::from_rgba_unmultiplied(base_r, base_g, base_b, 50),
            ),
        );
        painter.line_segment(
            [base, top],
            Stroke::new(
                1.5,
                Color32::from_rgba_unmultiplied(bright_r, bright_g, bright_b, 200),
            ),
        );
    }

    if let Some(label_pos) = world_to_screen(
        [waypoint[0], waypoint[1] + 1.55, waypoint[2]],
        &view_proj,
        width_px,
        height_px,
        effective_ppp,
    ) {
        let diamond = vec![
            Pos2::new(label_pos.x, label_pos.y - 7.0),
            Pos2::new(label_pos.x + 6.0, label_pos.y),
            Pos2::new(label_pos.x, label_pos.y + 7.0),
            Pos2::new(label_pos.x - 6.0, label_pos.y),
        ];
        painter.add(PathShape::convex_polygon(
            diamond,
            Color32::from_rgba_unmultiplied(bright_r, bright_g, bright_b, 220),
            Stroke::new(1.2, Color32::from_rgb(15, 35, 35)),
        ));

        let label = match player_pos {
            Some([px, py, pz]) => {
                let dx = waypoint[0] - px;
                let dy = waypoint[1] - py;
                let dz = waypoint[2] - pz;
                let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                format!("{label_prefix}  {dist:.1}m")
            }
            None => label_prefix.to_string(),
        };
        let text_pos = Pos2::new(label_pos.x, label_pos.y - 14.0);
        painter.text(
            Pos2::new(text_pos.x + 1.0, text_pos.y + 1.0),
            Align2::CENTER_BOTTOM,
            &label,
            FontId::new(13.0, FontFamily::Proportional),
            Color32::from_rgba_unmultiplied(0, 0, 0, 190),
        );
        painter.text(
            text_pos,
            Align2::CENTER_BOTTOM,
            label,
            FontId::new(13.0, FontFamily::Proportional),
            Color32::from_rgb(bright_r, bright_g, bright_b),
        );
    }
}

pub(super) const AXIS_X_COLOR: Color32 = Color32::from_rgb(245, 92, 92);
pub(super) const AXIS_Y_COLOR: Color32 = Color32::from_rgb(92, 232, 128);
pub(super) const AXIS_Z_COLOR: Color32 = Color32::from_rgb(96, 168, 255);

pub(super) const AXIS_X_BRIGHT: Color32 = Color32::from_rgb(255, 138, 138);
pub(super) const AXIS_Y_BRIGHT: Color32 = Color32::from_rgb(138, 255, 170);
pub(super) const AXIS_Z_BRIGHT: Color32 = Color32::from_rgb(142, 200, 255);

pub(super) const GIZMO_TORSO_OFFSET_Y: f32 = 0.9;
pub(super) const GIZMO_AXIS_LEN_METERS: f32 = 1.0;

#[derive(Clone, Copy, Debug)]

pub(super) struct GizmoDragState {
    pub(super) axis: usize,
    pub(super) start_pos: [f32; 3],
    pub(super) last_pointer: Pos2,
    pub(super) accumulated_delta: Vec2,
    pub(super) screen_dir: Vec2,
    pub(super) px_per_meter: f32,
}

impl GizmoDragState {
    pub(super) fn target_position(self) -> [f32; 3] {
        let proj_px = self.accumulated_delta.dot(self.screen_dir);
        let delta_m = (proj_px / self.px_per_meter.max(1.0)).clamp(-500.0, 500.0);
        let mut target = self.start_pos;
        target[self.axis] += delta_m;
        target
    }
}

pub(super) fn distance_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len_sq = ab.length_sq();
    if len_sq <= f32::EPSILON {
        return (p - a).length();
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    let closest = a + ab * t;
    (p - closest).length()
}

pub(super) fn hit_test_player_axes(
    pointer: Pos2,
    player_pos: [f32; 3],
    view_proj: [f32; 16],
    width_px: f32,
    height_px: f32,
    effective_ppp: f32,
) -> Option<(usize, Vec2, f32)> {
    const HIT_RADIUS_PT: f32 = 12.0;

    let origin_world = [
        player_pos[0],
        player_pos[1] + GIZMO_TORSO_OFFSET_Y,
        player_pos[2],
    ];
    let origin = world_to_screen(origin_world, &view_proj, width_px, height_px, effective_ppp)?;

    let dirs = [
        [GIZMO_AXIS_LEN_METERS, 0.0, 0.0],
        [0.0, GIZMO_AXIS_LEN_METERS, 0.0],
        [0.0, 0.0, GIZMO_AXIS_LEN_METERS],
    ];

    let mut best: Option<(f32, usize, Vec2, f32)> = None;
    for (idx, dir) in dirs.into_iter().enumerate() {
        let tip_world = [
            origin_world[0] + dir[0],
            origin_world[1] + dir[1],
            origin_world[2] + dir[2],
        ];
        let Some(tip) = world_to_screen(tip_world, &view_proj, width_px, height_px, effective_ppp)
        else {
            continue;
        };
        let delta = tip - origin;
        let len = delta.length();
        if len < 8.0 {
            continue;
        }
        let unit = delta / len;
        let hit_end = tip + unit * 12.0;
        let dist = distance_to_segment(pointer, origin, hit_end);
        if dist <= HIT_RADIUS_PT && best.is_none_or(|(best_d, ..)| dist < best_d) {
            best = Some((dist, idx, unit, len / GIZMO_AXIS_LEN_METERS));
        }
    }

    best.map(|(_, idx, unit, ppm)| (idx, unit, ppm))
}

pub(super) fn draw_player_axes(
    ctx: &Context,
    player_pos: [f32; 3],
    view_proj: [f32; 16],
    width_px: f32,
    height_px: f32,
    effective_ppp: f32,
    highlighted_axis: Option<usize>,
) {
    const NEG_EXT_METERS: f32 = 0.75;
    const DIM_ALPHA: f32 = 0.25;

    let origin_world = [
        player_pos[0],
        player_pos[1] + GIZMO_TORSO_OFFSET_Y,
        player_pos[2],
    ];
    let Some(origin) =
        world_to_screen(origin_world, &view_proj, width_px, height_px, effective_ppp)
    else {
        return;
    };

    let painter = ctx.layer_painter(LayerId::background());
    let base_outline = Color32::from_rgba_unmultiplied(0, 0, 0, 175);

    let axes = [
        (
            0usize,
            [GIZMO_AXIS_LEN_METERS, 0.0, 0.0],
            AXIS_X_COLOR,
            AXIS_X_BRIGHT,
            "+X",
        ),
        (
            1usize,
            [0.0, GIZMO_AXIS_LEN_METERS, 0.0],
            AXIS_Y_COLOR,
            AXIS_Y_BRIGHT,
            "+Y",
        ),
        (
            2usize,
            [0.0, 0.0, GIZMO_AXIS_LEN_METERS],
            AXIS_Z_COLOR,
            AXIS_Z_BRIGHT,
            "+Z",
        ),
    ];

    // Draw dimmed/normal axes first, then any highlighted axis last so it renders on top.
    for pass_highlighted in [false, true] {
        for (idx, dir, base_color, bright_color, label) in axes {
            let is_highlighted = highlighted_axis == Some(idx);
            if is_highlighted != pass_highlighted {
                continue;
            }
            let is_dimmed = highlighted_axis.is_some() && !is_highlighted;

            let tip_world = [
                origin_world[0] + dir[0],
                origin_world[1] + dir[1],
                origin_world[2] + dir[2],
            ];
            let Some(tip) =
                world_to_screen(tip_world, &view_proj, width_px, height_px, effective_ppp)
            else {
                continue;
            };

            let (color, outline, shaft_w, outline_w, head_len_max, head_hw_max, font_size) =
                if is_highlighted {
                    (
                        bright_color,
                        base_outline,
                        3.8,
                        5.6,
                        14.0_f32,
                        6.5_f32,
                        15.0,
                    )
                } else if is_dimmed {
                    (
                        base_color.gamma_multiply(DIM_ALPHA),
                        base_outline.gamma_multiply(DIM_ALPHA),
                        1.8,
                        3.0,
                        9.0_f32,
                        4.0_f32,
                        11.5,
                    )
                } else {
                    (base_color, base_outline, 2.4, 4.2, 11.0_f32, 5.0_f32, 13.0)
                };

            if is_highlighted {
                let neg_world = [
                    origin_world[0] - dir[0] * (NEG_EXT_METERS / GIZMO_AXIS_LEN_METERS),
                    origin_world[1] - dir[1] * (NEG_EXT_METERS / GIZMO_AXIS_LEN_METERS),
                    origin_world[2] - dir[2] * (NEG_EXT_METERS / GIZMO_AXIS_LEN_METERS),
                ];
                if let Some(neg_tip) =
                    world_to_screen(neg_world, &view_proj, width_px, height_px, effective_ppp)
                {
                    painter.line_segment(
                        [origin, neg_tip],
                        Stroke::new(3.4, base_outline.gamma_multiply(0.55)),
                    );
                    painter.line_segment(
                        [origin, neg_tip],
                        Stroke::new(1.8, base_color.gamma_multiply(0.55)),
                    );
                }
                painter.line_segment(
                    [origin, tip],
                    Stroke::new(8.0, base_color.gamma_multiply(0.32)),
                );
            }

            painter.line_segment([origin, tip], Stroke::new(outline_w, outline));
            painter.line_segment([origin, tip], Stroke::new(shaft_w, color));

            let delta = tip - origin;
            let len = delta.length();
            if len > 6.0 {
                let unit = delta / len;
                let perp = Vec2::new(-unit.y, unit.x);
                let head_len = head_len_max.min(len * 0.45);
                let head_half_w = head_hw_max.min(head_len * 0.5);
                let base = tip - unit * head_len;
                let arrow = vec![tip, base + perp * head_half_w, base - perp * head_half_w];
                painter.add(PathShape::convex_polygon(
                    arrow,
                    color,
                    Stroke::new(1.0, outline),
                ));

                let label_pos = tip + unit * (head_len * 0.9 + 3.0);
                let font = FontId::new(font_size, FontFamily::Proportional);
                painter.text(
                    Pos2::new(label_pos.x + 1.0, label_pos.y + 1.0),
                    Align2::CENTER_CENTER,
                    label,
                    font.clone(),
                    outline,
                );
                painter.text(label_pos, Align2::CENTER_CENTER, label, font, color);
            }
        }
    }

    painter.circle(
        origin,
        4.0,
        Color32::from_rgb(245, 245, 245),
        Stroke::new(1.4, base_outline),
    );
}

pub(super) fn draw_light_debug_overlay(
    ctx: &Context,
    snapshot: Snapshot,
    width_px: f32,
    height_px: f32,
    pixels_per_point: f32,
) {
    let painter = ctx.layer_painter(LayerId::background());
    let stats = snapshot.light_debug_stats;
    let player_pos = snapshot.player_pos.unwrap_or([0.0, 0.0, 0.0]);
    let font = FontId::monospace(11.5);

    // 1. 3D projected markers on nearby lights
    if let Some(view_proj) = snapshot.view_proj {
        for entry in snapshot
            .debug_lights
            .iter()
            .take(snapshot.debug_light_count)
        {
            let Some(screen) =
                world_to_screen(entry.pos, &view_proj, width_px, height_px, pixels_per_point)
            else {
                continue;
            };
            let (tag_str, color) = match entry.tag {
                DEBUG_LIGHT_TAG_FLASHLIGHT => ("FL", Color32::from_rgb(255, 225, 95)),
                DEBUG_LIGHT_TAG_BACKLIGHT => ("BL", Color32::from_rgb(130, 210, 255)),
                DEBUG_LIGHT_TAG_STUDIO => ("ST", Color32::from_rgb(120, 245, 165)),
                DEBUG_LIGHT_TAG_PLAYER_TREE => ("PL", Color32::from_rgb(255, 155, 225)),
                _ => ("SC", Color32::from_rgb(210, 215, 225)),
            };
            let dot_color = if entry.enabled {
                color
            } else {
                Color32::from_rgb(120, 120, 130)
            };
            painter.circle_filled(screen, 4.0, dot_color);
            painter.circle_stroke(screen, 5.5, Stroke::new(1.2, Color32::BLACK));
            let short_ty = entry
                .type_label()
                .rsplit('.')
                .next()
                .unwrap_or(entry.type_label());
            let label = format!(
                "[{tag_str}] {short_ty} {} I:{:.1} R:{:.1} C:{:.0}",
                if entry.enabled { "ON" } else { "OFF" },
                entry.intensity,
                entry.radius,
                entry.cone,
            );
            let galley = painter.layout_no_wrap(label, font.clone(), dot_color);
            let text_pos = Pos2::new(screen.x + 8.0, screen.y - galley.size().y * 0.5);
            let bg = Rect::from_min_size(
                text_pos - Vec2::new(3.0, 1.0),
                galley.size() + Vec2::new(6.0, 2.0),
            );
            painter.rect_filled(bg, 3.0, Color32::from_rgba_unmultiplied(10, 12, 16, 195));
            painter.galley(text_pos, galley, dot_color);
        }
    }

    // 2. Top-left compact HUD summary
    let mut lines = Vec::with_capacity(14);
    lines.push(format!(
        "LIGHT DEBUG | Scene:{}  FL_Ctrl:{}  PLC_Ctrl:{}  Matched FL:{} BL:{}",
        stats.total_scene_lights,
        stats.flashlight_ctrls,
        stats.plc_ctrls,
        stats.matched_flashlight,
        stats.matched_backlight,
    ));
    for entry in snapshot
        .debug_lights
        .iter()
        .take(snapshot.debug_light_count.min(12))
    {
        let tag_str = match entry.tag {
            DEBUG_LIGHT_TAG_FLASHLIGHT => "FL",
            DEBUG_LIGHT_TAG_BACKLIGHT => "BL",
            DEBUG_LIGHT_TAG_STUDIO => "ST",
            DEBUG_LIGHT_TAG_PLAYER_TREE => "PL",
            _ => "SC",
        };
        let dx = entry.pos[0] - player_pos[0];
        let dy = entry.pos[1] - player_pos[1];
        let dz = entry.pos[2] - player_pos[2];
        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
        lines.push(format!(
            "[{tag_str}] {:<20} {:<3} I:{:<6.1} R:{:<4.1} C:{:<4.0} d:{:.1}m",
            entry.type_label(),
            if entry.enabled { "ON" } else { "OFF" },
            entry.intensity,
            entry.radius,
            entry.cone,
            dist,
        ));
    }
    let text = lines.join("\n");
    let galley = painter.layout_no_wrap(text, font, Color32::from_rgb(220, 235, 245));
    let origin = Pos2::new(14.0, 14.0);
    let bg = Rect::from_min_size(
        origin - Vec2::new(8.0, 6.0),
        galley.size() + Vec2::new(16.0, 12.0),
    );
    painter.rect_filled(bg, 6.0, Color32::from_rgba_unmultiplied(10, 14, 20, 205));
    painter.rect_stroke(
        bg,
        6.0,
        Stroke::new(1.0, Color32::from_rgb(75, 130, 150)),
        StrokeKind::Inside,
    );
    painter.galley(origin, galley, Color32::from_rgb(220, 235, 245));
}

pub(super) fn draw_enemy_esp(
    ctx: &Context,
    enemies: &[EnemyEspEntry],
    player_pos: Option<[f32; 3]>,
    view_proj: [f32; 16],
    width_px: f32,
    height_px: f32,
    effective_ppp: f32,
) {
    const HEAD_OFFSET_Y: f32 = 1.85;
    const BAR_WIDTH: f32 = 64.0;
    const BAR_HEIGHT: f32 = 6.0;

    let painter = ctx.layer_painter(LayerId::background());
    let outline = Color32::from_rgba_unmultiplied(0, 0, 0, 195);

    for enemy in enemies {
        let head_world = [enemy.pos[0], enemy.pos[1] + HEAD_OFFSET_Y, enemy.pos[2]];
        let Some(head_pt) =
            world_to_screen(head_world, &view_proj, width_px, height_px, effective_ppp)
        else {
            continue;
        };

        let ratio = (enemy.current_hp as f32 / enemy.max_hp.max(1) as f32).clamp(0.0, 1.0);
        let fill_color = if ratio > 0.55 {
            Color32::from_rgb(95, 230, 130)
        } else if ratio > 0.25 {
            Color32::from_rgb(245, 200, 85)
        } else {
            Color32::from_rgb(245, 90, 90)
        };

        if let Some(foot_pt) =
            world_to_screen(enemy.pos, &view_proj, width_px, height_px, effective_ppp)
        {
            let box_h = (foot_pt.y - head_pt.y).abs().clamp(14.0, 260.0);
            let box_w = (box_h * 0.48).clamp(12.0, 130.0);
            let box_rect = Rect::from_min_max(
                Pos2::new(head_pt.x - box_w * 0.5, head_pt.y),
                Pos2::new(head_pt.x + box_w * 0.5, head_pt.y + box_h),
            );
            painter.rect_stroke(
                box_rect,
                CornerRadius::same(2),
                Stroke::new(2.2, Color32::from_rgba_unmultiplied(0, 0, 0, 135)),
                StrokeKind::Outside,
            );
            painter.rect_stroke(
                box_rect,
                CornerRadius::same(2),
                Stroke::new(1.2, fill_color.gamma_multiply(0.75)),
                StrokeKind::Outside,
            );
        }

        let bar_min = Pos2::new(head_pt.x - BAR_WIDTH * 0.5, head_pt.y - 12.0);
        let bar_rect = Rect::from_min_size(bar_min, Vec2::new(BAR_WIDTH, BAR_HEIGHT));
        painter.rect_filled(
            bar_rect,
            CornerRadius::same(2),
            Color32::from_rgba_unmultiplied(18, 22, 28, 210),
        );
        if ratio > 0.0 {
            let fill_rect =
                Rect::from_min_size(bar_min, Vec2::new((BAR_WIDTH * ratio).max(2.0), BAR_HEIGHT));
            painter.rect_filled(fill_rect, CornerRadius::same(2), fill_color);
        }
        painter.rect_stroke(
            bar_rect,
            CornerRadius::same(2),
            Stroke::new(1.0, outline),
            StrokeKind::Outside,
        );

        let label = match player_pos {
            Some([px, py, pz]) => {
                let dx = enemy.pos[0] - px;
                let dy = enemy.pos[1] - py;
                let dz = enemy.pos[2] - pz;
                let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                format!("{}/{}  {dist:.0}m", enemy.current_hp, enemy.max_hp)
            }
            None => format!("{}/{}", enemy.current_hp, enemy.max_hp),
        };
        let label = match enemy.name {
            Some(name) => format!("{name}  {label}"),
            None => label,
        };
        let text_pos = Pos2::new(head_pt.x, bar_min.y - 2.0);
        let font = FontId::new(11.5, FontFamily::Proportional);
        painter.text(
            Pos2::new(text_pos.x + 1.0, text_pos.y + 1.0),
            Align2::CENTER_BOTTOM,
            &label,
            font.clone(),
            outline,
        );
        painter.text(
            text_pos,
            Align2::CENTER_BOTTOM,
            label,
            font,
            Color32::from_rgb(235, 240, 245),
        );
    }
}

pub(super) fn draw_item_esp(
    ctx: &Context,
    items: &[ItemEspEntry],
    player_pos: Option<[f32; 3]>,
    view_proj: [f32; 16],
    width_px: f32,
    height_px: f32,
    effective_ppp: f32,
) {
    if items.is_empty() {
        return;
    }
    let painter = ctx.layer_painter(LayerId::background());
    let font = FontId::new(11.0, FontFamily::Proportional);
    let outline = Color32::from_rgba_unmultiplied(0, 0, 0, 210);
    let dot_color = Color32::from_rgb(130, 235, 255);
    let text_color = Color32::from_rgb(245, 230, 155);

    for item in items {
        let Some(pt) = world_to_screen(
            [item.pos[0], item.pos[1] + 0.25, item.pos[2]],
            &view_proj,
            width_px,
            height_px,
            effective_ppp,
        ) else {
            continue;
        };
        painter.circle_filled(pt, 3.0, dot_color);
        painter.circle_stroke(pt, 3.5, Stroke::new(1.0, outline));

        let name = ITEM_CATALOG
            .iter()
            .find(|c| c.id == item.item_id)
            .map(|c| c.name);
        let dist_suffix = match player_pos {
            Some([px, py, pz]) => {
                let dx = item.pos[0] - px;
                let dy = item.pos[1] - py;
                let dz = item.pos[2] - pz;
                format!(" {:.0}m", (dx * dx + dy * dy + dz * dz).sqrt())
            }
            None => String::new(),
        };
        let qty_suffix = if item.count > 1 {
            format!(" x{}", item.count)
        } else {
            String::new()
        };
        let label = match name {
            Some(n) => format!("{n}{qty_suffix}{dist_suffix}"),
            None => format!("Item #{}{qty_suffix}{dist_suffix}", item.item_id),
        };
        let text_pos = Pos2::new(pt.x, pt.y - 6.0);
        painter.text(
            Pos2::new(text_pos.x + 1.0, text_pos.y + 1.0),
            Align2::CENTER_BOTTOM,
            &label,
            font.clone(),
            outline,
        );
        painter.text(
            text_pos,
            Align2::CENTER_BOTTOM,
            label,
            font.clone(),
            text_color,
        );
    }
}

pub(super) fn draw_terrain_support_overlay(
    ctx: &egui::Context,
    slabs: &[crate::terrain::SlabPose],
    view_proj: [f32; 16],
    width_px: f32,
    height_px: f32,
    effective_ppp: f32,
) {
    if slabs.is_empty() {
        return;
    }
    let painter = ctx.layer_painter(LayerId::background());
    for &slab in slabs {
        let corners = slab.top_corners();
        let mut pts = Vec::with_capacity(4);
        let mut all_visible = true;
        for c in corners {
            if let Some(p) = world_to_screen(c, &view_proj, width_px, height_px, effective_ppp) {
                pts.push(p);
            } else {
                all_visible = false;
                break;
            }
        }
        if !all_visible {
            continue;
        }
        let normal = slab.normal();
        let (fill, stroke_color) = if normal[1] > 0.93 {
            (
                Color32::from_rgba_unmultiplied(48, 224, 176, 42),
                Color32::from_rgba_unmultiplied(72, 245, 196, 175),
            )
        } else if normal[1] > 0.79 {
            (
                Color32::from_rgba_unmultiplied(245, 198, 66, 46),
                Color32::from_rgba_unmultiplied(255, 214, 92, 185),
            )
        } else {
            (
                Color32::from_rgba_unmultiplied(245, 112, 72, 52),
                Color32::from_rgba_unmultiplied(255, 134, 96, 195),
            )
        };
        painter.add(egui::Shape::convex_polygon(
            pts,
            fill,
            Stroke::new(1.2, stroke_color),
        ));
        let top_center = [
            slab.position[0] + normal[0] * slab.extent[1],
            slab.position[1] + normal[1] * slab.extent[1],
            slab.position[2] + normal[2] * slab.extent[1],
        ];
        let tip = [
            top_center[0] + normal[0] * 0.22,
            top_center[1] + normal[1] * 0.22,
            top_center[2] + normal[2] * 0.22,
        ];
        if let (Some(a), Some(b)) = (
            world_to_screen(top_center, &view_proj, width_px, height_px, effective_ppp),
            world_to_screen(tip, &view_proj, width_px, height_px, effective_ppp),
        ) {
            painter.line_segment([a, b], Stroke::new(1.2, stroke_color));
        }
    }
}

#[cfg(test)]
mod tests {
    use egui::Pos2;

    use super::{screen_to_world_ray, world_to_screen};

    #[test]
    fn screen_to_world_ray_roundtrips_with_world_to_screen() {
        // Simple perspective projection looking down -Z from origin (aspect 16:9, fov 90deg).
        let aspect = 16.0f32 / 9.0;
        let near = 0.1f32;
        let far = 100.0f32;
        let f = 1.0f32;
        let vp = [
            f / aspect,
            0.0,
            0.0,
            0.0,
            0.0,
            f,
            0.0,
            0.0,
            0.0,
            0.0,
            far / (near - far),
            -1.0,
            0.0,
            0.0,
            (far * near) / (near - far),
            0.0,
        ];
        let screen = Pos2::new(830.0, 290.0);
        let dir =
            screen_to_world_ray(screen, [0.0, 0.0, 0.0], &vp, 1280.0, 720.0, 1.0).expect("ray");
        let world_pt = [dir[0] * 12.0, dir[1] * 12.0, dir[2] * 12.0];
        let projected = world_to_screen(world_pt, &vp, 1280.0, 720.0, 1.0).expect("proj");
        assert!((projected.x - screen.x).abs() < 0.05);
        assert!((projected.y - screen.y).abs() < 0.05);
    }
}
