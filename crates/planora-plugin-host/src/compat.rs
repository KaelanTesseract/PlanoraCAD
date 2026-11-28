//! Umwandlungen zwischen den Typen der Verträge 0.2 und 0.3.
//!
//! 0.3 fügt nur hinzu: Jeder 0.2-Wert hat ein 0.3-Gegenstück. Die Laufzeit arbeitet mit den
//! 0.4-Typen; ein 0.2-Plug-in wird über diese Umwandlungen und dann über `compat_0_3` an denselben
//! Code angeschlossen.
//! Richtung 0.2 → 0.3 für alles, was vom Plug-in kommt (Dialoge, Anmeldung, Baum), Richtung
//! 0.3 → 0.2 für alles, was das Programm hineinreicht; die gemeinsamen Werte beider Richtungen
//! (`HostInfo`, Dialog-Ereignisse, Ergebnisse, Dokument, Modell, Baum-Ereignisse) gehen in beide.

use crate::bindings::v0_2::planora::plugin::types as alt;
use crate::bindings::v0_3::planora::plugin::types as neu;

/// Wandelt eine Liste Stück für Stück.
pub(crate) fn liste<T: Into<U>, U>(v: Vec<T>) -> Vec<U> {
    v.into_iter().map(Into::into).collect()
}

/// Aufzählungen ohne Nutzlast: gleiche Fälle, beide Richtungen.
macro_rules! gleiche_faelle {
    ($t:ident { $($v:ident),* $(,)? }) => {
        impl From<alt::$t> for neu::$t {
            fn from(x: alt::$t) -> Self {
                match x { $(alt::$t::$v => neu::$t::$v),* }
            }
        }
        impl From<neu::$t> for alt::$t {
            fn from(x: neu::$t) -> Self {
                match x { $(neu::$t::$v => alt::$t::$v),* }
            }
        }
    };
}

gleiche_faelle!(Level {
    Info,
    Warning,
    Error
});
gleiche_faelle!(Right {
    Net,
    FsFolder,
    ModelRead,
    ModelWrite
});
gleiche_faelle!(FileMode { Open, Save });
gleiche_faelle!(Unit {
    None,
    Length,
    Angle
});
gleiche_faelle!(PickKind { Sketch, Profile });
gleiche_faelle!(DocumentEvent {
    Opened,
    Switched,
    ChangedByUndo,
    Closed
});

/// Werte, deren Felder sich in beiden Richtungen gleich wandeln (Feld für Feld mit `Into`).
macro_rules! gleiche_felder {
    ($t:ident { $($f:ident),* $(,)? }) => {
        impl From<alt::$t> for neu::$t {
            fn from(x: alt::$t) -> Self {
                neu::$t { $($f: x.$f.into()),* }
            }
        }
        impl From<neu::$t> for alt::$t {
            fn from(x: neu::$t) -> Self {
                alt::$t { $($f: x.$f.into()),* }
            }
        }
    };
}

gleiche_felder!(HostInfo {
    api_version,
    program_version,
    language
});
gleiche_felder!(Section { schema, bytes });
gleiche_felder!(HttpResponse { status, body });
gleiche_felder!(Placement {
    origin,
    x_dir,
    normal
});

// --- vom Plug-in zum Programm (0.2 → 0.3) ---

impl From<alt::FileFilter> for neu::FileFilter {
    fn from(x: alt::FileFilter) -> Self {
        neu::FileFilter {
            label_key: x.label_key,
            extensions: x.extensions,
        }
    }
}

impl From<alt::NumberField> for neu::NumberField {
    fn from(x: alt::NumberField) -> Self {
        neu::NumberField {
            value: x.value,
            unit: x.unit.into(),
            formula: x.formula,
        }
    }
}

impl From<alt::OptionItem> for neu::OptionItem {
    fn from(x: alt::OptionItem) -> Self {
        neu::OptionItem {
            id: x.id,
            label_key: x.label_key,
        }
    }
}

impl From<alt::Column> for neu::Column {
    fn from(x: alt::Column) -> Self {
        neu::Column {
            id: x.id,
            label_key: x.label_key,
        }
    }
}

impl From<alt::Row> for neu::Row {
    fn from(x: alt::Row) -> Self {
        neu::Row {
            id: x.id,
            cells: x.cells,
        }
    }
}

impl From<alt::FieldKind> for neu::FieldKind {
    fn from(x: alt::FieldKind) -> Self {
        match x {
            alt::FieldKind::Label => neu::FieldKind::Label,
            alt::FieldKind::Text(t) => neu::FieldKind::Text(t),
            alt::FieldKind::Number(n) => neu::FieldKind::Number(n.into()),
            alt::FieldKind::Toggle(b) => neu::FieldKind::Toggle(b),
            alt::FieldKind::Choice((o, s)) => neu::FieldKind::Choice((liste(o), s)),
            alt::FieldKind::Buttons((o, s)) => neu::FieldKind::Buttons((liste(o), s)),
            alt::FieldKind::Table((c, r, s)) => neu::FieldKind::Table((liste(c), liste(r), s)),
            alt::FieldKind::Group(g) => neu::FieldKind::Group(g),
            alt::FieldKind::Separator => neu::FieldKind::Separator,
            alt::FieldKind::Pick(k) => neu::FieldKind::Pick(k.into()),
        }
    }
}

impl From<alt::Field> for neu::Field {
    fn from(x: alt::Field) -> Self {
        neu::Field {
            id: x.id,
            label_key: x.label_key,
            kind: x.kind.into(),
        }
    }
}

impl From<alt::Dialog> for neu::Dialog {
    fn from(x: alt::Dialog) -> Self {
        neu::Dialog {
            id: x.id,
            title_key: x.title_key,
            fields: liste(x.fields),
        }
    }
}

impl From<alt::Command> for neu::Command {
    /// Ein 0.2-Befehl gehört zu keinem Arbeitsbereich.
    fn from(x: alt::Command) -> Self {
        neu::Command {
            id: x.id,
            label_key: x.label_key,
            icon: x.icon,
            shortcut: x.shortcut,
            workspace: None,
        }
    }
}

impl From<alt::Registration> for neu::Registration {
    /// Ein 0.2-Plug-in hat keine Arbeitsbereiche.
    fn from(x: alt::Registration) -> Self {
        neu::Registration {
            commands: liste(x.commands),
            workspaces: Vec::new(),
        }
    }
}

impl From<alt::TreeNode> for neu::TreeNode {
    fn from(x: alt::TreeNode) -> Self {
        neu::TreeNode {
            id: x.id,
            parent: x.parent,
            label: x.label,
            icon: x.icon,
            visible: x.visible,
            commands: x.commands,
        }
    }
}

// --- in beiden Richtungen (Ereignisse, Ergebnisse, Modell) ---

impl From<alt::Picked> for neu::Picked {
    fn from(x: alt::Picked) -> Self {
        match x {
            alt::Picked::None => neu::Picked::None,
            alt::Picked::Sketch(s) => neu::Picked::Sketch(s),
            alt::Picked::Profile(p) => neu::Picked::Profile(p),
        }
    }
}

impl From<neu::Picked> for alt::Picked {
    fn from(x: neu::Picked) -> Self {
        match x {
            neu::Picked::None => alt::Picked::None,
            neu::Picked::Sketch(s) => alt::Picked::Sketch(s),
            neu::Picked::Profile(p) => alt::Picked::Profile(p),
        }
    }
}

impl From<alt::FieldValue> for neu::FieldValue {
    fn from(x: alt::FieldValue) -> Self {
        match x {
            alt::FieldValue::Text(t) => neu::FieldValue::Text(t),
            alt::FieldValue::Number(n) => neu::FieldValue::Number(n),
            alt::FieldValue::Toggle(b) => neu::FieldValue::Toggle(b),
            alt::FieldValue::Choice(c) => neu::FieldValue::Choice(c),
            alt::FieldValue::Table(t) => neu::FieldValue::Table(t),
            alt::FieldValue::Picked(p) => neu::FieldValue::Picked(p.into()),
        }
    }
}

impl From<neu::FieldValue> for alt::FieldValue {
    fn from(x: neu::FieldValue) -> Self {
        match x {
            neu::FieldValue::Text(t) => alt::FieldValue::Text(t),
            neu::FieldValue::Number(n) => alt::FieldValue::Number(n),
            neu::FieldValue::Toggle(b) => alt::FieldValue::Toggle(b),
            neu::FieldValue::Choice(c) => alt::FieldValue::Choice(c),
            neu::FieldValue::Table(t) => alt::FieldValue::Table(t),
            neu::FieldValue::Picked(p) => alt::FieldValue::Picked(p.into()),
        }
    }
}

impl From<alt::DialogEvent> for neu::DialogEvent {
    fn from(x: alt::DialogEvent) -> Self {
        match x {
            alt::DialogEvent::Changed((id, v)) => neu::DialogEvent::Changed((id, v.into())),
            alt::DialogEvent::Ok(werte) => {
                neu::DialogEvent::Ok(werte.into_iter().map(|(id, v)| (id, v.into())).collect())
            }
            alt::DialogEvent::Cancel => neu::DialogEvent::Cancel,
        }
    }
}

impl From<neu::DialogEvent> for alt::DialogEvent {
    fn from(x: neu::DialogEvent) -> Self {
        match x {
            neu::DialogEvent::Changed((id, v)) => alt::DialogEvent::Changed((id, v.into())),
            neu::DialogEvent::Ok(werte) => {
                alt::DialogEvent::Ok(werte.into_iter().map(|(id, v)| (id, v.into())).collect())
            }
            neu::DialogEvent::Cancel => alt::DialogEvent::Cancel,
        }
    }
}

impl From<alt::RequestResult> for neu::RequestResult {
    fn from(x: alt::RequestResult) -> Self {
        match x {
            alt::RequestResult::Granted => neu::RequestResult::Granted,
            alt::RequestResult::Denied => neu::RequestResult::Denied,
            alt::RequestResult::Http(h) => neu::RequestResult::Http(h.into()),
            alt::RequestResult::Failed(e) => neu::RequestResult::Failed(e),
            alt::RequestResult::File(h) => neu::RequestResult::File(h),
            alt::RequestResult::Cancelled => neu::RequestResult::Cancelled,
        }
    }
}

impl From<neu::RequestResult> for alt::RequestResult {
    fn from(x: neu::RequestResult) -> Self {
        match x {
            neu::RequestResult::Granted => alt::RequestResult::Granted,
            neu::RequestResult::Denied => alt::RequestResult::Denied,
            neu::RequestResult::Http(h) => alt::RequestResult::Http(h.into()),
            neu::RequestResult::Failed(e) => alt::RequestResult::Failed(e),
            neu::RequestResult::File(h) => alt::RequestResult::File(h),
            neu::RequestResult::Cancelled => alt::RequestResult::Cancelled,
        }
    }
}

impl From<alt::SketchInfo> for neu::SketchInfo {
    fn from(x: alt::SketchInfo) -> Self {
        neu::SketchInfo {
            id: x.id,
            name: x.name,
            plane: x.plane.into(),
        }
    }
}

impl From<neu::SketchInfo> for alt::SketchInfo {
    fn from(x: neu::SketchInfo) -> Self {
        alt::SketchInfo {
            id: x.id,
            name: x.name,
            plane: x.plane.into(),
        }
    }
}

impl From<alt::Segment> for neu::Segment {
    fn from(x: alt::Segment) -> Self {
        match x {
            alt::Segment::Line(l) => neu::Segment::Line(l),
            alt::Segment::Arc(a) => neu::Segment::Arc(a),
            alt::Segment::Polyline(p) => neu::Segment::Polyline(p),
        }
    }
}

impl From<neu::Segment> for alt::Segment {
    fn from(x: neu::Segment) -> Self {
        match x {
            neu::Segment::Line(l) => alt::Segment::Line(l),
            neu::Segment::Arc(a) => alt::Segment::Arc(a),
            neu::Segment::Polyline(p) => alt::Segment::Polyline(p),
        }
    }
}

impl From<alt::Profile> for neu::Profile {
    fn from(x: alt::Profile) -> Self {
        neu::Profile {
            outer: liste(x.outer),
            holes: x.holes.into_iter().map(liste).collect(),
        }
    }
}

impl From<neu::Profile> for alt::Profile {
    fn from(x: neu::Profile) -> Self {
        alt::Profile {
            outer: liste(x.outer),
            holes: x.holes.into_iter().map(liste).collect(),
        }
    }
}

impl From<alt::TreeEvent> for neu::TreeEvent {
    fn from(x: alt::TreeEvent) -> Self {
        match x {
            alt::TreeEvent::Select => neu::TreeEvent::Select,
            alt::TreeEvent::SetVisible(v) => neu::TreeEvent::SetVisible(v),
            alt::TreeEvent::Command(c) => neu::TreeEvent::Command(c),
        }
    }
}

impl From<neu::TreeEvent> for alt::TreeEvent {
    fn from(x: neu::TreeEvent) -> Self {
        match x {
            neu::TreeEvent::Select => alt::TreeEvent::Select,
            neu::TreeEvent::SetVisible(v) => alt::TreeEvent::SetVisible(v),
            neu::TreeEvent::Command(c) => alt::TreeEvent::Command(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registration_0_2_has_no_workspaces() {
        let r: neu::Registration = alt::Registration {
            commands: vec![alt::Command {
                id: "a".into(),
                label_key: "k".into(),
                icon: Some("i".into()),
                shortcut: None,
            }],
        }
        .into();
        assert!(r.workspaces.is_empty());
        assert_eq!(r.commands[0].workspace, None);
        assert_eq!(r.commands[0].icon.as_deref(), Some("i"));
    }

    #[test]
    fn dialog_event_roundtrip() {
        let e = neu::DialogEvent::Ok(vec![
            (
                "p".into(),
                neu::FieldValue::Picked(neu::Picked::Profile((3, 1))),
            ),
            ("n".into(), neu::FieldValue::Number((2.5, "2.5 mm".into()))),
        ]);
        let zurueck: neu::DialogEvent = alt::DialogEvent::from(e.clone()).into();
        assert_eq!(zurueck, e);
    }

    #[test]
    fn profile_roundtrip() {
        let p = neu::Profile {
            outer: vec![neu::Segment::Line((0.0, 0.0, 1.0, 0.0))],
            holes: vec![vec![neu::Segment::Polyline(vec![(0.0, 1.0), (2.0, 3.0)])]],
        };
        let zurueck: neu::Profile = alt::Profile::from(p.clone()).into();
        assert_eq!(zurueck, p);
    }
}
