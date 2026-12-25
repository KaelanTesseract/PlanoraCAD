//! Eigene Gewinde aus `threads.json` im Einstellungsordner. Die Datei schreibt der Anwender von
//! Hand, sie gilt deshalb als nicht vertrauenswürdig. Geschrieben wird nur die Vorlage.

use crate::config::Config;
use crate::error::{ProjectError, Result};
use planora_feature::thread_library::{
    CustomClass, CustomFault, CustomThread, MAX_CUSTOM_THREADS, MAX_THREAD_NAME_CHARS,
    ThreadLibrary,
};
use planora_i18n::tr;
use serde_json::{Map, Value};
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

/// Größer wird die Datei nicht gelesen.
const MAX_BYTES: u64 = 1 << 20;
const VERSION: u64 = 1;
const MAX_PROBLEMS: usize = 20;
/// So viele Zeichen eines Werts aus der Datei stehen höchstens in einer Meldung.
const MAX_SHOWN: usize = 40;

const TEMPLATE: &str = r#"{
  "version": 1,
  "threads": [
    { "size": "20", "designation": "Beispiel 20x2", "nominal": 20.0, "pitch": 2.0,
      "external": [{ "class": "a", "major": 19.9, "pitch_diameter": 18.6, "minor": 17.4 }],
      "internal": [{ "class": "A", "major": 20.1, "pitch_diameter": 18.8, "minor": 17.8 }] }
  ]
}
"#;

/// Die Bibliothek samt eigenen Einträgen und die Meldungen dazu für das Fenster.
pub struct LoadedThreads {
    pub library: ThreadLibrary,
    pub problems: Vec<String>,
}

/// Warum ein Eintrag wegfällt; der Text entsteht erst, wenn er gezeigt wird.
enum Reason {
    NotObject,
    Missing(String),
    Type(String, Kind),
    Fault(CustomFault),
}

/// Was an einer Stelle stehen muss.
#[derive(Clone, Copy)]
enum Kind {
    Text,
    Number,
    List,
    Object,
}

impl Kind {
    fn text(self) -> String {
        match self {
            Kind::Text => tr!("threads-kind-text"),
            Kind::Number => tr!("threads-kind-number"),
            Kind::List => tr!("threads-kind-list"),
            Kind::Object => tr!("threads-kind-object"),
        }
    }
}

impl Reason {
    fn text(&self) -> String {
        match self {
            Reason::NotObject => tr!("threads-entry-not-object"),
            Reason::Missing(field) => tr!("threads-field-missing", field = field),
            Reason::Type(field, kind) => {
                tr!("threads-field-type", field = field, kind = kind.text())
            }
            Reason::Fault(CustomFault::Empty) => tr!("threads-fault-empty"),
            Reason::Fault(CustomFault::TooLong) => {
                tr!("threads-fault-too-long", max = MAX_THREAD_NAME_CHARS)
            }
            Reason::Fault(CustomFault::Number) => tr!("threads-fault-number"),
            Reason::Fault(CustomFault::Order) => tr!("threads-fault-order"),
            Reason::Fault(CustomFault::Duplicate) => tr!("threads-fault-duplicate"),
            Reason::Fault(CustomFault::TooMany) => {
                tr!("threads-fault-too-many", max = MAX_CUSTOM_THREADS)
            }
        }
    }
}

struct Problem {
    /// Platz in der Datei ab 0.
    place: usize,
    name: Option<String>,
    reason: Reason,
}

impl Problem {
    fn text(&self) -> String {
        let reason = self.reason.text();
        match &self.name {
            Some(name) => tr!("threads-entry-named", name = name, reason = reason),
            None => tr!(
                "threads-entry-numbered",
                number = self.place + 1,
                reason = reason
            ),
        }
    }
}

/// `threads.json` neben `config.json`.
pub fn custom_threads_path() -> PathBuf {
    Config::config_path().with_file_name("threads.json")
}

/// Liest die eigenen Gewinde. Fehlt die Datei, gibt es keine und keine Meldung.
pub fn load_custom_threads(path: &Path) -> LoadedThreads {
    let (threads, mut problems) = match read(path) {
        Ok(Some(entries)) => convert(&entries),
        Ok(None) => (Vec::new(), Vec::new()),
        Err(message) => {
            return LoadedThreads {
                library: ThreadLibrary::default(),
                problems: vec![message],
            };
        }
    };
    let (places, list): (Vec<usize>, Vec<CustomThread>) = threads.into_iter().unzip();
    let names: Vec<String> = list.iter().map(|t| shorten(&t.designation)).collect();
    let (library, faults) = ThreadLibrary::new(list);
    problems.extend(faults.into_iter().map(|(i, fault)| Problem {
        place: places[i],
        name: Some(names[i].clone()).filter(|n| !n.is_empty()),
        reason: Reason::Fault(fault),
    }));
    problems.sort_by_key(|p| p.place);
    let mut texts: Vec<String> = problems
        .iter()
        .take(MAX_PROBLEMS)
        .map(Problem::text)
        .collect();
    if problems.len() > MAX_PROBLEMS {
        texts.push(tr!("threads-more", count = problems.len() - MAX_PROBLEMS));
    }
    LoadedThreads {
        library,
        problems: texts,
    }
}

/// Legt die Vorlage an, wenn es die Datei noch nicht gibt; eine vorhandene bleibt unberührt.
pub fn write_custom_template(path: &Path) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| ProjectError::io(dir, &e))?;
    }
    // `create_new` schließt das Überschreiben auch zwischen Prüfen und Schreiben aus.
    let mut file = match fs::File::options().write(true).create_new(true).open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::AlreadyExists => return Ok(()),
        Err(e) => return Err(ProjectError::io(path, &e)),
    };
    let written = file
        .write_all(TEMPLATE.as_bytes())
        .and_then(|()| file.sync_all());
    written.map_err(|e| {
        drop(file);
        let _ = fs::remove_file(path);
        ProjectError::io(path, &e)
    })
}

/// Die Einträge der Datei, `None` ohne Datei, sonst die Meldung zur ganzen Datei.
fn read(path: &Path) -> std::result::Result<Option<Vec<Value>>, String> {
    let unreadable = |e: std::io::Error| tr!("threads-unreadable", error = e.to_string());
    // Vor dem Öffnen: Eine Pipe würde das Öffnen anhalten.
    match fs::metadata(path) {
        Ok(meta) if !meta.is_file() => return Err(tr!("threads-not-a-file")),
        Ok(_) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(unreadable(e)),
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(MAX_BYTES + 1).read_to_end(&mut bytes))
        .map_err(unreadable)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(tr!("threads-too-big"));
    }
    let text = String::from_utf8(bytes).map_err(|_| tr!("threads-not-utf8"))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let root: Value =
        serde_json::from_str(text).map_err(|e| tr!("threads-bad-json", line = e.line()))?;
    let Value::Object(mut root) = root else {
        return Err(tr!("threads-no-list"));
    };
    match root.get("version") {
        None => return Err(tr!("threads-no-version")),
        Some(v) if v.as_u64() != Some(VERSION) => {
            return Err(tr!("threads-version", version = shorten(&v.to_string())));
        }
        Some(_) => {}
    }
    match root.remove("threads") {
        Some(Value::Array(entries)) => Ok(Some(entries)),
        _ => Err(tr!("threads-no-list")),
    }
}

/// Wandelt jeden Eintrag für sich um; die gelungenen behalten ihren Platz in der Datei.
fn convert(entries: &[Value]) -> (Vec<(usize, CustomThread)>, Vec<Problem>) {
    let mut good = Vec::new();
    let mut problems = Vec::new();
    for (place, value) in entries.iter().enumerate() {
        match thread(value) {
            Ok(t) => good.push((place, t)),
            Err(reason) => {
                let name = value.get("designation").and_then(Value::as_str);
                problems.push(Problem {
                    place,
                    name: name.map(shorten).filter(|n| !n.is_empty()),
                    reason,
                });
            }
        }
    }
    (good, problems)
}

fn thread(value: &Value) -> std::result::Result<CustomThread, Reason> {
    let entry = value.as_object().ok_or(Reason::NotObject)?;
    Ok(CustomThread {
        size: string(entry, "", "size")?,
        designation: string(entry, "", "designation")?,
        nominal: number(entry, "", "nominal")?,
        pitch: number(entry, "", "pitch")?,
        external: classes(entry, "external")?,
        internal: classes(entry, "internal")?,
    })
}

/// Fehlt die Seite, ist sie leer.
fn classes(
    entry: &Map<String, Value>,
    side: &str,
) -> std::result::Result<Vec<CustomClass>, Reason> {
    let Some(value) = entry.get(side) else {
        return Ok(Vec::new());
    };
    let list = value
        .as_array()
        .ok_or_else(|| Reason::Type(side.to_string(), Kind::List))?;
    let class = |(i, value): (usize, &Value)| {
        let at = format!("{side}[{}]", i + 1);
        let Some(c) = value.as_object() else {
            return Err(Reason::Type(at, Kind::Object));
        };
        let at = format!("{at}.");
        Ok(CustomClass {
            name: string(c, &at, "class")?,
            major: number(c, &at, "major")?,
            pitch_diameter: number(c, &at, "pitch_diameter")?,
            minor: number(c, &at, "minor")?,
        })
    };
    list.iter().enumerate().map(class).collect()
}

fn field<T>(
    object: &Map<String, Value>,
    at: &str,
    key: &str,
    kind: Kind,
    get: impl Fn(&Value) -> Option<T>,
) -> std::result::Result<T, Reason> {
    let value = object
        .get(key)
        .ok_or_else(|| Reason::Missing(format!("{at}{key}")))?;
    get(value).ok_or_else(|| Reason::Type(format!("{at}{key}"), kind))
}

fn string(object: &Map<String, Value>, at: &str, key: &str) -> std::result::Result<String, Reason> {
    field(object, at, key, Kind::Text, |v| {
        v.as_str().map(str::to_string)
    })
}

fn number(object: &Map<String, Value>, at: &str, key: &str) -> std::result::Result<f64, Reason> {
    field(object, at, key, Kind::Number, Value::as_f64)
}

/// Kürzt Werte aus der Datei für eine Meldung; Zeilenumbrüche darin werden zu Leerzeichen.
fn shorten(text: &str) -> String {
    let mut chars = text.trim().chars();
    let mut short: String = chars
        .by_ref()
        .take(MAX_SHOWN)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if chars.next().is_some() {
        short.push('…');
    }
    short
}
