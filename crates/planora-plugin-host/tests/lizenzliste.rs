//! Die Lizenzliste der Paket-Crate ist genau die `allow`-Liste aus `deny.toml` des Programms.
//! (Der Test liegt hier, weil die Paket-Crate nichts vom Quellcode des Programms wissen darf.)

use planora_plugin_host::licenses::GPL_COMPATIBLE;

#[test]
fn license_list_matches_deny_toml() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../deny.toml");
    let text = std::fs::read_to_string(path).unwrap();
    let table: toml::Table = toml::from_str(&text).unwrap();
    let allow: Vec<&str> = table["licenses"]["allow"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(allow, GPL_COMPATIBLE);
}
