//! Fehlertexte mit fester Kennung.

/// Kennung mit Text dahinter: `"<kennung>: <text>"`. Die Kennung ist der Anfang des Fehlertexts
/// vor „: “; der Text danach darf sich ändern.
pub fn with_text(code: &str, text: &str) -> String {
    format!("{code}: {text}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kennung_mit_text() {
        assert_eq!(
            with_text("invalid-recipe", "Dicke"),
            "invalid-recipe: Dicke"
        );
    }
}
