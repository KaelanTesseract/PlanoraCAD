//! Fremde STEP-Dateien, deren Kanten etwas neben ihren Flächen liegen (Handtest dev.10, Teil 5:
//! Autodesk-Exporter und Rhino, bis 0,00106 mm bei 0,01 mm Genauigkeit der Datei). Sie werden
//! beim Lesen geheilt ([`planora_step::read::heal`]) und sind danach voll brauchbar.
//!
//! Die Texte entstehen hier selbst: ein eigener Körper, dessen Kanten verschoben sind.

mod common;

use common::export;
use planora_exchange::Progress;
use planora_kernel::blend::{BlendEdge, BlendKind, BlendRequest};
use planora_kernel::boolean::BoolOp;
use planora_kernel::{
    AnalyticKernel, Curve, Edge, Id, Kernel, Profile, ProfileLoop, Segment, Solid, Surface,
    validate,
};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DMat4, DVec2, DVec3, Frame, PI};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use planora_step::{ImportOptions, ReadLimits, StepFile, import_bodies};

/// So weit liegen die Kanten der Probe daneben, mm.
const OFF: f64 = 1e-3;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn placed(s: &Solid, m: DMat4) -> Solid {
    k().transform(s, &m).unwrap()
}

/// Welle Ø20 × 40 mit einer Querbohrung Ø8: Kanten Zylinder/Zylinder und Zylinder/Ebene.
fn shaft() -> Solid {
    let shaft = placed(
        &k().make_cylinder(10.0, 40.0).unwrap(),
        DMat4::from_translation(DVec3::new(0.0, 0.0, -20.0)),
    );
    let tool = placed(
        &k().make_cylinder(4.0, 60.0).unwrap(),
        DMat4::from_translation(DVec3::new(-30.0, 0.0, 0.0)) * DMat4::from_rotation_y(PI / 2.0),
    );
    k().boolean(&shaft, &tool, BoolOp::Difference).unwrap()
}

/// Der Kreisbogen der Kante als rationale B-Spline-Kurve, wie Rhino Kreise schreibt.
fn arc_as_nurbs(e: &Edge) -> NurbsCurve {
    let Curve::Circle { frame, radius } = &e.curve else {
        panic!("Kreis erwartet");
    };
    let spans = 8;
    let step = (e.t1 - e.t0) / f64::from(spans);
    let w = (step / 2.0).cos();
    let at = |t: f64, r: f64| frame.point(r * t.cos(), r * t.sin(), 0.0);
    let mut points = vec![at(e.t0, *radius)];
    let mut weights = vec![1.0];
    let mut knots = vec![0.0; 3];
    for i in 0..spans {
        let t = e.t0 + step * f64::from(i);
        points.extend([at(t + step / 2.0, radius / w), at(t + step, *radius)]);
        weights.extend([w, 1.0]);
        let end = f64::from(i + 1);
        knots.extend(if i + 1 == spans {
            vec![end; 3]
        } else {
            vec![end; 2]
        });
    }
    // Ein geschlossener Kreis endet genau in seinem Anfang.
    if (e.t1 - e.t0 - 2.0 * PI).abs() < 1e-9 {
        *points.last_mut().unwrap() = points[0];
    }
    NurbsCurve::new(2, knots, points, weights).unwrap()
}

/// Der Körper, dessen Kreise B-Spline-Kurven sind (noch genau auf ihren Flächen).
fn with_spline_circles(body: &Solid) -> Solid {
    let mut s = body.clone();
    let ids: Vec<Id<Edge>> = s.edges.iter().map(|(id, _)| id).collect();
    for id in ids {
        let e = &mut s.edges[id];
        if matches!(e.curve, Curve::Circle { .. }) {
            let n = arc_as_nurbs(e);
            (e.t0, e.t1) = n.domain();
            e.curve = Curve::nurbs(n);
        }
    }
    s
}

/// Verschiebt im STEP-Text die inneren Kontrollpunkte aller B-Spline-Kurven um etwa `off`; ihre
/// Kanten liegen danach so weit neben den Flächen. Der eigene Export schriebe so etwas nicht.
fn sloppy(text: &str, off: f64) -> String {
    let mut out = text.to_string();
    let mut done = std::collections::BTreeSet::new();
    for part in text.split(';').filter(|p| p.contains("B_SPLINE_CURVE")) {
        let from = part.find("(#").expect("Kontrollpunkte") + 1;
        let to = from + part[from..].find(')').unwrap();
        let ids: Vec<&str> = part[from..to].split(',').map(str::trim).collect();
        done.extend(ids[1..ids.len() - 1].iter().map(|id| (*id).to_string()));
    }
    assert!(done.len() > 20, "{} Kontrollpunkte", done.len());
    for id in done {
        let key = format!("\n{id}=CARTESIAN_POINT('',(");
        let from = out.find(&key).expect("Punkt") + key.len();
        let to = from + out[from..].find(')').unwrap();
        let c: Vec<f64> = out[from..to]
            .split(',')
            .map(|v| v.trim().parse().unwrap())
            .collect();
        let p = DVec3::new(c[0], c[1], c[2]);
        let q = p + DVec3::new(p.x, p.y, p.z / 2.0).normalize() * off;
        out.replace_range(from..to, &format!("{:.9},{:.9},{:.9}", q.x, q.y, q.z));
    }
    out
}

/// Größter Abstand der Kanten zu ihren Flächen.
fn worst_off(s: &Solid) -> f64 {
    let mut worst = 0.0f64;
    for (_, f) in s.faces.iter() {
        for h in std::iter::once(&f.outer)
            .chain(&f.inner)
            .flat_map(|l| &l.half_edges)
        {
            let e = &s.edges[h.edge];
            for i in 0..=200 {
                let p = e.curve.point(e.t0 + (e.t1 - e.t0) * f64::from(i) / 200.0);
                worst = worst.max(f.surface.implicit(p).abs());
            }
        }
    }
    worst
}

/// STEP-Text des Körpers mit der genannten Genauigkeit.
fn text_of(s: &Solid, uncertainty: &str) -> String {
    let (text, report) = export(&[("Probe", s)]);
    assert!(report.rejected.is_empty(), "{:?}", report.rejected);
    let key = "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(";
    let from = text.find(key).expect("Genauigkeit") + key.len();
    let to = from + text[from..].find(')').unwrap();
    format!("{}{uncertainty}{}", &text[..from], &text[to..])
}

/// Liest den einzigen Körper: Ergebnis und Warnungen.
fn read(text: &str) -> (Result<Solid, String>, Vec<String>) {
    let progress = Progress::new();
    let file = StepFile::parse(text.as_bytes().to_vec(), &ReadLimits::DEFAULT, &progress).unwrap();
    let mut import = import_bodies(&file, &ImportOptions::default(), &progress).unwrap();
    assert_eq!(import.bodies.len(), 1);
    let b = import.bodies.remove(0);
    (b.outcome.map(|n| n.solid.clone()), b.warnings)
}

fn volume(s: &Solid) -> f64 {
    let options = TessellationOptions {
        chord_tolerance: 0.01,
    };
    mass_properties(&tessellate(s, &options).unwrap()).volume
}

/// Alles, was der Nutzer mit dem Körper tut: vernetzen, bohren, fasen, verbinden, ausgeben.
fn check_usable(s: &Solid) {
    validate(s).unwrap();
    let v = volume(s);
    let want = volume(&shaft());
    assert!((v - want).abs() < 1e-4 * want, "Volumen {v} statt {want}");

    let drill = placed(
        &k().make_cylinder(1.5, 60.0).unwrap(),
        DMat4::from_translation(DVec3::new(6.5, 0.0, -30.0)),
    );
    let drilled = k().boolean(s, &drill, BoolOp::Difference).expect("Bohrung");
    validate(&drilled).unwrap();
    // 2 × 16 mm bis etwa 18 mm Material über und unter der Querbohrung.
    let gone = v - volume(&drilled);
    assert!((200.0..270.0).contains(&gone), "Bohrung nimmt {gone} weg");

    // Eine Bohrung, die Schnittkante der Querbohrung kreuzt.
    let across = placed(
        &k().make_cylinder(2.0, 30.0).unwrap(),
        DMat4::from_translation(DVec3::new(9.0, 0.0, -15.0)),
    );
    let r = k().boolean(s, &across, BoolOp::Difference).expect("Kerbe");
    validate(&r).unwrap();
    assert!(volume(&r) < v - 50.0);

    let block = placed(
        &k().make_box(DVec3::new(8.0, 30.0, 6.0)).unwrap(),
        DMat4::from_translation(DVec3::new(-4.0, -15.0, 16.0)),
    );
    let joined = k().boolean(s, &block, BoolOp::Union).expect("Verbinden");
    validate(&joined).unwrap();
    assert!(volume(&joined) > v + 100.0);

    // Fase am Rand der oberen Stirnfläche.
    let rim = s
        .faces
        .iter()
        .find(|(_, f)| match &f.surface {
            Surface::Plane { frame } => frame.origin.z > 19.0,
            _ => false,
        })
        .map(|(_, f)| f.outer.half_edges[0].edge)
        .expect("Stirnfläche");
    let request = BlendRequest {
        edges: vec![BlendEdge {
            edge: rim,
            first_face: None,
        }],
        kind: BlendKind::ChamferEqual { distance: 1.0 },
        tangent_chain: true,
    };
    let chamfered = k().blend(s, &request).expect("Fase").solid;
    validate(&chamfered).unwrap();
    let cut = v - volume(&chamfered);
    assert!((25.0..35.0).contains(&cut), "Fase nimmt {cut} weg");

    // Wieder ausgeben und einlesen: jetzt genau, also ohne Heilen.
    let (text, report) = export(&[("Probe", s)]);
    assert!(report.rejected.is_empty(), "{:?}", report.rejected);
    let (again, warnings) = read(&text);
    let again = again.unwrap();
    assert_eq!(again.faces.len(), s.faces.len());
    assert!((volume(&again) - v).abs() < 1e-6 * v);
    assert!(
        !warnings.iter().any(|w| w.contains("nachgezogen")),
        "{warnings:?}"
    );
}

#[test]
fn edges_a_micron_off_are_healed_and_the_body_is_usable() {
    let (body, warnings) = read(&sloppy(&text_of(&shaft(), "1.E-2"), OFF));
    let body = body.expect("eingelesen");
    assert!(warnings[0].contains("nachgezogen"), "{warnings:?}");
    assert!(worst_off(&body) < 1e-5, "{}", worst_off(&body));
    check_usable(&body);
}

/// Wie bei Rhino: Auch die Kreise sind B-Spline-Kurven.
#[test]
fn circles_written_as_splines_are_healed_too() {
    let probe = text_of(&with_spline_circles(&shaft()), "1.E-2");
    let (body, warnings) = read(&sloppy(&probe, OFF));
    let body = body.expect("eingelesen");
    assert!(warnings[0].contains("nachgezogen"), "{warnings:?}");
    assert!(worst_off(&body) < 1e-5, "{}", worst_off(&body));
    check_usable(&body);
}

/// Wie bei OpenCASCADE: Die Datei nennt eine feinere Genauigkeit, als sie einhält.
#[test]
fn a_file_that_claims_too_much_accuracy_is_healed_up_to_a_micron() {
    for uncertainty in ["1.E-5", "1.E-7"] {
        for body in [shaft(), with_spline_circles(&shaft())] {
            let (body, warnings) = read(&sloppy(&text_of(&body, uncertainty), 0.9 * OFF));
            let body = body.unwrap_or_else(|e| panic!("{uncertainty}: {e}"));
            assert!(
                warnings.iter().any(|w| w.contains("nachgezogen")),
                "{warnings:?}"
            );
            assert!(worst_off(&body) < 1e-5, "{}", worst_off(&body));
            check_usable(&body);
        }
    }
}

/// Weiter als die genannte Genauigkeit (mindestens 0,001 mm) wird nichts verschoben; die Meldung
/// bleibt klar.
#[test]
fn edges_beyond_the_accuracy_of_the_file_are_refused() {
    for (off, uncertainty) in [
        (0.005, "1.E-5"),
        (0.005, "1.E-7"),
        (0.05, "1.E-2"),
        // Eine Datei, die sehr grobe Genauigkeit nennt, bekommt höchstens 0,01 mm.
        (0.05, "1."),
    ] {
        let why = read(&sloppy(&text_of(&shaft(), uncertainty), off))
            .0
            .unwrap_err();
        assert!(why.contains("liegt nicht auf"), "{uncertainty}: {why}");
    }
}

/// Eine genaue Datei bleibt, wie sie ist, auch wenn sie eine grobe Genauigkeit nennt.
#[test]
fn exact_files_are_not_touched() {
    let (body, warnings) = read(&text_of(&shaft(), "1.E-2"));
    let (same, _) = read(&text_of(&shaft(), "1.E-5"));
    assert!(
        !warnings.iter().any(|w| w.contains("nachgezogen")),
        "{warnings:?}"
    );
    let points = |s: &Solid| -> Vec<DVec3> { s.vertices.iter().map(|(_, v)| v.point).collect() };
    assert_eq!(points(&body.unwrap()), points(&same.unwrap()));
}

/// Platte mit Bohrung und zwei Kanten von 0,0015 mm Länge.
fn plate_with_short_edge() -> Solid {
    let step = 10.0 - 0.0015;
    let outer = ProfileLoop {
        start: DVec2::ZERO,
        segments: [
            (20.0, 0.0),
            (20.0, step),
            (19.0, step),
            (19.0, 10.0),
            (0.0, 10.0),
            (0.0, 0.0),
        ]
        .into_iter()
        .map(|(x, y)| Segment::Line {
            to: DVec2::new(x, y),
        })
        .collect(),
    };
    let profile = Profile {
        outer,
        holes: vec![ProfileLoop::circle(DVec2::new(8.0, 5.0), 2.0)],
    };
    k().extrude(&profile, &Frame::WORLD, 5.0).unwrap()
}

/// Kurze Kanten behalten ihre Länge, auch wenn der Körper geheilt wird.
#[test]
fn short_edges_survive_healing() {
    let plate = plate_with_short_edge();
    let probe = text_of(&with_spline_circles(&plate), "1.E-7");
    let (body, warnings) = read(&sloppy(&probe, 0.8 * OFF));
    let body = body.expect("eingelesen");
    assert!(
        warnings.iter().any(|w| w.contains("nachgezogen")),
        "{warnings:?}"
    );
    validate(&body).unwrap();
    let short = |s: &Solid| {
        s.edges
            .iter()
            .map(|(_, e)| s.vertices[e.start].point.distance(s.vertices[e.end].point))
            .filter(|d| (1e-6..0.01).contains(d))
            .collect::<Vec<f64>>()
    };
    let lengths = short(&body);
    assert_eq!(lengths.len(), 2);
    assert!(
        lengths.iter().all(|l| (l - 0.0015).abs() < 1e-6),
        "{lengths:?}"
    );
}

/// Setzt den letzten Kontrollpunkt jeder Freiformkurve um `gap` neben den ersten.
fn opened(text: &str, gap: f64) -> String {
    let mut out = text.to_string();
    let mut id = 900_000;
    for part in text.split(';').filter(|p| p.contains("B_SPLINE_CURVE")) {
        let from = part.find("(#").expect("Kontrollpunkte") + 1;
        let to = from + part[from..].find(')').unwrap();
        let refs = &part[from..to];
        let first = refs.split(',').next().unwrap().trim();
        let key = format!("\n{first}=CARTESIAN_POINT('',(");
        let at = text.find(&key).expect("Punkt") + key.len();
        let end = at + text[at..].find(')').unwrap();
        let c: Vec<f64> = text[at..end]
            .split(',')
            .map(|v| v.trim().parse().unwrap())
            .collect();
        id += 1;
        let keep = refs.rfind(',').unwrap();
        let refs = format!("{},#{id}", &refs[..keep]);
        out = out.replacen(&part[from..to], &refs, 1);
        let end = out.rfind("ENDSEC;").unwrap();
        let point = format!(
            "#{id}=CARTESIAN_POINT('',({:.9},{:.9},{:.9}));\n",
            c[0],
            c[1] + gap,
            c[2]
        );
        out.insert_str(end, &point);
    }
    assert!(id > 900_000);
    out
}

/// Eine geschlossene Freiformkurve, deren Enden etwas klaffen, wird geschlossen.
#[test]
fn loops_that_do_not_quite_close_are_closed() {
    let plate = plate_with_short_edge();
    let probe = text_of(&with_spline_circles(&plate), "1.E-7");
    let (body, _) = read(&opened(&probe, 5e-4));
    let body = body.expect("eingelesen");
    validate(&body).unwrap();
    assert!(worst_off(&body) < 1e-5, "{}", worst_off(&body));
    let (v, want) = (volume(&body), volume(&plate));
    assert!((v - want).abs() < 1e-4 * want, "{v} statt {want}");
    // Weiter offen: abgelehnt wie bisher.
    let why = read(&opened(&probe, 5e-3)).0.unwrap_err();
    assert!(why.contains("liegt nicht auf"), "{why}");
}
