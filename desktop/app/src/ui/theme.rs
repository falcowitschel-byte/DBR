//! Farben, Schriften und Maße der Oberfläche (21_DBR-Gestaltung/GESTALTUNG.md).
//! Farbwerte stehen nur in dieser Datei.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, Theme,
    ThemePreference, Visuals, style::WidgetVisuals,
};

use super::settings::{self, Settings};

/// Linien und Ränder.
pub const LINE: f32 = 1.0;
/// Sichtbarer Tastaturfokus.
pub const FOCUS: f32 = 2.0;
pub const RADIUS: u8 = 4;
/// Höhe von Knöpfen und Listenzeilen.
pub const CLICK_HEIGHT: f32 = 32.0;

/// Schriftgrößen: Fließtext, Nebentext, Seitentitel.
pub const TEXT: f32 = 14.0;
pub const SMALL: f32 = 13.0;
pub const TITLE: f32 = 21.0;

const BOLD: &str = "dbr-fett";

pub struct Palette {
    pub ground: Color32,
    /// Fläche der linken Leiste.
    pub side: Color32,
    pub text: Color32,
    pub quiet: Color32,
    /// Trennlinien und Knopfränder.
    pub divider: Color32,
    /// Reiter, Auswahlmarke, Hauptknopf, Balken „Erforderlich“ und Fokus.
    pub accent: Color32,
    pub accent_hover: Color32,
    pub on_accent: Color32,
    /// Gewählte Zeile und Zeile unter dem Mauszeiger.
    pub hover: Color32,
    pub blocked: Color32,
    pub open: Color32,
    pub covered: Color32,
}

pub(super) const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub static LIGHT: Palette = Palette {
    ground: rgb(0xFFFFFF),
    side: rgb(0xF6F6F8),
    text: rgb(0x1C1A22),
    quiet: rgb(0x5F5C68),
    divider: rgb(0xD9D8DE),
    accent: rgb(0x46318F),
    accent_hover: rgb(0x5A44A8),
    on_accent: rgb(0xFFFFFF),
    hover: rgb(0xECE9F6),
    blocked: rgb(0xA3202B),
    open: rgb(0x7A5200),
    covered: rgb(0x1F6540),
};

pub static DARK: Palette = Palette {
    ground: rgb(0x1A1920),
    side: rgb(0x211F28),
    text: rgb(0xECEAF1),
    quiet: rgb(0xA7A3B3),
    divider: rgb(0x393642),
    accent: rgb(0xB3A3EA),
    accent_hover: rgb(0xC8BCF2),
    on_accent: rgb(0x1A1920),
    hover: rgb(0x342D52),
    blocked: rgb(0xF0908F),
    open: rgb(0xE2B866),
    covered: rgb(0x82C79D),
};

/// Kachel und Heizkörper des Logos (marke/logo), in beiden Darstellungen gleich.
pub const LOGO_TILE: Color32 = rgb(0x46318F);
pub const LOGO_SHAPE: Color32 = rgb(0xFFFFFF);

pub fn palette(dark: bool) -> &'static Palette {
    if dark { &DARK } else { &LIGHT }
}

/// Farben des gerade gezeigten Themas.
pub fn colors(ui: &egui::Ui) -> &'static Palette {
    palette(ui.visuals().dark_mode)
}

pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

/// Hausschrift zuerst, die Standardschriften von egui bleiben als Rückfall.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    for (name, bytes, family) in [
        (
            "dbr-text",
            &include_bytes!("../../assets/DBR-Text.ttf")[..],
            FontFamily::Proportional,
        ),
        (
            BOLD,
            &include_bytes!("../../assets/DBR-Fett.ttf")[..],
            FontFamily::Name(BOLD.into()),
        ),
    ] {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
        let mut chain = vec![name.to_owned()];
        chain.extend(fallback.iter().cloned());
        fonts.families.insert(family, chain);
    }
    fonts
}

fn visuals(dark: bool) -> Visuals {
    let colors = palette(dark);
    let mut visuals = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    visuals.panel_fill = colors.ground;
    visuals.window_fill = colors.ground;
    visuals.extreme_bg_color = colors.ground;
    visuals.selection.bg_fill = colors.hover;
    visuals.selection.stroke = Stroke::new(FOCUS, colors.accent);
    visuals.hyperlink_color = colors.accent;
    let widget = |fill, stroke: Stroke| WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: stroke,
        corner_radius: RADIUS.into(),
        fg_stroke: Stroke::new(1.5_f32, colors.text),
        expansion: 0.0,
    };
    let field = Stroke::new(LINE, colors.quiet);
    visuals.widgets.noninteractive = widget(colors.ground, Stroke::new(LINE, colors.divider));
    visuals.widgets.inactive = widget(colors.ground, field);
    visuals.widgets.hovered = widget(colors.hover, field);
    visuals.widgets.open = visuals.widgets.hovered;
    visuals.widgets.active = widget(colors.ground, Stroke::new(FOCUS, colors.accent));
    visuals
}

pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    // Nennt das System kein Thema, gilt Hell.
    ctx.options_mut(|options| options.fallback_theme = Theme::Light);
    for theme in [Theme::Light, Theme::Dark] {
        ctx.style_mut_of(theme, |style| {
            style.visuals = visuals(theme == Theme::Dark);
            style.text_styles = [
                (TextStyle::Heading, bold(TITLE)),
                (TextStyle::Body, regular(TEXT)),
                (TextStyle::Button, regular(TEXT)),
                (TextStyle::Small, regular(SMALL)),
                (TextStyle::Monospace, FontId::monospace(SMALL)),
            ]
            .into();
            style.spacing.item_spacing = egui::vec2(8.0, 8.0);
            style.spacing.button_padding = egui::vec2(10.0, 6.0);
            style.spacing.interact_size = egui::vec2(72.0, CLICK_HEIGHT);
            style.spacing.icon_width = 18.0;
            style.spacing.icon_width_inner = 10.0;
            // Rollbalken auch ohne Mauszeiger sichtbar, sonst fehlt der Hinweis,
            // dass die Raumliste weitergeht.
            style.spacing.scroll.dormant_handle_opacity = 0.45;
            style.spacing.scroll.foreground_color = true;
        });
    }
}

/// Gemerkte Wahl zwischen Hell und Dunkel. Ohne sie gilt das System.
pub fn load_choice(settings: &Settings) -> ThemePreference {
    match settings.read(settings::THEME).as_deref() {
        Some("dunkel") => ThemePreference::Dark,
        Some("hell") => ThemePreference::Light,
        _ => ThemePreference::System,
    }
}

pub fn store_choice(settings: &Settings, dark: bool) {
    settings.write(settings::THEME, if dark { "dunkel" } else { "hell" });
}
