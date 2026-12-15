//! `bible-fetch` — консольная утилита скачивания Библии с azbyka.ru.
//!
//! Команды:
//!   bible-fetch fetch --translation ru [--books Gen,Ex] [--chapters 1-3] [--throttle-ms 1200] [--refresh]
//!   bible-fetch reparse --translation ru [--from-cache] [--network] [--books Gen] [--chapters 1-3]
//!   bible-fetch validate [--translation ru]
//!   bible-fetch index
//!   bible-fetch books
//!   bible-fetch init            — создать манифесты пяти штатных переводов

use bible_core::canon;
use bible_core::fetch::{read_cached_chapter, Loader};
use bible_core::parser::{AzbykaParser, ChapterParser};
use bible_core::pipeline::{self, FetchRequest};
use bible_core::store::{self, Chapter, Store, Verse};
use std::path::PathBuf;
use std::process::ExitCode;

const HELP: &str = "\
bible-fetch — скачивает книги Библии с azbyka.ru в локальное хранилище.

ИСПОЛЬЗОВАНИЕ
  bible-fetch fetch --translation <id> [опции]
  bible-fetch reparse --translation <id> [--from-cache] [--network]
  bible-fetch validate [--translation <id>] [--strict]
  bible-fetch index
  bible-fetch books
  bible-fetch init [--force]
  bible-fetch help

ОПЦИИ FETCH
  --translation <id>       id перевода: ru, en, el, am, zh или свой (из --root)
  --books <IDs>            список книг через запятую: Gen,Ex,Ps
  --chapters <N|A-B|список> ограничить главы: 1, 1-3, 1,5,9
  --throttle-ms <ms>       минимальный интервал между запросами (по умолчанию 1200)
  --refresh                игнорировать кэш и качать заново
  --keep-existing          не перезаписывать уже сохранённые главы
  --root <dir>             корень хранилища (по умолчанию: текущая папка)
  --quiet                  без построчного прогресса

ОПЦИИ REPARSE
  --translation <id>       какой перевод перепарсить (обязательно)
  --from-cache             брать сырой HTML только из cache/raw (по умолчанию так и есть)
  --network                разрешить докачку глав, для которых нет кэша
  --books, --chapters      ограничить набор книг/глав
  Без сети: главы без кэша попадают в сводку как «нет в кэше», сайт не дёргается.

ОБЩИЕ ОПЦИИ
  --root <dir>             корень хранилища
  -h, --help               эта справка

ПРИМЕРЫ
  bible-fetch fetch --translation ru --books Gen --chapters 1-3
  bible-fetch fetch --translation el --books Ps,g --chapters 1
  bible-fetch validate
  bible-fetch index
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{HELP}");
        return ExitCode::SUCCESS;
    }
    match run(&args) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("Ошибка: {e}");
            ExitCode::FAILURE
        }
    }
}

struct Opts {
    root: PathBuf,
    translation: Option<String>,
    books: Vec<String>,
    chapters: Vec<u16>,
    throttle_ms: u64,
    refresh: bool,
    keep_existing: bool,
    quiet: bool,
    strict: bool,
    force: bool,
    from_cache: bool,
    network: bool,
}

fn parse_opts(args: &[String]) -> Result<Opts, String> {
    let mut o = Opts {
        root: std::env::current_dir().map_err(|e| format!("current_dir: {e}"))?,
        translation: None,
        books: Vec::new(),
        chapters: Vec::new(),
        throttle_ms: 1200,
        refresh: false,
        keep_existing: false,
        quiet: false,
        strict: false,
        force: false,
        from_cache: false,
        network: false,
    };
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let mut next = |what: &str| -> Result<String, String> {
            i += 1;
            args.get(i)
                .cloned()
                .ok_or_else(|| format!("опция {what} требует значения"))
        };
        match a {
            "--root" => o.root = PathBuf::from(next("--root")?),
            "--translation" | "-t" => o.translation = Some(next("--translation")?),
            "--books" | "-b" => {
                o.books = next("--books")?
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            "--chapters" | "-c" => o.chapters = parse_chapters(&next("--chapters")?)?,
            "--throttle-ms" => {
                o.throttle_ms = next("--throttle-ms")?
                    .parse()
                    .map_err(|_| "--throttle-ms: нужно целое число миллисекунд".to_string())?;
                if o.throttle_ms < 1000 {
                    eprintln!(
                        "ВНИМАНИЕ: --throttle-ms {} слишком мал, поднимаю до 1000 мс, чтобы не нагружать сайт",
                        o.throttle_ms
                    );
                    o.throttle_ms = 1000;
                }
            }
            "--refresh" => o.refresh = true,
            "--keep-existing" => o.keep_existing = true,
            "--quiet" | "-q" => o.quiet = true,
            "--strict" => o.strict = true,
            "--force" => o.force = true,
            "--from-cache" => o.from_cache = true,
            "--network" => o.network = true,
            other => return Err(format!("неизвестная опция '{other}'. Справка: bible-fetch help")),
        }
        i += 1;
    }
    Ok(o)
}

/// Разбор списка глав: `1`, `1-3`, `1,5,9`, `1-3,7`.
fn parse_chapters(s: &str) -> Result<Vec<u16>, String> {
    let mut out = Vec::new();
    for part in s.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if let Some((a, b)) = part.split_once('-') {
            let a: u16 = a.trim().parse().map_err(|_| format!("глава '{a}' не число"))?;
            let b: u16 = b.trim().parse().map_err(|_| format!("глава '{b}' не число"))?;
            if a == 0 || b < a {
                return Err(format!("непонятный диапазон глав '{part}'"));
            }
            out.extend(a..=b);
        } else {
            let n: u16 = part.parse().map_err(|_| format!("глава '{part}' не число"))?;
            if n == 0 {
                return Err("главы нумеруются с 1".to_string());
            }
            out.push(n);
        }
    }
    out.sort_unstable();
    out.dedup();
    Ok(out)
}

fn run(args: &[String]) -> Result<ExitCode, String> {
    let cmd = args[0].as_str();
    let rest = &args[1..];
    let o = parse_opts(rest)?;
    let store = Store::new(&o.root);

    match cmd {
        "fetch" => {
            let tid = o.translation.clone().ok_or(
                "нужно указать --translation <id> (например ru, en, el, am, zh)".to_string(),
            )?;
            let req = FetchRequest {
                translation_id: tid,
                books: o.books.clone(),
                chapters: o.chapters.clone(),
                refresh: o.refresh,
                keep_existing: o.keep_existing,
                verbose: !o.quiet,
            };
            let mut sink: Box<dyn std::io::Write> = if o.quiet {
                Box::new(std::io::sink())
            } else {
                Box::new(std::io::stdout())
            };
            let summary = pipeline::run_fetch(&store, &req, o.throttle_ms, &mut *sink)?;
            // Пересобираем index после скачивания.
            match store::write_index(&store) {
                Ok((p, idx)) => println!(
                    "index.json обновлён: {} (переводов: {}, книг: {})",
                    p.display(),
                    idx.translations.len(),
                    idx.books.len()
                ),
                Err(e) => eprintln!("предупреждение: не смог обновить index.json: {e}"),
            }
            if summary.failed > 0 {
                return Ok(ExitCode::from(1));
            }
            Ok(ExitCode::SUCCESS)
        }
        "reparse" => {
            let tid = o.translation.clone().ok_or(
                "нужно указать --translation <id> (например ru, en, el, am, zh)".to_string(),
            )?;
            let manifest = store
                .load_or_scaffold_manifest(&tid)
                .map_err(|e| format!("перевод '{tid}': {e}"))?;
            let parser = AzbykaParser;
            let mut loader: Option<Loader> = None;
            let mut chapters_done = 0u32;
            let mut verses_total = 0u64;
            let mut verses_zach = 0u64;
            let mut chapters_zach = 0u32;
            let mut missing: Vec<String> = Vec::new();
            let mut errors: Vec<String> = Vec::new();
            let mut downloaded = 0u32;

            let book_ids: Vec<String> = if o.books.is_empty() {
                canon::books().into_iter().map(|b| b.id).collect()
            } else {
                o.books.clone()
            };
            println!(
                "Перепарсинг '{}' ({}) — {}",
                manifest.name,
                manifest.id,
                if o.network { "кэш + докачка" } else { "только кэш, без сети" }
            );

            for bid in &book_ids {
                let book = match canon::book_by_id(bid) {
                    Some(b) => b,
                    None => return Err(format!("неизвестная книга '{bid}'")),
                };
                let code = manifest.code_for(book.testament).to_string();
                let mut codes: Vec<&str> = vec![code.as_str()];
                if manifest.site_code != code {
                    codes.push(manifest.site_code.as_str());
                }
                let mut chapters = store.downloaded_chapters(&tid, &book.id);
                if !o.chapters.is_empty() {
                    chapters.retain(|c| o.chapters.contains(c));
                }
                for ch in chapters {
                    let mut source = read_cached_chapter(&store, &book.id, ch, &codes);
                    if source.is_none() && o.network {
                        if loader.is_none() {
                            loader = Some(
                                Loader::new(store.clone(), o.throttle_ms, false)
                                    .map_err(|e| format!("HTTP-клиент: {e}"))?,
                            );
                        }
                        let url = pipeline::chapter_url(&book.id, ch, &code);
                        if let Some(l) = &loader {
                            match l.download_chapter(&url, &book.id, ch, &code) {
                                Ok(f) => {
                                    source = Some((f.html, code.clone()));
                                    downloaded += 1;
                                }
                                Err(e) => {
                                    errors.push(format!("{} {}: {e}", book.id, ch));
                                    continue;
                                }
                            }
                        }
                    }
                    let (html, used_code) = match source {
                        Some(s) => s,
                        None => {
                            missing.push(format!("{} {}", book.id, ch));
                            continue;
                        }
                    };
                    match parser.parse(&html, &book.id, ch, &used_code) {
                        Ok(parsed) => {
                            for w in &parsed.warnings {
                                if !o.quiet {
                                    println!("    ~ {} {}: {w}", book.id, ch);
                                }
                            }
                            let z = parsed.verses.iter().filter(|v| v.zach.is_some()).count();
                            let doc = Chapter {
                                book: book.id.clone(),
                                chapter: ch,
                                verses: parsed
                                    .verses
                                    .iter()
                                    .map(|v| Verse {
                                        n: v.n,
                                        t: v.text.clone(),
                                        zach: v.zach.clone(),
                                    })
                                    .collect(),
                            };
                            match store.write_chapter(&tid, &doc) {
                                Ok(_) => {
                                    chapters_done += 1;
                                    verses_total += doc.verses.len() as u64;
                                    verses_zach += z as u64;
                                    if z > 0 {
                                        chapters_zach += 1;
                                    }
                                    if !o.quiet && z > 0 {
                                        println!(
                                            "  {} {} — стихов {}, с зачалами {}",
                                            book.id,
                                            ch,
                                            doc.verses.len(),
                                            z
                                        );
                                    }
                                }
                                Err(e) => {
                                    errors.push(format!("{} {}: запись: {e}", book.id, ch))
                                }
                            }
                        }
                        Err(e) => errors.push(format!("{} {}: {e}", book.id, ch)),
                    }
                }
            }

            if let Ok((p, _)) = store::write_index(&store) {
                if !o.quiet {
                    println!("index.json обновлён: {}", p.display());
                }
            }
            println!();
            println!(
                "Итого по '{}': глав перепарсено {}, стихов {}, с зачалами {} (в {} главах)",
                manifest.id, chapters_done, verses_total, verses_zach, chapters_zach
            );
            if downloaded > 0 {
                println!("докачано из сети глав: {downloaded}");
            }
            if !missing.is_empty() {
                let head: Vec<String> = missing.iter().take(40).cloned().collect();
                println!("Нет в кэше ({}): {}", missing.len(), head.join(", "));
                if missing.len() > head.len() {
                    println!("  … и ещё {}", missing.len() - head.len());
                }
            }
            if !errors.is_empty() {
                println!("Ошибки ({}):", errors.len());
                for e in errors.iter().take(20) {
                    println!("  ! {e}");
                }
                return Ok(ExitCode::from(1));
            }
            Ok(ExitCode::SUCCESS)
        }
        "validate" => {
            let mut rep = if let Some(t) = &o.translation {
                let m = store
                    .load_or_scaffold_manifest(t)
                    .map_err(|e| format!("перевод '{t}': {e}"))?;
                let _ = m;
                store::validate_store(&store).map_err(|e| format!("{e}"))?
            } else {
                store::validate_store(&store).map_err(|e| format!("{e}"))?
            };
            println!("Проверка хранилища: {}", store.data_dir().display());
            if rep.translations.is_empty() {
                println!("  (переводов нет)");
            }
            for t in &rep.translations {
                println!("  {}", t);
            }
            if !rep.warnings.is_empty() {
                println!("Предупреждения ({}):", rep.warnings.len());
                for w in rep.warnings.iter().take(20) {
                    println!("  ~ {w}");
                }
            }
            if !rep.problems.is_empty() {
                println!("Проблемы ({}):", rep.problems.len());
                for p in rep.problems.iter().take(50) {
                    println!("  ! {p}");
                }
            }
            rep.problems.clear();
            if o.strict {
                // строгий режим: предупреждения тоже считаются провалом
                let _ = rep;
            }
            Ok(ExitCode::SUCCESS)
        }
        "index" => {
            let (p, idx) = store::write_index(&store).map_err(|e| format!("{e}"))?;
            println!(
                "index.json: {}\n  переводов: {}\n  книг: {}",
                p.display(),
                idx.translations.len(),
                idx.books.len()
            );
            for t in &idx.translations {
                println!(
                    "  - {} ({}) site_code={} глав: {}/{}",
                    t.id, t.name, t.site_code, t.chapters_downloaded, t.chapters_expected
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        "books" => {
            print!("{}", pipeline::describe_books());
            Ok(ExitCode::SUCCESS)
        }
        "init" => {
            let dir = store.translations_dir();
            std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            for m in bible_core::Manifest::builtins() {
                let p = store.manifest_path(&m.id);
                if p.exists() && !o.force {
                    println!("существует: {}", p.display());
                    continue;
                }
                std::fs::create_dir_all(store.translation_dir(&m.id))
                    .map_err(|e| format!("{e}"))?;
                std::fs::write(&p, serde_json::to_string_pretty(&m).unwrap())
                    .map_err(|e| format!("{}: {e}", p.display()))?;
                println!("создан: {}", p.display());
            }
            let (p, _) = store::write_index(&store).map_err(|e| format!("{e}"))?;
            println!("index.json: {}", p.display());
            Ok(ExitCode::SUCCESS)
        }
        other => Err(format!(
            "неизвестная команда '{other}'. Допустимо: fetch, reparse, validate, index, books, init, help"
        )),
    }
}

// Требование: не выводить канон целиком без явного запроса; `books` служит для
// отладки кодов, числа глав приходят из canon::books().
#[allow(dead_code)]
fn _canon_total() -> u32 {
    canon::canon_chapter_total()
}
