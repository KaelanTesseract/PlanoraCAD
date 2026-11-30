//! Stückliste im Dokument: stabile Körperkennung, Zeilen, Zelltexte, eigene Zeilentexte
//! (Teilprojekt 3c-2, Task 2).

use planora_drawing::sheet_info::{FieldValue, NotesValue, ProjectInfo};
use planora_drawing::{BodyKey, PartsRow, RowOverride};
use planora_exchange::{ExchangeMesh, MeshTransform};
use planora_feature::*;
use planora_kernel::blend::topo::{edge_uses, face_name};
use planora_kernel::{BoolOp, Edge, Id, Solid};
use planora_math::{DVec3, Tolerance};
use std::sync::Arc;

fn bx_at(size: DVec3, origin: DVec3) -> FeatureKind {
    FeatureKind::Box { size, origin }
}

fn cube(d: &mut Document, name: &str) -> FeatureId {
    d.add_feature(name, bx_at(DVec3::splat(10.0), DVec3::ZERO))
        .unwrap()
}

fn body(f: FeatureId) -> BodyRef {
    BodyRef {
        feature: f,
        index: 0,
    }
}

fn key(f: FeatureId) -> BodyKey {
    BodyKey {
        feature: f.0,
        index: 0,
    }
}

fn row(pos: u32, name: &str, qty: u32, keys: Vec<BodyKey>) -> PartsRow {
    PartsRow {
        pos,
        name: name.to_string(),
        qty,
        keys,
    }
}

fn name_override(t: &str) -> RowOverride {
    RowOverride {
        name: FieldValue::Text(t.to_string()),
        ..RowOverride::default()
    }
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

fn edge_ref(doc: &Document, r: BodyRef, a: &str, b: &str) -> EdgeRef {
    let s = doc.body(r).unwrap();
    EdgeRef::from_edge(s, edge_between(s, a, b), &Tolerance::default()).unwrap()
}

fn project_with_material(m: FieldValue) -> ProjectInfo {
    ProjectInfo {
        login: "dennis".into(),
        owner: FieldValue::Auto,
        creator: FieldValue::Auto,
        checked: FieldValue::Auto,
        approved: FieldValue::Auto,
        material: m,
        tolerance: FieldValue::Auto,
        notes: NotesValue::Auto,
    }
}

#[test]
fn identity_survives_move_fillet_boolean() {
    let mut d = Document::new();
    let a = cube(&mut d, "Platte");
    let b = d
        .add_feature(
            "Stift",
            bx_at(DVec3::new(2.0, 2.0, 2.0), DVec3::new(30.0, 0.0, 0.0)),
        )
        .unwrap();
    let moved = d
        .add_feature(
            "Verschieben",
            FeatureKind::Move {
                body: body(a),
                delta: DVec3::new(5.0, 0.0, 0.0),
            },
        )
        .unwrap();
    let edge = edge_ref(&d, body(moved), "Deckel", "Wand 1");
    let rounded = d
        .add_feature(
            "Rundung",
            FeatureKind::Verrunden {
                body: body(moved),
                edges: vec![edge],
                art: BlendArt::Rundung { radius: 1.0 },
                tangentenkette: true,
            },
        )
        .unwrap();
    let joined = d
        .add_feature(
            "Vereinigung",
            FeatureKind::Boolean {
                target: body(rounded),
                tool: body(b),
                op: BoolOp::Union,
            },
        )
        .unwrap();
    assert_eq!(d.feature(joined).unwrap().status, FeatureStatus::Ok);
    let result = body(joined);
    assert_eq!(
        d.body_key(result),
        BodyKey {
            feature: a.0,
            index: 0
        }
    );
    // Auch jede Zwischenstufe führt zum Ursprung.
    assert_eq!(d.body_key(body(moved)), key(a));
    assert_eq!(d.body_key(body(rounded)), key(a));
    // Verschieben und Verrunden benennen den Körper nicht um; die Boolesche Operation schon.
    assert_eq!(d.body_display_name(body(moved)).as_deref(), Some("Platte"));
    assert_eq!(
        d.body_display_name(body(rounded)).as_deref(),
        Some("Platte")
    );
    assert_eq!(d.body_display_name(result).as_deref(), Some("Vereinigung"));
    // Das Werkzeug ist nach der Operation kein eigener Körper mehr.
    assert_eq!(d.row_of(key(b)), None);
    assert_eq!(
        d.parts_rows(),
        vec![row(
            1,
            &d.body_display_name(result).unwrap(),
            1,
            vec![key(a)]
        )]
    );
}

#[test]
fn rename_and_reorder_keep_keys() {
    let mut d = Document::new();
    let f1 = cube(&mut d, "Eins");
    let f2 = cube(&mut d, "Zwei");
    let f3 = cube(&mut d, "Drei");
    assert_eq!(d.row_of(key(f3)), Some(3));
    d.rename(f2, "Mitte").unwrap();
    assert_eq!(d.body_key(body(f2)), key(f2));
    assert_eq!(
        d.parts_rows(),
        vec![
            row(1, "Eins", 1, vec![key(f1)]),
            row(2, "Mitte", 1, vec![key(f2)]),
            row(3, "Drei", 1, vec![key(f3)]),
        ]
    );
    d.delete(f1).unwrap();
    assert_eq!(d.body_key(body(f3)), key(f3));
    assert_eq!(d.row_of(key(f3)), Some(2));
    assert_eq!(d.row_of(key(f1)), None);
}

#[test]
fn grouping_and_quantity() {
    let mut d = Document::new();
    let k1 = cube(&mut d, "Bolzen");
    let k2 = cube(&mut d, "Platte");
    let k3 = cube(&mut d, "Bolzen");
    assert_eq!(
        d.parts_rows(),
        vec![
            row(1, "Bolzen", 2, vec![key(k1), key(k3)]),
            row(2, "Platte", 1, vec![key(k2)]),
        ]
    );
    assert_eq!(d.row_of(key(k3)), Some(1));
    assert_eq!(d.row_of(key(k2)), Some(2));
    // Menge steht in den Zellen.
    let cells = d.parts_cells();
    assert_eq!(cells[0][2], "2");
    assert_eq!(cells[1][2], "1");
}

#[test]
fn meshes_and_suppressed_are_not_rows() {
    let mut d = Document::new();
    let a = cube(&mut d, "Sichtbar");
    let s = cube(&mut d, "Weg");
    let mesh = Arc::new(ExchangeMesh {
        positions: vec![
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [0.0, 10.0, 0.0],
            [0.0, 0.0, 10.0],
        ],
        indices: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
    });
    let m = d
        .add_mesh_body("Netz", mesh, MeshTransform::IDENTITY)
        .unwrap();
    d.set_suppressed(s, true).unwrap();
    assert_eq!(d.parts_rows(), vec![row(1, "Sichtbar", 1, vec![key(a)])]);
    assert_eq!(d.row_of(key(m)), None);
    assert_eq!(d.row_of(key(s)), None);
}

#[test]
fn overrides_by_key() {
    let mut d = Document::new();
    let a = cube(&mut d, "Platte");
    let model_edits = d.model_edit_count();
    assert_eq!(d.edit_count(), d.model_edit_count());
    let before = d.edit_count();

    d.set_parts_override(key(a), name_override("Grundplatte"))
        .unwrap();
    assert_eq!(d.edit_count(), before + 1);
    assert_eq!(d.model_edit_count(), model_edits);
    assert_eq!(d.parts_cells()[0][1], "Grundplatte");
    // Gleicher Wert zählt nicht.
    d.set_parts_override(key(a), name_override("Grundplatte"))
        .unwrap();
    assert_eq!(d.edit_count(), before + 1);
    // Der Text hängt an der Kennung, nicht am Namen.
    d.rename(a, "Anders").unwrap();
    assert_eq!(d.parts_cells()[0][1], "Grundplatte");
    assert_eq!(d.parts_rows()[0].name, "Anders");
    // Neuer Wert zählt.
    let edits = d.edit_count();
    d.set_parts_override(key(a), name_override("Sockel"))
        .unwrap();
    assert_eq!(d.edit_count(), edits + 1);
    assert_eq!(d.parts_cells()[0][1], "Sockel");
    // Alles automatisch: Eintrag fällt weg.
    let edits = d.edit_count();
    d.set_parts_override(key(a), RowOverride::default())
        .unwrap();
    assert!(d.parts_overrides().is_empty());
    assert_eq!(d.edit_count(), edits + 1);
    assert_eq!(d.parts_cells()[0][1], "Anders");
    // Nochmals automatisch ohne Eintrag: keine Änderung.
    d.set_parts_override(key(a), RowOverride::default())
        .unwrap();
    assert_eq!(d.edit_count(), edits + 1);

    // Zu lang: Fehler, Dokument unverändert.
    d.set_parts_override(key(a), name_override("Alu")).unwrap();
    let edits = d.edit_count();
    let overrides = d.parts_overrides().clone();
    let long = "x".repeat(61);
    assert!(d.set_parts_override(key(a), name_override(&long)).is_err());
    assert_eq!(d.edit_count(), edits);
    assert_eq!(d.parts_overrides(), &overrides);
    let ok60 = "x".repeat(60);
    d.set_parts_override(key(a), name_override(&ok60)).unwrap();

    // Höchstens 1000 Schlüssel.
    let mut d = Document::new();
    for i in 0..1000u64 {
        d.set_parts_override(
            BodyKey {
                feature: i + 1,
                index: 0,
            },
            name_override("A"),
        )
        .unwrap();
    }
    let edits = d.edit_count();
    let extra = BodyKey {
        feature: 5000,
        index: 0,
    };
    assert!(d.set_parts_override(extra, name_override("A")).is_err());
    assert_eq!(d.parts_overrides().len(), 1000);
    assert_eq!(d.edit_count(), edits);
    // Ein vorhandener Schlüssel lässt sich weiter ändern.
    d.set_parts_override(
        BodyKey {
            feature: 1,
            index: 0,
        },
        name_override("B"),
    )
    .unwrap();
}

#[test]
fn cells_defaults() {
    let mut d = Document::new();
    let a = cube(&mut d, "Platte");
    // Automatisch: das physische Material des Körpers (ohne Zuweisung keines: „–“).
    assert_eq!(
        de(|| d.parts_cells()),
        vec![["1", "Platte", "1", "–", ""].map(String::from)]
    );
    d.set_project_info(project_with_material(FieldValue::Text("S235".into())))
        .unwrap();
    assert_eq!(d.parts_cells()[0][3], "S235");
    // Projektangabe automatisch: wieder das Material des Körpers.
    d.set_project_info(project_with_material(FieldValue::Auto))
        .unwrap();
    assert_eq!(de(|| d.parts_cells())[0][3], "–");
    d.set_project_info(project_with_material(FieldValue::Text("S235".into())))
        .unwrap();
    d.set_parts_override(
        key(a),
        RowOverride {
            material: FieldValue::Text("Alu".into()),
            note: FieldValue::Text("lackiert".into()),
            qty: FieldValue::Text("2 Stk.".into()),
            ..RowOverride::default()
        },
    )
    .unwrap();
    assert_eq!(
        d.parts_cells(),
        vec![["1", "Platte", "2 Stk.", "Alu", "lackiert"].map(String::from)]
    );
}

#[test]
fn boolean_split_has_own_key() {
    // Der Kern liefert heute je Boolescher Operation einen Körper; die Kennung muss aber auch
    // für weitere Ergebnisse (Index >= 1) eindeutig sein, ohne dass sie schon vorkommen.
    let mut d = Document::new();
    let plate = cube(&mut d, "Platte");
    let tool = d
        .add_feature(
            "Nut",
            bx_at(DVec3::new(4.0, 30.0, 10.0), DVec3::new(8.0, -5.0, -2.0)),
        )
        .unwrap();
    let cut = d
        .add_feature(
            "Schnitt",
            FeatureKind::Boolean {
                target: body(plate),
                tool: body(tool),
                op: BoolOp::Difference,
            },
        )
        .unwrap();
    assert_eq!(
        d.body_key(BodyRef {
            feature: cut,
            index: 1
        }),
        BodyKey {
            feature: cut.0,
            index: 1
        }
    );
    assert_eq!(
        d.body_key(BodyRef {
            feature: cut,
            index: 2
        }),
        BodyKey {
            feature: cut.0,
            index: 2
        }
    );
    // Index 0 folgt dem Ziel.
    assert_eq!(d.body_key(body(cut)), key(plate));
}

#[test]
fn snapshot_round_trip_keeps_overrides() {
    let mut d = Document::new();
    let a = cube(&mut d, "Platte");
    d.set_parts_override(key(a), name_override("Grundplatte"))
        .unwrap();
    let snap = d.snapshot();
    assert_eq!(snap.parts_overrides.len(), 1);
    let loaded = Document::from_snapshot(snap.clone(), 0.05).unwrap();
    assert_eq!(loaded.edit_count(), 0);
    assert_eq!(loaded.parts_overrides(), d.parts_overrides());
    assert_eq!(loaded.parts_cells(), d.parts_cells());

    let mut bad = snap.clone();
    bad.parts_overrides
        .insert(key(a), name_override(&"x".repeat(61)));
    assert!(Document::from_snapshot(bad, 0.05).is_err());

    let mut too_many = snap;
    for i in 0..1001u64 {
        too_many.parts_overrides.insert(
            BodyKey {
                feature: 100 + i,
                index: 0,
            },
            name_override("A"),
        );
    }
    assert!(Document::from_snapshot(too_many, 0.05).is_err());
}

#[test]
fn suppress_and_restore() {
    let mut d = Document::new();
    let a = cube(&mut d, "Platte");
    let b = cube(&mut d, "Zweite");
    d.set_parts_override(key(a), name_override("Grundplatte"))
        .unwrap();
    assert_eq!(d.parts_cells()[0][1], "Grundplatte");
    d.set_suppressed(a, true).unwrap();
    assert_eq!(d.row_of(key(a)), None);
    assert_eq!(d.row_of(key(b)), Some(1));
    assert_eq!(d.parts_overrides().len(), 1, "Eintrag bleibt");
    d.set_suppressed(a, false).unwrap();
    assert_eq!(d.row_of(key(a)), Some(1));
    assert_eq!(d.parts_cells()[0][1], "Grundplatte");
}

#[test]
fn moved_and_filleted_body_keeps_row_name_while_visible() {
    let mut d = Document::new();
    let a = cube(&mut d, "Platte");
    let moved = d
        .add_feature(
            "Verschieben",
            FeatureKind::Move {
                body: body(a),
                delta: DVec3::new(5.0, 0.0, 0.0),
            },
        )
        .unwrap();
    assert_eq!(d.parts_rows(), vec![row(1, "Platte", 1, vec![key(a)])]);
    let edge = edge_ref(&d, body(moved), "Deckel", "Wand 1");
    d.add_feature(
        "Rundung",
        FeatureKind::Verrunden {
            body: body(moved),
            edges: vec![edge],
            art: BlendArt::Rundung { radius: 1.0 },
            tangentenkette: true,
        },
    )
    .unwrap();
    assert_eq!(d.parts_rows(), vec![row(1, "Platte", 1, vec![key(a)])]);
}

#[test]
fn pos_is_the_running_row_number_after_a_merged_row() {
    let mut d = Document::new();
    let b1 = cube(&mut d, "Bolzen");
    let b2 = cube(&mut d, "Bolzen");
    let p = cube(&mut d, "Platte");
    assert_eq!(
        d.parts_rows(),
        vec![
            row(1, "Bolzen", 2, vec![key(b1), key(b2)]),
            row(2, "Platte", 1, vec![key(p)]),
        ]
    );
    assert_eq!(d.row_of(key(p)), Some(2));
    assert_eq!(d.parts_cells()[1][0], "2");
}

#[test]
fn merged_row_shows_the_override_of_its_first_body() {
    let mut d = Document::new();
    let b1 = cube(&mut d, "Bolzen");
    let b2 = cube(&mut d, "Bolzen");
    d.set_parts_override(key(b1), name_override("Erster"))
        .unwrap();
    d.set_parts_override(key(b2), name_override("Zweiter"))
        .unwrap();
    let cells = d.parts_cells();
    assert_eq!(cells.len(), 1);
    assert_eq!(cells[0][1], "Erster");
    // Nur am zweiten Körper: die Zeile zeigt ihn nicht.
    d.set_parts_override(key(b1), RowOverride::default())
        .unwrap();
    assert_eq!(d.parts_cells()[0][1], "Bolzen");
}

#[test]
fn grouping_is_by_exact_name() {
    let mut d = Document::new();
    cube(&mut d, "Bolzen");
    cube(&mut d, "bolzen");
    cube(&mut d, "Bolzen ");
    let rows = d.parts_rows();
    let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["Bolzen", "bolzen", "Bolzen "]);
    assert!(rows.iter().all(|r| r.qty == 1));
}

#[test]
fn snapshot_override_limit_boundary() {
    let snap = Document::new().snapshot();
    let fill = |n: u64| {
        let mut s = snap.clone();
        for i in 0..n {
            s.parts_overrides.insert(
                BodyKey {
                    feature: 100 + i,
                    index: 0,
                },
                name_override("A"),
            );
        }
        s
    };
    assert!(Document::from_snapshot(fill(1000), 0.05).is_ok());
    assert!(Document::from_snapshot(fill(1001), 0.05).is_err());
}

#[test]
fn hidden_bodies_are_not_in_the_parts_list() {
    let mut d = Document::new();
    let a = d
        .add_feature("A", bx_at(DVec3::splat(10.0), DVec3::ZERO))
        .unwrap();
    let b = d
        .add_feature("B", bx_at(DVec3::splat(10.0), DVec3::new(30.0, 0.0, 0.0)))
        .unwrap();
    let c = d
        .add_feature("C", bx_at(DVec3::splat(10.0), DVec3::new(60.0, 0.0, 0.0)))
        .unwrap();
    assert_eq!(d.parts_rows().len(), 3);
    assert_eq!(d.parts_hidden_count(), 0);
    let mut v = d.visibility().clone();
    v.bodies.insert(key(b));
    d.set_visibility(v);
    assert_eq!(
        d.parts_rows(),
        vec![row(1, "A", 1, vec![key(a)]), row(2, "C", 1, vec![key(c)])],
        "wie Fusion gewünscht: ausgeblendete Körper zählen nicht"
    );
    assert_eq!(d.parts_hidden_count(), 1);
    let mut v = d.visibility().clone();
    v.bodies.clear();
    d.set_visibility(v);
    assert_eq!(d.parts_rows().len(), 3);
    assert_eq!(d.parts_hidden_count(), 0);
}

#[test]
fn hidden_bodies_folder_empties_the_parts_list() {
    let mut d = Document::new();
    for (i, n) in ["A", "B", "C"].iter().enumerate() {
        d.add_feature(
            *n,
            bx_at(DVec3::splat(10.0), DVec3::new(30.0 * i as f64, 0.0, 0.0)),
        )
        .unwrap();
    }
    let mut v = d.visibility().clone();
    v.folders.bodies = true;
    d.set_visibility(v);
    assert!(d.parts_rows().is_empty());
    assert_eq!(d.parts_hidden_count(), 3);
}

// --- Material 10b, Aufgabe 7: Werkstoff aus dem physischen Material der Körper ---

fn lib(id: &str) -> planora_material::Material {
    planora_material::builtin(id).unwrap().clone()
}

fn de<R>(f: impl FnOnce() -> R) -> R {
    planora_i18n::with_lang(&planora_i18n::german(), f)
}

#[test]
fn parts_material_per_row() {
    let mut d = Document::new();
    let _platte = cube(&mut d, "Platte");
    let stift = cube(&mut d, "Stift");
    d.assign_material(&[key(stift)], &lib("pla"));
    let cells = de(|| d.parts_cells());
    assert_eq!(cells[0][3], "–", "Platte ohne Material");
    assert_eq!(cells[1][3], "PLA");
}

#[test]
fn row_with_mixed_materials_joins() {
    let mut d = Document::new();
    let b1 = cube(&mut d, "Bolzen");
    let b2 = cube(&mut d, "Bolzen");
    let b3 = cube(&mut d, "Bolzen");
    d.assign_material(&[key(b2), key(b3)], &lib("pla"));
    let cells = de(|| d.parts_cells());
    assert_eq!(cells.len(), 1);
    // Gemischt ohne/mit Material: nur die vorhandenen Namen.
    assert_eq!(cells[0][3], "PLA");
    // Jeder Name einmal, in der Reihenfolge der Körper.
    d.assign_material(&[key(b1)], &lib("steel"));
    assert_eq!(de(|| d.parts_cells())[0][3], "Stahl, PLA");
}

#[test]
fn manual_project_material_wins() {
    let mut d = Document::new();
    let _a = cube(&mut d, "Platte");
    let b = cube(&mut d, "Stift");
    d.assign_material(&[key(b)], &lib("pla"));
    d.set_project_info(project_with_material(FieldValue::Text("S235".into())))
        .unwrap();
    let cells = de(|| d.parts_cells());
    assert_eq!(cells[0][3], "S235");
    assert_eq!(cells[1][3], "S235");
    // Wieder automatisch: die Materialien der Körper.
    d.set_project_info(project_with_material(FieldValue::Auto))
        .unwrap();
    let cells = de(|| d.parts_cells());
    assert_eq!(cells[0][3], "–");
    assert_eq!(cells[1][3], "PLA");
}

#[test]
fn cell_override_wins() {
    let mut d = Document::new();
    let a = cube(&mut d, "Platte");
    d.assign_material(&[key(a)], &lib("pla"));
    d.set_project_info(project_with_material(FieldValue::Text("S235".into())))
        .unwrap();
    d.set_parts_override(
        key(a),
        RowOverride {
            material: FieldValue::Text("Alu".into()),
            ..RowOverride::default()
        },
    )
    .unwrap();
    assert_eq!(de(|| d.parts_cells())[0][3], "Alu");
}

#[test]
fn sheet_material_uniform_and_various() {
    let mut d = Document::new();
    // Ohne Körper: Strich.
    assert_eq!(de(|| d.sheet_material_auto(&[])), "–");
    let a = cube(&mut d, "Platte");
    let b = cube(&mut d, "Stift");
    d.assign_material(&[key(a), key(b)], &lib("steel"));
    assert_eq!(de(|| d.sheet_material_auto(&[key(a), key(b)])), "Stahl");
    assert_eq!(de(|| d.title_material_auto()), "Stahl");
    d.assign_material(&[key(b)], &lib("pla"));
    assert_eq!(
        de(|| d.sheet_material_auto(&[key(a), key(b)])),
        "verschieden"
    );
    assert_eq!(de(|| d.sheet_material_auto(&[key(b)])), "PLA");
    assert_eq!(de(|| d.title_material_auto()), "verschieden");
    // Ausgeblendete Körper zählen nicht (die Zeichnung zeigt sie nicht).
    let mut v = d.visibility().clone();
    v.bodies.insert(key(a));
    d.set_visibility(v);
    assert_eq!(d.shown_body_keys(), vec![key(b)]);
    assert_eq!(de(|| d.title_material_auto()), "PLA");
}

#[test]
fn english_names() {
    let mut d = Document::new();
    let a = cube(&mut d, "Platte");
    let b = cube(&mut d, "Stift");
    let en = |f: &dyn Fn() -> String| planora_i18n::with_lang(&planora_i18n::english(), f);
    d.assign_material(&[key(a), key(b)], &lib("steel"));
    assert_eq!(en(&|| d.parts_cells()[0][3].clone()), "Steel");
    assert_eq!(en(&|| d.title_material_auto()), "Steel");
    d.assign_material(&[key(b)], &lib("pla"));
    assert_eq!(en(&|| d.sheet_material_auto(&[key(a), key(b)])), "various");
}

#[test]
fn parts_and_title_show_dash_without_material() {
    // Spec §6: Stückliste „–“ ohne Material; Schriftfeld „–“, wenn keiner der sichtbaren Körper
    // ein Material hat, sonst der Name bzw. „verschieden“ (Körper ohne Material zählen nicht).
    let mut d = Document::new();
    let a = cube(&mut d, "Platte");
    let b = cube(&mut d, "Stift");
    let cells = de(|| d.parts_cells());
    assert_eq!((cells[0][3].as_str(), cells[1][3].as_str()), ("–", "–"));
    assert_eq!(de(|| d.row_material(&[key(a)])), "–");
    assert_eq!(de(|| d.sheet_material_auto(&[key(a), key(b)])), "–");
    assert_eq!(de(|| d.title_material_auto()), "–");
    // Einer mit Material: dessen Name.
    d.assign_material(&[key(b)], &lib("pla"));
    assert_eq!(de(|| d.title_material_auto()), "PLA");
    // Zwei verschiedene: „verschieden“.
    d.assign_material(&[key(a)], &lib("abs"));
    assert_eq!(de(|| d.title_material_auto()), "verschieden");
    // Material wieder entfernt: zurück auf „–“.
    d.remove_material(&[key(a), key(b)]);
    assert_eq!(de(|| d.title_material_auto()), "–");
    assert_eq!(de(|| d.parts_cells())[0][3], "–");
    // Die manuelle Projektangabe gewinnt wie bisher.
    d.set_project_info(project_with_material(FieldValue::Text("S235".into())))
        .unwrap();
    assert_eq!(d.parts_cells()[0][3], "S235");
}
