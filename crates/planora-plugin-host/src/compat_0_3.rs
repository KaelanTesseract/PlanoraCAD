//! Umwandlungen zwischen den Typen der Verträge 0.3 und 0.4.
//!
//! 0.4 fügt nur hinzu: Jeder 0.3-Wert hat ein 0.4-Gegenstück. Die Laufzeit arbeitet überall mit den
//! 0.4-Typen; ein 0.3-Plug-in (und über `compat` auch ein 0.2-Plug-in) wird über diese
//! Umwandlungen an denselben Code angeschlossen.
//!
//! Die gemeinsamen Typen wandeln sich in beide Richtungen. Bei den vier gewachsenen Typen fehlt in
//! Richtung 0.3 → 0.4 das Neue (`places: vec![]`, `settings: None`, `tooltip: None`, beim
//! `HostInfo` die Vorgaben des Programms), in Richtung 0.4 → 0.3 fällt es weg.

use crate::bindings::v0_3::planora::plugin::types as p3;
use crate::bindings::v0_4::planora::plugin::types as p4;
use crate::compat::liste;

/// Aufzählungen ohne Nutzlast: gleiche Fälle von `$a` nach `$b`.
macro_rules! gleiche_faelle {
    ($a:ident => $b:ident; $t:ident { $($v:ident),* $(,)? }) => {
        impl From<$a::$t> for $b::$t {
            fn from(x: $a::$t) -> Self {
                match x { $($a::$t::$v => $b::$t::$v),* }
            }
        }
    };
}

/// Records mit gleichen Feldern: `felder` wandeln sich mit `Into`, `listen` Stück für Stück.
macro_rules! gleiche_felder {
    ($a:ident => $b:ident; $t:ident { $($f:ident),* $(,)? } $(listen { $($l:ident),* $(,)? })?) => {
        impl From<$a::$t> for $b::$t {
            fn from(x: $a::$t) -> Self {
                $b::$t { $($f: x.$f.into(),)* $($($l: liste(x.$l),)*)? }
            }
        }
    };
}

/// Alle Typen, die in 0.3 und 0.4 gleich aussehen, in der Richtung `$a` → `$b`.
macro_rules! gemeinsame_typen {
    ($a:ident => $b:ident) => {
        gleiche_faelle!($a => $b; Level { Info, Warning, Error });
        gleiche_faelle!($a => $b; Right { Net, FsFolder, ModelRead, ModelWrite });
        gleiche_faelle!($a => $b; FileMode { Open, Save });
        gleiche_faelle!($a => $b; Unit { None, Length, Angle });
        gleiche_faelle!($a => $b; PickKind { Sketch, Profile });
        gleiche_faelle!($a => $b; DocumentEvent { Opened, Switched, ChangedByUndo, Closed });
        gleiche_faelle!($a => $b; ColorRole {
            Foreground, Muted, Selection, Highlight, Grid, Warning, Error
        });
        gleiche_faelle!($a => $b; MouseButton { None, Left, Middle, Right });
        gleiche_faelle!($a => $b; SnapKind { None, Grid, Point });
        gleiche_faelle!($a => $b; ToolEnd { Escape, Context, Switched, Cancelled });

        gleiche_felder!($a => $b; ToolbarGroup { id, label_key, buttons, more });
        gleiche_felder!($a => $b; Workspace { id, label_key, icon } listen { toolbar });
        gleiche_felder!($a => $b; NumberField { value, unit, formula });
        gleiche_felder!($a => $b; OptionItem { id, label_key });
        gleiche_felder!($a => $b; Column { id, label_key });
        gleiche_felder!($a => $b; Row { id, cells });
        gleiche_felder!($a => $b; Field { id, label_key, kind });
        gleiche_felder!($a => $b; Dialog { id, title_key } listen { fields });
        gleiche_felder!($a => $b; FileFilter { label_key, extensions });
        gleiche_felder!($a => $b; HttpResponse { status, body });
        gleiche_felder!($a => $b; Section { schema, bytes });
        gleiche_felder!($a => $b; Placement { origin, x_dir, normal });
        gleiche_felder!($a => $b; SketchInfo { id, name, plane });
        gleiche_felder!($a => $b; LayerInfo { id, label_key, order, visible, selectable, color });
        gleiche_felder!($a => $b; Pointer { pos, raw, snap, button, mods });
        gleiche_felder!($a => $b; KeyEvent { key, mods });
        gleiche_felder!($a => $b; ViewInfo { min, max, px_per_mm });

        impl From<$a::Modifiers> for $b::Modifiers {
            fn from(x: $a::Modifiers) -> Self {
                let mut m = $b::Modifiers::empty();
                for (alt, neu) in [
                    ($a::Modifiers::SHIFT, $b::Modifiers::SHIFT),
                    ($a::Modifiers::CTRL, $b::Modifiers::CTRL),
                    ($a::Modifiers::ALT, $b::Modifiers::ALT),
                ] {
                    if x.contains(alt) {
                        m |= neu;
                    }
                }
                m
            }
        }

        impl From<$a::FieldKind> for $b::FieldKind {
            fn from(x: $a::FieldKind) -> Self {
                use $a::FieldKind as A;
                use $b::FieldKind as B;
                match x {
                    A::Label => B::Label,
                    A::Text(t) => B::Text(t),
                    A::Number(n) => B::Number(n.into()),
                    A::Toggle(b) => B::Toggle(b),
                    A::Choice((o, s)) => B::Choice((liste(o), s)),
                    A::Buttons((o, s)) => B::Buttons((liste(o), s)),
                    A::Table((c, r, s)) => B::Table((liste(c), liste(r), s)),
                    A::Group(g) => B::Group(g),
                    A::Separator => B::Separator,
                    A::Pick(p) => B::Pick(p.into()),
                    A::Preview(p) => B::Preview(p),
                }
            }
        }

        impl From<$a::Picked> for $b::Picked {
            fn from(x: $a::Picked) -> Self {
                match x {
                    $a::Picked::None => $b::Picked::None,
                    $a::Picked::Sketch(s) => $b::Picked::Sketch(s),
                    $a::Picked::Profile(p) => $b::Picked::Profile(p),
                }
            }
        }

        impl From<$a::FieldValue> for $b::FieldValue {
            fn from(x: $a::FieldValue) -> Self {
                use $a::FieldValue as A;
                use $b::FieldValue as B;
                match x {
                    A::Text(t) => B::Text(t),
                    A::Number(n) => B::Number(n),
                    A::Toggle(b) => B::Toggle(b),
                    A::Choice(c) => B::Choice(c),
                    A::Table(t) => B::Table(t),
                    A::Picked(p) => B::Picked(p.into()),
                }
            }
        }

        impl From<$a::DialogEvent> for $b::DialogEvent {
            fn from(x: $a::DialogEvent) -> Self {
                use $a::DialogEvent as A;
                use $b::DialogEvent as B;
                match x {
                    A::Changed((id, v)) => B::Changed((id, v.into())),
                    A::Ok(werte) => B::Ok(werte.into_iter().map(|(id, v)| (id, v.into())).collect()),
                    A::Cancel => B::Cancel,
                }
            }
        }

        impl From<$a::TreeEvent> for $b::TreeEvent {
            fn from(x: $a::TreeEvent) -> Self {
                match x {
                    $a::TreeEvent::Select => $b::TreeEvent::Select,
                    $a::TreeEvent::SetVisible(v) => $b::TreeEvent::SetVisible(v),
                    $a::TreeEvent::Command(c) => $b::TreeEvent::Command(c),
                }
            }
        }

        impl From<$a::RequestResult> for $b::RequestResult {
            fn from(x: $a::RequestResult) -> Self {
                use $a::RequestResult as A;
                use $b::RequestResult as B;
                match x {
                    A::Granted => B::Granted,
                    A::Denied => B::Denied,
                    A::Http(h) => B::Http(h.into()),
                    A::Failed(t) => B::Failed(t),
                    A::File(h) => B::File(h),
                    A::Cancelled => B::Cancelled,
                }
            }
        }

        impl From<$a::Segment> for $b::Segment {
            fn from(x: $a::Segment) -> Self {
                match x {
                    $a::Segment::Line(l) => $b::Segment::Line(l),
                    $a::Segment::Arc(a) => $b::Segment::Arc(a),
                    $a::Segment::Polyline(p) => $b::Segment::Polyline(p),
                }
            }
        }

        impl From<$a::Profile> for $b::Profile {
            fn from(x: $a::Profile) -> Self {
                $b::Profile {
                    outer: liste(x.outer),
                    holes: x.holes.into_iter().map(liste).collect(),
                }
            }
        }

        impl From<$a::LayerColor> for $b::LayerColor {
            fn from(x: $a::LayerColor) -> Self {
                match x {
                    $a::LayerColor::Role(r) => $b::LayerColor::Role(r.into()),
                    $a::LayerColor::Rgba(c) => $b::LayerColor::Rgba(c),
                }
            }
        }

        impl From<$a::CanvasEvent> for $b::CanvasEvent {
            fn from(x: $a::CanvasEvent) -> Self {
                use $a::CanvasEvent as A;
                use $b::CanvasEvent as B;
                match x {
                    A::PointerMove(p) => B::PointerMove(p.into()),
                    A::PointerDown(p) => B::PointerDown(p.into()),
                    A::PointerUp(p) => B::PointerUp(p.into()),
                    A::Key(k) => B::Key(k.into()),
                    A::Escape => B::Escape,
                    A::Context(p) => B::Context(p.into()),
                    A::SelectionChanged(ids) => B::SelectionChanged(ids),
                    A::DragFinished(d) => B::DragFinished(d),
                    A::ToolEnded(t) => B::ToolEnded(t.into()),
                    A::WorkspaceActivated => B::WorkspaceActivated,
                    A::WorkspaceDeactivated => B::WorkspaceDeactivated,
                    A::ViewChanged(v) => B::ViewChanged(v.into()),
                }
            }
        }
    };
}

gemeinsame_typen!(p3 => p4);
gemeinsame_typen!(p4 => p3);

// --- die gewachsenen Typen ---

/// Ein 0.3-Befehl steht an keinem festen Platz (das Programm nimmt dann `menu.addins`).
impl From<p3::Command> for p4::Command {
    fn from(x: p3::Command) -> Self {
        p4::Command {
            id: x.id,
            label_key: x.label_key,
            icon: x.icon,
            shortcut: x.shortcut,
            workspace: x.workspace,
            places: Vec::new(),
        }
    }
}

impl From<p4::Command> for p3::Command {
    fn from(x: p4::Command) -> Self {
        p3::Command {
            id: x.id,
            label_key: x.label_key,
            icon: x.icon,
            shortcut: x.shortcut,
            workspace: x.workspace,
        }
    }
}

/// Ein 0.3-Plug-in hat keine Einstellungen.
impl From<p3::Registration> for p4::Registration {
    fn from(x: p3::Registration) -> Self {
        p4::Registration {
            commands: liste(x.commands),
            workspaces: liste(x.workspaces),
            settings: None,
        }
    }
}

impl From<p4::Registration> for p3::Registration {
    fn from(x: p4::Registration) -> Self {
        p3::Registration {
            commands: liste(x.commands),
            workspaces: liste(x.workspaces),
        }
    }
}

/// Ein 0.3-Baumknoten hat keinen Tooltip.
impl From<p3::TreeNode> for p4::TreeNode {
    fn from(x: p3::TreeNode) -> Self {
        p4::TreeNode {
            id: x.id,
            parent: x.parent,
            label: x.label,
            icon: x.icon,
            visible: x.visible,
            commands: x.commands,
            tooltip: None,
        }
    }
}

impl From<p4::TreeNode> for p3::TreeNode {
    fn from(x: p4::TreeNode) -> Self {
        p3::TreeNode {
            id: x.id,
            parent: x.parent,
            label: x.label,
            icon: x.icon,
            visible: x.visible,
            commands: x.commands,
        }
    }
}

/// Ohne Angabe des Programms: helles Design, Millimeter, Punkt, keine Einstellungen.
impl From<p3::HostInfo> for p4::HostInfo {
    fn from(x: p3::HostInfo) -> Self {
        p4::HostInfo {
            api_version: x.api_version,
            program_version: x.program_version,
            language: x.language,
            theme: p4::Theme::Light,
            unit: p4::LengthUnit::Mm,
            decimal: ".".to_string(),
            settings: Vec::new(),
        }
    }
}

/// Ein 0.3-Plug-in erfährt Design, Einheit, Dezimalzeichen und Einstellungen nicht.
impl From<p4::HostInfo> for p3::HostInfo {
    fn from(x: p4::HostInfo) -> Self {
        p3::HostInfo {
            api_version: x.api_version,
            program_version: x.program_version,
            language: x.language,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registration_0_3_has_no_places_and_no_settings() {
        let alt = p3::Registration {
            commands: vec![p3::Command {
                id: "a".into(),
                label_key: "k".into(),
                icon: Some("i".into()),
                shortcut: None,
                workspace: Some("w".into()),
            }],
            workspaces: Vec::new(),
        };
        let neu: p4::Registration = alt.clone().into();
        assert!(neu.settings.is_none());
        assert!(neu.commands[0].places.is_empty());
        assert_eq!(neu.commands[0].workspace.as_deref(), Some("w"));
        assert_eq!(p3::Registration::from(neu), alt);
    }

    #[test]
    fn host_info_drops_the_new_fields() {
        let neu = p4::HostInfo {
            api_version: "0.3".into(),
            program_version: "1".into(),
            language: "de".into(),
            theme: p4::Theme::Dark,
            unit: p4::LengthUnit::Inch,
            decimal: ",".into(),
            settings: vec![("a".into(), "b".into())],
        };
        let alt: p3::HostInfo = neu.into();
        assert_eq!(
            (alt.api_version.as_str(), alt.language.as_str()),
            ("0.3", "de")
        );
    }

    #[test]
    fn tree_node_0_3_has_no_tooltip() {
        let alt = p3::TreeNode {
            id: "n".into(),
            parent: None,
            label: "N".into(),
            icon: None,
            visible: Some(true),
            commands: vec!["c".into()],
        };
        let neu: p4::TreeNode = alt.clone().into();
        assert!(neu.tooltip.is_none());
        assert_eq!(p3::TreeNode::from(neu), alt);
    }

    #[test]
    fn canvas_event_roundtrip() {
        let e = p4::CanvasEvent::PointerDown(p4::Pointer {
            pos: (1.0, 2.0),
            raw: (1.5, 2.5),
            snap: p4::SnapKind::Grid,
            button: p4::MouseButton::Left,
            mods: p4::Modifiers::SHIFT | p4::Modifiers::ALT,
        });
        let alt: p3::CanvasEvent = e.clone().into();
        assert_eq!(p4::CanvasEvent::from(alt), e);
    }

    #[test]
    fn dialog_roundtrip() {
        let d = p4::Dialog {
            id: "d".into(),
            title_key: "t".into(),
            fields: vec![p4::Field {
                id: "f".into(),
                label_key: "l".into(),
                kind: p4::FieldKind::Table((
                    vec![p4::Column {
                        id: "c".into(),
                        label_key: "k".into(),
                    }],
                    vec![p4::Row {
                        id: "r".into(),
                        cells: vec!["x".into()],
                    }],
                    Some("r".into()),
                )),
            }],
        };
        let alt: p3::Dialog = d.clone().into();
        assert_eq!(p4::Dialog::from(alt), d);
    }
}
