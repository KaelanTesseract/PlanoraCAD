//! Bitgleichheit der Vernetzung: Prüfsumme über die Netze einiger Körper, aufgenommen vor dem
//! Herauslösen von `tessellate_face` (TP 10 Paket 1, Task 6). Ändert sich die Vernetzung mit
//! Absicht, die Konstante neu aufnehmen und den Grund im Commit nennen.

use planora_kernel::{AnalyticKernel, Kernel, Profile, ProfileLoop};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DVec2, DVec3, Frame, TAU};
use planora_mesh::{TessellationOptions, tessellate};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// Prüfsumme des alten Stands (vor Task 6), `DefaultHasher` über alle Netzdaten. Je Plattform
/// eigen, weil `sin`/`cos` der Systembibliothek in den letzten Bits verschieden runden; beide
/// Werte stammen vom Stand vor Task 6 (master 934f2e0e).
#[cfg(windows)]
const GOLDEN: u64 = 0x982d_10fe_edde_bc44;
#[cfg(not(windows))]
const GOLDEN: u64 = 0x942f_6f4e_18e6_7abf;

#[test]
fn tessellation_is_bit_identical_to_the_recorded_meshes() {
    let k = AnalyticKernel::default();
    let ell = NurbsCurve::elliptic_arc(
        DVec3::new(15.0, 15.0, 0.0),
        DVec3::X * 6.0,
        DVec3::Y * 4.0,
        0.0,
        TAU,
    )
    .unwrap();
    let holes: Vec<ProfileLoop> = (0..5)
        .flat_map(|i| (0..5).map(move |j| (i, j)))
        .map(|(i, j)| {
            ProfileLoop::circle(
                DVec2::new(5.0 + 10.0 * f64::from(i), 5.0 + 10.0 * f64::from(j)),
                2.0,
            )
        })
        .collect();
    let bodies = vec![
        k.make_cylinder(3.0, 7.0).unwrap(),
        k.make_sphere(4.0).unwrap(),
        k.make_cone(3.0, 5.0).unwrap(),
        k.extrude(
            &Profile {
                outer: ProfileLoop::rectangle(DVec2::ZERO, DVec2::new(30.0, 30.0)),
                holes: vec![ProfileLoop::nurbs_loop(ell).unwrap()],
            },
            &Frame::WORLD,
            4.0,
        )
        .unwrap(),
        k.extrude(
            &Profile {
                outer: ProfileLoop::rectangle(DVec2::ZERO, DVec2::new(50.0, 50.0)),
                holes,
            },
            &Frame::WORLD,
            5.0,
        )
        .unwrap(),
    ];
    let mut h = DefaultHasher::new();
    let point = |p: DVec3, h: &mut DefaultHasher| {
        p.x.to_bits().hash(h);
        p.y.to_bits().hash(h);
        p.z.to_bits().hash(h);
    };
    for s in &bodies {
        for chord in [0.1, 0.01, 0.001] {
            let m = tessellate(
                s,
                &TessellationOptions {
                    chord_tolerance: chord,
                },
            )
            .unwrap();
            for p in &m.positions {
                point(*p, &mut h);
            }
            for n in &m.normals {
                point(*n, &mut h);
            }
            for u in &m.uvs {
                u.x.to_bits().hash(&mut h);
                u.y.to_bits().hash(&mut h);
            }
            m.indices.hash(&mut h);
            for r in &m.face_ranges {
                (r.face.index(), r.first_index, r.index_count).hash(&mut h);
            }
            for l in &m.edge_lines {
                l.edge.index().hash(&mut h);
                for p in &l.points {
                    point(*p, &mut h);
                }
            }
            for f in &m.inexact_faces {
                f.index().hash(&mut h);
            }
        }
    }
    assert_eq!(h.finish(), GOLDEN, "tessellation changed: {:x}", h.finish());
}
