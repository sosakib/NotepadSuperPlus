//! Fonts and colours: turns a [`Theme`] into what the toolkit draws with.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow,
    Stroke, TextFormat, TextStyle, epaint::text::VariationCoords, vec2,
};
use nsp_core::highlight::Token;
use nsp_core::theme::{Rgb, Theme};
use std::sync::Arc;

pub const CASCADIA: &str = "Cascadia Code";
pub const JETBRAINS: &str = "JetBrains Mono";
const ICONS: &str = "icons";
const INTER: &str = "Inter";

/// The steps everything is measured in. DESIGN.md explains when to use which.
pub mod step {
    /// Text: key caps and counters, notes and captions, everything else, a lead, titles of
    /// dialogs, and the start page.
    pub const TINY: f32 = 11.0;
    pub const SMALL: f32 = 12.0;
    pub const BODY: f32 = 13.0;
    pub const LEAD: f32 = 14.0;
    pub const TITLE: f32 = 17.0;
    pub const DISPLAY: f32 = 32.0;

    /// Corners, from the inside out. They share one middle, as on Apple's devices: the corner of
    /// what lies inside is that of what lies around it, less the gap between the two. So the gap
    /// is as wide in the corner as along the sides. The window (26) leaves 8 around a panel (18),
    /// which leaves 4 around a bar or the lens (14), which leaves 4 around a tab (10), which
    /// leaves 4 around a key cap (6). A dialog (22) leaves 8 around a bar, a card or a menu (16)
    /// leaves 6 around a row (10).
    pub const CHIP: f32 = 6.0;
    pub const CONTROL: f32 = 10.0;
    pub const BAR: f32 = 14.0;
    pub const CARD: f32 = 16.0;
    pub const PANEL: f32 = 18.0;
    pub const SHEET: f32 = 22.0;
    /// What macOS gives a window with a toolbar.
    pub const WINDOW: f32 = 26.0;

    /// Heights: rows in lists and menus, controls, and large targets.
    pub const LINE: f32 = 28.0;
    pub const PRESS: f32 = 34.0;
    pub const TALL: f32 = 36.0;
}

pub fn color(c: Rgb) -> Color32 {
    Color32::from_rgb(c.0, c.1, c.2)
}

/// Mixes two colours. `t` is the share of `b`.
pub fn mix(a: Rgb, b: Rgb, t: f32) -> Color32 {
    let m = |a: u8, b: u8| (f32::from(a) * (1.0 - t) + f32::from(b) * t).round() as u8;
    Color32::from_rgb(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

pub fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(ICONS.into()))
}

pub fn ui_font(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn text_format(font: FontId, color: Color32, bold: bool, italic: bool) -> TextFormat {
    TextFormat {
        font_id: font,
        color,
        italics: italic,
        coords: if bold {
            VariationCoords::new([("wght", 700.0)])
        } else {
            VariationCoords::default()
        },
        ..TextFormat::default()
    }
}

/// Text in the interface font at a given weight.
pub fn rich(
    text: impl Into<String>,
    size: f32,
    weight: f32,
    color: Color32,
) -> egui::text::LayoutJob {
    let mut f = text_format(ui_font(size), color, false, false);
    f.coords = VariationCoords::new([("wght", weight)]);
    egui::text::LayoutJob::single_section(text.into(), f)
}

pub fn token_color(t: &Theme, token: Token) -> Color32 {
    let s = &t.syntax;
    color(match token {
        Token::Plain => t.fg_primary,
        Token::Keyword => s.keyword,
        Token::String => s.string,
        Token::Number => s.number,
        Token::Comment => s.comment,
        Token::Function => s.function,
        Token::Type => s.ty,
        Token::Property => s.property,
        Token::Heading => s.heading,
        Token::Link => s.link,
        Token::Meta => s.meta,
        Token::Invalid => s.invalid,
    })
}

/// The bundled fonts, plus the one the user picked if it is installed.
pub fn fonts(custom: Option<(&str, Vec<u8>, u32)>) -> FontDefinitions {
    let mut defs = FontDefinitions::empty();
    let mut add = |name: &str, bytes: &'static [u8]| {
        defs.font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    };
    add(INTER, include_bytes!("../assets/fonts/Inter.ttf"));
    add(CASCADIA, include_bytes!("../assets/fonts/CascadiaCode.ttf"));
    add(
        JETBRAINS,
        include_bytes!("../assets/fonts/JetBrainsMono.ttf"),
    );
    add(ICONS, include_bytes!("../assets/fonts/icons.ttf"));
    let mut family = |f: FontFamily, names: &[&str]| {
        defs.families
            .insert(f, names.iter().map(|n| (*n).to_owned()).collect());
    };
    family(FontFamily::Proportional, &[INTER, ICONS, CASCADIA]);
    family(FontFamily::Monospace, &[CASCADIA, INTER]);
    family(FontFamily::Name(CASCADIA.into()), &[CASCADIA, INTER]);
    family(
        FontFamily::Name(JETBRAINS.into()),
        &[JETBRAINS, CASCADIA, INTER],
    );
    family(FontFamily::Name(ICONS.into()), &[ICONS]);
    if let Some((name, bytes, index)) = custom {
        family(FontFamily::Name(name.into()), &[name, CASCADIA, INTER]);
        let mut data = FontData::from_owned(bytes);
        data.index = index;
        defs.font_data.insert(name.to_owned(), Arc::new(data));
    }
    defs
}

pub fn apply(ctx: &egui::Context, t: &Theme, calm: bool) {
    let theme = if t.dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    ctx.set_theme(theme);
    let mut style = egui::Style {
        visuals: if t.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        },
        ..egui::Style::default()
    };
    style.text_styles = [
        (TextStyle::Small, ui_font(step::TINY)),
        (TextStyle::Body, ui_font(step::BODY)),
        (TextStyle::Button, ui_font(step::BODY)),
        (TextStyle::Heading, ui_font(step::TITLE)),
        (TextStyle::Monospace, FontId::monospace(13.0)),
    ]
    .into();
    style.spacing.item_spacing = vec2(8.0, 4.0);
    style.spacing.button_padding = vec2(10.0, 5.0);
    style.spacing.interact_size = vec2(24.0, 26.0);
    style.spacing.menu_margin = Margin::same(6);
    style.spacing.scroll = egui::style::ScrollStyle::floating();
    style.interaction.tooltip_delay = 0.4;
    style.animation_time = if calm { 0.0 } else { crate::motion::QUICK };
    if calm {
        style.scroll_animation = egui::style::ScrollAnimation::none();
    }
    style.interaction.selectable_labels = false;

    let v = &mut style.visuals;
    let radius = CornerRadius::same(step::CONTROL as u8);
    v.override_text_color = None;
    v.panel_fill = color(t.bg_surface);
    v.window_fill = color(t.bg_raised);
    v.window_stroke = Stroke::new(1.0, color(t.border_strong));
    v.window_corner_radius = CornerRadius::same(step::CARD as u8);
    v.menu_corner_radius = CornerRadius::same(step::CONTROL as u8);
    v.extreme_bg_color = color(t.bg_app);
    v.text_edit_bg_color = Some(color(t.bg_app));
    v.faint_bg_color = color(t.bg_hover);
    v.hyperlink_color = color(t.accent);
    v.warn_fg_color = color(t.warning);
    v.error_fg_color = color(t.danger);
    v.weak_text_color = Some(color(t.fg_muted));
    v.selection.bg_fill = color(t.selection);
    v.selection.stroke = Stroke::new(1.0, color(t.fg_primary));
    v.text_cursor.stroke = Stroke::new(2.0, color(t.fg_primary));
    v.popup_shadow = Shadow {
        offset: [0, 6],
        blur: 20,
        spread: 0,
        color: Color32::from_black_alpha(if t.dark { 110 } else { 40 }),
    };
    v.window_shadow = Shadow {
        offset: [0, 12],
        blur: 40,
        spread: 0,
        color: Color32::from_black_alpha(if t.dark { 140 } else { 60 }),
    };
    let w = &mut v.widgets;
    let set = |w: &mut egui::style::WidgetVisuals, fill: Rgb, edge: Rgb, fg: Rgb| {
        w.bg_fill = color(fill);
        w.weak_bg_fill = color(fill);
        w.bg_stroke = Stroke::new(1.0, color(edge));
        w.fg_stroke = Stroke::new(1.0, color(fg));
        w.corner_radius = radius;
        w.expansion = 0.0;
    };
    set(
        &mut w.noninteractive,
        t.bg_surface,
        t.border_subtle,
        t.fg_primary,
    );
    set(&mut w.inactive, t.bg_app, t.border_strong, t.fg_secondary);
    set(&mut w.hovered, t.bg_hover, t.border_strong, t.fg_primary);
    set(&mut w.active, t.bg_active, t.accent, t.fg_primary);
    set(&mut w.open, t.bg_active, t.border_strong, t.fg_primary);
    ctx.set_style_of(theme, style);
}

/// Fixed width fonts people ask for that can't be bundled.
const WANTED: &[&str] = &[
    "Consolas",
    "Fira Code",
    "SF Mono",
    "Menlo",
    "Monaco",
    "Source Code Pro",
    "IBM Plex Mono",
    "Hack",
    "Ubuntu Mono",
    "DejaVu Sans Mono",
    "Courier New",
];

/// The ones of [`WANTED`] this computer has. Slow: reads the system's font list.
pub fn installed() -> Vec<String> {
    let mut c = fontique::Collection::new(fontique::CollectionOptions::default());
    let has = |n: &&&str| c.family_id(n).is_some();
    WANTED.iter().filter(has).map(|n| (*n).to_owned()).collect()
}

/// The bytes of an installed font, and its index in the file.
pub fn find_font(name: &str) -> Option<(Vec<u8>, u32)> {
    let mut c = fontique::Collection::new(fontique::CollectionOptions::default());
    let family = c.family_by_name(name)?;
    let font = family.default_font()?;
    let bytes = font.load(None)?;
    Some((bytes.as_ref().to_vec(), font.index()))
}
