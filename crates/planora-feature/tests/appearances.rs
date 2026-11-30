//! Erscheinungsbild im Dokument (Spec §7–§9, Task 4): Körper- und Flächen-Überschreibungen,
//! Ersetzen, eigene Farben, Rückfall bei nicht auffindbarer Flächenmarke. Jede Änderung ist ein
//! Schritt ohne Neuberechnung (wie Material 10b).

use planora_drawing::BodyKey;
use planora_feature::*;
use planora_kernel::{Face, Id, Solid};
use planora_material::{Appearance, Gloss, builtin, builtin_appearance};
use planora_math::{DVec3, Tolerance};

fn cube(d: &mut Document, name: &str) -> FeatureId {
    d.add_feature(
        name,
        FeatureKind::Box {
            size: DVec3::splat(10.0),
            origin: DVec3::ZERO,
        },
    )
    .unwrap()
}

fn key(f: FeatureId) -> BodyKey {
    BodyKey {
        feature: f.0,
        index: 0,
    }
}

fn solid(d: &Document, f: FeatureId) -> &Solid {
    d.body(BodyRef {
        feature: f,
        index: 0,
    })
    .unwrap()
}

/// Die ersten beiden Flächen des Würfels `f` mit ihrer stabilen Marke.
fn faces(d: &Document, f: FeatureId) -> Vec<(Id<Face>, FaceRef)> {
    let s = solid(d, f);
    s.faces
        .iter()
        .take(2)
        .map(|(id, _)| {
            (
                id,
                FaceRef::from_face(s, id, &Tolerance::default()).unwrap(),
            )
        })
        .collect()
}

fn app(id: &str) -> Appearance {
    builtin_appearance(id).unwrap().clone()
}

#[test]
fn body_override_one_step() {
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    assert!(d.appearances().is_default());
    assert_eq!(d.body_appearance(key(a)), None);
    let n = d.edit_count();
    let model = d.model_edit_count();
    let red = app("paint-red");
    d.assign_appearance(&[key(a)], &red);
    assert_eq!(d.edit_count(), n + 1, "ein Schritt");
    assert_eq!(d.model_edit_count(), model, "keine Neuberechnung");
    assert_eq!(d.body_appearance(key(a)).unwrap().color, red.color);
    assert_eq!(d.appearances().bodies.get(&key(a)), Some(&red.id));
    assert!(d.appearances().in_design.iter().any(|x| x.id == red.id));
    // Dasselbe noch einmal ändert nichts.
    d.assign_appearance(&[key(a)], &red);
    assert_eq!(d.edit_count(), n + 1);
    // Ein Material-Eintrag als Überschreibung: folgt der Material-Kopie, keine eigene Kopie.
    let steel = builtin("steel").unwrap().clone();
    d.assign_material(&[key(a)], &steel);
    d.assign_appearance(&[key(a)], &steel.appearance());
    assert_eq!(d.body_appearance(key(a)).unwrap().id, "mat:steel");
    assert!(
        !d.appearances()
            .in_design
            .iter()
            .any(|x| x.id == "mat:steel")
    );
}

#[test]
fn face_override_keeps_with_body_override() {
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    let f = faces(&d, a);
    let blue = app("paint-blue");
    let red = app("paint-red");
    let n = d.edit_count();
    d.assign_face_appearance(&[(key(a), f[0].1.clone())], &blue);
    assert_eq!(d.edit_count(), n + 1);
    assert_eq!(d.face_appearance(key(a), f[0].0).unwrap().id, blue.id);
    assert_eq!(d.face_appearance(key(a), f[1].0), None);
    // Körper-Zuweisung lässt die Flächen-Überschreibung stehen (Spec §7).
    d.assign_appearance(&[key(a)], &red);
    assert_eq!(d.appearances().faces.len(), 1);
    assert_eq!(d.face_appearance(key(a), f[0].0).unwrap().id, blue.id);
    assert_eq!(d.body_appearance(key(a)).unwrap().id, red.id);
    // Dieselbe Fläche erneut: ersetzt den Eintrag statt einen zweiten anzulegen.
    d.assign_face_appearance(&[(key(a), f[0].1.clone())], &red);
    assert_eq!(d.appearances().faces.len(), 1);
    assert_eq!(d.face_appearance(key(a), f[0].0).unwrap().id, red.id);
    // Eine Flächen-Überschreibung einzeln entfernen.
    let n = d.edit_count();
    d.remove_face_appearance(key(a), &f[0].1);
    assert_eq!(d.edit_count(), n + 1);
    assert!(d.appearances().faces.is_empty());
}

#[test]
fn remove_appearance_clears_body_and_faces() {
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    let b = cube(&mut d, "B");
    let fa = faces(&d, a);
    let fb = faces(&d, b);
    let red = app("paint-red");
    d.assign_appearance(&[key(a), key(b)], &red);
    d.assign_face_appearance(
        &[
            (key(a), fa[0].1.clone()),
            (key(a), fa[1].1.clone()),
            (key(b), fb[0].1.clone()),
        ],
        &app("paint-blue"),
    );
    let steel = builtin("steel").unwrap().clone();
    d.assign_material(&[key(a)], &steel);
    let n = d.edit_count();
    d.remove_appearance(&[key(a)]);
    assert_eq!(d.edit_count(), n + 1, "ein Schritt für Körper und Flächen");
    assert_eq!(d.body_appearance(key(a)), None);
    assert!(d.appearances().faces.iter().all(|f| f.body == key(b)));
    assert_eq!(d.appearances().faces.len(), 1);
    assert_eq!(d.body_appearance(key(b)).unwrap().id, red.id);
    // Das Material bleibt.
    assert_eq!(d.body_material(key(a)).unwrap().id, "steel");
    // Ohne Überschreibung ändert nichts.
    d.remove_appearance(&[key(a)]);
    assert_eq!(d.edit_count(), n + 1);
    // „Material entfernen“ fasst das Erscheinungsbild nicht an.
    d.remove_material(&[key(b)]);
    assert_eq!(d.body_appearance(key(b)).unwrap().id, red.id);
}

#[test]
fn replace_changes_all_users() {
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    let b = cube(&mut d, "B");
    let fb = faces(&d, b);
    let red = app("paint-red");
    let green = app("paint-green");
    d.assign_appearance(&[key(a)], &red);
    d.assign_face_appearance(&[(key(b), fb[0].1.clone())], &red);
    let n = d.edit_count();
    d.replace_appearance(&red.id, &green);
    assert_eq!(d.edit_count(), n + 1, "ein Schritt");
    // Der Ziel-Eintrag behält seine Kennung, übernimmt Farbe und Glanz der Quelle.
    let now = d.body_appearance(key(a)).unwrap();
    assert_eq!(now.id, red.id);
    assert_eq!((now.color, now.gloss), (green.color, green.gloss));
    let face = d.face_appearance(key(b), fb[0].0).unwrap();
    assert_eq!((face.id, face.color), (red.id.clone(), green.color));
    // Unbekanntes Ziel ändert nichts.
    d.replace_appearance("gibt-es-nicht", &green);
    assert_eq!(d.edit_count(), n + 1);
}

#[test]
fn replace_material_entry_changes_copy_not_density() {
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    let b = cube(&mut d, "B");
    let steel = builtin("steel").unwrap().clone();
    d.assign_material(&[key(a), key(b)], &steel);
    let gold = app("metal-gold");
    let n = d.edit_count();
    d.replace_appearance("mat:steel", &gold);
    assert_eq!(d.edit_count(), n + 1);
    for k in [key(a), key(b)] {
        let m = d.body_material(k).unwrap();
        assert_eq!(m.id, "steel");
        assert_eq!((m.color, m.gloss), (gold.color, gold.gloss));
        assert_eq!(m.density, steel.density, "Masse unverändert");
    }
    // Die Bibliothek bleibt unberührt.
    assert_ne!(builtin("steel").unwrap().color, gold.color);
    // Direkt an der Material-Kopie.
    d.set_design_material_look("steel", [1, 2, 3], Gloss::Matte);
    assert_eq!(d.body_material(key(a)).unwrap().color, [1, 2, 3]);
    assert_eq!(d.body_material(key(a)).unwrap().gloss, Gloss::Matte);
    assert_eq!(d.edit_count(), n + 2);
    // Ein Material, das das Dokument nicht kennt, ändert nichts.
    d.set_design_material_look("gibt-es-nicht", [1, 2, 3], Gloss::Matte);
    assert_eq!(d.edit_count(), n + 2);
}

#[test]
fn custom_appearance_lifecycle() {
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    let n = d.edit_count();
    let id = d.add_custom_appearance("Mein Rot".into(), [200, 10, 20], Gloss::Glossy);
    assert_eq!(id, "user-app-1");
    assert_eq!(d.edit_count(), n + 1);
    let id2 = d.add_custom_appearance("  Zweite  ".into(), [1, 1, 1], Gloss::Satin);
    assert_eq!(id2, "user-app-2");
    let c = d
        .appearances()
        .in_design
        .iter()
        .find(|x| x.id == id2)
        .unwrap()
        .clone();
    assert_eq!(c.name, "Zweite");
    // Leerer Name: abgelehnt, nichts angelegt.
    assert_eq!(
        d.add_custom_appearance("  ".into(), [1, 1, 1], Gloss::Satin),
        ""
    );
    assert_eq!(d.edit_count(), n + 2);
    // Bearbeiten.
    d.edit_custom_appearance(&id, "Dunkelrot".into(), [100, 0, 0], Gloss::Matte);
    assert_eq!(d.edit_count(), n + 3);
    let custom = d
        .appearances()
        .in_design
        .iter()
        .find(|x| x.id == id)
        .unwrap()
        .clone();
    assert_eq!(
        (custom.name.as_str(), custom.color, custom.gloss),
        ("Dunkelrot", [100, 0, 0], Gloss::Matte)
    );
    // Bibliotheks-Kopien sind nicht „eigen“: Bearbeiten ändert nichts.
    d.assign_appearance(&[key(a)], &app("paint-red"));
    let n2 = d.edit_count();
    d.edit_custom_appearance("paint-red", "X".into(), [0, 0, 0], Gloss::Matte);
    assert_eq!(d.edit_count(), n2);
    // Benutzte nicht entfernen, unbenutzte schon.
    d.assign_appearance(&[key(a)], &custom);
    assert!(!d.remove_unused_appearance(&id));
    assert!(d.remove_unused_appearance(&id2));
    assert!(!d.appearances().in_design.iter().any(|x| x.id == id2));
    assert!(!d.remove_unused_appearance("gibt-es-nicht"));
    // Die nächste Kennung folgt auf die höchste vorhandene.
    let id3 = d.add_custom_appearance("Drei".into(), [3, 3, 3], Gloss::Satin);
    assert_eq!(id3, "user-app-2");
    assert_eq!(d.body_appearance(key(a)).unwrap().id, id);
}

#[test]
fn unresolvable_face_override_falls_back() {
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    let f = faces(&d, a);
    let gone = FaceRef {
        origin: 987_654_321,
        role: "Deckel".into(),
        hint: DVec3::ZERO,
    };
    d.assign_face_appearance(&[(key(a), gone)], &app("paint-blue"));
    // Der Eintrag bleibt stehen, wirkt aber nicht (wie bei Skizzen auf Flächen, Spec §9).
    assert_eq!(d.appearances().faces.len(), 1);
    for (id, _) in &f {
        assert_eq!(d.face_appearance(key(a), *id), None);
    }
    assert!(d.body_face_appearances(key(a), solid(&d, a)).is_empty());
    // Bild und Wiederherstellen behalten den Eintrag.
    let snap = d.snapshot();
    assert_eq!(snap.appearances.faces.len(), 1);
    let back = Document::from_snapshot(snap, 0.05).unwrap();
    assert_eq!(back.appearances().faces.len(), 1);
}

#[test]
fn snapshot_restore_roundtrip_and_check() {
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    let before = d.snapshot();
    d.assign_appearance(&[key(a)], &app("paint-red"));
    let after = d.snapshot();
    assert!(!before.same_content(&after));
    assert!(before.same_model(&after), "zählt nicht zum Modell");
    assert_eq!(d.restore(before).unwrap(), RestoreKind::Annotations);
    assert_eq!(d.body_appearance(key(a)), None);
    d.restore(after).unwrap();
    assert_eq!(d.body_appearance(key(a)).unwrap().id, "paint-red");
    // Eine unbekannte Kennung ist ein Fehler im Bild, kein Panic.
    let mut bad = d.snapshot();
    bad.appearances
        .bodies
        .insert(key(a), "gibt-es-nicht".into());
    assert!(d.restore(bad.clone()).is_err());
    assert!(Document::from_snapshot(bad, 0.05).is_err());
}

/// Befund R1-1: Ein Material, auf das eine Überschreibung `mat:<id>` zeigt, ist benutzt und
/// bleibt im Entwurf; sonst wäre das Bild nicht mehr ladbar.
#[test]
fn material_used_by_appearance_is_not_removed() {
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    let b = cube(&mut d, "B");
    let fb = faces(&d, b);
    let own = planora_material::Material {
        id: "user-1".into(),
        name: "Harz".into(),
        group: planora_material::MaterialGroup::Custom,
        density: 1100.0,
        source: None,
        color: [10, 20, 30],
        gloss: Gloss::Matte,
    };
    d.assign_material(&[key(a)], &own);
    d.assign_appearance(&[key(b)], &own.appearance());
    d.remove_material(&[key(a)]);
    let n = d.edit_count();
    assert!(
        !d.remove_unused_design_material("user-1"),
        "Körper-Überschreibung nutzt es"
    );
    assert_eq!(d.edit_count(), n);
    // Auch über eine Flächen-Überschreibung.
    d.remove_appearance(&[key(b)]);
    d.assign_face_appearance(&[(key(b), fb[0].1.clone())], &own.appearance());
    assert!(
        !d.remove_unused_design_material("user-1"),
        "Flächen-Überschreibung nutzt es"
    );
    // Bild bleibt ladbar, Rückgängig auf diesen Stand klappt.
    let snap = d.snapshot();
    assert!(Document::from_snapshot(snap.clone(), 0.05).is_ok());
    d.restore(snap).unwrap();
    assert_eq!(
        d.face_appearance(key(b), fb[0].0).unwrap().color,
        [10, 20, 30]
    );
    // Ohne Verweis ist es unbenutzt.
    d.remove_appearance(&[key(b)]);
    assert!(d.remove_unused_design_material("user-1"));
    assert!(Document::from_snapshot(d.snapshot(), 0.05).is_ok());
}

/// Befund R1-2: ungültige Flächenmarken und eine volle Liste ändern nichts (nicht halb).
#[test]
fn face_assign_rejects_bad_ref_and_full_list() {
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    let f = faces(&d, a);
    let blue = app("paint-blue");
    let n = d.edit_count();
    let nan = FaceRef {
        hint: DVec3::new(f64::NAN, 0.0, 0.0),
        ..f[0].1.clone()
    };
    let long = FaceRef {
        role: "x".repeat(MAX_MATERIAL_TEXT_CHARS + 1),
        ..f[0].1.clone()
    };
    for bad in [nan, long] {
        d.assign_face_appearance(&[(key(a), f[1].1.clone()), (key(a), bad)], &blue);
        assert_eq!(d.edit_count(), n, "nichts übernommen");
        assert!(d.appearances().is_default());
    }
    // Liste fast voll (Einträge eines anderen Körpers): zwei neue passen nicht, keiner kommt.
    let other = BodyKey {
        feature: 999_999,
        index: 0,
    };
    let mut s = d.snapshot();
    s.appearances.faces = (0..MAX_FACE_APPEARANCES - 1)
        .map(|_| FaceAppearance {
            body: other,
            face: f[0].1.clone(),
            appearance: "paint-blue".into(),
        })
        .collect();
    d.restore(s).unwrap();
    let n = d.edit_count();
    d.assign_face_appearance(&[(key(a), f[0].1.clone()), (key(a), f[1].1.clone())], &blue);
    assert_eq!(d.edit_count(), n);
    assert_eq!(d.appearances().faces.len(), MAX_FACE_APPEARANCES - 1);
    // Einer passt noch.
    d.assign_face_appearance(&[(key(a), f[0].1.clone())], &blue);
    assert_eq!(d.appearances().faces.len(), MAX_FACE_APPEARANCES);
}
