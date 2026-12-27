//! Netz modellierter Gewinde (TP 11 Etappe 3): Links- und Innengewinde kosten nicht viel mehr als
//! ein rechtes Außengewinde. Gemessen wird die Zahl der NURBS-Auswertungen, nicht die Zeit.

use planora_kernel::thread_form::{ThreadForm, thread_body};
use planora_math::nurbs::evaluations;
use planora_math::{Frame, PI};
use planora_mesh::{TessellationOptions, is_watertight, tessellate};

/// Vernetzt zwei Gänge M64 und liefert die Auswertungen.
fn work(crest: f64, root: f64, right_handed: bool) -> u64 {
    let form = ThreadForm {
        crest,
        root,
        flank: 29.9,
        pitch: 6.0,
        half_angle: PI / 6.0,
        right_handed,
    };
    let body = thread_body(&form, &Frame::WORLD, 0.0, 12.0, 0.0).unwrap();
    let options = TessellationOptions {
        chord_tolerance: 0.01,
    };
    let before = evaluations();
    let mesh = tessellate(&body, &options).unwrap();
    let used = evaluations() - before;
    assert!(is_watertight(&mesh, 1e-6));
    assert!(mesh.inexact_faces.is_empty());
    used
}

#[test]
fn every_thread_costs_about_as_much_as_a_right_handed_outer_one() {
    let outer = work(31.76, 28.3, true);
    for (name, crest, root, right_handed) in [
        ("außen links", 31.76, 28.3, false),
        ("innen rechts", 28.3, 32.2, true),
        ("innen links", 28.3, 32.2, false),
    ] {
        let used = work(crest, root, right_handed);
        assert!(
            2 * used <= 3 * outer,
            "{name}: {used} Auswertungen, außen rechts {outer}"
        );
    }
}
