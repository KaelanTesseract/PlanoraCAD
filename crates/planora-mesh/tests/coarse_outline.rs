//! Umrisse mit spitzen Ecken bei grober Sehne: Die Sehnenzüge zweier Kanten schneiden sich, obwohl
//! die Kurven es nicht tun. Betroffen waren Gewinde, die an einer Fase oder mitten auf der Wand enden
//! (Sichel zwischen Wandkreis und Gang), und jede andere schmale Sichel.

use planora_kernel::thread_form::{ThreadCut, ThreadForm, insert_thread};
use planora_kernel::*;
use planora_math::{DMat4, DVec2, DVec3, Frame, PI, Tolerance};
use planora_mesh::{
    Discretizer, Mesh, MeshError, TessellationOptions, check_face_boundaries, is_watertight,
    mass_properties, tessellate, tessellate_face,
};

pub(crate) const M3: [f64; 4] = [1.4635, 1.1775, 1.30875, 0.5];
pub(crate) const M5: [f64; 4] = [2.4505, 1.9945, 2.20425, 0.8];
pub(crate) const M10: [f64; 4] = [4.925, 4.0705, 4.464, 1.5];
pub(crate) const M24: [f64; 4] = [11.7635, 10.0535, 10.8415, 3.0];
pub(crate) const M64: [f64; 4] = [31.81, 28.3, 29.9, 6.0];
pub(crate) const M3_INNER: [f64; 4] = [1.2645, 1.543, 1.3625, 0.5];
pub(crate) const M10_INNER: [f64; 4] = [4.263, 5.099, 4.558, 1.5];
pub(crate) const M64_INNER: [f64; 4] = [28.6, 32.2, 30.1, 6.0];

fn kernel() -> AnalyticKernel {
    AnalyticKernel::default()
}

pub(crate) fn mesh(s: &Solid, chord: f64) -> Result<Mesh, MeshError> {
    let options = TessellationOptions {
        chord_tolerance: chord,
    };
    tessellate(s, &options)
}

fn extruded(outer: ProfileLoop, z: f64, h: f64) -> Solid {
    let frame = Frame {
        origin: DVec3::new(0.0, 0.0, z),
        ..Frame::WORLD
    };
    let profile = Profile {
        outer,
        holes: vec![],
    };
    kernel().extrude(&profile, &frame, h).unwrap()
}

fn slot(lo: DVec2, hi: DVec2, z: f64, h: f64) -> Solid {
    extruded(ProfileLoop::rectangle(lo, hi), z, h)
}

fn minus(a: &Solid, b: &Solid) -> Solid {
    kernel().boolean(a, b, BoolOp::Difference).unwrap()
}

/// Drehkörper um Z durch die Punkte (Radius, Höhe).
fn turned(points: &[(f64, f64)]) -> Solid {
    let p = |&(r, z): &(f64, f64)| DVec2::new(r, z);
    let chain = ProfileLoop {
        start: p(&points[0]),
        segments: points[1..]
            .iter()
            .map(|q| Segment::Line { to: p(q) })
            .collect(),
    };
    revolve(&chain, &Frame::WORLD, &Tolerance::default()).unwrap()
}

fn form([crest, root, flank, pitch]: [f64; 4], right_handed: bool) -> ThreadForm {
    ThreadForm {
        crest,
        root,
        flank,
        pitch,
        half_angle: PI / 6.0,
        right_handed,
    }
}

/// Setzt das Gewinde von `start` bis `end` in die Wand mit dem Radius der Spitze ein.
fn threaded(s: &Solid, form: ThreadForm, start: f64, end: f64) -> Solid {
    let (wall, _) = s
        .faces
        .iter()
        .find(|(_, f)| {
            matches!(f.surface, Surface::Cylinder { radius, .. } if (radius - form.crest).abs() < 1e-9)
        })
        .unwrap();
    let cut = ThreadCut { form, start, end };
    insert_thread(s, wall, &cut, &Tolerance::default(), None).unwrap()
}

/// Bolzen mit Fasen an beiden Enden, das Gewinde reicht über die ganze Wand.
pub(crate) fn chamfered_bolt(size: [f64; 4], turns: f64, right_handed: bool) -> Solid {
    let [r, _, _, p] = size;
    let (c, h) = (0.6 * p, turns * p);
    let blank = turned(&[
        (0.0, 0.0),
        (r - c, 0.0),
        (r, c),
        (r, c + h),
        (r - c, h + 2.0 * c),
        (0.0, h + 2.0 * c),
    ]);
    threaded(&blank, form(size, right_handed), 0.0, h)
}

/// Glatter Bolzen, das Gewinde endet mitten auf der Wand.
pub(crate) fn partly_threaded_bolt(size: [f64; 4], right_handed: bool) -> Solid {
    let [r, _, _, p] = size;
    let blank = kernel().make_cylinder(r, 4.37 * p).unwrap();
    threaded(&blank, form(size, right_handed), 0.0, 3.07 * p)
}

/// Platte mit gesenktem Gewindeloch, das Gewinde endet mitten im Loch.
pub(crate) fn nut(size: [f64; 4], right_handed: bool) -> Solid {
    let [r, root, _, p] = size;
    let (c, h) = (0.6 * p, 4.0 * p);
    let bore = turned(&[
        (0.0, -1.0),
        (r + c, -1.0),
        (r + c, 0.0),
        (r, c),
        (r, h + 1.0),
        (0.0, h + 1.0),
    ]);
    let block = slot(DVec2::splat(-2.0 * root), DVec2::splat(2.0 * root), 0.0, h);
    threaded(
        &minus(&block, &bore),
        form(size, right_handed),
        0.0,
        2.7 * p,
    )
}

/// Die Dreiecke jeder ebenen Fläche bedecken genau ihren Umriss: keine Überlappung, keine Lücke.
fn assert_flat_faces_covered_once(s: &Solid, m: &Mesh, what: &str) {
    for range in &m.face_ranges {
        let face = &s.faces[range.face];
        let Surface::Plane { frame } = &face.surface else {
            continue;
        };
        let mut outline = DVec3::ZERO;
        for he in std::iter::once(&face.outer)
            .chain(&face.inner)
            .flat_map(|l| &l.half_edges)
        {
            let sense = if he.forward { 0.5 } else { -0.5 };
            for w in m.line(he.edge).unwrap().points.windows(2) {
                outline += sense * (w[0] - frame.origin).cross(w[1] - frame.origin);
            }
        }
        let first = range.first_index as usize;
        let p = |i: u32| m.positions[i as usize];
        let covered: f64 = m.indices[first..first + range.index_count as usize]
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| 0.5 * (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0])).length())
            .sum();
        let sense = if face.same_sense { 1.0 } else { -1.0 };
        let outline = sense * outline.dot(frame.z);
        assert!(
            (covered - outline).abs() <= 1e-6 * (1.0 + outline),
            "{what}, Fläche {}: Dreiecke {covered}, Umriss {outline}",
            range.face.index()
        );
    }
}

fn surface_area(m: &Mesh) -> f64 {
    let p = |i: u32| m.positions[i as usize];
    m.indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| 0.5 * (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0])).length())
        .sum()
}

/// Netz bei jeder Sehne geschlossen, ohne Überlappung und im Volumen so genau, wie die Sehne erlaubt.
fn assert_meshes(s: &Solid, chords: &[f64], what: &str) {
    let fine = mesh(s, 0.01).unwrap();
    let (volume, area) = (mass_properties(&fine).volume, surface_area(&fine));
    for &chord in chords {
        let what = format!("{what}, Sehne {chord}");
        let m = mesh(s, chord).unwrap_or_else(|e| panic!("{what}: {e}"));
        assert!(is_watertight(&m, 1e-6), "{what}: nicht dicht");
        check_face_boundaries(s, &m).unwrap_or_else(|e| panic!("{what}: {e}"));
        assert_flat_faces_covered_once(s, &m, &what);
        let off = (mass_properties(&m).volume - volume).abs();
        assert!(
            off <= chord * area,
            "{what}: Volumen weicht um {off} ab, erlaubt {}",
            chord * area
        );
    }
}

/// Sichel ohne Gewinde: außen ein Bogen um den Ursprung (Radius 10, ±`half`), innen ein Bogen durch
/// dieselben Enden, dessen Tangente dort um `angle` steiler steht.
fn crescent(half: f64, angle: f64) -> Solid {
    let (sin, cos) = half.sin_cos();
    let inner_half = half - angle;
    let r = 10.0 * sin / inner_half.sin();
    let center = DVec2::new(10.0 * cos - r * inner_half.cos(), 0.0);
    let outline = ProfileLoop {
        start: DVec2::new(10.0 * cos, -10.0 * sin),
        segments: vec![
            Segment::Arc {
                center: DVec2::ZERO,
                sweep: 2.0 * half,
            },
            Segment::Arc {
                center,
                sweep: -2.0 * inner_half,
            },
        ],
    };
    extruded(outline, 0.0, 2.0)
}

#[test]
fn narrow_crescent_without_a_thread() {
    for half in [0.2, 0.9, 1.4, 2.0, 2.9] {
        for angle in [0.05, 0.02, 0.002] {
            let what = format!("Sichel {half}, Winkel {angle}");
            assert_meshes(&crescent(half, angle), &[0.05, 0.1, 0.2, 0.5], &what);
        }
    }
}

#[test]
fn smooth_bolts_m3_and_m5() {
    for (name, size) in [("M3", M3), ("M5", M5)] {
        for right in [true, false] {
            let what = format!("{name}, rechts {right}");
            let chords = [0.05, 0.1, 0.2, 0.5];
            assert_meshes(&chamfered_bolt(size, 3.7, right), &chords, &what);
            assert_meshes(&partly_threaded_bolt(size, right), &chords, &what);
        }
    }
}

#[test]
fn smooth_bolts_m10_and_m64() {
    assert_meshes(&chamfered_bolt(M10, 3.3, true), &[0.1, 0.5, 1.0], "M10");
    assert_meshes(&partly_threaded_bolt(M10, false), &[0.1, 0.5], "M10 links");
    assert_meshes(&chamfered_bolt(M64, 2.3, true), &[0.5, 2.0], "M64");
}

#[test]
fn nuts_stay_closed() {
    for (name, size) in [("M3", M3_INNER), ("M10", M10_INNER), ("M64", M64_INNER)] {
        for right in [true, false] {
            let what = format!("Mutter {name}, rechts {right}");
            assert_meshes(&nut(size, right), &[0.1, 0.5], &what);
        }
    }
}

/// Bolzen mit Querloch und mit Längsnut (wie in der Zufallsprobe), bei der Sehne der Anzeige.
/// Bolzen M3 mit Querloch und mit Längsnut, rechts und links.
pub(crate) fn bolts_with_cutouts() -> Vec<(String, Solid)> {
    let size @ [r, _, _, p] = M3;
    let h = 4.0 * p;
    let blank = kernel().make_cylinder(r, h + 1.2 * p).unwrap();
    let place = DMat4::from_rotation_z(0.4)
        * DMat4::from_translation(DVec3::new(0.0, 0.1, 0.5 * h))
        * DMat4::from_rotation_y(0.5 * PI)
        * DMat4::from_translation(DVec3::new(0.0, 0.0, -10.0));
    let drill = kernel().make_cylinder(0.3, 20.0).unwrap();
    let drilled = minus(&blank, &kernel().transform(&drill, &place).unwrap());
    let grooved = minus(
        &blank,
        &slot(DVec2::new(1.0, -0.3), DVec2::new(5.0, 0.3), -1.0, 9.0),
    );
    let mut bolts = Vec::new();
    for right in [true, false] {
        for (name, blank) in [("Querloch", &drilled), ("Nut", &grooved)] {
            let bolt = threaded(blank, form(size, right), 0.0, h);
            bolts.push((format!("{name}, rechts {right}"), bolt));
        }
    }
    bolts
}

#[test]
fn bolts_with_cutouts_stay_closed() {
    for (what, bolt) in bolts_with_cutouts() {
        assert_meshes(&bolt, &[0.05, 0.1, 0.5], &what);
    }
}

/// Bolzen mit Querloch, dessen Lage und Größe mit `i` wandert.
pub(crate) fn cross_drilled(size: [f64; 4], i: u32) -> Solid {
    let [r, _, _, p] = size;
    let (h, x) = (4.0 * p, f64::from(i));
    let blank = kernel().make_cylinder(r, h + 1.2 * p).unwrap();
    let place = DMat4::from_rotation_z(0.4 + 0.7 * x)
        * DMat4::from_translation(DVec3::new(
            0.0,
            0.1 * r * (1.3 * x).sin(),
            (0.5 + 0.03 * x) * h,
        ))
        * DMat4::from_rotation_y(0.5 * PI)
        * DMat4::from_translation(DVec3::new(0.0, 0.0, -5.0 * r));
    let bore = r * (0.12 + 0.05 * f64::from(i % 5));
    let drill = kernel().make_cylinder(bore, 10.0 * r).unwrap();
    let drilled = minus(&blank, &kernel().transform(&drill, &place).unwrap());
    threaded(&drilled, form(size, i.is_multiple_of(2)), 0.0, h)
}

/// Bolzen M3 mit einem Querloch, das erst nach dem Gewinde gebohrt ist und die Gänge schräg streift.
pub(crate) fn drilled_after_the_thread() -> Solid {
    let [r, _, _, p] = M3;
    let (h, x) = (4.0 * p, 33.0);
    let blank = kernel().make_cylinder(r, h + 1.2 * p).unwrap();
    let bolt = threaded(&blank, form(M3, false), 0.0, h);
    let place = DMat4::from_rotation_z(0.4 + 0.7 * x)
        * DMat4::from_translation(DVec3::new(
            0.0,
            0.1 * r * (1.3 * x).sin(),
            (0.3 + 0.013 * x) * h,
        ))
        * DMat4::from_rotation_y(0.5 * PI)
        * DMat4::from_translation(DVec3::new(0.0, 0.0, -5.0 * r));
    let drill = kernel().make_cylinder(0.27 * r, 10.0 * r).unwrap();
    minus(&bolt, &kernel().transform(&drill, &place).unwrap())
}

/// Eine kleine Nase in einem Sackloch: Der Bogen auf ihrer Stirn ist bei jeder üblichen Sehne ein
/// einziger Abschnitt und liegt auf seiner geraden Gegenseite. Das wird getrennt, auch wenn daneben der
/// Bohrgrund mit seiner Naht bis zur Spitze läuft.
#[test]
fn a_small_nose_above_a_drill_tip() {
    let c = 4.0;
    let bore = turned(&[(0.0, -0.6 * c), (c, 0.0), (c, 9.0), (0.0, 9.0)]);
    let block = slot(DVec2::splat(-8.0), DVec2::splat(8.0), -8.0, 13.0);
    let nose = slot(DVec2::new(-0.3, 0.9995 * c), DVec2::new(0.3, 5.0), 0.6, 1.3);
    let s = kernel()
        .boolean(&minus(&block, &bore), &nose, BoolOp::Union)
        .unwrap();
    assert_meshes(&s, &[0.05, 0.1, 0.5], "Nase im Sackloch");
}

/// Vieleckige Scheibe mit dreieckigem Loch, dessen eine Kante genau auf eine Ecke der Scheibe zeigt:
/// Das Dreieck aus den drei Punkten hat die Fläche 0. Das Vorzeichen kam aus der Rundung, und in
/// einigen Lagen war das Netz offen (so bei Muttern mit Abflachung).
#[test]
fn triangle_without_area_keeps_its_orientation() {
    let mut open = Vec::new();
    for i in 0..4000 {
        let x = f64::from(i);
        let outer: Vec<DVec2> = (0..24)
            .map(|k| 12.65 * DVec2::from_angle(0.0007 * x + PI / 12.0 * f64::from(k)))
            .collect();
        let corner = outer[i as usize % 24];
        let to = -corner
            .normalize()
            .rotate(DVec2::from_angle(0.9 * (0.37 * x).sin()));
        let near = 2.0 + 0.4 * (1.3 * x).sin();
        let points = [
            corner + near * to,
            corner + (near + 9.0) * to,
            corner + (near + 4.0) * to + 2.0 * to.perp(),
        ];
        let profile = Profile {
            outer: ProfileLoop::polygon(&outer).unwrap(),
            holes: vec![ProfileLoop::polygon(&points).unwrap()],
        };
        let Ok(s) = kernel().extrude(&profile, &Frame::WORLD, 1.0) else {
            continue; // Loch ragt über den Rand
        };
        if !is_watertight(&mesh(&s, 0.1).unwrap(), 1e-6) {
            open.push(i);
        }
    }
    assert!(open.is_empty(), "nicht dicht: {} {open:?}", open.len());
}

/// Sichel ohne Breite: Die inneren Bögen liegen genau auf den äußeren.
fn flat_crescent(half: f64) -> Solid {
    let mut s = crescent(half, 0.05);
    let arcs: Vec<(Id<Edge>, Edge, DVec3, DVec3)> = s
        .edges
        .iter()
        .filter(|(_, e)| matches!(e.curve, Curve::Circle { .. }))
        .map(|(id, e)| {
            let ends = (s.vertices[e.start].point, s.vertices[e.end].point);
            (id, e.clone(), ends.0, ends.1)
        })
        .collect();
    assert_eq!(arcs.len(), 4);
    let is_outer =
        |e: &Edge| matches!(e.curve, Curve::Circle { radius, .. } if (radius - 10.0).abs() < 1e-9);
    for (id, e, start, end) in arcs.iter().filter(|(_, e, ..)| !is_outer(e)) {
        let (_, outer, from, _) = arcs
            .iter()
            .find(|(_, o, a, b)| is_outer(o) && a.z == start.z && (a == start || b == start))
            .unwrap();
        assert!(from == start || from == end);
        let forward = from == start;
        s.edges[*id] = Edge {
            curve: outer.curve.clone(),
            t0: if forward { outer.t0 } else { outer.t1 },
            t1: if forward { outer.t1 } else { outer.t0 },
            ..e.clone()
        };
    }
    s
}

/// Liegen zwei Kanten wirklich aufeinander, hilft keine Teilung: Es bleibt beim Fehler, und der
/// Aufwand bis dahin ist begrenzt. Viele Maße, denn früher entschied die letzte Rundungsstelle, ob
/// stattdessen ein offenes Netz herauskam: bei 1,4 nur unter Linux, bei 1,5 auch unter Windows.
#[test]
fn coincident_edges_fail_after_bounded_work() {
    let mut meshed = Vec::new();
    for half in [0.2, 0.5, 0.9, 1.1, 1.3, 1.4, 1.5, 1.7, 2.0, 2.4, 2.9] {
        let s = flat_crescent(half);
        for chord in [0.05, 0.1, 0.2, 0.5] {
            let started = std::time::Instant::now();
            let result = mesh(&s, chord);
            let took = started.elapsed();
            assert!(took.as_secs() < 5, "{half}, Sehne {chord}: {took:?}");
            if !matches!(result, Err(MeshError::Triangulation(_))) {
                meshed.push((half, chord));
            }
        }
    }
    assert!(meshed.is_empty(), "kein Fehler bei {meshed:?}");
}

/// Berührt eine Bohrung den Mantel wirklich (Wanddicke 0), gelingt das Netz ebenso wie mit einer dünnen
/// Wand: Fusion erlaubt diese Bohrung (T-C11).
#[test]
fn a_bore_touching_the_wall_meshes() {
    for r in [2.0, 5.0, 11.0] {
        for turn in [0.123, 0.7, 2.0, 4.4] {
            for chord in [0.05, 0.1, 0.5] {
                let bored = |wall: f64| {
                    let center = (30.0 - r - wall) * DVec2::from_angle(turn);
                    let tool = extruded(ProfileLoop::circle(center, r), -1.0, 12.0);
                    let blank = kernel().make_cylinder(30.0, 10.0).unwrap();
                    kernel().boolean(&blank, &tool, BoolOp::Difference)
                };
                let what = format!("r {r}, Richtung {turn}, Sehne {chord}");
                assert_meshes(&bored(0.0).unwrap(), &[chord], &what);
                assert_meshes(&bored(0.01).unwrap(), &[chord], &what);
            }
        }
    }
}

/// Eine einzeln vernetzte Fläche gelingt ebenso.
#[test]
fn single_faces_mesh_too() {
    let s = chamfered_bolt(M3, 3.7, true);
    let disc = Discretizer::new(&s, 0.5);
    for (id, _) in s.faces.iter() {
        let m = tessellate_face(&s, id, &disc).unwrap_or_else(|e| panic!("{e}"));
        assert_flat_faces_covered_once_alone(&s, id, &m);
    }
}

/// Wie [`assert_flat_faces_covered_once`] für das Netz einer einzelnen Fläche: Es nennt die Kanten nur
/// der Reihe nach.
fn assert_flat_faces_covered_once_alone(s: &Solid, id: Id<Face>, m: &Mesh) {
    let mut whole = m.clone();
    whole.edge_lines = s
        .edges
        .iter()
        .map(|(edge, _)| {
            m.edge_lines
                .iter()
                .find(|l| l.edge == edge)
                .cloned()
                .unwrap_or(planora_mesh::EdgeLine {
                    edge,
                    points: vec![],
                    faces: vec![],
                })
        })
        .collect();
    assert_flat_faces_covered_once(s, &whole, &format!("einzelne Fläche {}", id.index()));
}
