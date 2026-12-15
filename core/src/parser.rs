//! Разбор HTML станицы azbyka.ru (`/biblia/?<Book>.<chapter>&<code>`).
//!
//! Разметка (проверено вручную на Gen.1 для r/a/am/chn и Jn.1 для g):
//!
//! ```html
//! <div data-lang="r" data-chapter="1" data-line="1" data-verse="Gen.1:1"
//!      class="verse lang-r line-1 col-1 ">В начале…<span class="icon-check checkbox"></span></div>
//! ```
//!
//! Особенности, которые учитывает парсер:
//! * `class="verse … verse-chapter-title"` — КРАТКОЕ СОДЕРЖАНИЕ главы, не стих;
//! * стихи `data-verse="Gen.1:0"` — надписания (в `am` и `el-r`), не стихи;
//! * служебные вставки внутри текста:
//!   - `<abbr><span class="info">ПОЯСНЕНИЕ</span>[слово]<span class="cyn">это</abbr> …` —
//!     удаляемый блок; при этом `</abbr>` может «съесть» незакрытый `<span class="cyn">`,
//!     поэтому `info` удаляется вместе с «хвостом» до закрытия `<div>`;
//!   - `<span class="icon-check checkbox">` — удаляется;
//!   - `<span class="cyn">это</span>` вне блока `info` — содержимое остаётся текстом;
//! * греческий содержит HTML-сущности вида `&Mu;`, `&alpha;`, `&rho;` — их надо
//!   декодировать, иначе текст будет мусором.

use scraper::{Html, Selector};
use std::collections::HashSet;

/// Один стих, извлечённый из страницы.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedVerse {
    pub n: u16,
    pub text: String,
    /// Номер зачала, если стих начинается с пометки `[Зач. N.]`.
    pub zach: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ParsedChapter {
    pub book: String,
    pub chapter: u16,
    /// Код языка, реально найденный в разметке (`r`, `a`, `el-r`, `g`, `am`, `chn`).
    pub lang: String,
    pub verses: Vec<ParsedVerse>,
    /// Сколько блоков было пропущено как непригодные (заголовки, verse:0).
    pub skipped: usize,
    /// Предупреждения для лога (не ошибки).
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone)]
pub enum ParseError {
    /// На странице нет ни одного `div.verse[data-verse]` — значит, не та страница
    /// (404-заглушка, captcha, редирект на каталог).
    NoVerses { book: String, chapter: u16 },
    /// Стихи есть, но их `data-lang`/`lang-*` не совпадает с запрошенным кодом.
    LangMismatch { expected: String, found: Vec<String> },
    /// Книга/глава в data-verse не совпадают с запрошенными.
    WrongChapter { book: String, chapter: u16, found: String },
    Empty,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParseError::NoVerses { book, chapter } => {
                write!(f, "на странице нет стихов (div.verse[data-verse]) для {book} {chapter}")
            }
            ParseError::LangMismatch { expected, found } => write!(
                f,
                "язык разметки не совпадает: ожидался '{expected}', в HTML найдено [{}]",
                found.join(", ")
            ),
            ParseError::WrongChapter { book, chapter, found } => write!(
                f,
                "страница вернула другую главу: ожидалась {book} {chapter}, в data-verse '{found}'"
            ),
            ParseError::Empty => write!(f, "пустой HTML"),
        }
    }
}

impl std::error::Error for ParseError {}

/// Контракт парсера: по HTML страницы и ожидаемым параметрам выдать стихи.
pub trait ChapterParser {
    fn name(&self) -> &'static str;
    fn parse(
        &self,
        html: &str,
        book: &str,
        chapter: u16,
        expected_lang: &str,
    ) -> Result<ParsedChapter, ParseError>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct AzbykaParser;

impl ChapterParser for AzbykaParser {
    fn name(&self) -> &'static str {
        "azbyka"
    }

    fn parse(
        &self,
        html: &str,
        book: &str,
        chapter: u16,
        expected_lang: &str,
    ) -> Result<ParsedChapter, ParseError> {
        if html.trim().is_empty() {
            return Err(ParseError::Empty);
        }
        let cleaned = strip_service_inserts(html);
        let doc = Html::parse_document(&cleaned);

        let verse_sel = Selector::parse("div.verse[data-verse]").expect("sel");
        let _cul_sel = Selector::parse("div.verse-chapter-title").ok();

        let mut verses = Vec::new();
        let mut skipped = 0usize;
        let mut seen_langs: HashSet<String> = HashSet::new();
        let mut warnings = Vec::new();
        let mut first_verse_attr = String::new();
        let mut last_n: Option<u16> = None;

        for el in doc.select(&verse_sel) {
            let classes: Vec<&str> = el.value().classes().collect();

            // Краткое содержание главы — не стих.
            if classes.iter().any(|c| *c == "verse-chapter-title") {
                skipped += 1;
                continue;
            }

            let data_verse = el.value().attr("data-verse").unwrap_or("").trim().to_string();
            if data_verse.is_empty() {
                skipped += 1;
                continue;
            }
            if first_verse_attr.is_empty() {
                first_verse_attr = data_verse.clone();
            }

            // data-verse = "<Book>.<chapter>:<verse>"
            let (bpart, npart) = match data_verse.rsplit_once(':') {
                Some(x) => x,
                None => {
                    skipped += 1;
                    continue;
                }
            };
            let (book_part, ch_part) = match bpart.rsplit_once('.') {
                Some(x) => x,
                None => {
                    skipped += 1;
                    continue;
                }
            };
            if pq_caseless_eq(book_part, book) {
                // совпадает
            } else {
                return Err(ParseError::WrongChapter {
                    book: book.to_string(),
                    chapter,
                    found: data_verse.clone(),
                });
            }
            let parsed_ch: u16 = ch_part.parse().unwrap_or(0);
            if parsed_ch != chapter {
                return Err(ParseError::WrongChapter {
                    book: book.to_string(),
                    chapter,
                    found: data_verse.clone(),
                });
            }

            let n: u16 = match npart.parse() {
                Ok(v) => v,
                Err(_) => {
                    skipped += 1;
                    continue;
                }
            };
            if n == 0 {
                // Надписание псалма/главы. Не стих — сохраняем отдельно как
                // «n":0» только если текст непустой и это первая запись.
                // Проще и полезнее: пропускаем, но записываем в лог.
                skipped += 1;
                continue;
            }

            // Язык блока: data-lang или класс lang-<code>.
            let diag_lang = el
                .value()
                .attr("data-lang")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    classes
                        .iter()
                        .find_map(|c| c.strip_prefix("lang-").map(|s| s.to_string()))
                })
                .unwrap_or_default();
            if !diag_lang.is_empty() {
                seen_langs.insert(diag_lang);
            }

            let raw_text = clean_text(&el);
            let (zach, text) = split_zachala(&raw_text);
            let text = sanitize_text(&text, expected_lang);
            if text.is_empty() {
                warnings.push(format!("стих {n} пустой после очистки"));
                continue;
            }
            if let Some(prev) = last_n {
                if n <= prev && n != prev + 1 {
                    warnings.push(format!("непоследовательная нумерация: {prev} → {n}"));
                }
            }
            last_n = Some(n);
            verses.push(ParsedVerse { n, text, zach });
        }

        if verses.is_empty() {
            return Err(ParseError::NoVerses { book: book.to_string(), chapter });
        }

        let found_lang = pick_lang(&seen_langs);
        if !expected_lang.trim().is_empty() {
            let ok = seen_langs.iter().any(|l| lang_matches(l, expected_lang));
            if !ok {
                let mut found: Vec<String> = seen_langs.iter().cloned().collect();
                found.sort();
                return Err(ParseError::LangMismatch {
                    expected: expected_lang.to_string(),
                    found,
                });
            }
        }

        // Убираем сквозные номера: некоторые стихи могут повторяться при
        // переносах. Оставляем первое вхождение каждого номера.
        verses.sort_by_key(|v| v.n);
        verses.dedup_by_key(|v| v.n);

        Ok(ParsedChapter {
            book: book.to_string(),
            chapter,
            lang: found_lang.unwrap_or_else(|| expected_lang.to_string()),
            verses,
            skipped,
            warnings,
        })
    }
}

/// Сравнение кодов книг без учёта регистра (сайт использует `Gen`, `1Sam`).
fn pq_caseless_eq(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// Совпадает ли найденный в разметке код языка с ожидаемым.
/// Допускаем варианты: `el` ↔ `el-r`, `chn` ↔ `zh`, `r` ↔ `ru`.
fn lang_matches(found: &str, expected: &str) -> bool {
    if found.eq_ignore_ascii_case(expected) {
        return true;
    }
    fn norm(s: &str) -> &str {
        match s {
            "ru" => "r",
            "en" => "a",
            "zh" => "chn",
            "g" | "el" => "el-r",
            other => other,
        }
    }
    norm(found) == norm(expected) || found.starts_with(&format!("{expected}-"))
}

fn pick_lang(seen: &HashSet<String>) -> Option<String> {
    let mut v: Vec<&String> = seen.iter().collect();
    v.sort();
    v.first().map(|s| s.to_string())
}

// ───────────────────────── предварительная чистка HTML ─────────────────────────

/// Вырезает из HTML служебные вставки, которые ломают разбор текста:
///
/// 1. `<span class="info">…</span>` — пояснение переводчиков; удаляется только
///    сам span (при сборе текста). Слова в квадратных скобках после него
///    (`[И увидел Бог, что это хорошо.]`) — часть синодального текста (вставка
///    из Септуагинты) и остаются в стихе вместе со всем, что идёт дальше.
/// 2. `<span class="icon-check checkbox">…</span>` — служебная галочка.
/// 3. Служебный `<div class="verse-chapter-title">` (краткое содержание) —
///    вырезается целиком до `</div>`.
fn strip_service_inserts(html: &str) -> String {
    // ВАЖНО: `<span class="info">` (пояснение переводчиков) убирается при сборе
    // текста (`is_service`), а всё, что стоит ПОСЛЕ него в стихе, — это Писание:
    // раньше `strip_info_tail` резал «хвост» до `</div>` и обрезал стих
    // (Быт 1:8 терял «И был вечер, и было утро…», ~2300 стихов синодального текста).
    let mut out = strip_span_blocks(html, "class=\"icon-check");
    // Сноски «//*По переводу 70-ти: …» — вариант чтения, не текст стиха.
    out = strip_span_blocks(&out, "class=\"snos\"");
    out = strip_span_blocks(&out, "class=\"snosCit\"");
    out = strip_span_blocks(&out, "class=\"verse-chapter-title");
    out
}

/// Удаляет `<tag …MARKER…>` … соответствующий `</tag>` (с учётом вложенности
/// того же тега).
fn strip_span_blocks_html(html: &str, marker: &str, tag: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    let open_pat = format!("<{tag}");
    let close_pat = format!("</{tag}");
    while let Some(mi) = rest.find(marker) {
        // Находим начало тега, в котором лежит marker.
        let start = match rest[..mi].rfind(&open_pat) {
            Some(s) => s,
            None => {
                out.push_str(&rest[..mi + marker.len()]);
                rest = &rest[mi + marker.len()..];
                continue;
            }
        };
        out.push_str(&rest[..start]);
        let after = &rest[start..];
        // Ищем конец тега.
        let tag_end = match after.find('>') {
            Some(e) => e + 1,
            None => {
                rest = after;
                continue;
            }
        };
        let mut depth = 1i32;
        let mut pos = tag_end;
        let mut end = after.len();
        while pos < after.len() {
            let next_open = after[pos..].find(&open_pat).map(|p| p + pos);
            let next_close = after[pos..].find(&close_pat).map(|p| p + pos);
            match (next_open, next_close) {
                (Some(o), Some(c)) if o < c => {
                    depth += 1;
                    pos = o + open_pat.len();
                }
                (_, Some(c)) => {
                    depth -= 1;
                    let e = after[c..].find('>').map(|p| p + c + 1).unwrap_or(after.len());
                    if depth == 0 {
                        end = e;
                        break;
                    }
                    pos = e;
                }
                (None, None) => break,
                (Some(o), None) => {
                    pos = o + open_pat.len();
                }
            }
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

fn strip_span_blocks(html: &str, marker: &str) -> String {
    strip_span_blocks_html(html, marker, "span")
}

// ───────────────────────── извлечение текста ─────────────────────────

/// Обходит дерево элемента и собирает текст, пропуская служебные узлы.
fn clean_text(el: &scraper::ElementRef<'_>) -> String {
    let mut buf = String::new();
    collect(el, &mut buf);
    normalize_ws(&buf)
}

fn is_service(node: &scraper::Node) -> bool {
    use scraper::Node;
    let el = match node {
        Node::Element(e) => e,
        _ => return false,
    };
    let classes: Vec<&str> = el.classes().collect();
    if classes.iter().any(|c| {
        matches!(
            *c,
            "icon-check" | "checkbox" | "info" | "verse-chapter-title" | "verse-num" | "vnum"
        )
    }) {
        return true;
    }
    // <abbr> без класса — контейнер пояснения; в тексте его обычно не бывает,
    // но на всякий случай не разворачиваем, если внутри есть info.
    false
}

fn collect(node: &scraper::element_ref::ElementRef<'_>, buf: &mut String) {
    for child in node.children() {
        match child.value() {
            scraper::Node::Text(t) => {
                buf.push_str(&decode_entities(t));
            }
            scraper::Node::Element(_) => {
                if is_service(child.value()) {
                    continue;
                }
                let child_ref = scraper::ElementRef::wrap(child);
                if let Some(cr) = child_ref {
                    collect(&cr, buf);
                }
            }
            _ => {}
        }
    }
}

// ───────────────────────── зачала ─────────────────────────

/// Пробельные символы, встречающиеся вокруг пометки зачала: обычный пробел,
/// неразрывный (`&nbsp;`), тонкий и т.п.
fn is_zach_ws(c: char) -> bool {
    c.is_whitespace() || c == '\u{00a0}' || c == '\u{2009}' || c == '\u{202f}' || c == '\u{2007}'
}

/// Отделяет пометку зачала от текста стиха.
///
/// На azbyka пометка размечена как
/// `[<span class="zachala"><a …>Зач. 228.</a></span>] Итак, подражайте…`,
/// то есть после нормализации пробелов выглядит как `[Зач. 228.] Текст`.
/// Обычно она стоит в начале стиха, но бывает и в середине
/// (`Иначе, [Зач. 161.] что делают…`) — тогда зачало начинается внутри стиха;
/// пометка всё равно убирается из текста и попадает в поле `zach`.
///
/// Возвращает (номер зачала, чистый текст). Если пометки нет — `(None, text)`.
pub fn split_zachala(text: &str) -> (Option<String>, String) {
    // 1. Пометки в квадратных скобках — основной и единственный реальный вариант.
    let mut zach: Option<String> = None;
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut changed = false;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        let found = after.find(']').and_then(|close| {
            let inner = &after[..close];
            let compact: String = inner.chars().filter(|c| !is_zach_ws(*c)).collect();
            // «Зач. 12.» / «Зач 12.» — но не «Зачем…».
            let is_zach = compact.starts_with("Зач.");
            if !is_zach {
                return None;
            }
            let num: String = inner.chars().filter(|c| c.is_ascii_digit()).collect();
            if num.is_empty() {
                return None;
            }
            Some((num, close))
        });
        match found {
            Some((num, close)) => {
                out.push_str(&rest[..open]);
                rest = &after[close + 1..];
                if zach.is_none() {
                    zach = Some(num);
                }
                changed = true;
            }
            None => {
                out.push_str(&rest[..open + 1]);
                rest = &rest[open + 1..];
            }
        }
    }
    out.push_str(rest);

    // 2. Вариант без скобок в начале стиха: «Зач. 12. Текст».
    if !changed {
        if let Some((num, tail)) = strip_bare_zachala(&out) {
            return finalize_zach(num, tail, text);
        }
        return (None, text.to_string());
    }

    finalize_zach_opt(zach, &out, text)
}

/// Разбор пометки без квадратных скобок: `Зач. 12.` (с необязательными пробелами).
fn strip_bare_zachala(text: &str) -> Option<(String, &str)> {
    let s = text.trim_start_matches(is_zach_ws);
    let after = s.strip_prefix("Зач")?;
    let after = after.trim_start_matches(is_zach_ws);
    let after = after.strip_prefix('.')?;
    let after = after.trim_start_matches(is_zach_ws);
    let dlen = after.chars().take_while(|c| c.is_ascii_digit()).count();
    if dlen == 0 {
        return None;
    }
    let num = after[..dlen].to_string();
    let tail = after[dlen..].trim_start_matches(is_zach_ws);
    let tail = tail.strip_prefix('.').unwrap_or(tail);
    Some((num, tail.trim_start_matches(is_zach_ws)))
}

fn finalize_zach(num: String, tail: &str, original: &str) -> (Option<String>, String) {
    finalize_zach_opt(Some(num), tail, original)
}

fn finalize_zach_opt(
    zach: Option<String>,
    without_marker: &str,
    original: &str,
) -> (Option<String>, String) {
    let cleaned = collapse_ws(without_marker);
    // Стих, состоящий только из пометки, не обедняем — отдаём как было.
    if cleaned.is_empty() || zach.is_none() {
        return (None, original.to_string());
    }
    (zach, cleaned)
}

/// Схлопывает пробельные серии в один пробел и обрезает края. Нужна после
/// вырезания пометки из середины текста, чтобы не осталось двойного пробела.
fn collapse_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = false;
    for ch in s.chars() {
        if is_zach_ws(ch) {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out.trim().to_string()
}

/// Декодирует HTML-сущности и нормализует пробелы.
/// Чистка артефактов источника, не относящихся к тексту Писания:
///  * мягкие переносы (U+00AD — в греческом их тысячи), невидимые символы;
///  * в китайских псалмах azbyka ставит перед каждым стихом ссылку по еврейской
///    нумерации («18:1耶和华…») — это не текст, а справочная пометка.
///
/// `lang` — код перевода или сайта (`zh`/`chn`, `ru`/`r`, …).
pub fn sanitize_text(text: &str, lang: &str) -> String {
    let cleaned: String = text
        .chars()
        .filter(|c| !matches!(*c, '\u{00ad}' | '\u{200b}' | '\u{2060}' | '\u{feff}'))
        .collect();
    let cleaned = if matches!(lang, "zh" | "chn") {
        strip_ref_prefix(&cleaned).to_string()
    } else {
        cleaned
    };
    cleaned.trim().to_string()
}

/// Отрезает ведущую пометку вида `18:1` (1–3 цифры, двоеточие, 1–3 цифры).
fn strip_ref_prefix(s: &str) -> &str {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == 0 || i > 3 || i >= b.len() || b[i] != b':' {
        return s;
    }
    let start = i + 1;
    let mut j = start;
    while j < b.len() && b[j].is_ascii_digit() {
        j += 1;
    }
    if j == start || j - start > 3 {
        return s;
    }
    s[j..].trim_start()
}

fn normalize_ws(s: &str) -> String {
    let decoded = decode_entities(s);
    let mut out = String::with_capacity(decoded.len());
    let mut prev_space = false;
    for ch in decoded.chars() {
        let is_ws = ch.is_whitespace() || ch == '\u{00a0}';
        if is_ws {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out.trim().to_string()
}

/// Минимальный декодер сущностей: именованные из таблицы HTML4 + `&#N;` и `&#xN;`.
pub fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < s.len() {
        let ch = s[i..].chars().next().unwrap();
        if ch != '&' {
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        // Ищем ';' в разумных пределах.
        let end = match s[i..].find(';') {
            Some(e) if e <= 12 => i + e,
            _ => {
                out.push('&');
                i += 1;
                continue;
            }
        };
        let ent = &s[i + 1..end];
        if let Some(decoded) = lookup_entity(ent) {
            out.push(decoded);
            i = end + 1;
        } else {
            out.push('&');
            i += 1;
        }
        let _ = bytes;
    }
    out
}

fn lookup_entity(ent: &str) -> Option<char> {
    if let Some(num) = ent.strip_prefix('#') {
        let n = if let Some(hex) = num.strip_prefix('x').or_else(|| num.strip_prefix('X')) {
            u32::from_str_radix(hex, 16).ok()?
        } else {
            num.parse::<u32>().ok()?
        };
        return char::from_u32(n);
    }
    // Греческие буквы — наиболее частый случай после `&`.
    let c = match ent {
        // греческий
        "Alpha" => 'Α', "Beta" => 'Β', "Gamma" => 'Γ', "Delta" => 'Δ', "Epsilon" => 'Ε',
        "Zeta" => 'Ζ', "Eta" => 'Η', "Theta" => 'Θ', "Iota" => 'Ι', "Kappa" => 'Κ',
        "Lambda" => 'Λ', "Mu" => 'Μ', "Nu" => 'Ν', "Xi" => 'Ξ', "Omicron" => 'Ο',
        "Pi" => 'Π', "Rho" => 'Ρ', "Sigma" => 'Σ', "Tau" => 'Τ', "Upsilon" => 'Υ',
        "Phi" => 'Φ', "Chi" => 'Χ', "Psi" => 'Ψ', "Omega" => 'Ω',
        "alpha" => 'α', "beta" => 'β', "gamma" => 'γ', "delta" => 'δ', "epsilon" => 'ε',
        "zeta" => 'ζ', "eta" => 'η', "theta" => 'θ', "iota" => 'ι', "kappa" => 'κ',
        "lambda" => 'λ', "mu" => 'μ', "nu" => 'ν', "xi" => 'ξ', "omicron" => 'ο',
        "pi" => 'π', "rho" => 'ρ', "sigmaf" => 'ς', "sigma" => 'σ', "tau" => 'τ',
        "upsilon" => 'υ', "phi" => 'φ', "chi" => 'χ', "psi" => 'ψ', "omega" => 'ω',
        // базовая латиница/пунктуация
        "amp" => '&', "lt" => '<', "gt" => '>', "quot" => '"', "apos" => '\'',
        "nbsp" => '\u{00a0}', "laquo" => '«', "raquo" => '»', "mdash" => '—',
        "ndash" => '–', "hellip" => '…', "copy" => '©', "reg" => '®',
        "rsquo" => '\u{2019}', "lsquo" => '\u{2018}', "ldquo" => '\u{201c}', "rdquo" => '\u{201d}',
        "times" => '×', "divide" => '÷', "deg" => '°', "plusmn" => '±', "frac12" => '½',
        "frac14" => '¼', "frac34" => '¾', "sup2" => '²', "sup3" => '³', "middot" => '·',
        "bull" => '•', "dagger" => '†', "sect" => '§', "para" => '¶', "euro" => '€',
        "shy" => '\u{00ad}',
        _ => return None,
    };
    Some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAG: &str = r#"<html><body>
<div  class="verse lang-r line-1 col-1  verse-chapter-title">
   1 Сотворение неба и земли; 26 сотворение человека.
</div>
<div
        data-lang="r"
        data-chapter="1"
        data-line="1"
        data-verse="Gen.1:1"
		 class="verse lang-r line-1 col-1 ">В начале сотворил Бог небо и землю.<span class="icon-check checkbox"></span>
	</div>
<div
        data-lang="r"
        data-chapter="1"
        data-line="8"
        data-verse="Gen.1:8"
		 class="verse lang-r line-8 col-1 ">И назвал Бог твердь небом. <abbr><span class="info" aria-hidden=true>В тексте Ветхого Завета в квадратные скобки заключены слова</span>[И увидел Бог, что <span class="cyn" title="Слова">это</abbr> хорошо.]</span> И был вечер, и был утро: день второй.<span class="icon-check checkbox"></span>
	</div>
<div
        data-lang="r"
        data-chapter="1"
        data-line="9"
        data-verse="Gen.1:9"
		 class="verse lang-r line-9 col-1 ">И сказал Бог: да соберется вода, которая под небом, в одно место, и да явится суша.<span class="icon-check checkbox"></span>
	</div>
</body></html>"#;

    #[test]
    fn parses_verses_and_skips_chapter_title() {
        let p = AzbykaParser;
        let ch = p.parse(FRAG, "Gen", 1, "r").unwrap();
        // У заголовка главы нет data-verse, поэтому селектор его не видит вовсе
        // (skipped=0) — главное, он не попал в стихи.
        assert_eq!(ch.skipped, 0, "у div.verse-chapter-title нет data-verse");
        assert!(
            !ch.verses.iter().any(|v| v.text.contains("Сотворение неба")),
            "заголовок главы протёк в стихи"
        );
        assert_eq!(ch.verses.len(), 3);
        assert_eq!(ch.verses[0].n, 1);
        assert_eq!(ch.verses[0].text, "В начале сотворил Бог небо и землю.");
        assert_eq!(ch.lang, "r");
    }

    #[test]
    fn keeps_whole_verse_after_translator_note() {
        let p = AzbykaParser;
        let ch = p.parse(FRAG, "Gen", 1, "r").unwrap();
        let v8 = ch.verses.iter().find(|v| v.n == 8).unwrap();
        // Пояснение переводчиков (info) — не Писание.
        assert!(!v8.text.contains("квадратные"), "текст пояснения остался: {}", v8.text);
        // Всё остальное — Писание: вставка из Септуагинты в скобках и продолжение стиха.
        assert_eq!(
            v8.text,
            "И назвал Бог твердь небом. [И увидел Бог, что это хорошо.] И был вечер, и был утро: день второй.",
            "стих обрезан или искажён"
        );
    }

    #[test]
    fn sanitize_removes_soft_hyphens_and_zh_refs() {
        assert_eq!(sanitize_text("πάν\u{ad}των τού\u{ad}των", "el"), "πάντων τούτων");
        assert_eq!(sanitize_text("18:1耶和华我的力量", "zh"), "耶和华我的力量");
        assert_eq!(sanitize_text("119:176 我如亡羊", "chn"), "我如亡羊");
        // не китайский — числа в начале не трогаем
        assert_eq!(sanitize_text("12:3 text", "en"), "12:3 text");
        // длинное число — не ссылка
        assert_eq!(sanitize_text("1234:5 x", "zh"), "1234:5 x");
    }

    #[test]
    fn rejects_wrong_language() {
        let p = AzbykaParser;
        let err = p.parse(FRAG, "Gen", 1, "a").unwrap_err();
        assert!(matches!(err, ParseError::LangMismatch { .. }), "{err:?}");
    }

    #[test]
    fn rejects_wrong_chapter() {
        let p = AzbykaParser;
        let err = p.parse(FRAG, "Gen", 3, "r").unwrap_err();
        assert!(matches!(err, ParseError::WrongChapter { .. }), "{err:?}");
    }

    #[test]
    fn decodes_greek_entities() {
        let s = decode_entities("&Mu;&alpha;&kappa;ά&rho;&iota;&omicron;&sigmaf;");
        assert_eq!(s, "Μακάριος");
        assert_eq!(decode_entities("a &amp; b"), "a & b");
        assert_eq!(decode_entities("&#8220;x&#8221;"), "\u{201c}x\u{201d}");
    }

    #[test]
    fn skips_verse_zero_and_keeps_cyn_text() {
        let html = r#"<div data-lang="am" data-verse="Gen.1:0" class="verse lang-am line-0 col-1 "><span class="cyn" title="t">ЗАГОЛОВОК</span></div>
<div data-lang="am" data-verse="Gen.1:1" class="verse lang-am line-1 col-1 ">Ի սկզբանէ<span class="icon-check checkbox"></span></div>"#;
        let ch = AzbykaParser.parse(html, "Gen", 1, "am").unwrap();
        assert_eq!(ch.verses.len(), 1);
        assert_eq!(ch.verses[0].text, "Ի սկզբանէ");
        assert_eq!(ch.skipped, 1);
    }

    #[test]
    fn keeps_inline_cyn_without_info() {
        let html = r#"<div data-lang="r" data-verse="Gen.1:1" class="verse lang-r line-1 col-1 ">И увидел Бог, что <span class="cyn" title="t">это</span> хорошо.<span class="icon-check checkbox"></span></div>"#;
        let ch = AzbykaParser.parse(html, "Gen", 1, "r").unwrap();
        assert_eq!(ch.verses[0].text, "И увидел Бог, что это хорошо.");
    }

    #[test]
    fn extracts_zachalo_from_verse_start() {
        let html = r#"<div data-lang="r" data-verse="Eph.5:1" class="verse lang-r line-1 col-1 ">[<span class="zachala"><a href="https://azbyka.ru/zachala" target="_blank" title="зачало">Зач. 228.</a></span>] Итак, подражайте Богу, как чада возлюбленные,<span class="icon-check checkbox"></span></div>"#;
        let ch = AzbykaParser.parse(html, "Eph", 5, "r").unwrap();
        assert_eq!(ch.verses[0].zach.as_deref(), Some("228"));
        assert_eq!(ch.verses[0].text, "Итак, подражайте Богу, как чада возлюбленные,");
        assert!(
            !ch.verses[0].text.starts_with(' '),
            "текст не должен начинаться с пробела: {:?}",
            ch.verses[0].text
        );
    }

    #[test]
    fn extracts_zachalo_in_middle_and_keeps_text() {
        // Зачало может начинаться с середины стиха — пометку всё равно уносим в поле.
        let (zach, text) = split_zachala("Иначе, [Зач. 161.] что делают крестящиеся для мертвых?");
        assert_eq!(zach.as_deref(), Some("161"));
        assert_eq!(text, "Иначе, что делают крестящиеся для мертвых?");
    }

    #[test]
    fn zachala_tolerates_nbsp_and_leading_spaces() {
        let (z, t) = split_zachala("\u{00a0}\u{00a0}[Зач.\u{00a0}120.] Текст стиха");
        assert_eq!(z.as_deref(), Some("120"));
        assert_eq!(t, "Текст стиха");

        let (z, t) = split_zachala("   [ Зач. 1. ] В начале было Слово");
        assert_eq!(z.as_deref(), Some("1"));
        assert_eq!(t, "В начале было Слово");
    }

    #[test]
    fn zachala_ignores_words_and_plain_text() {
        let (z, t) = split_zachala("Зачем вы не построите Мне дома кедрового?");
        assert!(z.is_none());
        assert_eq!(t, "Зачем вы не построите Мне дома кедрового?");

        let (z, t) = split_zachala("[И увидел Бог], что это хорошо.");
        assert!(z.is_none());
        assert_eq!(t, "[И увидел Бог], что это хорошо.");
    }

    #[test]
    fn verse_with_only_zachalo_is_kept_as_is() {
        // Стих, где после пометки ничего нет, не обедняем.
        let (z, t) = split_zachala("[Зач. 2.]");
        assert!(z.is_none());
        assert_eq!(t, "[Зач. 2.]");
    }
}
