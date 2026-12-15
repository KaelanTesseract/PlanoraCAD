use planora_feature::*;
use planora_kernel::BoolOp;
use planora_math::DVec3;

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

#[test]
fn update_changes_parameters_and_recomputes_only_the_followers() {
    let mut d = Document::new();
    let a = boxed(&mut d, "A", 4.0);
    let b = boxed(&mut d, "B", 4.0);
    let u = d
        .add_feature(
            "U",
            FeatureKind::Boolean {
                target: BodyRef {
                    feature: a,
                    index: 0,
                },
                tool: BodyRef {
                    feature: b,
                    index: 0,
                },
                op: BoolOp::Union,
            },
        )
        .unwrap();
    // B ändern → B und U neu, A nicht
    let before = d.recompute();
    assert!(before.computed.is_empty());
    d.update(b, |k| {
        if let FeatureKind::Box { size, .. } = k {
            *size = DVec3::splat(6.0);
        }
    })
    .unwrap();
    // recompute lief schon in update; ein weiterer Lauf ändert nichts mehr
    assert!(d.recompute().computed.is_empty());
    assert_eq!(d.feature(u).unwrap().status, FeatureStatus::Ok);
}

#[test]
fn update_count_of_recomputed_features_is_exactly_the_followers() {
    let mut d = Document::new();
    let a = boxed(&mut d, "A", 4.0);
    let b = boxed(&mut d, "B", 4.0);
    let _c = boxed(&mut d, "C", 4.0);
    let u = d
        .add_feature(
            "U",
            FeatureKind::Boolean {
                target: BodyRef {
                    feature: a,
                    index: 0,
                },
                tool: BodyRef {
                    feature: b,
                    index: 0,
                },
                op: BoolOp::Union,
            },
        )
        .unwrap();
    let report = d
        .update_with_report(b, |k| {
            if let FeatureKind::Box { size, .. } = k {
                *size = DVec3::splat(5.0);
            }
        })
        .unwrap();
    let mut ids = report.computed.clone();
    ids.sort();
    assert_eq!(ids, vec![b, u], "nur B und das davon abhängige U");
    assert_eq!(report.reused.len(), 2, "A und C");
}

#[test]
fn update_rejects_variant_changes_and_forward_references_without_touching_the_document() {
    let mut d = Document::new();
    let a = boxed(&mut d, "A", 4.0);
    let m = d
        .add_feature(
            "M",
            FeatureKind::Move {
                body: BodyRef {
                    feature: a,
                    index: 0,
                },
                delta: DVec3::X,
            },
        )
        .unwrap();
    let r = d.update(a, |k| {
        *k = FeatureKind::Sphere {
            radius: 1.0,
            origin: DVec3::ZERO,
        }
    });
    assert!(matches!(r, Err(FeatureError::InvalidInput(_))));
    let r = d.update(a, |k| {
        if let FeatureKind::Box { size, .. } = k {
            *size = DVec3::splat(2.0);
        }
    });
    assert!(r.is_ok());
    let r = d.update(m, |k| {
        if let FeatureKind::Move { body, .. } = k {
            body.feature = FeatureId(99);
        }
    });
    assert!(matches!(r, Err(FeatureError::UnknownFeature)));
    let r = d.update(a, |_| {});
    assert!(r.is_ok());
    assert!(d.update(FeatureId(77), |_| {}).is_err());
}

#[test]
fn rename_and_dependents_and_delete_with_consequences() {
    let mut d = Document::new();
    let a = boxed(&mut d, "A", 4.0);
    let b = boxed(&mut d, "B", 4.0);
    let u = d
        .add_feature(
            "U",
            FeatureKind::Boolean {
                target: BodyRef {
                    feature: a,
                    index: 0,
                },
                tool: BodyRef {
                    feature: b,
                    index: 0,
                },
                op: BoolOp::Union,
            },
        )
        .unwrap();
    let m = d
        .add_feature(
            "M",
            FeatureKind::Move {
                body: BodyRef {
                    feature: u,
                    index: 0,
                },
                delta: DVec3::X,
            },
        )
        .unwrap();
    d.rename(a, "Grundplatte").unwrap();
    assert_eq!(d.feature(a).unwrap().name, "Grundplatte");
    assert!(d.rename(a, "").is_err());
    assert_eq!(d.dependents(a), vec![u, m]);
    assert_eq!(d.dependents(m), Vec::<FeatureId>::new());
    match d.delete(a) {
        Err(FeatureError::HasDependents(ids)) => assert_eq!(ids, vec![u.0, m.0]),
        other => panic!("{other:?}"),
    }
    assert_eq!(d.features().len(), 4, "unverändert");
    d.delete(m).unwrap();
    let removed = d.delete_with_dependents(a).unwrap();
    assert_eq!(removed, vec![a, u]);
    assert_eq!(d.features().len(), 1);
    assert_eq!(d.marker(), 1);
    d.check_invariants().unwrap();
    assert_eq!(d.visible_bodies().len(), 1);
}

#[test]
fn inserting_at_the_marker_only_allows_earlier_references() {
    let mut d = Document::new();
    let a = boxed(&mut d, "A", 4.0);
    let b = boxed(&mut d, "B", 4.0);
    d.set_marker(1).unwrap();
    let r = d.add_feature(
        "M",
        FeatureKind::Move {
            body: BodyRef {
                feature: b,
                index: 0,
            },
            delta: DVec3::X,
        },
    );
    assert!(matches!(r, Err(FeatureError::ForwardReference)), "{r:?}");
    let m = d
        .add_feature(
            "M",
            FeatureKind::Move {
                body: BodyRef {
                    feature: a,
                    index: 0,
                },
                delta: DVec3::X,
            },
        )
        .unwrap();
    assert_eq!(d.index_of(m), Some(1));
    d.check_invariants().unwrap();
}

fn block(d: &mut Document, name: &str, size: DVec3, origin: DVec3) -> FeatureId {
    d.add_feature(name, FeatureKind::Box { size, origin })
        .unwrap()
}

fn boolean(
    d: &mut Document,
    name: &str,
    target: FeatureId,
    tool: FeatureId,
    op: BoolOp,
) -> FeatureId {
    let r = |feature| BodyRef { feature, index: 0 };
    d.add_feature(
        name,
        FeatureKind::Boolean {
            target: r(target),
            tool: r(tool),
            op,
        },
    )
    .unwrap()
}

/// Stücke, die sich nur an Kanten berühren (Handtest 2 H2), bleiben wie in Fusion ein Körper
/// (nicht mannigfaltige Kanten). Getrennte Stücke ohne Berührung bleiben wie bisher ein Körper.
#[test]
fn boolean_keeps_pieces_touching_at_edges_as_one_body() {
    let mut d = Document::new();
    let base = block(
        &mut d,
        "A",
        DVec3::new(40.0, 30.0, 20.0),
        DVec3::new(-20.0, -15.0, -20.0),
    );
    let boss = block(
        &mut d,
        "B",
        DVec3::new(16.0, 12.0, 10.0),
        DVec3::new(-8.0, -6.0, 0.0),
    );
    let joined = boolean(&mut d, "U", base, boss, BoolOp::Union);
    let pocket = block(
        &mut d,
        "C",
        DVec3::new(16.0, 12.0, 10.0),
        DVec3::new(-8.0, -6.0, -10.0),
    );
    let cut = boolean(&mut d, "D", joined, pocket, BoolOp::Difference);
    assert_eq!(d.feature(cut).unwrap().status, FeatureStatus::Ok);
    let bodies: Vec<_> = d
        .visible_bodies()
        .into_iter()
        .filter(|v| v.body.feature == cut)
        .collect();
    assert_eq!(bodies.len(), 1);
    let s = bodies[0].solid;
    assert_eq!(s.shells.len(), 1);
    planora_kernel::validate(s).unwrap();
    let zmax = s
        .vertices
        .iter()
        .map(|(_, v)| v.point.z)
        .fold(f64::MIN, f64::max);
    assert_eq!(zmax, 10.0, "der Zapfen gehört zum Körper");

    // Getrennte Stücke ohne Berührung: unverändert ein Körper.
    let mut d = Document::new();
    let a = block(&mut d, "A", DVec3::splat(10.0), DVec3::ZERO);
    let b = block(&mut d, "B", DVec3::splat(10.0), DVec3::new(30.0, 0.0, 0.0));
    let u = boolean(&mut d, "U", a, b, BoolOp::Union);
    let n = d
        .visible_bodies()
        .into_iter()
        .filter(|v| v.body.feature == u)
        .count();
    assert_eq!(n, 1);
}

/// Handtest 3 K8: Ein angelegtes, nicht rechenbares Feature wieder herausnehmen gibt auch seine
/// Kennung frei; das Bild gleicht dem vor dem Anlegen (kein leerer Rückgängig-Schritt).
#[test]
fn discard_added_restores_the_snapshot_before() {
    let mut d = Document::new();
    boxed(&mut d, "Quader 1", 10.0);
    let before = d.snapshot();
    let id = d
        .add_feature(
            "Kaputt",
            FeatureKind::Box {
                size: DVec3::new(-1.0, 1.0, 1.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    assert!(matches!(
        d.feature(id).unwrap().status,
        FeatureStatus::Error(_)
    ));
    assert_eq!(d.discard_added(id).unwrap(), vec![id]);
    assert!(d.snapshot().same_content(&before));
    // Eine ältere Kennung gibt das Herausnehmen nicht frei.
    let next = d.next_id();
    let q2 = boxed(&mut d, "Quader 2", 5.0);
    boxed(&mut d, "Quader 3", 5.0);
    d.discard_added(q2).unwrap();
    assert_eq!(d.next_id(), next + 2);
}
