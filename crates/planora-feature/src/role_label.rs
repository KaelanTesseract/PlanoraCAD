//! Anzeigename einer Flächenmarke in der Sprache des Programms, samt der Marken der Bohrung, die der
//! Kernel nicht kennt.

use planora_i18n::tr;
use planora_kernel::blend::topo::role_label as kernel_label;

/// Anzeigename der Marke `role` (`FaceTag.role`). Die Marke selbst ist ein gespeicherter
/// Bezeichner und bleibt deutsch. Marken der Bohrung („Bohrung 3.7 Wand“, auch hinter einer
/// Verbund-Marke „schlüssel/…“) übersetzt diese Funktion, alle anderen der Kernel.
pub fn role_label(role: &str) -> String {
    hole_label(role).unwrap_or_else(|| kernel_label(role))
}

/// `None`, wenn `role` keine Marke der Bohrung ist.
fn hole_label(role: &str) -> Option<String> {
    if let Some((key, rest)) = role.split_once('/') {
        // Den übersetzten Rest reicht der Kernel unverändert durch und setzt den Schlüssel davor.
        return hole_label(rest).map(|label| kernel_label(&format!("{key}/{label}")));
    }
    let (key, zone) = role.strip_prefix("Bohrung ")?.split_once(' ')?;
    if key.is_empty() || !key.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let zone = match zone {
        "Wand" => tr!("feature-role-hole-wall"),
        "Senkung" => tr!("feature-role-hole-sink"),
        "Senkboden" => tr!("feature-role-hole-sink-floor"),
        "Verjüngung" => tr!("feature-role-hole-taper"),
        "Spitze" => tr!("feature-role-hole-tip"),
        "Boden" => tr!("feature-role-hole-floor"),
        "Deckel" => tr!("feature-role-hole-top"),
        _ => return None,
    };
    Some(tr!("feature-role-hole", key = key, zone = zone))
}
