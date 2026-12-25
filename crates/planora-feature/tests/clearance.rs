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

/// Ohne zwei Quellen bleibt das Senkfeld leer, das Loch selbst gibt es trotzdem.
#[test]
fn unsourced_sinks_are_none() {
    for (s, f, size) in [
        (Iso, SocketHead, "M1.6"),
        (Iso, SocketHead, "M2"),
        (Iso, SocketHead, "M2.5"),
        (Iso, SocketHead, "M14"),
        (Iso, SocketHead, "M18"),
        (Iso, SocketHead, "M30"),
        (Iso, Countersunk, "M1.6"),
        (Iso, Countersunk, "M12"),
        (Iso, HexHead, "M2"),
        (Iso, HexHead, "M14"),
        (Iso, HexHead, "M64"),
        (Asme, SocketHead, "#1"),
        (Asme, HexHead, "1/4"),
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
    assert_eq!(clearance(Asme, SocketHead, "1-1/4", Normal), None);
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
                    let d = clearance(s, f, size, fit).unwrap();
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
