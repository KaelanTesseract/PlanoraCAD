use planora_kernel::*;
use planora_math::*;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn cube(size: f64) -> Solid {
    k().make_box(DVec3::splat(size)).unwrap()
}

fn moved(s: &Solid, v: DVec3) -> Solid {
    k().transform(s, &DMat4::from_translation(v)).unwrap()
}

#[test]
fn two_disjoint_boxes_give_two_lumps() {
    let a = cube(10.0);
    let b = moved(&cube(10.0), DVec3::new(30.0, 0.0, 0.0));
    let union = k().boolean(&a, &b, BoolOp::Union).unwrap();
    assert_eq!(union.shells.len(), 2);
    let parts = split_lumps(&union, &Tolerance::default());
    assert_eq!(parts.len(), 2);
    assert!(parts.iter().all(|p| validate(p).is_ok()));
    assert!(
        parts
            .iter()
            .all(|p| p.shells.len() == 1 && p.faces.len() == 6)
    );
}

#[test]
fn void_shell_stays_with_its_lump() {
    let outer = cube(20.0);
    let inner = moved(&cube(5.0), DVec3::splat(7.0));
    let hollow = k().boolean(&outer, &inner, BoolOp::Difference).unwrap();
    assert_eq!(hollow.shells.len(), 2);
    let parts = split_lumps(&hollow, &Tolerance::default());
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].shells.len(), 2);
    assert!(validate(&parts[0]).is_ok());
}

#[test]
fn single_body_is_returned_unchanged() {
    let c = cube(10.0);
    let parts = split_lumps(&c, &Tolerance::default());
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].faces.len(), c.faces.len());
}

#[test]
fn lump_with_void_and_a_second_lump_are_separated() {
    let outer = cube(20.0);
    let inner = moved(&cube(5.0), DVec3::splat(7.0));
    let hollow = k().boolean(&outer, &inner, BoolOp::Difference).unwrap();
    let far = moved(&cube(10.0), DVec3::new(50.0, 0.0, 0.0));
    let both = k().boolean(&hollow, &far, BoolOp::Union).unwrap();
    assert_eq!(both.shells.len(), 3);
    let parts = split_lumps(&both, &Tolerance::default());
    assert_eq!(parts.len(), 2);
    let mut counts: Vec<usize> = parts.iter().map(|p| p.shells.len()).collect();
    counts.sort();
    assert_eq!(counts, vec![1, 2]);
    assert!(parts.iter().all(|p| validate(p).is_ok()));
}

#[test]
fn face_tags_survive_the_split() {
    let mut a = cube(10.0);
    let ids: Vec<_> = a.faces.iter().map(|(id, _)| id).collect();
    for id in ids {
        a.faces[id].tag = Some(FaceTag {
            origin: 7,
            role: "x".into(),
        });
    }
    let b = moved(&a, DVec3::new(30.0, 0.0, 0.0));
    let union = k().boolean(&a, &b, BoolOp::Union).unwrap();
    for p in split_lumps(&union, &Tolerance::default()) {
        assert!(p.faces.iter().all(|(_, f)| f.tag.is_some()));
    }
}

/// Review N5: `gather_lumps` legt Teile (auch mit Hohlraum und an einer Kante berührend)
/// zusammen; das Ergebnis ist gültig und zerfällt wieder in genau diese Teile.
#[test]
fn gathered_lumps_are_valid_and_split_back() {
    let outer = cube(20.0);
    let inner = moved(&cube(5.0), DVec3::splat(7.0));
    let hollow = k().boolean(&outer, &inner, BoolOp::Difference).unwrap();
    let edge = moved(&cube(10.0), DVec3::new(20.0, 20.0, 0.0));
    let far = moved(&cube(10.0), DVec3::new(50.0, 0.0, 0.0));
    let g = gather_lumps(&[hollow, edge, far]);
    assert_eq!(g.shells.len(), 4);
    let tol = Tolerance::default();
    assert!(validate_with(&g, &tol).is_ok());
    let parts = split_lumps(&g, &tol);
    assert_eq!(parts.len(), 3);
    let shells: Vec<usize> = parts.iter().map(|p| p.shells.len()).collect();
    assert_eq!(shells.iter().sum::<usize>(), 4);
    assert!(shells.contains(&2));
    assert!(parts.iter().all(|p| validate(p).is_ok()));
}
