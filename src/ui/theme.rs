//! Light and dark colors, close to GNOME's Adwaita (see Luminance.png).

use eframe::egui::{self, Color32, Stroke, Ui, Visuals};

use crate::settings::Theme;

const ACCENT: Color32 = Color32::from_rgb(0x35, 0x84, 0xe4);

/// Colors the hand-drawn widgets use, derived from the active theme.
pub struct Colors {
    pub accent: Color32,
    pub rail: Color32,
    pub handle: Color32,
    pub handle_border: Color32,
    pub handle_shadow: Color32,
    pub button: Color32,
    pub button_hover: Color32,
    pub button_pressed: Color32,
    pub titlebar: Color32,
    pub card: Color32,
    pub banner: Color32,
    pub shadow: Color32,
    /// Border of an unchecked checkbox: clearly visible on the panel, the
    /// cards and the menus (contrast at least 3:1, WCAG 1.4.11).
    pub checkbox_border: Color32,
}

pub fn colors_for(dark: bool) -> Colors {
    if dark {
        Colors {
            accent: ACCENT,
            rail: Color32::from_gray(0x50),
            handle: Color32::from_gray(0xf0),
            handle_border: Color32::from_gray(0x20),
            handle_shadow: Color32::from_black_alpha(90),
            button: Color32::from_white_alpha(20),
            button_hover: Color32::from_white_alpha(36),
            button_pressed: Color32::from_white_alpha(56),
            titlebar: Color32::from_gray(0x30),
            card: Color32::from_gray(0x36),
            banner: Color32::from_gray(0x42),
            shadow: Color32::from_black_alpha(110),
            checkbox_border: Color32::from_gray(0x9a),
        }
    } else {
        Colors {
            accent: ACCENT,
            rail: Color32::from_gray(0xd5),
            handle: Color32::WHITE,
            handle_border: Color32::from_gray(0xb8),
            handle_shadow: Color32::from_black_alpha(40),
            button: Color32::from_black_alpha(18),
            button_hover: Color32::from_black_alpha(30),
            button_pressed: Color32::from_black_alpha(50),
            titlebar: Color32::from_gray(0xeb),
            card: Color32::WHITE,
            banner: Color32::from_gray(0xde),
            shadow: Color32::from_black_alpha(45),
            checkbox_border: Color32::from_gray(0x80),
        }
    }
}

pub fn colors(ui: &Ui) -> Colors {
    colors_for(ui.visuals().dark_mode)
}

pub fn visuals(theme: Theme) -> Visuals {
    let mut v = match theme {
        Theme::Light => Visuals::light(),
        Theme::Dark => Visuals::dark(),
    };
    let dark = theme == Theme::Dark;
    if dark {
        v.panel_fill = Color32::from_gray(0x24);
        v.window_fill = Color32::from_gray(0x2e);
        v.extreme_bg_color = Color32::from_gray(0x1e);
    } else {
        v.panel_fill = Color32::from_gray(0xfa);
        v.window_fill = Color32::WHITE;
        v.extreme_bg_color = Color32::WHITE;
        v.override_text_color = Some(Color32::from_rgb(0x2e, 0x34, 0x36));
    }
    v.selection.bg_fill = ACCENT;
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    v.hyperlink_color = if dark { Color32::from_rgb(0x78, 0xae, 0xed) } else { Color32::from_rgb(0x1c, 0x71, 0xd8) };
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = 6.0.into();
    }
    v.window_corner_radius = 12.0.into();
    v.menu_corner_radius = 8.0.into();
    v.interact_cursor = Some(egui::CursorIcon::PointingHand);
    v
}

pub fn apply(ctx: &egui::Context, theme: Theme) {
    // Our own choice, not the system's.
    let egui_theme = match theme {
        Theme::Light => egui::Theme::Light,
        Theme::Dark => egui::Theme::Dark,
    };
    ctx.set_theme(egui_theme);
    ctx.set_visuals_of(egui_theme, visuals(theme));
    ctx.all_styles_mut(|style| {
        style.spacing.scroll = egui::style::ScrollStyle::solid();
        style.spacing.scroll.bar_width = 8.0;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG contrast ratio of two opaque colors (1 to 21).
    fn contrast_ratio(a: Color32, b: Color32) -> f32 {
        fn luminance(c: Color32) -> f32 {
            let channel = |v: u8| {
                let v = f32::from(v) / 255.0;
                if v <= 0.040_45 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
        }
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    #[test]
    fn checkbox_border_is_clearly_visible() {
        assert!((contrast_ratio(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 0.01);
        for theme in [Theme::Light, Theme::Dark] {
            let v = visuals(theme);
            let c = colors_for(v.dark_mode);
            // Everything a checkbox is drawn on: the window, the cards, menus.
            for background in [v.panel_fill, v.window_fill, c.card] {
                let ratio = contrast_ratio(c.checkbox_border, background);
                assert!(ratio >= 3.0, "{theme:?}: border contrast {ratio} on {background:?}");
            }
            // egui's own border of an unchecked box is none at all.
            assert_eq!(v.widgets.inactive.bg_stroke.width, 0.0);
        }
    }

    #[test]
    fn light_is_light_and_dark_is_dark() {
        assert!(!visuals(Theme::Light).dark_mode);
        assert!(visuals(Theme::Dark).dark_mode);
        assert!(visuals(Theme::Light).panel_fill.r() > 0xf0);
        assert!(visuals(Theme::Dark).panel_fill.r() < 0x40);
    }
}
