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
