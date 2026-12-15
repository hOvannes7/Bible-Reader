//! Ядро читалки Библии: канон книг, формат хранилища, парсер azbyka.ru,
//! загрузчик с rate-limit.
//!
//! Крэйт не зависит от UI: GUI-крэйт `app` подключает его напрямую.

pub mod canon;
pub mod fetch;
pub mod parser;
pub mod pipeline;
pub mod store;

pub use canon::{book_by_id, books, canon, Book, Group, Names, Testament};
pub use fetch::{Loader, Throttle};
pub use parser::{AzbykaParser, ChapterParser, ParseError, ParsedChapter, ParsedVerse};
pub use store::{Chapter, Manifest, Store, Verse};
