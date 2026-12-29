//! Vorschau beim Verschieben (TP 9): Körper der Szene, die nur im Bild an anderer Stelle stehen.
//! Die Puffer der Szene bleiben, wie sie sind: Der Zeichenaufruf dieser Körper trägt die
//! Instanznummer [`MOVED_INSTANCE`], und der Shader rechnet ihre Ecken mit der Matrix um.

use crate::cap::BodyRange;
use crate::gpu::face_ranges_for;
use glam::{Mat4, Vec3};
use std::ops::Range;

/// Instanznummer der umgerechneten Zeichenaufrufe; alle anderen haben 0.
pub(crate) const MOVED_INSTANCE: u32 = 1;

/// Körper (Index in der Körperliste) und die gemeinsame Bewegung, mit der sie gezeichnet werden;
/// bei „Maßstab“ eine Streckung, auch je Achse verschieden.
#[derive(Clone, Debug, PartialEq)]
pub struct MovedBodies {
    pub bodies: Vec<usize>,
    pub matrix: Mat4,
    /// Die Körper stehen zusätzlich an ihrer alten Stelle („Kopie erstellen“).
    pub keep_original: bool,
}

/// Instanznummern, mit denen der Körper `body` gezeichnet wird: mit
/// [`MovedBodies::keep_original`] an der alten und an der neuen Stelle.
fn instances(moved: Option<&MovedBodies>, body: usize) -> &'static [u32] {
    match moved {
        Some(m) if m.bodies.contains(&body) => {
            if m.keep_original {
                &[0, MOVED_INSTANCE]
            } else {
                &[MOVED_INSTANCE]
            }
        }
        _ => &[0],
    }
}

/// Zeichenaufrufe der Flächen ohne die Körper `skip`: Indexbereich und Instanznummer.
pub(crate) fn face_draws(
    bodies: &[BodyRange],
    skip: &[usize],
    moved: Option<&MovedBodies>,
) -> Vec<(Range<u32>, u32)> {
    let placed = moved.map_or(&[][..], |m| &m.bodies);
    let away = placed
        .iter()
        .filter(|_| moved.is_some_and(|m| !m.keep_original));
    let not_here: Vec<usize> = skip.iter().chain(away).copied().collect();
    let mut draws: Vec<_> = face_ranges_for(bodies, Some(&not_here))
        .into_iter()
        .map(|r| (r, 0))
        .collect();
    for b in bodies {
        if placed.contains(&b.body) && !skip.contains(&b.body) {
            draws.push((face_range(b), MOVED_INSTANCE));
        }
    }
    draws
}

/// Zeichenaufrufe der Kanten: Bereich der Linienecken und Instanznummer. `lines` sind die Bereiche
/// je Körper ([`crate::SceneData::line_ranges`]) in Pufferreihenfolge.
pub(crate) fn line_draws(
    lines: &[(usize, Range<u32>)],
    moved: Option<&MovedBodies>,
) -> Vec<(Range<u32>, u32)> {
    let mut draws: Vec<(Range<u32>, u32)> = Vec::new();
    for (body, range) in lines {
        for &i in instances(moved, *body) {
            match draws.last_mut() {
                Some((last, j)) if *j == i && last.end == range.start => last.end = range.end,
                _ => draws.push((range.clone(), i)),
            }
        }
    }
    draws
}

/// Indexbereich des Körpers `b`.
pub(crate) fn face_range(b: &BodyRange) -> Range<u32> {
    b.first_index..b.first_index.saturating_add(b.index_count)
}

/// Die Körper mit den Hüllquadern ihrer gezeichneten Lage (Füllung des Querschnitts) und ihre
/// Instanznummern; ein Körper an zwei Stellen steht zweimal darin.
pub(crate) fn placed_bodies(
    bodies: &[BodyRange],
    moved: Option<&MovedBodies>,
) -> (Vec<BodyRange>, Vec<u32>) {
    bodies
        .iter()
        .flat_map(|b| instances(moved, b.body).iter().map(move |&i| (b, i)))
        .map(|(b, i)| {
            let bounds = match moved {
                Some(m) if i == MOVED_INSTANCE => moved_bounds(b.bounds, m.matrix),
                _ => b.bounds,
            };
            (BodyRange { bounds, ..*b }, i)
        })
        .unzip()
}

fn moved_bounds((lo, hi): (Vec3, Vec3), matrix: Mat4) -> (Vec3, Vec3) {
    let corners = (0..8).map(|i| {
        let pick = |bit: u32, a: f32, b: f32| if i & bit == 0 { a } else { b };
        matrix.transform_point3(Vec3::new(
            pick(1, lo.x, hi.x),
            pick(2, lo.y, hi.y),
            pick(4, lo.z, hi.z),
        ))
    });
    corners.fold(
        (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
        |(lo, hi), p| (lo.min(p), hi.max(p)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(body: usize, first_index: u32) -> BodyRange {
        BodyRange {
            body,
            first_index,
            index_count: 3,
            bounds: (Vec3::ZERO, Vec3::ONE),
            color: [1.0; 4],
            cap: true,
            front: false,
        }
    }

    fn moved(bodies: &[usize]) -> MovedBodies {
        MovedBodies {
            bodies: bodies.to_vec(),
            matrix: Mat4::from_translation(Vec3::X * 5.0),
            keep_original: false,
        }
    }

    #[test]
    fn a_kept_body_is_drawn_twice() {
        let bodies = [body(0, 0), body(2, 3), body(3, 6)];
        let m = MovedBodies {
            keep_original: true,
            ..moved(&[2])
        };
        assert_eq!(face_draws(&bodies, &[], Some(&m)), [(0..9, 0), (3..6, 1)]);
        assert_eq!(face_draws(&bodies, &[2], Some(&m)), [(0..3, 0), (6..9, 0)]);
        let mut lines = line_draws(&[(0, 0..4), (2, 4..6), (3, 6..10)], Some(&m));
        lines.sort_by_key(|(r, i)| (*i, r.start));
        let still = lines.iter().filter(|(_, i)| *i == 0);
        assert_eq!(still.map(|(r, _)| r.len()).sum::<usize>(), 10);
        assert_eq!(lines.last(), Some(&(4..6, 1)));
        let (placed, instances) = placed_bodies(&bodies, Some(&m));
        assert_eq!(instances, [0, 0, 1, 0]);
        assert_eq!((placed[1].body, placed[2].body), (2, 2));
        assert_eq!(placed[1].bounds.0, Vec3::ZERO);
        assert_eq!(placed[2].bounds.0, Vec3::X * 5.0);
    }

    #[test]
    fn only_moved_bodies_get_the_second_instance() {
        let bodies = [body(0, 0), body(2, 3), body(3, 6)];
        assert_eq!(face_draws(&bodies, &[], None), [(0..9, 0)]);
        let m = moved(&[2]);
        assert_eq!(
            face_draws(&bodies, &[], Some(&m)),
            [(0..3, 0), (6..9, 0), (3..6, 1)]
        );
        // Ein analysierter Körper kommt über keinen der beiden Wege.
        assert_eq!(face_draws(&bodies, &[2, 3], Some(&m)), [(0..3, 0)]);
        let lines = [(0, 0..4), (2, 4..6), (3, 6..10)];
        assert_eq!(line_draws(&lines, None), [(0..10, 0)]);
        assert_eq!(
            line_draws(&lines, Some(&m)),
            [(0..4, 0), (4..6, 1), (6..10, 0)]
        );
    }

    #[test]
    fn section_bounds_follow_the_moved_body() {
        let (placed, instances) = placed_bodies(&[body(0, 0), body(1, 3)], Some(&moved(&[1])));
        assert_eq!(instances, [0, 1]);
        assert_eq!(placed[0].bounds, (Vec3::ZERO, Vec3::ONE));
        assert_eq!(
            placed[1].bounds,
            (Vec3::new(5.0, 0.0, 0.0), Vec3::new(6.0, 1.0, 1.0))
        );
    }
}

#[cfg(test)]
mod view_tests {
    use crate::{Cuts, OrbitCamera, Projection, slice_cuts};
    use glam::{DMat4, DQuat, DVec3, Vec2, Vec3};

    fn motion() -> DMat4 {
        let turn = DQuat::from_axis_angle(DVec3::new(1.0, 2.0, -0.5).normalize(), 0.7);
        DMat4::from_rotation_translation(turn, DVec3::new(30.0, -12.0, 8.0))
    }

    #[test]
    fn a_moved_camera_sees_the_moved_point_at_the_same_pixel() {
        let size = Vec2::new(1920.0, 1080.0);
        let m = motion();
        for projection in [Projection::Perspective, Projection::Orthographic] {
            let mut cam = OrbitCamera::from_yaw_pitch(Vec3::new(5.0, 3.0, 1.0), 120.0, 0.4, 0.5);
            cam.projection = projection;
            cam.set_viewport(size.x, size.y);
            for p in [DVec3::ZERO, DVec3::new(20.0, 10.0, -5.0)] {
                let here = cam.project(p.as_vec3(), size).unwrap();
                let there = m.transform_point3(p).as_vec3();
                let there = cam.moved(&m).project(there, size).unwrap();
                assert!(here.distance(there) < 0.05, "{here} {there}");
            }
        }
    }

    #[test]
    fn moved_cuts_take_the_same_side() {
        let cuts = Cuts {
            slice: Some([1.0, 0.0, 0.0, -4.0]),
            section: Some([0.0, 0.6, 0.8, 2.0]),
        };
        let m = motion();
        let moved = cuts.moved(&m);
        for p in [
            DVec3::ZERO,
            DVec3::new(9.0, 0.0, -9.0),
            DVec3::new(0.0, -9.0, 1.0),
            DVec3::new(3.0, 5.0, 5.0),
        ] {
            let there = m.transform_point3(p);
            for (a, b) in [(cuts.slice, moved.slice), (cuts.section, moved.section)] {
                assert_eq!(
                    slice_cuts(a.unwrap(), p),
                    slice_cuts(b.unwrap(), there),
                    "{p}"
                );
            }
        }
    }
}
