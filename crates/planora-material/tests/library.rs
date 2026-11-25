//! Prüfungen der eingebauten Materialbibliothek.

use planora_material::{Accuracy, DEFAULT_MATERIAL, MaterialGroup, builtin, library};

#[test]
fn library_has_all_spec_materials() {
    assert_eq!(library().len(), 52);
    assert_eq!(builtin("pla").unwrap().density, 1240.0);
    assert_eq!(builtin("steel").unwrap().density, 7850.0);
    assert_eq!(builtin(DEFAULT_MATERIAL).unwrap().id, "steel");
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
