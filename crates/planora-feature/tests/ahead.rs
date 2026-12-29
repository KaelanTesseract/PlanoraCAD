//! Vorausrechnen ([`planora_feature::ahead`]): Das Dokument übernimmt, was eine Kopie im
//! Hintergrund schon gerechnet hat, aber nie ein Ergebnis zu einem anderen Stand.

use crate::pattern_features::{hole, plate};
use planora_feature::*;
use planora_kernel::boolean::{cancel_at_check_for_tests, checks_for_tests};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

fn flag() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}

/// Alles, woran ein Unterschied zu sehen wäre: Schritte mit Ergebnis, Versionen, Körper.
fn state(d: &Document) -> String {
    let steps: Vec<_> = d
        .features()
        .iter()
        .map(|f| (f.id, f.version(), f.status.clone(), d.result_version(f.id)))
        .collect();
    let bodies: Vec<_> = d.visible_bodies().iter().map(|b| b.solid.clone()).collect();
    format!("{steps:?} {bodies:?}")
}

/// Zahl der Prüfstellen Boolescher Operationen, die `work` in diesem Thread durchläuft.
fn effort(work: impl FnOnce()) -> u64 {
    let before = checks_for_tests();
    work();
    checks_for_tests() - before
}

/// Skizze und Schnitt eines Lochs bei `x`, fertig zum Anlegen in `d`: Beide Läufe eines Befehls
/// bekommen wie im Programm dieselbe Eingabe.
fn cut(d: &Document, x: f64) -> impl Fn(&mut Document) + Clone + use<> {
    let mut made = d.clone();
    let h = hole(&mut made, x);
    let kinds: Vec<FeatureKind> = made.features()[made.features().len() - 2..]
        .iter()
        .map(|f| f.kind.clone())
        .collect();
    assert_eq!(made.features().last().map(|f| f.id), Some(h));
    move |d| {
        for kind in &kinds {
            d.add_feature("Loch", kind.clone()).unwrap();
        }
    }
}

#[test]
fn a_finished_run_is_taken_over() {
    let mut d = Document::new();
    plate(&mut d);
    let add = cut(&d, 20.0);
    let (mut copy, ahead_add) = (d.clone(), add.clone());
    let done = std::thread::spawn(move || {
        ahead::record(&flag(), || ahead_add(&mut copy)).map(|((), a)| a)
    });
    let done = done.join().unwrap().expect("nicht abgebrochen");
    assert_eq!(done.len(), 2);

    let mut plain = d.clone();
    assert!(effort(|| add(&mut plain)) > 0);
    let work = effort(|| ahead::replay(done, || add(&mut d)));
    assert_eq!(work, 0, "das Dokument rechnet nicht noch einmal");
    assert_eq!(state(&d), state(&plain));
    // Danach geht es weiter wie ohne Vorausrechnen.
    let more = cut(&d, 50.0);
    more(&mut d);
    more(&mut plain);
    assert_eq!(state(&d), state(&plain));
}

/// Legt der Befehl seine Skizze erst selbst an, hat sie in jedem Lauf einen anderen Stand
/// ([`planora_sketch::model::Sketch::revision`]), aber denselben Inhalt.
#[test]
fn a_command_with_its_own_sketch_is_taken_over() {
    let mut d = Document::new();
    plate(&mut d);
    let mut copy = d.clone();
    let (_, done) = ahead::record(&flag(), || hole(&mut copy, 20.0)).unwrap();
    let mut plain = d.clone();
    hole(&mut plain, 20.0);
    let work = effort(|| {
        ahead::replay(done, || hole(&mut d, 20.0));
    });
    assert_eq!(work, 0, "das Dokument rechnet nicht noch einmal");
    assert_eq!(state(&d), state(&plain));

    // Eine Skizze mit anderem Inhalt ist ein anderes Modell.
    let mut copy = d.clone();
    let (_, done) = ahead::record(&flag(), || hole(&mut copy, 50.0)).unwrap();
    let mut plain = d.clone();
    hole(&mut plain, 51.0);
    ahead::replay(done, || hole(&mut d, 51.0));
    assert_eq!(state(&d), state(&plain));
}

#[test]
fn a_run_for_another_state_is_not_taken_over() {
    let mut d = Document::new();
    let p = plate(&mut d);
    let (add, other_add) = (cut(&d, 20.0), cut(&d, 30.0));
    let mut copy = d.clone();
    let ((), done) = ahead::record(&flag(), || add(&mut copy)).unwrap();
    // Andere Eingabe an derselben Stelle: gleiche Kennungen und Versionen, anderes Modell.
    let mut plain = d.clone();
    other_add(&mut plain);
    let mut other = d.clone();
    ahead::replay(done, || other_add(&mut other));
    assert_eq!(state(&other), state(&plain));

    // Das Dokument hat sich inzwischen geändert.
    let mut copy = d.clone();
    let ((), done) = ahead::record(&flag(), || add(&mut copy)).unwrap();
    d.set_suppressed(p, true).unwrap();
    d.set_suppressed(p, false).unwrap();
    let mut plain = d.clone();
    add(&mut plain);
    ahead::replay(done, || add(&mut d));
    assert_eq!(state(&d), state(&plain));
}

#[test]
fn going_back_is_taken_over_too() {
    let mut d = Document::new();
    plate(&mut d);
    hole(&mut d, 20.0);
    let before = d.snapshot();
    let mut plain = {
        hole(&mut d, 50.0);
        d.clone()
    };
    let (mut copy, back) = (d.clone(), before.clone());
    let (_, done) = ahead::record(&flag(), || copy.restore(back).unwrap()).unwrap();
    let back = before.clone();
    let work = effort(|| {
        ahead::replay(done, || d.restore(back).unwrap());
    });
    assert_eq!(work, 0);
    plain.restore(before).unwrap();
    assert_eq!(state(&d), state(&plain));
}

#[test]
fn a_cancelled_run_gives_nothing() {
    let mut d = Document::new();
    plate(&mut d);
    let h = hole(&mut d, 20.0);
    d.set_suppressed(h, true).unwrap();
    // Der Schnitt selbst bekommt kein Abbruchflag; er endet trotzdem an seiner Prüfstelle.
    let all = effort(|| d.clone().set_suppressed(h, false).unwrap());
    for at in [0, 2] {
        let stop = flag();
        stop.store(at == 0, Ordering::Relaxed);
        let _at = cancel_at_check_for_tests(checks_for_tests() + at);
        let mut copy = d.clone();
        let work = effort(|| {
            let run = || copy.set_suppressed(h, false).unwrap();
            assert!(ahead::record(&stop, run).is_none());
        });
        assert!(work <= at && work < all, "{work} von {all}");
        let status = &copy.feature(h).unwrap().status;
        assert!(matches!(status, FeatureStatus::Error(_)), "{status:?}");
    }
    // Danach ist der Thread wieder frei: gleiche Eingaben, gleiche Arbeit.
    assert_eq!(effort(|| d.set_suppressed(h, false).unwrap()), all);
    assert_eq!(d.feature(h).unwrap().status, FeatureStatus::Ok);
}
