//! Zeitleiste wie Fusion, Task 10: Gruppen im Modell und ihre Pflege (Spec §4.5, §5.3, §5.4).
//! Mitglieder liegen lückenlos hintereinander, Gruppen werden nicht verschachtelt, ein neuer
//! Schritt wird nur zwischen zwei Mitgliedern Mitglied; Gruppen zählen nicht zum Modell.

use planora_feature::plugin_bodies::{ExtrudeDirection, NewPluginBody, NewRecipe, PluginBodyOp};
use planora_feature::*;
use planora_kernel::{Profile, ProfileLoop};
use planora_math::{DVec2, DVec3, Frame};
use std::sync::Arc;

const AUSSEN: DropGroup = DropGroup::Outside;

fn boxed(d: &mut Document, name: &str) -> FeatureId {
    d.add_feature(
        name,
        FeatureKind::Box {
            size: DVec3::new(10.0, 20.0, 5.0),
            origin: DVec3::ZERO,
        },
    )
    .unwrap()
}

/// Fünf Quader A–E (ohne Abhängigkeiten, frei umzuordnen).
fn five() -> (Document, [FeatureId; 5]) {
    let mut d = Document::new();
    let v = ["A", "B", "C", "D", "E"].map(|n| boxed(&mut d, n));
    (d, v)
}

fn ids(d: &Document) -> Vec<FeatureId> {
    d.features().iter().map(|f| f.id).collect()
}

fn members(d: &Document, g: TimelineGroupId) -> Vec<FeatureId> {
    d.timeline_groups().group(g).unwrap().members.clone()
}

fn message(e: FeatureError) -> String {
    match e {
        FeatureError::InvalidInput(m) => m,
        other => panic!("InvalidInput erwartet, nicht {other:?}"),
    }
}

#[test]
fn anlegen_zusammenhaengend_und_nicht() {
    let (mut doc, [a, b, c, d, e]) = five();
    let g = doc.create_timeline_group(&[b, c]).unwrap();
    assert_eq!(doc.timeline_groups().group(g).unwrap().name, "Gruppe1");
    assert_eq!(members(&doc, g), vec![b, c]);
    assert_eq!(doc.timeline_groups().group_of(b), Some(g));
    assert_eq!(doc.timeline_groups().group_of(a), None);
    let vorher = doc.timeline_groups().clone();
    // nicht zusammenhängend
    assert_eq!(
        message(doc.create_timeline_group(&[a, c]).unwrap_err()),
        "Nur zusammenhängende Schritte lassen sich gruppieren."
    );
    // c schon gruppiert
    assert_eq!(
        message(doc.create_timeline_group(&[c, d]).unwrap_err()),
        "Gruppen lassen sich nicht verschachteln."
    );
    assert!(doc.create_timeline_group(&[]).is_err());
    assert_eq!(
        doc.create_timeline_group(&[FeatureId(999)]),
        Err(FeatureError::UnknownFeature)
    );
    assert_eq!(doc.timeline_groups(), &vorher, "Ablehnung ändert nichts");
    // Reihenfolge der Auswahl egal; Gruppen stehen in Listenordnung.
    let h = doc.create_timeline_group(&[e, d]).unwrap();
    assert_eq!(members(&doc, h), vec![d, e]);
    assert_eq!(doc.timeline_groups().group(h).unwrap().name, "Gruppe2");
    let f = doc.create_timeline_group(&[a]).unwrap();
    let order: Vec<TimelineGroupId> = doc.timeline_groups().groups.iter().map(|x| x.id).collect();
    assert_eq!(order, vec![f, g, h]);
    // Kennungen beginnen bei 1 (wie nach dem Laden einer Datei): drei Gruppen, nächste ist 4.
    assert_eq!(doc.timeline_groups().next, 4);
    // Kleinste freie Zahl im Namen; die Kennung wird nicht wieder vergeben.
    doc.dissolve_timeline_group(g).unwrap();
    assert_eq!(doc.timeline_groups().group(g), None);
    assert_eq!(ids(&doc), vec![a, b, c, d, e], "Inhalt bleibt");
    let k = doc.create_timeline_group(&[b]).unwrap();
    assert_eq!(doc.timeline_groups().group(k).unwrap().name, "Gruppe1");
    assert_ne!(k, g);
    doc.check_invariants().unwrap();
}

#[test]
fn einzelner_schritt_darf_eine_gruppe_bilden() {
    let (mut doc, [_, _, c, _, _]) = five();
    let g = doc.create_timeline_group(&[c]).unwrap();
    assert_eq!(members(&doc, g), vec![c]);
    doc.check_invariants().unwrap();
}

#[test]
fn umbenennen_und_aufloesen() {
    let (mut doc, [_, b, c, _, _]) = five();
    let g = doc.create_timeline_group(&[b, c]).unwrap();
    let e = doc.edit_count();
    doc.rename_timeline_group(g, "  Halter  ").unwrap();
    assert_eq!(doc.timeline_groups().group(g).unwrap().name, "Halter");
    assert_eq!(doc.edit_count(), e + 1);
    // Leer heißt: alter Name, keine Änderung.
    doc.rename_timeline_group(g, "   ").unwrap();
    doc.rename_timeline_group(g, "Halter").unwrap();
    assert_eq!(doc.timeline_groups().group(g).unwrap().name, "Halter");
    assert_eq!(doc.edit_count(), e + 1);
    // Höchstlänge
    let lang = "x".repeat(MAX_TIMELINE_GROUP_NAME_CHARS + 1);
    assert!(doc.rename_timeline_group(g, &lang).is_err());
    let genau = "ä".repeat(MAX_TIMELINE_GROUP_NAME_CHARS);
    doc.rename_timeline_group(g, &genau).unwrap();
    // Unbekannt
    let fremd = TimelineGroupId(77);
    assert!(doc.rename_timeline_group(fremd, "x").is_err());
    assert!(doc.dissolve_timeline_group(fremd).is_err());
    let e = doc.edit_count();
    doc.dissolve_timeline_group(g).unwrap();
    assert!(doc.timeline_groups().is_empty());
    assert_eq!(doc.edit_count(), e + 1);
}

#[test]
fn gruppen_zaehlen_nicht_zum_modell() {
    let (mut doc, [_, b, c, _, _]) = five();
    let vorher = doc.snapshot();
    let (e, m) = (doc.edit_count(), doc.model_edit_count());
    let runs = recompute_runs();
    let g = doc.create_timeline_group(&[b, c]).unwrap();
    assert_eq!(doc.edit_count(), e + 1);
    assert_eq!(doc.model_edit_count(), m);
    assert_eq!(recompute_runs(), runs, "keine Neuberechnung");
    let nachher = doc.snapshot();
    assert!(nachher.same_model(&vorher));
    assert!(
        !nachher.same_content(&vorher),
        "sonst kein Rückgängig-Schritt"
    );
    assert_eq!(nachher.timeline_groups, doc.timeline_groups().clone());
    // Rückgängig nimmt den schnellen Weg und stellt die Gruppen her.
    assert_eq!(doc.restore(vorher).unwrap(), RestoreKind::Annotations);
    assert!(doc.timeline_groups().is_empty());
    assert_eq!(doc.model_edit_count(), m);
    assert_eq!(doc.restore(nachher).unwrap(), RestoreKind::Annotations);
    assert_eq!(members(&doc, g), vec![b, c]);
}

#[test]
fn einfuegen_nur_strikt_zwischen_mitgliedern() {
    let (mut doc, [a, b, c, d, e]) = five();
    let g = doc.create_timeline_group(&[b, c]).unwrap();
    // Marker zwischen b|c → Mitglied
    doc.set_marker(2).unwrap();
    let x = boxed(&mut doc, "X");
    assert_eq!(members(&doc, g), vec![b, x, c]);
    // Marker vor b → außerhalb
    doc.set_marker(1).unwrap();
    let y = boxed(&mut doc, "Y");
    // Marker hinter c → außerhalb
    doc.set_marker(5).unwrap();
    let z = boxed(&mut doc, "Z");
    assert_eq!(ids(&doc), vec![a, y, b, x, c, z, d, e]);
    assert_eq!(members(&doc, g), vec![b, x, c]);
    assert_eq!(doc.timeline_groups().group_of(y), None);
    assert_eq!(doc.timeline_groups().group_of(z), None);
    doc.set_marker(8).unwrap();
    doc.check_invariants().unwrap();
}

#[test]
fn einfuegen_zwischen_zwei_verschiedenen_gruppen_bleibt_aussen() {
    let (mut doc, [_, b, c, _, _]) = five();
    doc.create_timeline_group(&[b]).unwrap();
    doc.create_timeline_group(&[c]).unwrap();
    doc.set_marker(2).unwrap();
    let x = boxed(&mut doc, "X");
    assert_eq!(doc.timeline_groups().group_of(x), None);
}

fn plugin_body() -> NewPluginBody {
    let square = ProfileLoop::polygon(&[
        DVec2::new(0.0, 0.0),
        DVec2::new(4.0, 0.0),
        DVec2::new(4.0, 4.0),
        DVec2::new(0.0, 4.0),
    ])
    .unwrap();
    NewPluginBody {
        recipe: NewRecipe::Extrude {
            frame: Frame::WORLD,
            profile: Profile {
                outer: square,
                holes: vec![],
            },
            depth: 3.0,
            direction: ExtrudeDirection::OneSide,
        },
        color: None,
        folder: None,
        note: None,
        params: Arc::from(&b"{}"[..]),
        probe: None,
    }
}

/// Vorprüfung F24: Ein Plug-in-Schritt mit zwei Körpern kommt Körper für Körper über
/// `insert_feature`; beide werden Mitglied, gerechnet wird einmal.
#[test]
fn plugin_schritt_mit_zwei_koerpern_zwischen_mitgliedern() {
    let (mut doc, [_, b, c, _, _]) = five();
    let g = doc.create_timeline_group(&[b, c]).unwrap();
    doc.set_marker(2).unwrap();
    let p = FeatureId(doc.next_id());
    let q = FeatureId(doc.next_id() + 1);
    let runs = recompute_runs();
    doc.apply_plugin_bodies(
        "a",
        "Alpha",
        vec![
            PluginBodyOp::Insert {
                id: p,
                name: "P".into(),
                body: plugin_body(),
            },
            PluginBodyOp::Insert {
                id: q,
                name: "Q".into(),
                body: plugin_body(),
            },
        ],
    )
    .unwrap();
    assert_eq!(recompute_runs(), runs + 1, "einmal rechnen");
    assert_eq!(members(&doc, g), vec![b, p, q, c]);
    doc.check_invariants().unwrap();
}

#[test]
fn loeschen_entfernt_mitglieder_leere_gruppe_entfaellt() {
    let (mut doc, [_, b, c, d, _]) = five();
    let g = doc.create_timeline_group(&[b, c]).unwrap();
    let h = doc.create_timeline_group(&[d]).unwrap();
    doc.delete(b).unwrap();
    assert_eq!(members(&doc, g), vec![c]);
    doc.check_invariants().unwrap();
    doc.delete(d).unwrap();
    assert_eq!(
        doc.timeline_groups().group(h),
        None,
        "leere Gruppe entfällt"
    );
    doc.delete_with_dependents(c).unwrap();
    assert!(doc.timeline_groups().is_empty());
    doc.check_invariants().unwrap();
}

#[test]
fn ziehen_in_und_aus_der_gruppe() {
    let (mut doc, [a, b, c, d, e]) = five();
    let g = doc.create_timeline_group(&[b, c]).unwrap();
    // Into(g) → Mitglied, zwischen den Mitgliedern
    doc.move_steps(&[e], DropTarget::Before(c), DropGroup::Into(g))
        .unwrap();
    assert_eq!(ids(&doc), vec![a, b, e, c, d]);
    assert_eq!(members(&doc, g), vec![b, e, c]);
    // Into(g) außerhalb der Klammer → Unknown, nichts geändert
    let vorher = (ids(&doc), doc.timeline_groups().clone(), doc.edit_count());
    assert_eq!(
        doc.check_move(&[d], DropTarget::Before(a), DropGroup::Into(g)),
        Err(MoveRefusal::Unknown)
    );
    assert_eq!(
        doc.move_steps(&[d], DropTarget::Before(a), DropGroup::Into(g))
            .unwrap_err(),
        FeatureError::MoveRefused(MoveRefusal::Unknown)
    );
    // Outside mitten in die Klammer → Unknown
    assert_eq!(
        doc.check_move(&[d], DropTarget::Before(e), AUSSEN),
        Err(MoveRefusal::Unknown)
    );
    assert_eq!(
        doc.move_steps(&[d], DropTarget::Before(e), AUSSEN)
            .unwrap_err(),
        FeatureError::MoveRefused(MoveRefusal::Unknown)
    );
    assert_eq!(
        (ids(&doc), doc.timeline_groups().clone(), doc.edit_count()),
        vorher
    );
    // Into(g) am Innenrand, links und rechts
    doc.move_steps(&[d], DropTarget::Before(b), DropGroup::Into(g))
        .unwrap();
    assert_eq!(ids(&doc), vec![a, d, b, e, c]);
    assert_eq!(members(&doc, g), vec![d, b, e, c]);
    doc.move_steps(&[d], DropTarget::End, AUSSEN).unwrap();
    assert_eq!(members(&doc, g), vec![b, e, c]);
    doc.move_steps(&[a], DropTarget::Before(d), DropGroup::Into(g))
        .unwrap();
    assert_eq!(ids(&doc), vec![b, e, c, a, d]);
    assert_eq!(members(&doc, g), vec![b, e, c, a]);
    // Outside aus der Klammer → kein Mitglied
    doc.move_steps(&[e], DropTarget::End, AUSSEN).unwrap();
    assert_eq!(ids(&doc), vec![b, c, a, d, e]);
    assert_eq!(members(&doc, g), vec![b, c, a]);
    assert_eq!(doc.timeline_groups().group_of(e), None);
    // Gleiche Reihenfolge, nur aus der Klammer heraus (Außenseite am Rand): nur die Gruppe
    // ändert sich – ohne Neuberechnung, ohne Modellzähler.
    let (m, runs) = (doc.model_edit_count(), recompute_runs());
    doc.move_steps(&[a], DropTarget::Before(d), AUSSEN).unwrap();
    assert_eq!(ids(&doc), vec![b, c, a, d, e]);
    assert_eq!(members(&doc, g), vec![b, c]);
    assert_eq!(doc.model_edit_count(), m);
    assert_eq!(recompute_runs(), runs);
    // Mit einem Fremden zusammen gezogen: nicht genau eine ganze Gruppe, das Mitglied geht.
    doc.move_steps(&[b, a], DropTarget::End, AUSSEN).unwrap();
    assert_eq!(ids(&doc), vec![c, d, e, b, a]);
    assert_eq!(members(&doc, g), vec![c]);
    // Das letzte Mitglied ist die ganze Gruppe: Sie wandert mit, statt leer zu werden
    // (Fix-Runde 1, ganze Gruppen als Einheit). Leer wird eine Gruppe nur durch Löschen.
    doc.move_steps(&[c, d], DropTarget::End, AUSSEN).unwrap();
    assert_eq!(ids(&doc), vec![e, b, a, c, d]);
    assert_eq!(members(&doc, g), vec![c]);
    doc.check_invariants().unwrap();
}

#[test]
fn ganze_gruppe_wandert_mit_verschachteln_ist_verboten() {
    let (mut doc, [a, b, c, d, e]) = five();
    let g = doc.create_timeline_group(&[b, c]).unwrap();
    let h = doc.create_timeline_group(&[d, e]).unwrap();
    // Genau eine ganze Gruppe: Sie wandert mit.
    doc.move_steps(&[b, c], DropTarget::Before(a), AUSSEN)
        .unwrap();
    assert_eq!(ids(&doc), vec![b, c, a, d, e]);
    assert_eq!(members(&doc, g), vec![b, c]);
    assert_eq!(
        doc.timeline_groups()
            .groups
            .iter()
            .map(|x| x.id)
            .collect::<Vec<_>>(),
        vec![g, h],
        "Gruppen in Listenordnung"
    );
    // Eine ganze Gruppe in eine andere: verboten.
    assert_eq!(
        doc.check_move(&[b, c], DropTarget::Before(e), DropGroup::Into(h)),
        Err(MoveRefusal::NestedGroup)
    );
    assert_eq!(
        doc.move_steps(&[b, c], DropTarget::Before(e), DropGroup::Into(h))
            .unwrap_err(),
        FeatureError::MoveRefused(MoveRefusal::NestedGroup)
    );
    // Eine ganze Gruppe zusammen mit einem losen Schritt in eine andere: ebenso verboten.
    assert_eq!(
        doc.check_move(&[b, c, a], DropTarget::Before(e), DropGroup::Into(h)),
        Err(MoveRefusal::NestedGroup)
    );
    // Eine ganze Gruppe nicht mitten in eine andere.
    assert_eq!(
        doc.check_move(&[b, c], DropTarget::Before(e), AUSSEN),
        Err(MoveRefusal::Unknown)
    );
    // Ein Teil einer Gruppe in eine andere: Mitglied der neuen.
    doc.move_steps(&[c], DropTarget::Before(e), DropGroup::Into(h))
        .unwrap();
    assert_eq!(members(&doc, g), vec![b]);
    assert_eq!(members(&doc, h), vec![d, c, e]);
    doc.check_invariants().unwrap();
}

#[test]
fn into_unbekannte_gruppe_ist_unknown() {
    let (mut doc, [a, b, c, _, _]) = five();
    let g = doc.create_timeline_group(&[b, c]).unwrap();
    let fremd = TimelineGroupId(g.0 + 5);
    assert_eq!(
        doc.check_move(&[a], DropTarget::Before(c), DropGroup::Into(fremd)),
        Err(MoveRefusal::Unknown)
    );
    doc.dissolve_timeline_group(g).unwrap();
    assert_eq!(
        doc.check_move(&[a], DropTarget::Before(c), DropGroup::Into(g)),
        Err(MoveRefusal::Unknown)
    );
}

#[test]
fn invarianten_werden_beim_bauen_geprueft() {
    let (mut doc, [a, b, c, d, _]) = five();
    doc.create_timeline_group(&[b, c]).unwrap();
    let gut = doc.snapshot();
    Document::from_snapshot(gut.clone(), 0.05).unwrap();
    let kaputt = |f: &dyn Fn(&mut TimelineGroups)| {
        let mut s = gut.clone();
        f(&mut s.timeline_groups);
        s
    };
    let faelle = [
        // Lücke
        kaputt(&|t| t.groups[0].members = vec![a, c]),
        // falsche Reihenfolge
        kaputt(&|t| t.groups[0].members = vec![c, b]),
        // doppelt in einer Gruppe
        kaputt(&|t| t.groups[0].members = vec![b, b]),
        // in zwei Gruppen
        kaputt(&|t| {
            t.groups.push(TimelineGroup {
                id: TimelineGroupId(t.next),
                name: "X".into(),
                members: vec![c, d],
            });
            t.next += 1;
        }),
        // unbekannter Schritt
        kaputt(&|t| t.groups[0].members.push(FeatureId(999))),
        // leer
        kaputt(&|t| t.groups[0].members.clear()),
        // leerer Name
        kaputt(&|t| t.groups[0].name = "  ".into()),
        // zu langer Name
        kaputt(&|t| t.groups[0].name = "x".repeat(MAX_TIMELINE_GROUP_NAME_CHARS + 1)),
        // Kennung doppelt
        kaputt(&|t| {
            let id = t.groups[0].id;
            t.groups.push(TimelineGroup {
                id,
                name: "X".into(),
                members: vec![d],
            });
        }),
        // nächste Kennung zu klein
        kaputt(&|t| t.next = 0),
        // Gruppen nicht in Listenordnung
        kaputt(&|t| {
            t.groups.insert(
                0,
                TimelineGroup {
                    id: TimelineGroupId(t.next),
                    name: "X".into(),
                    members: vec![d],
                },
            );
            t.next += 1;
        }),
    ];
    for (i, s) in faelle.into_iter().enumerate() {
        assert!(
            s.timeline_groups.check(&ids(&doc)).is_err(),
            "Fall {i}: check"
        );
        assert!(
            Document::from_snapshot(s.clone(), 0.05).is_err(),
            "Fall {i}: from_snapshot"
        );
        // Auch der schnelle Weg von `restore` prüft; bei Fehler bleibt alles.
        let vorher = doc.timeline_groups().clone();
        assert!(doc.restore(s).is_err(), "Fall {i}: restore");
        assert_eq!(doc.timeline_groups(), &vorher);
    }
    // Zu viele Gruppen
    let mut s = Document::new();
    let x = boxed(&mut s, "X");
    let mut snap = s.snapshot();
    snap.timeline_groups.groups = (0..=MAX_TIMELINE_GROUPS as u64)
        .map(|i| TimelineGroup {
            id: TimelineGroupId(i),
            name: "G".into(),
            members: vec![x],
        })
        .collect();
    snap.timeline_groups.next = MAX_TIMELINE_GROUPS as u64 + 1;
    assert!(Document::from_snapshot(snap, 0.05).is_err());
}

#[test]
fn rueckgaengig_stellt_reihenfolge_und_gruppen_her() {
    let (mut doc, [a, b, c, d, e]) = five();
    let g = doc.create_timeline_group(&[b, c]).unwrap();
    let vorher = doc.snapshot();
    doc.move_steps(&[e], DropTarget::Before(c), DropGroup::Into(g))
        .unwrap();
    let nachher = doc.snapshot();
    assert_eq!(doc.restore(vorher).unwrap(), RestoreKind::Full);
    assert_eq!(ids(&doc), vec![a, b, c, d, e]);
    assert_eq!(members(&doc, g), vec![b, c]);
    doc.check_invariants().unwrap();
    doc.restore(nachher).unwrap();
    assert_eq!(ids(&doc), vec![a, b, e, c, d]);
    assert_eq!(members(&doc, g), vec![b, e, c]);
    doc.check_invariants().unwrap();
}

/// Fix-Runde 1 (I1): Ganze Gruppen bewegen sich als Einheit, wie in Fusion – auch zwei auf
/// einmal und zusammen mit losen Schritten; die losen Schritte bleiben lose.
#[test]
fn zwei_ganze_gruppen_wandern_mit() {
    let (mut doc, [a, b, c, d, e]) = five();
    let g = doc.create_timeline_group(&[b, c]).unwrap();
    let h = doc.create_timeline_group(&[d]).unwrap();
    doc.move_steps(&[b, c, d], DropTarget::Before(a), AUSSEN)
        .unwrap();
    assert_eq!(ids(&doc), vec![b, c, d, a, e]);
    assert_eq!(members(&doc, g), vec![b, c]);
    assert_eq!(members(&doc, h), vec![d]);
    doc.check_invariants().unwrap();
}

#[test]
fn ganze_gruppe_mit_losem_schritt_wandert_mit_der_lose_bleibt_lose() {
    let (mut doc, [a, b, c, d, e]) = five();
    let g = doc.create_timeline_group(&[b, c]).unwrap();
    let h = doc.create_timeline_group(&[d, e]).unwrap();
    doc.move_steps(&[a, b, c], DropTarget::End, AUSSEN).unwrap();
    assert_eq!(ids(&doc), vec![d, e, a, b, c]);
    assert_eq!(members(&doc, g), vec![b, c]);
    assert_eq!(doc.timeline_groups().group_of(a), None);
    // Ein Teil einer anderen Gruppe in der Auswahl verlässt seine Gruppe.
    doc.move_steps(&[e, b, c], DropTarget::Before(d), AUSSEN)
        .unwrap();
    assert_eq!(ids(&doc), vec![e, b, c, d, a]);
    assert_eq!(members(&doc, g), vec![b, c]);
    assert_eq!(members(&doc, h), vec![d]);
    assert_eq!(doc.timeline_groups().group_of(e), None);
    // Ganze Zielgruppe samt losem Schritt mit `Into(g)`: Der lose wird Mitglied, g wandert.
    doc.move_steps(&[b, c, d], DropTarget::Before(e), DropGroup::Into(g))
        .unwrap_err();
    doc.move_steps(&[a, b, c], DropTarget::Before(e), DropGroup::Into(g))
        .unwrap();
    assert_eq!(ids(&doc), vec![b, c, a, e, d]);
    assert_eq!(members(&doc, g), vec![b, c, a]);
    doc.check_invariants().unwrap();
}

/// Minor M5: Eine ganze Ein-Schritt-Gruppe in die eigene Gruppe an derselben Stelle ist keine
/// Verschachtelung, sondern keine Änderung.
#[test]
fn ganze_gruppe_in_sich_selbst_ist_keine_verschachtelung() {
    let (mut doc, [_, b, c, d, _]) = five();
    let g = doc.create_timeline_group(&[c]).unwrap();
    assert_eq!(
        doc.check_move(&[c], DropTarget::Before(d), DropGroup::Into(g)),
        Err(MoveRefusal::NoChange)
    );
    let e = doc.edit_count();
    doc.move_steps(&[c], DropTarget::Before(d), DropGroup::Into(g))
        .unwrap();
    assert_eq!(doc.edit_count(), e);
    // An anderer Stelle wandert sie.
    doc.move_steps(&[c], DropTarget::Before(b), DropGroup::Into(g))
        .unwrap();
    assert_eq!(members(&doc, g), vec![c]);
    assert_eq!(doc.features()[1].id, c);
}
