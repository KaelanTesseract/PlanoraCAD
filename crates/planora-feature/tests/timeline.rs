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
                taper: 0.0,
                options: None,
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

// ---- Umhängen der Verbraucher beim Einfügen am Marker (Spec §4.3) ----

fn kind_of(d: &Document, id: FeatureId) -> FeatureKind {
    d.feature(id).unwrap().kind.clone()
}

fn kind_in(s: &Snapshot, id: FeatureId) -> FeatureKind {
    s.features.iter().find(|f| f.id == id).unwrap().kind.clone()
}

fn version(d: &Document, id: FeatureId) -> u64 {
    d.feature(id).unwrap().version()
}

fn quader(d: &mut Document, name: &str, size: f64, origin: DVec3) -> FeatureId {
    d.add_feature(
        name,
        FeatureKind::Box {
            size: DVec3::splat(size),
            origin,
        },
    )
    .unwrap()
}

fn kombinieren(d: &mut Document, target: FeatureId, tool: FeatureId, op: BoolOp) -> FeatureId {
    d.add_feature(
        "Vereinigen",
        FeatureKind::Boolean {
            target: body(target),
            tool: body(tool),
            op,
        },
    )
    .unwrap()
}

/// Verrunden (Radius 2) an der Kante Deckel/Wand 1 des Körpers von `of`.
fn verrunden_auf(d: &mut Document, of: FeatureId) -> FeatureId {
    let s = d.body(body(of)).unwrap();
    let edge = EdgeRef::from_edge(
        s,
        edge_between(s, "Deckel", "Wand 1"),
        &Tolerance::default(),
    )
    .unwrap();
    d.add_feature(
        "Rundung",
        FeatureKind::Verrunden {
            body: body(of),
            edges: vec![edge],
            art: BlendArt::Rundung { radius: 2.0 },
            tangentenkette: true,
        },
    )
    .unwrap()
}

/// X = Quader 10, Y = Quader 4 (ragt unten in X), C = Vereinigen(X, Y), Z = Quader abseits
/// (unbeteiligt). Marker vor C. Liefert `[x, y, c, z]`.
fn vereinigen_model() -> (Document, [FeatureId; 4]) {
    let mut d = Document::new();
    let x = quader(&mut d, "Quader 1", 10.0, DVec3::ZERO);
    let y = quader(&mut d, "Quader 2", 4.0, DVec3::new(2.0, 2.5, -2.0));
    let c = kombinieren(&mut d, x, y, BoolOp::Union);
    assert_eq!(status(&d, c), FeatureStatus::Ok);
    let z = quader(&mut d, "Quader 3", 2.0, DVec3::new(40.0, 0.0, 0.0));
    d.set_marker(2).unwrap();
    (d, [x, y, c, z])
}

/// Fusion: Ein vor C eingefügtes Verrunden auf X ersetzt X; C arbeitet mit dem verrundeten
/// Körper weiter statt rot zu werden.
#[test]
fn verrunden_vor_vereinigen_eingefuegt_c_nutzt_f() {
    let (mut d, [x, y, c, _]) = vereinigen_model();
    let f = verrunden_auf(&mut d, x);
    assert_eq!(d.marker(), 3);
    assert_eq!(kind_of(&d, c).consumed_bodies()[0], body(f));
    assert_eq!(
        kind_of(&d, c).consumed_bodies()[1],
        body(y),
        "Werkzeug bleibt"
    );
    d.set_marker(d.features().len()).unwrap();
    assert_eq!(status(&d, f), FeatureStatus::Ok);
    assert_eq!(status(&d, c), FeatureStatus::Ok);
    assert!(visible(&d).contains(&c));
    d.check_invariants().unwrap();
}

/// Einfügen vor einem Verschieben und vor einem Verrunden: beide nutzen den neuen Stand.
#[test]
fn einfuegen_vor_verschieben_und_vor_verrunden_haengt_um() {
    // fillet_model: A, M = Verschieben(A), F = Verrunden(M).
    let (mut d, a, m, f) = fillet_model();
    d.set_marker(1).unwrap();
    let n1 = moved(&mut d, "Verschieben vorn", a, DVec3::new(0.0, 3.0, 0.0));
    assert_eq!(kind_of(&d, m).consumed_bodies(), vec![body(n1)]);
    assert_eq!(kind_of(&d, f).consumed_bodies(), vec![body(m)], "F meint M");
    // Marker vor F: ein Verschieben von M einfügen, F folgt.
    d.set_marker(3).unwrap();
    let n2 = moved(&mut d, "Verschieben hinten", m, DVec3::new(0.0, 0.0, 2.0));
    assert_eq!(kind_of(&d, f).consumed_bodies(), vec![body(n2)]);
    d.set_marker(d.features().len()).unwrap();
    for id in [a, n1, m, n2, f] {
        assert_eq!(status(&d, id), FeatureStatus::Ok, "{id:?}");
    }
    assert_eq!(visible(&d), vec![f]);
    d.check_invariants().unwrap();
}

/// Leser (Skizze auf Fläche) werden nicht umgeschrieben; sie folgen dem neuen Stand über die
/// sichtbaren Körper an ihrer Stelle.
#[test]
fn skizze_auf_flaeche_hinter_dem_marker_folgt_dem_neuen_stand() {
    let mut d = Document::new();
    let a = boxed(&mut d, "Quader 1", 10.0);
    let solid = d.body(body(a)).unwrap();
    let (fid, _) = solid
        .faces
        .iter()
        .find(|(_, f)| f.tag.as_ref().is_some_and(|t| t.role == "Deckel"))
        .unwrap();
    let face = FaceRef::from_face(solid, fid, &Tolerance::default()).unwrap();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let p = sk.add_point(5.0, 5.0).unwrap();
    sk.add_circle(p, 2.0).unwrap();
    let s = d
        .add_feature(
            "Skizze 1",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::OnFace(face),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let z0 = d.sketch_of(s).unwrap().frame().origin.z;
    d.set_marker(1).unwrap();
    let kind_before = kind_of(&d, s);
    moved(&mut d, "Verschieben 1", a, DVec3::new(0.0, 0.0, 5.0));
    assert_eq!(
        kind_of(&d, s),
        kind_before,
        "Leser werden nicht umgeschrieben"
    );
    d.set_marker(d.features().len()).unwrap();
    assert_eq!(status(&d, s), FeatureStatus::Ok);
    assert!(d.feature(s).unwrap().warning().is_none(), "keine Warnung");
    let z1 = d.sketch_of(s).unwrap().frame().origin.z;
    assert!((z1 - (z0 + 5.0)).abs() < 1e-9, "{z0} -> {z1}");
    d.check_invariants().unwrap();
}

/// Vereinigen eingefügt: Bezüge auf das Ziel gehen aufs Ergebnis; Bezüge aufs Werkzeug nur bei
/// der Vereinigung (sonst ist das Werkzeug weg, der Verbraucher wird rot).
#[test]
fn vereinigen_eingefuegt_ziel_umgehaengt_werkzeug_nur_bei_vereinigung() {
    // Vereinigung: Ziel und Werkzeug gehen im Ergebnis auf.
    for ziel in [true, false] {
        let mut d = Document::new();
        let a = quader(&mut d, "Quader 1", 10.0, DVec3::ZERO);
        let b = quader(&mut d, "Quader 2", 4.0, DVec3::new(2.0, 2.5, -2.0));
        let mv = moved(&mut d, "Verschieben", if ziel { a } else { b }, DVec3::X);
        d.set_marker(2).unwrap();
        let u = kombinieren(&mut d, a, b, BoolOp::Union);
        assert_eq!(
            kind_of(&d, mv).consumed_bodies(),
            vec![body(u)],
            "ziel={ziel}"
        );
        d.set_marker(d.features().len()).unwrap();
        assert_eq!(status(&d, mv), FeatureStatus::Ok, "ziel={ziel}");
        d.check_invariants().unwrap();
    }
    // Differenz: Ziel aufs Ergebnis, Werkzeug bleibt und wird rot.
    let mut d = Document::new();
    let a = quader(&mut d, "Quader 1", 10.0, DVec3::ZERO);
    let b = quader(&mut d, "Quader 2", 4.0, DVec3::new(2.0, 2.5, -2.0));
    let ma = moved(&mut d, "Verschieben 1", a, DVec3::X);
    let mb = moved(&mut d, "Verschieben 2", b, DVec3::Y);
    d.set_marker(2).unwrap();
    let diff = kombinieren(&mut d, a, b, BoolOp::Difference);
    assert_eq!(kind_of(&d, ma).consumed_bodies(), vec![body(diff)]);
    assert_eq!(kind_of(&d, mb).consumed_bodies(), vec![body(b)]);
    d.set_marker(d.features().len()).unwrap();
    assert_eq!(status(&d, diff), FeatureStatus::Ok);
    assert_eq!(status(&d, ma), FeatureStatus::Ok);
    assert!(
        matches!(status(&d, mb), FeatureStatus::Error(_)),
        "{:?}",
        status(&d, mb)
    );
}

/// Umgehängte Features bekommen eine neue Version und rechnen neu; Unbeteiligte kommen aus dem
/// Zwischenspeicher.
#[test]
fn umgehaengte_haben_neue_version_unbeteiligte_werden_wiederverwendet() {
    let (mut d, [x, y, c, z]) = vereinigen_model();
    let (vc, vz) = (version(&d, c), version(&d, z));
    let f = verrunden_auf(&mut d, x);
    assert_ne!(version(&d, c), vc, "C umgehängt: neue Version");
    assert_eq!(version(&d, z), vz, "Z unbeteiligt");
    let len = d.features().len();
    let report = d.set_marker_with_report(len).unwrap();
    assert!(report.computed.contains(&c), "{report:?}");
    assert!(report.reused.contains(&z), "{report:?}");
    for id in [x, y, f] {
        assert!(report.reused.contains(&id), "{id:?} {report:?}");
    }
}

/// Ein Schritt ohne Verbrauch hängt nichts um; am Ende eingefügt gibt es nichts umzuhängen.
#[test]
fn einfuegen_ohne_verbrauch_und_am_ende_haengt_nichts_um() {
    let (mut d, [x, y, c, z]) = vereinigen_model();
    let before: Vec<(FeatureId, u64, FeatureKind)> = d
        .features()
        .iter()
        .map(|f| (f.id, f.version(), f.kind.clone()))
        .collect();
    let w = quader(&mut d, "Quader 4", 3.0, DVec3::new(0.0, 40.0, 0.0));
    for (id, v, k) in &before {
        assert_eq!(version(&d, *id), *v, "{id:?}");
        assert_eq!(&kind_of(&d, *id), k, "{id:?}");
    }
    // Marker am Ende: ein Verschieben der Spitze hat nichts hinter sich.
    d.set_marker(d.features().len()).unwrap();
    let before: Vec<(FeatureId, u64)> = d.features().iter().map(|f| (f.id, f.version())).collect();
    let m = moved(&mut d, "Verschieben", c, DVec3::X);
    for (id, v) in &before {
        assert_eq!(version(&d, *id), *v, "{id:?}");
    }
    for id in [x, y, c, z, w, m] {
        assert_eq!(status(&d, id), FeatureStatus::Ok, "{id:?}");
    }
}

/// Einfügen und Umhängen sind ein Schritt: `edits` steigt einmal, Rückgängig stellt die alten
/// Bezüge her.
#[test]
fn ein_schritt_rueckgaengig_stellt_alte_bezuege_her() {
    let (mut d, [x, _, c, _]) = vereinigen_model();
    let before = d.snapshot();
    let e0 = d.edit_count();
    verrunden_auf(&mut d, x);
    assert_eq!(d.edit_count(), e0 + 1);
    assert_ne!(kind_of(&d, c), kind_in(&before, c), "umgehängt");
    d.restore(before.clone()).unwrap();
    assert_eq!(kind_of(&d, c), kind_in(&before, c));
    d.set_marker(d.features().len()).unwrap();
    assert_eq!(status(&d, c), FeatureStatus::Ok);
    d.check_invariants().unwrap();
}

// -------------------------------------------------------------------------------------------
// TP 5c Task 5: Extrusion mit Operation am Marker eingefügt (Spec §6)

/// Skizze auf XY mit einem Rechteck von (x0, y0) bis (x1, y1).
fn rechteck_skizze(d: &mut Document, x0: f64, y0: f64, x1: f64, y1: f64) -> FeatureId {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::new(x0, y0), DVec2::new(x1, y1))
        .unwrap();
    d.add_feature(
        "Skizze 1",
        FeatureKind::Sketch(SketchFeature {
            sketch: sk,
            plane: SketchPlane::Standard(StandardPlane::XY),
            copies: vec![],
            formulas: Default::default(),
            text_formulas: Default::default(),
        }),
    )
    .unwrap()
}

/// Extrusion der ganzen Skizze von z = −5 um `height` mit Operation und Beteiligten.
fn extrusion_mit(
    d: &mut Document,
    s: FeatureId,
    height: f64,
    op: BodyOp,
    participants: Participants,
) -> FeatureId {
    let refs = d.sketch_of(s).unwrap().profiles().refs;
    d.add_feature(
        "Extrusion 1",
        FeatureKind::Extrude {
            sketch: s,
            profiles: ProfileSel::Refs(refs),
            height,
            taper: 0.0,
            options: Some(Box::new(ExtrudeOptions {
                start: ExtrudeStart::Offset(-5.0),
                op,
                participants,
                ..Default::default()
            })),
        },
    )
    .unwrap()
}

/// Quader A (10³), Skizze, Verschieben M von (A, 0); Marker vor M. Liefert (A, Skizze, M).
fn quader_skizze_verschieben(
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
) -> (Document, FeatureId, FeatureId, FeatureId) {
    let mut d = Document::new();
    let a = quader(&mut d, "Quader 1", 10.0, DVec3::ZERO);
    let s = rechteck_skizze(&mut d, x0, y0, x1, y1);
    let m = moved(&mut d, "Verschieben", a, DVec3::new(0.0, 0.0, 50.0));
    d.set_marker(2).unwrap();
    (d, a, s, m)
}

fn verbinden_umgehaengt(participants: impl Fn(FeatureId) -> Participants) {
    // Werkzeug 10 × 10 × 10 (z −5…5), überlappt A in 5 × 10 × 5 = 250.
    let (mut d, a, s, m) = quader_skizze_verschieben(5.0, 0.0, 15.0, 10.0);
    let edits = d.model_edit_count();
    let e = extrusion_mit(&mut d, s, 10.0, BodyOp::Join, participants(a));
    assert_eq!(d.model_edit_count(), edits + 1, "ein Rückgängig-Schritt");
    assert_eq!(status(&d, e), FeatureStatus::Ok);
    assert_eq!(kind_of(&d, m).consumed_bodies(), vec![body(e)]);
    d.set_marker(d.features().len()).unwrap();
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    let v = volume(d.body(body(m)).unwrap());
    assert!((v - 1750.0).abs() < 1e-2, "Volumen {v}");
    d.check_invariants().unwrap();
}

#[test]
fn insert_join_at_marker_rewires_later_move() {
    verbinden_umgehaengt(|a| Participants::Fixed(vec![body(a)]));
}

#[test]
fn insert_join_with_auto_participants_rewires_later_move() {
    verbinden_umgehaengt(|_| Participants::Auto);
}

#[test]
fn insert_cut_removing_the_body_at_marker_is_a_named_error() {
    // Das Werkzeug umschließt A ganz: A ist weggeschnitten, es gibt keinen Körper für M.
    let (mut d, a, s, m) = quader_skizze_verschieben(-5.0, -5.0, 15.0, 15.0);
    let e = extrusion_mit(
        &mut d,
        s,
        20.0,
        BodyOp::Cut,
        Participants::Fixed(vec![body(a)]),
    );
    assert_eq!(status(&d, e), FeatureStatus::Ok);
    // Der Bezug zeigt nie still auf einen anderen Körper.
    assert_eq!(kind_of(&d, m).consumed_bodies(), vec![body(a)]);
    d.set_marker(d.features().len()).unwrap();
    let expected = FeatureError::BodyNotFound {
        feature: a.0,
        index: 0,
    }
    .to_string();
    assert_eq!(status(&d, m), FeatureStatus::Error(expected));
    assert!(d.body(body(m)).is_none());
    d.check_invariants().unwrap();
}

#[test]
fn insert_new_body_extrusion_at_marker_changes_nothing_later() {
    let (mut d, a, s, m) = quader_skizze_verschieben(5.0, 0.0, 15.0, 10.0);
    let before = version(&d, m);
    let e = extrusion_mit(&mut d, s, 10.0, BodyOp::NewBody, Participants::Auto);
    assert_eq!(status(&d, e), FeatureStatus::Ok);
    assert_eq!(kind_of(&d, m).consumed_bodies(), vec![body(a)]);
    assert_eq!(version(&d, m), before, "keine neue Version");
    d.set_marker(d.features().len()).unwrap();
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    d.check_invariants().unwrap();
}
