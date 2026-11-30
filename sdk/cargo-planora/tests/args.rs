use cargo_planora::{Befehl, KENNUNGEN, Sprache, parse, text};
use std::path::PathBuf;

mod common;
use common::s;

#[test]
fn cargo_ruft_mit_planora() {
    assert!(matches!(
        parse(&s(&["planora", "build", "--release"])),
        Ok(Befehl::Build { release: true, .. })
    ));
    // Ohne das Wort „planora“ (direkter Aufruf) geht es auch.
    assert!(matches!(
        parse(&s(&["build"])),
        Ok(Befehl::Build {
            release: false,
            manifest: None
        })
    ));
}

#[test]
fn unbekannte_option() {
    assert_eq!(
        parse(&s(&["planora", "build", "--x"])).unwrap_err().code,
        "unknown-option"
    );
    assert_eq!(
        parse(&s(&["planora", "frob"])).unwrap_err().code,
        "unknown-command"
    );
}

#[test]
fn new_mit_sdk_angaben() {
    let b = parse(&s(&[
        "planora",
        "new",
        "mein",
        "--sdk-path",
        "../sdk/planora-plugin",
    ]))
    .unwrap();
    assert_eq!(
        b,
        Befehl::New {
            name: "mein".into(),
            sdk_path: Some(PathBuf::from("../sdk/planora-plugin")),
            sdk_git: None,
            tag: None
        }
    );
    let b = parse(&s(&[
        "new",
        "--sdk-git=https://x/y.git",
        "--tag",
        "v1",
        "mein",
    ]))
    .unwrap();
    assert_eq!(
        b,
        Befehl::New {
            name: "mein".into(),
            sdk_path: None,
            sdk_git: Some("https://x/y.git".into()),
            tag: Some("v1".into())
        }
    );
    let code = |a: &[&str]| parse(&s(a)).unwrap_err().code;
    assert_eq!(code(&["new"]), "missing-name");
    assert_eq!(code(&["new", "a", "b"]), "unexpected-argument");
    assert_eq!(code(&["new", "a", "--sdk-path"]), "missing-value");
    assert_eq!(code(&["new", "a", "--tag", "v1"]), "tag-without-git");
    assert_eq!(
        code(&["new", "a", "--sdk-path", "p", "--sdk-git", "u"]),
        "option-conflict"
    );
}

#[test]
fn build_pack_check_und_hilfe() {
    assert_eq!(
        parse(&s(&["build", "--manifest-path", "x/Cargo.toml"])).unwrap(),
        Befehl::Build {
            release: false,
            manifest: Some("x/Cargo.toml".into())
        }
    );
    assert_eq!(
        parse(&s(&["pack", "--out", "o"])).unwrap(),
        Befehl::Pack {
            manifest: None,
            out: Some("o".into())
        }
    );
    assert_eq!(
        parse(&s(&["check"])).unwrap(),
        Befehl::Check { manifest: None }
    );
    assert_eq!(parse(&s(&[])).unwrap(), Befehl::Help { befehl: None });
    assert_eq!(
        parse(&s(&["planora", "new", "--help"])).unwrap(),
        Befehl::Help {
            befehl: Some("new".into())
        }
    );
    assert_eq!(parse(&s(&["--version"])).unwrap(), Befehl::Version);
}

#[test]
fn jede_kennung_hat_de_und_en() {
    for code in KENNUNGEN {
        let de = text(Sprache::De, code, &[]);
        let en = text(Sprache::En, code, &[]);
        assert!(!de.is_empty() && !en.is_empty(), "{code}");
        // Ein Text, den es nicht gibt, kommt als Kennung zurück.
        assert_ne!(de, *code, "{code} fehlt auf Deutsch");
        assert_ne!(en, *code, "{code} fehlt auf Englisch");
        assert_ne!(de, en, "{code} ist in beiden Sprachen gleich");
    }
    for h in [
        "help",
        "help-new",
        "help-build",
        "help-pack",
        "help-check",
        "new-done",
        "build-done",
        "pack-done",
        "check-error",
        "check-hint",
        "check-done",
    ] {
        assert_ne!(text(Sprache::De, h, &[]), text(Sprache::En, h, &[]), "{h}");
    }
}

/// Jede Kennung, mit der der Quellcode einen Fehler baut, steht in der Liste.
#[test]
fn alle_benutzten_kennungen_sind_aufgelistet() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for e in std::fs::read_dir(src).unwrap() {
        let p = e.unwrap().path();
        if p.file_name().is_some_and(|n| n == "fehler.rs") {
            continue;
        }
        let t = std::fs::read_to_string(&p).unwrap();
        for anfang in ["Fehler::neu(\"", "Befund::fehler(\"", "Befund::hinweis(\""] {
            for stueck in t.split(anfang).skip(1) {
                let code = stueck.split('"').next().unwrap();
                assert!(KENNUNGEN.contains(&code), "{code} in {}", p.display());
            }
        }
    }
}

#[test]
fn hilfe_von_new_nennt_sdk_git_bis_zum_release() {
    for sp in [Sprache::De, Sprache::En] {
        assert!(text(sp, "help-new", &[]).contains("--sdk-git"));
    }
}

#[test]
fn hilfe_von_build_nennt_die_lizenzliste() {
    for sp in [Sprache::De, Sprache::En] {
        assert!(text(sp, "help-build", &[]).contains("licenses.toml"));
        assert!(!text(sp, "help-check", &[]).contains("nächsten Fassung"));
        assert!(!text(sp, "help-check", &[]).contains("next version"));
    }
}
