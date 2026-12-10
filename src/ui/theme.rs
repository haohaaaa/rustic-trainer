use egui::{Color32, Context, CornerRadius, Slider, Stroke, Theme, Ui, Visuals, Widget, vec2};

use crate::config::UiTheme;

#[derive(Clone, Copy)]
pub(super) struct Palette {
    window: Color32,
    pub chrome: Color32,
    pub card: Color32,
    pub card_header: Color32,
    input: Color32,
    hover: Color32,
    pub selected: Color32,
    pub badge: Color32,
    pub border: Color32,
    control_border: Color32,
    pub divider: Color32,
    pub blue: Color32,
    pub cyan: Color32,
    pub text: Color32,
    pub bright: Color32,
    pub muted: Color32,
    pub green: Color32,
    pub amber: Color32,
    pub orange: Color32,
    pub red: Color32,
    pub ready_fill: Color32,
    pub ready_border: Color32,
}

impl Palette {
    const LIGHT: Self = Self {
        window: rgb(0xE9ECF0),
        chrome: rgb(0xF3F3F3),
        card: Color32::WHITE,
        card_header: rgb(0xF6F7F9),
        input: Color32::WHITE,
        hover: rgb(0xE2E6EB),
        selected: rgb(0xD6EBFF),
        badge: rgb(0xECEEF2),
        border: rgb(0xCDD2DA),
        control_border: rgb(0x9EA4B0),
        divider: rgb(0xE3E6EB),
        blue: rgb(0x0078D4),
        cyan: rgb(0x007DAF),
        text: rgb(0x24292F),
        bright: rgb(0x111317),
        muted: rgb(0x5F6670),
        green: rgb(0x1E7E56),
        amber: rgb(0x9D5B0C),
        orange: rgb(0xC2410C),
        red: rgb(0xAD2F32),
        ready_fill: rgb(0xE6F4EA),
        ready_border: rgb(0xB7DFC2),
    };

    const DARK: Self = Self {
        window: rgb(0x181A1F),
        chrome: rgb(0x1E1E1E),
        card: rgb(0x21242B),
        card_header: rgb(0x272B34),
        input: rgb(0x191C22),
        hover: rgb(0x2F343F),
        selected: rgb(0x094771),
        badge: rgb(0x2B303B),
        border: rgb(0x333844),
        control_border: rgb(0x4D5566),
        divider: rgb(0x2B303A),
        blue: rgb(0x3794FF),
        cyan: rgb(0x3DAEE9),
        text: rgb(0xD4D7DD),
        bright: rgb(0xF3F4F6),
        muted: rgb(0x8E95A2),
        green: rgb(0x4EC9B0),
        amber: rgb(0xE5A93C),
        orange: rgb(0xE07A5F),
        red: rgb(0xF58282),
        ready_fill: rgb(0x1B3328),
        ready_border: rgb(0x2C5943),
    };

    pub fn for_ui(ui: &Ui) -> Self {
        if ui.visuals().dark_mode {
            Self::DARK
        } else {
            Self::LIGHT
        }
    }

    fn visuals(self, theme: Theme) -> Visuals {
        let mut visuals = match theme {
            Theme::Light => Visuals::light(),
            Theme::Dark => Visuals::dark(),
        };
        visuals.window_fill = self.window;
        visuals.panel_fill = self.window;
        visuals.faint_bg_color = self.card_header;
        visuals.extreme_bg_color = self.input;
        visuals.window_stroke = Stroke::new(1.0, self.border);
        visuals.window_corner_radius = CornerRadius::ZERO;
        visuals.menu_corner_radius = CornerRadius::ZERO;

        for (widget, fill, foreground, border) in [
            (
                &mut visuals.widgets.noninteractive,
                self.card,
                self.text,
                self.border,
            ),
            (
                &mut visuals.widgets.inactive,
                self.input,
                self.text,
                self.control_border,
            ),
            (
                &mut visuals.widgets.hovered,
                self.hover,
                self.bright,
                self.blue,
            ),
            (
                &mut visuals.widgets.active,
                self.selected,
                self.bright,
                self.blue,
            ),
            (
                &mut visuals.widgets.open,
                self.selected,
                self.bright,
                self.blue,
            ),
        ] {
            widget.bg_fill = fill;
            widget.fg_stroke = Stroke::new(1.0, foreground);
            widget.bg_stroke = Stroke::new(1.0, border);
            widget.corner_radius = CornerRadius::ZERO;
        }
        visuals.selection.bg_fill = self.selected;
        visuals.selection.stroke = Stroke::new(1.0, self.bright);
        visuals.slider_trailing_fill = true;
        visuals
    }
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub(super) fn configure(ctx: &Context, theme: UiTheme) {
    for (mode, palette) in [(Theme::Light, Palette::LIGHT), (Theme::Dark, Palette::DARK)] {
        ctx.style_mut_of(mode, |style| {
            style.visuals = palette.visuals(mode);
            style.spacing.item_spacing = vec2(5.0, 3.0);
            style.spacing.button_padding = vec2(7.0, 3.0);
            style.spacing.scroll.bar_width = 8.0;
        });
    }
    select(ctx, theme);
}

pub(super) fn select(ctx: &Context, theme: UiTheme) {
    ctx.set_theme(match theme {
        UiTheme::Light => Theme::Light,
        UiTheme::Dark => Theme::Dark,
    });
}

pub(super) trait TrainerSlider {
    fn themed(self) -> impl Widget;
}

impl TrainerSlider for Slider<'_> {
    fn themed(self) -> impl Widget {
        move |ui: &mut Ui| {
            if ui.visuals().dark_mode {
                return self.ui(ui);
            }

            // egui uses the inactive widget fill for the rail, and selection for the progress.
            let previous_style = ui.style().clone();
            let visuals = ui.visuals_mut();
            visuals.widgets.inactive.bg_fill = Palette::LIGHT.selected;
            visuals.selection.bg_fill = Palette::LIGHT.blue;
            visuals.selection.stroke.color = Palette::LIGHT.input;
            let response = self.ui(ui);
            ui.set_style(previous_style);
            response
        }
    }
}
