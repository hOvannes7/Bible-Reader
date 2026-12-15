//! Загрузчик страниц azbyka.ru с rate-limit, кэшем и русскими ошибками.
//!
//! Цель — только обычное чтение публичных страниц. Мы честно держим паузу между
//! запросами (по умолчанию 1200 мс) и добавляем случайную задержку, чтобы не
//! долбить сайт. Кэш сырого HTML лежит в `cache/raw/<sha1>.html` и позволяет
//! повторный запуск без сети (если только не передан `--refresh`).

use crate::store::Store;
use rand::Rng;
use sha2::{Digest, Sha256};
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// User-Agent, который видит сайт.
pub const USER_AGENT: &str = "bible-reader/1.0 (personal desktop reader)";
/// Сколько раз пробуем запрос перед тем, как сдаться.
const MAX_ATTEMPTS: u32 = 3;
/// Между попытками — фиксированная пауза.
const RETRY_DELAY: Duration = Duration::from_secs(2);
/// Максимальная задержка HTTP-ответа.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// Добавочная случайная задержка: от 0 до этого значения.
const JITTER_RANGE_MS: u64 = 400;

/// Потокобезопасный планировщик: глобальный минимум 1 запрос в ~1.2 c, плюс
/// случайный джиттер. Используется внутри процесса одним потоком загрузки.
#[derive(Debug)]
pub struct Throttle {
    min_interval: Duration,
    last: Option<Instant>,
}

impl Throttle {
    pub fn new(min_interval: Duration) -> Throttle {
        Throttle { min_interval, last: None }
    }

    /// Ждать ровно столько, сколько нужно, чтобы прошло `min_interval` с прошлого
    /// вызова (плюс джиттер), затем отметить время. Первый вызов не ждёт.
    pub fn wait(&mut self) {
        let now = Instant::now();
        let wait_for = match self.last {
            Some(prev) => {
                let elapsed = now.duration_since(prev);
                self.min_interval.saturating_sub(elapsed)
            }
            None => Duration::ZERO,
        };
        if !wait_for.is_zero() {
            std::thread::sleep(wait_for);
        }
        // Джиттер после базовой паузы, чтобы не попадать в одинаковые окна.
        let jitter = Duration::from_millis(rand::thread_rng().gen_range(0..=JITTER_RANGE_MS));
        std::thread::sleep(jitter);
        self.last = Some(Instant::now());
    }
}

/// Аккумулятор статистики за сессию загрузки.
#[derive(Debug, Default)]
pub struct DownloadStats {
    pub requests: AtomicU64,
    pub cache_hits: AtomicU64,
    pub http_ok: AtomicU64,
    pub http_retry: AtomicU64,
    pub http_skipped: AtomicU64, // 404/непригодные — пропущены
    pub failed: AtomicU64,
    pub bytes: AtomicU64,
    pub stop: AtomicBool,
}

impl DownloadStats {
    fn new() -> DownloadStats {
        DownloadStats::default()
    }
}

/// Результат одной главы: либо скачанный/спарсенный HTML, либо «пропустить».
#[derive(Debug)]
pub struct Fetched {
    pub html: String,
    pub from_cache: bool,
    pub bytes: u64,
}

/// Совокупный разультат загрузки набора глав — для сводки.
#[derive(Debug, Default)]
pub struct FetchSummary {
    pub ok: u32,
    pub skipped: u32,
    pub failed: u32,
    pub cache_hits: u32,
    pub total_verses: u64,
    pub failures: Vec<String>,
}

#[derive(Debug, Clone)]
pub enum FetchError {
    /// HTTP-статус, при котором имеет смысл продолжать.
    Skip { reason: String },
    /// Непреодолимая проблема — дальше качать ту же книгу бессмысленно.
    Fatal { reason: String },
    Network { reason: String },
    RetriesExhausted { reason: String },
    Poisoned,
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FetchError::Skip { reason } => write!(f, "пропускаю: {reason}"),
            FetchError::Fatal { reason } => write!(f, "не преодолимо: {reason}"),
            FetchError::Network { reason } => write!(f, "сеть: {reason}"),
            FetchError::RetriesExhausted { reason } => write!(f, "не удалось после попыток: {reason}"),
            FetchError::Poisoned => write!(f, "внутренняя ошибка загрузчика"),
        }
    }
}

/// Глобальный клиент. Создаётся один раз.
pub struct Loader {
    client: reqwest::blocking::Client,
    store: Store,
    throttle: std::sync::Mutex<Throttle>,
    refresh: bool,
    stats: DownloadStats,
    /// Куда писать прогресс (None → /dev/null, удобно для тестов).
    log: Option<std::sync::Mutex<Box<dyn std::io::Write + Send>>>,
}

impl Loader {
    pub fn new(store: Store, throttle_ms: u64, refresh: bool) -> io::Result<Loader> {
        let client = reqwest::blocking::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(REQUEST_TIMEOUT)
            .gzip(true)
            .build()
            .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("reqwest: {e}")))?;
        // Убеждаемся, что папка кэша есть.
        fs::create_dir_all(store.cache_dir())?;
        Ok(Loader {
            client,
            store,
            throttle: std::sync::Mutex::new(Throttle::new(Duration::from_millis(throttle_ms))),
            refresh,
            stats: DownloadStats::new(),
            log: Some(std::sync::Mutex::new(Box::new(std::io::stdout()))),
        })
    }

    /// Направляет всю диагностику в заданный поток (по умолчанию — stdout).
    pub fn with_sink<W: std::io::Write + Send + 'static>(mut self, w: W) -> Loader {
        self.log = Some(std::sync::Mutex::new(Box::new(w)));
        self
    }

    pub fn stats(&self) -> &DownloadStats {
        &self.stats
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    fn log_line(&self, line: &str) {
        if let Some(l) = &self.log {
            if let Ok(mut l) = l.lock() {
                let _ = writeln!(l, "{line}");
                let _ = l.flush();
            }
        }
    }

    /// Скачивает один URL, с кэшем и ретраями. Никогда не паникует.
    fn fetch_url(&self, url: &str, cache_key: &str) -> Result<Fetched, FetchError> {
        let cache_path = self.cache_path(cache_key);
        // 1) Кэш.
        if !self.refresh && cache_path.exists() {
            match fs::read_to_string(&cache_path) {
                Ok(html) => {
                    self.stats.cache_hits.fetch_add(1, Ordering::Relaxed);
                    let bytes = html.len() as u64;
                    self.stats.bytes.fetch_add(bytes, Ordering::Relaxed);
                    return Ok(Fetched { html, from_cache: true, bytes });
                }
                Err(e) => {
                    self.log_line(&format!(
                        "[cache] не смог прочитать {}: {e} — качаю заново",
                        cache_path.display()
                    ));
                }
            }
        }

        // 2) Сеть с ретраями.
        let mut attempt = 0u32;
        loop {
            if self.stats.stop.load(Ordering::Relaxed) {
                return Err(FetchError::Skip { reason: "остановлено пользователем".into() });
            }
            self.throttle.lock().unwrap().wait();
            self.stats.requests.fetch_add(1, Ordering::Relaxed);

            match self.client.get(url).send() {
                Ok(resp) => {
                    let status = resp.status();
                    match status.as_u16() {
                        200 => {
                            let bytes = match resp.bytes() {
                                Ok(b) => b.to_vec(),
                                Err(e) => {
                                    return Err(FetchError::Network {
                                        reason: format!("чтение ответа: {e}"),
                                    })
                                }
                            };
                            let html = match decode_body(&bytes) {
                                Ok(h) => h,
                                Err(e) => {
                                    return Err(FetchError::RetriesExhausted {
                                        reason: format!("декодирование: {e}"),
                                    })
                                }
                            };
                            if let Some(p) = cache_path.parent() {
                                let _ = fs::create_dir_all(p);
                            }
                            if let Err(e) = fs::write(&cache_path, &html) {
                                self.log_line(&format!(
                                    "[cache] предупреждение: не сохранил {}: {e}",
                                    cache_path.display()
                                ));
                            }
                            let b = bytes.len() as u64;
                            self.stats.bytes.fetch_add(b, Ordering::Relaxed);
                            self.stats.http_ok.fetch_add(1, Ordering::Relaxed);
                            return Ok(Fetched { html, from_cache: false, bytes: b });
                        }
                        // 404 и пр. — главы просто нет на сайте; пропускаем.
                        404 => {
                            self.stats.http_skipped.fetch_add(1, Ordering::Relaxed);
                            return Err(FetchError::Skip {
                                reason: format!("HTTP {status} — глава не найдена"),
                            });
                        }
                        // 429 — троттлинг сервера: ждём подольше и пробуем снова.
                        429 | 503 => {
                            self.stats.http_retry.fetch_add(1, Ordering::Relaxed);
                            attempt += 1;
                            if attempt >= MAX_ATTEMPTS {
                                self.stats.failed.fetch_add(1, Ordering::Relaxed);
                                return Err(FetchError::RetriesExhausted {
                                    reason: format!("HTTP {status} после {MAX_ATTEMPTS} попыток"),
                                });
                            }
                            let wait = Duration::from_secs(u64::from(attempt) * RETRY_DELAY.as_secs() + 3);
                            self.log_line(&format!(
                                "[throttle] HTTP {status}, пауза {} c, попытка {}/{}",
                                wait.as_secs(),
                                attempt + 1,
                                MAX_ATTEMPTS
                            ));
                            std::thread::sleep(wait);
                            continue;
                        }
                        // Прочие статусы (500, 403 и т.д.) — ретраим, потом сдаёмся.
                        other => {
                            attempt += 1;
                            if attempt >= MAX_ATTEMPTS {
                                self.stats.failed.fetch_add(1, Ordering::Relaxed);
                                return Err(FetchError::RetriesExhausted {
                                    reason: format!("HTTP {other} после {MAX_ATTEMPTS} попыток"),
                                });
                            }
                            self.stats.http_retry.fetch_add(1, Ordering::Relaxed);
                            std::thread::sleep(RETRY_DELAY);
                            continue;
                        }
                    }
                }
                Err(e) => {
                    // Сетевые ошибки (таймаут, DNS) — ретраим.
                    attempt += 1;
                    if attempt >= MAX_ATTEMPTS {
                        self.stats.failed.fetch_add(1, Ordering::Relaxed);
                        return Err(FetchError::RetriesExhausted {
                            reason: format!("{e}"),
                        });
                    }
                    self.stats.http_retry.fetch_add(1, Ordering::Relaxed);
                    self.log_line(&format!(
                        "[retry] сеть ({attempt}/{MAX_ATTEMPTS}): {e}"
                    ));
                    std::thread::sleep(RETRY_DELAY);
                    continue;
                }
            }
        }
    }

    /// Выполнить запрос к главе и вернуть результат (внутри — ретраи/кэш).
    pub fn download_chapter(
        &self,
        url: &str,
        book_id: &str,
        chapter: u16,
        lang_code: &str,
    ) -> Result<Fetched, FetchError> {
        let cache_key = cache_key(book_id, chapter, lang_code);
        self.fetch_url(url, &cache_key)
    }

    fn cache_path(&self, key: &str) -> PathBuf {
        self.store.cache_dir().join(format!("{key}.html"))
    }
}

/// Читает сырой HTML главы ТОЛЬКО из кэша — без единого сетевого запроса.
///
/// `codes` — коды перевода, под которыми глава могла быть скачана (первым идёт
/// текущий код манифеста, дальше — запасные). Возвращает HTML и код, под которым
/// он найден.
pub fn read_cached_chapter(
    store: &Store,
    book: &str,
    chapter: u16,
    codes: &[&str],
) -> Option<(String, String)> {
    for code in codes {
        let path = store.cache_dir().join(format!("{}.html", cache_key(book, chapter, code)));
        if let Ok(html) = fs::read_to_string(&path) {
            if !html.trim().is_empty() {
                return Some((html, (*code).to_string()));
            }
        }
    }
    None
}

/// Ключ кэша — sha256 от «book/chapter/lang», первые 16 hex.
pub fn cache_key(book: &str, chapter: u16, lang: &str) -> String {
    let mut h = Sha256::new();
    h.update(book.as_bytes());
    h.update(b"/");
    h.update(chapter.to_string().as_bytes());
    h.update(b"/");
    h.update(lang.as_bytes());
    let hex: String = h.finalize()[..16].iter().map(|b| format!("{:02x}", b)).collect();
    hex
}

/// Декодирует байты тела страницы как UTF-8 (строка валидного UTF-8, либо
/// fallback на windows-1251/CP1251 → UTF-8). Страница реально отдаётся UTF-8
/// (meta charset=utf-8), поэтому основной путь — прямой.
fn decode_body(bytes: &[u8]) -> Result<String, String> {
    let utf8 = std::str::from_utf8(bytes);
    if let Ok(s) = utf8 {
        if !s.contains('\u{fffd}') {
            return Ok(s.to_string());
        }
        // Есть заменяющие символы — возможно, на самом деле cp1251. Пробуем.
    }
    // Реальный cp1251 → UTF-8. Проверяем, что после перевода нет \u{fffd}.
    if let Ok(decoded) = windows1251_to_utf8(bytes) {
        if !decoded.contains('\u{fffd}') {
            return Ok(decoded);
        }
    }
    // Последняя попытка — строгая UTF-8, если вдруг был одиночный битый байт.
    if let Ok(s) = std::str::from_utf8(bytes) {
        return Ok(s.to_string());
    }
    // Совсем безнадёжно:
    Err("не удалось декодировать тело (ни UTF-8, ни Windows-1251)".to_string())
}

/// windows-1251 → UTF-8 вручную, без внешних крэйтов. Возвращает Err, если
/// встречается недопустимый байт (это будет признаком того, что это не cp1251).
fn windows1251_to_utf8(bytes: &[u8]) -> Result<String, String> {
    // Точная таблица верхней половины windows-1251 (128..=255) → Unicode.
    const CP1251: [u16; 128] = [
        0x0402, 0x0403, 0x201A, 0x0453, 0x201E, 0x2026, 0x2020, 0x2021, // 80-87
        0x20AC, 0x2030, 0x0409, 0x2039, 0x040A, 0x040C, 0x040B, 0x040F, // 88-8F
        0x0452, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, // 90-97
        0x0098, 0x2122, 0x0459, 0x203A, 0x045A, 0x045C, 0x045B, 0x045F, // 98-9F
        0x00A0, 0x040E, 0x045E, 0x0408, 0x00A4, 0x0490, 0x00A6, 0x00A7, // A0-A7
        0x0401, 0x00A9, 0x0404, 0x00AB, 0x00AC, 0x00AD, 0x00AE, 0x0407, // A8-AF
        0x00B0, 0x00B1, 0x0406, 0x0456, 0x0491, 0x00B5, 0x00B6, 0x00B7, // B0-B7
        0x0451, 0x2116, 0x0454, 0x00BB, 0x0458, 0x0405, 0x0455, 0x0457, // B8-BF
        0x0410, 0x0411, 0x0412, 0x0413, 0x0414, 0x0415, 0x0416, 0x0417, // C0-C7
        0x0418, 0x0419, 0x041A, 0x041B, 0x041C, 0x041D, 0x041E, 0x041F, // C8-CF
        0x0420, 0x0421, 0x0422, 0x0423, 0x0424, 0x0425, 0x0426, 0x0427, // D0-D7
        0x0428, 0x0429, 0x042A, 0x042B, 0x042C, 0x042D, 0x042E, 0x042F, // D8-DF
        0x0430, 0x0431, 0x0432, 0x0433, 0x0434, 0x0435, 0x0436, 0x0437, // E0-E7
        0x0438, 0x0439, 0x043A, 0x043B, 0x043C, 0x043D, 0x043E, 0x043F, // E8-EF
        0x0440, 0x0441, 0x0442, 0x0443, 0x0444, 0x0445, 0x0446, 0x0447, // F0-F7
        0x0448, 0x0449, 0x044A, 0x044B, 0x044C, 0x044D, 0x044E, 0x044F, // F8-FF
    ];
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        if b < 0x80 {
            out.push(b as char);
        } else {
            let cp = CP1251[(b - 0x80) as usize];
            // 0x0098 не имеет маппинга в cp1251 — сигнал, что это не cp1251.
            if cp == 0x0098 && b != 0x98 {
                out.push(char::from_u32(cp as u32).unwrap_or('\u{fffd}'));
            } else if let Some(c) = char::from_u32(cp as u32) {
                out.push(c);
            } else {
                return Err("недопустимый байт".into());
            }
        }
    }
    Ok(out)
}

/// Проверка, что скачанный HTML — это действительно страница главы, а не
/// captcha/каталог/редирект. Используется как дополнительный слой поверх парсера.
pub fn looks_like_chapter_page(html: &str) -> bool {
    html.contains("data-verse=") || html.contains("div class=\"verse")
}