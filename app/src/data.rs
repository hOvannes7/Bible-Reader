//! Доступ к локальному хранилищу переводов (`data/translations/...`).
//!
//! Читаем JSON напрямую, а не через типы ядра: формат открытый, и поле зачала
//! (`zach`) может появиться позже — GUI должен работать и со старыми файлами,
//! где пометка ещё внутри текста.

use bible_core::canon::{self, Book, Testament};
use bible_core::store::{Manifest, Store};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[derive(Clone)]
pub struct VerseText {
    pub n: u16,
    pub t: String,
    /// Зачало («1» из «[Зач. 1.]») — из поля `zach` или из текста.
    pub zach: Option<String>,
}

#[derive(Clone)]
pub struct ChapterText {
    pub verses: Vec<VerseText>,
}

#[derive(Clone)]
pub struct TranslationInfo {
    pub id: String,
    pub name: String,
    pub language: String,
    pub chapters_downloaded: u32,
}

pub struct Library {
    pub store: Store,
    pub root: PathBuf,
    /// Корень, который ждёт `Store` (родитель папки `data`).
    pub store_root: PathBuf,
    pub translations: Vec<TranslationInfo>,
    pub books: Vec<Book>,
    chapter_cache: HashMap<(String, String, u16, &'static str), Result<Rc<ChapterText>, String>>,
    avail_cache: HashMap<(String, String), Vec<u16>>,
}

/// Ищем корень хранилища: `BIBLE_DATA` → `data` рядом с exe → `data` в текущей папке.
pub fn find_root() -> PathBuf {
    if let Ok(p) = std::env::var("BIBLE_DATA") {
        let p = PathBuf::from(p);
        if p.exists() {
            return p;
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        let mut d = exe.parent().unwrap_or(Path::new(".")).to_path_buf();
        for _ in 0..4 {
            candidates.push(d.join("data"));
            if !d.pop() {
                break;
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("data"));
    }
    for c in &candidates {
        if c.join("translations").is_dir() {
            return c.clone();
        }
    }
    candidates
        .into_iter()
        .next()
        .unwrap_or_else(|| PathBuf::from("data"))
}

/// Отделяет пометку зачала от текста стиха.
///
/// На azbyka зачало стоит в начале стиха: `[Зач. 1.] В начале было Слово…`.
/// Возвращает (номер зачала, чистый текст).
pub fn split_zach(text: &str) -> (Option<String>, String) {
    let trimmed = text.trim_start();
    if !trimmed.starts_with("[Зач") && !trimmed.starts_with("[Зaч") {
        return (None, text.to_string());
    }
    if let Some(close) = trimmed.find(']') {
        let inner = &trimmed[..close];
        let num: String = inner.chars().filter(|c| c.is_ascii_digit()).collect();
        let rest = trimmed[close + 1..].trim_start().to_string();
        if !num.is_empty() {
            return (Some(num), rest);
        }
        return (None, rest);
    }
    (None, text.to_string())
}

impl Library {
    pub fn load() -> Library {
        let root = find_root();
        // `Store` сам добавляет `data/` к корню, а `find_root` уже возвращает папку данных.
        let store_root = root
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| root.clone());
        let store = Store::new(&store_root);
        let mut translations = Vec::new();

        let mut ids: Vec<String> = store.list_translations().unwrap_or_default();
        for m in Manifest::builtins() {
            if !ids.iter().any(|id| id == &m.id) {
                ids.push(m.id.clone());
            }
        }
        for id in ids {
            let manifest = store.load_or_scaffold_manifest(&id).ok();
            let mut downloaded = 0u32;
            for b in canon::books() {
                downloaded += store.downloaded_chapters(&id, &b.id).len() as u32;
            }
            let name = manifest
                .as_ref()
                .map(|m| m.name.clone())
                .unwrap_or_else(|| id.clone());
            let language = manifest
                .as_ref()
                .map(|m| m.language.clone())
                .unwrap_or_else(|| id.clone());
            translations.push(TranslationInfo {
                id,
                name,
                language,
                chapters_downloaded: downloaded,
            });
        }
        let order = ["ru", "am", "el", "en", "zh"];
        translations.sort_by_key(|t| {
            order
                .iter()
                .position(|x| *x == t.id)
                .unwrap_or(usize::MAX)
                .min(usize::MAX - 1)
        });

        Library {
            store,
            root,
            store_root,
            translations,
            books: canon::books(),
            chapter_cache: HashMap::new(),
            avail_cache: HashMap::new(),
        }
    }

    pub fn translation(&self, id: &str) -> Option<&TranslationInfo> {
        self.translations.iter().find(|t| t.id == id)
    }

    pub fn book(&self, idx: usize) -> Option<&Book> {
        self.books.get(idx)
    }

    pub fn available(&mut self, translation: &str, book_id: &str) -> Vec<u16> {
        let key = (translation.to_string(), book_id.to_string());
        if let Some(v) = self.avail_cache.get(&key) {
            return v.clone();
        }
        let v = self.store.downloaded_chapters(translation, book_id);
        self.avail_cache.insert(key, v.clone());
        v
    }

    pub fn language(&self, translation: &str) -> String {
        self.translation(translation)
            .map(|t| t.language.clone())
            .unwrap_or_else(|| "ru".to_string())
    }

    /// Данные для фонового построения поискового индекса.
    pub fn search_source(&self, translation: &str) -> crate::search::Source {
        crate::search::Source {
            store_root: self.store_root.clone(),
            translation: translation.to_string(),
            lang: self.language(translation),
            books: self
                .books
                .iter()
                .enumerate()
                .filter(|(_, b)| b.canonical)
                .map(|(i, b)| (i, b.id.clone(), b.chapters))
                .collect(),
        }
    }

    pub fn chapter(&mut self, translation: &str, book_id: &str, chapter: u16, ui_lang: crate::i18n::Lang) -> Result<Rc<ChapterText>, String> {
        let key = (translation.to_string(), book_id.to_string(), chapter, ui_lang.canon_code());
        if let Some(v) = self.chapter_cache.get(&key) {
            return v.clone();
        }
        let path = self.store.chapter_path(translation, book_id, chapter);
        let lang = self.language(translation);
        let res = read_chapter_file(&path, &lang, ui_lang).map(Rc::new);
        self.chapter_cache.insert(key, res.clone());
        res
    }

    pub fn next_chapter(&mut self, translation: &str, book_idx: usize, chapter: u16) -> Option<(usize, u16)> {
        let book = self.books.get(book_idx)?.clone();
        if chapter < book.chapters {
            return Some((book_idx, chapter + 1));
        }
        for i in book_idx + 1..self.books.len() {
            let b = self.books[i].clone();
            if !self.available(translation, &b.id).is_empty() || b.chapters > 0 {
                return Some((i, 1));
            }
        }
        None
    }

    pub fn prev_chapter(&mut self, _translation: &str, book_idx: usize, chapter: u16) -> Option<(usize, u16)> {
        if chapter > 1 {
            return Some((book_idx, chapter - 1));
        }
        if book_idx > 0 {
            let prev = self.books.get(book_idx - 1)?.clone();
            return Some((book_idx - 1, prev.chapters.max(1)));
        }
        None
    }

    pub fn testament_books(&self, t: Testament) -> Vec<usize> {
        self.books
            .iter()
            .enumerate()
            .filter(|(_, b)| b.testament == t && b.canonical)
            .map(|(i, _)| i)
            .collect()
    }

    pub fn status_text(&self, translation: &str, ui_lang: crate::i18n::Lang) -> String {
        match self.translation(translation) {
            Some(t) => crate::i18n::fill(ui_lang.s().chapters_status, &[("n", &t.chapters_downloaded.to_string())]),
            None => String::new(),
        }
    }
}

fn read_chapter_file(path: &Path, lang: &str, ui_lang: crate::i18n::Lang) -> Result<ChapterText, String> {
    let raw = match std::fs::read_to_string(path) {
        Ok(r) => r,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(ui_lang.s().chapter_not_downloaded.to_string());
        }
        Err(e) => return Err(crate::i18n::fill(ui_lang.s().chapter_read_error, &[("e", &e.to_string())])),
    };
    let v: Value = serde_json::from_str(&raw).map_err(|e| crate::i18n::fill(ui_lang.s().chapter_bad_json, &[("e", &e.to_string())]))?;
    let mut verses = Vec::new();
    if let Some(arr) = v.get("verses").and_then(|x| x.as_array()) {
        for item in arr {
            let n = item
                .get("n")
                .and_then(|x| x.as_u64())
                .unwrap_or(0) as u16;
            let raw_text = item
                .get("t")
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string();
            let field_zach = item
                .get("zach")
                .and_then(|x| x.as_str())
                .map(|s| s.to_string());
            let (text_zach, clean) = split_zach(&raw_text);
            // Мягкие переносы, ссылки «18:1» в китайских псалмах и т. п. — даже в
            // старых файлах, пока данные не переразобраны.
            let clean = bible_core::parser::sanitize_text(&clean, lang);
            verses.push(VerseText {
                n,
                t: clean,
                zach: field_zach.or(text_zach),
            });
        }
    }
    Ok(ChapterText { verses })
}
