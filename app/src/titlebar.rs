//! Собственная полоса заголовка (вместо системной синей) и ручки изменения
//! размера окна. Требует `.with_decorations(false)` в `ViewportBuilder`.
//!
//! Сверено по исходникам egui 0.29.1: `ViewportCommand::{StartDrag, Minimized,
//! Maximized, Close, BeginResize}`, `ResizeDirection::{North..SouthWest}`,
//! `TopBottomPanel::show_separator_line`, `Response::drag_started_by`.

use crate::theme::{palette, ThemeKind};
use egui::{
    pos2, vec2, Align2, Color32, Context, CursorIcon, FontId, Id, PointerButton, Rect, Sense,
    Stroke, ViewportCommand,
};

const BAR_H: f32 = 38.0;
/// Толщина зоны изменения размера у края окна (в логических пикселях).
const EDGE: f32 = 6.0;
const BTN_W: f32 = 46.0;

#[derive(Clone, Copy, PartialEq)]
enum Cap {
    Minimize,
    Maximize,
    Close,
}

pub fn show(
    ctx: &Context,
    kind: ThemeKind,
    title: &str,
    icon: Option<&egui::TextureHandle>,
) {
    let p = palette(kind);

    egui::TopBottomPanel::top("title_bar")
        .exact_height(BAR_H)
        .frame(egui::Frame::none().fill(p.panel))
        .show_separator_line(false)
        .show(ctx, |ui| {
            let bar = ui.max_rect();
            let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));

            let drag = ui.interact(bar, Id::new("title_drag"), Sense::click_and_drag());
            let screen = ctx.screen_rect();
            let in_edge = !maximized
                && ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| {
                    p.x <= screen.left() + EDGE
                        || p.x >= screen.right() - EDGE
                        || p.y <= screen.top() + EDGE
                });
            if drag.drag_started_by(PointerButton::Primary) && !in_edge {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }
            if drag.double_clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
            }

            let mut text_x = bar.left() + 16.0;
            if let Some(tex) = icon {
                let r = Rect::from_min_size(
                    pos2(bar.left() + 12.0, bar.center().y - 10.0),
                    vec2(20.0, 20.0),
                );
                ui.painter().image(
                    tex.id(),
                    r,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
                text_x = bar.left() + 40.0;
            }
            ui.painter().text(
                pos2(text_x, bar.center().y),
                Align2::LEFT_CENTER,
                title,
                FontId::proportional(13.0),
                p.text_dim,
            );

            ui.painter().line_segment(
                [bar.left_bottom(), bar.right_bottom()],
                Stroke::new(1.0_f32, p.border),
            );

            for (i, cap) in [Cap::Minimize, Cap::Maximize, Cap::Close]
                .into_iter()
                .enumerate()
            {
                let right = bar.right() - BTN_W * (2 - i) as f32;
                let rect =
                    Rect::from_min_size(pos2(right - BTN_W, bar.top()), vec2(BTN_W, bar.height()));
                let resp = ui.interact(rect, Id::new(("caption_btn", i)), Sense::click());
                let hovered = resp.hovered();
                let is_close = cap == Cap::Close;

                if hovered {
                    let bg = if is_close {
                        Color32::from_rgb(0xe8, 0x11, 0x23)
                    } else {
                        p.card
                    };
                    ui.painter().rect_filled(rect, 0.0, bg);
                }
                let fg = if hovered && is_close { Color32::WHITE } else { p.text };
                let stroke = Stroke::new(1.2_f32, fg);
                let c = rect.center();
                let s = 5.0;

                match cap {
                    Cap::Minimize => {
                        ui.painter()
                            .line_segment([pos2(c.x - s, c.y), pos2(c.x + s, c.y)], stroke);
                    }
                    Cap::Maximize => {
                        if maximized {
                            ui.painter().rect_stroke(
                                Rect::from_center_size(pos2(c.x - 1.0, c.y + 1.0), vec2(8.0, 8.0)),
                                0.0,
                                stroke,
                            );
                            ui.painter().rect_stroke(
                                Rect::from_center_size(pos2(c.x + 1.5, c.y - 1.5), vec2(8.0, 8.0)),
                                0.0,
                                stroke,
                            );
                        } else {
                            ui.painter().rect_stroke(
                                Rect::from_center_size(c, vec2(10.0, 10.0)),
                                0.0,
                                stroke,
                            );
                        }
                    }
                    Cap::Close => {
                        ui.painter().line_segment(
                            [pos2(c.x - s, c.y - s), pos2(c.x + s, c.y + s)],
                            stroke,
                        );
                        ui.painter().line_segment(
                            [pos2(c.x - s, c.y + s), pos2(c.x + s, c.y - s)],
                            stroke,
                        );
                    }
                }

                if resp.clicked() {
                    match cap {
                        Cap::Minimize => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
                        Cap::Maximize => {
                            ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized))
                        }
                        Cap::Close => ctx.send_viewport_cmd(ViewportCommand::Close),
                    }
                }
            }
        });
}

/// Изменение размера за край окна: без системной рамки Windows этого не даёт.
///
/// Работает по координатам указателя, БЕЗ отдельного слоя: `egui::Area` с
/// `Order::Foreground` по умолчанию `interactable` и перехватывает drag,
/// а из-за `allocate_rect` её область растягивается на всё окно — тогда
/// клики и перетаскивание перестают доходить до интерфейса.
pub fn resize_by_pointer(ctx: &Context) {
    use egui::ResizeDirection::{self, *};

    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    let r = ctx.screen_rect();
    let t = EDGE;
    let near_l = pos.x <= r.left() + t;
    let near_r = pos.x >= r.right() - t;
    let near_t = pos.y <= r.top() + t;
    let near_b = pos.y >= r.bottom() - t;

    let dir: Option<(ResizeDirection, CursorIcon)> = match (near_l, near_r, near_t, near_b) {
        (true, _, true, _) => Some((NorthWest, CursorIcon::ResizeNwSe)),
        (_, true, true, _) => Some((NorthEast, CursorIcon::ResizeNeSw)),
        (true, _, _, true) => Some((SouthWest, CursorIcon::ResizeNeSw)),
        (_, true, _, true) => Some((SouthEast, CursorIcon::ResizeNwSe)),
        (true, _, _, _) => Some((West, CursorIcon::ResizeHorizontal)),
        (_, true, _, _) => Some((East, CursorIcon::ResizeHorizontal)),
        (_, _, true, _) => Some((North, CursorIcon::ResizeVertical)),
        (_, _, _, true) => Some((South, CursorIcon::ResizeVertical)),
        _ => None,
    };

    if let Some((dir, icon)) = dir {
        ctx.set_cursor_icon(icon);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
        }
    }
}

/// Тонкая рамка вокруг окна без системного оформления. Рисуется на слое, который
/// не принимает ввод, поэтому клики и перетаскивание не затрагивает.
pub fn border(ctx: &Context, kind: ThemeKind) {
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let p = palette(kind);
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        Id::new("window_border"),
    ));
    painter.rect_stroke(
        ctx.screen_rect().shrink(0.5),
        0.0,
        Stroke::new(1.0_f32, p.border.gamma_multiply(1.6)),
    );
}
