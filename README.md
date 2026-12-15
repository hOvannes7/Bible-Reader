<h1 align="center">Bible Reader</h1>

<p align="center">
  <a href="https://github.com/hOvannes7/Bible-Reader/releases"><img src="https://img.shields.io/github/v/release/hOvannes7/Bible-Reader?style=flat-square" alt="Release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-green?style=flat-square" alt="License: MIT"></a>
  <a href="#скачать"><img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D6?style=flat-square" alt="Platform"></a>
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/Rust-stable-orange?style=flat-square" alt="Rust"></a>
</p>

<p align="center">
  Настольная читалка Библии для Windows: пять переводов, локальные тексты, тёмная
  тема и тёплая сепия, встроенный серифный шрифт, полнотекстовый поиск и формат
  данных, который любой может расширить. Сделана на Rust + <a href="https://github.com/emilk/egui">egui</a>
  (eframe): один exe, без Electron и браузера.
</p>

![Bible Reader — настольная читалка Библии](docs/hero.jpg)

## Возможности

- **Пять переводов офлайн**: русский Синодальный, армянский (Arm), греческий
  (Септуагинта + Византийский текст), английский NKJV, китайский 和合本.
- **Два режима чтения**: «по стихам» (удобно сверять) и «абзацем» — сплошной
  текст с мелкими надстрочными номерами, как в печатных Библиях.
- **Зачала** вынесены из текста в отдельное поле и показываются мелкой пометкой
  на полях; отключаются в настройках. Шапка текста (книга, глава, «Зачало»)
  всегда на языке выбранного перевода.
- **Типографика**: колонка фиксированной ширины по центру, PT Serif для текста
  Писания (встроен, OFL), системный Segoe UI для интерфейса; размер шрифта,
  межстрочный интервал и ширина колонки настраиваются.
- **Темы**: тёмная и тёплая сепия, без карточек — страница как лист. Рамка и
  полоса заголовка окна подстраиваются под тему.
- **Язык интерфейса**: русский, հայերեն, ελληνικά, English, 中文 — применяется
  сразу, без перезапуска.
- **Навигация**: тонкая шапка с адресом главы (открывает сетку книг и глав),
  сворачиваемые разделы в боковой панели, поиск книги, переход по ссылке вида
  `Ин 3:16` или `Gen 1:1`, кнопки `←`/`→`.
- **Полнотекстовый поиск** по стихам (`Ctrl+F`) с индексом, который строится
  в фоне.
- **Пять вариантов иконки приложения** — настоящие `.ico`, переключаются в
  настройках без перезапуска (шапка окна, панель задач, Alt+Tab).

## Переводы

| id | Перевод | Глав |
|----|---------|------|
| `ru` | Русский (Синодальный) | 1189 |
| `am` | Армянский (Arm) | 1189 |
| `el` | Греческий (LXX, Rahlfs / NT Byz) | 1188 |
| `en` | Английский (NKJV) | 1189 |
| `zh` | Китайский (和合本) | 1189 |

У греческого Ветхого Завета у Малахии 3 главы (LXX, Rahlfs): русская
«Малахия 4:1–6» соответствует греческой 3:19–24, так что все главы на месте.

Недостающие на azbyka.ru главы добирались из тех же переводов: 1-е и 2-е
Фессалоникийцам в китайском — 和合本 (现代标点和合本, CUVMPS, bible.com),
Иов 4 и Даниил 12 в армянском — восточноармянский текст
(armenianchurchlibrary.com).

## Скачать

Готовая сборка для Windows 10/11 x64 — в разделе
[**Releases**](https://github.com/hOvannes7/Bible-Reader/releases):
скачайте `bible-reader-0.1.0-windows-x64.zip`, распакуйте целиком и запустите
`bible-reader.exe`. Компилятор и установка не нужны; тексты переводов уже
внутри архива.

Настройки хранятся в `%APPDATA%\bible-reader\BibleReader\config\settings.json`.

## Сборка из исходников

Нужны Windows 10/11, [Rust](https://rustup.rs/) (stable) и `windres` из MinGW
в `PATH` — им вшивается иконка в exe (`app/build.rs`).

```powershell
cargo build --release
.\target\release\bible-reader.exe
```

GUI ищет данные так: `BIBLE_DATA` → `data` рядом с exe → `data` в текущей
папке.

## Данные и загрузчик

В репозитории лежат только код и `data/translations/<id>/manifest.json`;
скачанные тексты книг, сырой кэш и поисковый индекс не коммитятся. После
клонирования получите тексты загрузчиком `bible-fetch` (он вежливо качает с
azbyka.ru — не чаще одного запроса в секунду и с кэшем):

```powershell
cargo build --release -p bible-fetch
.\target\release\bible-fetch.exe init          # создать манифесты переводов
.\target\release\bible-fetch.exe fetch --translation ru
.\target\release\bible-fetch.exe validate      # проверить хранилище
.\target\release\bible-fetch.exe index         # пересобрать поисковый индекс
```

Свой перевод: создайте `data/translations/<id>/manifest.json` с кодом перевода
на сайте и запустите `bible-fetch fetch --translation <id>`. Подробно —
[`docs/ADD_TRANSLATION.md`](docs/ADD_TRANSLATION.md), формат —
[`docs/DATA_FORMAT.md`](docs/DATA_FORMAT.md).

## Горячие клавиши

| Клавиши | Действие |
|---------|----------|
| `←` / `→` | предыдущая / следующая глава |
| `Ctrl+F` | поиск по тексту |
| `Ctrl+,` | настройки |
| `Esc` | закрыть окна |

## Структура проекта

```
core/    библиотека: канон книг, формат хранилища, парсер azbyka.ru, загрузчик
fetch/   CLI `bible-fetch`: скачивание глав и проверка хранилища
app/     GUI на eframe/egui: навигация, темы, типографика, поиск, настройки
data/    манифесты переводов (тексты книг докачиваются)
docs/    DATA_FORMAT.md, ADD_TRANSLATION.md, versification.md
```

## Ограничения и замечания

- Тексты принадлежат azbyka.ru и соответствующим правообладателям; приложение
  скачивает их для личного чтения.
- Нумерация стихов и глав у греческого Ветхого Завета идёт по Септуагинте
  (Псалтирь 150 глав; у Малахии 3 главы, русская 4-я — это греческие 3:19–24),
  поэтому номера в разных переводах местами не совпадают —
  [`docs/versification.md`](docs/versification.md).
- Аудио не входит в эту версию.

## Лицензия

<div align="center">

Код — MIT (<a href="LICENSE">LICENSE</a>).<br>
Шрифт PT Serif — OFL (<a href="app/assets/OFL.txt">app/assets/OFL.txt</a>).<br>
Тексты Писания принадлежат azbyka.ru и соответствующим правообладателям и в репозиторий не входят.

</div>
