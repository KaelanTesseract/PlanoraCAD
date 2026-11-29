//! Fehler als feste Kennungen mit Werten statt fertiger Sätze.
//!
//! Diese Crate übersetzt nichts: Das Programm setzt aus Kennung und Werten per `tr!` einen Text
//! in der Sprache des Programms zusammen, `cargo-planora` und der Test-Host mit einer eigenen
//! de/en-Tabelle nach Systemsprache.

/// Ein Fehler mit fester Kennung (`manifest-bad-id`, `package-missing`, `zip-read-bad`, …) und
/// den benannten Werten, die in den Text gehören.
pub trait Coded {
    /// Die feste Kennung, zugleich der Schlüssel der Übersetzung (ohne Präfix).
    fn code(&self) -> &'static str;
    /// Die Werte zur Kennung in fester Reihenfolge: Name und Wert als Text.
    fn args(&self) -> Vec<(&'static str, String)>;
}

/// Die Kurzform fürs Protokoll: `kennung (name=wert, name=wert)`; ohne Werte nur die Kennung.
/// Nicht für Nutzer gedacht, die sehen den übersetzten Text.
pub(crate) fn log_form(e: &dyn Coded, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.write_str(e.code())?;
    let args = e.args();
    if args.is_empty() {
        return Ok(());
    }
    f.write_str(" (")?;
    for (i, (name, value)) in args.iter().enumerate() {
        if i > 0 {
            f.write_str(", ")?;
        }
        write!(f, "{name}={value}")?;
    }
    f.write_str(")")
}
