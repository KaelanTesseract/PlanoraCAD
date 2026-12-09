//! Feste Fehlerkennungen des Hosts an einer Stelle.
//!
//! Eine Kennung ist der Anfang des Fehlertexts, den ein Plug-in vergleichen darf (nicht
//! übersetzt). Steht danach ein Text, trennt ihn „: “ ([`with_text`]). Die Kennungen der Körper,
//! die nur das Dokument kennt (`unsupported`, `not-owner`, `unknown-body`, `in-use`,
//! `too-many-bodies`, `document-changed`), stehen in `planora_feature::plugin_codes`; die Tabelle
//! aller Kennungen und Grenzen steht in `planora_app::plugin_contract`.

/// Eine Job-Instanz ruft eine Schnittstelle, die ein Job nicht hat.
pub const NOT_IN_JOB: &str = "not-in-job";
/// `job.start`, wenn zu viele Jobs laufen oder warten oder ihre Eingaben zu groß sind.
pub const TOO_MANY_JOBS: &str = "too-many-jobs";
/// `job.start` mit `watch` ungleich `none`, ohne offenes Dokument.
pub const NO_DOCUMENT: &str = "no-document";
/// `data.write` oder `data.append` über `data-mb`.
pub const DATA_FULL: &str = "data-full";
/// `finish` ohne vorheriges `append` auf dasselbe Ziel.
pub const NOT_APPENDING: &str = "not-appending";
/// `document.begin`/`begin-long`, wenn schon ein Schritt offen ist.
pub const TRANSACTION_OPEN: &str = "transaction-open";
/// `bodies.insert`/`replace`/`remove` ohne offenen Schritt.
pub const NO_TRANSACTION: &str = "no-transaction";
/// `bodies.insert`/`replace`, wenn `params` größer als `MAX_BODY_PARAMS` ist.
pub const PARAMS_TOO_LARGE: &str = "params-too-large";
/// `bodies.insert`/`replace`, wenn der offene Schritt sein Byte-Budget `MAX_STEP_BODY_BYTES`
/// überschritte.
pub const STEP_TOO_LARGE: &str = "step-too-large";
/// Die Bauanleitung eines Körpers taugt nicht (mit Begründung nach „: “).
pub const INVALID_RECIPE: &str = "invalid-recipe";
/// `model.distance` und `model.interference`, wenn die Rechnung abgebrochen wird (harte Frist des
/// Aufrufs), und `bodies.insert-compound`/`replace-compound`, wenn der Bau abgebrochen wird
/// (`planora_feature::plugin_codes::CANCELLED`); der übersetzte Text folgt nach „: “.
pub const CANCELLED: &str = "cancelled";
/// Ein Dienst des Programms fehlt (zum Beispiel in `init`, wo es die Dienste noch nicht gibt);
/// der übersetzte Text folgt nach „: “.
pub const SERVICE_UNAVAILABLE: &str = "service-unavailable";

/// Alle Kennungen dieses Hosts (für die Tabelle des Programms).
pub const HOST_CODES: &[&str] = &[
    NOT_IN_JOB,
    TOO_MANY_JOBS,
    NO_DOCUMENT,
    DATA_FULL,
    NOT_APPENDING,
    TRANSACTION_OPEN,
    NO_TRANSACTION,
    PARAMS_TOO_LARGE,
    STEP_TOO_LARGE,
    INVALID_RECIPE,
    CANCELLED,
    SERVICE_UNAVAILABLE,
];

/// Kennung mit Text dahinter: `"<code>: <text>"`.
pub fn with_text(code: &str, text: &str) -> String {
    format!("{code}: {text}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kennung_mit_text() {
        assert_eq!(with_text(INVALID_RECIPE, "Dicke"), "invalid-recipe: Dicke");
    }

    #[test]
    fn kennungen_sind_verschieden() {
        let mut v = HOST_CODES.to_vec();
        v.sort_unstable();
        v.dedup();
        assert_eq!(v.len(), HOST_CODES.len());
    }
}
