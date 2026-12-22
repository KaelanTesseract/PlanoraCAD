//! Zeitmessung der Bedienung (TP 8 E3, Spec §11): Rad samt Liste des Markierungsmenüs und die
//! Befehlsbox bauen ein Bild in unter 16 ms bei einem Dokument mit 1000 Features; die Suche der
//! Befehlsbox über den ganzen Katalog braucht unter 1 ms; „Nach Begrenzung auswählen“ wählt bei
//! 200 Körpern mit zusammen etwa 1 Mio. Dreiecken je Änderung in unter 100 ms neu.
//!
//! Nur von Hand oder im vollen Prüflauf im Release-Build:
//! `cargo nextest run -p planora-app --cargo-profile release --run-ignored only -E 'test(/^bedienung_timing::/)' --no-capture`.
//!
//! Gemessen wird der Weg eines Bildes wie in der App: `close_on_change`, dann
//! `Workspace::refresh_list_grey` (Liste samt Pins, Sperren aller Einträge über `availability`,
//! darunter „In Fenster suchen“ mit der Hülle aller gewählten Körper), dann das Zeichnen von Rad
//! und Liste bzw. der Box in einem egui-Durchlauf. Je Fall drei Durchläufe Anlauf, danach
//! [`RUNS`] Läufe; geprüft wird der Median der Läufe gegen die Grenze (wie die übrigen Messtests).

mod common;

use egui::{Rect, pos2};
use planora_app::command_box::{self, HitAction, pin, search};
use planora_app::fonts;
use planora_app::keymap::{Action, Area};
use planora_app::marking_menu::view;
use planora_app::select_boundary::{BoundaryDialog, ShapeKind};
use planora_app::selection::SelectMode;
use planora_app::workspace::Workspace;
use planora_feature::{FeatureId, FeatureKind, SnapshotFeature};
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::Pick;
use std::hint::black_box;
use std::time::{Duration, Instant};

const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};
const RUNS: usize = 7;
/// Bilder je Lauf (Rad und Box).
const FRAMES: usize = 20;
/// Suchen je Lauf.
const SEARCHES: usize = 200;

/// Grenzen aus Spec §11.
const OPEN_LIMIT: Duration = Duration::from_millis(16);
const SEARCH_LIMIT: Duration = Duration::from_millis(1);
const BOUNDARY_LIMIT: Duration = Duration::from_millis(100);

fn ws() -> Workspace {
    planora_i18n::set_global(planora_i18n::german());
    let root = common::temp_root("planora-bedienung-timing");
    let mut w = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    w.config_path = root.join("config.toml");
    w
}

/// Median über [`RUNS`] Läufe nach drei Läufen Anlauf; `run` misst einen Lauf und liefert die
/// Zeit je Durchlauf.
fn median(what: &str, mut run: impl FnMut() -> Duration) -> Duration {
    for _ in 0..3 {
        run();
    }
    let mut runs: Vec<Duration> = (0..RUNS).map(|_| run()).collect();
    let ms: Vec<f64> = runs.iter().map(|d| d.as_secs_f64() * 1e3).collect();
    runs.sort();
    let m = runs[RUNS / 2];
    println!(
        "{what}: Median {:.4} ms (Läufe {ms:.4?})",
        m.as_secs_f64() * 1e3
    );
    m
}

fn check(what: &str, measured: Duration, limit: Duration) {
    assert!(
        measured < limit,
        "{what}: gemessen {:.4} ms, Grenze {:.4} ms",
        measured.as_secs_f64() * 1e3,
        limit.as_secs_f64() * 1e3
    );
}

/// Dokument mit 1000 Features (Quader im Raster, je ein Körper) und acht angehefteten Befehlen.
/// `select_all`: alle 1000 Körper gewählt (die Liste der Körper enthält „In Fenster suchen“,
/// dessen Sperre die Hülle aller Ziele rechnet).
fn thousand(select_all: bool) -> Workspace {
    let mut w = ws();
    for a in [
        Action::ExtrudeSketch,
        Action::Fillet,
        Action::CreateSketch,
        Action::Hole,
        Action::MoveCopy,
        Action::PressPull,
        Action::FindInWindow,
        Action::SelectByBoundary,
    ] {
        pin(&mut w.config, Area::Model, HitAction::App(a));
    }
    let t = Instant::now();
    let s = &mut w.active_tab_mut().state;
    // Ein Quader als Vorlage, dann 1000 Features über ein Bild des Dokuments auf einmal (einzeln
    // eingefügt rechnet jedes Einfügen neu, das dauerte hier rund 47 s).
    s.document
        .add_feature(
            "Quader",
            FeatureKind::Box {
                size: DVec3::splat(8.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let mut snap = s.document.snapshot();
    let template = snap.features[0].clone();
    snap.features = (0..1000usize)
        .map(|i| {
            let (x, y) = ((i % 40) as f64 * 12.0, (i / 40) as f64 * 12.0);
            SnapshotFeature {
                id: FeatureId(i as u64 + 1),
                name: format!("Quader{}", i + 1),
                kind: FeatureKind::Box {
                    size: DVec3::splat(8.0),
                    origin: DVec3::new(x, y, 0.0),
                },
                ..template.clone()
            }
        })
        .collect();
    snap.marker = 1000;
    snap.next_id = 1001;
    s.document.restore(snap).unwrap();
    s.refresh();
    assert_eq!(s.document.features().len(), 1000);
    assert_eq!(s.bodies.len(), 1000);
    if select_all {
        let picks: Vec<Pick> = (0..1000).map(Pick::Body).collect();
        s.apply_selection(&picks, SelectMode::Replace);
        assert_eq!(s.selection.len(), 1000);
    }
    w.observe_history(false);
    println!("Aufbau des Dokuments: {:?}", t.elapsed());
    w
}

fn context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    ctx
}

fn raw(time: &mut f64) -> egui::RawInput {
    *time += 1.0 / 60.0;
    egui::RawInput {
        screen_rect: Some(SCREEN),
        time: Some(*time),
        ..Default::default()
    }
}

/// Ein Bild mit offenem Rad und Liste, wie in der App (`close_on_change`,
/// `serve_menu_commands` → `refresh_list_grey`, Zeichnen am Ende der Ansicht).
fn wheel_frame(ctx: &egui::Context, time: &mut f64, w: &mut Workspace) {
    view::close_on_change(w, false);
    w.refresh_list_grey();
    let out = ctx.run_ui(raw(time), |ui| {
        view::show(ui, &mut w.active_tab_mut().state)
    });
    black_box(&out.shapes);
    out.drop_without_applying_deltas();
    let m = w.active_tab().state.marking.as_ref().expect("Menü offen");
    assert!(m.list.as_ref().is_some_and(|l| !l.is_empty()), "Liste leer");
}

/// Ein Bild mit offener Box (leeres Feld: angeheftete Befehle samt Sperren).
fn box_frame(ctx: &egui::Context, time: &mut f64, w: &mut Workspace) {
    let out = ctx.run_ui(raw(time), |ui| {
        black_box(command_box::show(ui.ctx(), w, false));
    });
    black_box(&out.shapes);
    out.drop_without_applying_deltas();
    assert!(w.active_tab().state.command_box.is_some(), "Box offen");
}

/// Zeit je Bild für [`FRAMES`] Bilder mit `frame`.
fn per_frame(
    w: &mut Workspace,
    mut frame: impl FnMut(&egui::Context, &mut f64, &mut Workspace),
) -> impl FnMut() -> Duration {
    let ctx = context();
    let mut time = 0.0;
    move || {
        let t = Instant::now();
        for _ in 0..FRAMES {
            frame(&ctx, &mut time, w);
        }
        t.elapsed() / FRAMES as u32
    }
}

#[test]
#[ignore = "Messtest, nur im Release-Build"]
fn wheel_and_box_open_under_16ms() {
    for select_all in [true, false] {
        let what = if select_all {
            "1000 Körper gewählt"
        } else {
            "nichts gewählt (Pins)"
        };
        let mut w = thousand(select_all);
        view::open(&mut w.active_tab_mut().state, pos2(900.0, 500.0), SCREEN);
        // Die Liste der Körper enthält „In Fenster suchen“; mit Auswahl geht es (Hülle gerechnet).
        w.refresh_list_grey();
        if select_all {
            assert!(planora_app::command_catalog::availability(&w, Action::FindInWindow).is_ok());
        }
        let wheel = median(
            &format!("Rad und Liste, {what}"),
            per_frame(&mut w, wheel_frame),
        );
        w.active_tab_mut().state.marking = None;
        assert!(command_box::open(
            &mut w.active_tab_mut().state,
            Area::Model
        ));
        let bx = median(&format!("Befehlsbox, {what}"), per_frame(&mut w, box_frame));
        check(&format!("Rad und Liste, {what}"), wheel, OPEN_LIMIT);
        check(&format!("Befehlsbox, {what}"), bx, OPEN_LIMIT);
    }
}

#[test]
#[ignore = "Messtest, nur im Release-Build"]
fn search_all_commands_under_1ms() {
    // Die Suche läuft über alle Befehle des Katalogs und fragt jeden Treffer nach seiner Sperre;
    // im großen Dokument mit Auswahl, damit auch die teuren Sperren mitzählen.
    let w = thousand(true);
    for q in ["e", "a", "skizze", "suchen", "aus", "xyz"] {
        let mut n = 0;
        let m = median(&format!("Suche „{q}“"), || {
            let t = Instant::now();
            for _ in 0..SEARCHES {
                n = black_box(search(black_box(q), Area::Model, &w)).len();
            }
            t.elapsed() / SEARCHES as u32
        });
        println!("  „{q}“: {n} Treffer");
        check(&format!("Suche „{q}“"), m, SEARCH_LIMIT);
    }
}

/// 200 Kugeln mit Radius [`SPHERE_R`] im Raster 20 × 10 (Abstand 120); mit der Sehnentoleranz
/// des Programms hat jede knapp 5000 Dreiecke, zusammen etwa 1 Mio. (der Test prüft die Summe).
/// Körper 0 ist vorgewählt und wird Schwerpunkt.
fn spheres() -> Workspace {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    for i in 0..200usize {
        let (x, y) = ((i % 20) as f64 * 120.0, (i / 20) as f64 * 120.0);
        s.document
            .add_feature(
                "Kugel",
                FeatureKind::Sphere {
                    radius: SPHERE_R,
                    origin: DVec3::new(x, y, 0.0),
                },
            )
            .unwrap();
    }
    s.refresh();
    assert_eq!(s.bodies.len(), 200);
    s.selection.set_single(Some(Pick::Body(0)));
    w.observe_history(false);
    w
}

const SPHERE_R: f64 = 50.0;

#[test]
#[ignore = "Messtest, nur im Release-Build"]
fn boundary_200_bodies_1m_tris_under_100ms() {
    let mut w = spheres();
    let tris: usize = w
        .active_tab()
        .state
        .bodies
        .iter()
        .map(|b| b.mesh.indices.len() / 3)
        .sum();
    println!("200 Körper, zusammen {tris} Dreiecke");
    assert!(
        (900_000..=1_500_000).contains(&tris),
        "etwa 1 Mio. Dreiecke erwartet, sind {tris}"
    );
    let tab = w.active_tab_mut();
    let mut d = BoundaryDialog::open(&mut tab.state);
    // Jede Änderung wählt neu (wie ein Bild eines Griffzugs): Maße, die viele Kugeln schneiden,
    // je Form.
    for kind in [ShapeKind::Box, ShapeKind::Cylinder, ShapeKind::Sphere] {
        let mut k = 0usize;
        let m = median(&format!("Nach Begrenzung, {kind:?}"), || {
            let t = Instant::now();
            for _ in 0..5 {
                k += 1;
                // Wechselnde Größe, damit jede Änderung wirklich neu rechnet.
                let v = 600.0 + (k % 7) as f64 * 52.0;
                d.edit(&mut tab.state, |d| {
                    d.kind = kind;
                    d.crossing = true;
                    d.box_size = DVec3::new(v, v * 0.8, 80.0);
                    d.cylinder_length = v;
                    d.cylinder_radius = v * 0.4;
                    d.sphere_radius = v * 0.5;
                });
                black_box(d.hit_count());
            }
            t.elapsed() / 5
        });
        check(&format!("Nach Begrenzung, {kind:?}"), m, BOUNDARY_LIMIT);
    }
    d.cancel(&mut tab.state);
}
