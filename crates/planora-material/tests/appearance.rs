use std::collections::HashSet;

use planora_material::{
    Appearance, AppearanceGroup, Gloss, MaterialGroup, appearance_library, builtin,
    builtin_appearance, library,
};

fn spread(c: [u8; 3]) -> u8 {
    c.iter().max().unwrap() - c.iter().min().unwrap()
}

#[test]
fn every_material_has_color_and_gloss() {
    assert_eq!(library().len(), 52);
    for m in library() {
        match m.group {
            MaterialGroup::Metals => assert!(
                matches!(m.gloss, Gloss::Glossy | Gloss::Satin),
                "{} ist ein Metall: glänzend oder seidig",
                m.id
            ),
            MaterialGroup::Wood => assert_eq!(m.gloss, Gloss::Matte, "{}", m.id),
            _ => {}
        }
        assert_ne!(m.color, [0, 0, 0], "{} hat eine echte Farbe", m.id);
    }
}

#[test]
fn material_colors_are_distinguishable() {
    for (i, a) in library().iter().enumerate() {
        for b in &library()[i + 1..] {
            if a.group != b.group {
                continue;
            }
            let d: u32 = (0..3)
                .map(|k| u32::from(a.color[k].abs_diff(b.color[k])))
                .sum();
            assert!(d >= 30, "{} und {} sind zu ähnlich (Δ{d})", a.id, b.id);
        }
    }
}

#[test]
fn appearance_library_complete() {
    let lib = appearance_library();
    assert!(lib.len() >= 28, "nur {} Einträge", lib.len());
    for g in [
        AppearanceGroup::Paint,
        AppearanceGroup::Plastic,
        AppearanceGroup::Metal,
        AppearanceGroup::Other,
    ] {
        let n = lib.iter().filter(|a| a.group == g).count();
        assert!(n >= 3, "Gruppe {} hat nur {n}", g.id());
        assert_ne!(g.display_name(), format!("appearance-group-{}", g.id()));
    }
    assert!(lib.iter().all(|a| a.group != AppearanceGroup::Custom));
    let mut ids = HashSet::new();
    for a in lib {
        assert!(ids.insert(a.id.clone()), "doppelt: {}", a.id);
        assert!(a.name.is_empty());
        assert!(builtin_appearance(&a.id).is_some());
        let key = format!("appearance-{}", a.id);
        for lang in [planora_i18n::german(), planora_i18n::english()] {
            planora_i18n::with_lang(&lang, || {
                let text = a.display_name();
                assert!(
                    !text.is_empty() && text != key,
                    "{} ohne Text in {}",
                    a.id,
                    lang.id()
                );
            });
        }
    }
    assert!(builtin_appearance("gibt-es-nicht").is_none());
}

#[test]
fn gloss_names_and_ids() {
    for g in Gloss::ALL {
        assert_eq!(Gloss::from_id(g.id()), Some(g));
        for lang in [planora_i18n::german(), planora_i18n::english()] {
            planora_i18n::with_lang(&lang, || {
                let text = g.display_name();
                assert!(
                    !text.starts_with("gloss-"),
                    "{g:?} ohne Text in {}",
                    lang.id()
                );
            });
        }
    }
    assert_eq!(Gloss::from_id("blank"), None);
}

#[test]
fn steel_is_grey_glossy() {
    let s = builtin("steel").unwrap();
    assert_eq!(s.gloss, Gloss::Glossy);
    assert!(spread(s.color) <= 30, "Stahl ist grau: {:?}", s.color);
}

#[test]
fn pla_is_matte_or_satin() {
    let p = builtin("pla").unwrap();
    assert!(matches!(p.gloss, Gloss::Matte | Gloss::Satin));
}

#[test]
fn rgba_uses_srgb_values_like_the_palette() {
    let a = Appearance {
        id: "t".into(),
        name: "T".into(),
        group: AppearanceGroup::Custom,
        color: [255, 0, 51],
        gloss: Gloss::Matte,
    };
    let c = a.rgba();
    assert_eq!(c[0], 1.0);
    assert_eq!(c[1], 0.0);
    assert!((c[2] - 0.2).abs() < 1e-6);
    assert_eq!(c[3], 1.0);
}

#[test]
fn material_appearance_is_derived() {
    let m = builtin("brass-cuzn37").unwrap();
    let a = m.appearance();
    assert_eq!(a.id, "mat:brass-cuzn37");
    assert_eq!(a.group, AppearanceGroup::Other);
    assert_eq!((a.color, a.gloss), (m.color, m.gloss));
    assert_eq!(a.display_name(), m.display_name());
}

#[test]
fn color_text_round_trip() {
    use planora_material::{format_color, parse_color};
    assert_eq!(parse_color("#9AA3ad"), Some([0x9a, 0xa3, 0xad]));
    assert_eq!(format_color([0x9a, 0xa3, 0xad]), "#9aa3ad");
    for bad in ["9aa3ad", "#9aa3a", "#9aa3adff", "#gg0000", "", "#äöü"] {
        assert_eq!(parse_color(bad), None, "{bad}");
    }
}
