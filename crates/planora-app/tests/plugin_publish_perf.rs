//! Messtest des Bereitlegens für die Plug-in-Dienste (nur Release): `cargo test -p planora-app
//! --release --test plugin_publish_perf -- --ignored`.
//!
//! Important 2 der Gesamtprüfung von Etappe 6: `publish` läuft zweimal je Bild. Mit 200
//! Plug-in-Körpern in 500 Features darf ein unveränderter Stand die Körperangaben (Besitz, Stand,
//! in Benutzung) nicht neu rechnen.

use planora_app::plugin_document;
use planora_app::workspace::Workspace;
use planora_feature::{
    ExtrudeDirection, FeatureId, FeatureKind, NewPluginBody, NewRecipe, PluginBodyOp,
};
use planora_kernel::{Profile, ProfileLoop};
use planora_math::{DVec2, DVec3, Frame};
use planora_project::config::Config;
use std::time::{Duration, Instant};

/// 300 Quader des Nutzers und 200 Plug-in-Körper (Extrusionen) im aktiven Tab.
fn dokument() -> Workspace {
    let mut ws = Workspace::new(None, Config::default());
    let s = &mut ws.active_tab_mut().state;
    for i in 0..300 {
        s.document
            .add_feature(
                format!("Quader {i}"),
                FeatureKind::Box {
                    size: DVec3::splat(5.0),
                    origin: DVec3::new((i % 20) as f64 * 10.0, (i / 20) as f64 * 10.0, 0.0),
                },
            )
            .unwrap();
    }
    let first = s.document.next_id();
    let ops = (0..200u64)
        .map(|i| {
            let x = (i % 20) as f64 * 10.0;
            let y = (i / 20) as f64 * 10.0 + 200.0;
            PluginBodyOp::Insert {
                id: FeatureId(first + i),
                name: format!("Teil {i}"),
                body: NewPluginBody {
                    recipe: NewRecipe::Extrude {
                        frame: Frame::WORLD,
                        profile: Profile {
                            outer: ProfileLoop::polygon(&[
                                DVec2::new(x, y),
                                DVec2::new(x + 5.0, y),
                                DVec2::new(x + 5.0, y + 5.0),
                                DVec2::new(x, y + 5.0),
                            ])
                            .unwrap(),
                            holes: Vec::new(),
                        },
                        depth: 3.0,
                        direction: ExtrudeDirection::OneSide,
                    },
                    color: None,
                    folder: None,
                    note: None,
                    params: b"p".to_vec().into(),
                    probe: None,
                },
            }
        })
        .collect();
    s.document
        .apply_plugin_bodies("planora.messung", "Messung", ops)
        .unwrap();
    s.refresh();
    assert_eq!(s.document.features().len(), 500);
    assert_eq!(s.document.plugin_bodies().len(), 200);
    ws
}

#[test]
#[ignore = "Messtest: nur im Release"]
fn publish_200_plugin_bodies_under_200us_per_frame() {
    let mut ws = dokument();
    // Erstes Bereitlegen rechnet einmal (gemessen nur zur Auskunft).
    let t = Instant::now();
    plugin_document::publish(&mut ws);
    let cold = t.elapsed();
    let scans = ws.plugins.document.body_scans();
    let t = Instant::now();
    for _ in 0..200 {
        plugin_document::publish(&mut ws);
    }
    let dt = t.elapsed() / 200;
    eprintln!("publish: erstes {cold:?}, danach {dt:?} je Aufruf");
    assert_eq!(
        ws.plugins.document.body_scans(),
        scans,
        "nichts neu gerechnet"
    );
    assert!(dt <= Duration::from_micros(200), "{dt:?}");
}

/// Die Einfügung Nummer `i` (Quader an einem eigenen Ort) mit der Kennung `id`.
fn einfuegung(id: u64, i: u64) -> PluginBodyOp {
    let (x, y) = ((i % 40) as f64 * 7.0, (i / 40) as f64 * 7.0);
    PluginBodyOp::Insert {
        id: FeatureId(id),
        name: format!("Teil {i}"),
        body: NewPluginBody {
            recipe: NewRecipe::Extrude {
                frame: Frame::WORLD,
                profile: Profile {
                    outer: ProfileLoop::polygon(&[
                        DVec2::new(x, y),
                        DVec2::new(x + 5.0, y),
                        DVec2::new(x + 5.0, y + 5.0),
                        DVec2::new(x, y + 5.0),
                    ])
                    .unwrap(),
                    holes: Vec::new(),
                },
                depth: 3.0,
                direction: ExtrudeDirection::OneSide,
            },
            color: None,
            folder: None,
            note: None,
            params: b"p".to_vec().into(),
            probe: None,
        },
    }
}

/// `n` Einfügungen, Kennungen ab `first`.
fn einfuegungen(first: u64, n: u64) -> Vec<PluginBodyOp> {
    (0..n).map(|i| einfuegung(first + i, i)).collect()
}

/// Restpunkte Task 14: 1000 Einfügungen in einem Schritt rechnen das Dokument einmal neu
/// (vorher einmal je Einfügung) und bauen jede Anleitung einmal (vorher dreimal).
#[test]
#[ignore = "Messtest: nur im Release"]
fn thousand_inserts_one_recompute() {
    let mut d = planora_feature::Document::new();
    let ops = einfuegungen(d.next_id(), 1000);
    let (runs, builds) = (
        planora_feature::recompute_runs(),
        planora_feature::recipe_builds(),
    );
    let t = Instant::now();
    d.apply_plugin_bodies("planora.messung", "Messung", ops)
        .unwrap();
    let gebuendelt = t.elapsed();
    assert_eq!(
        planora_feature::recompute_runs() - runs,
        1,
        "eine Neuberechnung"
    );
    assert_eq!(
        planora_feature::recipe_builds() - builds,
        1000,
        "je Körper ein Bau"
    );
    assert_eq!(d.plugin_bodies().len(), 1000);
    // Zum Vergleich der alte Weg: ein Schritt je Einfügung (je eine Neuberechnung), 200 Stück.
    let mut e = planora_feature::Document::new();
    let t = Instant::now();
    for i in 0..200 {
        let op = einfuegung(e.next_id(), i);
        e.apply_plugin_bodies("planora.messung", "Messung", vec![op])
            .unwrap();
    }
    let einzeln = t.elapsed();
    eprintln!(
        "Einfügungen: 1000 gebündelt {gebuendelt:?} ({:?} je Körper), 200 je Schritt einzeln          {einzeln:?} ({:?} je Körper)",
        gebuendelt / 1000,
        einzeln / 200
    );
    assert!(
        gebuendelt <= Duration::from_secs(2),
        "gebündelt zu langsam: {gebuendelt:?}"
    );
    assert!(gebuendelt / 1000 < einzeln / 200);
}
