//! Die Einstellungen eines Plug-ins (Plug-ins Etappe 4): der Einstellungsdialog aus der Anmeldung
//! (`registration.settings`), die gespeicherten Werte als Text (Feld-Kennung → Wert, Zahlen in
//! mm bzw. Grad) und ihre Grenzen.
//!
//! Die Werte stehen in `config.plugins[id].settings` und kommen über
//! [`crate::PluginState::settings`] in den Host. Beim Start stehen sie in `host-info.settings`,
//! `settings.get` liest sie, nach „OK“ im Dialog meldet `on-settings` die geänderten Kennungen.
//! Kennungen, die der Dialog nicht (mehr) hat, bleiben erhalten ([`merge`]).

use crate::MAX_COMMAND_STRING;
use crate::runtime::{Dialog, FieldKind, FieldValue};
use planora_i18n::tr;
use std::collections::BTreeMap;

/// Höchstens so viele Einstellungen (und Felder im Einstellungsdialog).
pub const MAX_SETTINGS: usize = 200;
/// Höchstens so viele Bytes je Wert.
pub const MAX_SETTING_VALUE: usize = 4 << 10;
/// Höchstens so viele Bytes alle Schlüssel und Werte zusammen.
pub const MAX_SETTINGS_TOTAL: usize = 64 << 10;

/// Prüft gespeicherte Einstellungen: höchstens [`MAX_SETTINGS`] Einträge, jeder Schlüssel
/// höchstens [`MAX_COMMAND_STRING`] Bytes, jeder Wert höchstens [`MAX_SETTING_VALUE`], alle
/// Schlüssel und Werte zusammen höchstens [`MAX_SETTINGS_TOTAL`].
pub fn check_settings(s: &BTreeMap<String, String>) -> Result<(), String> {
    let total: usize = s.iter().map(|(k, v)| k.len() + v.len()).sum();
    let ok = s.len() <= MAX_SETTINGS
        && total <= MAX_SETTINGS_TOTAL
        && s.iter()
            .all(|(k, v)| k.len() <= MAX_COMMAND_STRING && v.len() <= MAX_SETTING_VALUE);
    if ok {
        Ok(())
    } else {
        Err(tr!(
            "plugin-settings-too-large",
            count = MAX_SETTINGS.to_string(),
            value = MAX_SETTING_VALUE.to_string(),
            total = MAX_SETTINGS_TOTAL.to_string()
        ))
    }
}

/// Werte eines Dialogs als Text: Text → Text, Zahl → Wert in mm/Grad (`f64` mit Punkt, wie
/// `format_number`, ohne den Dezimaltrenner der Sprache), Schalter → `"true"`/`"false"`,
/// Auswahl → Kennung, Tabelle → gewählte Zeile oder `""`. Ein Formeltext zählt nicht (die
/// Einstellungen kennen keine Parameter). „Im Modell wählen“ gibt es in Einstellungen nicht.
pub fn values_to_settings(values: &[(String, FieldValue)]) -> BTreeMap<String, String> {
    values
        .iter()
        .filter_map(|(id, v)| {
            let text = match v {
                FieldValue::Text(t) => t.clone(),
                FieldValue::Number((value, _)) => format!("{value}"),
                FieldValue::Toggle(b) => b.to_string(),
                FieldValue::Choice(c) => c.clone(),
                FieldValue::Table(row) => row.clone().unwrap_or_default(),
                FieldValue::Picked(_) => return None,
            };
            Some((id.clone(), text))
        })
        .collect()
}

/// Der Dialog mit den gespeicherten Werten vorbelegt (unbekannte Schlüssel stören nicht). Ein
/// Wert, der nicht zum Feld passt (keine Zahl, kein Wahrheitswert, kein Eintrag der Auswahl,
/// keine Zeile der Tabelle), lässt die Vorgabe des Plug-ins stehen.
pub fn prefill(d: &Dialog, s: &BTreeMap<String, String>) -> Dialog {
    let mut out = d.clone();
    for f in &mut out.fields {
        let Some(v) = s.get(&f.id) else {
            continue;
        };
        match &mut f.kind {
            FieldKind::Text(t) => t.clone_from(v),
            FieldKind::Number(n) => {
                if let Ok(x) = v.trim().parse::<f64>()
                    && x.is_finite()
                {
                    n.value = x;
                    n.formula.clear();
                }
            }
            FieldKind::Toggle(b) => {
                if let Ok(x) = v.parse::<bool>() {
                    *b = x;
                }
            }
            FieldKind::Choice((options, selected)) | FieldKind::Buttons((options, selected)) => {
                if options.iter().any(|o| &o.id == v) {
                    selected.clone_from(v);
                }
            }
            FieldKind::Table((_, rows, selected)) => {
                if v.is_empty() {
                    *selected = None;
                } else if rows.iter().any(|r| &r.id == v) {
                    *selected = Some(v.clone());
                }
            }
            _ => {}
        }
    }
    out
}

/// Die Vorgaben des Dialogs als Text (wie [`values_to_settings`] mit den Anfangswerten der
/// Felder): was ein Plug-in ohne gespeicherten Wert zeigt.
pub fn defaults(d: &Dialog) -> BTreeMap<String, String> {
    d.fields
        .iter()
        .filter_map(|f| {
            let text = match &f.kind {
                FieldKind::Text(t) => t.clone(),
                FieldKind::Number(n) => format!("{}", n.value),
                FieldKind::Toggle(b) => b.to_string(),
                FieldKind::Choice((_, s)) | FieldKind::Buttons((_, s)) => s.clone(),
                FieldKind::Table((_, _, s)) => s.clone().unwrap_or_default(),
                _ => return None,
            };
            Some((f.id.clone(), text))
        })
        .collect()
}

/// `old` mit `new` überschrieben; geändert = Schlüssel mit anderem (oder neuem) Wert, in der
/// Reihenfolge der Schlüssel. Schlüssel, die nur in `old` stehen, bleiben.
pub fn merge(
    old: &BTreeMap<String, String>,
    new: BTreeMap<String, String>,
) -> (BTreeMap<String, String>, Vec<String>) {
    let mut merged = old.clone();
    let mut changed = Vec::new();
    for (k, v) in new {
        if old.get(&k) != Some(&v) {
            changed.push(k.clone());
        }
        merged.insert(k, v);
    }
    (merged, changed)
}

/// Prüft den Einstellungsdialog der Anmeldung (zusätzlich zu den Regeln jedes Dialogs):
/// höchstens [`MAX_SETTINGS`] Felder, Kennungen höchstens [`MAX_COMMAND_STRING`] Bytes (sie
/// werden Schlüssel der Einstellungen), keine Vorschau und kein „Im Modell wählen“.
pub(crate) fn check_settings_dialog(d: &Dialog) -> Result<(), String> {
    let bad = d.fields.len() > MAX_SETTINGS
        || d.fields.iter().any(|f| {
            f.id.len() > MAX_COMMAND_STRING
                || matches!(f.kind, FieldKind::Pick(_) | FieldKind::Preview(_))
        });
    if bad {
        return Err(tr!(
            "plugin-settings-invalid",
            max = MAX_SETTINGS.to_string(),
            len = MAX_COMMAND_STRING.to_string()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::{Column, Field, NumberField, OptionItem, PickKind, Picked, Row, Unit};

    fn map(e: &[(&str, &str)]) -> BTreeMap<String, String> {
        e.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    /// `n` Einträge mit Werten aus `len` Bytes.
    fn n_werte(n: usize, len: usize) -> BTreeMap<String, String> {
        (0..n).map(|i| (format!("k{i}"), "x".repeat(len))).collect()
    }

    fn feld(id: &str, kind: FieldKind) -> Field {
        Field {
            id: id.into(),
            label_key: format!("{id}-text"),
            kind,
        }
    }

    fn zahl(value: f64) -> FieldKind {
        FieldKind::Number(NumberField {
            value,
            unit: Unit::Length,
            formula: String::new(),
        })
    }

    fn dialog(fields: Vec<Field>) -> Dialog {
        Dialog {
            id: "einstellungen".into(),
            title_key: "titel".into(),
            fields,
        }
    }

    #[test]
    fn settings_limits() {
        assert!(check_settings(&n_werte(200, 10)).is_ok());
        assert!(check_settings(&n_werte(201, 1)).is_err());
        assert!(check_settings(&n_werte(1, 4097)).is_err());
        assert!(check_settings(&n_werte(1, 4096)).is_ok());
        // Über 64 KiB zusammen.
        assert!(check_settings(&n_werte(20, 4000)).is_err());
        assert!(check_settings(&map(&[(&"k".repeat(MAX_COMMAND_STRING + 1), "1")])).is_err());
    }

    #[test]
    fn unknown_setting_fields_are_kept() {
        let (m, changed) = merge(
            &map(&[("alt", "1"), ("gitter", "5")]),
            map(&[("gitter", "10")]),
        );
        assert_eq!(m, map(&[("alt", "1"), ("gitter", "10")]));
        assert_eq!(changed, vec!["gitter"]);
    }

    #[test]
    fn defaults_as_text() {
        let d = dialog(vec![
            feld("gitter", zahl(5.0)),
            feld("name", FieldKind::Text("a".into())),
            feld("an", FieldKind::Toggle(true)),
            feld("titel", FieldKind::Label),
        ]);
        assert_eq!(
            defaults(&d),
            map(&[("gitter", "5"), ("name", "a"), ("an", "true")])
        );
    }

    #[test]
    fn merge_reports_new_keys_and_not_equal_ones() {
        let (m, changed) = merge(
            &map(&[("gitter", "5")]),
            map(&[("gitter", "5"), ("name", "")]),
        );
        assert_eq!(m, map(&[("gitter", "5"), ("name", "")]));
        assert_eq!(changed, vec!["name"]);
    }

    #[test]
    fn number_stored_in_mm() {
        let s = values_to_settings(&[("gitter".into(), FieldValue::Number((25.4, "1 in".into())))]);
        assert_eq!(s, map(&[("gitter", "25.4")]));
    }

    #[test]
    fn values_as_text() {
        let s = values_to_settings(&[
            ("t".into(), FieldValue::Text("hallo".into())),
            ("z".into(), FieldValue::Number((5.0, String::new()))),
            ("s".into(), FieldValue::Toggle(true)),
            ("a".into(), FieldValue::Choice("b".into())),
            ("tab".into(), FieldValue::Table(None)),
            ("tab2".into(), FieldValue::Table(Some("r1".into()))),
            ("p".into(), FieldValue::Picked(Picked::None)),
        ]);
        assert_eq!(
            s,
            map(&[
                ("t", "hallo"),
                ("z", "5"),
                ("s", "true"),
                ("a", "b"),
                ("tab", ""),
                ("tab2", "r1"),
            ])
        );
    }

    #[test]
    fn prefill_takes_stored_values() {
        let optionen = vec![
            OptionItem {
                id: "a".into(),
                label_key: "a".into(),
            },
            OptionItem {
                id: "b".into(),
                label_key: "b".into(),
            },
        ];
        let d = dialog(vec![
            feld("gitter", zahl(5.0)),
            feld("name", FieldKind::Text(String::new())),
            feld("an", FieldKind::Toggle(false)),
            feld("wahl", FieldKind::Choice((optionen.clone(), "a".into()))),
            feld("wahl2", FieldKind::Choice((optionen, "a".into()))),
            feld(
                "tab",
                FieldKind::Table((
                    vec![Column {
                        id: "c".into(),
                        label_key: "c".into(),
                    }],
                    vec![Row {
                        id: "r1".into(),
                        cells: vec!["1".into()],
                    }],
                    None,
                )),
            ),
            feld("kaputt", zahl(7.0)),
        ]);
        let s = map(&[
            ("gitter", "10"),
            ("name", "x"),
            ("an", "true"),
            ("wahl", "b"),
            ("wahl2", "fehlt"),
            ("tab", "r1"),
            ("kaputt", "keine Zahl"),
            ("unbekannt", "1"),
        ]);
        let p = prefill(&d, &s);
        let kinds: Vec<&FieldKind> = p.fields.iter().map(|f| &f.kind).collect();
        assert!(matches!(kinds[0], FieldKind::Number(n) if n.value == 10.0));
        assert!(matches!(kinds[1], FieldKind::Text(t) if t == "x"));
        assert!(matches!(kinds[2], FieldKind::Toggle(true)));
        assert!(matches!(kinds[3], FieldKind::Choice((_, s)) if s == "b"));
        assert!(matches!(kinds[4], FieldKind::Choice((_, s)) if s == "a"));
        assert!(matches!(kinds[5], FieldKind::Table((_, _, Some(r))) if r == "r1"));
        assert!(matches!(kinds[6], FieldKind::Number(n) if n.value == 7.0));
        assert_eq!(p.fields.len(), d.fields.len());
    }

    #[test]
    fn settings_dialog_rules() {
        assert!(check_settings_dialog(&dialog(vec![feld("gitter", zahl(5.0))])).is_ok());
        let pick = dialog(vec![feld("p", FieldKind::Pick(PickKind::Sketch))]);
        assert!(check_settings_dialog(&pick).is_err());
        let preview = dialog(vec![feld("v", FieldKind::Preview((10, Vec::new())))]);
        assert!(check_settings_dialog(&preview).is_err());
        let viele = dialog(
            (0..=MAX_SETTINGS)
                .map(|i| feld(&format!("f{i}"), FieldKind::Toggle(false)))
                .collect(),
        );
        assert!(check_settings_dialog(&viele).is_err());
        let lang = dialog(vec![feld(&"k".repeat(MAX_COMMAND_STRING + 1), zahl(1.0))]);
        assert!(check_settings_dialog(&lang).is_err());
    }

    #[test]
    fn registration_checks_settings_dialog() {
        let anmeldung = |d: Dialog| crate::runtime::Registration {
            commands: Vec::new(),
            workspaces: Vec::new(),
            settings: Some(d),
        };
        assert!(crate::check_registration(&anmeldung(dialog(vec![feld("g", zahl(1.0))]))).is_ok());
        let pick = dialog(vec![feld("p", FieldKind::Pick(PickKind::Profile))]);
        let e = crate::check_registration(&anmeldung(pick)).unwrap_err();
        assert!(matches!(e, crate::runtime::PluginError::Load(_)), "{e:?}");
        // Die Regeln jedes Dialogs gelten auch hier (doppelte Kennung).
        let doppelt = dialog(vec![feld("g", zahl(1.0)), feld("g", zahl(2.0))]);
        assert!(crate::check_registration(&anmeldung(doppelt)).is_err());
    }
}
