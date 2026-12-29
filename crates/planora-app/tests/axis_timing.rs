//! Messung (Handtest TP 7 Achsstrecken): Jeder Klick für „Achse lotrecht an Punkt“ rechnet die
//! Vorschau neu. An der Freiformplatte (490 Flächen, 484 NURBS) kostete das ein ganzes Netz
//! (1,5 bis 1,9 s Stillstand); erlaubt ist ein Zehntel davon.

use planora_app::state::AppState;
use planora_exchange::Progress;
use planora_feature::axes::{AxisDef, AxisFeature, compute_axis};
use planora_feature::{Document, FaceRef, StepShape};
use planora_kernel::{AnalyticKernel, Kernel};
use planora_math::{DVec3, Tolerance};
use planora_step::{ImportOptions, ReadLimits, StepFile, import_bodies, normalize};
use std::sync::Arc;
use std::time::Instant;

fn median_ms(mut f: impl FnMut()) -> f64 {
    let mut v: Vec<f64> = (0..5)
        .map(|_| {
            let t = Instant::now();
            f();
            t.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    v.sort_by(f64::total_cmp);
    v[2]
}

#[test]
#[ignore = "Laufzeit, nur im Release"]
fn perp_at_point_on_the_freeform_plate() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../planora-step/tests/data/freiform_platte_500.step"
    );
    let file = StepFile::parse(
        std::fs::read(path).unwrap(),
        &ReadLimits::DEFAULT,
        &Progress::new(),
    )
    .unwrap();
    let imp = import_bodies(&file, &ImportOptions::default(), &Progress::new()).unwrap();
    let solid = imp.bodies[0].outcome.as_ref().unwrap().solid.clone();
    let kiste = AnalyticKernel::default().make_box(DVec3::ONE).unwrap();
    let text = normalize(&kiste, "P").unwrap().text;
    let mut s = AppState::new();
    let shape = Arc::new(StepShape::with_solid(text, 1e-6, solid));
    s.import_step(vec![("Platte".into(), shape)]).unwrap();
    let shared = s.bodies[0].solid.clone();
    let solid = &*shared;
    let tol = Tolerance::default();
    // Die Deckfläche ist die ebene Fläche mit den meisten Innenschleifen.
    let (id, f) = solid
        .faces
        .iter()
        .max_by_key(|(_, f)| (f.inner.len(), f.surface.normal(0.0, 0.0).z > 0.0))
        .unwrap();
    let he = f.outer.half_edges[0];
    let at = solid.vertices[solid.edges[he.edge].start].point;
    let face = FaceRef::from_face(solid, id, &tol).unwrap();
    let solids = [solid];
    let netz = median_ms(|| {
        planora_mesh::tessellate(solid, &planora_mesh::TessellationOptions::default()).unwrap();
    });
    let af = AxisFeature {
        def: AxisDef::PerpAtPoint { face, at },
    };
    let d = Document::new();
    let mut strecke = None;
    let achse = median_ms(|| {
        strecke = compute_axis(&d, &af, &solids, &tol).unwrap().span;
    });
    eprintln!("Netz {netz:.0} ms, compute_axis {achse:.1} ms, Strecke {strecke:?}");
    // Die Platte ist 5 mm dick, der Punkt liegt auf der Deckfläche: −5 … 0 mit 20 % Überstand.
    let (lo, hi) = strecke.unwrap();
    assert!(
        (lo + 6.0).abs() < 1e-3 && (hi - 1.0).abs() < 1e-3,
        "{strecke:?}"
    );
    assert!(achse < 0.1 * netz, "Achse {achse:.1} ms, Netz {netz:.0} ms");
    // Anlegen und Rückgängig ändern den Körper nicht: Das Netz bleibt (M-B10).
    let probe = median_ms(|| {
        FaceRef::from_face(solid, id, &tol).unwrap();
    });
    let keep = s.bodies[0].solid.clone();
    let def = af.def.clone();
    let before = s.document.snapshot();
    let add = median_ms(|| {
        s.add_axis(def.clone()).unwrap();
    });
    // Abwechselnd ohne und mit den Achsen, wie Rückgängig und Wiederholen.
    let after = s.document.snapshot();
    let mut back = false;
    let undo = median_ms(|| {
        back = !back;
        let to = if back { &before } else { &after };
        s.restore_document(to.clone()).unwrap();
    });
    eprintln!("Prüfpunkt {probe:.0} ms, OK {add:.0} ms, zurück {undo:.0} ms");
    assert!(Arc::ptr_eq(&keep, &s.bodies[0].solid));
    for (what, ms) in [("OK", add), ("zurück", undo)] {
        assert!(ms < 0.6 * netz, "{what} {ms:.0} ms, Netz {netz:.0} ms");
    }
}
