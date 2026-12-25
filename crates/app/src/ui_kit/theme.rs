//! The app's light and dark look. egui keeps a style per theme and shows the one the settings
//! choose (or the system's), so each of its two themes gets its own style here.

use crate::groups::Tint;
use crate::ui_kit::eq_palette::{ink_on, parse_hex};
use std::collections::BTreeMap;
use std::sync::Arc;

use eframe::egui::style::{ScrollStyle, Selection, WidgetVisuals};
use eframe::egui::{
    vec2, Color32, Context, CornerRadius, FontId, Id, Stroke, Style, TextStyle, Theme,
    ThemePreference, Visuals,
};

use neumann_control_core::settings::{Design, DeskSettings, ThemeChoice};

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
    /// The fill of a mute that is on, with white text: the state to see across the room when
    /// nothing is heard. `danger` is a text colour, too light to carry white text in the dark theme.
    pub muted: Color32,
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

/// Where `apply` leaves the chosen colours for `Tokens::current` and `group_color`.
const CHOICES_ID: &str = "chosen-colours";

/// The names the settings file keeps chosen colours under.
pub const CHROME: &str = "chrome";
pub const CARD: &str = "card";
pub const BORDER: &str = "border";
pub const FIELD: &str = "field";
pub const INSET: &str = "inset";
pub const HOVER: &str = "hover";
pub const TEXT: &str = "text";
pub const TEXT_DIM: &str = "text_dim";
pub const CONNECTED: &str = "connected";
pub const CONNECTING: &str = "connecting";
pub const UNREACHABLE: &str = "unreachable";
pub const DANGER: &str = "danger";
/// Chosen per theme, as each theme has its own.
pub const BASE_COLORS: [&str; 8] = [CHROME, CARD, BORDER, FIELD, INSET, HOVER, TEXT, TEXT_DIM];
/// Chosen once for both themes.
pub const STATUS_COLORS: [&str; 4] = [CONNECTED, CONNECTING, UNREACHABLE, DANGER];

/// The settings' design and colour choices, read once: what is not `#rrggbb` or not a known name is left
/// out, so it keeps its built-in colour.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ColorChoices {
    /// Whose built-in colours the choices replace.
    pub design: Design,
    pub accent: Option<Color32>,
    pub status: BTreeMap<String, Color32>,
    pub light: BTreeMap<String, Color32>,
    pub dark: BTreeMap<String, Color32>,
    /// Under `group_key`.
    pub groups: BTreeMap<String, Color32>,
}

impl ColorChoices {
    pub fn of(desk: &DeskSettings) -> ColorChoices {
        let colors = &desk.colors;
        let group_keys: Vec<String> = (0..group_color_count()).map(group_key).collect();
        let group_names: Vec<&str> = group_keys.iter().map(String::as_str).collect();
        ColorChoices {
            design: desk.design,
            accent: desk.accent.as_deref().and_then(parse_hex),
            status: readable(&colors.status, &STATUS_COLORS),
            light: readable(&colors.light, &BASE_COLORS),
            dark: readable(&colors.dark, &BASE_COLORS),
            groups: readable(&colors.groups, &group_names),
        }
    }

    fn base(&self, theme: Theme) -> &BTreeMap<String, Color32> {
        match theme {
            Theme::Light => &self.light,
            Theme::Dark => &self.dark,
        }
    }
}

fn readable(entries: &BTreeMap<String, String>, names: &[&str]) -> BTreeMap<String, Color32> {
    entries
        .iter()
        .filter(|(name, _)| names.contains(&name.as_str()))
        .filter_map(|(name, text)| Some((name.clone(), parse_hex(text)?)))
        .collect()
}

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
            muted: Color32::from_rgb(200, 58, 58),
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
            muted: Color32::from_rgb(200, 40, 50),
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

    /// The plain design's dark colours: quieter greys, one soft blue, and the zones muted.
    pub fn plain_dark() -> Tokens {
        Tokens {
            chrome: Color32::from_rgb(26, 28, 30),
            card: Color32::from_rgb(33, 36, 39),
            border: Color32::from_rgb(54, 58, 63),
            field: Color32::from_rgb(42, 45, 49),
            inset: Color32::from_rgb(20, 22, 24),
            hover: Color32::from_rgb(51, 55, 60),
            text: Color32::from_rgb(233, 235, 236),
            text_dim: Color32::from_rgb(165, 171, 178),
            accent: Color32::from_rgb(134, 176, 219),
            accent_text: Color32::from_rgb(15, 28, 41),
            danger: Color32::from_rgb(240, 158, 149),
            muted: Color32::from_rgb(181, 71, 63),
            connected: Color32::from_rgb(116, 180, 143),
            connecting: Color32::from_rgb(211, 171, 89),
            unreachable: Color32::from_rgb(139, 145, 152),
            meter_track: Color32::from_rgb(16, 17, 19),
            meter_safe: Color32::from_rgb(116, 180, 143),
            meter_hot: Color32::from_rgb(211, 171, 89),
            meter_over: Color32::from_rgb(228, 125, 114),
            clip_off: Color32::from_rgb(69, 73, 79),
        }
    }

    pub fn plain_light() -> Tokens {
        Tokens {
            chrome: Color32::from_rgb(245, 246, 247),
            card: Color32::WHITE,
            border: Color32::from_rgb(217, 221, 225),
            field: Color32::from_rgb(237, 239, 241),
            inset: Color32::WHITE,
            hover: Color32::from_rgb(226, 230, 234),
            text: Color32::from_rgb(28, 31, 35),
            text_dim: Color32::from_rgb(90, 96, 104),
            accent: Color32::from_rgb(47, 102, 156),
            accent_text: Color32::WHITE,
            danger: Color32::from_rgb(174, 48, 38),
            muted: Color32::from_rgb(174, 48, 38),
            connected: Color32::from_rgb(63, 143, 98),
            connecting: Color32::from_rgb(185, 138, 42),
            unreachable: Color32::from_rgb(139, 147, 156),
            meter_track: Color32::from_rgb(221, 225, 229),
            meter_safe: Color32::from_rgb(63, 143, 98),
            meter_hot: Color32::from_rgb(185, 138, 42),
            meter_over: Color32::from_rgb(191, 59, 48),
            clip_off: Color32::from_rgb(195, 200, 205),
        }
    }

    /// The tokens of the theme egui is showing right now.
    pub fn current(context: &Context) -> Tokens {
        Tokens::chosen(context.theme(), &chosen(context))
    }

    /// The theme's own colours with the chosen ones in their place.
    pub fn chosen(theme: Theme, choices: &ColorChoices) -> Tokens {
        let mut tokens = Tokens::of(theme, choices.design);
        for (name, colour) in choices.base(theme).iter().chain(&choices.status) {
            if let Some(slot) = tokens.slot(name) {
                *slot = *colour;
            }
        }
        if let Some(accent) = choices.accent {
            tokens.accent = accent;
            tokens.accent_text = ink_on(accent);
        }
        tokens
    }

    /// The colour under a name of `BASE_COLORS` or `STATUS_COLORS`.
    pub fn named(&self, name: &str) -> Option<Color32> {
        let mut copy = *self;
        copy.slot(name).copied()
    }

    fn slot(&mut self, name: &str) -> Option<&mut Color32> {
        let slot = match name {
            CHROME => &mut self.chrome,
            CARD => &mut self.card,
            BORDER => &mut self.border,
            FIELD => &mut self.field,
            INSET => &mut self.inset,
            HOVER => &mut self.hover,
            TEXT => &mut self.text,
            TEXT_DIM => &mut self.text_dim,
            CONNECTED => &mut self.connected,
            CONNECTING => &mut self.connecting,
            UNREACHABLE => &mut self.unreachable,
            DANGER => &mut self.danger,
            _ => return None,
        };
        Some(slot)
    }

    fn of(theme: Theme, design: Design) -> Tokens {
        match (design, theme) {
            (Design::Classic, Theme::Dark) => Tokens::dark(),
            (Design::Classic, Theme::Light) => Tokens::light(),
            (Design::Plain, Theme::Dark) => Tokens::plain_dark(),
            (Design::Plain, Theme::Light) => Tokens::plain_light(),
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

fn style(theme: Theme, choices: &ColorChoices) -> Style {
    let tokens = Tokens::chosen(theme, choices);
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

/// The chosen colours replace the built-in ones; empty choices bring them all back.
pub fn apply(context: &Context, choices: &ColorChoices) {
    let shared = Arc::new(choices.clone());
    context.data_mut(|data| data.insert_temp(Id::unique(CHOICES_ID), shared));
    for theme in [Theme::Light, Theme::Dark] {
        context.set_style_of(theme, Arc::new(style(theme, choices)));
    }
}

/// Shared: every strip asks for the tokens each frame, which would otherwise copy the maps.
fn chosen(context: &Context) -> Arc<ColorChoices> {
    context
        .data(|data| data.get_temp::<Arc<ColorChoices>>(Id::unique(CHOICES_ID)))
        .unwrap_or_default()
}

/// Group colours, picked in turn for new groups; readable in both themes. The EQ curves take
/// their default colours from here too, but not the colours chosen in their place.
const GROUP_COLORS: [Color32; 6] = [
    Color32::from_rgb(55, 138, 221),
    Color32::from_rgb(216, 90, 48),
    Color32::from_rgb(29, 158, 117),
    Color32::from_rgb(127, 119, 221),
    Color32::from_rgb(186, 117, 23),
    Color32::from_rgb(212, 83, 126),
];

/// The text on a mute that is on.
pub const MUTED_TEXT: Color32 = Color32::WHITE;

/// The colour a strip is drawn in; `None` for a strip without one.
pub fn tint_color(context: &Context, tint: &Tint) -> Option<Color32> {
    match tint {
        Tint::Palette(index) => Some(group_color(context, *index)),
        Tint::Own(hex) => parse_hex(hex),
        Tint::None => None,
    }
}

/// The palette's colour at `index`, or the one chosen in its place.
pub fn group_color(context: &Context, index: u8) -> Color32 {
    let place = index % group_color_count();
    chosen(context)
        .groups
        .get(&group_key(place))
        .copied()
        .unwrap_or_else(|| palette_color(place))
}

/// The built-in palette's colour at `index`.
pub fn palette_color(index: u8) -> Color32 {
    GROUP_COLORS[usize::from(index) % GROUP_COLORS.len()]
}

/// The settings name of the palette place `index` (from 0), counted from 1 as the user sees it.
pub fn group_key(index: u8) -> String {
    (u16::from(index) + 1).to_string()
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

    /// White text on a mute that is on keeps the contrast body text needs (WCAG AA, 4.5:1), in
    /// both themes.
    #[test]
    fn a_mute_that_is_on_carries_readable_white_text() {
        let every_look = [
            Tokens::dark(),
            Tokens::light(),
            Tokens::plain_dark(),
            Tokens::plain_light(),
        ];
        for tokens in every_look {
            let contrast = contrast(MUTED_TEXT, tokens.muted);
            assert!(contrast >= READABLE, "{contrast}");
        }
    }

    /// The contrast body text needs (WCAG AA).
    const READABLE: f32 = 4.5;

    fn contrast(one: Color32, other: Color32) -> f32 {
        let luminance = |color: Color32| {
            let linear = |channel: u8| {
                let value = f32::from(channel) / 255.0;
                if value <= 0.04045 {
                    value / 12.92
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
        };
        let (one, other) = (luminance(one) + 0.05, luminance(other) + 0.05);
        one.max(other) / one.min(other)
    }

    #[test]
    fn the_plain_design_stays_readable_in_both_themes() {
        for tokens in [Tokens::plain_dark(), Tokens::plain_light()] {
            for ground in [tokens.chrome, tokens.card, tokens.field, tokens.hover] {
                for text in [tokens.text, tokens.text_dim] {
                    let contrast = contrast(text, ground);
                    assert!(contrast >= READABLE, "{text:?} on {ground:?}: {contrast}");
                }
            }
            for (text, ground) in [
                (tokens.accent_text, tokens.accent),
                (tokens.danger, tokens.card),
                (tokens.danger, tokens.chrome),
            ] {
                let contrast = contrast(text, ground);
                assert!(contrast >= READABLE, "{text:?} on {ground:?}: {contrast}");
            }
        }
    }

    /// Own colours are the user's, not the design's: a switch must not take them away.
    #[test]
    fn chosen_colours_hold_in_both_designs() {
        for design in [Design::Classic, Design::Plain] {
            let choices = ColorChoices {
                design,
                accent: Some(CHOSEN),
                dark: BTreeMap::from([(CARD.to_owned(), CHOSEN)]),
                ..ColorChoices::default()
            };
            let tokens = Tokens::chosen(Theme::Dark, &choices);
            assert_eq!((tokens.accent, tokens.card), (CHOSEN, CHOSEN));
        }
    }

    #[test]
    fn each_egui_theme_gets_its_own_tokens() {
        let context = Context::default();
        apply(&context, &ColorChoices::default());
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
        let looks = [Design::Classic, Design::Plain]
            .into_iter()
            .flat_map(|design| [(design, Theme::Light), (design, Theme::Dark)]);
        for (design, theme) in looks {
            let choices = ColorChoices {
                design,
                ..ColorChoices::default()
            };
            let visuals = style(theme, &choices).visuals;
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

    fn accent(colour: Color32) -> ColorChoices {
        ColorChoices {
            accent: Some(colour),
            ..ColorChoices::default()
        }
    }

    #[test]
    fn a_chosen_accent_colours_both_themes_and_the_tokens() {
        let context = Context::default();
        apply(&context, &accent(CHOSEN));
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
        apply(&context, &accent(light));
        let tokens = Tokens::current(&context);
        assert_eq!(tokens.accent_text, ink_on(light));
        assert_ne!(tokens.accent_text, Color32::WHITE);
    }

    #[test]
    fn going_back_to_the_default_brings_the_blue_back() {
        let context = Context::default();
        apply(&context, &accent(CHOSEN));
        apply(&context, &ColorChoices::default());
        assert_eq!(
            Tokens::current(&context),
            Tokens::of(context.theme(), Design::Classic)
        );
        assert_eq!(
            context.style_of(Theme::Dark).visuals.selection.bg_fill,
            Tokens::dark().accent
        );
    }

    #[test]
    fn a_base_colour_counts_only_in_its_own_theme() {
        let mut desk = DeskSettings::default();
        desk.colors
            .light
            .insert(TEXT.to_owned(), "#a32060".to_owned());
        let context = Context::default();
        apply(&context, &ColorChoices::of(&desk));
        assert_eq!(
            context.style_of(Theme::Light).visuals.override_text_color,
            Some(CHOSEN)
        );
        assert_eq!(
            context.style_of(Theme::Dark).visuals.override_text_color,
            Some(Tokens::dark().text)
        );
        context.set_theme(ThemePreference::Light);
        assert_eq!(Tokens::current(&context).text, CHOSEN);
    }

    #[test]
    fn a_status_colour_counts_in_both_themes() {
        let mut desk = DeskSettings::default();
        desk.colors
            .status
            .insert(CONNECTED.to_owned(), "#a32060".to_owned());
        let context = Context::default();
        apply(&context, &ColorChoices::of(&desk));
        for preference in [ThemePreference::Light, ThemePreference::Dark] {
            context.set_theme(preference);
            assert_eq!(
                Tokens::current(&context).connected,
                CHOSEN,
                "{preference:?}"
            );
        }
    }

    #[test]
    fn a_chosen_group_colour_recolours_palette_groups_only() {
        let mut desk = DeskSettings::default();
        desk.colors
            .groups
            .insert(group_key(1), "#a32060".to_owned());
        let context = Context::default();
        apply(&context, &ColorChoices::of(&desk));
        assert_eq!(group_color(&context, 1), CHOSEN);
        assert_eq!(tint_color(&context, &Tint::Palette(1)), Some(CHOSEN));
        assert_eq!(group_color(&context, 0), palette_color(0));
        assert_ne!(palette_color(1), CHOSEN, "the built-in palette stays");
    }

    #[test]
    fn colour_entries_that_are_not_colours_count_as_none() {
        let mut desk = DeskSettings::default();
        assert_eq!(ColorChoices::of(&desk), ColorChoices::default());
        desk.accent = Some("#zz0000".to_owned());
        desk.colors.dark.insert(TEXT.to_owned(), "white".to_owned());
        desk.colors
            .dark
            .insert("no such colour".to_owned(), "#a32060".to_owned());
        assert_eq!(ColorChoices::of(&desk), ColorChoices::default());
        desk.accent = Some("#a32060".to_owned());
        assert_eq!(ColorChoices::of(&desk).accent, Some(CHOSEN));
    }
}
