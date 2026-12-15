//! Канон книг: коды URL azbyka.ru, порядок, завет, группа, названия на 5 языках,
//! число глав.
//!
//! Ключевой принцип: `id` книги — это ровно тот латинский код, который сайт держит
//! в `data-verse="<id>.<chapter>:<verse>"` и принимает в URL `?<id>.<chapter>&<lang>`.
//! Он же используется как имя папки в хранилище (`books/<id>/<chapter>.json`).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Testament {
    Ot,
    Nt,
}

impl Testament {
    pub fn as_str(&self) -> &'static str {
        match self {
            Testament::Ot => "OT",
            Testament::Nt => "NT",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Pentateuch,
    Historical,
    Wisdom,
    Prophets,
    Gospels,
    Acts,
    Epistles,
    Revelation,
}

impl Group {
    pub fn as_str(&self) -> &'static str {
        match self {
            Group::Pentateuch => "pentateuch",
            Group::Historical => "historical",
            Group::Wisdom => "wisdom",
            Group::Prophets => "prophets",
            Group::Gospels => "gospels",
            Group::Acts => "acts",
            Group::Epistles => "epistles",
            Group::Revelation => "revelation",
        }
    }

    /// Порядок ветхозаветных групп в навигации.
    pub fn sort_key(self) -> u8 {
        match self {
            Group::Pentateuch => 0,
            Group::Historical => 1,
            Group::Wisdom => 2,
            Group::Prophets => 3,
            Group::Gospels => 4,
            Group::Acts => 5,
            Group::Epistles => 6,
            Group::Revelation => 7,
        }
    }

    pub fn title_ru(self) -> &'static str {
        match self {
            Group::Pentateuch => "Пятикнижие",
            Group::Historical => "Исторические",
            Group::Wisdom => "Учительные",
            Group::Prophets => "Пророческие",
            Group::Gospels => "Евангелия",
            Group::Acts => "Деяния",
            Group::Epistles => "Послания",
            Group::Revelation => "Откровение",
        }
    }
}

/// Названия книги для навигации в UI. Все поля необязательны: если перевода
/// названия на нужном языке нет, интерфейс падает обратно на `ru`, затем на `id`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Names {
    pub ru: String,
    pub en: String,
    pub el: String,
    pub am: String,
    pub zh: String,
    /// Альтернативные имена на русском — то, как книга может называться на сайте.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alt_ru: Vec<String>,
}

impl Names {
    pub fn get(&self, lang: &str) -> &str {
        match lang {
            "ru" => &self.ru,
            "en" => &self.en,
            "el" => &self.el,
            "am" => &self.am,
            "zh" => &self.zh,
            _ => "",
        }
    }

    /// Имя для показа: язык → ru → id.
    pub fn display(&self, lang: &str, fallback_id: &str) -> String {
        let first = self.get(lang);
        if !first.is_empty() {
            return first.to_string();
        }
        if !self.ru.is_empty() {
            return self.ru.clone();
        }
        fallback_id.to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Book {
    /// Латинский код как в URL и в `data-verse`.
    pub id: String,
    /// Порядок 1..=66 для канонических книг; > 66 для второканонических.
    pub order: u16,
    pub testament: Testament,
    pub group: Group,
    /// Входит в протестантский/православный канон 66 книг.
    pub canonical: bool,
    pub names: Names,
    /// Количество глав, как их отдаёт сайт (проверено на выборке; см. docs/versification.md).
    pub chapters: u16,
}

impl Book {
    pub fn name(&self, lang: &str) -> String {
        self.names.display(lang, &self.id)
    }
}

struct Def {
    id: &'static str,
    ru: &'static str,
    en: &'static str,
    el: &'static str,
    am: &'static str,
    zh: &'static str,
    chapters: u16,
    group: Group,
    canonical: bool,
    alt: &'static [&'static str],
}

const fn d(
    id: &'static str,
    ru: &'static str,
    en: &'static str,
    el: &'static str,
    am: &'static str,
    zh: &'static str,
    chapters: u16,
    group: Group,
    canonical: bool,
    alt: &'static [&'static str],
) -> Def {
    Def { id, ru, en, el, am, zh, chapters, group, canonical, alt }
}

/// 66 канонических книг в порядке, плюс второканонические ВЗ (они есть на сайте
/// наряду с каноническими; порядок `order` у них больше 66).
#[rustfmt::skip]
static BOOKS: &[Def] = &[
    // ─── Ветхий Завет: Пятикнижие ───
    d("Gen",   "Бытие",            "Genesis",           "Γένεσις",           "Ծննդոց",      "创世记", 50, Group::Pentateuch, true, &["Бытие"]),
    d("Ex",    "Исход",            "Exodus",            "Ἔξοδος",            "Ելից",        "出埃及记", 40, Group::Pentateuch, true, &["Исход"]),
    d("Lev",   "Левит",            "Leviticus",         "Λευιτικόν",         "Ղեւտական",    "利未记", 27, Group::Pentateuch, true, &["Левит"]),
    d("Num",   "Числа",            "Numbers",           "Ἀριθμοί",           "Թուոց",       "民数记", 36, Group::Pentateuch, true, &["Числа"]),
    d("Deut",  "Второзаконие",     "Deuteronomy",       "Δευτερονόμιον",     "Երկրորդ օրէնք", "申命记", 34, Group::Pentateuch, true, &["Второзаконие"]),
    // ─── Исторические ───
    d("Nav",   "Иисуса Навина",    "Joshua",            "Ἰησοῦς Ναυῆ",       "Յեսու",       "约书亚记", 24, Group::Historical, true, &["Иисус Навин"]),
    d("Judg",  "Судей Израилевых", "Judges",            "Κριταί",            "Դատաւորք",    "士师记", 21, Group::Historical, true, &["Судьи"]),
    d("Rth",   "Руфь",             "Ruth",              "Ῥούθ",              "Հռութ",       "路得记", 4,  Group::Historical, true, &[]),
    d("1Sam",  "1 Царств",         "1 Samuel",          "Α΄ Βασιλειῶν",      "Ա Թագաւորութիւնք", "撒母耳记上", 31, Group::Historical, true, &["1 Царств"]),
    d("2Sam",  "2 Царств",         "2 Samuel",          "Β΄ Βασιλειῶν",      "Բ Թագաւորութիւնք", "撒母耳记下", 24, Group::Historical, true, &["2 Царств"]),
    d("1King", "3 Царств",         "1 Kings",           "Γ΄ Βασιλειῶν",      "Գ Թագաւորութիւնք", "列王纪上", 22, Group::Historical, true, &["3 Царств"]),
    d("2King", "4 Царств",         "2 Kings",           "Δ΄ Βασιλειῶν",      "Դ Թագաւորութիւնք", "列王纪下", 25, Group::Historical, true, &["4 Царств"]),
    d("1Chron","1 Паралипоменон",  "1 Chronicles",      "Α΄ Παραλειπομένων", "Ա Մնացորդաց", "历代志上", 29, Group::Historical, true, &[]),
    d("2Chron","2 Паралипоменон",  "2 Chronicles",      "Β΄ Παραλειπομένων", "Բ Մնացորդաց", "历代志下", 36, Group::Historical, true, &[]),
    d("Ezr",   "Ездры",            "Ezra",              "Ἔσδρας Α΄",         "Եզրաս",       "以斯拉记", 10, Group::Historical, true, &["Ездра", "1 Ездры"]),
    d("Nehem", "Неемии",           "Nehemiah",          "Ἔσδρας Β΄",         "Նէեմիա",      "尼希米记", 13, Group::Historical, true, &["Неемия"]),
    d("Est",   "Есфирь",           "Esther",            "Ἐσθήρ",             "Եսթեր",       "以斯帖记", 10, Group::Historical, true, &["Есфири"]),
    d("2Ezr",  "2 Ездры",          "2 Esdras",          "Ἔσδρας Γ΄",         "Եզրաս Գ",     "以斯拉续篇上卷", 9,  Group::Historical, false, &[]),
    d("Tov",   "Товит",            "Tobit",             "Τωβίτ",             "Տոբիթ",       "多俾亚传", 14, Group::Historical, false, &["Товита"]),
    d("Judf",  "Иудифь",           "Judith",            "Ἰουδίθ",            "Յուդիթ",      "友弟德传", 16, Group::Historical, false, &[]),
    d("1Mac",  "1 Маккавейская",   "1 Maccabees",       "Α΄ Μακκαβαίων",     "Ա Մակկաբայից", "玛加伯上", 16, Group::Historical, false, &[]),
    d("2Mac",  "2 Маккавейская",   "2 Maccabees",       "Β΄ Μακκαβαίων",     "Բ Մակկաբայից", "玛加伯下", 15, Group::Historical, false, &[]),
    d("3Mac",  "3 Маккавейская",   "3 Maccabees",       "Γ΄ Μακκαβαίων",     "Գ Մակկաբայից", "玛加伯三书", 7,  Group::Historical, false, &[]),
    d("3Ezr",  "3 Ездры",          "3 Esdras",          "Ἔσδρας Δ΄",         "Եզրաս Դ",     "以斯拉续篇下卷", 16, Group::Historical, false, &[]),
    // ─── Учительные ───
    d("Job",   "Иова",             "Job",               "Ἰώβ",               "Յոբ",         "约伯记", 42, Group::Wisdom, true, &["Иов"]),
    d("Ps",    "Псалтирь",         "Psalms",            "Ψαλμοί",            "Սաղմոսարան",  "诗篇", 150, Group::Wisdom, true, &["Псaлтирь", "Псалмы", "Псалом"]),
    d("Prov",  "Притчи Соломона",  "Proverbs",          "Παροιμίαι",         "Առակաց",      "箴言", 31, Group::Wisdom, true, &["Притчи"]),
    d("Eccl",  "Екклезиаст",       "Ecclesiastes",      "Ἐκκλησιαστής",      "Ժողովող",     "传道书", 12, Group::Wisdom, true, &["Екклесиаст"]),
    d("Song",  "Песнь Песней",     "Song of Solomon",   "Ἆσμα Ἀσμάτων",      "Երգ երգոց",   "雅歌", 8,  Group::Wisdom, true, &["Песнь Песней Соломона"]),
    d("Solom", "Премудрость Соломона", "Wisdom of Solomon", "Σοφία Σολομῶντος", "Իմաստութիւն Սողոմոնի", "智慧篇", 19, Group::Wisdom, false, &["Премудрости Соломона"]),
    d("Sir",   "Сирах",            "Sirach",            "Σοφία Σειράχ",      "Իմաստութիւն Յիսուսի որդի Սիրաքի", "德训篇", 51, Group::Wisdom, false, &["Премудрость Иисуса, сына Сирахова", "Сираха"]),
    // ─── Пророческие ───
    d("Is",    "Исаии",            "Isaiah",            "Ἠσαΐας",            "Եսայի",       "以赛亚书", 66, Group::Prophets, true, &["Исаия"]),
    d("Jer",   "Иеремии",          "Jeremiah",          "Ἱερεμίας",          "Երեմիա",      "耶利米书", 52, Group::Prophets, true, &["Иеремия"]),
    d("Lam",   "Плач Иеремии",     "Lamentations",      "Θρῆνοι",            "Ողբ",         "耶利米哀歌", 5, Group::Prophets, true, &["Плач"]),
    d("Bar",   "Варуха",           "Baruch",            "Βαρούχ",            "Բարուք",      "巴路克", 5,  Group::Prophets, false, &["Варух"]),
    d("pJer",  "Послание Иеремии", "Letter of Jeremiah","Ἐπιστολὴ Ἱερεμίου", "Թուղթ Երեմիայի", "耶肋米亚书信", 1, Group::Prophets, false, &[]),
    d("Ezek",  "Иезекииля",        "Ezekiel",           "Ἰεζεκιήλ",          "Եզեկիէլ",     "以西结书", 48, Group::Prophets, true, &["Иезекииль"]),
    d("Dan",   "Даниила",          "Daniel",            "Δανιήλ",            "Դանիէլ",      "但以理书", 12, Group::Prophets, true, &["Даниил"]),
    d("Hos",   "Осии",             "Hosea",             "Ὡσηέ",              "Ովսէէ",       "何西阿书", 14, Group::Prophets, true, &["Осия"]),
    d("Joel",  "Иоиля",            "Joel",              "Ἰωήλ",              "Յովէլ",       "约珥书", 3,  Group::Prophets, true, &["Иоиль"]),
    d("Am",    "Амоса",            "Amos",              "Ἀμώς",              "Ամովս",       "阿摩司书", 9, Group::Prophets, true, &["Амос"]),
    d("Avd",   "Авдия",            "Obadiah",           "Ἀβδιού",            "Աբդիու",      "俄巴底亚书", 1, Group::Prophets, true, &["Авдий"]),
    d("Jona",  "Ионы",             "Jonah",             "Ἰωνᾶς",             "Յովնան",      "约拿书", 4,  Group::Prophets, true, &["Иона"]),
    d("Mic",   "Михея",            "Micah",             "Μιχαίας",           "Միքիա",       "弥迦书", 7,  Group::Prophets, true, &["Михей"]),
    d("Naum",  "Наума",            "Nahum",             "Ναούμ",             "Նաւում",      "那鸿书", 3,  Group::Prophets, true, &["Наум"]),
    d("Habak", "Аввакума",         "Habakkuk",          "Ἀββακούμ",          "Ամբակում",    "哈巴谷书", 3,  Group::Prophets, true, &["Аввакум"]),
    d("Sofon", "Софонии",          "Zephaniah",         "Σοφονίας",          "Սոփոնիա",     "西番雅书", 3,  Group::Prophets, true, &["Софония"]),
    d("Hag",   "Аггея",            "Haggai",            "Ἀγγαῖος",           "Անգէ",        "哈该书", 2,  Group::Prophets, true, &["Аггей"]),
    d("Zah",   "Захарии",          "Zechariah",         "Ζαχαρίας",          "Զաքարիա",     "撒迦利亚书", 14, Group::Prophets, true, &["Захария"]),
    d("Mal",   "Малахии",          "Malachi",           "Μαλαχίας",          "Մաղաքիա",     "玛拉基书", 4,  Group::Prophets, true, &["Малахия"]),
    // ─── Евангелия ───
    d("Mt",    "От Матфея",        "Matthew",           "Κατὰ Ματθαῖον",     "Մատթէոս",     "马太福音", 28, Group::Gospels, true, &["Евангелие от Матфея", "Матфея"]),
    d("Mk",    "От Марка",         "Mark",              "Κατὰ Μᾶρκον",       "Մարկոս",      "马可福音", 16, Group::Gospels, true, &["Евангелие от Марка", "Марка"]),
    d("Lk",    "От Луки",          "Luke",              "Κατὰ Λουκᾶν",       "Ղուկաս",      "路加福音", 24, Group::Gospels, true, &["Евангелие от Луки", "Луки"]),
    d("Jn",    "От Иоанна",        "John",              "Κατὰ Ἰωάννην",      "Յովհաննէս",   "约翰福音", 21, Group::Gospels, true, &["Евангелие от Иоанна", "Иоанна"]),
    d("Act",   "Деяния",           "Acts",              "Πράξεις",           "Գործք",       "使徒行传", 28, Group::Acts, true, &["Деяния святых Апостолов", "Деяния апостолов"]),
    // ─── Послания ───
    d("Rom",   "К Римлянам",       "Romans",            "Πρὸς Ῥωμαίους",     "Հռոմայեցիս",  "罗马书", 16, Group::Epistles, true, &["Римлянам"]),
    d("1Cor",  "1 Коринфянам",     "1 Corinthians",     "Α΄ Κορινθίους",     "Ա Կորնթացիս", "哥林多前书", 16, Group::Epistles, true, &[]),
    d("2Cor",  "2 Коринфянам",     "2 Corinthians",     "Β΄ Κορινθίους",     "Բ Կորնթացիս", "哥林多后书", 13, Group::Epistles, true, &[]),
    d("Gal",   "К Галатам",        "Galatians",         "Πρὸς Γαλάτας",      "Գաղատացիս",   "加拉太书", 6,  Group::Epistles, true, &["Галатам"]),
    d("Eph",   "К Ефесянам",       "Ephesians",         "Πρὸς Ἐφεσίους",     "Եփեսացիս",    "以弗所书", 6,  Group::Epistles, true, &["Ефесянам"]),
    d("Phil",  "К Филиппийцам",    "Philippians",       "Πρὸς Φιλιππησίους", "Փիլիպպեցիս",  "腓立比书", 4,  Group::Epistles, true, &["Филиппийцам"]),
    d("Col",   "К Колоссянам",     "Colossians",        "Πρὸς Κολοσσαεῖς",   "Կողոսացիս",   "歌罗西书", 4,  Group::Epistles, true, &["Колоссянам"]),
    d("1Thes", "1 Фессалоникийцам","1 Thessalonians",   "Α΄ Θεσσαλονικεῖς",  "Ա Թեսաղոնիկեցիս", "帖撒罗尼迦前书", 5, Group::Epistles, true, &[]),
    d("2Thes", "2 Фессалоникийцам","2 Thessalonians",   "Β΄ Θεσσαλονικεῖς",  "Բ Թեսաղոնիկեցիս", "帖撒罗尼迦后书", 3, Group::Epistles, true, &[]),
    d("1Tim",  "1 Тимофею",        "1 Timothy",         "Α΄ Τιμοθέον",       "Ա Տիմոթէոս",  "提摩太前书", 6, Group::Epistles, true, &[]),
    d("2Tim",  "2 Тимофею",        "2 Timothy",         "Β΄ Τιμοθέον",       "Բ Տիմոթէոս",  "提摩太后书", 4, Group::Epistles, true, &[]),
    d("Tit",   "К Титу",           "Titus",             "Πρὸς Τίτον",        "Տիտոս",       "提多书", 3,  Group::Epistles, true, &["Титу"]),
    d("Phlm",  "К Филимону",       "Philemon",          "Πρὸς Φιλήμονα",     "Փիլիմոն",     "腓利门书", 1, Group::Epistles, true, &["Филимону"]),
    d("Hebr",  "К Евреям",         "Hebrews",           "Πρὸς Ἑβραίους",     "Եբրայեցիս",   "希伯来书", 13, Group::Epistles, true, &["Евреям"]),
    d("Jac",   "Иакова",           "James",             "Ἰακώβου",           "Յակոբոս",     "雅各书", 5,  Group::Epistles, true, &["Иаков", "Иакова Соборное послание"]),
    d("1Pet",  "1 Петра",          "1 Peter",           "Α΄ Πέτρου",         "Ա Պետրոս",    "彼得前书", 5,  Group::Epistles, true, &[]),
    d("2Pet",  "2 Петра",          "2 Peter",           "Β΄ Πέτρου",         "Բ Պետրոս",    "彼得后书", 3,  Group::Epistles, true, &[]),
    d("1Jn",   "1 Иоанна",         "1 John",            "Α΄ Ἰωάννου",        "Ա Յովհաննէս", "约翰一书", 5,  Group::Epistles, true, &[]),
    d("2Jn",   "2 Иоанна",         "2 John",            "Β΄ Ἰωάννου",        "Բ Յովհաննէս", "约翰二书", 1,  Group::Epistles, true, &[]),
    d("3Jn",   "3 Иоанна",         "3 John",            "Γ΄ Ἰωάννου",        "Գ Յովհաննէս", "约翰三书", 1,  Group::Epistles, true, &[]),
    d("Juda",  "Иуды",             "Jude",              "Ἰούδα",             "Յուդա",       "犹大书", 1,  Group::Epistles, true, &["Иуда"]),
    // ─── Откровение ───
    d("Apok",  "Откровение",       "Revelation",        "Ἀποκάλυψις",        "Յայտնութիւն", "启示录", 22, Group::Revelation, true, &["Откровение Иоанна Богослова", "Апокалипсис"]),
];

/// Канонический список (66 книг в порядке 1..66).
pub fn canon() -> Vec<Book> {
    books().into_iter().filter(|b| b.canonical).collect()
}

/// Все книги, включая второканонические.
pub fn books() -> Vec<Book> {
    let mut out: Vec<Book> = Vec::with_capacity(BOOKS.len());
    let mut canon_order: u16 = 0;
    let mut deut_order: u16 = 66;
    for def in BOOKS {
        let order = if def.canonical {
            canon_order += 1;
            canon_order
        } else {
            deut_order += 1;
            deut_order
        };
        let testament = match def.group {
            Group::Gospels | Group::Acts | Group::Epistles | Group::Revelation => Testament::Nt,
            _ => Testament::Ot,
        };
        out.push(Book {
            id: def.id.to_string(),
            order,
            testament,
            group: def.group,
            canonical: def.canonical,
            names: Names {
                ru: def.ru.to_string(),
                en: def.en.to_string(),
                el: def.el.to_string(),
                am: def.am.to_string(),
                zh: def.zh.to_string(),
                alt_ru: def.alt.iter().map(|s| s.to_string()).collect(),
            },
            chapters: def.chapters,
        });
    }
    out
}

/// Поиск книги по коду (без учёта регистра).
pub fn book_by_id(id: &str) -> Option<Book> {
    books().into_iter().find(|b| b.id.eq_ignore_ascii_case(id))
}

/// Сколько в каноне всего глав (для прогресса).
pub fn canon_chapter_total() -> u32 {
    canon().iter().map(|b| b.chapters as u32).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canon_is_66_books_in_order() {
        let c = canon();
        assert_eq!(c.len(), 66, "в каноне должно быть 66 книг");
        for (i, b) in c.iter().enumerate() {
            assert_eq!(b.order as usize, i + 1, "порядок книги {} сломан", b.id);
        }
        assert_eq!(c.first().unwrap().id, "Gen");
        assert_eq!(c.last().unwrap().id, "Apok");
    }

    #[test]
    fn chapters_match_known_values() {
        assert_eq!(book_by_id("Gen").unwrap().chapters, 50);
        assert_eq!(book_by_id("Ps").unwrap().chapters, 150);
        // Проверено вручную: ?Rev.1&r → 404, ?Apok.1&r → 200. Код сайта — Apok.
        assert!(book_by_id("Rev").is_none(), "у сайта нет кода Rev");
        assert_eq!(book_by_id("Apok").unwrap().chapters, 22);
        assert_eq!(book_by_id("Obad").unwrap_or(book_by_id("Avd").unwrap()).chapters, 1);
    }

    #[test]
    fn testaments_are_right() {
        assert_eq!(book_by_id("Mt").unwrap().testament, Testament::Nt);
        assert_eq!(book_by_id("Mal").unwrap().testament, Testament::Ot);
        assert_eq!(book_by_id("Mal").unwrap().order, 39);
        assert_eq!(book_by_id("Mt").unwrap().order, 40);
    }

    #[test]
    fn ids_are_unique() {
        let b = books();
        let mut ids: Vec<&str> = b.iter().map(|x| x.id.as_str()).collect();
        ids.sort();
        let n = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), n, "дубли id книг");
    }
}
