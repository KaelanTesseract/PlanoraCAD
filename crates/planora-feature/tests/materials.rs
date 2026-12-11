//! Physikalisches Material im Dokument (Material 10b, Aufgabe 3): Zuweisung je Körper,
//! Standardmaterial, Kopien „In diesem Entwurf“, Rückgängig über Bilder.

use planora_drawing::BodyKey;
use planora_feature::*;
use planora_material::{Material, MaterialGroup, builtin};
use planora_math::DVec3;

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

fn lib(id: &str) -> Material {
    builtin(id).unwrap().clone()
}

fn user(id: &str, name: &str, density: f64) -> Material {
    Material {
        id: id.into(),
        name: name.into(),
        group: MaterialGroup::Custom,
        density,
        source: None,
        color: planora_material::DEFAULT_COLOR,
        gloss: planora_material::DEFAULT_GLOSS,
    }
}

#[test]
fn body_without_assignment_has_no_material() {
    // Spec §6: ohne Zuweisung und ohne bewusst gesetztes Standardmaterial kein Material (kein
    // stilles Stahl mehr).
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    assert_eq!(d.body_material(key(a)), None);
    assert_eq!(d.default_material(), None);
    assert!(d.materials().is_default());
    // Ein Körper, den es nicht gibt, ebenfalls nicht.
    assert_eq!(
        d.body_material(BodyKey {
            feature: 999,
            index: 7
        }),
        None
    );
}

#[test]
fn deliberate_default_applies_and_can_be_cleared() {
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    let n = d.edit_count();
    let model = d.model_edit_count();
    // Bewusst gesetzt gilt es für Körper ohne Zuweisung, auch Stahl, und ist ein Schritt.
    d.set_default_material(&lib("steel"));
    assert_eq!(d.edit_count(), n + 1);
    assert_eq!(d.model_edit_count(), model, "keine Neuberechnung");
    assert_eq!(d.materials().default.as_deref(), Some("steel"));
    assert_eq!(d.body_material(key(a)).unwrap().id, "steel");
    assert!(
        !d.materials().is_default(),
        "gesetztes Stahl ist ein Eintrag"
    );
    // Eine Zuweisung gewinnt weiter.
    let b = cube(&mut d, "B");
    d.assign_material(&[key(b)], &lib("pla"));
    assert_eq!(d.body_material(key(b)).unwrap().id, "pla");
    // Entfernen: ein Schritt, danach kein Material mehr am Körper ohne Zuweisung.
    let n = d.edit_count();
    let before = d.snapshot();
    d.clear_default_material();
    assert_eq!(d.edit_count(), n + 1);
    assert_eq!(d.materials().default, None);
    assert_eq!(d.default_material(), None);
    assert_eq!(d.body_material(key(a)), None);
    assert_eq!(d.body_material(key(b)).unwrap().id, "pla");
    // Ohne Standard ändert erneutes Entfernen nichts.
    d.clear_default_material();
    assert_eq!(d.edit_count(), n + 1);
    // Rückgängig über das Bild bringt den Standard zurück (ohne Neuberechnung).
    assert_eq!(d.restore(before).unwrap(), RestoreKind::Annotations);
    assert_eq!(d.body_material(key(a)).unwrap().id, "steel");
}

#[test]
fn remove_material_is_one_step() {
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    let b = cube(&mut d, "B");
    let c = cube(&mut d, "C");
    d.assign_material(&[key(a), key(b)], &lib("pla"));
    d.assign_material(&[key(c)], &lib("abs"));
    let n = d.edit_count();
    let model = d.model_edit_count();
    // Zwei Körper auf einmal (der dritte Schlüssel ohne Zuweisung zählt nicht): ein Schritt.
    let none = BodyKey {
        feature: 999,
        index: 0,
    };
    d.remove_material(&[key(a), key(b), none]);
    assert_eq!(d.edit_count(), n + 1);
    assert_eq!(d.model_edit_count(), model, "keine Neuberechnung");
    assert_eq!(d.body_material(key(a)), None);
    assert_eq!(d.body_material(key(b)), None);
    assert_eq!(d.body_material(key(c)).unwrap().id, "abs");
    // Die Kopie bleibt in „In diesem Entwurf“ (wie Fusion) und ist jetzt unbenutzt.
    assert!(d.materials().in_design.iter().any(|m| m.id == "pla"));
    // Nichts zugewiesen: keine Änderung, kein Schritt.
    d.remove_material(&[key(a)]);
    assert_eq!(d.edit_count(), n + 1);
    // Mit Standardmaterial fällt der Körper auf den Standard zurück.
    d.set_default_material(&lib("petg"));
    d.remove_material(&[key(c)]);
    assert_eq!(d.body_material(key(c)).unwrap().id, "petg");
    assert!(d.remove_unused_design_material("pla"));
}

#[test]
fn assign_copies_into_design() {
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    let before = d.edit_count();
    let model_before = d.model_edit_count();
    d.assign_material(&[key(a)], &lib("pla"));
    assert_eq!(d.body_material(key(a)).unwrap().id, "pla");
    assert_eq!(d.materials().in_design.len(), 1);
    assert_eq!(d.materials().in_design[0], lib("pla"));
    // Ein Schritt, keine Neuberechnung.
    assert_eq!(d.edit_count(), before + 1);
    assert_eq!(d.model_edit_count(), model_before);
    // Dasselbe noch einmal ändert nichts.
    d.assign_material(&[key(a)], &lib("pla"));
    assert_eq!(d.edit_count(), before + 1);
    assert_eq!(d.materials().in_design.len(), 1);
}

#[test]
fn assign_then_undo_redo() {
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    let start = d.snapshot();
    d.assign_material(&[key(a)], &lib("aluminium-6061"));
    let assigned = d.snapshot();
    assert!(!start.same_content(&assigned));
    // Material zählt nicht zum Modell: Rückgängig nimmt den Weg ohne Neuberechnung.
    assert!(start.same_model(&assigned));
    let model = d.model_edit_count();
    assert_eq!(d.restore(start.clone()).unwrap(), RestoreKind::Annotations);
    assert_eq!(d.body_material(key(a)), None, "zurück: kein Material");
    assert!(d.materials().is_default());
    assert_eq!(d.model_edit_count(), model);
    assert_eq!(d.restore(assigned).unwrap(), RestoreKind::Annotations);
    assert_eq!(d.body_material(key(a)).unwrap().id, "aluminium-6061");
}

#[test]
fn edit_design_material_changes_all_bodies() {
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    let b = cube(&mut d, "B");
    d.assign_material(&[key(a), key(b)], &user("user-x", "Mein Harz", 1100.0));
    let n = d.edit_count();
    d.edit_design_material("user-x", "Mein Harz 2".into(), 1250.0);
    for k in [key(a), key(b)] {
        let m = d.body_material(k).unwrap();
        assert_eq!((m.name.as_str(), m.density), ("Mein Harz 2", 1250.0));
    }
    assert_eq!(d.edit_count(), n + 1);
    // Gleiche Werte, ungültige Werte, Bibliotheksmaterial: keine Änderung.
    d.edit_design_material("user-x", "Mein Harz 2".into(), 1250.0);
    d.edit_design_material("user-x", "x".into(), f64::NAN);
    d.edit_design_material("user-x", "x".into(), -1.0);
    d.edit_design_material("user-x", "  ".into(), 5.0);
    d.assign_material(&[key(a)], &lib("pla"));
    let n = d.edit_count();
    d.edit_design_material("pla", "Anders".into(), 5.0);
    d.edit_design_material("gibt-es-nicht", "Anders".into(), 5.0);
    assert_eq!(d.edit_count(), n);
    assert_eq!(d.body_material(key(a)).unwrap(), lib("pla"));
}

#[test]
fn cannot_remove_used_material() {
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    d.assign_material(&[key(a)], &lib("pla"));
    d.assign_material(&[key(a)], &lib("abs"));
    let n = d.edit_count();
    // PLA ist nicht mehr zugewiesen, aber noch in der Liste: entfernbar.
    assert!(!d.remove_unused_design_material("abs"), "ABS ist benutzt");
    assert!(
        !d.remove_unused_design_material("steel"),
        "nicht in der Liste"
    );
    assert_eq!(d.edit_count(), n);
    assert!(d.remove_unused_design_material("pla"));
    assert_eq!(d.edit_count(), n + 1);
    assert_eq!(d.materials().in_design.len(), 1);
    // Das gesetzte Standardmaterial zählt als benutzt, auch Stahl.
    d.set_default_material(&lib("petg"));
    assert!(!d.remove_unused_design_material("petg"));
    d.set_default_material(&lib("steel"));
    assert!(!d.remove_unused_design_material("steel"));
    assert!(d.remove_unused_design_material("petg"));
    // Nach „Standardmaterial entfernen“ ist Stahl unbenutzt.
    d.clear_default_material();
    assert!(d.remove_unused_design_material("steel"));
}

#[test]
fn vanished_body_keeps_assignment_and_new_body_gets_default() {
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    d.assign_material(&[key(a)], &lib("brass-cuzn37"));
    d.set_default_material(&lib("pla"));
    let b = cube(&mut d, "B");
    d.delete(a).unwrap();
    // Kein Absturz; die Zuweisung bleibt am alten Schlüssel stehen.
    assert_eq!(d.materials().assigned.get(&key(a)).unwrap(), "brass-cuzn37");
    assert_eq!(d.body_material(key(a)).unwrap().id, "brass-cuzn37");
    // Der neue Körper hat den Standard.
    assert_eq!(d.body_material(key(b)).unwrap().id, "pla");
    // Auch ein Bild davon baut sich wieder auf.
    let s = d.snapshot();
    let back = Document::from_snapshot(s, 0.05).unwrap();
    assert_eq!(back.body_material(key(a)).unwrap().id, "brass-cuzn37");
    assert_eq!(back.body_material(key(b)).unwrap().id, "pla");
}

#[test]
fn foreign_user_material_uses_document_copy() {
    // Eine Datei mit eigenem Material, dessen Kennung auf diesem Rechner nicht bekannt ist.
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    d.assign_material(&[key(a)], &user("user-fremd-7", "Fremdes Harz", 1234.5));
    let loaded = Document::from_snapshot(d.snapshot(), 0.05).unwrap();
    let m = loaded.body_material(key(a)).unwrap();
    assert_eq!(m.id, "user-fremd-7");
    assert_eq!(m.display_name(), "Fremdes Harz");
    assert_eq!(m.density, 1234.5);
    assert!(builtin("user-fremd-7").is_none());
}

#[test]
fn unresolvable_ids_are_rejected_when_building() {
    let d = Document::new();
    let mut s = d.snapshot();
    s.materials.default = Some("gibt-es-nicht".into());
    assert!(Document::from_snapshot(s, 0.05).is_err());
    let mut s = d.snapshot();
    s.materials.assigned.insert(
        BodyKey {
            feature: 1,
            index: 0,
        },
        "user-weg".into(),
    );
    assert!(Document::from_snapshot(s.clone(), 0.05).is_err());
    // Auch beim Rückgängig-Weg ohne Neuberechnung bleibt das Dokument dann unverändert.
    let mut d = Document::new();
    assert!(d.restore(s).is_err());
    assert!(d.materials().is_default());
    // Entwurf: doppelte Kennung, schlechte Dichte.
    let mut s = Document::new().snapshot();
    s.materials.in_design = vec![lib("pla"), lib("pla")];
    assert!(Document::from_snapshot(s, 0.05).is_err());
    let mut s = Document::new().snapshot();
    s.materials.in_design = vec![user("user-a", "A", f64::NAN)];
    assert!(Document::from_snapshot(s, 0.05).is_err());
}

#[test]
fn default_material_roundtrip_and_init_without_step() {
    let mut d = Document::new();
    let (edits, model) = (d.edit_count(), d.model_edit_count());
    d.init_default_material(&lib("pla"));
    assert_eq!(d.default_material().unwrap().id, "pla");
    assert_eq!(d.edit_count(), edits, "Anfangszustand ohne Schritt");
    assert_eq!(d.model_edit_count(), model);
    d.set_default_material(&lib("pla"));
    assert_eq!(d.edit_count(), edits, "gleiches Material: keine Änderung");
    d.set_default_material(&lib("steel"));
    assert_eq!(d.edit_count(), edits + 1);
    // Bewusst gesetztes Stahl ist ein Eintrag (nicht mehr „kein Eintrag“).
    assert_eq!(d.materials().default.as_deref(), Some("steel"));
    assert_eq!(d.default_material().unwrap().id, "steel");
}

#[test]
fn dragging_again_keeps_edited_document_copy() {
    // „Dokument gewinnt“: eine bearbeitete Kopie im Entwurf bleibt, wenn dasselbe Material
    // aus der Bibliothek noch einmal gezogen wird; andere Körper ändern ihre Masse nicht.
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    let b = cube(&mut d, "B");
    d.assign_material(&[key(a)], &user("user-x", "Mein Harz", 1100.0));
    d.edit_design_material("user-x", "Mein Harz 2".into(), 1250.0);
    d.assign_material(&[key(b)], &user("user-x", "Mein Harz", 1100.0));
    for k in [key(a), key(b)] {
        let m = d.body_material(k).unwrap();
        assert_eq!((m.name.as_str(), m.density), ("Mein Harz 2", 1250.0));
    }
    // Auch als Standardmaterial gezogen bleibt die Kopie.
    d.set_default_material(&user("user-x", "Mein Harz", 1100.0));
    assert_eq!(d.default_material().unwrap().density, 1250.0);
    assert_eq!(d.body_material(key(a)).unwrap().density, 1250.0);
}

#[test]
fn file_with_other_library_density_keeps_its_copy() {
    // Eine Datei, deren PLA-Kopie eine andere Dichte hat als die Bibliothek hier.
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    d.assign_material(&[key(a)], &lib("pla"));
    let mut s = d.snapshot();
    s.materials.in_design[0].density = 1300.0;
    let mut loaded = Document::from_snapshot(s, 0.05).unwrap();
    let n = loaded.edit_count();
    loaded.assign_material(&[key(a)], &lib("pla"));
    assert_eq!(loaded.body_material(key(a)).unwrap().density, 1300.0);
    assert_eq!(loaded.edit_count(), n, "erneutes Ziehen ändert nichts");
    loaded.set_default_material(&lib("pla"));
    assert_eq!(loaded.body_material(key(a)).unwrap().density, 1300.0);
    assert_eq!(loaded.default_material().unwrap().density, 1300.0);
}

/// Spec 15: „Aus Bibliothek aktualisieren“ ersetzt die Kopie im Entwurf durch die Werte der
/// Bibliothek (eine Änderung); ohne Kopie, bei gleichen oder ungültigen Werten nichts.
#[test]
fn refresh_design_material_takes_the_library_values() {
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    d.assign_material(&[key(a)], &user("user-x", "Mein Harz", 1100.0));
    d.edit_design_material("user-x", "Alt".into(), 1500.0);
    let mut fresh = user("user-x", "Mein Harz", 1100.0);
    fresh.color = [1, 2, 3];
    let n = d.edit_count();
    assert!(d.refresh_design_material(&fresh));
    assert_eq!(d.body_material(key(a)).unwrap(), fresh);
    assert_eq!(d.edit_count(), n + 1, "eine Änderung");
    assert!(!d.refresh_design_material(&fresh), "schon gleich");
    assert!(
        !d.refresh_design_material(&user("user-y", "Fremd", 900.0)),
        "keine Kopie"
    );
    assert!(
        !d.refresh_design_material(&user("user-x", " ", 900.0)),
        "leerer Name"
    );
    assert!(!d.refresh_design_material(&user("user-x", "X", f64::NAN)));
    assert_eq!(d.edit_count(), n + 1);
    // Bibliotheksmaterial: Farbe der Kopie geändert, Aktualisieren holt die Bibliotheksfarbe.
    d.assign_material(&[key(a)], &lib("pla"));
    d.set_design_material_look("pla", [9, 9, 9], planora_material::Gloss::Matte);
    assert!(d.refresh_design_material(&lib("pla")));
    assert_eq!(d.body_material(key(a)).unwrap(), lib("pla"));
}
