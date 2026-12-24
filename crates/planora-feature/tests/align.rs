//! „Ausrichten“ rechnen (TP 9 E2). Je Zeile der Belegtabelle zu O17/O18 der Fusion-Messung gibt es
//! einen Test `row_…` mit denselben Maßen. Oft nennt die Tabelle nur einen Teil der Lage; was darüber
//! hinaus geprüft wird, folgt aus den Regeln und ist mit „Gerechnet“ gekennzeichnet.

use planora_feature::planes::PointRef;
use planora_feature::ucs::{FaceAt, SnapRef};
use planora_feature::*;
use planora_i18n::tr;
use planora_kernel::{BoolOp, Curve, Solid, Surface};
use planora_math::{DMat3, DMat4, DQuat, DVec2, DVec3, Frame, Tolerance};
use planora_sketch::{Sketch, plane_of_face};

/// Genauigkeit der Lagen in mm.
const EPS: f64 = 1e-6;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn body(feature: FeatureId) -> BodyRef {
    BodyRef { feature, index: 0 }
}

/// Testkörper der Messung: A, B, L, Z und Z2 (Achse +Y durch (140, ·, 60)).
struct Bodies {
    d: Document,
    a: BodyRef,
    b: BodyRef,
    l: BodyRef,
    z: BodyRef,
    z2: BodyRef,
}

fn add_box(d: &mut Document, name: &str, lo: DVec3, size: DVec3) -> BodyRef {
    let kind = FeatureKind::Box { size, origin: lo };
    body(d.add_feature(name, kind).unwrap())
}

/// L-Teil als Extrusion eines L in der XY-Ebene: 50 × 30, Schenkel 15 und 20 breit, 20 hoch.
/// Die Kante vorn oben läuft dabei nach +X, wie in der Messung („Z Kreis → L Kante“: Achse +X).
fn add_l(d: &mut Document) -> BodyRef {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze1", Tolerance::default());
    let outline = [
        (130.0, 0.0),
        (180.0, 0.0),
        (180.0, 15.0),
        (150.0, 15.0),
        (150.0, 30.0),
        (130.0, 30.0),
    ]
    .map(|(x, y)| sk.add_point(x, y).unwrap());
    for (i, p) in outline.iter().enumerate() {
        sk.add_line(*p, outline[(i + 1) % outline.len()]).unwrap();
    }
    extrude_all(d, sk, 20.0)
}

/// Extrusion aller Profile der Skizze in der XY-Ebene.
fn extrude_all(d: &mut Document, sk: Sketch, height: f64) -> BodyRef {
    let profiles = ProfileSel::Refs(sk.profiles().refs);
    let sketch = SketchFeature {
        sketch: sk,
        plane: SketchPlane::Standard(StandardPlane::XY),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    };
    let sketch = d
        .add_feature("Skizze", FeatureKind::Sketch(sketch))
        .unwrap();
    let extrude = FeatureKind::Extrude {
        sketch,
        profiles,
        height,
        taper: 0.0,
        options: None,
    };
    body(d.add_feature("Extrusion", extrude).unwrap())
}

/// Die Körper der Belegtabelle; B ist `b_height` hoch.
fn bodies_with(b_height: f64) -> Bodies {
    let mut d = Document::new();
    let a = add_box(&mut d, "A", DVec3::ZERO, v(40.0, 30.0, 20.0));
    let b = add_box(&mut d, "B", v(80.0, 0.0, 0.0), v(30.0, 30.0, b_height));
    let l = add_l(&mut d);
    let cylinder = |origin| FeatureKind::Cylinder {
        radius: 10.0,
        height: 30.0,
        origin,
    };
    let z = body(d.add_feature("Z", cylinder(v(20.0, 80.0, 0.0))).unwrap());
    let upright = body(d.add_feature("Z2", cylinder(DVec3::ZERO)).unwrap());
    let lie = Motion::Free {
        rotation: DQuat::from_rotation_x(-std::f64::consts::FRAC_PI_2),
        translation: v(140.0, 0.0, 60.0),
    };
    let z2 = body(d.add_feature("Z2 legen", moved(upright, lie)).unwrap());
    let all = Bodies { d, a, b, l, z, z2 };
    assert_box(all.box_of(l), v(130.0, 0.0, 0.0), v(180.0, 30.0, 20.0));
    all
}

fn bodies() -> Bodies {
    bodies_with(50.0)
}

fn moved(b: BodyRef, motion: Motion) -> FeatureKind {
    FeatureKind::MoveBodies(BodyMove {
        bodies: vec![b],
        motion,
    })
}

fn aligned(from: AlignRef, to: AlignRef, flip: bool, quarter_turns: u8) -> Motion {
    Motion::Align {
        from,
        to,
        flip,
        quarter_turns,
    }
}

fn invalid(text: String) -> String {
    FeatureError::InvalidInput(text).to_string()
}

/// Hüllbox der Ecken.
fn corners(s: &Solid) -> (DVec3, DVec3) {
    s.vertices.iter().fold(
        (DVec3::INFINITY, DVec3::NEG_INFINITY),
        |(lo, hi), (_, x)| (lo.min(x.point), hi.max(x.point)),
    )
}

#[track_caller]
fn assert_box(got: (DVec3, DVec3), lo: DVec3, hi: DVec3) {
    let near = got.0.distance(lo) < EPS && got.1.distance(hi) < EPS;
    assert!(near, "{} – {}, erwartet {lo} – {hi}", got.0, got.1);
}

#[track_caller]
fn assert_at(got: DVec3, want: DVec3) {
    assert!(got.distance(want) < EPS, "{got}, erwartet {want}");
}

impl Bodies {
    fn solid(&self, r: BodyRef) -> &Solid {
        self.d.body(r).unwrap()
    }

    fn box_of(&self, r: BodyRef) -> (DVec3, DVec3) {
        corners(self.solid(r))
    }

    /// Ebene Fläche mit Außennormale `n`, am weitesten außen.
    fn face_ref(&self, r: BodyRef, n: DVec3) -> FaceRef {
        let s = self.solid(r);
        let (id, _) = s
            .faces
            .iter()
            .filter_map(|(id, _)| Some((id, plane_of_face(s, id)?)))
            .filter(|(_, f)| f.z.distance(n) < 1e-9)
            .max_by(|(_, f), (_, g)| f.origin.dot(n).total_cmp(&g.origin.dot(n)))
            .expect("Fläche fehlt");
        FaceRef::from_face(s, id, &Tolerance::default()).unwrap()
    }

    fn face(&self, r: BodyRef, n: DVec3) -> AlignRef {
        AlignRef::Face(self.face_ref(r, n))
    }

    fn mantle(&self, r: BodyRef) -> AlignRef {
        let s = self.solid(r);
        let is_mantle = |f: &Surface| matches!(f, Surface::Cylinder { .. });
        let (id, _) = s.faces.iter().find(|(_, f)| is_mantle(&f.surface)).unwrap();
        AlignRef::Face(FaceRef::from_face(s, id, &Tolerance::default()).unwrap())
    }

    fn middle(&self, r: BodyRef, n: DVec3) -> AlignRef {
        AlignRef::Snap(SnapRef::Face {
            face: self.face_ref(r, n),
            at: FaceAt::Center,
        })
    }

    /// Gerade Kante von `p` nach `q`, in dieser Richtung des Kernels.
    fn edge(&self, r: BodyRef, p: DVec3, q: DVec3) -> AlignRef {
        let s = self.solid(r);
        let (id, _) = s
            .edges
            .iter()
            .find(|(_, e)| {
                s.vertices[e.start].point.distance(p) < EPS
                    && s.vertices[e.end].point.distance(q) < EPS
            })
            .unwrap_or_else(|| {
                let all: Vec<_> = s
                    .edges
                    .iter()
                    .map(|(_, e)| (s.vertices[e.start].point, s.vertices[e.end].point))
                    .collect();
                panic!("Kante {p} → {q} fehlt: {all:?}")
            });
        AlignRef::Edge(EdgeRef::from_edge(s, id, &Tolerance::default()).unwrap())
    }

    /// Runde Kante mit der Mitte `c`.
    fn circle(&self, r: BodyRef, c: DVec3) -> AlignRef {
        let s = self.solid(r);
        let (id, _) = s
            .edges
            .iter()
            .find(|(_, e)| {
                matches!(&e.curve, Curve::Circle { frame, .. } if frame.origin.distance(c) < EPS)
            })
            .expect("Kreis fehlt");
        AlignRef::Edge(EdgeRef::from_edge(s, id, &Tolerance::default()).unwrap())
    }

    fn corner(&self, r: BodyRef, p: DVec3) -> AlignRef {
        let s = self.solid(r);
        let (id, e) = s
            .edges
            .iter()
            .find(|(_, e)| {
                s.vertices[e.start].point.distance(p) < EPS
                    || s.vertices[e.end].point.distance(p) < EPS
            })
            .expect("Ecke fehlt");
        AlignRef::Point(PointRef::EdgeEnd {
            edge: EdgeRef::from_edge(s, id, &Tolerance::default()).unwrap(),
            end: s.vertices[e.end].point.distance(p) < EPS,
        })
    }

    /// „L Kante“ der Messung: vorn oben.
    fn l_edge(&self) -> AlignRef {
        self.edge(self.l, v(130.0, 0.0, 20.0), v(180.0, 0.0, 20.0))
    }

    fn l_corner(&self) -> AlignRef {
        self.corner(self.l, v(180.0, 0.0, 20.0))
    }

    /// „A senkrechte Kante“ bei (40, 0).
    fn a_edge(&self) -> AlignRef {
        self.edge(self.a, v(40.0, 0.0, 0.0), v(40.0, 0.0, 20.0))
    }

    fn align(&mut self, b: BodyRef, m: Motion) -> FeatureId {
        self.d.add_feature("Ausrichten1", moved(b, m)).unwrap()
    }

    /// Fehlertext, wenn der Schritt nicht rechnet.
    fn rejects(&mut self, b: BodyRef, m: Motion) -> Option<String> {
        let id = self.align(b, m);
        let error = self.error(id);
        self.d.delete(id).unwrap();
        error
    }

    fn error(&self, id: FeatureId) -> Option<String> {
        match &self.d.feature(id).unwrap().status {
            FeatureStatus::Error(e) => Some(e.clone()),
            _ => None,
        }
    }

    /// Hüllbox von `b` nach dem Schritt.
    #[track_caller]
    fn after(&self, b: BodyRef, m: Motion) -> (DVec3, DVec3) {
        let mut d = Document::from_snapshot(self.d.snapshot(), 0.05).unwrap();
        let id = d.add_feature("Ausrichten1", moved(b, m)).unwrap();
        assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
        corners(d.body(body(id)).unwrap())
    }

    fn matrix(&self, m: &Motion) -> DMat4 {
        let solids: Vec<&Solid> = [self.a, self.b, self.l, self.z, self.z2]
            .into_iter()
            .map(|r| self.solid(r))
            .collect();
        m.matrix(&self.d, &solids, &Tolerance::default()).unwrap()
    }
}

// ---- Belegtabelle ------------------------------------------------------------------------

/// Gemessen mit B = 30 mm (Würfel aus Abschnitt 5). Die Werte für 50 mm sind gerechnet.
#[test]
fn row_01_b_front_on_a_top() {
    let measured = (30.0, 30.0);
    let computed = (50.0, 50.0);
    for (height, turned) in [measured, computed] {
        let s = bodies_with(height);
        let m = |flip| aligned(s.face(s.b, -DVec3::Y), s.face(s.a, DVec3::Z), flip, 0);
        assert_box(
            s.after(s.b, m(false)),
            v(80.0, 0.0, -10.0),
            v(110.0, turned, 20.0),
        );
        assert_box(
            s.after(s.b, m(true)),
            v(80.0, -turned, 20.0),
            v(110.0, 0.0, 50.0),
        );
    }
}

#[test]
fn row_02_l_front_on_a_right_side() {
    let s = bodies();
    let m = aligned(s.face(s.l, -DVec3::Y), s.face(s.a, DVec3::X), false, 0);
    assert_box(s.after(s.l, m), v(10.0, 0.0, 0.0), v(40.0, 50.0, 20.0));
}

/// Gemessen: reine Verschiebung; umgekehrt um X gedreht; Winkel −90° um Z.
#[test]
fn row_03_l_corner_on_a_corner() {
    let s = bodies();
    let m = |flip, turns| aligned(s.l_corner(), s.corner(s.a, v(0.0, 0.0, 20.0)), flip, turns);
    // Gerechnet: die Boxen dazu.
    assert_box(
        s.after(s.l, m(false, 0)),
        v(-50.0, 0.0, 0.0),
        v(0.0, 30.0, 20.0),
    );
    assert_box(
        s.after(s.l, m(true, 0)),
        v(-50.0, -30.0, 20.0),
        v(0.0, 0.0, 40.0),
    );
    assert_box(
        s.after(s.l, m(false, 1)),
        v(0.0, 0.0, 0.0),
        v(30.0, 50.0, 20.0),
    );
}

/// Gemessen: Kante auf (40, 0, ·), Kantenmitte bei Z = 20.
#[test]
fn row_04_l_edge_on_a_upright_edge() {
    let s = bodies();
    let m = aligned(s.l_edge(), s.a_edge(), false, 0);
    assert_at(
        s.matrix(&m).transform_point3(v(155.0, 0.0, 20.0)),
        v(40.0, 0.0, 20.0),
    );
    // Gerechnet: die Box, also auch, welches Ende der Kante oben liegt.
    assert_box(s.after(s.l, m), v(40.0, 0.0, -5.0), v(60.0, 30.0, 45.0));
}

/// Gemessen: Mitten aufeinander, Normalen gleich, X bleibt X.
#[test]
fn row_05_l_face_middle_on_a_top_middle() {
    let s = bodies();
    let m = aligned(s.middle(s.l, DVec3::Z), s.middle(s.a, DVec3::Z), false, 0);
    // Gerechnet: die Box dazu.
    assert_box(s.after(s.l, m), v(-5.0, 0.0, 0.0), v(45.0, 30.0, 20.0));
}

#[test]
fn row_06_z_circle_on_z2_circle() {
    let s = bodies();
    let from = s.circle(s.z, v(20.0, 80.0, 30.0));
    let m = aligned(from, s.circle(s.z2, v(140.0, 0.0, 60.0)), false, 0);
    s.after(s.z, m.clone());
    let m = s.matrix(&m);
    assert_at(m.transform_point3(v(20.0, 80.0, 30.0)), v(140.0, 0.0, 60.0));
    assert_at(m.transform_vector3(DVec3::Z), DVec3::Y);
}

#[test]
fn row_07_z_mantle_on_z2_mantle() {
    let s = bodies();
    let m = s.matrix(&aligned(s.mantle(s.z), s.mantle(s.z2), false, 0));
    // Der Achsursprung von Z ist die Mitte des Bodens; sein Y bleibt 80.
    assert_at(m.transform_point3(v(20.0, 80.0, 0.0)), v(140.0, 80.0, 60.0));
    assert_at(m.transform_vector3(DVec3::Z), DVec3::Y);
}

/// Gemessen: Die Kante steht senkrecht auf der Ebene, ihre Mitte auf Z = 20.
#[test]
fn row_08_l_edge_on_a_top() {
    let s = bodies();
    let m = aligned(s.l_edge(), s.face(s.a, DVec3::Z), false, 0);
    let matrix = s.matrix(&m);
    assert_at(matrix.transform_vector3(DVec3::X), DVec3::Z);
    assert_at(
        matrix.transform_point3(v(155.0, 0.0, 20.0)),
        v(155.0, 0.0, 20.0),
    );
    // Gerechnet: die Box, die Richtung nach oben und X, Y der Kantenmitte.
    assert_box(s.after(s.l, m), v(155.0, 0.0, -5.0), v(175.0, 30.0, 45.0));
}

/// Keine Bewegung: Nach der Drehung steht die Linie quer zur Fläche und schneidet sie immer.
#[test]
fn row_09_l_top_on_a_upright_edge() {
    let s = bodies();
    let m = aligned(s.face(s.l, DVec3::Z), s.a_edge(), false, 0);
    assert_box(s.after(s.l, m), v(130.0, 0.0, 0.0), v(180.0, 30.0, 20.0));
}

/// Gerechnet, nicht gemessen: Eine schräge Fläche dreht sich um ihren Ursprung und bleibt dort, auf
/// eine Kante wie auf eine Zylinderachse.
#[test]
fn a_tilted_face_on_a_line_only_turns() {
    let mut s = bodies();
    let turn = DQuat::from_rotation_y(0.4) * DQuat::from_rotation_x(0.3);
    let tilt = Motion::Free {
        rotation: turn,
        translation: v(5.0, -60.0, 12.0),
    };
    let tilted = body(s.d.add_feature("Kippen", moved(s.l, tilt)).unwrap());
    let from = s.face(tilted, turn * DVec3::Z);
    let tol = Tolerance::default();
    let start = align_frame(&s.d, &from, &[s.solid(tilted)], &tol).unwrap();
    for (to, axis) in [(s.a_edge(), DVec3::Z), (s.mantle(s.z2), DVec3::Y)] {
        let solids = [s.solid(tilted), s.solid(s.a), s.solid(s.z2)];
        let m = aligned(from.clone(), to, false, 0);
        let matrix = m.matrix(&s.d, &solids, &tol).unwrap();
        assert_at(matrix.transform_point3(start.origin), start.origin);
        assert_at(matrix.transform_vector3(start.z), axis);
        s.after(tilted, m);
    }
}

/// Gemessen: Die Ecke liegt auf dem nächsten Punkt (40, 0, 20).
#[test]
fn row_10_l_corner_on_a_upright_edge() {
    let s = bodies();
    let m = aligned(s.l_corner(), s.a_edge(), false, 0);
    assert_at(
        s.matrix(&m).transform_point3(v(180.0, 0.0, 20.0)),
        v(40.0, 0.0, 20.0),
    );
    // Gerechnet: die Box.
    assert_box(s.after(s.l, m), v(-10.0, 0.0, 0.0), v(40.0, 30.0, 20.0));
}

/// Gemessen: Welt-Z des Körpers zeigt danach nach −Y.
#[test]
fn row_11_l_corner_on_a_front() {
    let s = bodies();
    let m = aligned(s.l_corner(), s.face(s.a, -DVec3::Y), false, 0);
    assert_at(s.matrix(&m).transform_vector3(DVec3::Z), -DVec3::Y);
    // Gerechnet: die Box.
    assert_box(s.after(s.l, m), v(130.0, 0.0, 20.0), v(180.0, 20.0, 50.0));
}

/// Gemessen: Ecke auf (140, 0, 60), Welt-Z zeigt danach nach +Y.
#[test]
fn row_12_l_corner_on_z2_circle() {
    let s = bodies();
    let m = aligned(s.l_corner(), s.circle(s.z2, v(140.0, 0.0, 60.0)), false, 0);
    let matrix = s.matrix(&m);
    assert_at(
        matrix.transform_point3(v(180.0, 0.0, 20.0)),
        v(140.0, 0.0, 60.0),
    );
    assert_at(matrix.transform_vector3(DVec3::Z), DVec3::Y);
    // Gerechnet: die Box.
    assert_box(s.after(s.l, m), v(90.0, -20.0, 30.0), v(140.0, 0.0, 60.0));
}

#[test]
fn row_13_z_circle_on_l_edge() {
    let s = bodies();
    let m = s.matrix(&aligned(
        s.circle(s.z, v(20.0, 80.0, 30.0)),
        s.l_edge(),
        false,
        0,
    ));
    assert_at(m.transform_point3(v(20.0, 80.0, 30.0)), v(20.0, 0.0, 20.0));
    assert_at(m.transform_vector3(DVec3::Z), DVec3::X);
}

#[test]
fn row_14_z2_circle_on_a_top() {
    let s = bodies();
    let from = s.circle(s.z2, v(140.0, 0.0, 60.0));
    let m = s.matrix(&aligned(from, s.face(s.a, DVec3::Z), false, 0));
    assert_at(m.transform_point3(v(140.0, 0.0, 60.0)), v(140.0, 0.0, 20.0));
    assert_at(m.transform_vector3(DVec3::Y), DVec3::Z);
}

/// Gemessen: Die Kante läuft parallel zu Z durch (0, 0).
#[test]
fn row_15_l_edge_on_a_corner() {
    let s = bodies();
    let m = aligned(s.l_edge(), s.corner(s.a, v(0.0, 0.0, 20.0)), false, 0);
    let matrix = s.matrix(&m);
    for x in [130.0, 180.0] {
        let end = matrix.transform_point3(v(x, 0.0, 20.0));
        assert_at(v(end.x, end.y, 0.0), DVec3::ZERO);
    }
    // Gerechnet: die Box, also auch die Höhe und welches Ende oben liegt.
    assert_box(s.after(s.l, m), v(0.0, 0.0, -5.0), v(20.0, 30.0, 45.0));
}

#[test]
fn row_16_l_top_on_b_corner() {
    let s = bodies();
    let m = aligned(
        s.face(s.l, DVec3::Z),
        s.corner(s.b, v(80.0, 0.0, 50.0)),
        false,
        0,
    );
    assert_box(s.after(s.l, m), v(130.0, 0.0, 30.0), v(180.0, 30.0, 50.0));
}

// ---- Umkehren, Winkel, Sonderfälle --------------------------------------------------------

/// Lage mit der Achse `z`; X nach F8.
fn frame(kind: AlignKind, origin: DVec3, z: DVec3) -> AlignFrame {
    AlignFrame::new(origin, z, kind, &Tolerance::default()).unwrap()
}

#[test]
fn the_x_direction_is_world_x_or_z() {
    let x = |z| frame(AlignKind::Plane, DVec3::ZERO, z).x;
    assert_at(x(DVec3::Z), DVec3::X);
    assert_at(x(-DVec3::Y), DVec3::X);
    assert_at(x(DVec3::X), DVec3::Z);
    assert_at(x(-DVec3::X), DVec3::Z);
    assert_at(x(v(1.0, 0.0, 1.0)), v(1.0, 0.0, -1.0).normalize());
    // Fast genau X: weiter ein rechtwinkliger Einheitsvektor.
    for tilt in [1e-15, 1e-10, 1e-8, 1e-5] {
        let f = frame(AlignKind::Plane, DVec3::ZERO, v(1.0, tilt, 0.0));
        assert!(
            (f.x.length() - 1.0).abs() < 1e-12 && f.x.dot(f.z).abs() < 1e-12,
            "{tilt}"
        );
    }
    let tol = Tolerance::default();
    for z in [DVec3::ZERO, DVec3::NAN, DVec3::INFINITY] {
        assert!(AlignFrame::new(DVec3::ZERO, z, AlignKind::Line, &tol).is_err());
    }
    assert!(AlignFrame::new(DVec3::NAN, DVec3::Z, AlignKind::Line, &tol).is_err());
}

#[test]
fn flip_turns_about_x() {
    let from = frame(AlignKind::Point, v(1.0, 2.0, 3.0), DVec3::Z);
    let to = frame(AlignKind::Point, v(5.0, 5.0, 5.0), DVec3::Z);
    let m = align_matrix(&from, &to, true, 0);
    assert_at(m.transform_point3(from.origin), to.origin);
    assert_at(m.transform_vector3(DVec3::X), DVec3::X);
    assert_at(m.transform_vector3(DVec3::Y), -DVec3::Y);
    assert_at(m.transform_vector3(DVec3::Z), -DVec3::Z);
}

#[test]
fn each_click_turns_minus_ninety_degrees() {
    for kind in [AlignKind::Point, AlignKind::Snap] {
        let from = frame(kind, v(1.0, 2.0, 3.0), DVec3::Z);
        let to = frame(kind, v(5.0, 5.0, 5.0), DVec3::Z);
        let want = [DVec3::X, -DVec3::Y, -DVec3::X, DVec3::Y];
        for turns in 0..=u8::MAX {
            let m = align_matrix(&from, &to, false, turns);
            assert_at(m.transform_vector3(DVec3::X), want[usize::from(turns % 4)]);
            assert_at(m.transform_vector3(DVec3::Z), DVec3::Z);
            assert_at(m.transform_point3(from.origin), to.origin);
        }
    }
}

#[test]
fn the_angle_exists_only_for_equal_points() {
    use AlignKind::{Axis, Circle, Line, Plane, Point, Snap};
    let all = [Point, Line, Plane, Circle, Axis, Snap];
    for a in all {
        for b in all {
            let want = a == b && matches!(a, Point | Snap);
            assert_eq!(angle_allowed(a, b), want, "{a:?} {b:?}");
            // Ohne „Winkel“ zählt eine gespeicherte Zahl nicht.
            let from = frame(a, v(1.0, 2.0, 3.0), DVec3::Y);
            let to = frame(b, v(4.0, 4.0, 4.0), DVec3::Z);
            let same = align_matrix(&from, &to, false, 1)
                .abs_diff_eq(align_matrix(&from, &to, false, 0), 1e-9);
            assert_eq!(same, !want, "{a:?} {b:?}");
        }
    }
}

#[test]
fn opposite_axes_turn_about_x() {
    // Quer zu Z und Y liegt Welt-X, quer zu X liegt Welt-Z.
    for (z, x) in [
        (DVec3::Z, DVec3::X),
        (DVec3::Y, DVec3::X),
        (DVec3::X, DVec3::Z),
    ] {
        let from = frame(AlignKind::Plane, v(1.0, 2.0, 3.0), z);
        let to = frame(AlignKind::Plane, v(1.0, 2.0, 3.0), -z);
        let m = align_matrix(&from, &to, false, 0);
        assert_at(m.transform_vector3(z), -z);
        assert_at(m.transform_vector3(x), x);
        // Umgekehrt steht der Körper wieder wie vorher.
        assert!(align_matrix(&from, &to, true, 0).abs_diff_eq(DMat4::IDENTITY, 1e-9));
    }
}

#[test]
fn snap_on_snap_also_aligns_x() {
    let from = frame(AlignKind::Snap, v(1.0, 2.0, 3.0), DVec3::X);
    let to = frame(AlignKind::Snap, v(9.0, 8.0, 7.0), DVec3::Y);
    let m = align_matrix(&from, &to, false, 0);
    assert_at(m.transform_point3(from.origin), to.origin);
    assert_at(m.transform_vector3(from.z), to.z);
    assert_at(m.transform_vector3(from.x), to.x);
}

/// Alle Paare, auch entartete Achsen und zusammenfallende Punkte: endlich, starr, Achsen
/// gleichgerichtet (umgekehrt: gegensinnig).
#[test]
fn every_pair_is_rigid() {
    use AlignKind::{Axis, Circle, Line, Plane, Point, Snap};
    let kinds = [Point, Line, Plane, Circle, Axis, Snap];
    let axes = [
        DVec3::X,
        -DVec3::X,
        DVec3::Y,
        DVec3::Z,
        -DVec3::Z,
        v(1.0, 2.0, -3.0),
        v(-1.0, -2.0, 3.0),
        v(1.0, 1e-9, 0.0),
        v(-1.0, 1e-7, 1e-7),
        v(-1.0, 1e-10, 0.0),
    ];
    for a in kinds {
        for b in kinds {
            for za in axes {
                for zb in axes {
                    for (flip, turns) in [(false, 0), (true, 0), (false, 3), (true, 7)] {
                        for target in [v(1.0, 2.0, 3.0), v(-40.0, 7.0, 0.5)] {
                            let from = frame(a, v(1.0, 2.0, 3.0), za);
                            let to = frame(b, target, zb);
                            let m = align_matrix(&from, &to, flip, turns);
                            assert!(m.is_finite(), "{a:?} {b:?} {za} {zb}");
                            let r = DMat3::from_mat4(m);
                            let unit = r.transpose() * r;
                            assert!(unit.abs_diff_eq(DMat3::IDENTITY, 1e-9));
                            assert!((r.determinant() - 1.0).abs() < 1e-9);
                            let want = if flip { -to.z } else { to.z };
                            assert_at(r * from.z, want);
                        }
                    }
                }
            }
        }
    }
}

// ---- Schritt in der Zeitleiste ------------------------------------------------------------

#[test]
fn it_follows_the_target() {
    let mut s = bodies();
    let m = aligned(s.middle(s.l, DVec3::Z), s.middle(s.a, DVec3::Z), false, 0);
    let l = s.l;
    let id = s.align(l, m);
    assert_box(s.box_of(body(id)), v(-5.0, 0.0, 0.0), v(45.0, 30.0, 20.0));
    // A wird 5 mm höher: L wandert mit.
    let taller = FeatureKind::Box {
        size: v(40.0, 30.0, 25.0),
        origin: DVec3::ZERO,
    };
    s.d.update(s.a.feature, |k| *k = taller).unwrap();
    assert_box(s.box_of(body(id)), v(-5.0, 0.0, 5.0), v(45.0, 30.0, 25.0));
}

/// „Nach“ am bewegten Körper würde sich mitbewegen, „Von“ gehört zum bewegten Körper.
#[test]
fn both_sides_must_lie_on_the_right_body() {
    let mut s = bodies();
    let (a, l) = (s.a, s.l);
    let own = aligned(s.l_corner(), s.face(l, DVec3::Z), false, 0);
    assert_eq!(
        s.rejects(l, own),
        Some(invalid(tr!("align-error-to-same-body")))
    );
    for from in [s.face(a, DVec3::Z), AlignRef::Point(PointRef::Origin)] {
        let other = aligned(from, s.face(s.b, DVec3::Z), false, 0);
        assert_eq!(
            s.rejects(l, other),
            Some(invalid(tr!("align-error-from-other-body")))
        );
    }
    // Der Ursprung gehört zu keinem Körper und ist als Ziel erlaubt.
    let to_origin = aligned(s.l_corner(), AlignRef::Point(PointRef::Origin), false, 0);
    let id = s.align(l, to_origin);
    assert_box(s.box_of(body(id)), v(-50.0, 0.0, -20.0), v(0.0, 30.0, 0.0));
}

/// Dieselbe Kante behält ihre Richtung: beim Neurechnen ohne Änderung, nach dem Laden und bei
/// anderer Höhe des Ziels; auch an einem Booleschen Ergebnis.
#[test]
fn an_edge_keeps_its_direction() {
    let mut s = bodies();
    let plate = add_box(&mut s.d, "Platte", v(0.0, -90.0, 0.0), v(50.0, 30.0, 20.0));
    let notch = add_box(&mut s.d, "Kerbe", v(20.0, -75.0, -5.0), v(40.0, 25.0, 80.0));
    let cut = FeatureKind::Boolean {
        target: plate,
        tool: notch,
        op: BoolOp::Difference,
    };
    let cut = body(s.d.add_feature("Schnitt", cut).unwrap());
    let tol = Tolerance::default();
    let block = add_box(&mut s.d, "Block", v(0.0, -190.0, 0.0), v(50.0, 30.0, 20.0));
    let drill = FeatureKind::Cylinder {
        radius: 6.0,
        height: 80.0,
        origin: v(20.0, -175.0, -5.0),
    };
    let drill = body(s.d.add_feature("Bohrer", drill).unwrap());
    let hole = FeatureKind::Boolean {
        target: block,
        tool: drill,
        op: BoolOp::Difference,
    };
    let hole = body(s.d.add_feature("Loch", hole).unwrap());
    // Alle Kanten mit ihrer Richtung am Anfang: gerade an A und am Schnitt, dazu Kreise am Zylinder
    // und am Loch.
    let (mut edges, mut circles) = (Vec::new(), 0);
    for r in [s.a, cut, s.z, hole] {
        let solid = s.solid(r);
        for (id, _) in solid.edges.iter() {
            let e = AlignRef::Edge(EdgeRef::from_edge(solid, id, &tol).unwrap());
            let f = align_frame(&s.d, &e, &[solid], &tol).unwrap();
            circles += usize::from(f.kind == AlignKind::Circle);
            edges.push((r, e, f.z));
        }
    }
    assert_eq!(circles, 4, "zwei am Zylinder, zwei am Loch");
    let same = |d: &Document, when: &str| {
        for (r, e, z) in &edges {
            let got = align_frame(d, e, &[d.body(*r).unwrap()], &tol).unwrap().z;
            assert!(got.distance(*z) < EPS, "{when}: {got}, erwartet {z}");
        }
    };
    let id = s.align(s.l, aligned(s.l_edge(), s.a_edge(), false, 0));
    let before = s.box_of(body(id));
    let end = s.d.features().len();
    s.d.set_marker(0).unwrap();
    s.d.set_marker(end).unwrap();
    same(&s.d, "neu gerechnet");
    assert_box(s.box_of(body(id)), before.0, before.1);
    let loaded = Document::from_snapshot(s.d.snapshot(), 0.05).unwrap();
    same(&loaded, "geladen");
    for height in [35.0, 5.0, 20.0] {
        for (f, lo, x) in [
            (s.a, DVec3::ZERO, 40.0),
            (plate, v(0.0, -90.0, 0.0), 50.0),
            (block, v(0.0, -190.0, 0.0), 50.0),
        ] {
            let kind = FeatureKind::Box {
                size: v(x, 30.0, height),
                origin: lo,
            };
            s.d.update(f.feature, |k| *k = kind).unwrap();
        }
        let taller = FeatureKind::Cylinder {
            radius: 10.0,
            height: height + 10.0,
            origin: v(20.0, 80.0, 0.0),
        };
        s.d.update(s.z.feature, |k| *k = taller).unwrap();
        same(&s.d, &format!("Höhe {height}"));
        // Die Kante des Ziels wird nur länger; der Körper bleibt, wo er war.
        assert_box(s.box_of(body(id)), before.0, before.1);
    }
}

#[test]
fn a_sphere_has_no_axis_to_align() {
    let mut s = bodies();
    let ball = FeatureKind::Sphere {
        radius: 5.0,
        origin: v(0.0, 200.0, 0.0),
    };
    let ball = body(s.d.add_feature("Kugel", ball).unwrap());
    let solid = s.solid(ball);
    let (id, _) = solid.faces.iter().next().unwrap();
    let face = FaceRef::from_face(solid, id, &Tolerance::default()).unwrap();
    let m = aligned(AlignRef::Face(face), s.face(s.a, DVec3::Z), false, 0);
    assert_eq!(
        s.rejects(ball, m),
        Some(invalid(tr!("align-error-face-kind")))
    );
}

/// Kegelflächen zählen wie Zylinder: Ursprung und Richtung der Achse.
#[test]
fn a_cone_uses_its_axis() {
    let mut s = bodies();
    let cone = FeatureKind::Cone {
        radius: 5.0,
        height: 10.0,
        origin: v(7.0, 200.0, 3.0),
    };
    let cone = body(s.d.add_feature("Kegel", cone).unwrap());
    let solid = s.solid(cone);
    let is_cone = |f: &Surface| matches!(f, Surface::Cone { .. });
    let (id, _) = solid
        .faces
        .iter()
        .find(|(_, f)| is_cone(&f.surface))
        .unwrap();
    let r = AlignRef::Face(FaceRef::from_face(solid, id, &Tolerance::default()).unwrap());
    let f = align_frame(&s.d, &r, &[solid], &Tolerance::default()).unwrap();
    assert_eq!(f.kind, AlignKind::Axis);
    assert_at(v(f.origin.x, f.origin.y, 0.0), v(7.0, 200.0, 0.0));
    assert_at(f.z.abs(), DVec3::Z);
}

/// Torus- und Freiformflächen, Ellipsen- und Freiformkanten: keine gemessene Regel, darum ein Fehler
/// mit Grund.
#[test]
fn geometry_without_a_rule_is_rejected() {
    let mut s = bodies();
    let AlignRef::Edge(rim) = s.circle(s.z, v(20.0, 80.0, 30.0)) else {
        panic!("kein Kreis")
    };
    let round = FeatureKind::Verrunden {
        body: s.z,
        edges: vec![rim],
        art: BlendArt::Rundung { radius: 2.0 },
        tangentenkette: true,
    };
    let round = body(s.d.add_feature("Rundung", round).unwrap());

    let mut sk = Sketch::new(Frame::WORLD, "Skizze2", Tolerance::default());
    let center = sk.add_point(0.0, 300.0).unwrap();
    sk.add_ellipse(center, DVec2::new(10.0, 0.0), 5.0).unwrap();
    let freeform = extrude_all(&mut s.d, sk, 20.0);

    // Schräger Schnitt durch einen Zylinder: Seine Kante ist eine Ellipse.
    let rod = FeatureKind::Cylinder {
        radius: 5.0,
        height: 40.0,
        origin: v(0.0, 400.0, 0.0),
    };
    let rod = body(s.d.add_feature("Stab", rod).unwrap());
    let half = v(-50.0, -50.0, 0.0);
    let knife = add_box(&mut s.d, "Messer", half, v(100.0, 100.0, 60.0));
    let tilt = Motion::Free {
        rotation: DQuat::from_rotation_x(0.5),
        translation: v(0.0, 400.0, 20.0),
    };
    let knife = body(s.d.add_feature("Kippen", moved(knife, tilt)).unwrap());
    let cut = FeatureKind::Boolean {
        target: rod,
        tool: knife,
        op: BoolOp::Difference,
    };
    let cut = body(s.d.add_feature("Schnitt", cut).unwrap());

    let tol = Tolerance::default();
    let face = |r: BodyRef, want: fn(&Surface) -> bool| {
        let solid = s.solid(r);
        let (id, _) = solid.faces.iter().find(|(_, f)| want(&f.surface)).unwrap();
        AlignRef::Face(FaceRef::from_face(solid, id, &tol).unwrap())
    };
    let edge = |r: BodyRef, want: fn(&Curve) -> bool| {
        let solid = s.solid(r);
        let (id, _) = solid.edges.iter().find(|(_, e)| want(&e.curve)).unwrap();
        AlignRef::Edge(EdgeRef::from_edge(solid, id, &tol).unwrap())
    };
    let (no_face, no_edge) = (tr!("align-error-face-kind"), tr!("align-error-edge-kind"));
    let cases = [
        (
            face(round, |f| matches!(f, Surface::Torus { .. })),
            &no_face,
        ),
        (face(freeform, |f| matches!(f, Surface::Nurbs(_))), &no_face),
        (edge(freeform, |c| matches!(c, Curve::Nurbs(_))), &no_edge),
        (edge(cut, |c| matches!(c, Curve::Ellipse { .. })), &no_edge),
    ];
    for (to, want) in cases {
        let m = aligned(s.l_corner(), to.clone(), false, 0);
        assert_eq!(s.rejects(s.l, m), Some(invalid(want.clone())), "{to:?}");
    }
}

/// Ändert das Ziel seine Profile, bleibt der Bezug an seinem Körper oder geht verloren; er springt
/// nie still auf die gleichnamige Fläche oder Kante des anderen Profils.
#[test]
fn a_changed_profile_never_moves_the_target() {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze2", Tolerance::default());
    for x in [0.0, 20.0] {
        let lo = DVec2::new(x, 300.0);
        sk.add_rectangle(lo, lo + DVec2::splat(10.0)).unwrap();
    }
    let refs = sk.profiles().refs;
    assert_eq!(refs.len(), 2);
    let pick = |which: &[usize]| ProfileSel::Refs(which.iter().map(|i| refs[*i].clone()).collect());
    let mut s = bodies();
    let target = extrude_all(&mut s.d, sk, 20.0);
    let change = |d: &mut Document, new: ProfileSel| {
        d.update(target.feature, |k| {
            if let FeatureKind::Extrude { profiles, .. } = k {
                *profiles = new;
            }
        })
        .unwrap();
    };
    change(&mut s.d, pick(&[0]));
    // Welches Profil zuerst kommt, legt die Skizze fest.
    let x = s.box_of(target).0.x;
    let (p, q) = (v(x + 10.0, 300.0, 0.0), v(x + 10.0, 300.0, 20.0));
    let targets = [
        s.face(target, DVec3::X),
        s.edge(target, p, q),
        s.corner(target, q),
        s.middle(target, DVec3::X),
    ];
    let lost_face = |r: &AlignRef| match r {
        AlignRef::Face(face) | AlignRef::Snap(SnapRef::Face { face, .. }) => {
            FeatureError::FaceNotFound {
                origin: face.origin,
                // Vorsatz eines verlorenen Bezugs (`DROPPED_PREFIX`).
                role: format!("∅{}", face.role),
            }
        }
        AlignRef::Edge(edge) | AlignRef::Point(PointRef::EdgeEnd { edge, .. }) => {
            FeatureError::EdgeNotFound {
                a: edge.a.role.clone(),
                b: edge.b.role.clone(),
            }
        }
        other => panic!("{other:?}"),
    };
    let lost = targets.each_ref().map(lost_face);
    let start = s.d.snapshot();
    for (i, to) in targets.into_iter().enumerate() {
        s.d.restore(start.clone()).unwrap();
        let id = s.align(s.l, aligned(s.l_corner(), to, false, 0));
        assert_eq!(s.error(id), None, "{i}");
        let before = s.box_of(body(id));
        for more in [&[0, 1][..], &[1, 0], &[0]] {
            change(&mut s.d, pick(more));
            assert_eq!(s.error(id), None, "{i} {more:?}");
            assert_box(s.box_of(body(id)), before.0, before.1);
        }
        change(&mut s.d, pick(&[1]));
        assert_eq!(s.error(id), Some(lost[i].to_string()), "{i}");
    }
}

/// Beide Seiten zählen als Bezüge; verschwindet das Ziel, meldet der Schritt es.
#[test]
fn a_lost_target_is_an_error() {
    let mut s = bodies();
    let (a, l) = (s.a, s.l);
    let corner = s.corner(a, v(40.0, 30.0, 20.0));
    let AlignRef::Point(PointRef::EdgeEnd { edge: target, .. }) = corner.clone() else {
        panic!("keine Ecke")
    };
    let m = aligned(s.l_corner(), corner, false, 0);
    assert!(m.dependencies().contains(&a.feature));
    let id = s.align(l, m);
    assert!(s.d.dependents(a.feature).contains(&id));
    let at = s.d.features().iter().position(|f| f.id == id).unwrap();
    s.d.set_marker(at).unwrap();
    s.d.add_feature("Entfernen", FeatureKind::RemoveBody { body: a })
        .unwrap();
    s.d.set_marker(s.d.features().len()).unwrap();
    let lost = FeatureError::EdgeNotFound {
        a: target.a.role,
        b: target.b.role,
    };
    assert_eq!(s.error(id), Some(lost.to_string()));
}

/// Ändern an derselben Stelle, auch nach einem ungültigen „Nach“.
#[test]
fn an_align_step_can_be_edited() {
    let mut s = bodies();
    let (l, b) = (s.l, s.b);
    let good = aligned(s.l_corner(), s.corner(s.a, v(0.0, 0.0, 20.0)), false, 0);
    let bad = aligned(s.l_corner(), s.face(l, DVec3::Z), false, 0);
    let other = aligned(s.l_corner(), s.corner(b, v(80.0, 0.0, 50.0)), false, 0);
    let id = s.align(l, good);
    let new = |motion| BodyMove {
        bodies: vec![l],
        motion,
    };
    // Wie bei den anderen Bewegungen steht der Fehler am Schritt, und er bleibt änderbar.
    s.d.edit_move(id, new(bad), Formulas::new(), &[]).unwrap();
    assert_eq!(s.error(id), Some(invalid(tr!("align-error-to-same-body"))));
    s.d.edit_move(id, new(other), Formulas::new(), &[]).unwrap();
    assert_box(s.box_of(body(id)), v(30.0, 0.0, 30.0), v(80.0, 30.0, 50.0));
}
