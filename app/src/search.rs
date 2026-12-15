//! Полнотекстовый поиск по стихам выбранного перевода и переход по ссылке
//! («Ин 3:16», «1 Кор 13», «Gen 1:1»).
//!
//! Индекс строится в фоновом потоке при первом открытии поиска (и при смене
//! перевода): читаются все главы перевода (~31 тыс. стихов), для каждого стиха
//! хранится «нормализованная» копия текста. Поиск — подстрочный, по всем словам
//! запроса сразу (порядок слов не важен); `ё` = `е`, регистр и (для греческого)
//! придыхания/ударения игнорируются.

use bible_core::canon::Book;
use bible_core::store::Store;
use serde::Deserialize;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

/// Сколько результатов показываем (остальное — «уточните запрос»).
pub const MAX_SHOWN: usize = 200;

// ───────────────────────────── нормализация ─────────────────────────────

/// Кладёт в `f` нормализованные символы, получившиеся из `c`.
fn push_norm(c: char, lang: &str, f: &mut dyn FnMut(char)) {
    for l in c.to_lowercase() {
        match lang {
            "el" => {
                for d in std::iter::once(l).nfd() {
                    if is_combining_mark(d) {
                        continue;
                    }
                    f(if d == 'ς' { 'σ' } else { d });
                }
            }
            "ru" => f(if l == 'ё' { 'е' } else { l }),
            _ => f(l),
        }
    }
}

pub fn norm(s: &str, lang: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        push_norm(c, lang, &mut |x| out.push(x));
    }
    out
}

/// Нормализованные символы + индекс исходного символа для каждого.
pub fn norm_with_map(s: &str, lang: &str) -> (Vec<char>, Vec<usize>) {
    let mut chars = Vec::with_capacity(s.len());
    let mut map = Vec::with_capacity(s.len());
    for (i, c) in s.chars().enumerate() {
        push_norm(c, lang, &mut |x| {
            chars.push(x);
            map.push(i);
        });
    }
    (chars, map)
}

/// Слова запроса. Текст в кавычках — одна «фраза».
pub fn terms(query: &str, lang: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quote = false;
    for c in query.chars() {
        match c {
            '"' | '«' | '»' | '“' | '”' => {
                if !cur.trim().is_empty() {
                    out.push(norm(cur.trim(), lang));
                }
                cur.clear();
                in_quote = !in_quote;
            }
            c if c.is_whitespace() && !in_quote => {
                if !cur.is_empty() {
                    out.push(norm(&cur, lang));
                    cur.clear();
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.trim().is_empty() {
        out.push(norm(cur.trim(), lang));
    }
    out.retain(|t| !t.is_empty());
    out
}

/// Какие символы исходного текста нужно подсветить для данных слов.
pub fn highlight_mask(text: &str, lang: &str, terms: &[String]) -> Vec<bool> {
    let n = text.chars().count();
    let mut mask = vec![false; n];
    let (chars, map) = norm_with_map(text, lang);
    for t in terms {
        let t: Vec<char> = t.chars().collect();
        if t.is_empty() || t.len() > chars.len() {
            continue;
        }
        let mut i = 0;
        while i + t.len() <= chars.len() {
            if chars[i..i + t.len()] == t[..] {
                for k in i..i + t.len() {
                    if let Some(&orig) = map.get(k) {
                        if orig < n {
                            mask[orig] = true;
                        }
                    }
                }
                i += t.len();
            } else {
                i += 1;
            }
        }
    }
    mask
}

// ───────────────────────────── индекс ─────────────────────────────

pub struct Entry {
    pub book: usize,
    pub chapter: u16,
    pub verse: u16,
    pub text: String,
    norm: String,
}

pub struct Index {
    pub translation: String,
    pub lang: String,
    pub entries: Vec<Entry>,
}

/// Всё, что нужно потоку для построения индекса (без ссылок на `Library`).
pub struct Source {
    pub store_root: PathBuf,
    pub translation: String,
    pub lang: String,
    /// (индекс книги, id книги, число глав)
    pub books: Vec<(usize, String, u16)>,
}

#[derive(Deserialize)]
struct RawChapter {
    #[serde(default)]
    verses: Vec<RawVerse>,
}

#[derive(Deserialize)]
struct RawVerse {
    n: u16,
    #[serde(default)]
    t: String,
}

fn build_index(src: &Source) -> Index {
    let store = Store::new(&src.store_root);
    let mut entries = Vec::with_capacity(32_000);
    for (book_idx, book_id, chapters) in &src.books {
        for ch in 1..=*chapters {
            let path = store.chapter_path(&src.translation, book_id, ch);
            let Ok(raw) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(parsed) = serde_json::from_str::<RawChapter>(&raw) else {
                continue;
            };
            for v in parsed.verses {
                let (_, rest) = crate::data::split_zach(&v.t);
                let text = bible_core::parser::sanitize_text(&rest, &src.lang);
                if text.is_empty() {
                    continue;
                }
                let n = norm(&text, &src.lang);
                entries.push(Entry {
                    book: *book_idx,
                    chapter: ch,
                    verse: v.n,
                    text,
                    norm: n,
                });
            }
        }
    }
    Index {
        translation: src.translation.clone(),
        lang: src.lang.clone(),
        entries,
    }
}

// ───────────────────────────── состояние окна поиска ─────────────────────────────

pub enum Status {
    Idle,
    Building { translation: String, rx: Receiver<Index> },
    Ready(Arc<Index>),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Reference {
    pub book: usize,
    pub chapter: u16,
    pub verse: Option<u16>,
}

pub struct FindState {
    pub open: bool,
    pub query: String,
    pub status: Status,
    /// Индексы в `Index::entries`, не более `MAX_SHOWN`.
    pub results: Vec<usize>,
    pub total: usize,
    pub reference: Option<Reference>,
    pub selected: usize,
    pub want_focus: bool,
    pub scroll_to_selected: bool,
    computed_for: (String, String),
}

impl Default for FindState {
    fn default() -> Self {
        FindState {
            open: false,
            query: String::new(),
            status: Status::Idle,
            results: Vec::new(),
            total: 0,
            reference: None,
            selected: 0,
            want_focus: false,
            scroll_to_selected: false,
            computed_for: (String::new(), String::new()),
        }
    }
}

impl FindState {
    pub fn index(&self) -> Option<&Arc<Index>> {
        match &self.status {
            Status::Ready(i) => Some(i),
            _ => None,
        }
    }

    pub fn is_building(&self) -> bool {
        matches!(self.status, Status::Building { .. })
    }

    /// Запускает построение индекса, если для `src.translation` его ещё нет.
    pub fn ensure_index(&mut self, ctx: &egui::Context, src: Source) {
        let have = match &self.status {
            Status::Ready(i) => i.translation == src.translation,
            Status::Building { translation, .. } => *translation == src.translation,
            Status::Idle => false,
        };
        if have {
            return;
        }
        let (tx, rx) = channel();
        let translation = src.translation.clone();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let idx = build_index(&src);
            let _ = tx.send(idx);
            ctx2.request_repaint();
        });
        self.status = Status::Building { translation, rx };
        self.results.clear();
        self.total = 0;
        self.computed_for = (String::new(), String::new());
    }

    /// Забирает готовый индекс из потока.
    pub fn poll(&mut self) {
        let done = match &self.status {
            Status::Building { rx, .. } => match rx.try_recv() {
                Ok(idx) => Some(Some(idx)),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(None),
            },
            _ => None,
        };
        match done {
            Some(Some(idx)) => self.status = Status::Ready(Arc::new(idx)),
            Some(None) => self.status = Status::Idle,
            None => {}
        }
    }

    /// Пересчитывает результаты, если изменился запрос или индекс.
    pub fn recompute(&mut self, books: &[Book]) {
        let Some(index) = self.index().cloned() else {
            return;
        };
        let key = (self.query.clone(), index.translation.clone());
        if key == self.computed_for {
            return;
        }
        self.computed_for = key;
        self.selected = 0;
        self.scroll_to_selected = true;
        self.results.clear();
        self.total = 0;
        self.reference = parse_reference(&self.query, books);

        let ts = terms(&self.query, &index.lang);
        // Слишком короткий запрос (один символ) даёт десятки тысяч совпадений.
        if ts.is_empty() || (ts.len() == 1 && ts[0].chars().count() < 2) {
            return;
        }
        for (i, e) in index.entries.iter().enumerate() {
            if ts.iter().all(|t| e.norm.contains(t.as_str())) {
                self.total += 1;
                if self.results.len() < MAX_SHOWN {
                    self.results.push(i);
                }
            }
        }
    }

    /// Число строк в списке: ссылка (если есть) + результаты.
    pub fn rows(&self) -> usize {
        self.results.len() + usize::from(self.reference.is_some())
    }
}

// ───────────────────────────── переход по ссылке ─────────────────────────────

/// Общепринятые русские сокращения книг в порядке канона приложения (`Book::order`, 1..=66).
const RU_ABBR: [&[&str]; 66] = [
    &["быт"], &["исх"], &["лев"], &["чис"], &["втор"], &["нав"], &["суд"], &["руф"],
    &["1цар"], &["2цар"], &["3цар"], &["4цар"], &["1пар"], &["2пар"], &["езд"],
    &["неем"], &["есф"], &["иов"], &["пс", "псал"], &["притч", "пр"], &["еккл"], &["песн"],
    &["ис"], &["иер"], &["плач"], &["иез"], &["дан"], &["ос"], &["иоил"], &["ам"], &["авд"],
    &["иона"], &["мих"], &["наум"], &["авв"], &["соф"], &["агг"], &["зах"], &["мал"],
    &["мф", "мат"], &["мк", "марк"], &["лк", "лук"], &["ин", "иоан"], &["деян"],
    // Порядок НЗ — как в каноне приложения (послания Павла, затем соборные).
    &["рим"], &["1кор"], &["2кор"], &["гал"], &["еф"], &["флп", "фил"], &["кол"],
    &["1фес"], &["2фес"], &["1тим"], &["2тим"], &["тит"], &["флм"], &["евр"],
    &["иак"], &["1пет"], &["2пет"], &["1ин"], &["2ин"], &["3ин"], &["иуд"], &["откр", "апок"],
];

fn compact(s: &str) -> String {
    norm(s, "ru")
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// Разбирает «Иоанна 3:16», «Ин 3», «1 Кор 13.4», «Gen 1 1».
pub fn parse_reference(query: &str, books: &[Book]) -> Option<Reference> {
    let q = query.trim();
    if q.is_empty() {
        return None;
    }
    // Хвост из чисел: до двух чисел, разделённых `:`, `.`, `,` или пробелом.
    let mut nums: Vec<u16> = Vec::new();
    let mut end = q.len();
    let bytes: Vec<(usize, char)> = q.char_indices().collect();
    let mut i = bytes.len();
    loop {
        // пропускаем разделители справа
        while i > 0 && matches!(bytes[i - 1].1, ' ' | ':' | '.' | ',' | '\u{a0}') {
            i -= 1;
        }
        let digits_end = i;
        while i > 0 && bytes[i - 1].1.is_ascii_digit() {
            i -= 1;
        }
        if i == digits_end {
            break;
        }
        let s: String = bytes[i..digits_end].iter().map(|(_, c)| *c).collect();
        // «1 Кор»: число прямо перед названием — часть названия, а не глава
        let n: u16 = s.parse().ok()?;
        if nums.len() == 2 {
            break;
        }
        nums.push(n);
        end = bytes.get(i).map(|(b, _)| *b).unwrap_or(0);
    }
    nums.reverse();
    // Если чисел нет — не ссылка (поиск по слову).
    if nums.is_empty() {
        return None;
    }
    let name_part = q[..end].trim();
    let name_c = compact(name_part);
    // Название пустое, а числа два: «1 3» — не ссылка. Название из одной цифры
    // («1 Кор»): число уже забрано как глава — возвращаем его в название.
    if name_c.is_empty() {
        return None;
    }
    if name_c.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let book = find_book(&name_c, books)?;
    let max = books.get(book)?.chapters;
    let chapter = *nums.first()?;
    if chapter == 0 || chapter > max {
        return None;
    }
    let verse = nums.get(1).copied().filter(|v| *v > 0);
    Some(Reference { book, chapter, verse })
}

fn find_book(name_c: &str, books: &[Book]) -> Option<usize> {
    if name_c.chars().count() < 2 {
        return None;
    }
    let mut exact: Option<usize> = None;
    let mut prefix: Option<usize> = None;
    for (idx, b) in books.iter().enumerate() {
        if !b.canonical {
            continue;
        }
        let mut names: Vec<String> = vec![compact(&b.names.ru), compact(&b.names.en)];
        names.extend(b.names.alt_ru.iter().map(|s| compact(s)));
        if (1..=66).contains(&b.order) {
            names.extend(RU_ABBR[b.order as usize - 1].iter().map(|s| compact(s)));
        }
        names.retain(|n| !n.is_empty());
        if names.iter().any(|n| n == name_c) {
            exact = exact.or(Some(idx));
        } else if names.iter().any(|n| n.starts_with(name_c)) {
            prefix = prefix.or(Some(idx));
        }
    }
    exact.or(prefix)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bible_core::canon::books;

    fn r(q: &str) -> Option<(String, u16, Option<u16>)> {
        let b = books();
        parse_reference(q, &b).map(|x| (b[x.book].id.clone(), x.chapter, x.verse))
    }

    #[test]
    fn parses_references() {
        assert_eq!(r("Ин 3:16"), Some(("Jn".into(), 3, Some(16))));
        assert_eq!(r("Иоанна 3"), Some(("Jn".into(), 3, None)));
        assert_eq!(r("быт 1.1"), Some(("Gen".into(), 1, Some(1))));
        assert_eq!(r("1 Кор 13"), Some(("1Cor".into(), 13, None)));
        assert_eq!(r("1кор 13:4"), Some(("1Cor".into(), 13, Some(4))));
        assert_eq!(r("Genesis 1 1"), Some(("Gen".into(), 1, Some(1))));
        assert_eq!(r("Пс 22"), Some(("Ps".into(), 22, None)));
    }

    #[test]
    fn rejects_non_references() {
        assert_eq!(r("любовь"), None);
        assert_eq!(r("3"), None);
        assert_eq!(r("Ин 99"), None); // в Евангелии от Иоанна 21 глава
        assert_eq!(r(""), None);
    }

    #[test]
    fn normalization() {
        assert_eq!(norm("Ёлка", "ru"), "елка");
        assert_eq!(norm("Λόγος ἦν", "el"), "λογοσ ην");
        assert_eq!(norm("τοῦ θεοῦ ς", "el"), "του θεου σ");
        assert_eq!(terms("«любовь Божия» вера", "ru"), vec!["любовь божия", "вера"]);
    }

    #[test]
    fn highlight_maps_back_to_original() {
        let m = highlight_mask("Ёлка и ёж", "ru", &["елка".to_string()]);
        assert_eq!(&m[..4], &[true, true, true, true]);
        assert!(!m[5]);
    }
}

