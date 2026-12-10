//! Feste Fehlerkennungen der Plug-in-Körper (Ruling 4, Etappe 7).
//!
//! Der Host hängt nicht vom Feature-Crate ab, darum stehen die Kennungen, die nur das Dokument
//! kennt, hier; die des Hosts stehen in `planora_plugin_host::codes`. `PARAMS_TOO_LARGE` und
//! `INVALID_RECIPE` melden beide Seiten (Host vor dem Kopieren, Dokument beim Eintragen); der Test
//! `plugin_contract` der App prüft, dass beide Fassungen gleich lauten.

/// Das Rezept ist gültig, aber der Kern kann es noch nicht.
pub const UNSUPPORTED: &str = "unsupported";
/// Die Angaben der Bauanleitung taugen nicht (Begründung nach „: “).
pub const INVALID_RECIPE: &str = "invalid-recipe";
/// Die Kennung ist kein Plug-in-Körper, nicht (mehr) vorhanden oder in einen anderen verrechnet.
pub const UNKNOWN_BODY: &str = "unknown-body";
/// Der Körper gehört einem anderen Plug-in.
pub const NOT_OWNER: &str = "not-owner";
/// `params` über 1 MiB.
pub const PARAMS_TOO_LARGE: &str = "params-too-large";
/// Das Byte-Budget eines Schritts oder die Summengrenze der Plug-in-Netze im Dokument
/// ([`crate::MAX_DOCUMENT_PLUGIN_MESH_BYTES`]) ist überschritten; der Host meldet dieselbe
/// Kennung für das Budget eines Schritts.
pub const STEP_TOO_LARGE: &str = "step-too-large";
/// Mehr Änderungen in einem Schritt als erlaubt.
pub const TOO_MANY_BODIES: &str = "too-many-bodies";
/// Das Dokument hat sich seit `begin` so geändert, dass die vorab vergebenen Kennungen nicht
/// mehr stimmen.
pub const DOCUMENT_CHANGED: &str = "document-changed";
/// Der Körper wird noch von Features des Nutzers gebraucht (Namen nach „: “).
pub const IN_USE: &str = "in-use";

/// Der Bau eines Körpers wurde abgebrochen (Text nach „: “); dieselbe Kennung meldet der Host
/// bei `model.distance`/`model.interference`.
pub const CANCELLED: &str = "cancelled";

/// Alle Kennungen dieses Moduls.
pub const BODY_CODES: &[&str] = &[
    UNSUPPORTED,
    INVALID_RECIPE,
    UNKNOWN_BODY,
    NOT_OWNER,
    PARAMS_TOO_LARGE,
    STEP_TOO_LARGE,
    TOO_MANY_BODIES,
    DOCUMENT_CHANGED,
    IN_USE,
    CANCELLED,
];
