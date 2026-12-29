//! Durchgangslöcher und Senkmaße.
//!
//! Vergleichsquellen (Zugriff 2026-12-23, nur Zahlen). Außer amesweb.info stehen sie auch im Kopf
//! von `clearance.rs`, sind also nicht von der Tabelle unabhängig:
//! - ISO-Durchgangslöcher: https://dswerk.de/zylinderschrauben-din-912-iso-4762/ und
//!   https://amesweb.info/Screws/Metric-Clearance-Hole-Chart.aspx
//! - DIN 974-1, Reihe 1: https://neue-physik.de/353.9_Senkungen.php
//! - Senkung 90°: https://engineersbible.com/countersunk-machine-ansi-metric/
//! - Zoll-Durchgangslöcher: https://www.omnicalculator.com/construction/clearance-hole und
//!   https://saolamfg.com/guides/clearance-hole-chart
//! - Zoll, zylindrische Senkung:
//!   https://www.autodrill.com/wp-content/uploads/2012/04/CounterboredHolesChart.pdf
//! - Zoll, Senkung 82°:
//!   https://fullerfasteners.com/tech/ansi-asme-b18-3-specifications-flat-socket-head-cap-screws/

use planora_feature::clearance::{
    ClearanceStandard::{self, Asme, Iso},
    Fastener::{self, Countersunk, HexHead, SocketHead},
    Fit::{Close, Loose, Normal},
    clearance, clearance_sizes,
};

const FITS: [planora_feature::clearance::Fit; 3] = [Close, Normal, Loose];
const FASTENERS: [Fastener; 3] = [SocketHead, Countersunk, HexHead];

fn holes(s: ClearanceStandard, size: &str) -> [f64; 3] {
    FITS.map(|f| clearance(s, SocketHead, size, f).unwrap().diameter)
}

fn near(got: (f64, f64), want: (f64, f64), what: &str) {
    assert!(
        (got.0 - want.0).abs() < 1e-9 && (got.1 - want.1).abs() < 1e-9,
        "{what}: {got:?} statt {want:?}"
    );
}

#[test]
fn iso_holes() {
    for (size, want) in [
        ("M3", [3.2, 3.4, 3.6]),
        ("M10", [10.5, 11.0, 12.0]),
        ("M20", [21.0, 22.0, 24.0]),
        ("M36", [37.0, 39.0, 42.0]),
        ("M64", [66.0, 70.0, 74.0]),
    ] {
        assert_eq!(holes(Iso, size), want, "{size}");
    }
}

#[test]
fn asme_holes_in_mm() {
    for (size, inch) in [
        ("#0", [0.067, 0.076, 0.094]),
        ("#10", [0.206, 0.221, 0.238]),
        ("1/4", [0.266, 0.281, 0.297]),
        ("1/2", [0.531, 0.562, 0.609]),
        ("1", [1.031, 1.094, 1.156]),
    ] {
        for (got, want) in holes(Asme, size).iter().zip(inch) {
            assert!((got - want * 25.4).abs() < 1e-9, "{size}: {got}");
        }
    }
}

#[test]
fn iso_counterbore() {
    for (size, want) in [
        ("M3", (6.5, 3.4)),
        ("M6", (11.0, 6.4)),
        ("M10", (18.0, 10.6)),
        ("M24", (40.0, 24.8)),
        ("M14", (24.0, 15.0)),
        ("M18", (30.0, 19.5)),
        ("M22", (36.0, 23.5)),
        ("M27", (43.0, 28.5)),
        ("M30", (50.0, 32.0)),
        ("M33", (53.0, 35.0)),
        ("M36", (58.0, 38.0)),
        ("M42", (68.0, 44.0)),
        ("M48", (77.0, 50.0)),
        ("M56", (89.0, 60.0)),
        ("M64", (101.0, 68.0)),
    ] {
        let d = clearance(Iso, SocketHead, size, Normal).unwrap();
        near(d.counterbore.unwrap(), want, size);
        assert_eq!(d.countersink, None);
    }
}

/// Sechskantschraube ISO 4017: Senkung wie in Fusion, unabhängig von der Passung.
#[test]
fn iso_hex_counterbore() {
    for (size, want) in [
        ("M3", (11.0, 2.6)),
        ("M4", (13.0, 3.4)),
        ("M5", (15.0, 4.3)),
        ("M6", (18.0, 4.8)),
        ("M8", (24.0, 6.3)),
        ("M10", (28.0, 7.5)),
        ("M12", (33.0, 8.6)),
        ("M16", (40.0, 11.5)),
        ("M20", (46.0, 14.0)),
        ("M24", (58.0, 17.0)),
        ("M30", (73.0, 21.0)),
        ("M36", (82.0, 25.0)),
        ("M42", (98.0, 28.0)),
        ("M48", (112.0, 32.0)),
        ("M56", (125.0, 38.0)),
        ("M14", (36.0, 10.0)),
        ("M18", (43.0, 13.5)),
        ("M22", (50.0, 15.5)),
        ("M27", (61.0, 18.5)),
        ("M33", (76.0, 23.0)),
        ("M64", (140.0, 43.0)),
    ] {
        for fit in FITS {
            let d = clearance(Iso, HexHead, size, fit).unwrap();
            near(d.counterbore.expect(size), want, size);
            assert_eq!(d.countersink, None);
        }
    }
}

#[test]
fn iso_countersink() {
    for (size, dia) in [("M2", 4.4), ("M3", 6.3), ("M5", 10.4), ("M10", 20.0)] {
        let d = clearance(Iso, Countersunk, size, Normal).unwrap();
        near(d.countersink.unwrap(), (dia, 90.0), size);
        assert_eq!(d.counterbore, None);
    }
}

#[test]
fn asme_counterbore_and_countersink() {
    for (size, bore, depth, sink) in [
        ("#0", 0.125, 0.060, 0.138),
        ("#10", 0.375, 0.190, 0.411),
        ("1/4", 0.4375, 0.250, 0.531),
        ("1", 1.625, 1.000, 1.938),
    ] {
        let s = clearance(Asme, SocketHead, size, Close).unwrap();
        near(s.counterbore.unwrap(), (bore * 25.4, depth * 25.4), size);
        let c = clearance(Asme, Countersunk, size, Close).unwrap();
        near(c.countersink.unwrap(), (sink * 25.4, 82.0), size);
    }
}

fn near_mm(got: (f64, f64), want: (f64, f64), what: &str) {
    assert!(
        (got.0 - want.0).abs() < 1e-3 && (got.1 - want.1).abs() < 1e-3,
        "{what}: {got:?} statt {want:?}"
    );
}

/// Zoll, abgelesen in Fusion (mm): Senkung und Loch der großen Zylinderschrauben.
#[test]
fn asme_large_socket_heads() {
    for (size, bore, depth, hole) in [
        ("1-1/8", 46.038, 28.575, 29.367),
        ("1-1/4", 50.8, 31.75, 32.542),
        ("1-3/8", 55.563, 34.925, 35.717),
        ("1-1/2", 60.325, 38.1, 38.892),
    ] {
        let d = clearance(Asme, SocketHead, size, Normal).unwrap();
        near_mm(d.counterbore.unwrap(), (bore, depth), size);
        assert!((d.diameter - hole).abs() < 1e-3, "{size}: {}", d.diameter);
        // Nur eine Passung ist abgelesen, die anderen werden nicht erfunden.
        assert_eq!(clearance(Asme, SocketHead, size, Close), None);
        assert_eq!(clearance(Asme, SocketHead, size, Loose), None);
    }
}

/// #12 und 9/16 gibt es nur mit Senkkopf.
#[test]
fn asme_sizes_only_for_countersunk_heads() {
    for (size, sink, hole) in [("#12", 11.125, 5.791), ("9/16", 25.4, 15.08)] {
        let d = clearance(Asme, Countersunk, size, Normal).unwrap();
        near_mm(d.countersink.unwrap(), (sink, 82.0), size);
        assert!((d.diameter - hole).abs() < 1e-3, "{size}: {}", d.diameter);
        for f in [SocketHead, HexHead] {
            assert_eq!(clearance(Asme, f, size, Normal), None);
            assert!(!clearance_sizes(Asme, f).contains(&size));
        }
        assert!(clearance_sizes(Asme, Countersunk).contains(&size));
    }
}

#[test]
fn asme_hex_counterbore() {
    for (size, bore, depth) in [
        ("1/4", 19.05, 4.775),
        ("5/16", 20.638, 5.969),
        ("3/8", 22.225, 6.807),
        ("7/16", 25.4, 8.026),
        ("1/2", 28.575, 9.246),
        ("5/8", 34.925, 11.278),
        ("3/4", 41.275, 13.31),
        ("7/8", 50.8, 15.342),
        ("1", 57.15, 17.78),
        ("1-1/8", 64.287, 19.812),
        ("1-1/4", 71.438, 22.25),
        ("1-3/8", 78.588, 23.876),
        ("1-1/2", 85.725, 26.314),
    ] {
        let d = clearance(Asme, HexHead, size, Normal).unwrap();
        near_mm(d.counterbore.unwrap(), (bore, depth), size);
    }
}

/// Ohne Quelle bleibt das Senkfeld leer, das Loch selbst gibt es trotzdem.
#[test]
fn unsourced_sinks_are_none() {
    for (s, f, size) in [
        (Iso, SocketHead, "M1.6"),
        (Iso, SocketHead, "M2"),
        (Iso, SocketHead, "M2.5"),
        (Iso, SocketHead, "M39"),
        (Iso, HexHead, "M39"),
        (Iso, Countersunk, "M1.6"),
        (Iso, Countersunk, "M12"),
        (Iso, HexHead, "M2"),
        (Asme, SocketHead, "#1"),
    ] {
        let d = clearance(s, f, size, Normal).unwrap();
        assert_eq!((d.counterbore, d.countersink), (None, None), "{size}");
    }
}

#[test]
fn unknown_size() {
    assert_eq!(clearance(Iso, SocketHead, "M9.5", Normal), None);
    assert_eq!(clearance(Iso, SocketHead, "1/4", Normal), None);
    assert_eq!(clearance(Asme, SocketHead, "M3", Normal), None);
    assert_eq!(clearance(Asme, SocketHead, "1-3/4", Normal), None);
}

#[test]
fn sinks_wider_than_hole() {
    for s in [Iso, Asme] {
        for f in FASTENERS {
            let sizes = clearance_sizes(s, f);
            assert!(sizes.len() > 15);
            let mut last = 0.0;
            for size in sizes {
                for fit in FITS {
                    // Eine Passung kann fehlen, `Normal` gibt es immer (unten geprüft).
                    let Some(d) = clearance(s, f, size, fit) else {
                        continue;
                    };
                    for sink in [d.counterbore, d.countersink].into_iter().flatten() {
                        assert!(sink.0 > d.diameter, "{size} {fit:?}: {d:?}");
                    }
                }
                let hole = clearance(s, f, size, Normal).unwrap().diameter;
                assert!(hole > last, "{size}: Reihenfolge");
                last = hole;
            }
        }
    }
}
