//! Интерфейс: тонкая шапка, боковая навигация, «лист» с колонкой текста,
//! сетка книг/глав, поиск и настройки.

use crate::data::Library;
use crate::i18n::{self, Lang};
use crate::search::{self, Reference};
use crate::{icons, theme, BibleApp};
use bible_core::canon::{Group, Testament};
use egui::{
    pos2, vec2, Align, Align2, Color32, ComboBox, CursorIcon, FontFamily, FontId, Frame, Id,
    Layout, Margin, Rect, RichText, Rounding, ScrollArea, Sense, Shape, Stroke, TextEdit, Ui,
    UiBuilder, Vec2,
};
use theme::Palette;

fn p(app: &BibleApp) -> Palette {
    theme::palette(app.settings.theme)
}

fn serif(app: &BibleApp) -> FontFamily {
    if app.settings.font_serif {
        FontFamily::Name("serif".into())
    } else {
        FontFamily::Proportional
    }
}

fn serif_bold() -> FontFamily {
    FontFamily::Name("serif-bold".into())
}

fn book_title(lib: &Library, canon_code: &str, idx: usize) -> String {
    lib.book(idx)
        .map(|b| b.name(canon_code))
        .unwrap_or_else(|| "—".into())
}

/// Язык выбранного перевода. Нужен для шапки текста: «Бытие 1» и
/// «Русский (Синодальный) · глава 1 из 50» при русском Синодальном,
/// даже если интерфейс на армянском.
fn text_lang(app: &BibleApp) -> Lang {
    Lang::from_code(&app.lib.language(&app.settings.translation)).unwrap_or(Lang::Ru)
}

fn group_title(lang: Lang, g: Group) -> &'static str {
    let t = lang.s();
    match g {
        Group::Pentateuch => t.g_pentateuch,
        Group::Historical => t.g_historical,
        Group::Wisdom => t.g_wisdom,
        Group::Prophets => t.g_prophets,
        Group::Gospels => t.g_gospels,
        Group::Acts => t.g_acts,
        Group::Epistles => t.g_epistles,
        Group::Revelation => t.g_revelation,
    }
}

/// Число с пробелом между тысячами: 31 102.
fn group_digits(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('\u{202f}');
        }
        out.push(c);
    }
    out
}

/// Плоская кнопка-значок без рамки.
fn icon_button(ui: &mut Ui, pal: &Palette, glyph: &str, size: f32, enabled: bool) -> egui::Response {
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(glyph).size(size).color(pal.text))
            .frame(false)
            .min_size(Vec2::new(34.0, 34.0)),
    )
}

// ───────────────────────────── шапка ─────────────────────────────

pub fn top_bar(app: &mut BibleApp, ctx: &egui::Context) {
    let pal = p(app);
    let (tr, bk, ch) = (
        app.settings.translation.clone(),
        app.settings.book,
        app.settings.chapter,
    );
    let has_prev = app.lib.prev_chapter(&tr, bk, ch).is_some();
    let has_next = app.lib.next_chapter(&tr, bk, ch).is_some();

    egui::TopBottomPanel::top("topbar")
        .exact_height(56.0)
        .frame(
            Frame::none()
                .fill(pal.bg)
                .inner_margin(Margin::symmetric(12.0, 9.0)),
        )
        .show(ctx, |ui| {
            let rect = ui.max_rect();
            let h = 38.0;
            let compact = rect.width() < 1180.0;

            // Слева — боковая панель.
            let left = Rect::from_min_size(rect.min, Vec2::new(44.0, h));
            ui.allocate_new_ui(UiBuilder::new().max_rect(left), |ui| {
                let label = if app.settings.sidebar_open { "×" } else { "≡" };
                if icon_button(ui, &pal, label, 18.0, true)
                    .on_hover_text(app.settings.lang.s().nav_panel)
                    .clicked()
                {
                    app.settings.sidebar_open = !app.settings.sidebar_open;
                }
            });

            // Центр — «‹  Книга глава ▾  ›».
            let center_rect = Rect::from_center_size(
                pos2(rect.center().x, rect.min.y + h / 2.0),
                Vec2::new(360.0, h),
            );
            ui.allocate_new_ui(UiBuilder::new().max_rect(center_rect), |ui| {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if icon_button(ui, &pal, "‹", 24.0, has_prev)
                        .on_hover_text(app.settings.lang.s().prev_chapter)
                        .clicked()
                    {
                        app.prev_chapter();
                    }
                    let w = (ui.available_width() - 40.0).max(120.0);
                    let title = book_title(&app.lib, text_lang(app).canon_code(), app.settings.book);
                    let btn = egui::Button::new(
                        RichText::new(format!("{title} {}  ▾", app.settings.chapter))
                            .size(15.5)
                            .color(pal.text),
                    )
                    .fill(pal.card)
                    .rounding(Rounding::same(9.0))
                    .min_size(Vec2::new(w, 36.0));
                    if ui
                        .add(btn)
                        .on_hover_text(app.settings.lang.s().choose_book_chapter)
                        .clicked()
                    {
                        app.navigator_open = true;
                        app.nav_book = app.settings.book;
                    }
                    if icon_button(ui, &pal, "›", 24.0, has_next)
                        .on_hover_text(app.settings.lang.s().next_chapter)
                        .clicked()
                    {
                        app.next_chapter();
                    }
                });
            });

            // Справа — поиск, перевод, настройки.
            let rw = if compact { 330.0 } else { 440.0 };
            let right = Rect::from_min_size(pos2(rect.max.x - rw, rect.min.y), Vec2::new(rw, h));
            ui.allocate_new_ui(UiBuilder::new().max_rect(right), |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if icon_button(ui, &pal, "⚙", 18.0, true)
                        .on_hover_text(app.settings.lang.s().settings_tooltip)
                        .clicked()
                    {
                        app.settings_open = !app.settings_open;
                    }
                    let current = app
                        .lib
                        .translation(&app.settings.translation)
                        .map(|t| app.settings.lang.translation_name(&t.id).to_string())
                        .unwrap_or_default();
                    let mut chosen: Option<String> = None;
                    ComboBox::from_id_salt("translation")
                        .selected_text(RichText::new(current).size(14.0))
                        .width(if compact { 168.0 } else { 250.0 })
                        .show_ui(ui, |ui| {
                            for t in app.lib.translations.clone() {
                                let selected = t.id == app.settings.translation;
                                if ui
                                    .selectable_label(
                                        selected,
                                        app.settings.lang.translation_name(&t.id),
                                    )
                                    .clicked()
                                    && !selected
                                {
                                    chosen = Some(t.id.clone());
                                }
                            }
                        });
                    if let Some(id) = chosen {
                        app.switch_translation(&id);
                    }
                    let find = egui::Button::new(RichText::new(app.settings.lang.s().search).size(14.0).color(pal.text))
                        .fill(pal.card)
                        .rounding(Rounding::same(8.0))
                        .min_size(Vec2::new(70.0, 34.0));
                    if ui.add(find).on_hover_text(app.settings.lang.s().search_tooltip).clicked() {
                        app.open_find(ui.ctx());
                    }
                });
            });
        });
}

// ───────────────────────────── боковая панель ─────────────────────────────

pub fn sidebar(app: &mut BibleApp, ctx: &egui::Context) {
    if !app.settings.sidebar_open {
        return;
    }
    let pal = p(app);
    let reveal = std::mem::take(&mut app.reveal_in_sidebar);
    egui::SidePanel::left("sidebar")
        .resizable(false)
        .exact_width(280.0)
        .frame(
            Frame::none()
                .fill(pal.panel)
                .inner_margin(Margin::symmetric(14.0, 14.0)),
        )
        .show(ctx, |ui| {
            ui.add(
                TextEdit::singleline(&mut app.search)
                    .hint_text(app.settings.lang.s().find_book)
                    .font(egui::TextStyle::Body)
                    .margin(vec2(10.0, 8.0))
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(8.0);

            let query = app.search.trim().to_lowercase();
            let mut clicked: Option<usize> = None;
            let current_book = app.settings.book;
            let current_group = app
                .lib
                .books
                .get(current_book)
                .map(|b| (b.testament, b.group));

            ScrollArea::vertical()
                .id_salt("sidebar_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for testament in [Testament::Ot, Testament::Nt] {
                        let title = match testament {
                            Testament::Ot => app.settings.lang.s().ot,
                            Testament::Nt => app.settings.lang.s().nt,
                        };
                        let books = app.lib.testament_books(testament);
                        let mut groups: Vec<(Group, Vec<usize>)> = Vec::new();
                        for idx in books {
                            if let Some(b) = app.lib.books.get(idx) {
                                let g = b.group;
                                match groups.last_mut() {
                                    Some((lg, list)) if *lg == g => list.push(idx),
                                    _ => groups.push((g, vec![idx])),
                                }
                            }
                        }
                        let force_ot = reveal && current_group.is_some_and(|(t, _)| t == testament);
                        egui::CollapsingHeader::new(
                            RichText::new(title).size(15.0).strong().color(pal.text),
                        )
                        .id_salt(format!("t-{}", testament.as_str()))
                        .default_open(true)
                        .open(if force_ot { Some(true) } else { None })
                        .show(ui, |ui| {
                            for (g, list) in &groups {
                                let force_g = reveal && current_group == Some((testament, *g));
                                egui::CollapsingHeader::new(
                                    RichText::new(group_title(app.settings.lang, *g))
                                        .size(13.0)
                                        .color(pal.text_dim),
                                )
                                .id_salt(format!("g-{}-{}", testament.as_str(), g.as_str()))
                                .default_open(true)
                                .open(if force_g { Some(true) } else { None })
                                .show(ui, |ui| {
                                    for idx in list {
                                        let b = match app.lib.books.get(*idx) {
                                            Some(b) => b.clone(),
                                            None => continue,
                                        };
                                        let name = b.name(app.settings.lang.canon_code());
                                        if !query.is_empty()
                                            && !name.to_lowercase().contains(&query)
                                        {
                                            continue;
                                        }
                                        let absent =
                                            app.absent_books.get(*idx).copied().unwrap_or(false);
                                        let selected = *idx == current_book;
                                        let resp = book_row(ui, &pal, &name, selected, absent, app.settings.lang);
                                        if selected && reveal {
                                            resp.scroll_to_me(Some(Align::Center));
                                        }
                                        if resp.clicked() {
                                            clicked = Some(*idx);
                                        }
                                    }
                                });
                            }
                        });
                        ui.add_space(8.0);
                    }
                });

            if let Some(idx) = clicked {
                app.go_to(idx, 1);
            }
        });
}

fn book_row(ui: &mut Ui, pal: &Palette, name: &str, selected: bool, absent: bool, lang: Lang) -> egui::Response {
    let h = 29.0;
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, h), Sense::click());
    if selected {
        ui.painter()
            .rect_filled(rect, Rounding::same(7.0), pal.accent_soft);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, Rounding::same(7.0), pal.card);
    }
    let color = if selected {
        pal.accent
    } else if absent {
        pal.text_dim.gamma_multiply(0.55)
    } else {
        pal.text
    };
    ui.painter().text(
        rect.min + Vec2::new(12.0, h / 2.0),
        Align2::LEFT_CENTER,
        name,
        FontId::proportional(14.5),
        color,
    );
    if absent {
        resp.on_hover_text(lang.s().book_absent)
    } else {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    }
}

// ───────────────────────────── чтение ─────────────────────────────

fn text_job(
    text: &str,
    size: f32,
    line_height: f32,
    family: &FontFamily,
    color: Color32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        text,
        0.0,
        egui::TextFormat {
            font_id: FontId::new(size, family.clone()),
            color,
            line_height: Some(size * line_height),
            ..Default::default()
        },
    );
    job
}

/// Сплошной текст («абзацем»): номера стихов — мелкие, приподнятые.
/// Возвращает положение стиха `focus` (для прокрутки к нему), если он задан.
#[allow(clippy::too_many_arguments)]
fn paragraph_block(
    ui: &mut Ui,
    pal: &Palette,
    settings: &crate::Settings,
    family: &FontFamily,
    size: f32,
    line_height: f32,
    verses: &[crate::data::VerseText],
    col: f32,
    focus: Option<u16>,
) -> Option<Rect> {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = col;
    let mut focus_char: Option<usize> = None;
    let lh = Some(size * line_height);
    let highlight = Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 56);

    let push = |job: &mut egui::text::LayoutJob, s: &str, fmt: egui::TextFormat| {
        job.append(s, 0.0, fmt);
    };

    for v in verses {
        let is_focus = focus == Some(v.n);
        if is_focus {
            focus_char = Some(job.text.chars().count());
        }
        if settings.show_zach {
            if let Some(z) = &v.zach {
                push(
                    &mut job,
                    &format!("{z} "),
                    egui::TextFormat {
                        font_id: FontId::new(9.5, family.clone()),
                        color: pal.text_dim,
                        line_height: lh,
                        valign: Align::TOP,
                        ..Default::default()
                    },
                );
            }
        }
        if settings.show_verse_numbers {
            push(
                &mut job,
                &format!("{}\u{202f}", v.n),
                egui::TextFormat {
                    font_id: FontId::new(11.5, family.clone()),
                    color: pal.verse_num,
                    line_height: lh,
                    valign: Align::TOP,
                    ..Default::default()
                },
            );
        }
        push(
            &mut job,
            &v.t,
            egui::TextFormat {
                font_id: FontId::new(size, family.clone()),
                color: pal.text,
                line_height: lh,
                background: if is_focus { highlight } else { Color32::TRANSPARENT },
                ..Default::default()
            },
        );
        push(
            &mut job,
            " ",
            egui::TextFormat {
                font_id: FontId::new(size, family.clone()),
                color: pal.text,
                line_height: lh,
                ..Default::default()
            },
        );
    }

    let galley = focus_char.map(|_| ui.fonts(|f| f.layout_job(job.clone())));
    // Внутри центрированной колонки метка по умолчанию центрирует строки — задаём
    // левое выравнивание отдельным макетом.
    let resp = ui
        .allocate_ui_with_layout(Vec2::new(col, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.add(egui::Label::new(job).wrap())
        })
        .inner;
    match (focus_char, galley) {
        (Some(idx), Some(galley)) => {
            let r = galley.pos_from_ccursor(egui::text::CCursor::new(idx));
            Some(r.translate(resp.rect.min.to_vec2()))
        }
        _ => None,
    }
}

/// Мелкая пометка «ЗАЧАЛО 5» над стихом, с которого оно начинается.
fn zachalo_marker(ui: &mut Ui, pal: &Palette, lang: Lang, z: &str, indent: f32) {
    ui.horizontal(|ui| {
        ui.add_space(indent);
        ui.label(
            RichText::new(i18n::fill(lang.s().zach_label, &[("z", z)]))
                .size(10.5)
                .strong()
                .color(pal.accent.gamma_multiply(0.75)),
        );
    });
}

pub fn content(app: &mut BibleApp, ctx: &egui::Context) {
    let pal = p(app);
    let book_idx = app.settings.book;
    let chapter_no = app.settings.chapter;
    let tid = app.settings.translation.clone();
    let book_id = app.lib.books[book_idx].id.clone();

    let tlang = text_lang(app);
    let title = book_title(&app.lib, tlang.canon_code(), book_idx);
    let translation = tlang.translation_name(&tid).to_string();
    let chapters_total = app
        .lib
        .book(book_idx)
        .map(|b| b.chapters.max(1))
        .unwrap_or(1);

    let chapter = app.lib.chapter(&tid, &book_id, chapter_no, app.settings.lang);
    let book_absent = app.absent_books.get(book_idx).copied().unwrap_or(false);

    // Подписи на кнопках внизу: куда именно ведут «назад»/«вперёд».
    let prev = app.lib.prev_chapter(&tid, book_idx, chapter_no);
    let next = app.lib.next_chapter(&tid, book_idx, chapter_no);
    let prev_label = prev.map(|(b, c)| format!("←  {} {c}", book_title(&app.lib, text_lang(app).canon_code(), b)));
    let next_label = next.map(|(b, c)| format!("{} {c}  →", book_title(&app.lib, text_lang(app).canon_code(), b)));

    // Новая глава — прокрутка в начало (раньше позиция «переезжала» вместе с кнопкой).
    let view_changed = app.last_view != Some((book_idx, chapter_no));
    app.last_view = Some((book_idx, chapter_no));

    let size = app.settings.font_size;
    let lh = app.settings.line_height;
    let family = serif(app);
    let focus = app.focus_verse;
    let mut pending_focus = app.scroll_to_focus;
    let mut nav: i8 = 0;
    let mut copy: Option<(String, &'static str)> = None;

    egui::CentralPanel::default()
        .frame(Frame::none().fill(pal.page))
        .show(ctx, |ui| {
            let avail_w = ui.available_width();
            let col = app.settings.column_width.min(avail_w - 72.0).max(380.0);

            let mut area = ScrollArea::vertical()
                .id_salt("reader")
                .auto_shrink([false, false]);
            if view_changed {
                area = area.vertical_scroll_offset(0.0);
            }

            area.show(ui, |ui| {
                // Клавиатурная прокрутка: Пробел / PgUp / PgDn / Home / End / ↑ / ↓.
                let typing = ui.ctx().wants_keyboard_input() || app.find.open || app.navigator_open;
                if !typing {
                    let dy = ui.input(|i| {
                        let page = (i.screen_rect().height() - 160.0).max(200.0) * 0.9;
                        let mut dy = 0.0;
                        if i.key_pressed(egui::Key::PageDown)
                            || (i.key_pressed(egui::Key::Space) && !i.modifiers.shift)
                        {
                            dy -= page;
                        }
                        if i.key_pressed(egui::Key::PageUp)
                            || (i.key_pressed(egui::Key::Space) && i.modifiers.shift)
                        {
                            dy += page;
                        }
                        if i.key_pressed(egui::Key::ArrowDown) {
                            dy -= 64.0;
                        }
                        if i.key_pressed(egui::Key::ArrowUp) {
                            dy += 64.0;
                        }
                        if i.key_pressed(egui::Key::Home) {
                            dy += 1.0e7;
                        }
                        if i.key_pressed(egui::Key::End) {
                            dy -= 1.0e7;
                        }
                        dy
                    });
                    if dy != 0.0 {
                        ui.scroll_with_delta(Vec2::new(0.0, dy));
                    }
                }

                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), 0.0),
                    Layout::top_down(Align::Center),
                    |ui| {
                        ui.set_max_width(col);
                        ui.add_space(30.0);

                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(format!("{title} {chapter_no}"))
                                    .size(32.0)
                                    .family(serif_bold())
                                    .color(pal.text),
                            );
                            ui.add_space(3.0);
                            ui.label(
                                RichText::new(i18n::fill(
                                    tlang.s().chapter_subtitle,
                                    &[
                                        ("translation", translation.as_str()),
                                        ("n", &chapter_no.to_string()),
                                        ("m", &chapters_total.to_string()),
                                    ],
                                ))
                                .size(13.0)
                                .color(pal.text_dim),
                            );
                            ui.add_space(14.0);
                            let (r, _) = ui.allocate_exact_size(Vec2::new(44.0, 2.0), Sense::hover());
                            ui.painter()
                                .rect_filled(r, Rounding::same(1.0), pal.accent.gamma_multiply(0.55));
                        });
                        ui.add_space(22.0);

                        match &chapter {
                            Ok(ch) => {
                                if app.settings.paragraph {
                                    let r = paragraph_block(
                                        ui,
                                        &pal,
                                        &app.settings,
                                        &family,
                                        size,
                                        lh,
                                        &ch.verses,
                                        col,
                                        focus,
                                    );
                                    if let (true, Some(r)) = (pending_focus, r) {
                                        ui.scroll_to_rect(r, Some(Align::Center));
                                        pending_focus = false;
                                    }
                                } else {
                                    let gutter = 54.0;
                                    let text_w = (col - gutter - 8.0).max(200.0);
                                    let line_h = size * lh;
                                    for v in &ch.verses {
                                        if app.settings.show_zach {
                                            if let Some(z) = &v.zach {
                                                zachalo_marker(ui, &pal, text_lang(app), z, gutter);
                                            }
                                        }
                                        let bg = ui.painter().add(Shape::Noop);
                                        let row = ui.horizontal_top(|ui| {
                                            ui.spacing_mut().item_spacing.x = 0.0;
                                            // Номер стиха — по центру первой строки текста.
                                            ui.allocate_ui_with_layout(
                                                Vec2::new(gutter, line_h - 5.0),
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    if app.settings.show_verse_numbers {
                                                        ui.add_space(12.0);
                                                        ui.label(
                                                            RichText::new(v.n.to_string())
                                                                .size(12.5)
                                                                .color(pal.verse_num),
                                                        );
                                                    }
                                                },
                                            );
                                            ui.allocate_ui_with_layout(
                                                Vec2::new(text_w, 0.0),
                                                Layout::top_down(Align::Min),
                                                |ui| {
                                                    let resp = ui.add(
                                                        egui::Label::new(text_job(
                                                            &v.t, size, lh, &family, pal.text,
                                                        ))
                                                        .wrap(),
                                                    );
                                                    resp.context_menu(|ui| {
                                                        let reference =
                                                            format!("{title} {chapter_no}:{}", v.n);
                                                        if ui.button(app.settings.lang.s().copy_verse).clicked() {
                                                            copy = Some((v.t.clone(), app.settings.lang.s().verse_copied));
                                                            ui.close_menu();
                                                        }
                                                        if ui.button(app.settings.lang.s().copy_with_ref).clicked() {
                                                            copy = Some((
                                                                format!("{} ({reference})", v.t),
                                                                app.settings.lang.s().verse_ref_copied,
                                                            ));
                                                            ui.close_menu();
                                                        }
                                                        if ui.button(app.settings.lang.s().copy_chapter).clicked() {
                                                            let all: Vec<String> = ch
                                                                .verses
                                                                .iter()
                                                                .map(|x| format!("{} {}", x.n, x.t))
                                                                .collect();
                                                            copy = Some((
                                                                format!(
                                                                    "{title} {chapter_no}\n{}",
                                                                    all.join("\n")
                                                                ),
                                                                app.settings.lang.s().chapter_copied,
                                                            ));
                                                            ui.close_menu();
                                                        }
                                                    });
                                                },
                                            );
                                        });
                                        let rect = row.response.rect.expand2(vec2(8.0, 3.0));
                                        let is_focus = focus == Some(v.n);
                                        let fill = if is_focus {
                                            Some(pal.accent_soft)
                                        } else if ui.rect_contains_pointer(rect) {
                                            Some(pal.card.gamma_multiply(0.7))
                                        } else {
                                            None
                                        };
                                        if let Some(c) = fill {
                                            ui.painter().set(
                                                bg,
                                                Shape::rect_filled(rect, Rounding::same(8.0), c),
                                            );
                                        }
                                        if is_focus && pending_focus {
                                            ui.scroll_to_rect(rect, Some(Align::Center));
                                            pending_focus = false;
                                        }
                                        ui.add_space(8.0);
                                    }
                                }
                            }
                            Err(err) => {
                                let message = if book_absent {
                                    app.settings.lang.s().book_absent_long.to_string()
                                } else {
                                    err.clone()
                                };
                                ui.add_space(40.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(RichText::new(message).size(14.5).color(pal.text_dim));
                                    if !book_absent {
                                        ui.add_space(10.0);
                                        ui.label(
                                            RichText::new(
                                                "bible-fetch fetch --translation ru --books Gen",
                                            )
                                            .size(12.0)
                                            .monospace()
                                            .color(pal.text_dim),
                                        );
                                    }
                                });
                            }
                        }

                        // Навигация внизу: две равные кнопки на всю колонку.
                        ui.add_space(34.0);
                        let bw = ((ui.available_width() - 12.0) / 2.0).max(120.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            let prev_btn = egui::Button::new(
                                RichText::new(prev_label.clone().unwrap_or_else(|| "←".into()))
                                    .size(14.5)
                                    .color(pal.text),
                            )
                            .fill(pal.card)
                            .stroke(Stroke::new(1.0_f32, pal.border))
                            .rounding(Rounding::same(10.0))
                            .min_size(Vec2::new(bw, 48.0));
                            if ui.add_enabled(prev.is_some(), prev_btn).clicked() {
                                nav = -1;
                            }
                            let next_btn = egui::Button::new(
                                RichText::new(next_label.clone().unwrap_or_else(|| "→".into()))
                                    .size(14.5)
                                    .color(Color32::WHITE),
                            )
                            .fill(pal.accent)
                            .stroke(Stroke::NONE)
                            .rounding(Rounding::same(10.0))
                            .min_size(Vec2::new(bw, 48.0));
                            if ui.add_enabled(next.is_some(), next_btn).clicked() {
                                nav = 1;
                            }
                        });
                        ui.add_space(10.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(app.settings.lang.s().hints)
                                    .size(12.0)
                                    .color(pal.text_dim),
                            );
                        });
                        ui.add_space(48.0);
                    },
                );
            });
        });

    // Если стих не нашёлся в этой главе — не держим флаг вечно.
    let _ = pending_focus;
    app.scroll_to_focus = false;
    if let Some((text, msg)) = copy {
        ctx.copy_text(text);
        app.toast(ctx, msg);
    }
    match nav {
        -1 => app.prev_chapter(),
        1 => app.next_chapter(),
        _ => {}
    }
}

// ───────────────────────────── книга и глава ─────────────────────────────

pub fn navigator(app: &mut BibleApp, ctx: &egui::Context) {
    let seen_id = Id::new("nav_seen");
    if !app.navigator_open {
        ctx.data_mut(|d| d.remove_temp::<bool>(seen_id));
        return;
    }
    let fresh = !ctx.data(|d| d.get_temp::<bool>(seen_id)).unwrap_or(false);
    if fresh {
        ctx.data_mut(|d| d.insert_temp(seen_id, true));
        app.nav_query.clear();
    }

    let pal = p(app);
    let tid = app.settings.translation.clone();
    let nav_book = app.nav_book.min(app.lib.books.len().saturating_sub(1));
    let book = app.lib.book(nav_book).cloned();
    let avail: Vec<u16> = book
        .as_ref()
        .map(|b| app.lib.available(&tid, &b.id))
        .unwrap_or_default();

    let mut open = true;
    let mut goto: Option<(usize, u16)> = None;
    let mut pick_book: Option<usize> = None;

    egui::Window::new(app.settings.lang.s().nav_title)
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 70.0))
        .fixed_size(Vec2::new(780.0, 520.0))
        .show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                // Левая колонка — поиск и список книг.
                ui.allocate_ui_with_layout(
                    Vec2::new(290.0, 500.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        let te = ui.add(
                            TextEdit::singleline(&mut app.nav_query)
                                .hint_text(app.settings.lang.s().find_book)
                                .margin(vec2(10.0, 8.0))
                                .desired_width(f32::INFINITY),
                        );
                        if fresh {
                            te.request_focus();
                        }
                        ui.add_space(6.0);
                        let q = app.nav_query.trim().to_lowercase();
                        let mut first_match: Option<usize> = None;
                        ScrollArea::vertical()
                            .id_salt("nav_books")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for idx in 0..app.lib.books.len() {
                                    let b = match app.lib.books.get(idx) {
                                        Some(b) if b.canonical => b.clone(),
                                        _ => continue,
                                    };
                                    let name = b.name(app.settings.lang.canon_code());
                                    if !q.is_empty() && !name.to_lowercase().contains(&q) {
                                        continue;
                                    }
                                    first_match.get_or_insert(idx);
                                    let absent =
                                        app.absent_books.get(idx).copied().unwrap_or(false);
                                    let resp = book_row(ui, &pal, &name, idx == nav_book, absent, app.settings.lang);
                                    if idx == nav_book && fresh {
                                        resp.scroll_to_me(Some(Align::Center));
                                    }
                                    if resp.clicked() {
                                        pick_book = Some(idx);
                                    }
                                }
                            });
                        // Enter в поле поиска — первая найденная книга.
                        if te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            pick_book = first_match;
                        }
                    },
                );

                ui.separator();

                // Правая колонка — главы выбранной книги.
                ui.vertical(|ui| {
                    if let Some(b) = &book {
                        ui.label(
                            RichText::new(b.name(app.settings.lang.canon_code()))
                                .size(22.0)
                                .family(serif_bold())
                                .color(pal.text),
                        );
                        ui.label(
                            RichText::new(i18n::fill(
                                app.settings.lang.s().chapters_short,
                                &[("n", &b.chapters.to_string())],
                            ))
                            .size(13.0)
                            .color(pal.text_dim),
                        );
                        ui.add_space(12.0);
                        if avail.is_empty() {
                            ui.label(
                                RichText::new(format!("{}.", app.settings.lang.s().book_absent))
                                    .size(14.0)
                                    .color(pal.text_dim),
                            );
                        }
                        ScrollArea::vertical()
                            .id_salt("nav_chapters")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(7.0, 7.0);
                                    for ch in 1..=b.chapters {
                                        let selected =
                                            nav_book == app.settings.book && ch == app.settings.chapter;
                                        let have = avail.contains(&ch);
                                        let text = RichText::new(ch.to_string()).size(15.0).color(
                                            if selected {
                                                Color32::WHITE
                                            } else if have {
                                                pal.text
                                            } else {
                                                pal.text_dim.gamma_multiply(0.5)
                                            },
                                        );
                                        let btn = egui::Button::new(text)
                                            .fill(if selected { pal.accent } else { pal.card })
                                            .rounding(Rounding::same(8.0))
                                            .min_size(Vec2::new(48.0, 40.0));
                                        if ui.add(btn).clicked() {
                                            goto = Some((nav_book, ch));
                                        }
                                    }
                                });
                            });
                    }
                });
            });
        });

    if let Some(idx) = pick_book {
        app.nav_book = idx;
    }
    if let Some((b, c)) = goto {
        app.go_to(b, c);
        app.navigator_open = false;
    } else {
        app.navigator_open = open;
    }
}

// ───────────────────────────── настройки ─────────────────────────────

fn section_title(ui: &mut Ui, pal: &Palette, text: &str) {
    ui.add_space(18.0);
    ui.label(
        RichText::new(text.to_uppercase())
            .size(11.5)
            .strong()
            .color(pal.text_dim),
    );
    ui.add_space(8.0);
}

/// Переключатель из равных по ширине кнопок. Возвращает индекс нажатой.
fn segmented(ui: &mut Ui, pal: &Palette, items: &[&str], selected: usize) -> Option<usize> {
    let gap = 6.0;
    let n = items.len() as f32;
    let w = ((ui.available_width() - gap * (n - 1.0)) / n).floor();
    let mut out = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (i, label) in items.iter().enumerate() {
            let sel = i == selected;
            let btn = egui::Button::new(
                RichText::new(*label)
                    .size(14.0)
                    .color(if sel { pal.accent } else { pal.text }),
            )
            .fill(if sel { pal.accent_soft } else { pal.card })
            .stroke(if sel {
                Stroke::new(1.0_f32, pal.accent)
            } else {
                Stroke::NONE
            })
            .rounding(Rounding::same(8.0))
            .min_size(Vec2::new(w, 36.0));
            if ui.add(btn).clicked() {
                out = Some(i);
            }
        }
    });
    out
}

/// Строка «название … значение» и слайдер на всю ширину под ней.
fn slider_row(
    ui: &mut Ui,
    pal: &Palette,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    step: f64,
    shown: String,
) -> egui::Response {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(14.0).color(pal.text));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(shown).size(14.0).color(pal.text_dim));
        });
    });
    ui.spacing_mut().slider_width = (ui.available_width() - 4.0).max(100.0);
    ui.visuals_mut().widgets.inactive.bg_fill = pal.verse_num.gamma_multiply(0.45);
    ui.visuals_mut().widgets.hovered.bg_fill = pal.verse_num.gamma_multiply(0.6);
    let r = ui.add(egui::Slider::new(value, range).step_by(step).show_value(false));
    ui.add_space(8.0);
    r
}

pub fn settings_panel(app: &mut BibleApp, ctx: &egui::Context) {
    if !app.settings_open {
        return;
    }
    let pal = p(app);
    let mut theme_changed = false;

    egui::SidePanel::right("settings")
        .resizable(false)
        .exact_width(360.0)
        .frame(
            Frame::none()
                .fill(pal.panel)
                .stroke(Stroke::new(1.0_f32, pal.border))
                .inner_margin(Margin::symmetric(20.0, 16.0)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(app.settings.lang.s().settings).size(20.0).strong().color(pal.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, &pal, "×", 20.0, true).clicked() {
                        app.settings_open = false;
                    }
                });
            });

            ScrollArea::vertical()
                .id_salt("settings_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;

                    section_title(ui, &pal, app.settings.lang.s().theme);
                    let cur = usize::from(app.settings.theme == theme::ThemeKind::Sepia);
                    if let Some(i) = segmented(ui, &pal, &[app.settings.lang.s().theme_dark, app.settings.lang.s().theme_sepia], cur) {
                        app.settings.theme = if i == 0 {
                            theme::ThemeKind::Dark
                        } else {
                            theme::ThemeKind::Sepia
                        };
                        theme_changed = true;
                    }

                    section_title(ui, &pal, app.settings.lang.s().text_section);
                    let cur = usize::from(!app.settings.font_serif);
                    if let Some(i) = segmented(ui, &pal, &[app.settings.lang.s().serif, app.settings.lang.s().sans], cur) {
                        app.settings.font_serif = i == 0;
                    }
                    ui.add_space(6.0);
                    let shown = format!("{:.0} px", app.settings.font_size);
                    slider_row(ui, &pal, app.settings.lang.s().size, &mut app.settings.font_size, 14.0..=32.0, 1.0, shown);
                    let shown = format!("{:.2}", app.settings.line_height);
                    slider_row(ui, &pal, app.settings.lang.s().line_height, &mut app.settings.line_height, 1.3..=2.2, 0.05, shown);
                    let shown = format!("{:.0} px", app.settings.column_width);
                    slider_row(ui, &pal, app.settings.lang.s().column_width, &mut app.settings.column_width, 480.0..=960.0, 10.0, shown);

                    let cur = usize::from(app.settings.paragraph);
                    if let Some(i) = segmented(ui, &pal, &[app.settings.lang.s().by_verse, app.settings.lang.s().paragraph], cur) {
                        app.settings.paragraph = i == 1;
                    }
                    ui.add_space(6.0);
                    ui.checkbox(
                        &mut app.settings.show_verse_numbers,
                        RichText::new(app.settings.lang.s().show_numbers).size(14.0).color(pal.text),
                    );
                    ui.checkbox(
                        &mut app.settings.show_zach,
                        RichText::new(app.settings.lang.s().show_zach).size(14.0).color(pal.text),
                    );

                    section_title(ui, &pal, app.settings.lang.s().interface);
                    let shown = format!("{:.0}%", app.settings.ui_scale * 100.0);
                    let r = slider_row(ui, &pal, app.settings.lang.s().scale, &mut app.settings.ui_scale, 0.9..=1.6, 0.05, shown);
                    // Применяем после отпускания ползунка: иначе панель «убегает» из-под курсора.
                    if r.drag_stopped() || (r.changed() && !r.dragged()) {
                        theme_changed = true;
                    }

                    section_title(ui, &pal, app.settings.lang.s().language);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.spacing_mut().item_spacing.y = 6.0;
                        for l in Lang::ALL {
                            let selected = app.settings.lang == l;
                            if ui
                                .selectable_label(selected, l.native_name())
                                .clicked()
                                && !selected
                            {
                                app.settings.lang = l;
                            }
                        }
                    });
                    ui.add_space(6.0);

                    section_title(ui, &pal, app.settings.lang.s().app_icon);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        for v in icons::VARIANTS {
                            let tex = app.icon_textures.entry(v.id).or_insert_with(|| {
                                ctx.load_texture(
                                    format!("icon-{}", v.id),
                                    icons::paint(v.id),
                                    egui::TextureOptions::LINEAR,
                                )
                            });
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::splat(46.0), Sense::click());
                            let selected = app.settings.icon == v.id;
                            if selected {
                                ui.painter().rect(
                                    rect.expand(2.0),
                                    Rounding::same(10.0),
                                    pal.accent_soft,
                                    Stroke::new(1.5_f32, pal.accent),
                                );
                            } else if resp.hovered() {
                                ui.painter()
                                    .rect_filled(rect.expand(2.0), Rounding::same(10.0), pal.card);
                            }
                            ui.painter().image(
                                tex.id(),
                                rect.shrink(5.0),
                                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                                Color32::WHITE,
                            );
                            if resp.on_hover_text(app.settings.lang.icon_title(v.id)).clicked() {
                                app.settings.icon = v.id.to_string();
                            }
                        }
                    });

                    section_title(ui, &pal, app.settings.lang.s().library);
                    ui.add(
                        egui::Label::new(
                            RichText::new(app.lib.root.display().to_string())
                                .size(12.0)
                                .color(pal.text_dim),
                        )
                        .truncate(),
                    )
                    .on_hover_text(app.lib.root.display().to_string());
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new(RichText::new(app.settings.lang.s().refresh).size(13.5))
                                    .rounding(Rounding::same(8.0))
                                    .min_size(Vec2::new(0.0, 34.0)),
                            )
                            .on_hover_text(app.settings.lang.s().refresh_tooltip)
                            .clicked()
                        {
                            app.reload_library();
                            app.toast(ctx, app.settings.lang.s().library_updated);
                        }
                        if ui
                            .add(
                                egui::Button::new(RichText::new(app.settings.lang.s().about).size(13.5))
                                    .rounding(Rounding::same(8.0))
                                    .min_size(Vec2::new(0.0, 34.0)),
                            )
                            .clicked()
                        {
                            app.about_open = true;
                        }
                    });
                    ui.add_space(24.0);
                });
        });

    if theme_changed {
        app.apply_theme(ctx);
    }
}

// ───────────────────────────── поиск ─────────────────────────────

fn match_job(
    text: &str,
    lang: &str,
    terms: &[String],
    pal: &Palette,
    family: &FontFamily,
    size: f32,
) -> egui::text::LayoutJob {
    let mask = search::highlight_mask(text, lang, terms);
    let chars: Vec<char> = text.chars().collect();
    // Окно вокруг первого совпадения, чтобы оно не уехало за край двух строк.
    let first = mask.iter().position(|m| *m).unwrap_or(0);
    let start = if chars.len() > 240 { first.saturating_sub(70) } else { 0 };
    let end = (start + 260).min(chars.len());

    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_rows = 3;
    job.wrap.overflow_character = Some('…');
    let accent_bg = Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 64);
    let font = FontId::new(size, family.clone());
    let normal = egui::TextFormat {
        font_id: font.clone(),
        color: pal.text,
        line_height: Some(size * 1.5),
        ..Default::default()
    };
    let hit = egui::TextFormat {
        font_id: font,
        color: pal.accent,
        background: accent_bg,
        line_height: Some(size * 1.5),
        ..Default::default()
    };
    if start > 0 {
        job.append("… ", 0.0, normal.clone());
    }
    let mut i = start;
    while i < end {
        let m = mask[i];
        let mut j = i;
        while j < end && mask[j] == m {
            j += 1;
        }
        let run: String = chars[i..j].iter().collect();
        job.append(&run, 0.0, if m { hit.clone() } else { normal.clone() });
        i = j;
    }
    if end < chars.len() {
        job.append(" …", 0.0, normal);
    }
    job
}

pub fn find_window(app: &mut BibleApp, ctx: &egui::Context) {
    if !app.find.open {
        return;
    }
    app.find
        .ensure_index(ctx, app.lib.search_source(&app.settings.translation));
    app.find.poll();
    app.find.recompute(&app.lib.books);

    let pal = p(app);
    let lang = app.lib.language(&app.settings.translation);
    let tname = app
        .settings
        .lang
        .translation_name(&app.settings.translation)
        .to_string();
    let family = serif(app);

    // Клавиши: ↑/↓ — выбор, Enter — перейти.
    let (down, up, enter) = ctx.input(|i| {
        (
            i.key_pressed(egui::Key::ArrowDown),
            i.key_pressed(egui::Key::ArrowUp),
            i.key_pressed(egui::Key::Enter),
        )
    });
    let rows = app.find.rows();
    if rows > 0 {
        if down {
            app.find.selected = (app.find.selected + 1).min(rows - 1);
            app.find.scroll_to_selected = true;
        }
        if up {
            app.find.selected = app.find.selected.saturating_sub(1);
            app.find.scroll_to_selected = true;
        }
    }

    let mut go: Option<(usize, u16, Option<u16>)> = None;
    let mut close = false;
    let ts = search::terms(&app.find.query, &lang);

    egui::Window::new("find_window")
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 64.0))
        .frame(
            Frame::window(&ctx.style())
                .inner_margin(Margin::same(18.0))
                .rounding(Rounding::same(14.0)),
        )
        .show(ctx, |ui| {
            ui.set_width(724.0);
            ui.horizontal(|ui| {
                let te = ui.add(
                    TextEdit::singleline(&mut app.find.query)
                        .hint_text(
                            RichText::new(i18n::fill(
                                app.settings.lang.s().search_placeholder,
                                &[("tname", tname.as_str())],
                            ))
                                .color(pal.text_dim),
                        )
                        .font(FontId::proportional(18.0))
                        .margin(vec2(12.0, 10.0))
                        .desired_width(ui.available_width() - 44.0),
                );
                if app.find.want_focus {
                    te.request_focus();
                    app.find.want_focus = false;
                }
                if icon_button(ui, &pal, "×", 20.0, true).clicked() {
                    close = true;
                }
            });
            ui.add_space(8.0);

            // Строка состояния.
            ui.horizontal(|ui| {
                if app.find.is_building() {
                    ui.spinner();
                    ui.label(RichText::new(app.settings.lang.s().search_indexing).size(13.0).color(pal.text_dim));
                } else if app.find.query.trim().is_empty() {
                    ui.label(
                        RichText::new(app.settings.lang.s().search_examples)
                            .size(13.0)
                            .color(pal.text_dim),
                    );
                } else if app.find.total == 0 && app.find.reference.is_none() {
                    ui.label(RichText::new(app.settings.lang.s().nothing_found).size(13.0).color(pal.text_dim));
                } else if app.find.total > search::MAX_SHOWN {
                    ui.label(
                        RichText::new(i18n::fill(
                            app.settings.lang.s().found_first,
                            &[
                                ("total", &group_digits(app.find.total)),
                                ("shown", &search::MAX_SHOWN.to_string()),
                            ],
                        ))
                        .size(13.0)
                        .color(pal.text_dim),
                    );
                } else if app.find.total > 0 {
                    ui.label(
                        RichText::new(i18n::fill(
                            app.settings.lang.s().found,
                            &[("n", &group_digits(app.find.total))],
                        ))
                            .size(13.0)
                            .color(pal.text_dim),
                    );
                }
            });

            if rows > 0 {
                ui.add_space(6.0);
                ScrollArea::vertical()
                    .id_salt("find_results")
                    .max_height(440.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        let has_ref = app.find.reference.is_some();
                        for row in 0..rows {
                            let selected = row == app.find.selected;
                            let (title, body, target): (String, Option<egui::text::LayoutJob>, (usize, u16, Option<u16>)) =
                                if has_ref && row == 0 {
                                    let r: Reference = app.find.reference.unwrap();
                                    let name = book_title(&app.lib, app.settings.lang.canon_code(), r.book);
                                    let label = match r.verse {
                                        Some(v) => format!("{name} {}:{v}", r.chapter),
                                        None => format!("{name} {}", r.chapter),
                                    };
                                    (
                                        i18n::fill(
                                            app.settings.lang.s().go_to,
                                            &[("label", &label)],
                                        ),
                                        None,
                                        (r.book, r.chapter, r.verse),
                                    )
                                } else {
                                    let k = if has_ref { row - 1 } else { row };
                                    let Some(index) = app.find.index().cloned() else { continue };
                                    let Some(&ei) = app.find.results.get(k) else { continue };
                                    let e = &index.entries[ei];
                                    let name = book_title(&app.lib, app.settings.lang.canon_code(), e.book);
                                    (
                                        format!("{name} {}:{}", e.chapter, e.verse),
                                        Some(match_job(&e.text, &lang, &ts, &pal, &family, 16.0)),
                                        (e.book, e.chapter, Some(e.verse)),
                                    )
                                };

                            let bg = ui.painter().add(Shape::Noop);
                            let frame = Frame::none()
                                .rounding(Rounding::same(9.0))
                                .inner_margin(Margin::symmetric(12.0, 8.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(
                                        RichText::new(title)
                                            .size(13.5)
                                            .strong()
                                            .color(if body.is_none() { pal.accent } else { pal.text_dim }),
                                    );
                                    if let Some(job) = body {
                                        ui.add(egui::Label::new(job).wrap().selectable(false));
                                    }
                                });
                            let resp = frame.response.interact(Sense::click());
                            let fill = if selected {
                                Some(pal.accent_soft)
                            } else if resp.hovered() {
                                Some(pal.card)
                            } else {
                                None
                            };
                            if let Some(c) = fill {
                                ui.painter()
                                    .set(bg, Shape::rect_filled(resp.rect, Rounding::same(9.0), c));
                            }
                            if selected && app.find.scroll_to_selected {
                                resp.scroll_to_me(None);
                            }
                            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                go = Some(target);
                            }
                            if selected && enter {
                                go = Some(target);
                            }
                        }
                        app.find.scroll_to_selected = false;
                    });
            }
        });

    if let Some((b, c, v)) = go {
        app.jump(b, c, v);
        app.find.open = false;
    } else if close {
        app.find.open = false;
    }
}

// ───────────────────────────── о приложении, уведомления ─────────────────────────────

pub fn about_window(app: &mut BibleApp, ctx: &egui::Context) {
    if !app.about_open {
        return;
    }
    let pal = p(app);
    let mut open = true;
    egui::Window::new(app.settings.lang.s().about)
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(470.0)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(RichText::new("Bible Reader").size(18.0).strong().color(pal.text));
            ui.label(
                RichText::new(app.settings.lang.s().about_intro)
                    .size(12.5)
                    .color(pal.text_dim),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new(app.settings.lang.s().about_translations)
                    .size(11.0)
                    .strong()
                    .color(pal.text_dim),
            );
            for id in Lang::TRANSLATION_IDS {
                let line = format!(
                    "• {}",
                    app.settings.lang.translation_name(id)
                );
                ui.label(RichText::new(line).size(12.0).color(pal.text));
            }
            ui.add_space(8.0);
            ui.label(
                RichText::new(app.settings.lang.s().about_add)
                    .size(11.0)
                    .strong()
                    .color(pal.text_dim),
            );
            ui.label(
                RichText::new(app.settings.lang.s().about_add_text)
                    .size(12.0)
                    .color(pal.text),
            );
        });
    app.about_open = open;
}

pub fn toast(app: &mut BibleApp, ctx: &egui::Context) {
    let now = ctx.input(|i| i.time);
    if let Some((text, until)) = app.toast.clone() {
        if now > until {
            app.toast = None;
            return;
        }
        let pal = theme::palette(app.settings.theme);
        egui::Area::new("toast".into())
            .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-20.0, -20.0))
            .show(ctx, |ui| {
                Frame::none()
                    .fill(pal.card)
                    .rounding(Rounding::same(10.0))
                    .inner_margin(Margin::symmetric(14.0, 10.0))
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .show(ui, |ui| {
                        ui.label(RichText::new(text).size(12.0).color(pal.text));
                    });
            });
        ctx.request_repaint_after(std::time::Duration::from_millis(120));
    }
}
