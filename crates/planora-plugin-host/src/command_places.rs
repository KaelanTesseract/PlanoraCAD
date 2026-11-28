//! Befehlsplätze (Vertrag 0.4, `command.places`): wo das Programm einen Befehl einblendet.
//!
//! Das Plug-in nennt die Plätze als Zeichenketten; das Programm liest sie hier. Ohne Angabe
//! (und bei 0.2/0.3-Plug-ins) steht ein Befehl im Menü „Zusatzmodule“ (`menu.addins`). Ein
//! unbekannter Platz ist kein Fehler: er wird im Protokoll genannt und der Befehl steht
//! zusätzlich im Menü „Zusatzmodule“, damit er erreichbar bleibt. Der Platz `hidden` blendet einen
//! Befehl nirgends ein (weder Menü noch Tastenbelegung): er ist nur über Kontextmenü, Statusknopf
//! und `run-command-in` erreichbar, wie in Fusion ein Befehl ohne Control. `hidden` zusammen mit
//! einem anderen Platz weist die Anmeldung ab.

/// Ein Platz, an dem das Programm einen Plug-in-Befehl einblenden kann.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CommandPlace {
    /// Menü „Erstellen“.
    MenuCreate,
    /// Menü „Einfügen“.
    MenuInsert,
    /// Menü „Prüfen“.
    MenuInspect,
    /// Menü „Zusatzmodule“.
    MenuAddins,
    /// Werkzeugleiste, Gruppe „Erstellen“.
    ToolbarCreate,
    /// Werkzeugleiste, Gruppe „Ändern“.
    ToolbarModify,
    /// Werkzeugleiste, Gruppe „Prüfen“.
    ToolbarInspect,
    /// Kontextmenü eines Körpers im Baum.
    TreeBody,
    /// Nirgends sichtbar (auch nicht in der Tastenbelegung).
    Hidden,
}

impl CommandPlace {
    /// Alle Plätze in fester Reihenfolge.
    pub const ALL: [CommandPlace; 9] = [
        CommandPlace::MenuCreate,
        CommandPlace::MenuInsert,
        CommandPlace::MenuInspect,
        CommandPlace::MenuAddins,
        CommandPlace::ToolbarCreate,
        CommandPlace::ToolbarModify,
        CommandPlace::ToolbarInspect,
        CommandPlace::TreeBody,
        CommandPlace::Hidden,
    ];

    /// Liest einen Platz aus seiner Kennung (`"menu.create"`, …, `"tree.body"`).
    pub fn parse(s: &str) -> Option<CommandPlace> {
        Self::ALL.into_iter().find(|p| p.id() == s)
    }

    /// Die Kennung, wie das Plug-in sie anmeldet.
    pub fn id(self) -> &'static str {
        match self {
            CommandPlace::MenuCreate => "menu.create",
            CommandPlace::MenuInsert => "menu.insert",
            CommandPlace::MenuInspect => "menu.inspect",
            CommandPlace::MenuAddins => "menu.addins",
            CommandPlace::ToolbarCreate => "toolbar.create",
            CommandPlace::ToolbarModify => "toolbar.modify",
            CommandPlace::ToolbarInspect => "toolbar.inspect",
            CommandPlace::TreeBody => "tree.body",
            CommandPlace::Hidden => "hidden",
        }
    }
}

/// Plätze eines Befehls: ohne Angabe `[MenuAddins]`; ein unbekannter Platz wird genannt (zweiter
/// Rückgabewert, in Anmeldereihenfolge, ohne Doppelte) und fügt `MenuAddins` hinzu. Doppelte
/// Plätze zählen einmal, die Reihenfolge ist die von [`CommandPlace::ALL`].
pub fn resolve_places(raw: &[String]) -> (Vec<CommandPlace>, Vec<String>) {
    let mut places = Vec::new();
    let mut unknown: Vec<String> = Vec::new();
    for s in raw {
        match CommandPlace::parse(s) {
            Some(p) => places.push(p),
            None if !unknown.contains(s) => unknown.push(s.clone()),
            None => {}
        }
    }
    if raw.is_empty() || !unknown.is_empty() {
        places.push(CommandPlace::MenuAddins);
    }
    places.sort();
    places.dedup();
    (places, unknown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_resolve() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(
            resolve_places(&[]),
            (vec![CommandPlace::MenuAddins], vec![])
        );
        assert_eq!(
            resolve_places(&s(&["toolbar.create", "menu.create", "menu.create"])),
            (
                vec![CommandPlace::MenuCreate, CommandPlace::ToolbarCreate],
                vec![]
            )
        );
        assert_eq!(
            resolve_places(&s(&["menu.nirgends"])),
            (vec![CommandPlace::MenuAddins], vec!["menu.nirgends".into()])
        );
        // Mischfall: bekannter und unbekannter Platz.
        assert_eq!(
            resolve_places(&s(&["menu.create", "menu.nirgends"])),
            (
                vec![CommandPlace::MenuCreate, CommandPlace::MenuAddins],
                vec!["menu.nirgends".into()]
            )
        );
        // Unbekannter Platz neben `menu.addins`: kein Doppeleintrag.
        assert_eq!(
            resolve_places(&s(&["menu.addins", "x", "x"])),
            (vec![CommandPlace::MenuAddins], vec!["x".into()])
        );
        // `hidden` ist ein bekannter Platz: kein Rückfall auf `menu.addins`.
        assert_eq!(
            resolve_places(&s(&["hidden"])),
            (vec![CommandPlace::Hidden], vec![])
        );
        for p in CommandPlace::ALL {
            assert_eq!(CommandPlace::parse(p.id()), Some(p));
        }
        assert_eq!(CommandPlace::parse("Menu.Create"), None);
    }
}
