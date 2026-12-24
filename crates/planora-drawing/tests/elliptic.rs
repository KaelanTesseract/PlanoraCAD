//! Elliptische Zylinder und Kegel (TP 9 E3) in Zeichnungen: Umrisse, Verdeckung, Schnittansichten und
//! Mittellinien. Ein entlang y gestreckter Körper sieht von vorn genauso aus wie der runde.

use planora_drawing::section::SectionPlane;
use planora_drawing::stroke::StrokeOrigin;
use planora_drawing::{
    CenterSource, DrawBody, ViewKind, ViewLines, Visibility, compute_section, compute_view,
};
use planora_exchange::Progress;
use planora_kernel::{AnalyticKernel, BoolOp, Curve, Kernel, Solid, SurfaceKind};
use planora_math::{DMat4, DVec2, DVec3};

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn at(x: f64, y: f64, z: f64) -> DMat4 {
    DMat4::from_translation(DVec3::new(x, y, z))
}

fn placed(s: Solid, m: DMat4) -> Solid {
    s.transformed(&m).unwrap()
}

fn stretched(s: &Solid, y: f64) -> Solid {
    s.scaled(DVec3::ZERO, DVec3::new(1.0, y, 1.0)).unwrap()
}

fn view(s: &Solid, kind: ViewKind) -> ViewLines {
    let body = DrawBody {
        name: "Körper".into(),
        solid: s,
    };
    compute_view(&[body], kind, &Progress::new()).unwrap_or_else(|e| panic!("{kind:?}: {e}"))
}

/// Länge der sichtbaren und der verdeckten Stücke im Bild.
fn lengths(v: &ViewLines) -> (f64, f64) {
    let mut out = (0.0, 0.0);
    for p in &v.pieces {
        let c = &v.strokes[p.stroke].curve;
        let n = 2000;
        let at = |i: usize| {
            let q = c.point(p.t0 + (p.t1 - p.t0) * i as f64 / n as f64);
            v.basis.project(q)
        };
        let length: f64 = (0..n).map(|i| at(i).distance(at(i + 1))).sum();
        match p.vis {
            Visibility::Visible => out.0 += length,
            Visibility::Hidden => out.1 += length,
        }
    }
    out
}

/// Runde Körper aus Zylindern und Kegeln in verschiedenen Lagen.
fn round_bodies() -> Vec<(&'static str, Solid)> {
    let tilt = DMat4::from_rotation_x(0.5) * DMat4::from_rotation_y(0.3);
    let post = placed(k().make_cylinder(5.0, 16.0).unwrap(), at(0.0, 0.0, -8.0));
    let cone = placed(k().make_cone(6.0, 14.0).unwrap(), at(0.0, 0.0, -5.0));
    let drill = placed(
        k().make_cylinder(2.0, 30.0).unwrap(),
        DMat4::from_rotation_x(std::f64::consts::FRAC_PI_2) * at(1.0, 2.0, -15.0),
    );
    let block = placed(
        k().make_box(DVec3::new(18.0, 14.0, 10.0)).unwrap(),
        at(-9.0, -7.0, -5.0),
    );
    let cut = |a: &Solid, b: &Solid| k().boolean(a, b, BoolOp::Difference).unwrap();
    vec![
        ("Zylinder", post.clone()),
        ("Zylinder schräg", placed(post.clone(), tilt)),
        ("Kegel", cone.clone()),
        ("Kegel schräg", placed(cone.clone(), tilt)),
        ("Zylinder gebohrt", cut(&post, &drill)),
        ("Quader gebohrt", cut(&block, &placed(post, tilt))),
        (
            "Kegel angeschnitten",
            cut(&cone, &placed(block, at(8.0, 3.0, 4.0))),
        ),
    ]
}

#[test]
fn the_front_view_is_that_of_the_round_body() {
    for (name, round) in round_bodies() {
        let want = view(&round, ViewKind::Front);
        for y in [2.0, 0.3, 0.05] {
            let body = stretched(&round, y);
            assert!(body.faces.iter().any(|(_, f)| f.surface.is_elliptic()));
            let got = view(&body, ViewKind::Front);
            let ((a, b), (c, d)) = (got.bbox, want.bbox);
            for (x, y) in [(a.0, c.0), (a.1, c.1), (b.0, d.0), (b.1, d.1)] {
                assert!(
                    (x - y).abs() < 1e-4,
                    "{name}: {:?} {:?}",
                    got.bbox,
                    want.bbox
                );
            }
            let ((v0, h0), (v1, h1)) = (lengths(&want), lengths(&got));
            assert!(
                (v0 - v1).abs() < 2e-3 * v0 && (h0 - h1).abs() < 2e-3 * v0,
                "{name} mal {y}: sichtbar {v1} statt {v0}, verdeckt {h1} statt {h0}"
            );
        }
    }
}

/// Der Umriss sind zwei Mantellinien: Sie liegen auf der Fläche, deren Normale dort quer zum Blick
/// steht.
#[test]
fn silhouettes_are_the_two_tangent_lines() {
    for y in [1.7, 0.5, 0.01] {
        let post = stretched(&k().make_cylinder(5.0, 16.0).unwrap(), y);
        for kind in [ViewKind::Front, ViewKind::Left, ViewKind::Isometric] {
            let v = view(&post, kind);
            let mut lines = Vec::new();
            for s in &v.strokes {
                let StrokeOrigin::Silhouette { face, .. } = s.origin else {
                    continue;
                };
                let surface = &post
                    .faces
                    .iter()
                    .find(|(id, _)| id.index() == face)
                    .unwrap()
                    .1
                    .surface;
                assert!(matches!(s.curve, Curve::Line { .. }));
                for t in [s.t0, 0.5 * (s.t0 + s.t1), s.t1] {
                    let p = s.curve.point(t);
                    assert!(surface.implicit(p).abs() < 1e-9);
                    let (u, w) = surface.project(p);
                    assert!(surface.normal(u, w).dot(v.basis.d).abs() < 1e-7);
                }
                assert!(((s.t1 - s.t0).abs() - 16.0).abs() < 1e-6);
                lines.push(v.basis.project(s.curve.point(s.t0)));
            }
            assert_eq!(lines.len(), 2, "{y} {kind:?}");
            assert!(lines[0].distance(lines[1]) > 1e-3);
        }
        assert!(
            view(&post, ViewKind::Top)
                .strokes
                .iter()
                .all(|s| matches!(s.origin, StrokeOrigin::Edge { .. }))
        );
    }
}

#[test]
fn every_body_can_be_drawn_in_every_view() {
    for (name, round) in round_bodies() {
        for y in [1.7, 0.02] {
            let body = stretched(&round, y);
            for kind in [ViewKind::Top, ViewKind::Right, ViewKind::Isometric] {
                let v = view(&body, kind);
                let (visible, _) = lengths(&v);
                assert!(visible > 1.0, "{name} mal {y} {kind:?}");
            }
        }
    }
}

#[test]
fn a_section_view_through_an_elliptic_cylinder_has_an_ellipse() {
    let post = stretched(&k().make_cylinder(5.0, 16.0).unwrap(), 0.4);
    let solid = |s| DrawBody {
        name: "Körper".into(),
        solid: s,
    };
    let across = SectionPlane {
        kind: ViewKind::Top,
        offset: 6.0,
    };
    let cut = compute_section(&[solid(&post)], &across, compute_view, &Progress::new()).unwrap();
    assert_eq!(cut.data.regions.len(), 1);
    let edges: Vec<_> = cut.data.regions[0].loops.iter().flatten().collect();
    assert!(!edges.is_empty());
    for e in edges {
        let Curve::Ellipse { major, minor, .. } = &e.curve else {
            panic!("{:?}", e.curve);
        };
        assert!((major - 5.0).abs() < 1e-9 && (minor - 2.0).abs() < 1e-9);
    }
    // Längs: ein Rechteck aus vier Geraden, 6 breit (y = 1,6 auf der Ellipse 5 × 2).
    let along = SectionPlane {
        kind: ViewKind::Front,
        offset: 1.6,
    };
    let cut = compute_section(&[solid(&post)], &along, compute_view, &Progress::new()).unwrap();
    let edges: Vec<_> = cut.data.regions[0].loops.iter().flatten().collect();
    assert_eq!(edges.len(), 4);
    let mut lengths: Vec<f64> = edges
        .iter()
        .map(|e| {
            assert!(matches!(e.curve, Curve::Line { .. }));
            (e.t1 - e.t0).abs()
        })
        .collect();
    lengths.sort_by(f64::total_cmp);
    for (got, want) in lengths.iter().zip([6.0, 6.0, 16.0, 16.0]) {
        assert!((got - want).abs() < 1e-6, "{lengths:?}");
    }
}

/// Achsenlinie quer zur Achse, Achsenkreuz über beide Halbachsen in Achsrichtung.
#[test]
fn centerlines_are_drawn_as_for_round_ones() {
    let hole = stretched(
        &k().boolean(
            &placed(
                k().make_box(DVec3::new(20.0, 20.0, 8.0)).unwrap(),
                at(-10.0, -10.0, 0.0),
            ),
            &placed(k().make_cylinder(5.0, 12.0).unwrap(), at(0.0, 0.0, -2.0)),
            BoolOp::Difference,
        )
        .unwrap(),
        0.4,
    );
    assert!(
        hole.faces
            .iter()
            .any(|(_, f)| f.surface.kind() == SurfaceKind::EllipticCylinder)
    );
    for kind in [ViewKind::Front, ViewKind::Left] {
        let lines = view(&hole, kind).centerlines;
        assert_eq!(lines.len(), 1, "{kind:?}");
        assert!(matches!(lines[0].source, CenterSource::Axis { .. }));
        assert!((lines[0].a.distance(lines[0].b) - 8.0).abs() < 1e-9);
        assert!(lines[0].a.x.abs() < 1e-9 && lines[0].b.x.abs() < 1e-9);
    }
    let lines = view(&hole, ViewKind::Top).centerlines;
    assert_eq!(lines.len(), 2);
    let spans: Vec<DVec2> = lines.iter().map(|l| (l.b - l.a).abs()).collect();
    assert!(spans[0].distance(DVec2::new(10.0, 0.0)) < 1e-9, "{spans:?}");
    assert!(spans[1].distance(DVec2::new(0.0, 4.0)) < 1e-9, "{spans:?}");
}

/// Kreis und Oval um dieselbe Mitte: ein Kreuz, das in jeder Richtung bis zum weiteren reicht.
#[test]
fn a_circle_and_an_oval_share_one_cross() {
    let base = placed(
        k().make_box(DVec3::new(30.0, 30.0, 4.0)).unwrap(),
        at(-15.0, -15.0, 0.0),
    );
    let boss = k().make_cylinder(6.0, 9.0).unwrap();
    let oval = stretched(&k().make_cylinder(10.0, 10.0).unwrap(), 0.2);
    let both = k().boolean(&base, &boss, BoolOp::Union).unwrap();
    let both = k().boolean(&both, &oval, BoolOp::Union).unwrap();
    let lines = view(&both, ViewKind::Top).centerlines;
    assert_eq!(lines.len(), 2, "{lines:?}");
    let size = |i: usize| (lines[i].b - lines[i].a).abs();
    assert!(size(0).distance(DVec2::new(20.0, 0.0)) < 1e-9, "{lines:?}");
    assert!(size(1).distance(DVec2::new(0.0, 12.0)) < 1e-9, "{lines:?}");
}
