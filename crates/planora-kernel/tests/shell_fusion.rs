//! Schale gegen die Messwerte aus Fusion (Entwurf TP 13 §9; Fallnummern von dort).

mod shell_common;

use planora_kernel::face_ops::FaceOpError;
use planora_kernel::*;
use planora_math::{DVec2, DVec3};
use shell_common::*;

// --- Meilenstein (Entwurf §5.5) ---

#[test]
fn s1_box_open_top() {
    let s = quader();
    check(&s, &inside(&[top(&s)], 2.0), &[(7152.0, 11)]);
}

#[test]
fn s5_rounded_uprights_r5() {
    let s = quader_r(5.0, false);
    check(&s, &inside(&[top(&s)], 2.0), &[(6861.8583, 19)]);
}

#[test]
fn s5b_rounded_uprights_r1() {
    let s = quader_r(1.0, false);
    check(&s, &inside(&[top(&s)], 2.0), &[(7134.8319, 15)]);
}

#[test]
fn s5c_rounded_uprights_r2() {
    let s = quader_r(2.0, false);
    check(&s, &inside(&[top(&s)], 2.0), &[(7083.3274, 15)]);
}

#[test]
fn s6b_one_side_without_chain() {
    let s = quader_r(5.0, false);
    let mut r = inside(&[face_at(&s, v3(40.0, 15.0, 10.0), DVec3::X)], 2.0);
    r.tangent_chain = false;
    check(&s, &r, &[(8078.4070, 22)]);
}

#[test]
fn s8b_bore_cuts_the_inner_wall() {
    let s = bored(7.0);
    check(
        &s,
        &inside(&[face_at(&s, v3(30.0, 10.0, 20.0), DVec3::Z)], 2.0),
        &[(8101.4144, 14)],
    );
}

#[test]
fn s8c_rib_stays_solid() {
    let s = union(
        &quader(),
        &extrude_at(rect(18.5, 0.0, 21.5, 30.0), 20.0, 15.0),
    );
    check(&s, &inside(&[bottom(&s)], 2.0), &[(8502.0, 15)]);
}

#[test]
fn s8d_pin_stays_solid() {
    let pin = extrude_at(ProfileLoop::circle(DVec2::new(20.0, 15.0), 1.5), 20.0, 10.0);
    let s = union(&quader(), &pin);
    check(&s, &inside(&[bottom(&s)], 2.0), &[(7222.6858, 13)]);
}

#[test]
fn square_pin_stays_solid() {
    let s = union(
        &quader(),
        &extrude_at(rect(18.5, 13.5, 21.5, 16.5), 20.0, 10.0),
    );
    check(&s, &inside(&[bottom(&s)], 2.0), &[(7242.0, 16)]);
}

#[test]
fn s9b_too_thick() {
    let s = quader();
    let e = shell(&s, &inside(&[top(&s)], 16.0));
    assert_eq!(e.unwrap_err(), FaceOpError::TooThick);
    assert_eq!(
        shell(&s, &inside(&[], 16.0)).unwrap_err(),
        FaceOpError::TooThick
    );
}

#[test]
fn s10_l_form_round_inside() {
    let s = l_form();
    check(&s, &round(inside(&[top(&s)], 2.0)), &[(6536.5487, 16)]);
}

#[test]
fn s16_groove_with_thick_wall() {
    let s = minus(
        &quader(),
        &extrude_at(rect(17.0, -5.0, 23.0, 35.0), 8.0, 20.0),
    );
    check(&s, &inside(&[bottom(&s)], 5.0), &[(16680.0, 19)]);
}

#[test]
fn s21_bore_closes_outside() {
    let s = bored(20.0);
    check(
        &s,
        &request(&[top(&s)], face_ops::ShellWall::Outside(5.0)),
        &[(27005.3096, 13)],
    );
}

// --- Übrige Fälle ---

use planora_kernel::face_ops::ShellWall::{Both, Outside};

const BOTH: face_ops::ShellWall = Both {
    inside: 2.0,
    outside: 1.0,
};

#[test]
fn s2_outside_sharp_and_round() {
    let s = quader();
    let r = request(&[top(&s)], Outside(2.0));
    check(&s, &r, &[(8912.0, 11)]);
    check(&s, &round(r), &[(8707.9055, 23)]);
}

#[test]
fn s3_both_sharp_and_round() {
    let s = quader();
    let r = request(&[top(&s)], BOTH);
    check(&s, &r, &[(11376.0, 11)]);
    check(&s, &round(r), &[(11326.8820, 23)]);
}

#[test]
fn s4_hollow_without_opening() {
    let s = quader();
    check(&s, &inside(&[], 2.0), &[(9024.0, 12)]);
    let r = request(&[], Outside(2.0));
    check(&s, &r, &[(11904.0, 12)]);
    check(&s, &round(r), &[(11564.4837, 32)]);
}

#[test]
fn s13_all_faces_is_like_none() {
    let s = quader();
    let all: Vec<Id<Face>> = s.faces.iter().map(|(id, _)| id).collect();
    check(&s, &inside(&all, 2.0), &[(9024.0, 12)]);
}

#[test]
fn s5d_rounded_uprights_r1_outside() {
    let s = quader_r(1.0, false);
    check(&s, &request(&[top(&s)], Outside(2.0)), &[(8759.2035, 19)]);
}

#[test]
fn s6_side_with_chain_gives_two_bodies() {
    let s = quader_r(5.0, false);
    let side = face_at(&s, v3(40.0, 15.0, 10.0), DVec3::X);
    check(
        &s,
        &inside(&[side], 2.0),
        &[(2357.0796, 10), (2357.0796, 10)],
    );
}

#[test]
fn s6c_s6d_two_faces_removed() {
    let s = quader();
    let front = face_at(&s, v3(20.0, 0.0, 10.0), -DVec3::Y);
    check(&s, &inside(&[top(&s), front], 2.0), &[(5856.0, 10)]);
    check(&s, &inside(&[top(&s), bottom(&s)], 2.0), &[(5280.0, 10)]);
}

#[test]
fn s7_cylinder() {
    let s = k().make_cylinder(10.0, 20.0).unwrap();
    let f = face_at(&s, v3(3.0, 1.0, 20.0), DVec3::Z);
    check(&s, &inside(&[f], 2.0), &[(2664.0706, 5)]);
}

#[test]
fn s7b_sphere() {
    let s = k().make_sphere(10.0).unwrap();
    check(&s, &inside(&[], 2.0), &[(2044.1296, 2)]);
}

#[test]
fn s7c_frustum() {
    let p = DVec2::new;
    let chain = ProfileLoop {
        start: p(0.0, 0.0),
        segments: vec![
            Segment::Line { to: p(10.0, 0.0) },
            Segment::Line { to: p(5.0, 20.0) },
            Segment::Line { to: p(0.0, 20.0) },
        ],
    };
    let s = k().revolve(&chain, &planora_math::Frame::WORLD).unwrap();
    let f = face_at(&s, v3(3.0, 1.0, 20.0), DVec3::Z);
    check(&s, &inside(&[f], 2.0), &[(2047.4763, 5)]);
}

#[test]
fn s7d_cone() {
    let s = k().make_cone(10.0, 20.0).unwrap();
    let f = face_at(&s, v3(3.0, 1.0, 0.0), -DVec3::Z);
    check(&s, &inside(&[f], 2.0), &[(1114.2197, 3)]);
}

#[test]
fn s7e_torus() {
    let s = primitives::make_torus(20.0, 6.0);
    check(&s, &inside(&[], 2.0), &[(7895.6835, 2)]);
}

#[test]
fn s8_bore() {
    let s = bored(20.0);
    check(&s, &inside(&[top(&s)], 2.0), &[(8182.4424, 14)]);
}

#[test]
fn s8e_pocket() {
    let s = minus(
        &quader(),
        &extrude_at(rect(15.0, 10.0, 25.0, 20.0), 15.0, 10.0),
    );
    check(&s, &inside(&[bottom(&s)], 2.0), &[(7632.0, 21)]);
}

#[test]
fn s9_thickness_equal_to_half_width() {
    let s = quader();
    for r in [inside(&[top(&s)], 15.0), inside(&[], 10.0)] {
        assert_eq!(shell(&s, &r).unwrap_err(), FaceOpError::TooThick);
    }
}

#[test]
fn s9d_s9e_no_thickness() {
    let s = quader();
    for t in [0.0, -1.0, f64::NAN] {
        let e = shell(&s, &inside(&[top(&s)], t)).unwrap_err();
        assert!(matches!(e, FaceOpError::Unsupported(_)), "{e:?}");
    }
}

#[test]
fn s10b_s10c_l_form_outside() {
    let s = l_form();
    let r = request(&[top(&s)], Outside(2.0));
    check(&s, &r, &[(8312.0, 15)]);
    check(&s, &round(r), &[(8089.5929, 31)]);
}

#[test]
fn s14_all_edges_rounded_hollow() {
    let s = rounded(&quader(), 5.0, true);
    check(&s, &inside(&[], 2.0), &[(7826.4304, 52)]);
}

#[test]
fn s14b_all_edges_rounded_r1_hollow() {
    let s = rounded(&quader(), 1.0, true);
    check(&s, &inside(&[], 2.0), &[(8948.0826, 32)]);
}

#[test]
fn s14c_all_edges_rounded_r2_outside_hollow() {
    let s = rounded(&quader(), 2.0, true);
    check(&s, &request(&[], Outside(1.0)), &[(5160.8081, 52)]);
}

#[test]
fn s15_top_edges_rounded_open_below() {
    let s = rounded(&quader(), 5.0, false);
    check(&s, &inside(&[bottom(&s)], 2.0), &[(6677.9704, 19)]);
}

#[test]
fn s15b_top_edges_rounded_r1_open_below() {
    let s = rounded(&quader(), 1.0, false);
    check(&s, &inside(&[bottom(&s)], 2.0), &[(7122.3392, 15)]);
}

#[test]
fn s15c_rounded_top_removed_with_chain() {
    let s = rounded(&quader(), 5.0, false);
    let f = face_at(&s, v3(20.0, 15.0, 20.0), DVec3::Z);
    check(&s, &inside(&[f], 2.0), &[(2400.0, 6)]);
}

#[test]
fn s17_bore_wall_removed() {
    let s = bored(20.0);
    let f = face_at(&s, v3(24.0, 15.0, 10.0), -DVec3::X);
    check(&s, &inside(&[f], 2.0), &[(8822.9381, 14)]);
}

#[test]
fn s18_closed_cavity_is_refused() {
    let s = quader();
    let hollow = &shell(&s, &inside(&[], 2.0)).unwrap()[0];
    assert_eq!(
        shell(hollow, &inside(&[], 0.5)).unwrap_err(),
        FaceOpError::Cavity
    );
}

#[test]
fn s19_shell_of_a_shell() {
    let s = quader();
    let once = &shell(&s, &inside(&[top(&s)], 4.0)).unwrap()[0];
    let side = face_at(once, v3(40.0, 15.0, 10.0), DVec3::X);
    check(once, &inside(&[side], 1.0), &[(6136.0, 21)]);
}

#[test]
fn s20_chamfered_uprights() {
    let s = quader_r(3.0, true);
    check(&s, &inside(&[top(&s)], 2.0), &[(6912.3532, 19)]);
}

/// Quader 60×60×40 mit Sackbohrung Ø 8, 20 tief, und Kegelspitze.
fn drilled(half: f64, at: planora_math::DVec3) -> Solid {
    let h = 4.0 / half.tan();
    let line = |x, y| Segment::Line {
        to: DVec2::new(x, y),
    };
    let chain = ProfileLoop {
        start: DVec2::new(0.0, 20.0 - h),
        segments: vec![line(4.0, 20.0), line(4.0, 41.0), line(0.0, 41.0)],
    };
    let tool = k().revolve(&chain, &planora_math::Frame::WORLD).unwrap();
    let tool = moved(&tool, &planora_math::DMat4::from_translation(at));
    let block = extrude_at(rect(-30.0, -30.0, 30.0, 30.0), 0.0, 40.0);
    minus(&block, &tool)
}

/// Sackbohrung Ø 8, 20 tief, mit Kegelspitze: „Innen“ und „Scharfkantig“ schieben die Spitze um
/// t/sin(halber Winkel) weiter.
#[test]
fn blind_hole_with_drill_point() {
    for (degrees, t) in [(118.0, 2.0), (118.0, 0.5), (118.0, 3.0), (90.0, 1.0)] {
        let half = f64::to_radians(degrees / 2.0);
        let h = 4.0 / half.tan();
        for at in [v3(0.0, 0.0, 0.0), v3(11.0, 7.0, 0.0)] {
            let s = drilled(half, at);
            let r = 4.0 + t;
            let (tip, cone) = (20.0 - h - t / half.sin(), r / half.tan());
            let area = std::f64::consts::PI * r * r;
            let grown = area * (40.0 - t - tip - cone) + area * cone / 3.0;
            let hollow = (60.0 - 2.0 * t).powi(2) * (40.0 - 2.0 * t) - grown;
            check(&s, &inside(&[], t), &[(volume(&s) - hollow, 16)]);
        }
    }
}

/// Dieselbe Bohrung mit offener Oberseite, nach beiden Seiten und schräg weit weg vom Ursprung.
#[test]
fn blind_hole_with_drill_point_other_ways() {
    let half = f64::to_radians(59.0);
    let s = drilled(half, v3(11.0, 7.0, 0.0));
    let (h, t) = (4.0 / half.tan(), 2.0);
    let (tip, cone) = (20.0 - h - t / half.sin(), 6.0 / half.tan());
    let area = std::f64::consts::PI * 36.0;
    let grown = |top: f64| area * (top - tip - cone) + area * cone / 3.0;
    // Ohne Oberseite hängt die Hülse der Bohrung an nichts mehr: Wanne und Hülse.
    let tub = 60.0 * 60.0 * 40.0 - 56.0 * 56.0 * 38.0;
    let sleeve = grown(40.0) - (60.0 * 60.0 * 40.0 - volume(&s));
    let lid = face_at(&s, v3(-20.0, -20.0, 40.0), DVec3::Z);
    check(&s, &inside(&[lid], t), &[(tub, 11), (sleeve, 5)]);

    let turn = planora_math::DMat4::from_rotation_x(0.4)
        * planora_math::DMat4::from_rotation_z(0.7)
        * planora_math::DMat4::from_translation(v3(900.0, -700.0, 300.0));
    let closed = 56.0 * 56.0 * 36.0 - grown(38.0);
    let far = moved(&s, &turn);
    check(&far, &inside(&[], t), &[(volume(&s) - closed, 16)]);

    let both = request(
        &[],
        Both {
            inside: t,
            outside: 1.0,
        },
    );
    let narrow = {
        let (tip, cone) = (20.0 - h + 1.0 / half.sin(), 3.0 / half.tan());
        let area = std::f64::consts::PI * 9.0;
        area * (41.0 - tip - cone) + area * cone / 3.0
    };
    let outer = 62.0 * 62.0 * 42.0 - narrow;
    check(&s, &both, &[(outer - closed, 16)]);
}

/// Stumpfer Kegel, Wand außen und scharf: Die Spitze wandert um t/sin(halber Winkel) hinaus.
#[test]
fn blunt_cone_grows_a_sharp_tip() {
    let s = k().make_cone(10.0, 4.0).unwrap();
    let half = 2.5f64.atan();
    let t = 2.0;
    let high = 4.0 + t / half.sin() + t;
    let grown = std::f64::consts::PI / 3.0 * (high * half.tan()).powi(2) * high;
    let r = request(&[], Outside(t));
    check(&s, &r, &[(grown - volume(&s), 4)]);
}

/// Die Bohrung liegt zur Hälfte in der Seitenwand; vom Kegel bleibt ein halber Mantel mit Spitze.
#[test]
fn half_drill_point_in_the_side() {
    let half = f64::to_radians(59.0);
    let s = drilled(half, v3(30.0, 0.0, 0.0));
    let t = 2.0;
    let tip = 20.0 - 4.0 / half.tan() - t / half.sin();
    // Kreisabschnitt der verbreiterten Bohrung vor der inneren Wand (Abstand 2 zur Achse).
    let cut = |r: f64| {
        if r <= t {
            0.0
        } else {
            r * r * (t / r).acos() - t * (r * r - t * t).sqrt()
        }
    };
    let n = 200_000;
    let step = (38.0 - tip) / n as f64;
    let grown: f64 = (0..n)
        .map(|i| cut(((i as f64 + 0.5) * step * half.tan()).min(6.0)) * step)
        .sum();
    let hollow = 56.0 * 56.0 * 36.0 - grown;
    check(&s, &inside(&[], t), &[(volume(&s) - hollow, 16)]);
}
