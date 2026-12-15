//! Конфигурация перевода (манифест) и формат хранилища.
//!
//! Хранилище на диске:
//! ```text
//! data/
//!   translations/
//!     index.json                 — сводка для GUI (переводы + книги + наличие глав)
//!     <translation-id>/
//!       manifest.json            — манифест перевода (этот модуль)
//!       books/<BookId>/<ch>.json — содержимое главы
//! ```
//!
//! Формат документирован в `docs/DATA_FORMAT.md`, инструкция для сообщества —
//! в `docs/ADD_TRANSLATION.md`.

use crate::canon::{self, Group, Testament};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Версия схемы хранилища. Увеличивать при несовместимых изменениях.
pub const SCHEMA: u32 = 1;

/// Примерно такой User-Agent заявлен в манифесте по умолчанию.
pub const DEFAULT_SOURCE: &str = "https://azbyka.ru/biblia";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    /// Версия схемы, сейчас 1.
    pub schema: u32,
    /// Короткий id перевода, он же имя папки: `ru`, `en`, `el`, `am`, `zh`, …
    pub id: String,
    /// Человекочитаемое имя перевода.
    pub name: String,
    /// Язык текста в BCP-47-ish виде: `ru`, `en`, `el`, `hy`, `zh`.
    pub language: String,
    /// Код перевода на azbyka.ru, как в `?Gen.1&<site_code>`.
    pub site_code: String,
    /// Направление письма: `ltr` или `rtl`.
    #[serde(default = "default_direction")]
    pub direction: String,
    /// Страница-источник для ссылок и атрибуции.
    pub source: String,
    /// Код azbyka для книг Ветхого Завета. Для `el`: `el-r`.
    #[serde(default)]
    pub ot_code: String,
    /// Код azbyka для книг Нового Завета. Для `el`: `g`.
    #[serde(default)]
    pub nt_code: String,
    /// Необязательные свободные поля от сообщества.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_json::Value>,
}

fn default_direction() -> String {
    "ltr".to_string()
}

impl Manifest {
    /// Код сайта для конкретного завета. Если `ot_code`/`nt_code` не заданы —
    /// используется общий `site_code`.
    pub fn code_for(&self, testament: Testament) -> &str {
        let specific = match testament {
            Testament::Ot => self.ot_code.as_str(),
            Testament::Nt => self.nt_code.as_str(),
        };
        if specific.is_empty() {
            &self.site_code
        } else {
            specific
        }
    }

    /// Манифест по умолчанию для одного из пяти «встроенных» переводов.
    pub fn builtin(id: &str) -> Option<Manifest> {
        let base = |id: &str, name: &str, language: &str, code: &str| Manifest {
            schema: SCHEMA,
            id: id.to_string(),
            name: name.to_string(),
            language: language.to_string(),
            site_code: code.to_string(),
            direction: "ltr".to_string(),
            source: format!("{DEFAULT_SOURCE}/?{code}"),
            ot_code: code.to_string(),
            nt_code: code.to_string(),
            extra: BTreeMap::new(),
        };
        Some(match id {
            "ru" => base("ru", "Русский (Синодальный)", "ru", "r"),
            "en" => base("en", "Английский (NKJV)", "en", "a"),
            "am" => base("am", "Армянский (Arm)", "hy", "am"),
            "zh" => base("zh", "Китайский (和合本)", "zh", "chn"),
            "el" => {
                let mut m = base("el", "Греческий (LXX, Rahlfs / NT Byz)", "el", "el-r");
                // Греческий ВЗ и НЗ на сайте — разные коды.
                m.ot_code = "el-r".to_string();
                m.nt_code = "g".to_string();
                m.source = format!("{DEFAULT_SOURCE}/?el-r");
                m
            }
            _ => return None,
        })
    }

    /// Все пять встроенных переводов.
    pub fn builtins() -> Vec<Manifest> {
        ["ru", "en", "el", "am", "zh"]
            .iter()
            .filter_map(|id| Manifest::builtin(id))
            .collect()
    }

    pub fn validate(&self) -> Vec<String> {
        let mut errs = Vec::new();
        if self.schema != SCHEMA {
            errs.push(format!(
                "schema={} не поддерживается (ожидается {SCHEMA})",
                self.schema
            ));
        }
        if self.id.is_empty() || !self
            .id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            errs.push("id должен состоять из ASCII-букв, цифр, '-' или '_'".to_string());
        }
        if self.site_code.is_empty() && (self.ot_code.is_empty() || self.nt_code.is_empty()) {
            errs.push("нужен site_code либо оба ot_code и nt_code".to_string());
        }
        if self.direction != "ltr" && self.direction != "rtl" {
            errs.push("direction должен быть 'ltr' или 'rtl'".to_string());
        }
        errs
    }
}

/// Одна глава в формате хранилища.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Chapter {
    pub book: String,
    pub chapter: u16,
    pub verses: Vec<Verse>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Verse {
    /// Номер стиха (1-based; 0 — надписание псалма, если оно было).
    pub n: u16,
    /// Чистый текст стиха (без пометки зачала).
    pub t: String,
    /// Номер зачала без слова «Зач.» и скобок: `[Зач. 1.]` → `"1"`.
    /// Поле необязательное: в старых файлах его нет, они читаются как есть.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zach: Option<String>,
}

/// Пути хранилища.
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    pub fn new<P: AsRef<Path>>(root: P) -> Store {
        Store { root: root.as_ref().to_path_buf() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn data_dir(&self) -> PathBuf {
        self.root.join("data")
    }

    pub fn translations_dir(&self) -> PathBuf {
        self.data_dir().join("translations")
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.root.join("cache").join("raw")
    }

    pub fn translation_dir(&self, id: &str) -> PathBuf {
        self.translations_dir().join(id)
    }

    pub fn manifest_path(&self, id: &str) -> PathBuf {
        self.translation_dir(id).join("manifest.json")
    }

    pub fn book_dir(&self, id: &str, book: &str) -> PathBuf {
        self.translation_dir(id).join("books").join(book)
    }

    pub fn chapter_path(&self, id: &str, book: &str, chapter: u16) -> PathBuf {
        self.book_dir(id, book).join(format!("{chapter}.json"))
    }

    pub fn index_path(&self) -> PathBuf {
        self.translations_dir().join("index.json")
    }

    /// Список id переводов, для которых есть папка с манифестом.
    pub fn list_translations(&self) -> io::Result<Vec<String>> {
        let dir = self.translations_dir();
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if self.manifest_path(&name).exists() {
                out.push(name);
            }
        }
        out.sort();
        Ok(out)
    }

    /// Читает манифест перевода. Если его нет — содаёт из встроенного набора
    /// (только для пяти штатных id).
    pub fn load_or_scaffold_manifest(&self, id: &str) -> io::Result<Manifest> {
        let path = self.manifest_path(id);
        if path.exists() {
            let raw = fs::read_to_string(&path)?;
            let m: Manifest = serde_json::from_str(&raw).map_err(|e| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{}: некорректный JSON: {e}", path.display()),
                )
            })?;
            return Ok(m);
        }
        match Manifest::builtin(id) {
            Some(m) => {
                fs::create_dir_all(self.translation_dir(id))?;
                fs::write(&path, serde_json::to_string_pretty(&m).unwrap())?;
                Ok(m)
            }
            None => Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!(
                    "перевод '{id}' не найден: нет {}.\n\
                     Чтобы добавить перевод, создайте папку и manifest.json — см. docs/ADD_TRANSLATION.md",
                    path.display()
                ),
            )),
        }
    }

    pub fn read_chapter(&self, id: &str, book: &str, chapter: u16) -> io::Result<Chapter> {
        let path = self.chapter_path(id, book, chapter);
        let raw = fs::read_to_string(&path)?;
        serde_json::from_str(&raw).map_err(|e| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{}: некорректный JSON: {e}", path.display()),
            )
        })
    }

    pub fn write_chapter(&self, id: &str, ch: &Chapter) -> io::Result<PathBuf> {
        let path = self.chapter_path(id, &ch.book, ch.chapter);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string(ch).unwrap();
        // Атомарная запись: временный файл + переименование.
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json)?;
        fs::rename(&tmp, &path)?;
        Ok(path)
    }

    /// Какие главы книги уже скачаны (в виде упорядоченного списка).
    pub fn downloaded_chapters(&self, id: &str, book: &str) -> Vec<u16> {
        let dir = self.book_dir(id, book);
        let mut out = Vec::new();
        if let Ok(rd) = fs::read_dir(&dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if let Some(stem) = name.strip_suffix(".json") {
                    if let Ok(n) = stem.parse::<u16>() {
                        if n > 0 {
                            out.push(n);
                        }
                    }
                }
            }
        }
        out.sort_unstable();
        out
    }
}

// ─────────────────────────── index.json ───────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Index {
    pub schema: u32,
    pub generated_by: String,
    pub translations: Vec<TranslationSummary>,
    pub books: Vec<BookSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranslationSummary {
    pub id: String,
    pub name: String,
    pub language: String,
    pub site_code: String,
    pub direction: String,
    pub source: String,
    pub ot_code: String,
    pub nt_code: String,
    /// Сколько глав всего скачано у этого перевода.
    pub chapters_downloaded: u32,
    /// Ожидаемое число глав по канону (150+… для полного).
    pub chapters_expected: u32,
    /// Есть ли хотя бы одна скачанная глава.
    pub has_text: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookSummary {
    pub id: String,
    pub order: u16,
    pub testament: Testament,
    pub group: Group,
    pub group_title: String,
    pub canonical: bool,
    pub chapters: u16,
    pub names: canon::Names,
    /// id перевода → список скачанных глав.
    pub available: BTreeMap<String, Vec<u16>>,
}

/// Собирает `index.json`, сканируя (лениво, один раз) папки книг.
pub fn build_index(store: &Store) -> io::Result<Index> {
    let mut translations = Vec::new();
    let ids = store.list_translations()?;
    for id in &ids {
        let m = store.load_or_scaffold_manifest(id)?;
        let mut downloaded = 0u32;
        for b in canon::books() {
            downloaded += store.downloaded_chapters(id, &b.id).len() as u32;
        }
        translations.push(TranslationSummary {
            id: m.id.clone(),
            name: m.name.clone(),
            language: m.language.clone(),
            site_code: m.site_code.clone(),
            direction: m.direction.clone(),
            source: m.source.clone(),
            ot_code: m.code_for(Testament::Ot).to_string(),
            nt_code: m.code_for(Testament::Nt).to_string(),
            chapters_downloaded: downloaded,
            chapters_expected: canon::canon_chapter_total(),
            has_text: downloaded > 0,
        });
    }

    let mut books = Vec::new();
    for b in canon::books() {
        let mut available = BTreeMap::new();
        for id in &ids {
            let chs = store.downloaded_chapters(id, &b.id);
            if !chs.is_empty() {
                available.insert(id.clone(), chs);
            }
        }
        books.push(BookSummary {
            id: b.id.clone(),
            order: b.order,
            testament: b.testament,
            group: b.group,
            group_title: b.group.title_ru().to_string(),
            canonical: b.canonical,
            chapters: b.chapters,
            names: b.names.clone(),
            available,
        });
    }

    Ok(Index {
        schema: SCHEMA,
        generated_by: "bible-fetch".to_string(),
        translations,
        books,
    })
}

pub fn write_index(store: &Store) -> io::Result<(PathBuf, Index)> {
    let index = build_index(store)?;
    let path = store.index_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&path, serde_json::to_string_pretty(&index).unwrap())?;
    Ok((path, index))
}

/// Проверка целостности. Возвращает список проблем (пусто = всё ок).
pub fn validate_store(store: &Store) -> io::Result<ValidationReport> {
    let mut report = ValidationReport::default();
    let ids = store.list_translations()?;
    if ids.is_empty() {
        report.problems.push(format!(
            "в {} нет ни одного перевода с manifest.json",
            store.translations_dir().display()
        ));
    }
    for id in ids {
        let m = match store.load_or_scaffold_manifest(&id) {
            Ok(m) => m,
            Err(e) => {
                report.problems.push(format!("[{id}] манифест: {e}"));
                continue;
            }
        };
        for msg in m.validate() {
            report.problems.push(format!("[{id}] манифест: {msg}"));
        }
        if m.id != id {
            report
                .problems
                .push(format!("[{id}] поле id='{}' не совпадает с именем папки", m.id));
        }
        let mut total_verses = 0u64;
        let mut chapters_ok = 0u32;
        // Эвристика «стих оборван»: в русском тексте стих почти всегда кончается знаком
        // препинания. Много стихов, оканчивающихся буквой, — признак потери текста при
        // разборе (так было с пояснениями переводчиков: Быт 1:8, Мф 1:19…).
        let check_cut = m.language == "ru";
        let mut cut_count = 0u32;
        let mut cut_examples: Vec<String> = Vec::new();
        let mut tiny_count = 0u32;
        for b in canon::books() {
            for ch in store.downloaded_chapters(&id, &b.id) {
                match store.read_chapter(&id, &b.id, ch) {
                    Ok(c) => {
                        chapters_ok += 1;
                        if c.book != b.id || c.chapter != ch {
                            report.problems.push(format!(
                                "[{id}] {} {ch}: внутри файла book={} chapter={}",
                                b.id, c.book, c.chapter
                            ));
                        }
                        if c.verses.is_empty() {
                            report
                                .problems
                                .push(format!("[{id}] {} {ch}: нет стихов", b.id));
                        }
                        for (i, v) in c.verses.iter().enumerate() {
                            if check_cut {
                                let t = v.t.trim();
                                let last = t.chars().last();
                                if t.chars().count() <= 2 {
                                    tiny_count += 1;
                                }
                                if last.is_some_and(|c| c.is_alphanumeric()) {
                                    cut_count += 1;
                                    if cut_examples.len() < 6 {
                                        cut_examples.push(format!("{} {ch}:{}", b.id, v.n));
                                    }
                                }
                            }
                            if v.t.trim().is_empty() {
                                report.warnings.push(format!(
                                    "[{id}] {} {ch}: стих {} пустой",
                                    b.id, v.n
                                ));
                            }
                            if i > 0 && c.verses[i - 1].n >= v.n {
                                report.problems.push(format!(
                                    "[{id}] {} {ch}: номера стихов не по возрастанию ({} → {})",
                                    b.id,
                                    c.verses[i - 1].n,
                                    v.n
                                ));
                            }
                        }
                        total_verses += c.verses.len() as u64;
                    }
                    Err(e) => report.problems.push(format!("[{id}] {} {ch}: {e}", b.id)),
                }
            }
        }
        if check_cut && (cut_count > 0 || tiny_count > 0) {
            report.warnings.push(format!(
                "[{id}] подозрение на обрезанные стихи: оканчиваются буквой — {cut_count}, \
                 длиной ≤2 символов — {tiny_count} (примеры: {}). Для нормального \
                 синодального текста таких стихов должно быть единицы; если их сотни — \
                 выполните `bible-fetch reparse --translation {id}`",
                cut_examples.join(", ")
            ));
        }
        report.translations.push(format!(
            "{id} ({}) — глав: {chapters_ok}, стихов: {total_verses}",
            m.name
        ));
    }
    let _ = fs::create_dir_all(store.cache_dir());
    Ok(report)
}

#[derive(Debug, Default)]
pub struct ValidationReport {
    pub translations: Vec<String>,
    pub problems: Vec<String>,
    pub warnings: Vec<String>,
}

impl ValidationReport {
    pub fn is_ok(&self) -> bool {
        self.problems.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canon::Testament;

    #[test]
    fn builtins_have_codes() {
        let el = Manifest::builtin("el").unwrap();
        assert_eq!(el.code_for(Testament::Ot), "el-r");
        assert_eq!(el.code_for(Testament::Nt), "g");
        let ru = Manifest::builtin("ru").unwrap();
        assert_eq!(ru.code_for(Testament::Ot), "r");
        assert_eq!(ru.code_for(Testament::Nt), "r");
        assert!(Manifest::builtin("xx").is_none());
    }

    #[test]
    fn manifest_validation_catches_bad_values() {
        let mut m = Manifest::builtin("ru").unwrap();
        m.schema = 99;
        m.direction = "sideways".into();
        let errs = m.validate();
        assert_eq!(errs.len(), 2, "{errs:?}");
    }
}
