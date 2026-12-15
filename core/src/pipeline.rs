//! Оркестрация: обход книг/глав по манифесту перевода, парсинг и сохранение.
//!
//! Всё, что умеет делать бинарь, сводится к трём операциям:
//! * `fetch` — качает и сохраняет главы;
//! * `validate` — проверяет целостность хранилища;
//! * `index` — пересобирает `index.json`.

use crate::canon::{self, Book, Testament};
use crate::fetch::{FetchError, Loader};
use crate::parser::{AzbykaParser, ChapterParser, ParseError};
use crate::store::{Chapter, Manifest, Store, Verse};
use std::io::Write;

/// Базовый URL сайта. Параметры `?<Book>.<ch>&<code>`.
pub const SITE_BASE: &str = "https://azbyka.ru/biblia/";

/// URL главы для конкретного кода перевода.
pub fn chapter_url(book: &str, chapter: u16, code: &str) -> String {
    format!("{SITE_BASE}?{book}.{chapter}&{code}")
}

/// Что скачивать.
#[derive(Debug, Clone, Default)]
pub struct FetchRequest {
    pub translation_id: String,
    /// Ограничение по книгам (пусто — все канонические).
    pub books: Vec<String>,
    /// Ограничение по главам: только эти номера (пусто — все).
    pub chapters: Vec<u16>,
    /// Перекачать даже при наличии кэша.
    pub refresh: bool,
    /// Не перезаписывать уже сохранённые главы (докачка).
    pub keep_existing: bool,
    /// Печатать каждую главу.
    pub verbose: bool,
}

/// Итог одной главы.
#[derive(Debug)]
pub struct ChapterOutcome {
    pub book: String,
    pub chapter: u16,
    pub verses: usize,
    pub from_cache: bool,
    pub skipped: bool,
    pub error: Option<String>,
}

#[derive(Debug, Default)]
pub struct RunSummary {
    pub outcomes: Vec<ChapterOutcome>,
    pub ok: u32,
    pub skipped: u32,
    pub failed: u32,
    pub cache_hits: u32,
    pub total_verses: u64,
    pub errors: Vec<String>,
}

impl RunSummary {
    pub fn merge(&mut self, o: ChapterOutcome) {
        if o.skipped {
            self.skipped += 1;
        } else if o.error.is_some() {
            self.failed += 1;
            self.errors
                .push(format!("{} {}: {}", o.book, o.chapter, o.error.clone().unwrap_or_default()));
        } else {
            self.ok += 1;
            self.total_verses += o.verses as u64;
        }
        if o.from_cache {
            self.cache_hits += 1;
        }
        self.outcomes.push(o);
    }
}

/// Главный проход загрузки. Прогресс печатается в `sink`.
pub fn run_fetch(
    store: &Store,
    req: &FetchRequest,
    throttle_ms: u64,
    sink: &mut dyn Write,
) -> Result<RunSummary, String> {
    let manifest: Manifest = store
        .load_or_scaffold_manifest(&req.translation_id)
        .map_err(|e| format!("не смог прочитать манифест '{}': {e}", req.translation_id))?;

    for msg in manifest.validate() {
        let _ = writeln!(sink, "ВНИМАНИЕ: манифест '{}': {msg}", manifest.id);
    }

    // Отбор книг.
    let mut books: Vec<Book> = if req.books.is_empty() {
        canon::canon()
    } else {
        let mut picked = Vec::new();
        for raw in &req.books {
            let id = raw.trim();
            if id.is_empty() {
                continue;
            }
            match canon::book_by_id(id) {
                Some(b) => picked.push(b),
                None => {
                    let _ = writeln!(
                        sink,
                        "ОШИБКА: книга '{id}' неизвестна. Список: bible-fetch books"
                    );
                    return Err(format!("неизвестная книга '{id}'"));
                }
            }
        }
        picked.sort_by_key(|b| b.order);
        picked
    };
    books.sort_by_key(|b| b.order);
    if books.is_empty() {
        return Err("нечего качать: список книг пуст".to_string());
    }

    let total_chapters: u32 = books
        .iter()
        .map(|b| {
            if req.chapters.is_empty() {
                b.chapters as u32
            } else {
                req.chapters.len() as u32
            }
        })
        .sum();

    let loader = Loader::new(store.clone(), throttle_ms, req.refresh)
        .map_err(|e| format!("не удалось создать HTTP-клиент: {e}"))?;

    let _ = writeln!(
        sink,
        "Перевод: {} ({}) | книг: {} | глав: {} | throttle: {} мс",
        manifest.name,
        manifest.id,
        books.len(),
        total_chapters,
        throttle_ms
    );

    let parser = AzbykaParser;
    let mut summary = RunSummary::default();
    let mut done = 0u32;

    for book in &books {
        let code = manifest.code_for(book.testament).to_string();
        let chapters: Vec<u16> = if req.chapters.is_empty() {
            (1..=book.chapters).collect()
        } else {
            req.chapters.clone()
        };
        for ch in chapters {
            done += 1;
            let prefix = format!("[{:>3}/{:<3}] {} {}", done, total_chapters, book.id, ch);

            // Пропускаем уже скачанное, если так просили.
            if req.keep_existing && !req.refresh {
                let p = store.chapter_path(&manifest.id, &book.id, ch);
                if p.exists() {
                    let _ = writeln!(sink, "{prefix} — уже есть, пропускаю");
                    summary.merge(ChapterOutcome {
                        book: book.id.clone(),
                        chapter: ch,
                        verses: 0,
                        from_cache: false,
                        skipped: true,
                        error: None,
                    });
                    continue;
                }
            }

            let url = chapter_url(&book.id, ch, &code);
            let fetched = match loader.download_chapter(&url, &book.id, ch, &code) {
                Ok(f) => f,
                Err(FetchError::Skip { reason }) => {
                    let _ = writeln!(sink, "{prefix} — SKIP: {reason}");
                    summary.merge(ChapterOutcome {
                        book: book.id.clone(),
                        chapter: ch,
                        verses: 0,
                        from_cache: false,
                        skipped: true,
                        error: Some(reason),
                    });
                    continue;
                }
                Err(e) => {
                    let _ = writeln!(sink, "{prefix} — ОШИБКА: {e}");
                    summary.merge(ChapterOutcome {
                        book: book.id.clone(),
                        chapter: ch,
                        verses: 0,
                        from_cache: false,
                        skipped: false,
                        error: Some(e.to_string()),
                    });
                    continue;
                }
            };

            match parser.parse(&fetched.html, &book.id, ch, &code) {
                Ok(parsed) => {
                    for w in &parsed.warnings {
                        let _ = writeln!(sink, "    ! {w}");
                    }
                    let chapter_doc = Chapter {
                        book: book.id.clone(),
                        chapter: ch,
                        verses: parsed
                            .verses
                            .iter()
                            .map(|v| Verse { n: v.n, t: v.text.clone(), zach: v.zach.clone() })
                            .collect(),
                    };
                    match store.write_chapter(&manifest.id, &chapter_doc) {
                        Ok(_) => {
                            let tag = if fetched.from_cache { " (кэш)" } else { "" };
                            let _ = writeln!(
                                sink,
                                "{prefix} — ok, стихов: {}{}",
                                parsed.verses.len(),
                                tag
                            );
                            summary.merge(ChapterOutcome {
                                book: book.id.clone(),
                                chapter: ch,
                                verses: parsed.verses.len(),
                                from_cache: fetched.from_cache,
                                skipped: false,
                                error: None,
                            });
                        }
                        Err(e) => {
                            let _ = writeln!(sink, "{prefix} — ОШИБКА ЗАПИСИ: {e}");
                            summary.merge(ChapterOutcome {
                                book: book.id.clone(),
                                chapter: ch,
                                verses: 0,
                                from_cache: false,
                                skipped: false,
                                error: Some(format!("запись: {e}")),
                            });
                        }
                    }
                }
                Err(ParseError::NoVerses { .. }) => {
                    // Либо 404-заглушка с кодом 200, либо у перевода нет этой главы.
                    let _ = writeln!(
                        sink,
                        "{prefix} — SKIP: нет стихов на странице (книга/глава отсутствует в этом переводе?)"
                    );
                    summary.merge(ChapterOutcome {
                        book: book.id.clone(),
                        chapter: ch,
                        verses: 0,
                        from_cache: fetched.from_cache,
                        skipped: true,
                        error: Some("нет стихов".into()),
                    });
                }
                Err(e) => {
                    let _ = writeln!(sink, "{prefix} — ОШИБКА ПАРСИНГА: {e}");
                    summary.merge(ChapterOutcome {
                        book: book.id.clone(),
                        chapter: ch,
                        verses: 0,
                        from_cache: fetched.from_cache,
                        skipped: false,
                        error: Some(e.to_string()),
                    });
                }
            }
        }
    }

    let _ = writeln!(sink);
    let _ = writeln!(
        sink,
        "Итого: ok={} skip={} ошибок={} стихов={} из кэша={}",
        summary.ok,
        summary.skipped,
        summary.failed,
        summary.total_verses,
        summary.cache_hits
    );
    if !summary.errors.is_empty() {
        let _ = writeln!(sink, "Проблемные главы:");
        for e in &summary.errors {
            let _ = writeln!(sink, "  - {e}");
        }
    }
    Ok(summary)
}

/// Резюме по книге для `--books` (для удобства отладки).
pub fn describe_books() -> String {
    let mut s = String::new();
    for b in canon::books() {
        s.push_str(&format!(
            "{:>3}. {:<8} {:<28} {} гл.{}\n",
            b.order,
            b.id,
            b.name("ru"),
            b.chapters,
            if b.canonical { "" } else { " [второканон.]" }
        ));
    }
    s
}

/// Проверка, что перевод покрывает доступные книги (используется в validate).
pub fn coverage(store: &Store, translation_id: &str) -> Vec<(String, u16, usize, u16)> {
    let mut out = Vec::new();
    for b in canon::books() {
        let got = store.downloaded_chapters(translation_id, &b.id);
        if !got.is_empty() {
            out.push((b.id.clone(), b.chapters, got.len(), *got.first().unwrap_or(&0)));
        }
    }
    out
}

/// Удобная обёртка: код завета из манифеста.
pub fn code_for(manifest: &Manifest, t: Testament) -> String {
    manifest.code_for(t).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_chapter_urls() {
        assert_eq!(chapter_url("Gen", 1, "r"), "https://azbyka.ru/biblia/?Gen.1&r");
        assert_eq!(chapter_url("Ps", 118, "el-r"), "https://azbyka.ru/biblia/?Ps.118&el-r");
    }

    #[test]
    fn book_list_is_ordered() {
        let s = describe_books();
        assert!(s.starts_with("  1. Gen"));
    }
}
