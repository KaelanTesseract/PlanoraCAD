//! Prüfungen der eingebauten Materialbibliothek.

use planora_material::{Accuracy, MaterialGroup, builtin, library};

#[test]
fn library_has_all_spec_materials() {
    assert_eq!(library().len(), 52);
    assert_eq!(builtin("pla").unwrap().density, 1240.0);
    assert_eq!(builtin("steel").unwrap().density, 7850.0);
    for g in [
        MaterialGroup::Metals,
        MaterialGroup::Plastics,
        MaterialGroup::Wood,
        MaterialGroup::Other,
    ] {
        assert!(library().iter().any(|m| m.group == g), "Gruppe {g:?} leer");
    }
    assert!(library().iter().all(|m| m.group != MaterialGroup::Custom));
    // Reihenfolge wie Spec §5: Metalle zuerst, Wasser zuletzt.
    assert_eq!(library().first().unwrap().id, "steel");
    assert_eq!(library().last().unwrap().id, "water");
    assert!(builtin("gibt-es-nicht").is_none());
}

#[test]
fn every_material_has_texts_and_source() {
    let mut ids = std::collections::BTreeSet::new();
    for m in library() {
        assert!(ids.insert(m.id.clone()), "Kennung doppelt: {}", m.id);
        assert!(m.density > 0.0, "{}", m.id);
        assert!(
            m.source.as_deref().is_some_and(|s| !s.trim().is_empty()),
            "{}",
            m.id
        );
        assert!(m.is_builtin());
        for lang in [planora_i18n::german(), planora_i18n::english()] {
            planora_i18n::with_lang(&lang, || {
                let text = m.display_name();
                assert!(
                    !text.is_empty() && text != format!("material-{}", m.id),
                    "Text fehlt: {} ({})",
                    m.id,
                    lang.id()
                );
            });
        }
    }
    for g in [
        MaterialGroup::Metals,
        MaterialGroup::Plastics,
        MaterialGroup::Wood,
        MaterialGroup::Other,
        MaterialGroup::Custom,
    ] {
        for lang in [planora_i18n::german(), planora_i18n::english()] {
            planora_i18n::with_lang(&lang, || {
                let text = g.display_name();
                assert!(
                    !text.is_empty() && !text.starts_with("material-group-"),
                    "{g:?}"
                );
            });
        }
    }
}

#[test]
fn display_name_of_custom_material_is_its_name() {
    let m = planora_material::Material {
        id: "user-1".into(),
        name: "Mein Zeug".into(),
        group: MaterialGroup::Custom,
        density: 1250.0,
        source: None,
        color: planora_material::DEFAULT_COLOR,
        gloss: planora_material::DEFAULT_GLOSS,
    };
    assert_eq!(m.display_name(), "Mein Zeug");
    assert!(!m.is_builtin());
    assert!((m.density_g_cm3() - 1.25).abs() < 1e-12);
}

#[test]
fn accuracy_tolerances() {
    assert_eq!(Accuracy::default(), Accuracy::High);
    assert_eq!(Accuracy::Low.tolerance(), 1e-3);
    assert_eq!(Accuracy::Medium.tolerance(), 1e-5);
    assert_eq!(Accuracy::High.tolerance(), 1e-8);
    assert_eq!(Accuracy::VeryHigh.tolerance(), 1e-10);
}

/// Alle 52 Werte aus Spec §5 (g/cm³ mal 1000) in der Reihenfolge der Liste.
#[test]
fn densities_match_spec() {
    const SPEC: [(&str, f64); 52] = [
        ("steel", 7850.0),
        ("stainless-1-4301", 7900.0),
        ("cast-iron", 7200.0),
        ("aluminium-6061", 2700.0),
        ("aluminium-7075", 2810.0),
        ("alsi10mg", 2680.0),
        ("copper", 8960.0),
        ("brass-cuzn37", 8440.0),
        ("bronze-cusn8", 8800.0),
        ("titanium-ti6al4v", 4430.0),
        ("zinc", 7140.0),
        ("magnesium-az31", 1770.0),
        ("lead", 11340.0),
        ("silver", 10490.0),
        ("gold", 19320.0),
        ("pla", 1240.0),
        ("petg", 1270.0),
        ("abs", 1040.0),
        ("asa", 1070.0),
        ("tpu-95a", 1210.0),
        ("pa12", 1010.0),
        ("pa6", 1140.0),
        ("pc", 1200.0),
        ("pp", 900.0),
        ("pe-hd", 950.0),
        ("pom", 1410.0),
        ("pmma", 1180.0),
        ("pvc", 1400.0),
        ("resin-sla", 1180.0),
        ("pla-cf", 1290.0),
        ("petg-cf", 1300.0),
        ("spruce", 470.0),
        ("pine", 520.0),
        ("beech", 720.0),
        ("oak", 690.0),
        ("birch", 650.0),
        ("maple", 650.0),
        ("balsa", 160.0),
        ("plywood-birch", 680.0),
        ("mdf", 750.0),
        ("chipboard", 650.0),
        ("osb", 620.0),
        ("glass", 2500.0),
        ("concrete", 2400.0),
        ("granite", 2700.0),
        ("rubber-nr", 1200.0),
        ("silicone", 1100.0),
        ("cork", 240.0),
        ("cfrp", 1600.0),
        ("gfrp", 1900.0),
        ("alumina", 3950.0),
        ("water", 1000.0),
    ];
    let lib = library();
    assert_eq!(lib.len(), SPEC.len());
    for (m, (id, density)) in lib.iter().zip(SPEC) {
        assert_eq!(m.id, id);
        assert_eq!(m.density, density, "{id}");
    }
    let count = |g: MaterialGroup| lib.iter().filter(|m| m.group == g).count();
    assert_eq!(count(MaterialGroup::Metals), 15);
    assert_eq!(count(MaterialGroup::Plastics), 16);
    assert_eq!(count(MaterialGroup::Wood), 11);
    assert_eq!(count(MaterialGroup::Other), 10);
}

/// P1-8 (F4): Die Fusion-Hilfe nennt keine Dichten der Bibliothek, Abweichungen ließen sich
/// nicht feststellen; korrigiert würde nur mit einer öffentlichen Quelle, die nicht von Autodesk
/// stammt. Die Tabelle hält je Material den geprüften Wert und die Art der Quelle in
/// `materials.txt` fest (Wikipedia, Norm, Handbuch, Herstellerdatenblatt).
#[test]
fn library_densities_match_the_checked_values() {
    const CHECKED: [(&str, f64, &str); 52] = [
        ("steel", 7850.0, "Wikipedia"),
        ("stainless-1-4301", 7900.0, "DIN EN"),
        ("cast-iron", 7200.0, "Wikipedia"),
        ("aluminium-6061", 2700.0, "ASM Handbook"),
        ("aluminium-7075", 2810.0, "ASM Handbook"),
        ("alsi10mg", 2680.0, "Datenblatt"),
        ("copper", 8960.0, "Wikipedia"),
        ("brass-cuzn37", 8440.0, "DIN EN"),
        ("bronze-cusn8", 8800.0, "DIN EN"),
        ("titanium-ti6al4v", 4430.0, "ASM Handbook"),
        ("zinc", 7140.0, "Wikipedia"),
        ("magnesium-az31", 1770.0, "ASM Handbook"),
        ("lead", 11340.0, "Wikipedia"),
        ("silver", 10490.0, "Wikipedia"),
        ("gold", 19320.0, "Wikipedia"),
        ("pla", 1240.0, "Datenblatt"),
        ("petg", 1270.0, "Datenblatt"),
        ("abs", 1040.0, "Datenblatt"),
        ("asa", 1070.0, "Datenblatt"),
        ("tpu-95a", 1210.0, "Datenblatt"),
        ("pa12", 1010.0, "Datenblatt"),
        ("pa6", 1140.0, "Datenblatt"),
        ("pc", 1200.0, "Datenblatt"),
        ("pp", 900.0, "Datenblatt"),
        ("pe-hd", 950.0, "Datenblatt"),
        ("pom", 1410.0, "Datenblatt"),
        ("pmma", 1180.0, "Datenblatt"),
        ("pvc", 1400.0, "Datenblatt"),
        ("resin-sla", 1180.0, "Datenblatt"),
        ("pla-cf", 1290.0, "Datenblatt"),
        ("petg-cf", 1300.0, "Datenblatt"),
        ("spruce", 470.0, "Wikipedia"),
        ("pine", 520.0, "Wikipedia"),
        ("beech", 720.0, "Wikipedia"),
        ("oak", 690.0, "Wikipedia"),
        ("birch", 650.0, "Wikipedia"),
        ("maple", 650.0, "Wikipedia"),
        ("balsa", 160.0, "Wikipedia"),
        ("plywood-birch", 680.0, "Datenblatt"),
        ("mdf", 750.0, "Datenblatt"),
        ("chipboard", 650.0, "Datenblatt"),
        ("osb", 620.0, "Datenblatt"),
        ("glass", 2500.0, "Wikipedia"),
        ("concrete", 2400.0, "DIN EN"),
        ("granite", 2700.0, "Wikipedia"),
        ("rubber-nr", 1200.0, "Wikipedia"),
        ("silicone", 1100.0, "Datenblatt"),
        ("cork", 240.0, "Wikipedia"),
        ("cfrp", 1600.0, "Wikipedia"),
        ("gfrp", 1900.0, "Wikipedia"),
        ("alumina", 3950.0, "Datenblatt"),
        ("water", 1000.0, "Wikipedia"),
    ];
    let lib = library();
    assert_eq!(lib.len(), CHECKED.len());
    for (id, density, source) in CHECKED {
        let m = builtin(id).unwrap_or_else(|| panic!("{id} fehlt"));
        assert_eq!(m.density, density, "{id}");
        let s = m.source.as_deref().unwrap_or_default();
        assert!(s.starts_with(source), "{id}: source {s:?}");
        let lower = s.to_lowercase();
        assert!(
            !lower.contains("autodesk") && !lower.contains("fusion"),
            "{id}: source must not be Autodesk"
        );
    }
}
