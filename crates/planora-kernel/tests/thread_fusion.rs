//! Modellierte Gewinde neben anderen Flächen (Restpunkte 6a). Sollwerte: in Fusion gemessen
//! (Messung vom 28.12.2026), soweit nicht anders vermerkt.

mod face_common;
mod shell_common;
mod thread_common;

use face_common::*;
use planora_kernel::face_ops::{Cutter, FaceCutter, split_faces};
use planora_kernel::thread_form::{ThreadCut, ThreadForm, ThreadFormError, insert_thread};
use planora_kernel::*;
use planora_math::{DMat4, DVec2, DVec3, Frame, PI, TAU, Tolerance};
use shell_common::*;
use thread_common::*;

const M6_INNER: [f64; 4] = [2.5175, 3.073464, 2.7125, 1.0];

fn put(s: &Solid, w: Id<Face>, f: ThreadForm, span: [f64; 2]) -> Result<Solid, ThreadFormError> {
    let cut = ThreadCut {
        form: f,
        start: span[0],
        end: span[1],
    };
    insert_thread(s, w, &cut, &Tolerance::default(), None)
}

fn full(s: &Solid, w: Id<Face>, f: ThreadForm) -> Result<Solid, ThreadFormError> {
    let whole = thread_form::whole_wall(s, w, &Tolerance::default()).unwrap();
    put(s, w, f, [0.0, whole.high - whole.low])
}

fn into_bore(d: f64) -> Solid {
    let b = extrude_at(rect(0.0, 0.0, 40.0, 40.0), 0.0, 30.0);
    let along = Frame::from_origin_normal(v3(20.0, -5.0, 15.0), DVec3::Y);
    let p = Profile {
        outer: ProfileLoop::circle(DVec2::ZERO, d / 2.0),
        holes: vec![],
    };
    let b = minus(&b, &k().extrude(&p, &along, 50.0).unwrap());
    minus(&b, &circle_at(20.0, 20.0, 2.5, 15.0, 20.0))
}

/// Ergebnis gegen Fusion: höchstens `gap` mm³ daneben, gültig und mit sauberem Netz.
#[track_caller]
fn like_fusion(what: &str, got: Result<Solid, ThreadFormError>, want: f64, gap: f64) -> Solid {
    let got = got.unwrap_or_else(|e| panic!("{what}: {e} ({e:?})"));
    assert_sound(&got, what);
    let v = volume(&got);
    assert!((v - want).abs() < gap, "{what}: {v} statt {want}");
    got
}

/// Flächeninhalte der Flächen mit dieser Rolle, aus dem Netz.
fn areas(s: &Solid, role: &str) -> Vec<f64> {
    let options = planora_mesh::TessellationOptions {
        chord_tolerance: 1e-4,
    };
    let mesh = planora_mesh::tessellate(s, &options).unwrap();
    let has_role = |id: Id<Face>| {
        let tag = s.faces[id].tag.as_ref();
        tag.is_some_and(|t| t.role == role)
    };
    let ranges = mesh.face_ranges.iter().filter(|r| has_role(r.face));
    ranges
        .map(|r| {
            let from = r.first_index as usize;
            let indices = &mesh.indices[from..from + r.index_count as usize];
            let p = |i: u32| mesh.positions[i as usize];
            let area = |t: &[u32; 3]| 0.5 * (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0])).length();
            indices.as_chunks::<3>().0.iter().map(area).sum()
        })
        .collect()
}

/// T-B9: Ein Gewindeloch mündet quer in eine Bohrung, auch eine engere als der Grund des Gewindes. Der
/// Gang endet genau in der Höhe, in der die Wand endet, an zwei ebenen Flächen. Nachgerechnet je nach
/// Startwinkel 46575,31 bis 46575,38, 46180,37 bis 46180,40 und 44616,15 bis 44616,20; Fusion rechnet
/// auch den Körper davor um bis zu 1 mm³ anders.
#[test]
fn a_tapped_hole_ends_where_its_wall_meets_the_bore() {
    for (d, want, exact) in [
        (6.0, 46575.228, [46575.31, 46575.38]),
        (7.0, 46180.360, [46180.36, 46180.41]),
        (10.0, 44616.219, [44616.14, 44616.21]),
    ] {
        let what = format!("Bohrung {d}");
        let s = into_bore(d);
        let got = full(&s, cylinder_r(&s, 2.5)[0], form(M6_INNER));
        let got = like_fusion(&what, got, want, 0.15);
        let v = volume(&got);
        assert!(v > exact[0] && v < exact[1], "{what}: {v}");
        let low = 15.0 + f64::sqrt(d * d / 4.0 - M6_INNER[0].powi(2));
        let ends = flat_ends(&got);
        assert_eq!(ends.len(), 2, "{what}: {ends:?}");
        assert!(ends.iter().all(|e| (e.0 - low).abs() < 1e-9 && e.1 == 1.0));
        for area in areas(&got, "gewinde:ende") {
            assert!((area - 0.294).abs() < 5e-4, "{what}: Endfläche {area}");
        }
    }
}

/// T-B11: Durchgangsloch in einer gestreckten Kugel, gerade und schräg austretend. Der Gang reicht bis
/// zur äußersten Stelle der Wand. Schräg hängt das Volumen an der Nutlage: 38171,74 bis 38175,62,
/// Fusion 38174,824 bei einer Bezugsrichtung, die nicht festgehalten ist. Verglichen wird deshalb mit
/// der Nachrechnung für die Nutmitte auf −Y.
#[test]
fn a_tapped_hole_leaves_through_a_free_face() {
    for (x, want, gap) in [(0.0, 38095.080, 0.15), (8.0, 38173.044, 0.02)] {
        let s = minus(&ellipsoid(), &circle_at(x, 0.0, 4.25, -30.0, 60.0));
        let got = full(&s, cylinder_r(&s, 4.25)[0], form(M10_INNER));
        like_fusion(&format!("Kugel {x}"), got, want, gap);
    }
}

/// Bolzen M10 mit einer Nase 3 x 4, die bis 8 mm neben die Achse reicht; `soft`: Hohlkehle 0,5.
fn nosed(r: f64, soft: bool) -> Solid {
    let q = union(
        &cylinder(r, 0.0, 30.0),
        &extrude_at(rect(0.0, -1.5, 8.0, 1.5), 20.0, 4.0),
    );
    if !soft {
        return q;
    }
    blend(&q, 0.5, false, |p| {
        (p.truncate().length() - r).abs() < 1e-6
            && p.x > 0.0
            && p.y.abs() < 1.5 + 1e-6
            && p.z > 19.9
            && p.z < 24.1
    })
}

fn slot(r: f64, gap: f64) -> ProfileLoop {
    let arc = |x: f64| Segment::Arc {
        center: DVec2::new(x, 0.0),
        sweep: PI,
    };
    let line = |x: f64, y: f64| Segment::Line {
        to: DVec2::new(x, y),
    };
    ProfileLoop {
        start: DVec2::new(0.0, -r),
        segments: vec![line(gap, -r), arc(gap), line(0.0, r), arc(0.0)],
    }
}

/// T-B12: Das Gewinde endet unter der Nase. Die Nase bleibt, auch wenn die Wand erst auf Maß kommt.
#[test]
fn a_thread_ends_below_a_nose() {
    for (r, soft, want) in [
        (4.984, false, 2129.553),
        (5.2, false, 2129.553),
        (4.984, true, 2130.079),
        (5.2, true, 2130.079),
    ] {
        let q = nosed(r, soft);
        let got = put(&q, cylinder_r(&q, r)[0], form(M10), [0.0, 15.0]);
        like_fusion(&format!("Nase {r} {soft}"), got, want, 0.03);
    }
}

/// T-B12: Über die ganze Länge laufen die Gänge unsichtbar unter der Nase durch.
#[test]
fn a_thread_runs_on_below_a_nose() {
    for (r, soft, want) in [(4.984, false, 1935.225), (5.2, true, 1935.751)] {
        let q = nosed(r, soft);
        let got = full(&q, cylinder_r(&q, r)[0], form(M10));
        like_fusion(&format!("Nase {r} {soft}"), got, want, 0.07);
    }
}

/// T-B12: Vierkantkopf, schmaler als das Gewinde (7) oder nur an den Ecken breiter (8).
#[test]
fn a_thread_reaches_a_narrow_head() {
    for (w, r, want) in [(8.0, 5.2, 1648.957), (7.0, 4.984, 1558.964)] {
        let h = w / 2.0;
        let head = extrude_at(rect(-h, -h, h, h), 20.0, 6.0);
        let q = union(&cylinder(r, 0.0, 20.0), &head);
        let got = full(&q, cylinder_r(&q, r)[0], form(M10));
        like_fusion(&format!("Kopf {w} {r}"), got, want, 0.02);
    }
}

/// T-C5: Wo die Wand glatt weiterläuft, wandert der ganze Umriss auf das Maß der Spitze.
#[test]
fn a_thread_on_a_slotted_bolt_and_a_rounded_edge() {
    let q = extrude_at(slot(5.0, 10.0), 0.0, 10.0);
    let got = full(&q, cylinder_r(&q, 5.0)[0], form(M10));
    like_fusion("Langbolzen", got, 1617.490, 0.02);
    let q = extrude_at(rect(0.0, 0.0, 20.0, 20.0), 0.0, 20.0);
    let q = blend(&q, 5.0, false, |p| p.x.abs() < 1e-9 && p.y.abs() < 1e-9);
    let got = full(&q, cylinder_r(&q, 5.0)[0], form(M10));
    like_fusion("Quaderkante", got, 7576.747, 0.25);
}

/// Dasselbe im Loch, nicht in Fusion gemessen: Was die Nut wegnimmt, hängt nicht davon ab, ob eine
/// Rippe durch das Loch geht.
#[test]
fn a_rib_in_a_tapped_hole_keeps_its_volume() {
    let r = M6_INNER[0];
    let block = extrude_at(rect(-10.0, -10.0, 10.0, 10.0), 0.0, 12.0);
    let plain = minus(&block, &circle_at(0.0, 0.0, r, -1.0, 14.0));
    let ribbed = union(&plain, &extrude_at(rect(1.0, -5.0, 1.8, 5.0), 4.0, 3.0));
    let threaded = full(&plain, cylinder_r(&plain, r)[0], form(M6_INNER)).unwrap();
    let want = volume(&ribbed) - volume(&plain) + volume(&threaded);
    let got = full(&ribbed, cylinder_r(&ribbed, r)[0], form(M6_INNER));
    like_fusion("Rippe", got, want, 1e-3);
}

/// T-C5: Am Langloch steht die Nut seitlich im Freien. Was sie wegnimmt, hängt hier davon ab, bei welchem
/// Winkel sie beginnt, und den hält die Messung nicht fest: Nachgerechnet sind es je nach Lage 13515,554
/// bis 13518,563 mm³ (Mittel 13517,145), bei unserer Lage (Nutmitte unten auf −Y) 13515,804 rechts und
/// 13518,406 links. Fusion liegt mit 13518,080 darin, mit beiden Gewinden bei 13459,686.
#[test]
fn a_thread_in_a_slot() {
    let q = minus(
        &extrude_at(rect(-20.0, -15.0, 30.0, 15.0), 0.0, 10.0),
        &extrude_at(slot(4.25, 10.0), -1.0, 12.0),
    );
    let wall = |s: &Solid, x: f64| {
        let near = |w: &Id<Face>| (s.faces[*w].surface.frame().origin.x - x).abs() < 1e-9;
        let r = [4.25, 4.263];
        let mut all = r.iter().flat_map(|r| cylinder_r(s, *r));
        all.find(near).unwrap()
    };
    for (first, want) in [(10.0, 13515.804), (0.0, 13518.406)] {
        let one = full(&q, wall(&q, first), form(M10_INNER));
        let one = like_fusion("Langloch", one, want, 0.005);
        assert!((volume(&one) - 13518.080).abs() < 2.6);
        let both = full(&one, wall(&one, 10.0 - first), form(M10_INNER));
        let both = like_fusion("beide", both, 13457.737, 0.01);
        assert!((volume(&both) - 13459.686).abs() < 2.0);
    }
}

/// Bolzen 30 lang mit `n` Nuten (3 breit, Grund bei Abstand 3), oben gefast, senkrechte Nutkanten mit
/// `soft` gerundet.
fn splined(n: usize, r: f64, soft: f64, chamfer: f64) -> Solid {
    let mut q = cylinder(r, 0.0, 30.0);
    if chamfer > 0.0 {
        q = blend(&q, chamfer, true, |p| (p.z - 30.0).abs() < 1e-9);
    }
    for i in 0..n {
        let turn = DMat4::from_axis_angle(DVec3::Z, i as f64 * TAU / n as f64);
        let groove = extrude_at(rect(3.0, -1.5, 9.0, 1.5), -1.0, 32.0);
        q = minus(&q, &moved(&groove, &turn));
    }
    if soft > 0.0 {
        q = blend(&q, soft, false, |p| {
            (p.truncate().length() - r).abs() < 1e-6 && p.z > 0.01 && p.z < 29.99 - chamfer + 1e-3
        });
    }
    q
}

/// T-C6: Nuten, scharf und gerundet, mit und ohne Fase. Je gerundeter Nut bleiben wir bis 0,36 mm³
/// darüber (bekannte Abweichung an gerundeten Kanten, 0,02 %).
#[test]
fn a_thread_across_grooves() {
    for (n, soft, chamfer, want) in [
        (1, 0.3, 0.0, 1771.737),
        (1, 0.0, 1.0, 1771.516),
        (3, 0.3, 0.0, 1520.430),
        (3, 0.3, 1.0, 1519.462),
    ] {
        let q = splined(n, 5.0, soft, chamfer);
        let got = full(&q, cylinder_r(&q, 5.0)[0], form(M10));
        let gap = if soft > 0.0 { 0.36 * n as f64 } else { 0.03 };
        like_fusion(&format!("{n} Nuten r{soft} f{chamfer}"), got, want, gap);
    }
}

/// T-C6: Sechs gerundete Nuten mit Fase brauchen viel mehr Arbeit als eine gewöhnliche Operation.
#[test]
fn a_thread_across_six_grooves() {
    let q = splined(6, 5.0, 0.3, 1.0);
    let got = full(&q, cylinder_r(&q, 5.0)[0], form(M10));
    like_fusion("6 Nuten", got, 1142.988, 6.0 * 0.36);
}

/// T-C6: Am zu dicken Bolzen wandert die Fase in voller Größe mit.
#[test]
fn a_chamfer_keeps_its_size_on_a_thick_bolt() {
    for (n, want) in [(0, 1899.824), (1, 1775.073)] {
        let q = splined(n, 5.4, 0.0, 0.6);
        let got = full(&q, cylinder_r(&q, 5.4)[0], form(M10));
        like_fusion(&format!("dick, {n} Nuten"), got, want, 0.07);
    }
}

/// T-C6: Eine geteilte Deckfläche bleibt geteilt.
#[test]
fn a_split_top_stays_split() {
    let q = cylinder(5.0, 0.0, 20.0);
    let tops = |s: &Solid| faces_where(s, |p, n| (p.z - 20.0).abs() < 1e-9 && n.z > 0.9);
    let through_axis = Frame {
        origin: DVec3::ZERO,
        x: DVec3::Z,
        y: DVec3::X,
        z: DVec3::Y,
    };
    let cutter = FaceCutter::Surface {
        cutter: Cutter::Plane(through_axis),
        extend: false,
    };
    let q = split_faces(&q, &tops(&q), &[cutter], &Tolerance::default(), None);
    let q = q.unwrap().solid;
    assert_eq!(tops(&q).len(), 2);
    let got = full(&q, cylinder_r(&q, 5.0)[0], form(M10));
    let got = like_fusion("geteilte Stirn", got, 1264.964, 0.01);
    assert_eq!(tops(&got).len(), 2);
}

/// T-C5: Rundung und Fase vor dem Gewinde, und eine Fase am freien Ende danach.
#[test]
fn chamfers_before_and_beside_the_thread() {
    let top = |p: DVec3| (p.z - 20.0).abs() < 1e-9;
    let plain = cylinder(5.0, 0.0, 20.0);
    let q = blend(&plain, 1.0, true, top);
    let got = full(&q, cylinder_r(&q, 5.0)[0], form(M10));
    like_fusion("erst Fase", got, 1263.469, 0.03);
    let part = put(&plain, cylinder_r(&plain, 5.0)[0], form(M10), [0.0, 12.0]).unwrap();
    like_fusion(
        "Fase am Rest",
        Ok(blend(&part, 1.0, true, top)),
        1354.150,
        0.02,
    );
}

/// T-B13: Feine Steigungen an großen Radien. Früher verfehlte die Punktsuche dort die Flanke. Die
/// angenäherte Schraubenfläche weicht bei jeder Steigung im Mittel um 1,5e-7 des Radius ab.
#[test]
fn very_fine_pitches_on_large_radii() {
    for (pitch, crest, side) in [(0.05, 100.0, -1.0), (0.1, 290.0, 1.0), (0.15, 395.0, -1.0)] {
        let f = form([
            crest,
            crest + side * 0.6 * pitch,
            crest + side * 0.325 * pitch,
            pitch,
        ]);
        let length = 7.5 * pitch;
        let q = if side < 0.0 {
            cylinder(crest, 0.0, length + 1.0)
        } else {
            let bore = cylinder(crest, -1.0, length + 3.0);
            minus(&cylinder(crest + 3.0, 0.0, length + 1.0), &bore)
        };
        let got = put(&q, cylinder_r(&q, crest)[0], f, [0.0, length]);
        let groove = side * length * (area(&f) - disc(crest));
        let what = format!("{pitch} an {crest}");
        like_fusion(
            &what,
            got,
            volume(&q) - groove,
            2e-7 * crest * TAU * crest * length,
        );
    }
}
