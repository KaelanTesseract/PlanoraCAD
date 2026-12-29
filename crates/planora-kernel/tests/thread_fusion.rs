//! Modellierte Gewinde neben anderen Flächen (Restpunkte 6a). Sollwerte: in Fusion gemessen
//! (Messung vom 28.12.2026), soweit nicht anders vermerkt.

mod face_common;
mod shell_common;
mod thread_common;

use face_common::*;
use planora_kernel::thread_form::{ThreadCut, ThreadForm, ThreadFormError, insert_thread};
use planora_kernel::*;
use planora_math::{DVec2, DVec3, Frame, Tolerance};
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
