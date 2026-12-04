//! Zeitleiste wie Fusion: Rückrollstellen einzelner Körper gibt es nicht mehr. Eine Format-11-Datei
//! mit Stellen öffnet, rechnet alle Körper ganz, zeigt einen Hinweis und gilt als unverändert.
//! Die Probe stammt aus dem Programm vor der Änderung (zwei Stellen, Marker bei 4 von 5 Schritten).

mod common;

use planora_app::workspace::Workspace;
use planora_feature::FeatureStatus;
use planora_i18n::tr;
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::docstore::LockMode;
use planora_project::library::Library;

const FORMAT_11: &[u8] =
    include_bytes!("../../planora-project/tests/fixtures_format11/format11_zwei_stellen.json");

/// Legt ein Dokument mit `versions` Versionen an und ersetzt die Datei der ersten durch die Probe.
/// Liefert den Arbeitsbereich ohne offenen Tab des Dokuments und dessen Pfad.
fn workspace_with_fixture(versions: u32) -> (Workspace, Vec<String>) {
    let root = common::temp_root("planora-format11");
    let mut ws = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    ws.active_tab_mut()
        .state
        .create_box(DVec3::splat(3.0))
        .unwrap();
    let project = ws.library.as_ref().unwrap().create_project("P").unwrap();
    let path = ws.save_as(&project, "Teil", "").unwrap();
    for n in 1..versions {
        ws.active_tab_mut()
            .state
            .create_box(DVec3::splat(2.0 + f64::from(n)))
            .unwrap();
        ws.save_active("", None).unwrap();
    }
    let dir = ws.library.as_ref().unwrap().document_dir(&path).unwrap();
    let tab = ws.active;
    ws.close_tab(tab);
    std::fs::write(dir.join("versionen").join("0001.json"), FORMAT_11).unwrap();
    (ws, path)
}

fn open_latest(versions: u32) -> Workspace {
    let (mut ws, path) = workspace_with_fixture(versions);
    ws.open_document(&path, LockMode::Acquire).unwrap();
    ws
}

#[test]
fn format11_oeffnen_zeigt_hinweis_und_rechnet_alles() {
    let ws = open_latest(1);
    let s = &ws.active_tab().state;
    assert_eq!(
        s.info.as_deref(),
        Some(tr!("open-rollbacks-dropped").as_str())
    );
    // Marker bleibt, wo er war (4 von 5); davor ist alles ganz berechnet.
    assert_eq!(s.document.marker(), 4);
    assert!(
        s.document
            .features()
            .iter()
            .take(4)
            .all(|f| f.status == FeatureStatus::Ok)
    );
}

#[test]
fn format11_oeffnen_gilt_als_unveraendert() {
    let ws = open_latest(1);
    assert!(ws.active_tab().history().is_saved());
    assert!(!ws.active_tab().is_dirty());
}

#[test]
fn aeltere_version_zeigt_hinweis_ohne_speichersatz() {
    let (mut ws, path) = workspace_with_fixture(2);
    let view = ws.open_version(&path, 1).unwrap();
    let tab = &ws.tabs[view];
    assert!(tab.read_only);
    let readonly = tr!("open-rollbacks-dropped-readonly");
    assert_eq!(tab.state.info.as_deref(), Some(readonly.as_str()));
    assert!(
        readonly.len() < tr!("open-rollbacks-dropped").len(),
        "ohne den Speichersatz"
    );
    assert!(!tab.is_dirty());
}

#[test]
fn datei_ohne_rueckrollstellen_zeigt_keinen_hinweis() {
    let root = common::temp_root("planora-format11-none");
    let mut ws = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    ws.active_tab_mut()
        .state
        .create_box(DVec3::splat(3.0))
        .unwrap();
    let project = ws.library.as_ref().unwrap().create_project("P").unwrap();
    let path = ws.save_as(&project, "Teil", "").unwrap();
    let tab = ws.active;
    ws.close_tab(tab);
    ws.open_document(&path, LockMode::Acquire).unwrap();
    assert_eq!(ws.active_tab().state.info, None);
}

/// Ein Dokument mit einem Quader, `dropped` verworfenen Rückrollstellen und `dissolved`
/// aufgelösten Mustern (wie nach dem Lesen einer alten Datei).
fn snapshot_mit(dropped: usize, dissolved: usize) -> planora_feature::Snapshot {
    use planora_feature::{Document, FeatureKind};
    let mut d = Document::new();
    d.add_feature(
        "Quader 1",
        FeatureKind::Box {
            size: DVec3::splat(10.0),
            origin: DVec3::ZERO,
        },
    )
    .unwrap();
    let mut s = d.snapshot();
    s.dropped_rollbacks = dropped;
    s.dissolved_patterns = dissolved;
    s
}

/// Gesamtprüfung (Minor vor dem Merge): Steht beim Öffnen schon eine Meldung (hier: aufgelöste
/// Muster; ein Körper, dessen Netz beim Laden scheitert, setzt sie auf demselben Weg davor), geht
/// der Hinweis zu den Rückrollstellen nicht verloren: Er steht mit in der Meldung und überlebt
/// das erste beobachtete Bild.
#[test]
fn hinweis_bleibt_neben_anderer_meldung_sichtbar() {
    use planora_app::state::AppState;
    let hinweis = tr!("open-rollbacks-dropped");
    let s = AppState::from_snapshot(snapshot_mit(2, 1)).unwrap();
    let m = s.message.clone().expect("eine Meldung");
    assert!(
        m.contains(&tr!("state-patterns-dissolved-on-load", n = 1)),
        "{m}"
    );
    assert!(m.contains(&hinweis), "{m}");
    // Im Arbeitsbereich nach dem ersten beobachteten Bild noch zu sehen.
    let mut ws = Workspace::new(None, Config::default());
    ws.active_tab_mut().state = s;
    ws.observe_history(false);
    let st = &ws.active_tab().state;
    assert!(st.message.as_deref().is_some_and(|t| t.contains(&hinweis)));
    // Schreibgeschützt: der kurze Hinweis.
    let s = AppState::from_snapshot_for(snapshot_mit(2, 1), true).unwrap();
    let m = s.message.expect("eine Meldung");
    assert!(m.contains(&tr!("open-rollbacks-dropped-readonly")), "{m}");
    // Ohne andere Meldung bleibt es beim Hinweis in `info`.
    let s = AppState::from_snapshot(snapshot_mit(2, 0)).unwrap();
    assert_eq!(s.message, None);
    assert_eq!(s.info.as_deref(), Some(hinweis.as_str()));
}
