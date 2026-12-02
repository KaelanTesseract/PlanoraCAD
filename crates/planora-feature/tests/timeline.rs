//! Zeitleiste: ein Marker für alle Features, Körperspitzen und Ketten, Löschen passt den Marker an.
//! (Früher auch Rückrollstellen je Körper: gestrichen, Spec Zeitleiste wie Fusion §5.)

use planora_feature::*;
use planora_kernel::blend::topo::{edge_uses, face_name};
use planora_kernel::{BoolOp, Edge, Id, Solid};
use planora_math::{DVec2, DVec3, Frame, PI, Tolerance};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use planora_sketch::Sketch;

fn volume(s: &Solid) -> f64 {
    mass_properties(
        &tessellate(
            s,
            &TessellationOptions {
                chord_tolerance: 1e-3,
            },
        )
        .unwrap(),
    )
    .volume
}

fn body(feature: FeatureId) -> BodyRef {
    BodyRef { feature, index: 0 }
}

fn status(d: &Document, id: FeatureId) -> FeatureStatus {
    d.feature(id).unwrap().status.clone()
}

fn visible(d: &Document) -> Vec<FeatureId> {
    d.visible_bodies().iter().map(|v| v.body.feature).collect()
}

fn edge_between(s: &Solid, a: &str, b: &str) -> Id<Edge> {
    s.edges
        .iter()
        .map(|(id, _)| id)
        .find(|&id| {
            let n: Vec<String> = edge_uses(s, id)
                .iter()
                .map(|u| face_name(s, u.face))
                .collect();
            n.len() == 2 && ((n[0] == a && n[1] == b) || (n[0] == b && n[1] == a))
        })
        .unwrap_or_else(|| panic!("keine Kante zwischen {a} und {b}"))
}

fn boxed(d: &mut Document, name: &str, size: f64) -> FeatureId {
    d.add_feature(
        name,
        FeatureKind::Box {
            size: DVec3::splat(size),
            origin: DVec3::ZERO,
        },
    )
    .unwrap()
}

fn moved(d: &mut Document, name: &str, of: FeatureId, delta: DVec3) -> FeatureId {
    d.add_feature(
        name,
        FeatureKind::Move {
            body: body(of),
            delta,
        },
    )
    .unwrap()
}

/// Verdrängtes Volumen der Rundung (Radius 2) an einer Kante der Länge `len`.
fn spandrel(len: f64) -> f64 {
    (1.0 - PI / 4.0) * 4.0 * len
}

/// Quader A (10 mm), Verschieben(A), Rundung (Radius 2) an einer Kante des verschobenen Körpers.
fn fillet_model() -> (Document, FeatureId, FeatureId, FeatureId) {
    let mut d = Document::new();
    let a = boxed(&mut d, "Quader 1", 10.0);
    let m = moved(&mut d, "Verschieben 1", a, DVec3::new(5.0, 0.0, 0.0));
    let s = d.body(body(m)).unwrap();
    let edge = EdgeRef::from_edge(
        s,
        edge_between(s, "Deckel", "Wand 1"),
        &Tolerance::default(),
    )
    .unwrap();
    let f = d
        .add_feature(
            "Rundung 1",
            FeatureKind::Verrunden {
                body: body(m),
                edges: vec![edge],
                art: BlendArt::Rundung { radius: 2.0 },
                tangentenkette: true,
            },
        )
        .unwrap();
    assert_eq!(status(&d, f), FeatureStatus::Ok);
    (d, a, m, f)
}

/// Quader A, Verschieben(A), Zylinder B, Verschieben(B), Vereinigen der beiden verschobenen
/// Körper. Liefert `[a, ma, b, mb, u]`.
fn union_model() -> (Document, [FeatureId; 5]) {
    let mut d = Document::new();
    let a = boxed(&mut d, "Quader 1", 4.0);
    let ma = moved(&mut d, "Verschieben 1", a, DVec3::new(1.0, 0.0, 0.0));
    let b = d
        .add_feature(
            "Zylinder 1",
            FeatureKind::Cylinder {
                radius: 1.0,
                height: 6.0,
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let mb = moved(&mut d, "Verschieben 2", b, DVec3::new(0.0, 1.0, 0.0));
    let u = d
        .add_feature(
            "Vereinigen 1",
            FeatureKind::Boolean {
                target: body(ma),
                tool: body(mb),
                op: BoolOp::Union,
            },
        )
        .unwrap();
    assert_eq!(status(&d, u), FeatureStatus::Ok);
    (d, [a, ma, b, mb, u])
}

/// Rechteckskizze auf XY und ihre Extrusion (10 mm).
fn sketch_model() -> (Document, FeatureId, FeatureId) {
    let mut d = Document::new();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::ZERO, DVec2::new(40.0, 30.0))
        .unwrap();
    let s = d
        .add_feature(
            "Skizze 1",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let e = d
        .add_feature(
            "Extrusion 1",
            FeatureKind::Extrude {
                sketch: s,
                profiles: ProfileSel::Index(0),
                height: 10.0,
            },
        )
        .unwrap();
    (d, s, e)
}

#[test]
fn alle_koerper_werden_ganz_berechnet() {
    // Marker am Ende: jedes Feature gerechnet, alle Körperspitzen sichtbar.
    let (d, [a, ma, b, mb, u]) = union_model();
    assert_eq!(d.marker(), d.features().len());
    for id in [a, ma, b, mb, u] {
        assert_eq!(status(&d, id), FeatureStatus::Ok, "{id:?}");
        assert!(d.is_active(id));
    }
    assert_eq!(visible(&d), vec![u]);
    // Zwei getrennte Körper: beide ganz berechnet und sichtbar.
    let mut d = Document::new();
    let a = boxed(&mut d, "A", 1.0);
    let b = boxed(&mut d, "B", 2.0);
    assert_eq!(visible(&d), vec![a, b]);
    d.check_invariants().unwrap();
}

#[test]
fn marker_setzen_und_neu_rechnen() {
    let (mut d, a, m, f) = fillet_model();
    let before = d.visible_bodies()[0].solid;
    let (vol, corners) = (volume(before), before.vertices.len());
    d.set_marker(1).unwrap();
    assert_eq!(status(&d, a), FeatureStatus::Ok);
    assert_eq!(status(&d, m), FeatureStatus::NotComputed);
    assert_eq!(status(&d, f), FeatureStatus::NotComputed);
    assert_eq!(visible(&d), vec![a]);
    assert!(d.is_active(a));
    assert!(!d.is_active(m));
    assert!(!d.is_active(f));
    d.check_invariants().unwrap();
    // Vorwärts: alles kommt aus dem Zwischenspeicher, nichts wird neu gerechnet.
    let edits = d.edit_count();
    d.set_marker(3).unwrap();
    assert_eq!(d.edit_count(), edits + 1, "zählt als Änderung");
    assert_eq!(visible(&d), vec![f]);
    let after = d.visible_bodies()[0].solid;
    assert_eq!(volume(after).to_bits(), vol.to_bits());
    assert_eq!(after.vertices.len(), corners);
    d.check_invariants().unwrap();
}

#[test]
fn bearbeiten_hinter_dem_marker_rechnet_nach_dem_vorwaertsgehen() {
    let (mut d, a, m, f) = fillet_model();
    d.set_marker(0).unwrap();
    assert!(d.visible_bodies().is_empty());
    d.update(a, |k| {
        if let FeatureKind::Box { size, .. } = k {
            *size = DVec3::splat(12.0);
        }
    })
    .unwrap();
    assert_eq!(status(&d, a), FeatureStatus::NotComputed);
    d.check_invariants().unwrap();
    d.set_marker(3).unwrap();
    assert_eq!(status(&d, f), FeatureStatus::Ok);
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    let v = volume(d.visible_bodies()[0].solid);
    assert!((v - (1728.0 - spandrel(12.0))).abs() < 0.05, "{v}");
    d.check_invariants().unwrap();
}

#[test]
fn loeschen_passt_den_marker_an() {
    let (mut d, a, m, f) = fillet_model();
    // Schritt hinter dem Marker löschen: der Marker bleibt.
    d.set_marker(2).unwrap();
    assert_eq!(d.delete_with_dependents(f).unwrap(), vec![f]);
    assert_eq!(d.marker(), 2);
    d.check_invariants().unwrap();
    // Schritt vor dem Marker löschen (mit dem, was von ihm abhängt): der Marker rückt mit.
    assert_eq!(d.delete_with_dependents(m).unwrap(), vec![m]);
    assert_eq!(d.marker(), 1);
    assert_eq!(status(&d, a), FeatureStatus::Ok);
    d.check_invariants().unwrap();
}

#[test]
fn body_tips_and_chain() {
    let (d, a, m, f) = fillet_model();
    assert_eq!(d.body_tips(), vec![f]);
    assert_eq!(d.chain(f), vec![a, m, f]);
    assert_eq!(d.chain(m), vec![a, m]);
    assert_eq!(d.chain(a), vec![a]);
    assert!(d.chain(FeatureId(999)).is_empty());

    // Die Spitzen hängen nur von den Arten ab, nicht vom Marker.
    let (mut d, a, m, f) = fillet_model();
    d.set_marker(0).unwrap();
    assert_eq!(d.body_tips(), vec![f]);
    assert_eq!(d.chain(f), vec![a, m, f]);

    let (d, [a, ma, b, mb, u]) = union_model();
    assert_eq!(d.body_tips(), vec![u]);
    assert_eq!(d.chain(u), vec![a, ma, b, mb, u]);
    assert_eq!(d.chain(mb), vec![b, mb]);

    let (d, s, e) = sketch_model();
    assert_eq!(d.body_tips(), vec![e], "Skizzen sind keine Körper");
    assert_eq!(d.chain(e), vec![s, e]);

    let mut d = Document::new();
    let a = boxed(&mut d, "A", 1.0);
    let b = boxed(&mut d, "B", 2.0);
    assert_eq!(d.body_tips(), vec![a, b]);
}

/// Aktiv heißt vor dem Marker. Ein unbekanntes Feature ist nicht aktiv.
#[test]
fn is_active_ist_vor_dem_marker() {
    let (mut d, a, m, f) = fillet_model();
    assert!(!d.is_active(FeatureId(999)));
    assert!(!d.is_active(FeatureId(0)));
    d.set_marker(2).unwrap();
    assert!(d.is_active(a) && d.is_active(m) && !d.is_active(f));
    d.delete_with_dependents(a).unwrap();
    assert!(!d.is_active(a), "gelöscht");
}
