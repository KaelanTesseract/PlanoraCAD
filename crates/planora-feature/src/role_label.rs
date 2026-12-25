//! Anzeigename einer Flächenmarke in der Sprache des Programms, samt der Marken der Bohrung, die der
//! Kernel nicht kennt.

use planora_i18n::tr;
use planora_kernel::base_role;
use planora_kernel::blend::topo::role_label as kernel_label;

/// Anzeigename der Marke `role` (`FaceTag.role`). Die Marke selbst ist ein gespeicherter
/// Bezeichner und bleibt deutsch. Marken der Bohrung („Bohrung 3.7 Wand“) übersetzt diese Funktion,
/// alles andere der Kernel: auch die Vorsilben davor, ob Verbund („schlüssel/…“) oder Schale
/// („innen/3/…“, „kante/0/…|3/…“). Den schon übersetzten Teil reicht er unverändert durch.
/// Die Endung einer Kopie („…⧉0.5“) steht nicht im Namen.
pub fn role_label(role: &str) -> String {
    let role = base_role(role);
    let source = |part: &str| {
        // Eine Kantenmarke nennt zwei Flächen, jede mit ihrer eigenen Endung.
        let part = base_role(part);
        let (prefix, mark) = part.rsplit_once('/').unwrap_or(("", part));
        match hole_label(mark) {
            Some(label) if prefix.is_empty() => label,
            Some(label) => format!("{prefix}/{label}"),
            None => part.to_string(),
        }
    };
    let parts: Vec<String> = role.split('|').map(source).collect();
    kernel_label(&parts.join("|"))
}

/// `None`, wenn `role` keine Marke der Bohrung ist.
fn hole_label(role: &str) -> Option<String> {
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
