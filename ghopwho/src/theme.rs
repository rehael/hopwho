//! Colours, fonts and the egui style. The dark preset is the base; the light preset is its
//! negative in OKHSL lightness, so both keep the same hues and the same steps between tones.

use crate::okhsl;
use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Shadow, Stroke,
};
use std::sync::Arc;

/// Text in Inter.
pub const UI: f32 = 13.5;
/// Data in Fira Code.
pub const DATA: f32 = 12.5;

/// How far the signal colours of the light preset are lifted above the plain negative: it
/// keeps them colours instead of near-black inks.
const SIGNAL_LIFT: f32 = 0.10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Theme {
    pub dark: bool,
    /// The window.
    pub background: Color32,
    /// The bars at the top and under headings: one step away from the window.
    pub band: Color32,
    /// Hovered rows and raised fields.
    pub surface: Color32,
    /// Selected rows and pressed fields.
    pub surface_high: Color32,
    /// Hairlines.
    pub line: Color32,
    pub text: Color32,
    pub text_soft: Color32,
    pub text_dim: Color32,
    pub text_faint: Color32,
    pub accent: Color32,
    /// Background of selected text.
    pub selection: Color32,
    pub bad: Color32,
    pub warn: Color32,
    pub good: Color32,
    /// Notes and things that are neither good nor bad.
    pub note: Color32,
}

/// What a colour is for; it decides how the light preset is made from the dark one.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    /// Backgrounds, lines and text: the lightness is turned around.
    Tone,
    /// Accent and state colours: turned around and lifted.
    Signal,
    /// A tinted background: it becomes a light tint.
    Wash,
}

impl Theme {
    pub fn dark() -> Self {
        let rgb = Color32::from_rgb;
        Self {
            dark: true,
            background: rgb(0x1A, 0x19, 0x16),
            band: rgb(0x14, 0x13, 0x10),
            surface: rgb(0x21, 0x20, 0x1D),
            surface_high: rgb(0x29, 0x28, 0x24),
            line: rgb(0x34, 0x33, 0x2F),
            text: rgb(0xE9, 0xE8, 0xE3),
            text_soft: rgb(0xB6, 0xB4, 0xB0),
            text_dim: rgb(0x7D, 0x7C, 0x78),
            text_faint: rgb(0x55, 0x54, 0x50),
            accent: rgb(0x53, 0xA9, 0xFD),
            selection: rgb(0x28, 0x50, 0x77),
            bad: rgb(0xF2, 0x7F, 0x62),
            warn: rgb(0xDA, 0x95, 0x12),
            good: rgb(0x45, 0xBF, 0x7A),
            note: rgb(0xDC, 0x7E, 0xC9),
        }
    }

    pub fn light() -> Self {
        let mut theme = Self::dark();
        theme.dark = false;
        for (_, role, color) in theme.slots() {
            let mut hsl = okhsl::from_srgb([color.r(), color.g(), color.b()]);
            hsl.l = match role {
                Role::Tone => 1.0 - hsl.l,
                Role::Signal => 1.0 - hsl.l + SIGNAL_LIFT,
                Role::Wash => 1.0 - hsl.l / 2.0,
            };
            let [r, g, b] = okhsl::to_srgb(hsl);
            *color = Color32::from_rgb(r, g, b);
        }
        theme
    }

    pub fn preset(name: &str) -> Option<Self> {
        match name.trim().to_lowercase().as_str() {
            "dark" => Some(Self::dark()),
            "light" => Some(Self::light()),
            _ => None,
        }
    }

    pub fn name(&self) -> &'static str {
        if self.dark { "dark" } else { "light" }
    }

    /// Every colour with the name the settings file knows it by.
    fn slots(&mut self) -> [(&'static str, Role, &mut Color32); 15] {
        [
            ("background", Role::Tone, &mut self.background),
            ("band", Role::Tone, &mut self.band),
            ("surface", Role::Tone, &mut self.surface),
            ("surface_high", Role::Tone, &mut self.surface_high),
            ("line", Role::Tone, &mut self.line),
            ("text", Role::Tone, &mut self.text),
            ("text_soft", Role::Tone, &mut self.text_soft),
            ("text_dim", Role::Tone, &mut self.text_dim),
            ("text_faint", Role::Tone, &mut self.text_faint),
            ("accent", Role::Signal, &mut self.accent),
            ("selection", Role::Wash, &mut self.selection),
            ("bad", Role::Signal, &mut self.bad),
            ("warn", Role::Signal, &mut self.warn),
            ("good", Role::Signal, &mut self.good),
            ("note", Role::Signal, &mut self.note),
        ]
    }

    /// The colours as `(name, #RRGGBB)`, in the order of the settings file.
    pub fn colors(&self) -> Vec<(&'static str, String)> {
        self.clone()
            .slots()
            .into_iter()
            .map(|(name, _, c)| (name, format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())))
            .collect()
    }

    /// Sets the colour `name` from `#RRGGBB` or `#RGB`.
    pub fn set(&mut self, name: &str, value: &str) -> Result<(), String> {
        let color =
            parse(value).ok_or_else(|| format!("`{value}` is not a colour like #53A9FD"))?;
        let slot = self.slots().into_iter().find(|(known, ..)| *known == name);
        let (_, _, slot) = slot.ok_or_else(|| format!("there is no colour named `{name}`"))?;
        *slot = color;
        Ok(())
    }

    /// Makes egui's own widgets (the text field, selectable text, scroll bars) match.
    pub fn apply(&self, ctx: &egui::Context) {
        let theme = self.clone();
        ctx.set_theme(if self.dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        ctx.all_styles_mut(move |style| theme.style(style));
    }

    fn style(&self, style: &mut egui::Style) {
        let v = &mut style.visuals;
        v.dark_mode = self.dark;
        v.panel_fill = self.background;
        v.window_fill = self.band;
        v.window_stroke = Stroke::new(1.0, self.line);
        v.window_shadow = Shadow::NONE;
        v.popup_shadow = Shadow::NONE;
        v.window_corner_radius = CornerRadius::same(4);
        v.menu_corner_radius = CornerRadius::same(4);
        v.extreme_bg_color = self.band;
        v.text_edit_bg_color = Some(self.band);
        v.faint_bg_color = self.surface;
        v.override_text_color = Some(self.text);
        v.hyperlink_color = self.accent;
        v.warn_fg_color = self.warn;
        v.error_fg_color = self.bad;
        v.selection.bg_fill = self.selection;
        v.selection.stroke = Stroke::new(1.0, self.accent);
        v.text_cursor.stroke = Stroke::new(1.5, self.accent);
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(3);
            w.expansion = 0.0;
            w.bg_stroke = Stroke::new(1.0, self.line);
            w.fg_stroke = Stroke::new(1.0, self.text_soft);
            w.bg_fill = self.surface;
            w.weak_bg_fill = self.surface;
        }
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, self.text_dim);
        v.widgets.active.bg_stroke = Stroke::new(1.0, self.accent);
        style.spacing.item_spacing = egui::vec2(0.0, 0.0);
        style.interaction.selectable_labels = true;
        style.interaction.multi_widget_text_select = true;
    }
}

fn parse(value: &str) -> Option<Color32> {
    let hex = value.trim().strip_prefix('#')?;
    let digits: Vec<u8> = hex
        .chars()
        .map(|c| c.to_digit(16).map(|d| d as u8))
        .collect::<Option<_>>()?;
    match digits.as_slice() {
        [r, g, b] => Some(Color32::from_rgb(r * 17, g * 17, b * 17)),
        [r1, r2, g1, g2, b1, b2] => {
            Some(Color32::from_rgb(r1 * 16 + r2, g1 * 16 + g2, b1 * 16 + b2))
        }
        _ => None,
    }
}

const INTER: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
const INTER_SEMI: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");
const FIRA: &[u8] = include_bytes!("../assets/fonts/FiraCode-Regular.ttf");
const FIRA_SEMI: &[u8] = include_bytes!("../assets/fonts/FiraCode-SemiBold.ttf");

pub fn ui(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn ui_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("inter-semibold".into()))
}

pub fn data(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn data_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("fira-semibold".into()))
}

/// Registers the fonts; call once at start. egui picks a weight by family, so each weight is
/// a family of its own, with egui's built-in fonts behind it for the glyphs it lacks.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let behind: Vec<String> =
        fonts
            .families
            .values()
            .flatten()
            .cloned()
            .fold(Vec::new(), |mut names, name| {
                if !names.contains(&name) {
                    names.push(name);
                }
                names
            });
    let faces = [
        (
            "inter",
            FontFamily::Proportional,
            FontData::from_static(INTER),
        ),
        (
            "inter-semibold",
            FontFamily::Name("inter-semibold".into()),
            FontData::from_static(INTER_SEMI),
        ),
        (
            "fira",
            FontFamily::Monospace,
            FontData::from_owned(without_ligatures(FIRA)),
        ),
        (
            "fira-semibold",
            FontFamily::Name("fira-semibold".into()),
            FontData::from_owned(without_ligatures(FIRA_SEMI)),
        ),
    ];
    for (name, family, data) in faces {
        fonts.font_data.insert(name.to_owned(), Arc::new(data));
        let mut names = vec![name.to_owned()];
        names.extend(behind.iter().cloned());
        fonts.families.insert(family, names);
    }
    ctx.set_fonts(fonts);
}

/// Fira Code joins `www`, `::` and `->` into ligatures, which misleads in host names and
/// addresses, and egui cannot switch font features off. The substitutions live in the font's
/// GSUB table, so the table is taken out of the font's directory by giving its entry a tag
/// nobody looks for. The new tag sorts where the old one did: readers search the directory
/// by bisection.
fn without_ligatures(font: &[u8]) -> Vec<u8> {
    const HEADER: usize = 12;
    const ENTRY: usize = 16;
    let mut font = font.to_vec();
    let count = font
        .get(4..6)
        .map_or(0, |n| usize::from(u16::from_be_bytes([n[0], n[1]])));
    let directory = HEADER.min(font.len());
    for entry in font[directory..]
        .as_chunks_mut::<ENTRY>()
        .0
        .iter_mut()
        .take(count)
    {
        if entry.starts_with(b"GSUB") {
            entry[..4].copy_from_slice(b"GSU-");
        }
    }
    font
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(c: Color32) -> [u8; 3] {
        [c.r(), c.g(), c.b()]
    }

    #[test]
    fn both_presets_are_readable() {
        for mut theme in [Theme::dark(), Theme::light()] {
            let name = theme.name();
            let background = rgb(theme.background);
            let band = rgb(theme.band);
            for (color, role, value) in theme.slots() {
                let needed = match color {
                    "text" => 7.0,
                    "text_soft" => 4.5,
                    "text_dim" => 3.0,
                    _ if role == Role::Signal => 3.0,
                    _ => continue,
                };
                for under in [background, band] {
                    let contrast = okhsl::contrast(rgb(*value), under);
                    assert!(
                        contrast >= needed,
                        "{name} {color}: {contrast:.2} < {needed}"
                    );
                }
            }
        }
    }

    #[test]
    fn light_is_the_negative_of_dark() {
        let (dark, light) = (Theme::dark(), Theme::light());
        let lightness = |c: Color32| okhsl::from_srgb(rgb(c)).l;
        assert!((lightness(dark.background) + lightness(light.background) - 1.0).abs() < 0.02);
        assert!((lightness(dark.text) + lightness(light.text) - 1.0).abs() < 0.02);
        // The band stays one step away from the window, on the other side.
        assert!(lightness(dark.band) < lightness(dark.background));
        assert!(lightness(light.band) > lightness(light.background));
        // Hues are kept.
        let hue = |c: Color32| okhsl::from_srgb(rgb(c)).h;
        assert!((hue(dark.accent) - hue(light.accent)).abs() < 0.02);
        assert!((hue(dark.warn) - hue(light.warn)).abs() < 0.02);
    }

    #[test]
    fn colours_are_set_by_name() {
        let mut theme = Theme::dark();
        theme.set("accent", "#0af").unwrap();
        assert_eq!(theme.accent, Color32::from_rgb(0, 0xAA, 0xFF));
        theme.set("accent", " #53A9FD ").unwrap();
        assert_eq!(theme, Theme::dark());
        assert!(theme.set("accent", "blue").is_err());
        assert!(theme.set("accnt", "#000").is_err());
        assert_eq!(theme.colors()[0], ("background", "#1A1916".to_owned()));
    }

    #[test]
    fn the_ligature_table_is_hidden() {
        for font in [FIRA, FIRA_SEMI] {
            let tags = |font: &[u8]| -> Vec<[u8; 4]> {
                let count = usize::from(u16::from_be_bytes([font[4], font[5]]));
                (0..count)
                    .map(|i| font[12 + 16 * i..16 + 16 * i].try_into().unwrap())
                    .collect()
            };
            assert!(tags(font).contains(b"GSUB"));
            let hidden = tags(&without_ligatures(font));
            assert!(!hidden.contains(b"GSUB"));
            assert!(hidden.is_sorted(), "the directory must stay sorted");
            assert_eq!(hidden.len(), tags(font).len());
        }
    }
}
