//! Читалка Библии: главное окно, навигация, две темы, смена иконки.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod data;
mod icons;
mod i18n;
mod search;
mod theme;
mod titlebar;
mod ui;

use data::Library;
use egui::{Context, ViewportCommand};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use theme::ThemeKind;

#[derive(Clone, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub theme: ThemeKind,
    #[serde(default = "yes")]
    pub font_serif: bool,
    #[serde(default = "default_font_size")]
    pub font_size: f32,
    #[serde(default = "default_line_height")]
    pub line_height: f32,
    #[serde(default = "default_column")]
    pub column_width: f32,
    #[serde(default = "default_ui_scale")]
    pub ui_scale: f32,
    #[serde(default)]
    pub paragraph: bool,
    #[serde(default = "yes")]
    pub show_verse_numbers: bool,
    #[serde(default = "yes")]
    pub show_zach: bool,
    #[serde(default = "default_icon")]
    pub icon: String,
    #[serde(default = "default_translation")]
    pub translation: String,
    #[serde(default)]
    pub book: usize,
    #[serde(default = "default_chapter")]
    pub chapter: u16,
    #[serde(default = "yes")]
    pub sidebar_open: bool,
    #[serde(default)]
    pub settings_open: bool,
    #[serde(default)]
    pub lang: i18n::Lang,
}

fn yes() -> bool {
    true
}
fn default_icon() -> String {
    "book-1".into()
}
fn default_font_size() -> f32 {
    20.5
}
fn default_line_height() -> f32 {
    1.75
}
fn default_column() -> f32 {
    700.0
}
fn default_ui_scale() -> f32 {
    1.15
}
fn default_translation() -> String {
    "ru".into()
}
fn default_chapter() -> u16 {
    1
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: ThemeKind::Dark,
            font_serif: true,
            font_size: default_font_size(),
            line_height: default_line_height(),
            column_width: default_column(),
            ui_scale: default_ui_scale(),
            paragraph: false,
            show_verse_numbers: true,
            show_zach: true,
            icon: default_icon(),
            translation: default_translation(),
            book: 0,
            chapter: 1,
            sidebar_open: true,
            settings_open: false,
            lang: i18n::Lang::Ru,
        }
    }
}

pub fn settings_path() -> PathBuf {
    if let Some(dirs) = directories::ProjectDirs::from("ru", "bible-reader", "BibleReader") {
        let dir = dirs.config_dir().to_path_buf();
        let _ = std::fs::create_dir_all(&dir);
        return dir.join("settings.json");
    }
    PathBuf::from("settings.json")
}

fn load_settings() -> Settings {
    let path = settings_path();
    match std::fs::read_to_string(&path) {
        Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
        Err(_) => Settings::default(),
    }
}

pub struct BibleApp {
    pub lib: Library,
    pub settings: Settings,
    pub search: String,
    pub settings_open: bool,
    pub about_open: bool,
    pub navigator_open: bool,
    pub nav_book: usize,
    pub jump_to: String,
    /// Запрос в окне «Книга и глава».
    pub nav_query: String,
    pub last_error: Option<String>,
    pub icon_name: String,
    pub toast: Option<(String, f64)>,
    /// Полнотекстовый поиск (Ctrl+F).
    pub find: search::FindState,
    /// Текстуры иконок для настроек — создаются один раз, а не каждый кадр.
    pub icon_textures: HashMap<&'static str, egui::TextureHandle>,
    /// Какая глава показана в прошлом кадре: при смене прокрутка возвращается наверх.
    pub last_view: Option<(usize, u16)>,
    /// Стих, к которому перешли из поиска: подсвечивается и центрируется.
    pub focus_verse: Option<u16>,
    pub scroll_to_focus: bool,
    /// Книги, которых нет в выбранном переводе (по индексу книги).
    pub absent_books: Vec<bool>,
    /// Прокрутить боковую панель к текущей книге (после перехода из поиска и т. п.).
    pub reveal_in_sidebar: bool,
}

impl BibleApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let settings = load_settings();
        let panel_open = settings.settings_open;
        let mut app = BibleApp {
            lib: Library::load(),
            settings,
            search: String::new(),
            settings_open: panel_open,
            about_open: false,
            navigator_open: false,
            nav_book: 0,
            jump_to: String::new(),
            nav_query: String::new(),
            last_error: None,
            icon_name: String::new(),
            toast: None,
            find: search::FindState::default(),
            icon_textures: HashMap::new(),
            last_view: None,
            focus_verse: None,
            scroll_to_focus: false,
            absent_books: Vec::new(),
            reveal_in_sidebar: true,
        };
        // Шаг колеса 40 px — это ровно одна строка текста; на 1440p кажется, что
        // страница не двигается. Поле живёт в `Options` (в 0.29 именно там).
        cc.egui_ctx.options_mut(|o| o.line_scroll_speed = 110.0);
        app.apply_theme(&cc.egui_ctx);
        app.sync_icon(&cc.egui_ctx);
        app.setup_fonts(&cc.egui_ctx);
        app.clamp_position();
        app.refresh_absent();
        app.nav_book = app.settings.book;
        app
    }

    /// Пересчитывает, каких книг нет в выбранном переводе (для серых строк в сайдбаре).
    pub fn refresh_absent(&mut self) {
        let tid = self.settings.translation.clone();
        let ids: Vec<String> = self.lib.books.iter().map(|b| b.id.clone()).collect();
        self.absent_books = ids
            .iter()
            .map(|id| self.lib.available(&tid, id).is_empty())
            .collect();
    }

    /// Перечитывает хранилище с диска (кнопка в настройках).
    pub fn reload_library(&mut self) {
        self.lib = Library::load();
        self.clamp_position();
        self.refresh_absent();
        self.find.status = search::Status::Idle;
    }

    pub fn open_find(&mut self, ctx: &Context) {
        self.find.open = true;
        self.find.want_focus = true;
        self.find
            .ensure_index(ctx, self.lib.search_source(&self.settings.translation));
    }

    /// Переход к месту из поиска/ссылки: открывает главу и подсвечивает стих.
    pub fn jump(&mut self, book: usize, chapter: u16, verse: Option<u16>) {
        self.go_to(book, chapter);
        self.focus_verse = verse;
        self.scroll_to_focus = verse.is_some();
    }

    pub fn clamp_position(&mut self) {
        if self.lib.book(self.settings.book).is_none() {
            self.settings.book = self
                .lib
                .books
                .iter()
                .position(|b| b.id == "Gen" && b.canonical)
                .unwrap_or(0);
        }
        let max = self
            .lib
            .book(self.settings.book)
            .map(|b| b.chapters.max(1))
            .unwrap_or(1);
        if self.settings.chapter == 0 || self.settings.chapter > max {
            self.settings.chapter = 1;
        }
        if self.lib.translation(&self.settings.translation).is_none() {
            self.settings.translation = self
                .lib
                .translations
                .first()
                .map(|t| t.id.clone())
                .unwrap_or_else(|| "ru".into());
        }
    }

    pub fn save_settings(&self) {
        let path = settings_path();
        let mut s = self.settings.clone();
        s.settings_open = self.settings_open;
        if let Ok(raw) = serde_json::to_string_pretty(&s) {
            let _ = std::fs::write(path, raw);
        }
    }

    pub fn apply_theme(&self, ctx: &Context) {
        // eframe подхватывает системную тему, поэтому задаём предпочтение явно,
        // иначе наши цвета перебиваются на первом кадре.
        let pref = match self.settings.theme {
            ThemeKind::Dark => egui::ThemePreference::Dark,
            ThemeKind::Sepia => egui::ThemePreference::Light,
        };
        ctx.set_theme(pref);
        ctx.options_mut(|o| o.theme_preference = pref);
        theme::apply(ctx, self.settings.theme, self.settings.ui_scale);
    }

    pub fn setup_fonts(&mut self, ctx: &Context) {
        let mut fonts = egui::FontDefinitions::default();
        let serif = egui::FontFamily::Name("serif".into());
        let serif_bold = egui::FontFamily::Name("serif-bold".into());

        // PT Serif (OFL) встроен в бинарь — текст Писания в нём.
        fonts.font_data.insert(
            "pt-serif".into(),
            egui::FontData::from_static(include_bytes!("../assets/pt-serif-regular.ttf")),
        );
        fonts.font_data.insert(
            "pt-serif-bold".into(),
            egui::FontData::from_static(include_bytes!("../assets/pt-serif-bold.ttf")),
        );

        // Интерфейсные и fallback-шрифты: кириллица, греческий, армянский, CJK.
        let mut fallback = Vec::new();
        for (i, path) in [
            "C:\\Windows\\Fonts\\segoeui.ttf",
            "C:\\Windows\\Fonts\\seguisym.ttf",
            "C:\\Windows\\Fonts\\arial.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
        ]
        .iter()
        .enumerate()
        {
            if let Ok(bytes) = std::fs::read(path) {
                let name = format!("ui{i}");
                fonts
                    .font_data
                    .insert(name.clone(), egui::FontData::from_owned(bytes));
                fallback.push(name);
            }
        }
        for path in [
            "C:\\Windows\\Fonts\\msyh.ttc",
            "C:\\Windows\\Fonts\\simsun.ttc",
            "/System/Library/Fonts/PingFang.ttc",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        ] {
            if let Ok(bytes) = std::fs::read(path) {
                fonts.font_data.insert(
                    "cjk".into(),
                    egui::FontData {
                        font: bytes.into(),
                        index: 0,
                        tweak: egui::FontTweak::default(),
                    },
                );
                fallback.push("cjk".into());
                break;
            }
        }

        let mut ui_list = fallback.clone();
        ui_list.extend(
            fonts
                .families
                .get(&egui::FontFamily::Proportional)
                .cloned()
                .unwrap_or_default(),
        );
        fonts
            .families
            .insert(egui::FontFamily::Proportional, ui_list.clone());
        fonts.families.insert(egui::FontFamily::Monospace, ui_list);

        let mut serif_list = vec!["pt-serif".to_string()];
        serif_list.extend(fallback.clone());
        fonts.families.insert(serif, serif_list);

        let mut bold_list = vec!["pt-serif-bold".to_string(), "pt-serif".to_string()];
        bold_list.extend(fallback);
        fonts.families.insert(serif_bold, bold_list);

        ctx.set_fonts(fonts);
    }

    /// Текстура текущей иконки для шапки окна (кэшируется).
    pub fn current_icon_texture(&mut self, ctx: &Context) -> egui::TextureHandle {
        let v = icons::variant(&self.settings.icon);
        self.icon_textures
            .entry(v.id)
            .or_insert_with(|| {
                ctx.load_texture(
                    format!("icon-{}", v.id),
                    icons::paint(v.id),
                    egui::TextureOptions::LINEAR,
                )
            })
            .clone()
    }

    pub fn sync_icon(&mut self, ctx: &Context) {
        if self.icon_name == self.settings.icon {
            return;
        }
        let data = icons::icon_data(&self.settings.icon);
        ctx.send_viewport_cmd(ViewportCommand::Icon(Some(data)));
        #[cfg(windows)]
        icons::set_big_window_icon(&self.settings.icon, 64);
        self.icon_name = self.settings.icon.clone();
    }

    pub fn toast(&mut self, ctx: &Context, text: impl Into<String>) {
        let now = ctx.input(|i| i.time);
        self.toast = Some((text.into(), now + 2.5));
    }

    pub fn go_to(&mut self, book: usize, chapter: u16) {
        self.settings.book = book;
        self.settings.chapter = chapter.max(1);
        self.nav_book = book;
        self.focus_verse = None;
        self.scroll_to_focus = false;
        self.reveal_in_sidebar = true;
    }

    pub fn next_chapter(&mut self) {
        let (b, c) = (self.settings.book, self.settings.chapter);
        if let Some((nb, nc)) = self.lib.next_chapter(&self.settings.translation, b, c) {
            self.go_to(nb, nc);
        }
    }

    pub fn prev_chapter(&mut self) {
        let (b, c) = (self.settings.book, self.settings.chapter);
        if let Some((nb, nc)) = self.lib.prev_chapter(&self.settings.translation, b, c) {
            self.go_to(nb, nc);
        }
    }

    pub fn switch_translation(&mut self, id: &str) {
        self.settings.translation = id.to_string();
        self.refresh_absent();
    }
}

impl eframe::App for BibleApp {
    fn save(&mut self, _storage: &mut dyn eframe::Storage) {
        self.save_settings();
    }

    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.sync_icon(ctx);

        let typing = ctx.wants_keyboard_input() || self.find.open || self.navigator_open;
        if !typing {
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                self.next_chapter();
            }
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                self.prev_chapter();
            }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            // Esc закрывает самое «верхнее» окно, а не всё сразу.
            if self.find.open {
                self.find.open = false;
            } else if self.navigator_open || self.about_open {
                self.navigator_open = false;
                self.about_open = false;
            } else {
                self.settings_open = false;
            }
        }
        let (ctrl_f, ctrl_o, ctrl_b, ctrl_comma, f11) = ctx.input(|i| {
            let c = i.modifiers.command;
            (
                c && i.key_pressed(egui::Key::F),
                c && i.key_pressed(egui::Key::O),
                c && i.key_pressed(egui::Key::B),
                c && i.key_pressed(egui::Key::Comma),
                i.key_pressed(egui::Key::F11),
            )
        });
        if ctrl_f {
            self.open_find(ctx);
        }
        if ctrl_o {
            self.navigator_open = true;
            self.nav_book = self.settings.book;
        }
        if ctrl_b {
            self.settings.sidebar_open = !self.settings.sidebar_open;
        }
        if ctrl_comma {
            self.settings_open = !self.settings_open;
        }
        if f11 {
            let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!full));
        }

        let icon_tex = self.current_icon_texture(ctx);
        titlebar::show(
            ctx,
            self.settings.theme,
            "Bible Reader",
            Some(&icon_tex),
        );
        ui::top_bar(self, ctx);
        ui::sidebar(self, ctx);
        ui::settings_panel(self, ctx);
        ui::content(self, ctx);
        ui::navigator(self, ctx);
        ui::find_window(self, ctx);
        ui::about_window(self, ctx);
        ui::toast(self, ctx);
        titlebar::resize_by_pointer(ctx);
        titlebar::border(ctx, self.settings.theme);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_settings();
    }
}

fn main() -> eframe::Result<()> {
    // Без явной иконки eframe ставит свою дефолтную (чёрный квадрат с «e»),
    // и она попадает в панель задач.
    let settings = load_settings();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1360.0, 880.0])
            .with_min_inner_size([820.0, 560.0])
            .with_title("Bible Reader")
            .with_decorations(false)
            .with_icon(icons::icon_data(&settings.icon))
            .with_app_id("ru.bible-reader.app"),
        ..Default::default()
    };

    eframe::run_native(
        "Bible Reader",
        options,
        Box::new(|cc| Ok(Box::new(BibleApp::new(cc)))),
    )
}
