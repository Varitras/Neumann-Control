//! The app's light and dark look. egui keeps a style per theme and shows the one the settings
//! choose (or the system's), so each of its two themes gets its own style here.

use crate::groups::Tint;
use crate::ui_kit::eq_palette::{ink_on, parse_hex};
use std::sync::Arc;

use eframe::egui::style::{ScrollStyle, Selection, WidgetVisuals};
use eframe::egui::{
    vec2, Color32, Context, CornerRadius, FontId, Id, Stroke, Style, TextStyle, Theme,
    ThemePreference, Visuals,
};

use neumann_control_core::settings::{DeskSettings, ThemeChoice};

use super::fonts::semibold;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tokens {
    pub chrome: Color32,
    pub card: Color32,
    pub border: Color32,
    pub field: Color32,
    /// Sunk below the fields: text inputs and scroll tracks, so a scroll handle in the field
    /// colour shows on its track.
    pub inset: Color32,
    pub hover: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub danger: Color32,
    pub connected: Color32,
    pub connecting: Color32,
    pub unreachable: Color32,
    pub meter_track: Color32,
    /// Meter zones: up to -18 dB, up to -6 dB, above.
    pub meter_safe: Color32,
    pub meter_hot: Color32,
    pub meter_over: Color32,
    pub clip_off: Color32,
}

const RADIUS_SMALL: u8 = 3;
const RADIUS_LARGE: u8 = 6;
const SIZE_SMALL: f32 = 10.5;
const SIZE_BODY: f32 = 12.0;
const SIZE_HEADING: f32 = 13.5;

/// Where `apply` leaves the chosen accent for `Tokens::current`.
const ACCENT_ID: &str = "accent-colour";

impl Tokens {
    pub fn dark() -> Tokens {
        Tokens {
            chrome: Color32::from_gray(32),
            card: Color32::from_gray(44),
            border: Color32::from_gray(64),
            field: Color32::from_gray(56),
            inset: Color32::from_gray(28),
            hover: Color32::from_gray(72),
            text: Color32::from_gray(222),
            text_dim: Color32::from_gray(160),
            accent: Color32::from_rgb(34, 110, 220),
            accent_text: Color32::WHITE,
            danger: Color32::from_rgb(248, 113, 120),
            connected: Color32::from_rgb(74, 200, 110),
            connecting: Color32::from_rgb(230, 180, 60),
            unreachable: Color32::from_gray(110),
            meter_track: Color32::from_gray(24),
            meter_safe: Color32::from_rgb(74, 200, 110),
            meter_hot: Color32::from_rgb(232, 176, 52),
            meter_over: Color32::from_rgb(240, 84, 84),
            clip_off: Color32::from_gray(70),
        }
    }

    pub fn light() -> Tokens {
        Tokens {
            chrome: Color32::from_rgb(243, 243, 246),
            card: Color32::WHITE,
            border: Color32::from_rgb(210, 210, 218),
            field: Color32::from_rgb(236, 236, 240),
            inset: Color32::WHITE,
            hover: Color32::from_rgb(224, 224, 230),
            text: Color32::from_rgb(24, 24, 28),
            text_dim: Color32::from_rgb(92, 92, 102),
            accent: Color32::from_rgb(29, 98, 216),
            accent_text: Color32::WHITE,
            danger: Color32::from_rgb(200, 40, 50),
            connected: Color32::from_rgb(30, 150, 70),
            connecting: Color32::from_rgb(200, 140, 20),
            unreachable: Color32::from_gray(150),
            meter_track: Color32::from_rgb(222, 222, 228),
            meter_safe: Color32::from_rgb(30, 160, 80),
            meter_hot: Color32::from_rgb(214, 140, 16),
            meter_over: Color32::from_rgb(214, 48, 48),
            clip_off: Color32::from_rgb(200, 200, 206),
        }
    }

    /// The tokens of the theme egui is showing right now.
    pub fn current(context: &Context) -> Tokens {
        let chosen = context.data(|data| data.get_temp::<Color32>(Id::unique(ACCENT_ID)));
        Tokens::of(context.theme()).with_accent(chosen)
    }

    fn with_accent(self, accent: Option<Color32>) -> Tokens {
        let Some(accent) = accent else {
            return self;
        };
        Tokens {
            accent,
            accent_text: ink_on(accent),
            ..self
        }
    }

    fn of(theme: Theme) -> Tokens {
        match theme {
            Theme::Dark => Tokens::dark(),
            Theme::Light => Tokens::light(),
        }
    }
}

fn widget_visuals(fill: Color32, border: Color32, foreground: Color32) -> WidgetVisuals {
    WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: Stroke::new(1.0, border),
        corner_radius: CornerRadius::same(RADIUS_SMALL),
        fg_stroke: Stroke::new(1.0, foreground),
        expansion: 0.0,
    }
}

fn visuals(tokens: &Tokens, theme: Theme) -> Visuals {
    let mut visuals = theme.default_visuals();
    visuals.panel_fill = tokens.chrome;
    visuals.window_fill = tokens.card;
    visuals.window_stroke = Stroke::new(1.0, tokens.border);
    visuals.window_corner_radius = CornerRadius::same(RADIUS_LARGE);
    visuals.extreme_bg_color = tokens.inset;
    visuals.override_text_color = Some(tokens.text);
    visuals.weak_text_color = Some(tokens.text_dim);
    visuals.error_fg_color = tokens.danger;
    visuals.selection = Selection {
        bg_fill: tokens.accent,
        stroke: Stroke::new(1.0, tokens.accent_text),
    };
    visuals.widgets.noninteractive = widget_visuals(tokens.card, tokens.border, tokens.text_dim);
    visuals.widgets.inactive = widget_visuals(tokens.field, tokens.border, tokens.text);
    visuals.widgets.hovered = widget_visuals(tokens.hover, tokens.border, tokens.text);
    visuals.widgets.active = widget_visuals(tokens.hover, tokens.accent, tokens.text);
    visuals.widgets.open = widget_visuals(tokens.field, tokens.border, tokens.text);
    visuals.slider_trailing_fill = true;
    visuals
}

fn style(theme: Theme, accent: Option<Color32>) -> Style {
    let tokens = Tokens::of(theme).with_accent(accent);
    let mut style = Style {
        visuals: visuals(&tokens, theme),
        ..Style::default()
    };
    style.text_styles = [
        (TextStyle::Small, FontId::proportional(SIZE_SMALL)),
        (TextStyle::Body, FontId::proportional(SIZE_BODY)),
        (TextStyle::Button, FontId::proportional(SIZE_BODY)),
        (TextStyle::Heading, semibold(SIZE_HEADING)),
        (TextStyle::Monospace, FontId::monospace(SIZE_BODY)),
    ]
    .into();
    style.spacing.item_spacing = vec2(8.0, 6.0);
    style.spacing.button_padding = vec2(10.0, 4.0);
    style.spacing.interact_size = vec2(24.0, 24.0);
    // egui's bars float over the content and covered a strip's foot ("Details"); solid bars
    // take their own room.
    style.spacing.scroll = ScrollStyle::solid();
    style
}

/// `accent` replaces the built-in blue in both themes; `None` brings the blue back.
pub fn apply(context: &Context, accent: Option<Color32>) {
    let id = Id::unique(ACCENT_ID);
    context.data_mut(|data| match accent {
        Some(colour) => {
            data.insert_temp(id, colour);
        }
        None => {
            data.remove_temp::<Color32>(id);
        }
    });
    for theme in [Theme::Light, Theme::Dark] {
        context.set_style_of(theme, Arc::new(style(theme, accent)));
    }
}

/// The settings' accent colour; an entry that is not `#rrggbb` counts as none.
pub fn accent_of(desk: &DeskSettings) -> Option<Color32> {
    desk.accent.as_deref().and_then(parse_hex)
}

/// Group colours, picked in turn for new groups; readable in both themes.
const GROUP_COLORS: [Color32; 6] = [
    Color32::from_rgb(55, 138, 221),
    Color32::from_rgb(216, 90, 48),
    Color32::from_rgb(29, 158, 117),
    Color32::from_rgb(127, 119, 221),
    Color32::from_rgb(186, 117, 23),
    Color32::from_rgb(212, 83, 126),
];

/// The colour a strip is drawn in; `None` for a strip without one.
pub fn tint_color(tint: &Tint) -> Option<Color32> {
    match tint {
        Tint::Palette(index) => Some(group_color(*index)),
        Tint::Own(hex) => parse_hex(hex),
        Tint::None => None,
    }
}

pub fn group_color(index: u8) -> Color32 {
    GROUP_COLORS[usize::from(index) % GROUP_COLORS.len()]
}

pub fn group_color_count() -> u8 {
    GROUP_COLORS.len() as u8
}

/// What the settings dialog's theme choice means for egui.
pub fn preference(choice: ThemeChoice) -> ThemePreference {
    match choice {
        ThemeChoice::System => ThemePreference::System,
        ThemeChoice::Light => ThemePreference::Light,
        ThemeChoice::Dark => ThemePreference::Dark,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_egui_theme_gets_its_own_tokens() {
        let context = Context::default();
        apply(&context, None);
        assert_eq!(
            context.style_of(Theme::Light).visuals.panel_fill,
            Tokens::light().chrome
        );
        assert_eq!(
            context.style_of(Theme::Dark).visuals.panel_fill,
            Tokens::dark().chrome
        );
        assert!(!context.style_of(Theme::Light).visuals.dark_mode);
    }

    /// The least step between two greys that reads as two shades, not one.
    const VISIBLE_STEP: i32 = 16;

    /// egui paints the resting scroll handle in the inactive widget fill and its track in the
    /// extreme background; both were the field colour, so the handle showed only under the
    /// pointer.
    #[test]
    fn the_scroll_handle_stands_out_from_its_track_at_rest() {
        for theme in [Theme::Light, Theme::Dark] {
            let visuals = style(theme, None).visuals;
            let handle = visuals.widgets.inactive.bg_fill;
            let track = visuals.extreme_bg_color;
            let step = (0..3)
                .map(|channel| (i32::from(handle[channel]) - i32::from(track[channel])).abs())
                .max()
                .unwrap_or(0);
            assert!(step >= VISIBLE_STEP, "{theme:?}: {handle:?} on {track:?}");
        }
    }

    const CHOSEN: Color32 = Color32::from_rgb(0xa3, 0x20, 0x60);

    #[test]
    fn a_chosen_accent_colours_both_themes_and_the_tokens() {
        let context = Context::default();
        apply(&context, Some(CHOSEN));
        for theme in [Theme::Light, Theme::Dark] {
            let visuals = &context.style_of(theme).visuals;
            assert_eq!(visuals.selection.bg_fill, CHOSEN, "{theme:?}");
            assert_eq!(visuals.widgets.active.bg_stroke.color, CHOSEN, "{theme:?}");
        }
        assert_eq!(Tokens::current(&context).accent, CHOSEN);
    }

    #[test]
    fn text_on_a_light_accent_turns_dark() {
        let light = Color32::from_rgb(0xff, 0xd4, 0x00);
        let context = Context::default();
        apply(&context, Some(light));
        let tokens = Tokens::current(&context);
        assert_eq!(tokens.accent_text, ink_on(light));
        assert_ne!(tokens.accent_text, Color32::WHITE);
    }

    #[test]
    fn going_back_to_the_default_brings_the_blue_back() {
        let context = Context::default();
        apply(&context, Some(CHOSEN));
        apply(&context, None);
        assert_eq!(Tokens::current(&context), Tokens::of(context.theme()));
        assert_eq!(
            context.style_of(Theme::Dark).visuals.selection.bg_fill,
            Tokens::dark().accent
        );
    }

    #[test]
    fn an_accent_entry_that_is_not_a_colour_counts_as_none() {
        let mut desk = DeskSettings::default();
        assert_eq!(accent_of(&desk), None);
        desk.accent = Some("#zz0000".to_owned());
        assert_eq!(accent_of(&desk), None);
        desk.accent = Some("#a32060".to_owned());
        assert_eq!(accent_of(&desk), Some(CHOSEN));
    }
}
