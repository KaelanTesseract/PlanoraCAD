//! Eigene Gewinde aus `threads.json`; nur Dateien in eigenen Temp-Ordnern.

use planora_feature::thread_library::ThreadStandard;
use planora_i18n::{english, german, t, tr, with_lang};
use planora_project::custom_threads::{
    LoadedThreads, custom_threads_path, load_custom_threads, write_custom_template,
};
use planora_project::fsutil::new_id;
use std::fs;
use std::path::PathBuf;

struct Temp(PathBuf);

impl Temp {
    fn new() -> Temp {
        let dir = std::env::temp_dir().join(format!("planora-threads-{}", new_id()));
        fs::create_dir_all(&dir).unwrap();
        Temp(dir)
    }

    fn file(&self) -> PathBuf {
        self.0.join("threads.json")
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn load(bytes: impl AsRef<[u8]>) -> LoadedThreads {
    let t = Temp::new();
    fs::write(t.file(), bytes).unwrap();
    load_custom_threads(&t.file())
}

fn designations(l: &LoadedThreads) -> Vec<String> {
    let s = ThreadStandard::Custom;
    l.library
        .sizes(s)
        .iter()
        .flat_map(|(size, _)| l.library.designations(s, size))
        .collect()
}

fn entry(designation: &str) -> String {
    format!(
        r#"{{"size":"20","designation":"{designation}","nominal":20,"pitch":2,
        "external":[{{"class":"a","major":19.9,"pitch_diameter":18.6,"minor":17.4}}]}}"#
    )
}

fn file(entries: &[String]) -> String {
    format!(r#"{{"version":1,"threads":[{}]}}"#, entries.join(","))
}

#[test]
fn the_path_is_next_to_the_config() {
    let config = planora_project::config::Config::config_path();
    assert_eq!(custom_threads_path(), config.with_file_name("threads.json"));
}

#[test]
fn the_template_loads() {
    let t = Temp::new();
    let path = t.0.join("neu").join("threads.json");
    write_custom_template(&path).unwrap();
    let l = load_custom_threads(&path);
    assert!(l.problems.is_empty(), "{:?}", l.problems);
    assert_eq!(designations(&l), ["Beispiel 20x2"]);
    let s = ThreadStandard::Custom;
    assert!(l.library.dims(s, "Beispiel 20x2", "a", false).is_some());
    assert!(l.library.dims(s, "Beispiel 20x2", "A", true).is_some());
    let first = fs::read(&path).unwrap();
    write_custom_template(&path).unwrap();
    assert_eq!(fs::read(&path).unwrap(), first);
}

#[test]
fn the_template_never_overwrites() {
    let t = Temp::new();
    fs::write(t.file(), "meins").unwrap();
    write_custom_template(&t.file()).unwrap();
    assert_eq!(fs::read_to_string(t.file()).unwrap(), "meins");
}

#[test]
fn a_missing_file_is_silent() {
    let t = Temp::new();
    let l = load_custom_threads(&t.file());
    assert!(l.problems.is_empty());
    assert!(designations(&l).is_empty());
}

#[test]
fn a_folder_instead_of_the_file_is_named() {
    let t = Temp::new();
    fs::create_dir(t.file()).unwrap();
    let l = load_custom_threads(&t.file());
    assert_eq!(l.problems.len(), 1);
    assert!(designations(&l).is_empty());
}

#[test]
fn broken_json_names_the_line() {
    let l = load("{\n\"version\": 1,\n\"threads\": [,]\n}");
    assert_eq!(l.problems.len(), 1);
    assert!(l.problems[0].contains('3'), "{}", l.problems[0]);
}

#[test]
fn an_empty_file_and_invalid_utf8_are_named() {
    for bytes in [&b""[..], &b"\xff\xfe{"[..]] {
        let l = load(bytes);
        assert_eq!(l.problems.len(), 1);
        assert!(designations(&l).is_empty());
    }
}

#[test]
fn a_bom_does_not_matter() {
    let l = load(format!("\u{feff}{}", file(&[entry("Eins")])));
    assert!(l.problems.is_empty(), "{:?}", l.problems);
    assert_eq!(designations(&l), ["Eins"]);
}

#[test]
fn an_unknown_version_is_named() {
    let l = load(file(&[entry("Eins")]).replace("\"version\":1", "\"version\":2"));
    assert_eq!(l.problems.len(), 1);
    assert!(l.problems[0].contains('2'), "{}", l.problems[0]);
    assert!(designations(&l).is_empty());
}

#[test]
fn a_missing_version_or_list_is_named() {
    for text in [
        r#"{"threads":[]}"#,
        r#"{"version":1}"#,
        r#"{"version":1,"threads":{}}"#,
        "[]",
    ] {
        let l = load(text);
        assert_eq!(l.problems.len(), 1, "{text}");
        assert!(designations(&l).is_empty());
    }
}

#[test]
fn a_bad_entry_names_itself() {
    let bad = entry("Krumm").replace("\"pitch\":2", "\"pitch\":30");
    let l = load(file(&[bad, entry("Gut")]));
    assert_eq!(l.problems.len(), 1);
    assert!(l.problems[0].contains("Krumm"), "{}", l.problems[0]);
    assert_eq!(designations(&l), ["Gut"]);
}

#[test]
fn a_missing_or_wrong_field_drops_only_that_entry() {
    let missing = entry("Ohne").replace("\"pitch\":2,", "");
    let wrong = entry("Falsch").replace("\"minor\":17.4", "\"minor\":\"17,4\"");
    let nameless = entry("x").replace("\"designation\":\"x\",", "");
    let l = load(file(&[
        missing,
        wrong,
        nameless,
        "7".to_string(),
        entry("Gut"),
    ]));
    assert_eq!(designations(&l), ["Gut"]);
    assert_eq!(l.problems.len(), 4, "{:?}", l.problems);
    assert!(l.problems[0].contains("Ohne") && l.problems[0].contains("pitch"));
    assert!(l.problems[1].contains("Falsch") && l.problems[1].contains("external[1].minor"));
    assert!(l.problems[2].contains('3') && l.problems[2].contains("designation"));
    assert!(l.problems[3].contains('4'), "{}", l.problems[3]);
}

#[test]
fn library_faults_point_at_the_entry_in_the_file() {
    // Der erste Eintrag fällt schon beim Umwandeln weg; der Platz muss trotzdem stimmen.
    let l = load(file(&["7".to_string(), entry("Gut"), entry("")]));
    assert_eq!(l.problems.len(), 2, "{:?}", l.problems);
    assert!(l.problems[0].contains('1'), "{}", l.problems[0]);
    assert!(l.problems[1].contains('3'), "{}", l.problems[1]);
}

/// Die Meldung nennt das Feld und welche Art dort stehen muss.
#[test]
fn a_wrong_kind_names_the_expected_one() {
    let class = r#"{"class":"a","major":19.9,"pitch_diameter":18.6,"minor":17.4}"#;
    let list = format!("[{class}]");
    let cases = [
        (
            "\"size\":\"20\"",
            "\"size\":20",
            "size",
            "threads-kind-text",
        ),
        (
            "\"pitch\":2",
            "\"pitch\":\"2,5\"",
            "pitch",
            "threads-kind-number",
        ),
        (list.as_str(), "7", "external", "threads-kind-list"),
        (
            "major\":19.9",
            "major\":null",
            "external[1].major",
            "threads-kind-number",
        ),
        (class, "7", "external[1]", "threads-kind-object"),
    ];
    for lang in [german(), english()] {
        with_lang(&lang, || {
            for (from, to, field, kind) in cases {
                let text = entry("Eins").replace(from, to);
                assert_ne!(text, entry("Eins"));
                let l = load(file(&[text]));
                let want = tr!("threads-field-type", field = field, kind = t(kind));
                assert_eq!(l.problems.len(), 1);
                assert!(l.problems[0].ends_with(&want), "{}", l.problems[0]);
            }
        });
    }
    let l = with_lang(&german(), || {
        load(file(&[
            entry("Eins").replace("\"pitch\":2", "\"pitch\":\"2,5\"")
        ]))
    });
    assert!(
        l.problems[0].contains("Dezimalpunkt, ohne Anführungszeichen"),
        "{}",
        l.problems[0]
    );
}

#[test]
fn a_missing_side_is_empty() {
    let l = load(file(&[entry("Nur außen")]));
    assert!(l.problems.is_empty());
    let s = ThreadStandard::Custom;
    assert!(l.library.classes_of(s, "Nur außen", true).is_empty());
}

#[test]
fn many_problems_are_cut_off() {
    let entries = vec!["7".to_string(); 25];
    let l = load(file(&entries));
    assert_eq!(l.problems.len(), 21);
    assert!(l.problems[20].contains('5'), "{}", l.problems[20]);
}

#[test]
fn long_names_are_shortened() {
    let bad = entry(&"x".repeat(5000)).replace("\"pitch\":2", "\"pitch\":30");
    let l = load(file(&[bad]));
    assert_eq!(l.problems.len(), 1);
    assert!(l.problems[0].chars().count() < 300, "{}", l.problems[0]);
}

#[test]
fn a_huge_file_is_refused() {
    let mut text = file(&[entry("Eins")]);
    text.push_str(&" ".repeat((1 << 20) + 1 - text.len()));
    let l = load(&text);
    assert_eq!(l.problems.len(), 1);
    assert!(designations(&l).is_empty());
    text.pop();
    let l = load(&text);
    assert!(l.problems.is_empty(), "{:?}", l.problems);
}

#[test]
fn unknown_fields_are_ignored() {
    let e = entry("Eins").replace("\"class\"", "\"note\":1,\"class\"");
    let text = file(&[e.replace("\"size\"", "\"note\":\"x\",\"size\"")])
        .replace("\"version\"", "\"note\":[],\"version\"");
    let l = load(text);
    assert!(l.problems.is_empty(), "{:?}", l.problems);
    assert_eq!(designations(&l), ["Eins"]);
}
