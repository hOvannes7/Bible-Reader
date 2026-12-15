//! Две темы: тёмная «ночная» и тёплая сепия. Без карточек — страница как лист.
//!
//! `apply()` — единое место, где задаются цвета, размеры шрифтов интерфейса,
//! отступы и масштаб. Проверено по исходникам egui 0.29.1:
//! `Spacing::window_margin` есть, `Visuals::{window_shadow, popup_shadow}` есть,
//! `TextStyle::Small` по умолчанию 9 pt — поэтому задаём явно.

use egui::{vec2, Color32, Context, FontFamily, FontId, Margin, Stroke, TextStyle, Visuals};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeKind {
    #[default]
    Dark,
    #[serde(alias = "light")]
    Sepia,
}

impl ThemeKind {
    pub fn title(self) -> &'static str {
        match self {
            ThemeKind::Dark => "Тёмная",
            ThemeKind::Sepia => "Сепия",
        }
    }
}

#[derive(Clone, Copy)]
pub struct Palette {
    /// Фон окна.
    pub bg: Color32,
    /// «Лист» под текстом (чуть отличается от фона).
    pub page: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub border: Color32,
    pub verse_num: Color32,
}

pub fn palette(kind: ThemeKind) -> Palette {
    match kind {
        ThemeKind::Dark => Palette {
            bg: Color32::from_rgb(0x14, 0x16, 0x1c),
            page: Color32::from_rgb(0x17, 0x19, 0x20),
            panel: Color32::from_rgb(0x12, 0x14, 0x19),
            card: Color32::from_rgb(0x1d, 0x20, 0x29),
            text: Color32::from_rgb(0xd9, 0xdc, 0xe3),
            text_dim: Color32::from_rgb(0x86, 0x8d, 0x9b),
            accent: Color32::from_rgb(0x5b, 0x93, 0xf7),
            accent_soft: Color32::from_rgb(0x23, 0x30, 0x47),
            border: Color32::from_rgb(0x25, 0x29, 0x33),
            verse_num: Color32::from_rgb(0x6c, 0x74, 0x84),
        },
        ThemeKind::Sepia => Palette {
            bg: Color32::from_rgb(0xf4, 0xec, 0xd8),
            page: Color32::from_rgb(0xf7, 0xf0, 0xde),
            panel: Color32::from_rgb(0xef, 0xe6, 0xcf),
            card: Color32::from_rgb(0xec, 0xe2, 0xc8),
            text: Color32::from_rgb(0x3b, 0x32, 0x26),
            text_dim: Color32::from_rgb(0x8a, 0x7a, 0x62),
            accent: Color32::from_rgb(0x9c, 0x5a, 0x2e),
            accent_soft: Color32::from_rgb(0xe6, 0xd6, 0xb8),
            border: Color32::from_rgb(0xdd, 0xd0, 0xb2),
            verse_num: Color32::from_rgb(0xa6, 0x93, 0x72),
        },
    }
}

pub fn visuals(kind: ThemeKind) -> Visuals {
    let p = palette(kind);
    let mut v = match kind {
        ThemeKind::Dark => Visuals::dark(),
        ThemeKind::Sepia => Visuals::light(),
    };
    v.panel_fill = p.bg;
    v.window_fill = p.panel;
    v.extreme_bg_color = p.card;
    v.faint_bg_color = p.card;
    v.override_text_color = Some(p.text);
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = p.accent.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0_f32, p.accent);

    let w = &mut v.widgets;
    for s in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        s.fg_stroke = Stroke::new(1.0_f32, p.text);
        s.rounding = 8.0.into();
    }

    // Фон и разделители «неинтерактивных» элементов.
    w.noninteractive.bg_fill = p.bg;
    w.noninteractive.weak_bg_fill = p.bg;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);

    // Кнопки в покое — плоские, без рамки.
    w.inactive.bg_fill = p.card;
    w.inactive.weak_bg_fill = p.card;
    w.inactive.bg_stroke = Stroke::NONE;

    w.hovered.bg_fill = p.accent_soft;
    w.hovered.weak_bg_fill = p.accent_soft;
    w.hovered.bg_stroke = Stroke::new(1.0_f32, p.accent.gamma_multiply(0.6));

    w.active.bg_fill = p.accent_soft;
    w.active.weak_bg_fill = p.accent_soft;
    w.active.bg_stroke = Stroke::new(1.0_f32, p.accent);

    // `open` — заголовок окна и раскрытые списки. Раньше `weak_bg_fill` оставался
    // серым из стандартной светлой темы — отсюда серая шапка в сепии.
    w.open.bg_fill = p.panel;
    w.open.weak_bg_fill = p.panel;
    w.open.bg_stroke = Stroke::new(1.0_f32, p.border);

    v.window_rounding = 14.0.into();
    v.menu_rounding = 10.0.into();
    v.window_stroke = Stroke::new(1.0_f32, p.border);
    let shadow = egui::epaint::Shadow {
        offset: vec2(0.0, 10.0),
        blur: 30.0,
        spread: 0.0,
        color: Color32::from_black_alpha(if kind == ThemeKind::Dark { 140 } else { 50 }),
    };
    v.window_shadow = shadow;
    v.popup_shadow = shadow;
    v
}

/// Цвета + размеры интерфейса + масштаб.
pub fn apply(ctx: &Context, kind: ThemeKind, ui_scale: f32) {
    ctx.set_visuals(visuals(kind));
    ctx.set_zoom_factor(ui_scale.clamp(0.9, 1.8));

    let mut s = (*ctx.style()).clone();
    s.text_styles.insert(
        TextStyle::Heading,
        FontId::new(24.0, FontFamily::Proportional),
    );
    s.text_styles.insert(
        TextStyle::Body,
        FontId::new(15.5, FontFamily::Proportional),
    );
    s.text_styles.insert(
        TextStyle::Button,
        FontId::new(15.0, FontFamily::Proportional),
    );
    s.text_styles.insert(
        TextStyle::Small,
        FontId::new(12.5, FontFamily::Proportional),
    );
    s.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(14.5, FontFamily::Monospace),
    );

    s.spacing.item_spacing = vec2(10.0, 8.0);
    s.spacing.button_padding = vec2(14.0, 7.0);
    s.spacing.interact_size = vec2(40.0, 32.0);
    s.spacing.slider_width = 180.0;
    s.spacing.window_margin = Margin::same(20.0);
    ctx.set_style(s);
}
