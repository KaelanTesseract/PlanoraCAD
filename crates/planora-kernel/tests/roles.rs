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
    // Der Boden bekommt eine Herkunft, er darf keinen Vorsatz erhalten.
    let boden = s
        .faces
        .iter()
        .find(|(_, f)| f.tag.as_ref().is_some_and(|t| t.role == "Boden"))
        .unwrap()
        .0;
    s.faces[boden].tag.as_mut().unwrap().origin = 7;
    s.prefix_roles("korpus");
    assert_eq!(s.faces[boden].tag.as_ref().unwrap().role, "Boden");
    let r = rolle(&s);
    assert_eq!(
        r.iter().filter(|r| r.starts_with("korpus/")).count(),
        s.faces.len() - 1
    );
    assert!(r.contains(&"korpus/Deckel".to_string()));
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

#[test]
fn shell_count_zaehlt_nicht_leere_schalen() {
    let mut s = quader();
    assert_eq!(s.shell_count(), 1);
    // Leere Schale zählt nicht.
    s.shells.push(Shell::default());
    assert_eq!(s.shell_count(), 1);
    // Zweite nicht leere Schale (Hohlraum) zählt mit.
    let f = s.faces.iter().next().unwrap().0;
    s.shells.push(Shell { faces: vec![f] });
    assert_eq!(s.shell_count(), 2);
    // Flächen, aber keine Schalenliste: eine Schale.
    s.shells.clear();
    assert_eq!(s.shell_count(), 1);
    assert_eq!(Solid::new().shell_count(), 0);
}

/// Der Zusatz kopierter Körper ist nirgends zu sehen, auch nicht bei der Kopie einer Kopie.
#[test]
fn role_label_hides_the_copy_suffix() {
    with_lang(&german(), || {
        for role in [
            "Deckel",
            "Rundung 1",
            "korpus#3/Wand 2",
            "Loch 1, Wand 3",
            "Eigene Marke",
        ] {
            let first = copy_role(role, 0, 12);
            let second = copy_role(&first, 3, 15);
            assert!(second.starts_with(role));
            assert_eq!(role_label(&first), role_label(role));
            assert_eq!(role_label(&second), role_label(role));
            assert_eq!(copied_from(&second), Some((first.as_str(), 15)));
            assert_eq!(base_role(&second), role);
        }
        // Kein gültiger Zusatz: Die Marke bleibt, wie sie ist.
        for role in ["a⧉b", "a⧉1", "a⧉1.x", "Deckel"] {
            assert_eq!(copied_from(role), None);
            assert_eq!(base_role(role), role);
        }
        assert_eq!(
            copy_role("Deckel", 2, 7),
            format!("Deckel{COPY_ROLE_MARK}2.7")
        );
    });
}

/// Kennungen der Schale: Vorsilbe, Herkunft und Rolle der Quellfläche.
#[test]
fn role_label_schale() {
    with_lang(&german(), || {
        assert_eq!(role_label("innen/0/Wand 1"), "Wand 1, innen");
        assert_eq!(role_label("aussen/12/Deckel"), "Deckel, außen");
        assert_eq!(role_label("rand/3/Deckel"), "Deckel, Rand");
        assert_eq!(role_label("kante/0/Boden|0/Wand 4"), "Kante Boden / Wand 4");
        assert_eq!(
            role_label("ecke/0/Wand 1|0/Wand 4|0/Boden"),
            "Ecke Wand 1 / Wand 4 / Boden"
        );
        assert_eq!(
            role_label("innen/5/korpus#3/Wand 2"),
            "korpus 3: Wand 2, innen"
        );
        // Ohne Herkunftsnummer bleibt es eine Verbund-Marke.
        assert_eq!(role_label("innen/Deckel"), "innen: Deckel");
    });
    with_lang(&english(), || {
        assert_eq!(role_label("innen/0/Wand 1"), "Wall 1, inside");
        assert_eq!(role_label("kante/0/Boden|0/Wand 4"), "Edge Bottom / Wall 4");
    });
}

/// Die Marken der Bohrung („Bohrung 3.7 Wand“) nennen in jeder Meldung Kennung und Zone in der
/// Sprache des Programms, auch als Kopie, im Verbund und an einer Schale.
#[test]
fn role_label_bohrung() {
    with_lang(&german(), || {
        assert_eq!(role_label("Bohrung 3.7 Wand"), "Bohrung 3.7 Wand");
    });
    with_lang(&english(), || {
        assert_eq!(role_label("Bohrung 3.7 Wand"), "Hole 3.7 Wall");
        assert_eq!(role_label("korpus/Bohrung 0 Spitze"), "korpus: Hole 0 Tip");
        assert_eq!(
            role_label("kante/0/Boden|3/Bohrung 3.7 Senkung⧉0.5"),
            "Edge Bottom / Hole 3.7 Recess"
        );
        // Keine Zone der Bohrung: Unbekanntes bleibt.
        assert_eq!(role_label("Bohrung 3.7 Rest"), "Bohrung 3.7 Rest");
        let too_large = planora_kernel::blend::error::BlendError::TooLarge {
            face: "Bohrung 3.7 Wand".into(),
        };
        assert!(too_large.to_string().contains("Hole 3.7 Wall"));
    });
}
