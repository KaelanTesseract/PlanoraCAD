//! Stabile Profil-Kennungen (Plug-ins Etappe 6, Task 9).

use planora_math::{DVec2, Frame, Tolerance};
use planora_sketch::model::Sketch;
use planora_sketch::{CurveId, ProfileRef, parse_profile_key, profile_key};

fn sketch() -> Sketch {
    Sketch::new(Frame::WORLD, "S", Tolerance::default())
}

fn circle(s: &mut Sketch, x: f64, y: f64, r: f64) -> CurveId {
    let c = s.add_point(x, y).unwrap();
    s.add_circle(c, r).unwrap()
}

#[test]
fn schluessel_rundreise() {
    let mut s = sketch();
    s.add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(10.0, 5.0))
        .unwrap();
    circle(&mut s, 5.0, 2.5, 1.0);
    let e = s.profiles();
    assert_eq!(e.refs.len(), 2);
    for r in &e.refs {
        let key = profile_key(r);
        assert!(key.starts_with("p1:"));
        let back = parse_profile_key(&key).expect("Kennung lesbar");
        // gleiche Stücke (sortiert), bitgenau
        assert_eq!(profile_key(&back), key);
        assert_eq!(back.outer.len(), r.outer.len());
        assert_eq!(back.holes.len(), r.holes.len());
        for p in &r.outer {
            assert!(back.outer.contains(p));
        }
        for p in &r.holes {
            assert!(back.holes.contains(p));
        }
    }
    // das Rechteck mit Loch hat Löcher
    assert!(e.refs.iter().any(|r| !r.holes.is_empty()));
    // kaputt oder fremd
    assert!(parse_profile_key("").is_none());
    assert!(parse_profile_key("p2:1|").is_none());
    assert!(parse_profile_key("p1:garbage|").is_none());
    assert!(parse_profile_key("p1:|").is_none());
}

#[test]
fn schluessel_unabhaengig_von_der_reihenfolge() {
    let mut s = sketch();
    let a = circle(&mut s, 0.0, 0.0, 1.0);
    let b = circle(&mut s, 10.0, 0.0, 2.0);
    let e = s.profiles();
    let key_of = |e: &planora_sketch::ExtractedProfiles, c: CurveId| {
        let i = e
            .refs
            .iter()
            .position(|r| r.outer.iter().any(|p| p.curve == c))
            .unwrap();
        profile_key(&e.refs[i])
    };
    let (ka, kb) = (key_of(&e, a), key_of(&e, b));
    assert_ne!(ka, kb);
    // eine dritte Kurve ändert die Reihenfolge der Profile, nicht die Kennungen der anderen
    circle(&mut s, -5.0, 0.0, 1.0);
    let e2 = s.profiles();
    assert_eq!(key_of(&e2, a), ka);
    assert_eq!(key_of(&e2, b), kb);
    // und die Stücke in anderer Reihenfolge geben dieselbe Kennung
    let mut r: ProfileRef = e.refs[0].clone();
    let before = profile_key(&r);
    r.outer.reverse();
    assert_eq!(profile_key(&r), before);
}

#[test]
fn zu_lange_kennung_wird_abgelehnt() {
    let mut s = sketch();
    circle(&mut s, 0.0, 0.0, 1.0);
    let key = profile_key(&s.profiles().refs[0]);
    assert!(parse_profile_key(&key).is_some());
    // wohlgeformt, aber mit viel zu vielen Stücken
    let piece = key
        .strip_prefix("p1:")
        .unwrap()
        .split('|')
        .next()
        .unwrap()
        .to_string();
    let viele = vec![piece.clone(); planora_sketch::MAX_PROFILE_KEY_PIECES].join(",");
    assert!(parse_profile_key(&format!("p1:{viele}|")).is_none());
    // wohlgeformt, aber über der Byte-Grenze
    let gross =
        vec![piece.clone(); planora_sketch::MAX_PROFILE_KEY_BYTES / piece.len() + 1].join(",");
    assert!(gross.len() > planora_sketch::MAX_PROFILE_KEY_BYTES);
    assert!(parse_profile_key(&format!("p1:{gross}|")).is_none());
}
