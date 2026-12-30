//! Teile einer Versionsdatei, die dieser Programmstand nicht kennt (etwa Platinen aus einem
//! anderen Zweig): Beim Lesen fallen sie weg, und die nächste gespeicherte Version enthält sie
//! nicht mehr. Hier werden sie nur benannt, damit der Nutzer es vorher erfährt.
//!
//! Geprüft werden die Felder der obersten Ebene; dort liegt jeder eigene Bereich eines Dokuments.

use crate::format::VersionFile;
use serde::Deserialize;
use serde::de::{self, Deserializer, IgnoredAny, Visitor};
use std::collections::BTreeMap;

/// Liest aus `Deserialize` nur die Feldnamen des Typs, damit keine zweite Liste zu pflegen ist.
struct Fields<'a>(&'a mut &'static [&'static str]);

impl<'de> Deserializer<'de> for Fields<'_> {
    type Error = de::value::Error;

    fn deserialize_any<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Self::Error> {
        Err(de::Error::custom("no struct"))
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        fields: &'static [&'static str],
        _: V,
    ) -> Result<V::Value, Self::Error> {
        *self.0 = fields;
        Err(de::Error::custom("only the names"))
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf option
        unit unit_struct newtype_struct seq tuple tuple_struct map enum identifier ignored_any
    }
}

/// Die Namen der unbekannten Felder in `text`, sortiert. Lässt er sich nicht lesen, keine (das
/// meldet das Lesen selbst).
pub(crate) fn unknown_parts(text: &str) -> Vec<String> {
    let mut known: &'static [&'static str] = &[];
    let _ = VersionFile::deserialize(Fields(&mut known));
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    serde_json::from_str::<BTreeMap<String, IgnoredAny>>(text)
        .unwrap_or_default()
        .into_keys()
        .filter(|k| !known.contains(&k.as_str()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::unknown_parts;
    use std::path::Path;

    #[test]
    fn only_foreign_fields_are_named() {
        let t = r#"{"format":24,"marker":0,"naechste_id":1,"features":[],
            "entwuerfe":[{"id":1}],"bauteile":[{"id":2}]}"#;
        assert_eq!(unknown_parts(t), ["bauteile", "entwuerfe"]);
        assert!(unknown_parts("kein JSON").is_empty());
    }

    /// Keine unserer Testdateien aus alten Formaten bekommt den Hinweis.
    #[test]
    fn old_files_have_no_unknown_parts() {
        fn walk(dir: &Path, seen: &mut usize) {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    walk(&p, seen);
                } else if p.extension().is_some_and(|x| x == "json") {
                    let text = std::fs::read_to_string(&p).unwrap_or_default();
                    if text.contains("\"naechste_id\"") {
                        assert_eq!(unknown_parts(&text), Vec::<String>::new(), "{p:?}");
                        *seen += 1;
                    }
                }
            }
        }
        let mut seen = 0;
        walk(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests"),
            &mut seen,
        );
        assert!(seen >= 10, "{seen}");
    }
}
