//! Slice (Skizzen 12): Schnittebene an der Skizzenebene, weggeschnitten wird die Seite der Normalen.

use glam::DVec3;
use planora_render::{SLICE_EPS, slice_cuts, slice_plane};

#[test]
fn slice_side_is_the_positive_normal() {
    // Ebene z = 2 mit Normale +z: Der Teil über der Ebene fällt weg, gleich woher man blickt.
    let origin = DVec3::new(0.0, 0.0, 2.0);
    let (above, below) = (DVec3::new(3.0, -1.0, 4.0), DVec3::new(3.0, -1.0, 0.0));
    let plane = slice_plane(origin, DVec3::Z);
    assert!(slice_cuts(plane, above));
    assert!(!slice_cuts(plane, below));
    // Umgekehrte Skizzennormale: die andere Seite.
    let plane = slice_plane(origin, -DVec3::Z);
    assert!(!slice_cuts(plane, above));
    assert!(slice_cuts(plane, below));
}

#[test]
fn slice_keeps_faces_in_the_plane() {
    // Schräge Ebene weit vom Ursprung: Punkte in der Ebene (bis knapp unter SLICE_EPS davor)
    // bleiben, damit die Fläche unter einer Skizze auf einer Körperfläche nicht verschwindet.
    let n = DVec3::new(1.0, 2.0, 2.0).normalize();
    let origin = DVec3::new(400.0, -250.0, 120.0);
    let plane = slice_plane(origin, n);
    let along = DVec3::new(2.0, -1.0, 0.0).normalize();
    for k in [-300.0, 0.0, 300.0] {
        let q = origin + along * k;
        assert!(!slice_cuts(plane, q), "in der Ebene: bleibt ({k})");
        assert!(
            !slice_cuts(plane, q + n * f64::from(SLICE_EPS) * 0.5),
            "knapp davor: bleibt ({k})"
        );
        assert!(
            slice_cuts(plane, q + n * f64::from(SLICE_EPS) * 20.0),
            "deutlich davor: geschnitten ({k})"
        );
    }
    // Festgelegter Wert (siehe offene-punkte.md, Task 6).
    assert_eq!(SLICE_EPS, 1e-3, "Toleranz in mm");
}
