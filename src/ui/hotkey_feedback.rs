use std::time::{Duration, Instant};

use crate::{config::DisplaySettings, input::HotkeySlot, sound::HotkeyCue};
use egui::{Color32, Context, Id, LayerId, Order, Pos2, Rect, Stroke, StrokeKind, TextStyle, vec2};

const NOTICE_DURATION: Duration = Duration::from_millis(2500);
const MAX_NOTICES: usize = 3;

struct Notice {
    slot: HotkeySlot,
    enabled: bool,
    expires_at: Instant,
}

#[derive(Default)]
pub(super) struct HotkeyFeedback {
    notices: Vec<Notice>,
}

impl HotkeyFeedback {
    pub(super) fn update(
        &mut self,
        display: &DisplaySettings,
        changes: &[(HotkeySlot, bool, bool)],
    ) -> Option<HotkeyCue> {
        let now = Instant::now();
        self.notices
            .retain(|notice| display.hotkey_notifications && notice.expires_at > now);

        let mut cue = None;
        for &(slot, before, after) in changes {
            if before != after {
                if display.hotkey_notifications {
                    self.push(slot, after, now);
                }
                let selected = if after {
                    display.hotkey_sound_on
                } else {
                    display.hotkey_sound_off
                };
                if display.hotkey_sound && selected != HotkeyCue::Silent {
                    cue.get_or_insert(selected);
                }
            }
        }
        cue
    }

    fn push(&mut self, slot: HotkeySlot, enabled: bool, now: Instant) {
        self.notices.retain(|notice| notice.slot != slot);
        if self.notices.len() == MAX_NOTICES {
            self.notices.remove(0);
        }
        self.notices.push(Notice {
            slot,
            enabled,
            expires_at: now + NOTICE_DURATION,
        });
    }

    pub(super) fn is_active(&self) -> bool {
        !self.notices.is_empty()
    }

    pub(super) fn draw(&self, ctx: &Context) {
        if self.notices.is_empty() {
            return;
        }
        let viewport = ctx.content_rect();
        let wrap_width = viewport.width().min(390.0) - 48.0;
        if wrap_width <= 0.0 {
            return;
        }
        let painter = ctx.layer_painter(LayerId::new(
            Order::Foreground,
            Id::unique("hotkey_notices"),
        ));
        let font = TextStyle::Body.resolve(&ctx.global_style());
        let padding = vec2(11.0, 6.0);
        let mut top = viewport.top() + 12.0;
        for notice in self.notices.iter().rev() {
            let status = if notice.enabled { "On" } else { "Off" };
            let color = if notice.enabled {
                Color32::from_rgb(145, 218, 180)
            } else {
                Color32::from_rgb(190, 199, 211)
            };
            let galley = painter.layout(
                format!("{}  ·  {status}", notice.slot.label()),
                font.clone(),
                color,
                wrap_width,
            );
            let size = galley.size() + 2.0 * padding;
            let rect =
                Rect::from_min_size(Pos2::new(viewport.center().x - size.x * 0.5, top), size);
            painter.rect(
                rect,
                6.0,
                Color32::from_rgba_unmultiplied(18, 23, 29, 236),
                Stroke::new(1.0, color.gamma_multiply(0.6)),
                StrokeKind::Inside,
            );
            painter.galley(rect.min + padding, galley, color);
            top = rect.bottom() + 5.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{HotkeyFeedback, HotkeySlot, Instant, MAX_NOTICES};

    #[test]
    fn repeated_hotkey_shows_only_its_latest_state() {
        let mut feedback = HotkeyFeedback::default();
        let now = Instant::now();
        feedback.push(HotkeySlot::NoClip, true, now);
        feedback.push(HotkeySlot::FreeCamToggle, true, now);
        feedback.push(HotkeySlot::NoClip, false, now);
        assert_eq!(feedback.notices.len(), 2);
        let latest = &feedback.notices[1];
        assert_eq!(latest.slot, HotkeySlot::NoClip);
        assert!(!latest.enabled);
    }

    #[test]
    fn a_burst_keeps_the_most_recent_notices() {
        let mut feedback = HotkeyFeedback::default();
        let now = Instant::now();
        feedback.push(HotkeySlot::NoClip, true, now);
        feedback.push(HotkeySlot::FreeCamToggle, true, now);
        feedback.push(HotkeySlot::FreeCamLock, true, now);
        feedback.push(HotkeySlot::HidePlayer, true, now);
        assert_eq!(feedback.notices.len(), MAX_NOTICES);
        assert_eq!(feedback.notices[0].slot, HotkeySlot::FreeCamToggle);
    }
}
