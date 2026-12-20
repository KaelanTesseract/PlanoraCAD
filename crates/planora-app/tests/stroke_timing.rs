//! Zeitmessung: Strichkosten je Bild (TP 10 Paket 3, Task 14). Nur Messung, kein Zeit-Assert:
//! Das Ziel von 4 ms je Bild gilt nur auf dem Rechner des Entwicklers im Handtest (Spec Z. 291).
//!
//! Nur von Hand im Release-Build:
//! `cargo nextest run -p planora-app --cargo-profile release --run-ignored only -E 'test(/^stroke_timing::/)' --no-capture`
//! (oder `cargo test --release -p planora-app --test all stroke_timing:: -- --ignored --nocapture`).
//!
//! Je Fall 5 Läufe; berichtet wird der Median der 5 Läufe (je Bild und 95-%-Wert).
//! - (1) `stroke_cost_1000_faces_1000_edges`: Körper mit 1000 Flächen, Isokurven auf allen
//!   Flächen, Kamm auf 1000 Kanten; Ansicht 1920×1080; 100 Bilder `shape_view::strokes`.
//! - (a) dasselbe mit aktivem Querschnitt durch die Mitte (Schnitt je Bild).
//! - (b) `shape_view::has_warning` einer ausgeblendeten Isokurven-Analyse mit 1000 Flächenzielen.
//! - (c) `vertex_curvatures` für ein Netz mit gut 100 000 Ecken.

use planora_app::isocurve_cache;
use planora_app::shape_view;
use planora_app::state::AppState;
use planora_exchange::ExchangeMesh;
use planora_feature::planes::PlaneBase;
use planora_feature::{
    CombAnalysisDef, CombDef, EdgeRef, FaceRef, IsocurveDef, SectionDef, StandardPlane, StepShape,
    SurfaceTarget,
};
use planora_kernel::{AnalyticKernel, Kernel, Profile, ProfileLoop};
use planora_math::{DVec2, DVec3, Frame};
use planora_render::{OrbitCamera, StrokeVertex, StrokeView, WorldStrokeUniform};
use planora_step::normalize;
use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

const FRAMES: usize = 100;
const RUNS: usize = 5;
/// Pixelfaktor eines üblichen Bildschirms mit 150 % Skalierung.
const PPP: f32 = 1.5;

/// Prisma mit 998 Seiten (1000 ebene Flächen) im Zustand: 1000 Flächen, 1000 Kanten mit Kamm.
/// Das Raster aus vereinigten Quadern der Aufgabe ergäbe wegen der zusammenfallenden Flächen
/// weniger Flächen und eine teure Vereinigung; das Prisma trifft die Zahlen genau.
fn scene() -> AppState {
    scene_of(false)
}

/// Wellenrand: 500 Kreisbögen (je 0,3 rad, nach außen gewölbt) auf einem Kreis von 50 mm,
/// extrudiert: 500 gekrümmte Seiten, Deckel und Boden, 1000 Kreisbogenkanten oben und unten.
fn scalloped_profile() -> Profile {
    use planora_kernel::Segment;
    const N: usize = 500;
    const SWEEP: f64 = 0.3;
    let pts: Vec<DVec2> = (0..N)
        .map(|i| {
            let a = i as f64 * std::f64::consts::TAU / N as f64;
            DVec2::new(50.0 * a.cos(), 50.0 * a.sin())
        })
        .collect();
    let segments = (0..N)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % N]);
            let chord = b - a;
            let r = chord.length() / (2.0 * (SWEEP / 2.0).sin());
            // Mittelpunkt links der Sehne: ein positiver Bogen wölbt nach rechts (außen).
            let left = DVec2::new(-chord.y, chord.x).normalize();
            Segment::Arc {
                center: (a + b) / 2.0 + left * (r * (SWEEP / 2.0).cos()),
                sweep: SWEEP,
            }
        })
        .collect();
    Profile {
        outer: ProfileLoop {
            start: pts[0],
            segments,
        },
        holes: vec![],
    }
}

fn scene_of(curved: bool) -> AppState {
    let mut s = AppState::new();
    let pts: Vec<DVec2> = (0..998)
        .map(|i| {
            let a = i as f64 * std::f64::consts::TAU / 998.0;
            DVec2::new(50.0 * a.cos(), 50.0 * a.sin())
        })
        .collect();
    let profile = if curved {
        scalloped_profile()
    } else {
        Profile {
            outer: ProfileLoop::polygon(&pts).unwrap(),
            holes: vec![],
        }
    };
    let solid = AnalyticKernel::default()
        .extrude(&profile, &Frame::WORLD, 10.0)
        .unwrap();
    assert_eq!(solid.faces.len(), if curved { 502 } else { 1000 });
    let box_solid = AnalyticKernel::default()
        .make_box(DVec3::new(1.0, 1.0, 1.0))
        .unwrap();
    let text = normalize(&box_solid, "P").unwrap().text;
    let shape = Arc::new(StepShape::with_solid(text, 1e-6, solid));
    s.import_step(vec![("Prisma".into(), shape)]).unwrap();
    assert_eq!(
        s.bodies[0].solid.faces.len(),
        if curved { 502 } else { 1000 }
    );
    *s.camera_mut() = OrbitCamera::from_yaw_pitch(
        glam::Vec3::new(0.0, 0.0, 5.0),
        160.0,
        OrbitCamera::DEFAULT_YAW,
        1.0,
    );
    s.camera_mut().set_viewport(1920.0, 1080.0);
    s.fit_pending = false;
    s
}

/// Isokurven auf allen Flächen (Körperziel) und Kamm auf 1000 Kanten.
fn add_analyses(s: &mut AppState) {
    add_analyses_of(s, false);
}

/// Bei `curved` nur Kreisbogenkanten für den Kamm.
fn add_analyses_of(s: &mut AppState, curved: bool) {
    let key = s.document.body_key(s.bodies[0].source);
    let mut iso = IsocurveDef::new(vec![SurfaceTarget::Body(key)]);
    iso.comb = Some(CombDef::default());
    assert_ne!(s.document.add_isocurve(iso), 0);
    let solid = &s.bodies[0].solid;
    let edges: Vec<EdgeRef> = solid
        .edges
        .iter()
        .filter(|(_, edge)| !curved || matches!(edge.curve, planora_kernel::Curve::Circle { .. }))
        .filter_map(|(e, _)| EdgeRef::from_edge(solid, e, &s.kernel.tolerance).ok())
        .take(1000)
        .collect();
    assert_eq!(edges.len(), 1000, "1000 edges for the comb");
    assert_ne!(
        s.document.add_curvature_comb(CombAnalysisDef::new(edges)),
        0
    );
    // Alle Isokurven fertig rechnen, sonst misst der Test leere Bilder.
    isocurve_cache::settle(s);
    shape_view::sync(s);
}

fn view_of(s: &AppState) -> StrokeView {
    StrokeView {
        view_proj: s.camera().view_proj(),
        size_px: glam::Vec2::new(1920.0 * PPP, 1080.0 * PPP),
        depth_bias: planora_render::STROKE_DEPTH_BIAS,
        pixels_per_point: PPP,
        ortho_bias: None,
    }
}

/// Median und 95-%-Wert (ms) der Zeiten.
fn stats(mut ms: Vec<f64>) -> (f64, f64) {
    ms.sort_by(|a, b| a.total_cmp(b));
    let n = ms.len();
    (ms[n / 2], ms[((n * 95).div_ceil(100)).min(n) - 1])
}

/// 5 Läufe zu je `FRAMES` Bildern von `frame` (liefert die Zahl der Eckpunkte); gibt den Median
/// der Läufe aus.
fn measure(label: &str, mut frame: impl FnMut() -> usize) {
    let mut medians = Vec::new();
    let mut p95s = Vec::new();
    let mut verts = 0;
    for run in 0..RUNS {
        let mut times = Vec::new();
        for _ in 0..FRAMES {
            let t = Instant::now();
            verts = frame();
            times.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        let (med, p95) = stats(times);
        eprintln!("{label}: run {run}: median {med:.3} ms, p95 {p95:.3} ms ({verts} vertices)");
        medians.push(med);
        p95s.push(p95);
    }
    let (m, _) = stats(medians);
    let (p, _) = stats(p95s);
    eprintln!(
        "{label}: MEDIAN OF {RUNS} RUNS {m:.3} ms per frame, p95 {p:.3} ms, {verts} vertices"
    );
}

fn stroke_frame(s: &AppState) -> usize {
    let view = view_of(s);
    let mut out: Vec<StrokeVertex> = Vec::new();
    shape_view::strokes(s, &view, &mut out);
    black_box(&out);
    out.len()
}

#[test]
#[ignore = "Laufzeit, nur im Release"]
fn stroke_cost_1000_faces_1000_edges() {
    let mut s = scene();
    add_analyses(&mut s);
    let n = stroke_frame(&s);
    assert!(n > 0, "strokes were drawn");
    measure("strokes 1000 faces 1000 edges", || stroke_frame(&s));
}

/// Kostenstellen je Bild: Zahl der Teile und Zeit der Linien, Zähne und Hüllen getrennt (nur
/// Ausgabe; das Zeichnen selbst ist `push_stroke`).
#[test]
#[ignore = "Laufzeit, nur im Release"]
fn stroke_cost_breakdown() {
    breakdown(false);
    breakdown(true);
}

fn breakdown(curved: bool) {
    use planora_app::zebra::Owner;
    use planora_render::push_stroke;
    eprintln!("breakdown, curved: {curved}");
    let mut s = scene_of(curved);
    add_analyses_of(&mut s, curved);
    let view = view_of(&s);
    // Die beiden Analysen von `add_analyses` tragen die Nummern 1 und 2.
    for id in 1..=2 {
        let owner = Owner::Analysis(id);
        let d = shape_view::drawn(&s, owner).expect("drawn");
        let lines: Vec<&Vec<DVec3>> = d.u_lines.iter().chain(&d.v_lines).collect();
        let pts: usize = lines.iter().map(|l| l.len()).sum();
        eprintln!(
            "{owner:?}: {} lines ({pts} points), {} teeth, {} hulls ({} points)",
            lines.len(),
            d.comb.teeth.len(),
            d.comb.hulls.len(),
            d.comb.hulls.iter().map(|h| h.len()).sum::<usize>()
        );
        let time = |f: &mut dyn FnMut(&mut Vec<StrokeVertex>)| {
            let mut best = f64::MAX;
            let mut n = 0;
            for _ in 0..10 {
                let mut out = Vec::new();
                let t = Instant::now();
                f(&mut out);
                best = best.min(t.elapsed().as_secs_f64() * 1000.0);
                n = out.len();
            }
            (best, n)
        };
        let w = PPP * 1.0;
        let (l, ln) = time(&mut |out| {
            for p in &lines {
                push_stroke(out, &view, p, w, [1.0; 4], None);
            }
        });
        let (t, tn) = time(&mut |out| {
            for &(a, b) in &d.comb.teeth {
                push_stroke(out, &view, &[a, b], w, [1.0; 4], None);
            }
        });
        let (h, hn) = time(&mut |out| {
            for p in &d.comb.hulls {
                push_stroke(out, &view, p, w, [1.0; 4], None);
            }
        });
        eprintln!(
            "{owner:?}: lines {l:.2} ms ({ln} vertices), teeth {t:.2} ms ({tn}), hulls {h:.2} ms ({hn})"
        );
    }
}

#[test]
#[ignore = "Laufzeit, nur im Release"]
fn stroke_cost_with_section() {
    let mut s = scene();
    add_analyses(&mut s);
    let before = stroke_frame(&s);
    assert!(before > 0, "strokes were drawn");
    // Schnitt durch die Mitte des Körpers (Höhe 5 über der Grundebene).
    let mut def = SectionDef::new(PlaneBase::Standard(StandardPlane::XY));
    def.offset_mm = 5.0;
    assert_ne!(s.document.add_section(def), 0);
    shape_view::sync(&mut s);
    let after = stroke_frame(&s);
    assert!(after > 0, "strokes were drawn with the section");
    eprintln!("section: {before} vertices without, {after} with");
    measure("strokes with section", || stroke_frame(&s));
}

/// Wie (1) und (a) mit gekrümmten Kämmen (Wellenrand aus 500 Bögen, Kamm auf 1000 Bogenkanten,
/// Dichte 50), ohne und mit Querschnitt durch die Mitte.
#[test]
#[ignore = "Laufzeit, nur im Release"]
fn stroke_cost_curved_combs() {
    let mut s = scene_of(true);
    add_analyses_of(&mut s, true);
    let before = stroke_frame(&s);
    assert!(before > 0, "strokes were drawn");
    measure("strokes curved combs", || stroke_frame(&s));
    let mut def = SectionDef::new(PlaneBase::Standard(StandardPlane::XY));
    def.offset_mm = 5.0;
    assert_ne!(s.document.add_section(def), 0);
    shape_view::sync(&mut s);
    let after = stroke_frame(&s);
    assert!(after > 0, "strokes were drawn with the section");
    measure("strokes curved combs with section", || stroke_frame(&s));
}

/// Ein Bild des Shader-Wegs: Geometrie abstimmen, Weltstriche holen, Uniform der Ansicht bauen
/// (alles, was die CPU je Bild leistet; das Zeichnen selbst macht die GPU). Liefert die Zahl der
/// Strecken.
fn world_frame(s: &mut AppState) -> usize {
    shape_view::sync(s);
    let strokes = shape_view::world_strokes(s).expect("world strokes");
    let uniform = WorldStrokeUniform::new(&view_of(s), shape_view::section_cut(s));
    black_box(&uniform);
    strokes.segments.len()
}

/// Wie `stroke_cost_curved_combs` über Weltstriche: stehende Ansicht und Drehen (die Kamera
/// ändert sich jedes Bild), je ohne und mit Querschnitt bei z = 5, dazu Schnitt verschieben (der
/// Abstand ändert sich jedes Bild). Gemessen wird nur die CPU-Seite (Ausgabe „(CPU)“); zum
/// Vergleich läuft `stroke_cost_curved_combs` mit dem alten CPU-Weg.
#[test]
#[ignore = "Laufzeit, nur im Release"]
fn stroke_world_curved_combs() {
    let mut s = scene_of(true);
    add_analyses_of(&mut s, true);
    assert!(world_frame(&mut s) > 0, "segments were built");
    measure("world strokes curved combs, standing (CPU)", || {
        world_frame(&mut s)
    });
    measure("world strokes curved combs, rotating (CPU)", || {
        let y = s.camera().yaw() + 0.01;
        s.camera_mut().set_yaw(y);
        world_frame(&mut s)
    });
    let mut def = SectionDef::new(PlaneBase::Standard(StandardPlane::XY));
    def.offset_mm = 5.0;
    let section = s.document.add_section(def.clone());
    assert_ne!(section, 0);
    assert!(
        world_frame(&mut s) > 0,
        "segments were built with the section"
    );
    measure(
        "world strokes curved combs with section, standing (CPU)",
        || world_frame(&mut s),
    );
    measure(
        "world strokes curved combs with section, rotating (CPU)",
        || {
            let y = s.camera().yaw() + 0.01;
            s.camera_mut().set_yaw(y);
            world_frame(&mut s)
        },
    );
    let version = shape_view::world_strokes(&s)
        .expect("world strokes")
        .version;
    let mut frame_no = 0u32;
    measure(
        "world strokes curved combs, moving the section (CPU)",
        || {
            frame_no += 1;
            // Abstand je Bild anders, zwischen 4 und 6 mm.
            def.offset_mm = 4.0 + f64::from(frame_no % 20) * 0.1;
            s.document.edit_section(section, def.clone());
            world_frame(&mut s)
        },
    );
    assert_eq!(
        shape_view::world_strokes(&s)
            .expect("world strokes")
            .version,
        version,
        "moving the section builds nothing"
    );
}

#[test]
#[ignore = "Laufzeit, nur im Release"]
fn has_warning_hidden_1000_face_targets() {
    let mut s = scene();
    let solid = &s.bodies[0].solid;
    let targets: Vec<SurfaceTarget> = solid
        .faces
        .iter()
        .filter_map(|(f, _)| FaceRef::from_face(solid, f, &s.kernel.tolerance).ok())
        .map(SurfaceTarget::Face)
        .collect();
    assert_eq!(targets.len(), 1000, "1000 face targets");
    let id = s.document.add_isocurve(IsocurveDef::new(targets));
    assert_ne!(id, 0);
    s.document.set_analysis_visible(id, false);
    shape_view::sync(&mut s);
    assert!(!shape_view::has_warning(&s, id));
    measure("has_warning hidden 1000 targets", || {
        usize::from(black_box(shape_view::has_warning(&s, black_box(id))))
    });
}

/// Gitter mit gewellter Oberfläche: `n` mal `n` Ecken, zwei Dreiecke je Zelle.
fn grid_mesh(n: usize) -> ExchangeMesh {
    let mut positions = Vec::with_capacity(n * n);
    for j in 0..n {
        for i in 0..n {
            let (x, y) = (i as f64 * 0.1, j as f64 * 0.1);
            positions.push([
                x as f32,
                y as f32,
                ((x * 0.7).sin() * (y * 0.5).cos()) as f32,
            ]);
        }
    }
    let mut indices = Vec::new();
    for j in 0..n - 1 {
        for i in 0..n - 1 {
            let a = (j * n + i) as u32;
            let (b, c, d) = (a + 1, a + n as u32, a + n as u32 + 1);
            indices.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }
    ExchangeMesh { positions, indices }
}

#[test]
#[ignore = "Laufzeit, nur im Release"]
fn vertex_curvatures_100k_vertices() {
    let m = grid_mesh(317);
    let pos: Vec<DVec3> = m
        .positions
        .iter()
        .map(|p| DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64))
        .collect();
    let tris: Vec<[u32; 3]> = m.indices.chunks(3).map(|t| [t[0], t[1], t[2]]).collect();
    assert!(pos.len() > 100_000);
    let mut ms = Vec::new();
    for run in 0..RUNS {
        let t = Instant::now();
        let c =
            planora_kernel::mesh_curvature::vertex_curvatures(black_box(&pos), black_box(&tris));
        let e = t.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(c.len(), pos.len());
        eprintln!(
            "vertex_curvatures: run {run}: {e:.1} ms for {} vertices",
            pos.len()
        );
        ms.push(e);
    }
    let (m, _) = stats(ms);
    eprintln!(
        "vertex_curvatures: MEDIAN OF {RUNS} RUNS {m:.1} ms for {} vertices",
        pos.len()
    );
}
