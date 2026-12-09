//! Dünne Wände großer Körper: Kasten minus oben offene Tasche. Die Deckfläche des Ergebnisses ist
//! ein schmaler Ring; die Klassifikation muss auch dort einen inneren Punkt finden.

use std::f64::consts::FRAC_PI_2;

use planora_kernel::boolean::*;
use planora_kernel::*;
use planora_math::*;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn at_z(z: f64) -> Frame {
    Frame {
        origin: DVec3::new(0.0, 0.0, z),
        ..Frame::WORLD
    }
}

fn vol(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Profile {
    Profile {
        outer: ProfileLoop::rectangle(DVec2::new(x0, y0), DVec2::new(x1, y1)),
        holes: vec![],
    }
}

/// Rechteck mit Eckradius `r`, gegen den Uhrzeigersinn.
fn rounded(x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> Profile {
    let arc = |cx: f64, cy: f64| Segment::Arc {
        center: DVec2::new(cx, cy),
        sweep: FRAC_PI_2,
    };
    let line = |x: f64, y: f64| Segment::Line {
        to: DVec2::new(x, y),
    };
    Profile {
        outer: ProfileLoop {
            start: DVec2::new(x0 + r, y0),
            segments: vec![
                line(x1 - r, y0),
                arc(x1 - r, y0 + r),
                line(x1, y1 - r),
                arc(x1 - r, y1 - r),
                line(x0 + r, y1),
                arc(x0 + r, y1 - r),
                line(x0, y0 + r),
                arc(x0 + r, y0 + r),
            ],
        },
        holes: vec![],
    }
}

/// Kasten `outer` (Höhe `h`) minus Tasche `pocket`, Tiefe `depth` ab Oberseite; prüft Gültigkeit
/// und gibt das Volumen zurück.
fn hollow(outer: &Profile, pocket: &Profile, h: f64, depth: f64) -> f64 {
    let a = k().extrude(outer, &Frame::WORLD, h).unwrap();
    let b = k().extrude(pocket, &at_z(h - depth), depth).unwrap();
    let r = k()
        .boolean(&a, &b, BoolOp::Difference)
        .unwrap_or_else(|e| panic!("{e:?}"));
    validate(&r).unwrap();
    assert_eq!(r.shells.len(), 1);
    vol(&r)
}

fn assert_volume(got: f64, want: f64) {
    assert!((got - want).abs() < 1e-6 * want, "{got} statt {want}");
}

#[test]
fn duenne_wand_grosser_kasten() {
    let v = hollow(
        &rect(0.0, 0.0, 126.0, 126.0),
        &rect(2.0, 2.0, 124.0, 124.0),
        20.0,
        18.0,
    );
    assert_volume(v, 126.0 * 126.0 * 20.0 - 122.0 * 122.0 * 18.0);
}

#[test]
fn wand_1_2_grosser_kasten() {
    let v = hollow(
        &rect(0.0, 0.0, 126.0, 126.0),
        &rect(1.2, 1.2, 124.8, 124.8),
        20.0,
        18.0,
    );
    assert_volume(v, 126.0 * 126.0 * 20.0 - 123.6 * 123.6 * 18.0);
}

#[test]
fn wand_1_2_kasten_252() {
    let v = hollow(
        &rect(0.0, 0.0, 252.0, 252.0),
        &rect(1.2, 1.2, 250.8, 250.8),
        20.0,
        18.0,
    );
    assert_volume(v, 252.0 * 252.0 * 20.0 - 249.6 * 249.6 * 18.0);
}

#[test]
fn abgerundeter_kasten_wand_1_2() {
    let (r_out, r_in, w) = (3.75, 2.55, 1.2);
    let v = hollow(
        &rounded(0.0, 0.0, 126.0, 126.0, r_out),
        &rounded(w, w, 126.0 - w, 126.0 - w, r_in),
        20.0,
        18.0,
    );
    // Fläche eines abgerundeten Quadrats: s² − (4 − π)·r²
    let area = |s: f64, r: f64| s * s - (4.0 - std::f64::consts::PI) * r * r;
    assert_volume(
        v,
        area(126.0, r_out) * 20.0 - area(126.0 - 2.0 * w, r_in) * 18.0,
    );
}
