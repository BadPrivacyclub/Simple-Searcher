//! Search filters typed into the query line next to the words, for example
//! `report ext:pdf in:documents size:>1mb date:week`. Every key has a Russian alias.
//! A word with an unknown key, such as a drive path `c:\temp`, stays part of the text.

use simplesearcher::Hit;

const DAY: i64 = 24 * 60 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    File,
    Folder,
    App,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filters {
    /// Words left after the filters are taken out.
    pub text: String,
    /// Lowercase extensions without the dot, typed ones and those of the groups.
    pub exts: Vec<String>,
    /// Display names of the file type groups, such as "документы".
    pub groups: Vec<&'static str>,
    pub kind: Option<Kind>,
    /// Lowercase fragments the path has to contain.
    pub within: Vec<String>,
    pub min_size: Option<u64>,
    pub max_size: Option<u64>,
    /// Unix time the file has to be modified after.
    pub since: Option<i64>,
}

/// File type groups of `type:`: accepted values, display name, extensions.
type Group = (
    &'static [&'static str],
    &'static str,
    &'static [&'static str],
);

const GROUPS: [Group; 5] = [
    (
        &["doc", "docs", "документ", "документы"],
        "документы",
        &[
            "doc", "docx", "pdf", "txt", "md", "rtf", "odt", "ods", "odp", "xls", "xlsx", "ppt",
            "pptx", "csv",
        ],
    ),
    (
        &["image", "images", "картинка", "картинки", "фото"],
        "картинки",
        &[
            "png", "jpg", "jpeg", "gif", "webp", "bmp", "svg", "heic", "tif", "tiff", "ico",
        ],
    ),
    (
        &["video", "videos", "видео"],
        "видео",
        &["mp4", "mkv", "avi", "mov", "webm", "wmv", "m4v"],
    ),
    (
        &["audio", "music", "аудио", "музыка"],
        "музыка",
        &["mp3", "flac", "wav", "ogg", "m4a", "aac", "opus"],
    ),
    (
        &["archive", "archives", "архив", "архивы"],
        "архивы",
        &["zip", "rar", "7z", "tar", "gz", "bz2", "xz"],
    ),
];

fn parse_group(value: &str) -> Option<&'static Group> {
    GROUPS.iter().find(|(names, _, _)| names.contains(&value))
}

/// A filter button of the overlay. Pressing it adds `token` to the query line or
/// takes it out again.
pub struct Chip {
    pub label: &'static str,
    pub token: &'static str,
}

pub const CHIPS: [Chip; 6] = [
    Chip {
        label: "Приложения",
        token: "тип:прил",
    },
    Chip {
        label: "Папки",
        token: "тип:папка",
    },
    Chip {
        label: "Документы",
        token: "тип:документы",
    },
    Chip {
        label: "Картинки",
        token: "тип:картинки",
    },
    Chip {
        label: "Видео",
        token: "тип:видео",
    },
    Chip {
        label: "За неделю",
        token: "дата:неделя",
    },
];

/// Splits on spaces, keeping quoted parts together with their quotes:
/// `in:"my files"` is one word.
fn raw_words(input: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for c in input.chars() {
        if c == '"' {
            quoted = !quoted;
        }
        if c.is_whitespace() && !quoted {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
        } else {
            current.push(c);
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

fn words(input: &str) -> Vec<String> {
    raw_words(input)
        .into_iter()
        .map(|w| w.replace('"', ""))
        .collect()
}

fn parse_kind(value: &str) -> Option<Kind> {
    match value {
        "file" | "files" | "файл" | "файлы" => Some(Kind::File),
        "folder" | "folders" | "dir" | "папка" | "папки" => Some(Kind::Folder),
        "app" | "apps" | "прил" | "приложение" | "приложения" => {
            Some(Kind::App)
        }
        _ => None,
    }
}

/// Key of a filter word without its alias, with the value it stands for, so that
/// `type:folder` and `тип:папка` compare equal. None for plain words.
fn canonical(word: &str) -> Option<(&'static str, String)> {
    let lower = word.to_lowercase().replace('"', "");
    let (key, value) = lower.split_once(':')?;
    match key {
        "type" | "тип" => parse_kind(value)
            .map(|k| format!("{k:?}"))
            .or_else(|| parse_group(value).map(|g| g.1.to_string()))
            .map(|v| ("type", v)),
        "date" | "дата" => parse_age(value).map(|age| ("date", age.to_string())),
        _ => None,
    }
}

/// Whether the filter of `chip` is in the query line.
pub fn chip_active(input: &str, chip: &Chip) -> bool {
    let target = canonical(chip.token);
    raw_words(input).iter().any(|w| canonical(w) == target)
}

/// Query line after pressing `chip`: an active filter is taken out, otherwise it
/// replaces the filter of the same key, so one type and one date stay at most.
/// The line ends with a space for the next word.
pub fn toggle_chip(input: &str, chip: &Chip) -> String {
    let target = canonical(chip.token);
    let active = chip_active(input, chip);
    let key = target.as_ref().map(|(key, _)| *key);
    let mut kept: Vec<String> = raw_words(input)
        .into_iter()
        .filter(|w| {
            let own = canonical(w);
            if active {
                own != target
            } else {
                own.map(|(k, _)| k) != key
            }
        })
        .collect();
    if !active {
        kept.push(chip.token.to_string());
    }
    let mut line = kept.join(" ");
    if !line.is_empty() {
        line.push(' ');
    }
    line
}

/// Size like `10mb`, `1.5гб` or `300` (bytes).
fn parse_size(value: &str) -> Option<u64> {
    let split = value
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))
        .unwrap_or(value.len());
    let (number, unit) = value.split_at(split);
    let number: f64 = number.replace(',', ".").parse().ok()?;
    let scale = match unit {
        "" | "b" | "б" => 1u64,
        "kb" | "k" | "кб" | "к" => 1 << 10,
        "mb" | "m" | "мб" | "м" => 1 << 20,
        "gb" | "g" | "гб" | "г" => 1 << 30,
        _ => return None,
    };
    Some((number * scale as f64) as u64)
}

/// `>10mb`, `<1gb`, `>=`, `<=` or a bare size meaning "at least".
fn parse_size_range(value: &str) -> Option<(Option<u64>, Option<u64>)> {
    let (op, rest) = ["<=", ">=", "<", ">"]
        .iter()
        .find_map(|op| value.strip_prefix(op).map(|rest| (*op, rest)))
        .unwrap_or((">=", value));
    let size = parse_size(rest)?;
    Some(match op {
        "<" => (None, Some(size.saturating_sub(1))),
        "<=" => (None, Some(size)),
        ">" => (Some(size + 1), None),
        _ => (Some(size), None),
    })
}

fn parse_age(value: &str) -> Option<i64> {
    Some(match value {
        "today" | "day" | "сегодня" | "день" => DAY,
        "week" | "неделя" => 7 * DAY,
        "month" | "месяц" => 30 * DAY,
        "year" | "год" => 365 * DAY,
        _ => return None,
    })
}

/// Parses the query line. `now` is the current Unix time, used by `date:`.
pub fn parse(input: &str, now: i64) -> Filters {
    let mut filters = Filters::default();
    let mut text = Vec::new();
    for word in words(input) {
        let lower = word.to_lowercase();
        if let Some(ext) = lower.strip_prefix("*.").filter(|e| !e.is_empty()) {
            filters.exts.push(ext.to_string());
            continue;
        }
        let Some((key, value)) = lower.split_once(':') else {
            text.push(word);
            continue;
        };
        let applied = match key {
            "ext" | "расш" => {
                let exts: Vec<String> = value
                    .split([',', ';'])
                    .map(|e| e.trim_start_matches('.'))
                    .filter(|e| !e.is_empty())
                    .map(str::to_string)
                    .collect();
                let found = !exts.is_empty();
                filters.exts.extend(exts);
                found
            }
            "type" | "тип" => {
                if let Some(kind) = parse_kind(value) {
                    filters.kind = Some(kind);
                    true
                } else if let Some((_, name, exts)) = parse_group(value) {
                    filters.groups.push(name);
                    filters.exts.extend(exts.iter().map(|e| e.to_string()));
                    true
                } else {
                    false
                }
            }
            "in" | "в" => {
                let found = !value.is_empty();
                if found {
                    filters.within.push(value.to_string());
                }
                found
            }
            "size" | "размер" => parse_size_range(value)
                .map(|(min, max)| {
                    filters.min_size = min.or(filters.min_size);
                    filters.max_size = max.or(filters.max_size);
                })
                .is_some(),
            "date" | "дата" => parse_age(value)
                .map(|age| filters.since = Some(now - age))
                .is_some(),
            _ => false,
        };
        if !applied {
            text.push(word);
        }
    }
    filters.text = text.join(" ");
    filters
}

impl Filters {
    /// True when any filter beyond plain words is set.
    pub fn is_active(&self) -> bool {
        !self.exts.is_empty()
            || self.kind.is_some()
            || !self.within.is_empty()
            || self.min_size.is_some()
            || self.max_size.is_some()
            || self.since.is_some()
    }

    /// Apps match by name only, so any file property filter rules them out.
    pub fn wants_apps(&self) -> bool {
        match self.kind {
            Some(kind) => kind == Kind::App,
            None => {
                self.exts.is_empty()
                    && self.within.is_empty()
                    && self.min_size.is_none()
                    && self.max_size.is_none()
                    && self.since.is_none()
            }
        }
    }

    pub fn wants_files(&self) -> bool {
        self.kind != Some(Kind::App)
    }

    /// Without words the filters alone pick the files, and the newest come first.
    pub fn newest_first(&self) -> bool {
        self.text.is_empty()
    }

    /// Texts to run against the index. Without words, every extension is searched
    /// as `.ext`, the name has to contain it anyway. Other filters without words run
    /// an empty query, which matches every file in the newest-first order.
    pub fn queries(&self) -> Vec<String> {
        if !self.text.is_empty() {
            vec![self.text.clone()]
        } else if !self.exts.is_empty() {
            self.exts.iter().map(|ext| format!(".{ext}")).collect()
        } else if self.is_active() {
            vec![String::new()]
        } else {
            Vec::new()
        }
    }

    pub fn keeps(&self, hit: &Hit) -> bool {
        match self.kind {
            Some(Kind::File) if hit.is_dir => return false,
            Some(Kind::Folder) if !hit.is_dir => return false,
            _ => {}
        }
        let path = hit.path.to_lowercase();
        if !self.exts.is_empty() {
            if hit.is_dir {
                return false;
            }
            let name = path.rsplit('\\').next().unwrap_or(&path);
            let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext);
            if !self.exts.iter().any(|e| e == ext) {
                return false;
            }
        }
        if !self.within.iter().all(|w| path.contains(w.as_str())) {
            return false;
        }
        let size_filtered = self.min_size.is_some() || self.max_size.is_some();
        // A folder changes its date with every file inside, so the newest-first list
        // shows folders only when asked for them.
        let newest_dir = self.newest_first() && self.kind != Some(Kind::Folder);
        if (size_filtered || newest_dir) && hit.is_dir {
            return false;
        }
        if self.min_size.is_some_and(|min| hit.size < min)
            || self.max_size.is_some_and(|max| hit.size > max)
        {
            return false;
        }
        self.since.is_none_or(|since| hit.mtime >= since)
    }

    /// Short Russian description of the active filters for the status line.
    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        match self.kind {
            Some(Kind::File) => parts.push("только файлы".to_string()),
            Some(Kind::Folder) => parts.push("только папки".to_string()),
            Some(Kind::App) => parts.push("только приложения".to_string()),
            None => {}
        }
        parts.extend(self.groups.iter().map(|g| g.to_string()));
        let typed: Vec<&str> = self
            .exts
            .iter()
            .map(String::as_str)
            .filter(|ext| {
                !self.groups.iter().any(|name| {
                    GROUPS
                        .iter()
                        .any(|(_, g, exts)| g == name && exts.contains(ext))
                })
            })
            .collect();
        if !typed.is_empty() {
            parts.push(format!("тип .{}", typed.join(", .")));
        }
        for within in &self.within {
            parts.push(format!("в пути \"{within}\""));
        }
        if let Some(min) = self.min_size {
            parts.push(format!("от {}", human_size(min)));
        }
        if let Some(max) = self.max_size {
            parts.push(format!("до {}", human_size(max)));
        }
        if self.since.is_some() {
            parts.push("изменены недавно".to_string());
        }
        format!("фильтр: {}", parts.join(", "))
    }
}

fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["Б", "КБ", "МБ", "ГБ"];
    let mut value = bytes as f64;
    let mut unit = 0;
    // Compares the value as it is printed, so 1023.99 KB becomes 1 MB, not 1024 KB.
    while (value * 10.0).round() / 10.0 >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    let rounded = (value * 10.0).round() / 10.0;
    if rounded.fract() == 0.0 {
        format!("{rounded:.0} {}", UNITS[unit])
    } else {
        format!("{rounded:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    fn hit(path: &str, is_dir: bool, size: u64, mtime: i64) -> Hit {
        Hit {
            path: path.to_string(),
            is_dir,
            size,
            mtime,
            score: 0.0,
        }
    }

    #[test]
    fn plain_words_stay_text() {
        let f = parse("annual report", NOW);
        assert_eq!(f.text, "annual report");
        assert!(!f.is_active());
        assert!(f.wants_apps() && f.wants_files());
    }

    #[test]
    fn extension_forms() {
        let f = parse("notes ext:TXT,.md *.log", NOW);
        assert_eq!(f.text, "notes");
        assert_eq!(f.exts, ["txt", "md", "log"]);
        assert!(!f.wants_apps());
    }

    #[test]
    fn unknown_keys_and_drive_paths_are_text() {
        let f = parse(r"c:\temp foo:bar", NOW);
        assert_eq!(f.text, r"c:\temp foo:bar");
        assert!(!f.is_active());
    }

    #[test]
    fn russian_aliases() {
        let f = parse(
            "отчет расш:pdf тип:файл в:документы размер:>1мб дата:неделя",
            NOW,
        );
        assert_eq!(f.text, "отчет");
        assert_eq!(f.exts, ["pdf"]);
        assert_eq!(f.kind, Some(Kind::File));
        assert_eq!(f.within, ["документы"]);
        assert_eq!(f.min_size, Some((1 << 20) + 1));
        assert_eq!(f.since, Some(NOW - 7 * DAY));
    }

    #[test]
    fn quoted_path() {
        let f = parse(r#"plan in:"my projects""#, NOW);
        assert_eq!(f.text, "plan");
        assert_eq!(f.within, ["my projects"]);
    }

    #[test]
    fn size_ranges() {
        assert_eq!(parse_size_range("<1kb"), Some((None, Some(1023))));
        assert_eq!(parse_size_range("<=1kb"), Some((None, Some(1024))));
        assert_eq!(parse_size_range("1.5mb"), Some((Some(1_572_864), None)));
        assert_eq!(parse_size_range("10 parsecs"), None);
        let f = parse("size:>1kb size:<1mb", NOW);
        assert_eq!((f.min_size, f.max_size), (Some(1025), Some((1 << 20) - 1)));
    }

    #[test]
    fn invalid_value_keeps_the_word() {
        let f = parse("type:spaceship size:big", NOW);
        assert_eq!(f.text, "type:spaceship size:big");
        assert!(!f.is_active());
    }

    #[test]
    fn keeps_checks_every_filter() {
        let f = parse("ext:txt in:docs size:>1kb date:week", NOW);
        assert!(f.keeps(&hit(r"C:\Docs\a.TXT", false, 4096, NOW - DAY)));
        assert!(!f.keeps(&hit(r"C:\Docs\a.md", false, 4096, NOW - DAY)));
        assert!(!f.keeps(&hit(r"C:\Other\a.txt", false, 4096, NOW - DAY)));
        assert!(!f.keeps(&hit(r"C:\Docs\a.txt", false, 10, NOW - DAY)));
        assert!(!f.keeps(&hit(r"C:\Docs\a.txt", false, 4096, NOW - 30 * DAY)));
        assert!(!f.keeps(&hit(r"C:\Docs\a.txt", true, 4096, NOW - DAY)));
    }

    #[test]
    fn kind_filters() {
        let folders = parse("type:folder", NOW);
        assert!(folders.keeps(&hit(r"C:\Docs", true, 0, 0)));
        assert!(!parse("in:docs", NOW).keeps(&hit(r"C:\Docs", true, 0, 0)));
        assert!(parse("docs", NOW).keeps(&hit(r"C:\Docs", true, 0, 0)));
        assert!(!folders.keeps(&hit(r"C:\Docs\a.txt", false, 0, 0)));
        assert!(!folders.wants_apps());
        let apps = parse("type:app note", NOW);
        assert!(apps.wants_apps() && !apps.wants_files());
    }

    #[test]
    fn queries_without_words() {
        assert_eq!(parse("ext:txt,md", NOW).queries(), [".txt", ".md"]);
        assert_eq!(parse("todo ext:txt", NOW).queries(), ["todo"]);
        assert_eq!(parse("in:docs", NOW).queries(), [""]);
        assert!(parse("in:docs", NOW).newest_first());
        assert!(parse("  ", NOW).queries().is_empty());
    }

    #[test]
    fn type_groups() {
        let f = parse("plan тип:документы ext:log", NOW);
        assert_eq!(f.groups, ["документы"]);
        assert!(f.exts.iter().any(|e| e == "docx") && f.exts.iter().any(|e| e == "log"));
        assert_eq!(f.describe(), "фильтр: документы, тип .log");
        assert!(!f.wants_apps());
        assert!(f.keeps(&hit(r"C:\a\plan.pdf", false, 1, 0)));
        assert!(!f.keeps(&hit(r"C:\a\plan.exe", false, 1, 0)));
        assert_eq!(parse("type:images", NOW).groups, ["картинки"]);
    }

    #[test]
    fn chips_toggle_their_filter() {
        let docs = &CHIPS[2];
        let folders = &CHIPS[1];
        let week = &CHIPS[5];
        let line = toggle_chip("plan", docs);
        assert_eq!(line, "plan тип:документы ");
        assert!(chip_active(&line, docs));
        assert!(!chip_active(&line, folders));
        let line = toggle_chip(&line, folders);
        assert_eq!(line, "plan тип:папка ", "one type at a time");
        let line = toggle_chip(&line, week);
        assert_eq!(line, "plan тип:папка дата:неделя ");
        assert_eq!(toggle_chip(&line, folders), "plan дата:неделя ");
        assert_eq!(toggle_chip("дата:неделя", week), "");
    }

    #[test]
    fn chips_understand_typed_aliases() {
        assert!(chip_active("type:folder", &CHIPS[1]));
        assert!(chip_active("date:week", &CHIPS[5]));
        assert!(!chip_active("date:month", &CHIPS[5]));
        assert_eq!(
            toggle_chip(r#"in:"my files" date:month"#, &CHIPS[5]),
            r#"in:"my files" дата:неделя "#
        );
    }

    #[test]
    fn description() {
        let f = parse("ext:pdf size:<2mb", NOW);
        assert_eq!(f.describe(), "фильтр: тип .pdf, до 2 МБ");
        assert_eq!(human_size((1 << 20) - 1), "1 МБ");
        assert_eq!(human_size(1536), "1.5 КБ");
        assert_eq!(human_size(100), "100 Б");
    }
}
