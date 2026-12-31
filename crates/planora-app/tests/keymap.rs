//! Tastenbelegung (Keymap): Voreinstellung wie Fusion für die vorhandenen Aktionen,
//! Doppelbelegung je Bereich, Ändern/Tauschen/Zurücksetzen, Texte zum Anzeigen und Speichern,
//! Laden der Abweichungen aus der Konfiguration (mit Hinweisen) und Speichern über den
//! Arbeitsbereich (nur im Temp-Ordner).

mod common;

use egui::Key;
use planora_app::keymap::text::{
    binding_text, chord_text, gesture_text, is_modifier_key, parse_binding, stored_text,
};
use planora_app::keymap::{
    Action, Area, Binding, Gesture, KeyChord, Keymap, MouseButton, SetResult,
};
use planora_app::workspace::Workspace;
use planora_project::config::Config;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

fn chord(key: Key, ctrl: bool, shift: bool, alt: bool) -> KeyChord {
    KeyChord {
        key,
        ctrl,
        shift,
        alt,
    }
}

fn key(k: Key) -> Binding {
    Binding::Key(chord(k, false, false, false))
}

fn ctrl(k: Key) -> Binding {
    Binding::Key(chord(k, true, false, false))
}

fn ctrl_shift(k: Key) -> Binding {
    Binding::Key(chord(k, true, true, false))
}

fn drag(button: MouseButton, shift: bool) -> Binding {
    Binding::Mouse(Gesture::Drag {
        button,
        ctrl: false,
        shift,
        alt: false,
    })
}

fn wheel() -> Binding {
    Binding::Mouse(Gesture::Wheel {
        ctrl: false,
        shift: false,
        alt: false,
    })
}

fn ctrl_wheel() -> Binding {
    Binding::Mouse(Gesture::Wheel {
        ctrl: true,
        shift: false,
        alt: false,
    })
}

fn overrides(entries: &[(&str, &[&str])]) -> BTreeMap<String, Vec<String>> {
    entries
        .iter()
        .map(|(k, v)| (k.to_string(), v.iter().map(|s| s.to_string()).collect()))
        .collect()
}

#[test]
fn defaults_match_the_spec_table_for_existing_actions() {
    let km = Keymap::defaults();
    let want: [(Action, Vec<Binding>); 62] = [
        (Action::New, vec![ctrl(Key::N)]),
        (Action::Projects, vec![ctrl(Key::O)]),
        (Action::Save, vec![ctrl(Key::S)]),
        (Action::Close, vec![ctrl(Key::W)]),
        (Action::Export, vec![ctrl_shift(Key::E)]),
        (Action::FeedbackOpen, vec![ctrl_shift(Key::R)]),
        (Action::Undo, vec![ctrl(Key::Z)]),
        (Action::Redo, vec![ctrl(Key::Y), ctrl_shift(Key::Z)]),
        // TP 8: Linksziehen wählt; Drehen und Schwenken nur noch mit der Mitte (wie Fusion).
        (Action::ViewPan, vec![drag(MouseButton::Middle, false)]),
        (Action::ViewOrbit, vec![drag(MouseButton::Middle, true)]),
        (Action::ViewZoom, vec![wheel(), ctrl_wheel()]),
        // Skizzen 9: „DXF einfügen“ und „SVG einfügen“ gelten auch in der offenen Skizze.
        (Action::InsertDxf, vec![]),
        (Action::InsertSvg, vec![]),
        // „Skizze erstellen“ auch bei offener Skizze (schließt sie erst), ohne Taste ab Werk.
        (Action::CreateSketch, vec![]),
        // Messen (10a): Taste I wie Fusion, im Modell und in der Skizze (Zeichnung: ohne Wirkung).
        (Action::Measure, vec![key(Key::I)]),
        // Physisches Material (10b): ohne Taste wie Fusion, auch in alten Versionen (ansehen).
        (Action::PhysicalMaterial, vec![]),
        (Action::Properties, vec![]),
        // Erscheinungsbild: Taste A wie Fusion, auch in alten Versionen (ansehen, R3).
        (Action::Appearance, vec![key(Key::A)]),
        // Schwerpunkt (10b): ohne Taste wie Fusion.
        (Action::CenterOfMass, vec![]),
        // Querschnittanalyse (10c): ohne Taste wie Fusion, belegbar.
        (Action::SectionAnalysis, vec![]),
        // Interferenz (Kollision): ohne Taste wie Fusion, belegbar.
        (Action::Interference, vec![]),
        // Zebra-Analyse (10e): ohne Taste wie Fusion, belegbar.
        (Action::ZebraAnalysis, vec![]),
        // Entformschräge (10g): ohne Taste wie Fusion, belegbar.
        (Action::DraftAnalysis, vec![]),
        // Zugänglichkeit (10g): ohne Taste wie Fusion, belegbar.
        (Action::AccessibilityAnalysis, vec![]),
        // Krümmungskarte (10f): ohne Taste wie Fusion, belegbar.
        (Action::CurvatureMap, vec![]),
        // Minimalradius (10f): ohne Taste wie Fusion, belegbar.
        (Action::MinimumRadius, vec![]),
        // Isokurvenanalyse (10h): ohne Taste wie Fusion, belegbar.
        (Action::IsocurveAnalysis, vec![]),
        // Krümmungskammanalyse (10h): ohne Taste wie Fusion, belegbar.
        (Action::CurvatureCombAnalysis, vec![]),
        // Entwicklermodus (Plug-ins Etappe 7): „Neu laden“ ohne Taste wie Fusion, belegbar.
        (Action::PluginReload, vec![]),
        // TP 8 E2: Start, Kameraart und Stil ohne Taste wie Fusion, belegbar.
        (Action::ViewHome, vec![]),
        (Action::ViewOrbitFree, vec![]),
        (Action::ViewOrbitConstrained, vec![]),
        (Action::ViewPanTool, vec![]),
        (Action::ViewZoomTool, vec![]),
        (Action::ViewWindowZoom, vec![]),
        (Action::ViewLookAt, vec![]),
        (Action::ViewSetOrbitCenter, vec![]),
        (Action::ViewResetOrbitCenter, vec![]),
        (Action::CameraOrthographic, vec![]),
        (Action::CameraPerspective, vec![]),
        (Action::CameraPerspectiveOrthoFaces, vec![]),
        (Action::StyleShaded, vec![]),
        (Action::StyleShadedHidden, vec![]),
        (Action::StyleShadedVisible, vec![]),
        (Action::StyleWireframe, vec![]),
        (Action::StyleWireframeHidden, vec![]),
        (Action::StyleWireframeVisible, vec![]),
        // „Mehrere Ansichten“: Umschalt+1 wie Fusion.
        (
            Action::ViewMultiToggle,
            vec![Binding::Key(chord(Key::Num1, false, true, false))],
        ),
        // „Ansichten synchronisieren“ und „Ansichten zurücksetzen“ (Task 21): ohne Taste,
        // belegbar.
        (Action::ViewSync, vec![]),
        (Action::ViewReset, vec![]),
        // TP 8 E3: OK und Abbrechen des Markierungsmenüs, belegbar, ohne Taste.
        (Action::MarkingOk, vec![]),
        (Action::MarkingCancel, vec![]),
        // TP 7 E3: Schalter der „Objektsichtbarkeit“ ohne Taste wie Fusion, belegbar.
        (Action::ObjectVisibilityAll, vec![]),
        (Action::ObjectVisibilityOriginPlanes, vec![]),
        (Action::ObjectVisibilityOriginPlaneNames, vec![]),
        (Action::ObjectVisibilityConstructionPlanes, vec![]),
        (Action::ObjectVisibilityConstructionPlaneNames, vec![]),
        (Action::ObjectVisibilityConstructionAxes, vec![]),
        (Action::ObjectVisibilityConstructionPoints, vec![]),
        (Action::ObjectVisibilitySketches, vec![]),
        (Action::ObjectVisibilityUcs, vec![]),
        (Action::ObjectVisibilityCosmeticThreads, vec![]),
    ];
    // Die Aktionen für überall; die Modellaktionen prüft `keymap_model.rs`.
    let all = Action::ALL.iter().filter(|a| a.area() == Area::All).count();
    assert_eq!(all, want.len());
    for (a, b) in &want {
        assert_eq!(km.bindings(*a), b.as_slice(), "{a:?}");
        assert_eq!(a.area(), Area::All, "{a:?}");
        assert!(km.is_default(*a));
    }
    // Ids und Anzeigenamen sind eindeutig und nicht leer.
    let mut ids: Vec<_> = Action::ALL.iter().map(|a| a.id()).collect();
    // Anzeigenamen sind je Bereich eindeutig (Fusion nennt „Verschieben/Kopieren“ und
    // „Schneiden“ im Modell und in der Skizze gleich).
    let mut labels: Vec<_> = Action::ALL.iter().map(|a| (a.area(), a.label())).collect();
    ids.sort_unstable();
    ids.dedup();
    labels.sort_unstable();
    labels.dedup();
    assert_eq!(ids.len(), Action::ALL.len());
    assert_eq!(labels.len(), Action::ALL.len());
    assert!(ids.iter().all(|i| !i.is_empty() && i.is_ascii()));
    assert_eq!(Action::Save.id(), "datei.speichern");
    // Die Voreinstellung selbst hat keine Doppelbelegung.
    for &a in Action::ALL {
        for b in km.bindings(a) {
            assert_eq!(km.conflict_for(a, b), None, "{a:?} {b:?}");
        }
    }
    assert_eq!(Area::All.label(), "Überall");
    assert_eq!(Area::Model.label(), "Modell");
    assert_eq!(Area::Sketch.label(), "Skizze");
    assert_eq!(Area::Drawing.label(), "Zeichnung");
    assert_eq!(Area::Canvas.label(), "Zeichenfläche");
    assert_eq!(km.text(Action::Redo), "Strg+Y / Strg+Umschalt+Z");
    assert_eq!(km.text(Action::Export), "Strg+Umschalt+E");
    assert_eq!(km.text(Action::FeedbackOpen), "Strg+Umschalt+R");
}

#[test]
fn conflict_within_area_and_with_all() {
    let km = Keymap::defaults();
    // Eine Taste, die eine Aktion von „Überall“ schon hat, ist in jedem Bereich belegt.
    for area in [
        Area::All,
        Area::Model,
        Area::Sketch,
        Area::Drawing,
        Area::Canvas,
    ] {
        assert!(Keymap::areas_overlap(area, Area::All), "{area:?}");
        assert!(Keymap::areas_overlap(Area::All, area), "{area:?}");
        assert!(Keymap::areas_overlap(area, area), "{area:?}");
    }
    // Verschiedene Bereiche (ohne „Überall“) überschneiden sich nicht: gleiche Taste erlaubt.
    assert!(!Keymap::areas_overlap(Area::Sketch, Area::Model));
    assert!(!Keymap::areas_overlap(Area::Sketch, Area::Drawing));
    assert!(!Keymap::areas_overlap(Area::Model, Area::Drawing));
    // Mit den vorhandenen Aktionen (alle „Überall“): Strg+S ist Speichern.
    assert_eq!(
        km.conflict_for(Action::Undo, &ctrl(Key::S)),
        Some(Action::Save)
    );
    assert_eq!(km.conflict_for(Action::Undo, &ctrl(Key::Q)), None);
    // Die eigene Taste ist kein Konflikt.
    assert_eq!(km.conflict_for(Action::Save, &ctrl(Key::S)), None);
    // Umschalttasten zählen genau: Strg+Umschalt+S ist frei.
    assert_eq!(km.conflict_for(Action::Undo, &ctrl_shift(Key::S)), None);
    // Suche der Aktion zu einer Taste: Bereich zuerst, dann „Überall“.
    assert_eq!(
        km.action_for_key(Area::Sketch, &chord(Key::S, true, false, false)),
        Some(Action::Save)
    );
    assert_eq!(
        km.action_for_key(Area::Model, &chord(Key::Z, true, true, false)),
        Some(Action::Redo)
    );
    assert_eq!(
        km.action_for_key(Area::Model, &chord(Key::Z, true, false, false)),
        Some(Action::Undo)
    );
    assert_eq!(
        km.action_for_key(Area::Model, &chord(Key::Z, false, false, true)),
        None
    );
    assert!(km.matches_key(Action::Redo, &chord(Key::Y, true, false, false)));
    assert!(km.matches_key(Action::Redo, &chord(Key::Z, true, true, false)));
    assert!(!km.matches_key(Action::Undo, &chord(Key::Z, true, true, false)));
}

#[test]
fn set_refuses_on_conflict_and_changes_nothing() {
    let mut km = Keymap::defaults();
    let before = km.clone();
    assert_eq!(
        km.set(Action::Undo, 0, ctrl(Key::S)),
        SetResult::Conflict(Action::Save)
    );
    assert_eq!(km, before);
    // Gelingt: nur die geänderte Belegung, die zweite von Wiederholen bleibt.
    assert_eq!(km.set(Action::Redo, 0, key(Key::F5)), SetResult::Ok);
    assert_eq!(
        km.bindings(Action::Redo),
        [key(Key::F5), ctrl_shift(Key::Z)]
    );
    assert!(!km.is_default(Action::Redo));
    // Strg+Y ist danach frei.
    assert_eq!(km.conflict_for(Action::Undo, &ctrl(Key::Y)), None);
    // Eine Stelle hinter dem Ende hängt eine Belegung an.
    assert_eq!(km.set(Action::Save, 5, ctrl(Key::K)), SetResult::Ok);
    assert_eq!(km.bindings(Action::Save), [ctrl(Key::S), ctrl(Key::K)]);
    // Die eigene andere Belegung erneut setzen: kein Konflikt, keine doppelte Zeile.
    assert_eq!(km.set(Action::Redo, 0, ctrl_shift(Key::Z)), SetResult::Ok);
    assert_eq!(km.bindings(Action::Redo), [ctrl_shift(Key::Z)]);
    // Auf die Voreinstellung zurück ändern zählt wieder als Voreinstellung.
    assert_eq!(km.set(Action::Redo, 1, ctrl(Key::Y)), SetResult::Ok);
    assert_eq!(
        km.bindings(Action::Redo),
        [ctrl_shift(Key::Z), ctrl(Key::Y)]
    );
    assert_eq!(km.set(Action::Redo, 0, ctrl(Key::Y)), SetResult::Ok);
    assert_eq!(km.set(Action::Redo, 1, ctrl_shift(Key::Z)), SetResult::Ok);
    assert!(km.is_default(Action::Redo));
    // Gesten ebenso.
    assert_eq!(
        km.set(Action::ViewZoom, 0, drag(MouseButton::Middle, false)),
        SetResult::Conflict(Action::ViewPan)
    );
}

#[test]
fn swap_gives_the_key_to_the_new_action_and_frees_the_old_one() {
    let mut km = Keymap::defaults();
    km.swap(Action::Undo, 0, ctrl(Key::S));
    assert_eq!(km.bindings(Action::Undo), [ctrl(Key::S)]);
    // Speichern verliert die Taste ersatzlos (bleibt ohne Belegung in der Liste).
    assert!(km.bindings(Action::Save).is_empty());
    assert_eq!(km.text(Action::Save), "–");
    // Strg+Z ist jetzt frei, keine Taste wurde verschluckt.
    assert_eq!(km.conflict_for(Action::Save, &ctrl(Key::Z)), None);
    assert_eq!(
        km.action_for_key(Area::Model, &chord(Key::S, true, false, false)),
        Some(Action::Undo)
    );
    // Eine von zwei Belegungen wegnehmen: die andere bleibt.
    km.swap(Action::Close, 0, ctrl(Key::Y));
    assert_eq!(km.bindings(Action::Redo), [ctrl_shift(Key::Z)]);
    assert_eq!(km.bindings(Action::Close), [ctrl(Key::Y)]);
    // Ohne Konflikt verhält sich Tauschen wie Setzen.
    km.swap(Action::Save, 0, key(Key::F2));
    assert_eq!(km.bindings(Action::Save), [key(Key::F2)]);
}

#[test]
fn tastes_and_gestures_never_conflict_with_each_other() {
    let mut km = Keymap::defaults();
    // Eine Taste neben vorhandenen Gesten und eine Geste neben vorhandenen Tasten.
    assert_eq!(km.set(Action::ViewZoom, 2, ctrl(Key::Q)), SetResult::Ok);
    let g = Binding::Mouse(Gesture::Wheel {
        ctrl: false,
        shift: true,
        alt: false,
    });
    assert_eq!(km.set(Action::Save, 1, g), SetResult::Ok);
    for &a in Action::ALL {
        for b in km.bindings(a) {
            assert_eq!(km.conflict_for(a, b), None, "{a:?} {b:?}");
        }
    }
    // Gleiche Taste, andere Geste: Rad mit Umschalt ist nicht Rad ohne Umschalt.
    assert_eq!(km.conflict_for(Action::Undo, &g), Some(Action::Save));
    assert_eq!(
        km.conflict_for(Action::Undo, &wheel()),
        Some(Action::ViewZoom)
    );
    // Eine Mausgeste ist nie eine Taste.
    assert!(!km.matches_key(Action::ViewZoom, &chord(Key::Q, false, false, false)));
    assert!(km.matches_key(Action::ViewZoom, &chord(Key::Q, true, false, false)));
}

#[test]
fn keys_without_letters_have_german_names_without_plus() {
    for &k in Key::ALL {
        if is_modifier_key(k) {
            continue;
        }
        let t = chord_text(&chord(k, false, false, false));
        assert!(!t.contains('+'), "{k:?}: {t}");
    }
    for (k, name) in [
        (Key::Comma, "Komma"),
        (Key::Minus, "Minus"),
        (Key::Plus, "Plus"),
        (Key::Period, "Punkt"),
        (Key::Questionmark, "Fragezeichen"),
        (Key::OpenBracket, "Eckige Klammer auf"),
        (Key::Colon, "Doppelpunkt"),
        (Key::Slash, "Schrägstrich"),
    ] {
        assert_eq!(chord_text(&chord(k, false, false, false)), name);
    }
    assert_eq!(
        chord_text(&chord(Key::Plus, true, false, false)),
        "Strg+Plus"
    );
    // Kein englischer egui-Name mehr für Satzzeichen und Sondertasten in der Oberfläche.
    for &k in Key::ALL {
        let t = chord_text(&chord(k, false, false, false));
        let english = [
            "Comma",
            "Period",
            "Questionmark",
            "Exclamationmark",
            "Bracket",
            "Colon",
            "Semicolon",
            "Slash",
            "Backtick",
            "Quote",
            "Equals",
            "Pipe",
            "Copy",
            "Paste",
            "Cut",
            "Intl",
        ];
        if !is_modifier_key(k) && k != Key::Backslash {
            assert!(!english.iter().any(|e| t.contains(e)), "{k:?}: {t}");
        }
    }
}

#[test]
fn text_roundtrip_for_every_default_binding() {
    let km = Keymap::defaults();
    for &a in Action::ALL {
        for b in km.bindings(a) {
            let t = binding_text(b);
            assert_eq!(parse_binding(&t), Some(*b), "{a:?}: {t}");
        }
    }
    // Jede Taste mit jeder Kombination der Umschalttasten; eine Umschalttaste allein ist keine
    // Belegung.
    for &k in Key::ALL {
        if is_modifier_key(k) {
            let t = chord_text(&chord(k, false, false, false));
            assert_eq!(parse_binding(&t), None, "{t}");
            assert_eq!(parse_binding(k.name()), None, "{k:?}");
            continue;
        }
        for bits in 0..8u8 {
            let c = chord(k, bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
            let t = chord_text(&c);
            // Ein gespeichertes „Umschalt+!“ ist heute Umschalt+1.
            let want = if c.shift && k == Key::Exclamationmark {
                KeyChord {
                    key: Key::Num1,
                    ..c
                }
            } else {
                c
            };
            assert_eq!(parse_binding(&t), Some(Binding::Key(want)), "{t}");
        }
    }
    // Jede Geste.
    for bits in 0..8u8 {
        let (ctrl, shift, alt) = (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
        let mut all = vec![Gesture::Wheel { ctrl, shift, alt }];
        for button in [MouseButton::Left, MouseButton::Middle, MouseButton::Right] {
            all.push(Gesture::Drag {
                button,
                ctrl,
                shift,
                alt,
            });
        }
        for g in all {
            let t = gesture_text(&g);
            assert_eq!(parse_binding(&t), Some(Binding::Mouse(g)), "{t}");
        }
    }
    // Feste Texte wie in der Oberfläche.
    assert_eq!(
        chord_text(&chord(Key::E, true, true, false)),
        "Strg+Umschalt+E"
    );
    assert_eq!(chord_text(&chord(Key::Delete, false, false, false)), "Entf");
    assert_eq!(
        chord_text(&chord(Key::Space, false, false, false)),
        "Leertaste"
    );
    assert_eq!(chord_text(&chord(Key::E, false, false, false)), "E");
    assert_eq!(chord_text(&chord(Key::Z, false, false, true)), "Alt+Z");
    assert_eq!(
        gesture_text(&Gesture::Drag {
            button: MouseButton::Middle,
            ctrl: false,
            shift: false,
            alt: false
        }),
        "Mittlere Taste ziehen"
    );
    assert_eq!(
        gesture_text(&Gesture::Drag {
            button: MouseButton::Middle,
            ctrl: false,
            shift: true,
            alt: false
        }),
        "Umschalt + Mittlere Taste ziehen"
    );
    assert_eq!(
        gesture_text(&Gesture::Wheel {
            ctrl: false,
            shift: false,
            alt: false
        }),
        "Mausrad"
    );
    assert_eq!(binding_text(&ctrl_wheel()), "Strg + Mausrad");
    assert_eq!(parse_binding("Strg + Mausrad"), Some(ctrl_wheel()));
    // Ungültiges wird abgelehnt.
    for bad in [
        "",
        "Strg+",
        "+S",
        "Strg+Strg+S",
        "Hyper+S",
        "Quatsch",
        "Strg",
        "S+Strg",
        "Mausrad+Strg",
    ] {
        assert_eq!(parse_binding(bad), None, "„{bad}“");
    }
    // Leerzeichen um die Pluszeichen sind egal.
    assert_eq!(parse_binding(" Strg + S "), Some(ctrl(Key::S)));
}

#[test]
fn from_overrides_ignores_unknown_action_invalid_binding_and_duplicates_and_reports_them() {
    // Ohne Abschnitt: Voreinstellung, keine Hinweise.
    let (km, notes) = Keymap::from_overrides(&BTreeMap::new());
    assert_eq!(km, Keymap::defaults());
    assert!(notes.is_empty());

    let (km, notes) = Keymap::from_overrides(&overrides(&[
        ("gibt.es", &["Strg+K"]),
        ("datei.neu", &["Strg+Umschalt+N", "Quatsch"]),
        // Doppelbelegung in der Datei: Neu (früher in der Tabelle) gewinnt.
        ("datei.projekte", &["Strg+Umschalt+N", "Strg+P"]),
        // Nur Ungültiges: die Voreinstellung bleibt.
        ("datei.speichern", &["Strg+Strg+S"]),
        // Leere Liste: ohne Belegung.
        ("datei.schliessen", &[]),
        // Eine Taste, die eine Voreinstellung trägt: die Datei gewinnt, Rückgängig verliert sie.
        ("bearbeiten.wiederholen", &["Strg+Z"]),
    ]));
    assert_eq!(km.bindings(Action::New), [ctrl_shift(Key::N)]);
    assert_eq!(km.bindings(Action::Projects), [ctrl(Key::P)]);
    assert_eq!(km.bindings(Action::Save), [ctrl(Key::S)]);
    assert!(km.bindings(Action::Close).is_empty());
    assert_eq!(km.bindings(Action::Redo), [ctrl(Key::Z)]);
    assert!(km.bindings(Action::Undo).is_empty());
    assert_eq!(km.bindings(Action::Export), [ctrl_shift(Key::E)]);
    // Keine Doppelbelegung nach dem Laden.
    for &a in Action::ALL {
        for b in km.bindings(a) {
            assert_eq!(km.conflict_for(a, b), None, "{a:?} {b:?}");
        }
    }
    let all = notes.join("\n");
    assert_eq!(notes.len(), 5, "{all}");
    assert!(all.contains("gibt.es"), "{all}");
    assert!(all.contains("„Quatsch“"), "{all}");
    assert!(all.contains("„Strg+Strg+S“"), "{all}");
    assert!(
        notes
            .iter()
            .any(|n| n.contains("Strg+Umschalt+N") && n.contains(&Action::Projects.label())),
        "{all}"
    );
    assert!(
        notes
            .iter()
            .any(|n| n.contains("Strg+Z") && n.contains(&Action::Undo.label())),
        "{all}"
    );
}

#[test]
fn to_overrides_writes_only_differences_and_roundtrips() {
    let km = Keymap::defaults();
    assert!(km.to_overrides().is_empty());
    let mut km = Keymap::defaults();
    km.swap(Action::Undo, 0, ctrl(Key::S));
    assert_eq!(
        km.set(Action::ViewOrbit, 1, drag(MouseButton::Right, false)),
        SetResult::Ok
    );
    let o = km.to_overrides();
    assert_eq!(
        o,
        overrides(&[
            (
                "ansicht.drehen",
                &["Umschalt + Mittlere Taste ziehen", "Rechte Taste ziehen"]
            ),
            ("bearbeiten.rueckgaengig", &["Strg+S"]),
            ("datei.speichern", &[]),
        ])
    );
    let (back, notes) = Keymap::from_overrides(&o);
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(back, km);
}

#[test]
fn reset_one_and_all() {
    let mut km = Keymap::defaults();
    km.swap(Action::Undo, 0, ctrl(Key::S));
    assert_eq!(km.set(Action::Redo, 0, key(Key::F4)), SetResult::Ok);
    km.reset(Action::Redo);
    assert!(km.is_default(Action::Redo));
    assert!(!km.is_default(Action::Undo));
    assert!(!km.is_default(Action::Save));
    km.reset_all();
    assert_eq!(km, Keymap::defaults());
    assert_eq!(Keymap::default(), Keymap::defaults());
}

/// Arbeitsbereich ohne Bibliothek, Konfiguration in einem eigenen Temp-Ordner (nie `%APPDATA%`).
fn ws_in_temp(prefix: &str) -> (Workspace, PathBuf, PathBuf) {
    let tmp = common::temp_root(prefix);
    fs::create_dir_all(&tmp).unwrap();
    let mut ws = Workspace::new(None, Config::default());
    let cfg = tmp.join("config.json");
    ws.config_path = cfg.clone();
    (ws, tmp, cfg)
}

#[test]
fn workspace_loads_the_keymap_from_the_config_with_notes() {
    let ws = Workspace::new(
        None,
        Config {
            keys: overrides(&[("datei.neu", &["Strg+Umschalt+N"]), ("weg", &["Strg+K"])]),
            ..Config::default()
        },
    );
    assert_eq!(ws.keymap.bindings(Action::New), [ctrl_shift(Key::N)]);
    assert_eq!(ws.key_notes.len(), 1, "{:?}", ws.key_notes);
    let ws = Workspace::new(None, Config::default());
    assert_eq!(ws.keymap, Keymap::defaults());
    assert!(ws.key_notes.is_empty());
}

#[test]
fn set_keymap_writes_only_keys_in_a_temp_config() {
    let (mut ws, tmp, cfg) = ws_in_temp("planora-tasten-speichern");
    assert_ne!(cfg, Config::config_path(), "nie die echte Datei");
    Config {
        root: Some(tmp.join("Projekte")),
        favorites: vec![tmp.join("Fav")],
        panel_transparency: 20,
        ..Config::default()
    }
    .save_to(&cfg)
    .unwrap();
    let mut km = ws.keymap.clone();
    km.swap(Action::Undo, 0, ctrl(Key::S));
    assert!(ws.set_keymap(km.clone()));
    assert_eq!(ws.keymap, km);
    let disk = Config::read_from(&cfg).unwrap();
    assert_eq!(disk.keys, km.to_overrides());
    assert_eq!(disk.root, Some(tmp.join("Projekte")), "Wurzel bleibt");
    assert_eq!(disk.favorites, [tmp.join("Fav")], "Favoriten bleiben");
    assert_eq!(disk.panel_transparency, 20, "Durchsichtigkeit bleibt");
    // Zurück auf die Voreinstellung entfernt den Abschnitt.
    assert!(ws.set_keymap(Keymap::defaults()));
    let text = fs::read_to_string(&cfg).unwrap();
    assert!(!text.contains("\"keys\""), "{text}");

    // Ohne Schreibrecht: gilt für die Sitzung, die Datei bleibt, wie sie ist.
    let blocker = tmp.join("blockiert");
    fs::write(&blocker, b"x").unwrap();
    ws.config_path = blocker.join("config.json");
    assert!(!ws.set_keymap(km.clone()));
    assert_eq!(ws.keymap, km);
    assert!(ws.keys_pending);
    assert_eq!(fs::read(&blocker).unwrap(), b"x");
    // Das nächste gelungene Schreiben (hier: Favoriten) nimmt die Tasten mit.
    ws.config_path = cfg.clone();
    let mut places = ws.places();
    places.add_favorite(&tmp.join("Teile")).unwrap();
    assert!(ws.save_places(places));
    let disk = Config::read_from(&cfg).unwrap();
    assert_eq!(disk.keys, km.to_overrides());
    assert!(!ws.keys_pending);
    // Ohne Vormerkung bleiben die Tasten auf der Platte (eine andere Instanz darf sie ändern).
    Config::update_at(&cfg, |c| c.keys.clear()).unwrap();
    assert!(ws.try_persist_config());
    assert!(Config::read_from(&cfg).unwrap().keys.is_empty());
    // Vorgemerkt und dann über die Wurzel geschrieben.
    ws.config_path = blocker.join("config.json");
    assert!(!ws.set_keymap(km.clone()));
    ws.config_path = cfg.clone();
    assert!(ws.try_persist_config());
    assert_eq!(Config::read_from(&cfg).unwrap().keys, km.to_overrides());
    // Und über die Durchsichtigkeit.
    ws.config_path = blocker.join("config.json");
    assert!(!ws.set_keymap(Keymap::defaults()));
    ws.config_path = cfg.clone();
    assert!(ws.set_panel_transparency(33));
    let disk = Config::read_from(&cfg).unwrap();
    assert!(disk.keys.is_empty());
    assert_eq!(disk.panel_transparency, 33);

    // Eine unlesbare Datei wird nicht ersetzt.
    fs::write(&cfg, b"{kaputt").unwrap();
    assert!(!ws.set_keymap(km.clone()));
    assert_eq!(fs::read(&cfg).unwrap(), b"{kaputt");
}

#[test]
fn load_notes_are_capped_at_twenty() {
    // 25 ungültige Belegungen bei einer Aktion: 20 Hinweise und „… und 5 weitere“.
    let texts: Vec<String> = (0..25).map(|i| format!("Quatsch{i}")).collect();
    let o = BTreeMap::from([("datei.speichern".to_string(), texts)]);
    let (km, notes) = Keymap::from_overrides(&o);
    assert_eq!(notes.len(), 21, "{notes:?}");
    assert_eq!(notes[20], "… und 5 weitere");
    assert!(notes[19].contains("Quatsch"));
    // Nur Ungültiges: die Voreinstellung gilt.
    assert!(km.is_default(Action::Save));
    // Genau 20: kein Zusatz.
    let texts: Vec<String> = (0..20).map(|i| format!("Quatsch{i}")).collect();
    let o = BTreeMap::from([("datei.speichern".to_string(), texts)]);
    assert_eq!(Keymap::from_overrides(&o).1.len(), 20);
}

#[test]
fn from_overrides_refuses_keys_the_views_need() {
    let (km, notes) = Keymap::from_overrides(&overrides(&[
        ("skizze.linie", &["Entf"]),
        ("skizze.kreis", &["Eingabe"]),
        ("zeichnung.mass", &["Entf"]),
        ("modell.verrunden", &["Tab", "Pfeil links"]),
        // Frei: Eingabe in der Zeichnung, Entf im Modell.
        ("zeichnung.position", &["Eingabe"]),
        ("modell.extrudieren", &["Entf"]),
    ]));
    // Nur Unbrauchbares: es gilt die Voreinstellung.
    assert_eq!(km.bindings(Action::SketchLine), [key(Key::L)]);
    assert_eq!(km.bindings(Action::DrawingDimension), [key(Key::D)]);
    assert_eq!(km.bindings(Action::Fillet), [key(Key::F)]);
    assert_eq!(km.bindings(Action::DrawingBalloon), [key(Key::Enter)]);
    let text = |n: &str| notes.iter().any(|x| x.contains(n));
    assert!(text("„Entf“ ist in der Skizze fest belegt."), "{notes:?}");
    assert!(
        text("„Entf“ ist in der Zeichnung fest belegt."),
        "{notes:?}"
    );
    assert!(text("„Tab“ ist für den Wechsel"), "{notes:?}");
    assert!(text("„Pfeil links“ ist an der Verlaufsleiste"), "{notes:?}");
}

fn double_click(button: MouseButton, ctrl: bool, shift: bool, alt: bool) -> Binding {
    Binding::Mouse(Gesture::DoubleClick {
        button,
        ctrl,
        shift,
        alt,
    })
}

/// Die neuen Ansichtsbefehle (TP 8 E2): Start, drei Kameraarten, sechs Stile.
const NEW_VIEW_ACTIONS: [Action; 10] = [
    Action::ViewHome,
    Action::CameraOrthographic,
    Action::CameraPerspective,
    Action::CameraPerspectiveOrthoFaces,
    Action::StyleShaded,
    Action::StyleShadedHidden,
    Action::StyleShadedVisible,
    Action::StyleWireframe,
    Action::StyleWireframeHidden,
    Action::StyleWireframeVisible,
];

#[test]
fn double_click_text_roundtrip() {
    for b in [
        double_click(MouseButton::Middle, false, false, false),
        double_click(MouseButton::Middle, false, true, false),
        double_click(MouseButton::Middle, true, true, true),
        double_click(MouseButton::Right, true, false, false),
    ] {
        assert_eq!(parse_binding(&binding_text(&b)), Some(b), "{b:?}");
        assert_eq!(parse_binding(&stored_text(&b)), Some(b), "{b:?}");
    }
    let Binding::Mouse(g) = double_click(MouseButton::Middle, false, false, false) else {
        unreachable!()
    };
    assert_eq!(gesture_text(&g), "Doppelklick Mitte");
    assert_eq!(
        binding_text(&double_click(MouseButton::Middle, false, true, false)),
        "Umschalt + Doppelklick Mitte"
    );
    planora_i18n::with_lang(&planora_i18n::english(), || {
        assert_eq!(gesture_text(&g), "Double-click middle");
    });
    // Doppelklick ist kein Ziehen mit derselben Taste.
    assert_ne!(
        parse_binding("Doppelklick Mitte"),
        Some(drag(MouseButton::Middle, false))
    );
}

#[test]
fn f6_fits_in_model_area() {
    let km = Keymap::defaults();
    assert_eq!(Action::ViewFit.id(), "ansicht.einpassen");
    assert_eq!(Action::ViewFit.area(), Area::Model);
    assert_eq!(
        km.bindings(Action::ViewFit),
        [
            key(Key::F6),
            double_click(MouseButton::Middle, false, false, false)
        ]
    );
    assert_eq!(km.text(Action::ViewFit), "F6 / Doppelklick Mitte");
    // F6 gehört im Modell dem Einpassen, auf der Zeichenfläche weiter dem Einpassen dort.
    let f6 = chord(Key::F6, false, false, false);
    assert_eq!(km.action_for_key(Area::Model, &f6), Some(Action::ViewFit));
    assert_eq!(
        km.action_for_key(Area::Canvas, &f6),
        Some(Action::CanvasFit)
    );
    assert_eq!(km.conflict_for(Action::ViewFit, &key(Key::F6)), None);
    // Eine gespeicherte Belegung von vor dem Doppelklick (ohne Eintrag für das Einpassen): die
    // Voreinstellung gilt, ohne Hinweis.
    let (old, notes) = Keymap::from_overrides(&overrides(&[("datei.speichern", &["Strg+Q"])]));
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(old.bindings(Action::ViewFit), km.bindings(Action::ViewFit));
    // Gespeichert wird der Doppelklick wie die anderen Gesten.
    let mut moved = Keymap::defaults();
    let shift_dbl = double_click(MouseButton::Middle, false, true, false);
    assert_eq!(moved.set(Action::ViewFit, 1, shift_dbl), SetResult::Ok);
    let o = moved.to_overrides();
    assert_eq!(
        o.get("ansicht.einpassen").map(Vec::as_slice),
        Some(["F6".to_string(), "Umschalt + Doppelklick Mitte".to_string()].as_slice())
    );
    assert_eq!(Keymap::from_overrides(&o).0, moved);
}

#[test]
fn new_view_actions_and_their_defaults() {
    let km = Keymap::defaults();
    for a in NEW_VIEW_ACTIONS {
        // Nur „Mehrere Ansichten“ hat eine Taste (Umschalt+1 wie Fusion).
        if a == Action::ViewMultiToggle {
            assert_eq!(km.text(a), "Umschalt+1");
        } else {
            assert_eq!(km.bindings(a), [], "{a:?}");
        }
        assert_eq!(a.area(), Area::All, "{a:?}");
        assert!(a.id().starts_with("ansicht."), "{a:?}");
    }
    assert_eq!(Action::ViewHome.id(), "ansicht.start");
    assert_eq!(
        Action::CameraOrthographic.id(),
        "ansicht.kamera_orthografisch"
    );
    assert_eq!(Action::StyleShaded.id(), "ansicht.stil_schattiert");
    // Namen wie in der deutschen Fusion.
    assert_eq!(Action::ViewHome.label(), "Ausgangsansicht");
    assert_eq!(Action::CameraOrthographic.label(), "Orthogonal");
    assert_eq!(Action::StyleWireframe.label(), "Drahtkörper");
    // Ein Doppelklick Mitte lässt sich auf jeden Ansichtsbefehl legen, nicht auf andere Befehle;
    // links und rechts gar nicht (links wählt, rechts öffnet das Kontextmenü).
    let dbl = double_click(MouseButton::Middle, false, true, false);
    for a in NEW_VIEW_ACTIONS
        .into_iter()
        .chain([Action::ViewFit, Action::SketchFit])
    {
        assert_eq!(Keymap::unsupported_text(a, &dbl), None, "{a:?}");
        for b in [MouseButton::Left, MouseButton::Right] {
            let other = double_click(b, false, false, false);
            assert!(Keymap::unsupported_text(a, &other).is_some(), "{a:?} {b:?}");
        }
    }
    assert!(Keymap::unsupported_text(Action::Save, &dbl).is_some());
    // Von Hand in die Datei geschrieben: abgelehnt mit Hinweis, die Vorgabe gilt.
    let (km, notes) = Keymap::from_overrides(&overrides(&[(
        "ansicht.einpassen",
        &["F6", "Doppelklick rechts"],
    )]));
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("Doppelklick rechts"), "{notes:?}");
    assert_eq!(km.bindings(Action::ViewFit), [key(Key::F6)]);
}

#[test]
fn f6_fits_in_sketch_area() {
    // Fusion passt auch in der offenen Skizze ein: eigene Aktion im Bereich Skizze (Überall
    // stieße sich an F6 der Zeichenfläche).
    let km = Keymap::defaults();
    assert_eq!(Action::SketchFit.id(), "skizze.einpassen");
    assert_eq!(Action::SketchFit.area(), Area::Sketch);
    assert_eq!(
        km.bindings(Action::SketchFit),
        [
            key(Key::F6),
            double_click(MouseButton::Middle, false, false, false)
        ]
    );
    assert_eq!(Action::SketchFit.label(), "Anpassen (Skizze)");
    let f6 = chord(Key::F6, false, false, false);
    assert_eq!(
        km.action_for_key(Area::Sketch, &f6),
        Some(Action::SketchFit)
    );
    assert_eq!(km.action_for_key(Area::Model, &f6), Some(Action::ViewFit));
    for b in km.bindings(Action::SketchFit) {
        assert_eq!(km.conflict_for(Action::SketchFit, b), None, "{b:?}");
    }
    // Alte Datei ohne Eintrag: die Vorgabe gilt, ohne Hinweis.
    let (old, notes) = Keymap::from_overrides(&overrides(&[("skizze.linie", &["K"])]));
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(
        old.bindings(Action::SketchFit),
        km.bindings(Action::SketchFit)
    );
}

#[test]
fn saved_f6_on_another_model_action_takes_it_from_view_fit() {
    // Der Nutzer hatte F6 schon einer anderen Modellaktion gegeben (vor TP 8 E2): sie behält es,
    // „Einpassen (3D)“ verliert F6 mit Hinweis und behält den Doppelklick.
    let (km, notes) = Keymap::from_overrides(&overrides(&[("modell.verrunden", &["F6"])]));
    assert_eq!(km.bindings(Action::Fillet), [key(Key::F6)]);
    assert_eq!(
        km.bindings(Action::ViewFit),
        [double_click(MouseButton::Middle, false, false, false)]
    );
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].contains("F6") && notes[0].contains("Anpassen (3D)"),
        "{notes:?}"
    );
    // In der Skizze bleibt F6 dem Einpassen dort.
    assert_eq!(
        km.action_for_key(Area::Sketch, &chord(Key::F6, false, false, false)),
        Some(Action::SketchFit)
    );
}
