//! Lage über Kanten weitergeben (Kern-Tempo): Flächen eines Körpers, die der andere Körper nicht
//! einmal mit seinen Flächenquadern erreicht, liegen samt ihren gemeinsamen Kanten in derselben
//! Zusammenhangskomponente des Raums ohne den Rand des anderen Körpers. Ihre Lage ist darum
//! dieselbe; je Gruppe reicht eine Lagebestimmung.
//!
//! Warum das genau dasselbe Ergebnis gibt wie die Einzelbestimmung (Begründung im Detail an
//! [`shared_class_groups`]): Der Rand des anderen Körpers liegt in der Vereinigung seiner
//! (sicheren) Flächenquader. Trifft der Quader einer Fläche keinen davon, ist die ganze Fläche
//! samt Rand vom Rand des anderen Körpers getrennt. Hängen solche Flächen über Kanten zusammen,
//! liegt ihre Vereinigung in einer Komponente von „Raum ohne Rand des anderen Körpers“: überall
//! innen oder überall außen, nie „auf“. Die Einzelbestimmung jeder dieser Flächen (Innenpunkt,
//! dann Strahlen) liefert darum dieselbe Lage wie die des Vertreters.

use super::classify::Prefilter;
use super::compare::shortcuts;
use super::face_is_freeform;
use super::imprint::{FaceWork, overlaps};
use super::index::{Aabb, BoxIndex};
use super::seg::Seg;
use crate::topology::Solid;

#[cfg(test)]
thread_local! {
    /// Nur in Prüfungen: Weitergabe im laufenden Thread abschalten (Vergleich mit Einzelbestimmung
    /// bei sonst gleichen Abkürzungen).
    static AUS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Gruppen für die Flächen `works` von `solid` gegen den anderen Körper (`other_pre`), oder lauter
/// `None`: mit Freiformflächen in einem der beiden Körper (`freeform`) und ohne Abkürzungen
/// (alter Weg) immer, damit dort alles unverändert bleibt, auch die Zahl der NURBS-Auswertungen.
pub(super) fn class_groups(
    freeform: bool,
    solid: &Solid,
    works: &[FaceWork],
    other_pre: &Prefilter,
) -> Vec<Option<usize>> {
    #[cfg(test)]
    if AUS.with(std::cell::Cell::get) {
        return vec![None; works.len()];
    }
    if freeform || !shortcuts() {
        return vec![None; works.len()];
    }
    shared_class_groups(solid, works, other_pre.index(), other_pre.safe())
}

/// Trifft ein Quader aus `index` den Quader `b`? Genau wie [`overlaps`]; der Index liefert eine
/// Obermenge dieser Treffer. Nicht endliche Quader (auf beiden Seiten) gelten vorsichtshalber als
/// Treffer (`overlaps` wäre mit NaN falsch, ein solcher Quader umschließt aber nichts sicher).
fn meets_any(index: &BoxIndex, b: &Aabb, out: &mut Vec<usize>) -> bool {
    let finite = |b: &Aabb| b.0.is_finite() && b.1.is_finite();
    if !finite(b) {
        return true;
    }
    index.near_box(b, 0.0, out);
    out.iter().any(|&j| {
        let c = &index.boxes()[j];
        !finite(c) || overlaps(b, c)
    })
}

/// Kleinster Vertreter (Union-Find mit Pfadhalbierung).
fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// Gruppen von Flächen, deren Lage gleich ist: je Fläche der Index des Vertreters
/// (kleinster Index der Gruppe) oder `None`, wenn sie einzeln bestimmt wird.
///
/// Zwei Flächen kommen in eine Gruppe, wenn sie eine Kante teilen und
/// 1. beide keine Schnitte haben (`sections` leer) und nicht `far` sind (wie im Plan),
/// 2. der Quader der gemeinsamen Kante (`sound_box`) keinen Flächenquader des anderen Körpers
///    trifft (wie im Plan),
/// 3. es im anderen Körper keine unsichere Fläche gibt (Freiform: ihr Quader umschließt sie nicht
///    sicher, siehe `Prefilter::safe`) (wie im Plan),
/// 4. **zusätzlich (verschärft):** keine der beiden Flächen selbst Freiform ist und der Quader
///    jeder der beiden Flächen keinen Flächenquader des anderen Körpers trifft.
///
/// Bedingung 1–3 allein reichen nicht: Eine Fläche ohne Schnitte kann den anderen Körper im
/// Inneren berühren, ohne dass eine Kante betroffen ist. Etwa ein liegender Zylinder auf der
/// Deckfläche (Berührung, `SurfaceIntersection::Touch`, keine Schnitte): Liegt der Innenpunkt der
/// Deckfläche auf der Berührlinie, ergibt die Einzelbestimmung „auf“ (`OnOpposite`), die Nachbarn
/// „außen“ (Prüfung `weitergabe_nicht_bei_beruehrung_im_inneren`). Ebenso eine Fläche, die ganz
/// in einer bündigen Fläche des anderen Körpers liegt (dort entstehen nur auf der anderen Seite
/// Schnitte), oder eine schräg einmündende Fläche, die die Kante nicht trifft.
///
/// Mit Bedingung 4 gilt: Die Flächenquader (`breaks::bbox`, mit Zuschlag) umschließen ihre Fläche
/// samt Rand sicher (analytisch, keine Freiformkante), ebenso die des anderen Körpers (3.). Keine
/// Überlappung heißt also: Die abgeschlossene Fläche hat Abstand zum Rand des anderen Körpers
/// (mindestens der Zuschlag, also auch nichts „innerhalb der Toleranz“). Die Vereinigung einer
/// Gruppe ist über die gemeinsamen Kanten zusammenhängend und liegt ganz in einer Komponente des
/// Raums ohne den Rand des anderen Körpers. Die Einzelbestimmung jeder Fläche (ein Punkt der
/// Fläche) ergibt darum „innen“ bzw. „außen“ wie die des Vertreters; „auf“ ist ausgeschlossen,
/// denn ein Punkt der Fläche liegt in keinem Quader einer Fläche des anderen Körpers
/// (`Prefilter::excludes_point`).
///
/// Voraussetzung dabei: Die Einzelbestimmung ist richtig, wenn sie ein Ergebnis liefert (darauf
/// beruht der alte Weg ohnehin). Fehler: Der Vertreter wird wie bisher bestimmt, seine Fehler
/// kommen unverändert. Für ein übernehmendes Mitglied entfällt die Einzelbestimmung; der alte Weg
/// scheiterte dort nur, wenn er nicht entscheiden kann (`interior_point` findet keinen Punkt mit
/// Randabstand über 2 · tol, d. h. eine entartete Splitterfläche, oder alle sechs Strahlen sind
/// mehrdeutig), und lieferte dann `AmbiguousClassification`, wo jetzt die (beweisbar richtige)
/// Lage der Gruppe steht. Kein Test zeigt einen solchen Fall (Plan, Schritt 4).
pub(super) fn shared_class_groups(
    solid: &Solid,
    works: &[FaceWork],
    other_faces: &BoxIndex,
    other_safe: &[bool],
) -> Vec<Option<usize>> {
    let n = works.len();
    let mut out = vec![None; n];
    // 3. Unsichere Fläche im anderen Körper: keine Weitergabe. (Passen Flächen und Arbeit nicht
    // zusammen, vorsichtshalber auch nicht.)
    if other_safe.iter().any(|s| !s) || solid.faces.len() != n {
        return out;
    }
    let mut buf = Vec::new();
    // Hüllquader des anderen Körpers wie `solid_box` in `run` (gleiche Faltung, gleiche Reihenfolge).
    let other_box = other_faces.boxes().iter().fold(
        (
            planora_math::DVec3::splat(f64::INFINITY),
            planora_math::DVec3::splat(f64::NEG_INFINITY),
        ),
        |(lo, hi), b| (lo.min(b.0), hi.max(b.1)),
    );
    // Bedingungen 1 und 4, je Fläche.
    let clear: Vec<bool> = works
        .iter()
        .map(|w| {
            let far = !overlaps(&w.bbox, &other_box);
            w.sections.is_empty()
                && !far
                && !face_is_freeform(&w.geom)
                && !meets_any(other_faces, &w.bbox, &mut buf)
        })
        .collect();
    if clear.iter().filter(|&&c| c).count() < 2 {
        return out;
    }
    // Kanten-Nachbarschaft: je Kante die Flächen (Reihenfolge wie `solid.faces`, also wie `works`).
    let mut edge_faces: Vec<Vec<usize>> = vec![Vec::new(); solid.edges.len()];
    for (i, (_, f)) in solid.faces.iter().enumerate() {
        if !clear[i] {
            continue;
        }
        for l in std::iter::once(&f.outer).chain(f.inner.iter()) {
            for he in &l.half_edges {
                if let Some(list) = edge_faces.get_mut(he.edge.index())
                    && list.last() != Some(&i)
                {
                    list.push(i);
                }
            }
        }
    }
    let mut parent: Vec<usize> = (0..n).collect();
    for (k, (_, e)) in solid.edges.iter().enumerate() {
        let list = &mut edge_faces[k];
        list.sort_unstable();
        list.dedup();
        if list.len() < 2 {
            continue;
        }
        // 2. Die gemeinsame Kante trifft keinen Flächenquader des anderen Körpers.
        let seg = Seg::new(e.curve.clone(), e.t0, e.t1);
        if meets_any(other_faces, &seg.sound_box(), &mut buf) {
            continue;
        }
        for w in 1..list.len() {
            let (ra, rb) = (root(&mut parent, list[0]), root(&mut parent, list[w]));
            // Der kleinere Index wird Vertreter.
            let (lo, hi) = (ra.min(rb), ra.max(rb));
            parent[hi] = lo;
        }
    }
    let mut size = vec![0usize; n];
    for i in 0..n {
        let r = root(&mut parent, i);
        size[r] += 1;
    }
    for (i, o) in out.iter_mut().enumerate() {
        let r = root(&mut parent, i);
        if size[r] > 1 {
            *o = Some(r);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::classify::{
        Class, Prefilter, classify_region, face_probe_point, solid_faces,
    };
    use super::super::compare::legacy_paths_for_tests;
    use super::super::face_is_freeform;
    use super::super::imprint::imprint;
    use super::super::split::split_face;
    use super::super::{BoolOp, boolean};
    use super::*;
    use crate::primitives::{make_box, make_cylinder};
    use crate::topology::Solid;
    use planora_math::{DMat4, DVec3, Tolerance};

    fn verschoben(s: &Solid, v: DVec3) -> Solid {
        s.transformed(&DMat4::from_translation(v)).unwrap()
    }

    /// Flächenarbeit von `a` gegen `b` und die Gruppen der Flächen von `a`; `weit` fügt dem anderen
    /// Körper zwei punktförmige Quader bei (-50, -50, -50) und (50, 50, 50) hinzu: Sein Hüllquader
    /// umfasst dann `a`, keine Fläche ist `far`, und die Gruppenbildung hängt allein an den echten
    /// Flächenquadern von `b` (die Zusatzquader treffen keine Fläche von `a`).
    fn gruppen_mit(a: &Solid, b: &Solid, weit: bool) -> (Vec<FaceWork>, Vec<Option<usize>>) {
        let tol = Tolerance::default();
        let (work_a, work_b) = imprint(a, b, &tol).unwrap();
        let mut boxes: Vec<_> = work_b.iter().map(|w| w.bbox).collect();
        let mut safe: Vec<bool> = solid_faces(b)
            .iter()
            .map(|g| !face_is_freeform(g))
            .collect();
        if weit {
            for p in [DVec3::splat(-50.0), DVec3::splat(50.0)] {
                boxes.push((p, p));
                safe.push(true);
            }
        }
        let g = shared_class_groups(a, &work_a, &BoxIndex::new(&boxes), &safe);
        (work_a, g)
    }

    fn gruppen(a: &Solid, b: &Solid) -> (Vec<FaceWork>, Vec<Option<usize>>) {
        gruppen_mit(a, b, false)
    }

    /// Zahl der Flächen, deren Lage übernommen wird (in einer Gruppe, nicht Vertreter).
    fn uebernommen(g: &[Option<usize>]) -> usize {
        g.iter()
            .enumerate()
            .filter(|&(i, r)| r.is_some_and(|r| r != i))
            .count()
    }

    /// Ergebnis (bitgenau über `Debug`) mit und ohne Abkürzungen.
    fn beide(a: &Solid, b: &Solid, op: BoolOp) -> (String, String) {
        let tol = Tolerance::default();
        let neu = format!("{:?}", boolean(a, b, op, &tol));
        let alt = {
            let _alt = legacy_paths_for_tests();
            format!("{:?}", boolean(a, b, op, &tol))
        };
        (neu, alt)
    }

    /// Index der einzigen Fläche, deren Quader `pred` erfüllt.
    fn flaeche(works: &[FaceWork], pred: impl Fn(&(DVec3, DVec3)) -> bool) -> usize {
        let treffer: Vec<usize> = (0..works.len()).filter(|&i| pred(&works[i].bbox)).collect();
        assert_eq!(treffer.len(), 1, "genau eine Fläche erwartet: {treffer:?}");
        treffer[0]
    }

    /// Kamm: Platte 50×50×1 über z = 12 mit Zylinderstiften (Lage in xy, Radius, Fuß in z), die
    /// bis in die Platte reichen. Sein Hüllquader umfasst den Quader 40×40×10 ganz.
    fn kamm(stifte: &[(f64, f64, f64, f64)]) -> Solid {
        let tol = Tolerance::default();
        let mut k = verschoben(
            &make_box(DVec3::new(50.0, 50.0, 1.0), &tol).unwrap(),
            DVec3::new(-5.0, -5.0, 12.0),
        );
        for &(x, y, r, z) in stifte {
            let stift = verschoben(
                &make_cylinder(r, 12.5 - z, &tol).unwrap(),
                DVec3::new(x, y, z),
            );
            k = boolean(&k, &stift, BoolOp::Union, &tol).unwrap();
        }
        k
    }

    /// Quader 40×40×10 minus Zylinderlöcher (durchgehend und als Sackloch), in zwei Schritten mit
    /// je einem Kamm: Jeder Schritt liefert mit Weitergabe bitgleich dasselbe wie der alte Weg, und
    /// die Weitergabe greift (Seitenflächen; im zweiten Schritt auch Mantel und Boden der
    /// Sacklöcher aus dem ersten).
    #[test]
    fn weitergabe_gleich_wie_einzeln() {
        let tol = Tolerance::default();
        let mut koerper = make_box(DVec3::new(40.0, 40.0, 10.0), &tol).unwrap();
        let kaemme = [
            kamm(&[
                (10.0, 10.0, 3.0, -2.0),
                (30.0, 10.0, 3.0, 4.0),
                (10.0, 30.0, 3.0, -2.0),
                (30.0, 30.0, 3.0, 3.0),
            ]),
            kamm(&[
                (20.0, 10.0, 2.0, 5.0),
                (20.0, 30.0, 2.0, 6.0),
                (10.0, 20.0, 2.0, -2.0),
            ]),
        ];
        let mut gruppiert = Vec::new();
        for k in &kaemme {
            let (_, g) = gruppen(&koerper, k);
            gruppiert.push(uebernommen(&g));
            for op in [BoolOp::Difference, BoolOp::Union, BoolOp::Intersection] {
                let (neu, alt) = beide(&koerper, k, op);
                assert!(neu.starts_with("Ok("), "{op:?}: {neu}");
                assert_eq!(neu, alt, "{op:?}");
            }
            koerper = boolean(&koerper, k, BoolOp::Difference, &tol).unwrap();
        }
        // Voraussetzung: Die Weitergabe greift (Schritt 1: 3 von 4 Seitenflächen; Schritt 2
        // zusätzlich je Sackloch Mantel oder Boden).
        assert!(gruppiert[0] >= 3 && gruppiert[1] >= 5, "{gruppiert:?}");
    }

    /// Quader B liegt mit seiner Unterseite auf A (gemeinsame Ebene, B kleiner) und schließt bündig
    /// mit der Seitenfläche x = 0 von A ab: Die Fläche x = 0 (B berührt ihre obere Kante) und die
    /// Deckfläche bleiben einzeln; die übrigen vier Flächen bilden eine Gruppe (mit Zusatzquadern,
    /// damit sie nicht `far` sind). Die Vereinigung ist mit und ohne Abkürzungen gleich.
    #[test]
    fn weitergabe_stoppt_an_beruehrender_kante() {
        let tol = Tolerance::default();
        let a = make_box(DVec3::splat(10.0), &tol).unwrap();
        let b = verschoben(
            &make_box(DVec3::splat(4.0), &tol).unwrap(),
            DVec3::new(0.0, 3.0, 10.0),
        );
        let (w, g) = gruppen_mit(&a, &b, true);
        let x0 = flaeche(&w, |b| b.1.x < 1.0);
        let oben = flaeche(&w, |b| b.0.z > 9.0);
        assert!(
            w[x0].sections.is_empty(),
            "Voraussetzung: x = 0 ohne Schnitte"
        );
        assert_eq!(g[x0], None, "{g:?}");
        assert_eq!(g[oben], None, "{g:?}");
        let rest: Vec<usize> = (0..w.len()).filter(|&i| i != x0 && i != oben).collect();
        assert_eq!(rest.len(), 4);
        for &i in &rest {
            assert_eq!(g[i], Some(rest[0]), "{g:?}");
        }
        let (neu, alt) = beide(&a, &b, BoolOp::Union);
        assert!(neu.starts_with("Ok("), "{neu}");
        assert_eq!(neu, alt);
    }

    /// Ein liegender Zylinder berührt die Deckfläche von A nur im Inneren (keine Schnitte, keine
    /// Kante getroffen): Die Deckfläche darf trotzdem nicht in eine Gruppe, denn ihr Innenpunkt
    /// kann auf der Berührlinie liegen (dann „auf“ statt „außen“ wie die Nachbarn). Die Bedingungen
    /// des Plans allein (keine Schnitte, Kante frei) ließen sie zu.
    #[test]
    fn weitergabe_nicht_bei_beruehrung_im_inneren() {
        let tol = Tolerance::default();
        let a = make_box(DVec3::splat(10.0), &tol).unwrap();
        // Berührlinie durch den Prüfpunkt der Deckfläche (z = 10), Zylinder 4 lang längs x.
        let deck = (0..a.faces.len())
            .map(crate::ids::Id::from_index)
            .find(|&f| face_probe_point(&a, f, &tol).is_some_and(|q| q.z > 9.0))
            .unwrap();
        let q = face_probe_point(&a, deck, &tol).unwrap();
        let liegend = make_cylinder(1.0, 4.0, &tol)
            .unwrap()
            .transformed(
                &(DMat4::from_translation(DVec3::new(q.x - 2.0, q.y, q.z + 1.0))
                    * DMat4::from_rotation_y(std::f64::consts::FRAC_PI_2)),
            )
            .unwrap();
        let (w, g) = gruppen_mit(&a, &liegend, true);
        let oben = flaeche(&w, |b| b.0.z > 9.0);
        assert!(w[oben].sections.is_empty(), "Voraussetzung: keine Schnitte");
        assert_eq!(g[oben], None, "{g:?}");
        // Die übrigen fünf Flächen bilden eine Gruppe.
        assert_eq!(g.iter().filter(|r| r.is_some()).count(), 5, "{g:?}");
        // Die Einzelbestimmung ergibt tatsächlich verschiedene Lagen: Deckfläche „auf“ (ihr
        // Innenpunkt liegt auf der Berührlinie), die Nachbarn „außen“. Eine Weitergabe über die
        // freien Kanten wäre hier falsch.
        let andere = solid_faces(&liegend);
        let lage = |i: usize| {
            let region = split_face(&w[i].geom, &w[i].sections, &tol)
                .unwrap()
                .remove(0);
            classify_region(&w[i].geom, &region, &andere, &tol).unwrap()
        };
        let nachbar = (0..w.len()).find(|&i| i != oben).unwrap();
        assert_eq!(lage(nachbar), Class::Outside);
        assert_eq!(lage(oben), Class::OnOpposite);
    }

    /// NURBS-Auswertungen und Ergebnis von `a ∘ b` mit und ohne Weitergabe (übrige Abkürzungen an).
    fn auswertungen(a: &Solid, b: &Solid, op: BoolOp) -> [(String, u64); 2] {
        use planora_math::nurbs::evaluations;
        let tol = Tolerance::default();
        [false, true].map(|aus| {
            AUS.with(|c| c.set(aus));
            let start = evaluations();
            let r = format!("{:?}", boolean(a, b, op, &tol));
            let n = evaluations() - start;
            AUS.with(|c| c.set(false));
            (r, n)
        })
    }

    /// Mit Freiformfläche in einem der Körper: keine Gruppen, gleiche NURBS-Auswertungen und
    /// gleiches Ergebnis wie ohne Weitergabe.
    ///
    /// Der Vergleich der Auswertungen läuft gegen „Abkürzungen an, nur Weitergabe aus“: Gegen den
    /// ganz alten Weg (`legacy_paths_for_tests`) weichen sie schon vor diesem Task ab (frühere
    /// Abkürzungen überspringen Flächen; hier 718851 statt 767332 am Stand 1ebb3e2c).
    #[test]
    fn weitergabe_nicht_bei_freiform() {
        use crate::{ProfileLoop, Segment, revolve};
        use planora_math::nurbs::NurbsCurve;
        use planora_math::{DVec2, Frame};
        use std::sync::Arc;
        let tol = Tolerance::default();
        let pts: Vec<DVec3> = [3.5, 6.0, 4.2, 7.5, 5.0]
            .iter()
            .enumerate()
            .map(|(i, &r)| DVec3::new(r, 2.5 * i as f64, 0.0))
            .collect();
        let params: Vec<f64> = (0..pts.len()).map(|i| i as f64).collect();
        let chain = ProfileLoop {
            start: DVec2::ZERO,
            segments: vec![
                Segment::Line {
                    to: DVec2::new(pts[0].x, 0.0),
                },
                Segment::Nurbs {
                    curve: Arc::new(NurbsCurve::natural_cubic(&pts, &params).unwrap()),
                },
                Segment::Line {
                    to: DVec2::new(0.0, 10.0),
                },
            ],
        };
        let vase = revolve(
            &chain,
            &Frame::from_origin_normal(DVec3::ZERO, DVec3::Z),
            &tol,
        )
        .unwrap();
        // Platte mit vier Löchern in den Ecken des Vasen-Quaders (nicht fern, ohne Schnitt).
        let mut platte = verschoben(
            &make_box(DVec3::new(30.0, 30.0, 4.0), &tol).unwrap(),
            DVec3::new(-15.0, -15.0, 3.0),
        );
        for (x, y) in [(-7.0, -7.0), (7.0, -7.0), (-7.0, 7.0), (7.0, 7.0)] {
            let z = verschoben(
                &make_cylinder(0.5, 8.0, &tol).unwrap(),
                DVec3::new(x, y, 1.0),
            );
            platte = boolean(&platte, &z, BoolOp::Difference, &tol).unwrap();
        }
        // Freiform im anderen Körper: unsichere Quader, keine Gruppen.
        let (_, g) = gruppen(&platte, &vase);
        assert!(g.iter().all(Option::is_none), "{g:?}");
        let [(neu, n_neu), (ohne, n_ohne)] = auswertungen(&platte, &vase, BoolOp::Difference);
        assert!(n_ohne > 0);
        assert_eq!(n_neu, n_ohne);
        assert_eq!(neu, ohne);

        // Freiform im eigenen Körper: Platte mit Vasen-Durchbruch (NURBS-Wand), ringsum ein
        // Rahmen, der sie nicht berührt. Ohne Freiform wären die vier Seitenflächen eine Gruppe;
        // mit Freiform bleibt alles beim alten Weg.
        let durchbruch = verschoben(
            &make_box(DVec3::new(30.0, 30.0, 4.0), &tol).unwrap(),
            DVec3::new(-15.0, -15.0, 3.0),
        );
        let durchbruch = boolean(&durchbruch, &vase, BoolOp::Difference, &tol).unwrap();
        let rahmen = boolean(
            &verschoben(
                &make_box(DVec3::new(40.0, 40.0, 12.0), &tol).unwrap(),
                DVec3::new(-20.0, -20.0, -1.0),
            ),
            &verschoben(
                &make_box(DVec3::new(36.0, 36.0, 14.0), &tol).unwrap(),
                DVec3::new(-18.0, -18.0, -2.0),
            ),
            BoolOp::Difference,
            &tol,
        )
        .unwrap();
        let (work_a, work_b) = imprint(&durchbruch, &rahmen, &tol).unwrap();
        let faces_b = solid_faces(&rahmen);
        let pre_b = Prefilter::new(&faces_b, work_b.iter().map(|w| w.bbox).collect());
        let ohne_freiform = class_groups(false, &durchbruch, &work_a, &pre_b);
        assert!(
            ohne_freiform.iter().filter(|r| r.is_some()).count() >= 4,
            "Voraussetzung: {ohne_freiform:?}"
        );
        let mit_freiform = class_groups(true, &durchbruch, &work_a, &pre_b);
        assert!(mit_freiform.iter().all(Option::is_none));
        let [(neu, n_neu), (ohne, n_ohne)] = auswertungen(&durchbruch, &rahmen, BoolOp::Difference);
        assert!(neu.starts_with("Ok("), "{neu}");
        assert_eq!(n_neu, n_ohne);
        assert_eq!(neu, ohne);
    }
}
