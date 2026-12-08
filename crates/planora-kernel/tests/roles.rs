//! Verbund-Helfer des Kerns: Rollen mit Vorsatz, Kantenwahl zwischen Flächenmengen, Anzeigenamen.

use planora_i18n::{english, german, with_lang};
use planora_kernel::blend::topo::role_label;
use planora_kernel::*;
use planora_math::*;

fn quader() -> Solid {
    let p = Profile {
        outer: ProfileLoop::rectangle(DVec2::ZERO, DVec2::new(10.0, 10.0)),
        holes: vec![],
    };
    AnalyticKernel::default()
        .extrude_tapered(&p, &Frame::WORLD, 5.0, 0.0)
        .unwrap()
}

fn rolle(s: &Solid) -> Vec<String> {
    let mut r: Vec<String> = s
        .faces
        .iter()
        .map(|(_, f)| f.tag.as_ref().map(|t| t.role.clone()).unwrap_or_default())
        .collect();
    r.sort();
    r
}

#[test]
fn prefix_setzt_nur_unzugewiesene() {
    let mut s = quader();
    // Eine Fläche bekommt eine Herkunft, sie darf keinen Vorsatz erhalten.
    let first = s.faces.iter().next().unwrap().0;
    s.faces[first].tag.as_mut().unwrap().origin = 7;
    let alt = s.faces[first].tag.as_ref().unwrap().role.clone();
    s.prefix_roles("korpus");
    assert_eq!(s.faces[first].tag.as_ref().unwrap().role, alt);
    let mit = rolle(&s)
        .iter()
        .filter(|r| r.starts_with("korpus/"))
        .count();
    assert_eq!(mit, s.faces.len() - 1);
    assert!(rolle(&s).contains(&"korpus/Deckel".to_string()) || alt == "Deckel");
}

#[test]
fn edges_between_quader_deckel_wand1() {
    let s = quader();
    let e = s.edges_between(|t| t.role == "Deckel", |t| t.role == "Wand 1");
    assert_eq!(e.len(), 1);
    assert_eq!(s.shell_count(), 1);
}

#[test]
fn edges_between_symmetrisch() {
    let s = quader();
    let ab = s.edges_between(|t| t.role == "Deckel", |t| t.role.starts_with("Wand"));
    let ba = s.edges_between(|t| t.role.starts_with("Wand"), |t| t.role == "Deckel");
    assert_eq!(ab.len(), 4);
    assert_eq!(ab, ba);
    // Wand-Wand-Kanten: 4 senkrechte Kanten; aufsteigend und ohne Doppelte.
    let ww = s.edges_between(
        |t| t.role.starts_with("Wand"),
        |t| t.role.starts_with("Wand"),
    );
    assert_eq!(ww.len(), 4);
    assert!(ww.windows(2).all(|w| w[0].index() < w[1].index()));
}

#[test]
fn role_label_verbund() {
    with_lang(&german(), || {
        assert_eq!(role_label("korpus#3/Wand 2"), "korpus 3: Wand 2");
        assert_eq!(role_label("korpus/Deckel"), "korpus: Deckel");
    });
    with_lang(&english(), || {
        assert_eq!(role_label("korpus#3/Wand 2"), "korpus 3: Wall 2");
        assert_eq!(role_label("korpus/Deckel"), "korpus: Top");
        assert_eq!(role_label("a/Loch 1, Wand 3"), "a: Hole 1, Wall 3");
    });
}
