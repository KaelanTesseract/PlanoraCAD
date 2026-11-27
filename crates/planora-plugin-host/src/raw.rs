//! Rohes Heben großer Werte aus dem Plug-in (Plug-ins Etappe 3, Task 3): Grenzen vor dem Kopieren.
//!
//! wasmtime hebt Argumente sonst vollständig in Programmwerte (`String`, `Vec<…>`), bevor der Host
//! Anzahl und Länge prüfen kann; viele Einträge auf denselben Text im Plug-in werden dabei jeder
//! für sich kopiert. Die Aufrufe mit Listen und Texten (`log.write`, `ui.*`, `document.set` und
//! `.begin`, `files.write`, `folder.*`, `net.get`, ab 0.3 `canvas.*`) nehmen deshalb die rohen
//! Gegenstücke ([`WasmStr`], [`WasmList`]): sie zeigen nur in den Speicher des Plug-ins. Gezählt
//! und gemessen wird vor dem Kopieren; kopiert wird nur, was in die Grenze passt.
//!
//! Die Typen passen auf alle Fassungen des Vertrags (wasmtime prüft nach Feldnamen und Form);
//! nur die Feldart unterscheidet sich (ab 0.3 mit `preview`).
//!
//! Ergebnisse der Exporte (`init`, `tree`, Fehlertexte) lassen sich so nicht heben: siehe
//! [`Begrenzt`].

use crate::canvas::MAX_LAYERS;
use crate::runtime::{
    Column, Dialog, Field, FieldKind, FileFilter, LayerColor, LayerInfo, NumberField, OptionItem,
    PickKind, Row, Section, Status, StatusButton, StatusLevel, Unit,
};
use crate::services::MAX_BYTES;
use crate::{
    MAX_COMMAND_STRING, MAX_DIALOG_STRING, MAX_FIELDS, MAX_FILE_FILTERS, MAX_OPTIONS,
    MAX_TABLE_COLUMNS, MAX_TABLE_ROWS,
};
use planora_i18n::tr;
use std::mem::size_of;
use wasmtime::AsContextMut;
use wasmtime::component::__internal::{CanonicalAbiInfo, InstanceType, InterfaceType, LiftContext};
use wasmtime::component::{ComponentType, Lift, WasmList, WasmStr};

/// Größte Datenmenge eines Dialogs samt Verwaltung der Listen (16 MiB).
pub const MAX_DIALOG_BYTES: usize = 16 << 20;

/// So viele Bytes darf das Programm je Hebevorgang aus dem Plug-in kopieren
/// (`Store::set_hostcall_fuel`, 128 MiB: die größte Datenmenge eines Aufrufs von `files`/`folder`
/// zweimal). wasmtime zieht vor jeder Kopie ab (Textlänge bzw. Listenlänge × Größe des
/// Programmtyps) und bricht beim Überschreiten ab. Für die rohen Aufrufe ist es nur die äußerste
/// Schranke (bis dahin lehnen sie mit einer Meldung ab), für die Ergebnisse der Exporte setzt
/// [`Begrenzt`] eine engere.
pub const HOSTCALL_BYTES: usize = 2 * MAX_BYTES;

/// Text eines Fehlers, wenn das Plug-in ungültige Daten übergibt (kein UTF-8, Zeiger außerhalb).
fn bad_data() -> String {
    tr!("plugin-bad-data")
}

// ---------------------------------------------------------------------------------------------
// Rohe Gegenstücke der Vertragstypen.

/// `option-item` roh.
#[derive(ComponentType, Lift)]
#[component(record)]
pub struct RawOption {
    pub id: WasmStr,
    #[component(name = "label-key")]
    pub label_key: WasmStr,
}

/// `column` roh.
#[derive(ComponentType, Lift)]
#[component(record)]
pub struct RawColumn {
    pub id: WasmStr,
    #[component(name = "label-key")]
    pub label_key: WasmStr,
}

/// `row` roh.
#[derive(ComponentType, Lift)]
#[component(record)]
pub struct RawRow {
    pub id: WasmStr,
    pub cells: WasmList<WasmStr>,
}

/// `number-field` roh.
#[derive(ComponentType, Lift)]
#[component(record)]
pub struct RawNumber {
    pub value: f64,
    pub unit: Unit,
    pub formula: WasmStr,
}

/// `field-kind` roh (Vertrag 0.3, mit `preview`).
#[derive(ComponentType, Lift)]
#[component(variant)]
pub enum RawFieldKind {
    #[component(name = "label")]
    Label,
    #[component(name = "text")]
    Text(WasmStr),
    #[component(name = "number")]
    Number(RawNumber),
    #[component(name = "toggle")]
    Toggle(bool),
    #[component(name = "choice")]
    Choice((WasmList<RawOption>, WasmStr)),
    #[component(name = "buttons")]
    Buttons((WasmList<RawOption>, WasmStr)),
    #[component(name = "table")]
    Table((WasmList<RawColumn>, WasmList<RawRow>, Option<WasmStr>)),
    #[component(name = "group")]
    Group((WasmStr, bool, WasmList<WasmStr>)),
    #[component(name = "separator")]
    Separator,
    #[component(name = "pick")]
    Pick(PickKind),
    #[component(name = "preview")]
    Preview((u32, WasmList<u8>)),
}

/// `field-kind` roh (Vertrag 0.2, ohne `preview`).
#[derive(ComponentType, Lift)]
#[component(variant)]
pub enum RawFieldKind02 {
    #[component(name = "label")]
    Label,
    #[component(name = "text")]
    Text(WasmStr),
    #[component(name = "number")]
    Number(RawNumber),
    #[component(name = "toggle")]
    Toggle(bool),
    #[component(name = "choice")]
    Choice((WasmList<RawOption>, WasmStr)),
    #[component(name = "buttons")]
    Buttons((WasmList<RawOption>, WasmStr)),
    #[component(name = "table")]
    Table((WasmList<RawColumn>, WasmList<RawRow>, Option<WasmStr>)),
    #[component(name = "group")]
    Group((WasmStr, bool, WasmList<WasmStr>)),
    #[component(name = "separator")]
    Separator,
    #[component(name = "pick")]
    Pick(PickKind),
}

/// Die Feldart einer Fassung, als 0.3-Feldart.
pub trait RawKind: ComponentType + Lift + 'static {
    fn into_kind(self) -> RawFieldKind;
}

impl RawKind for RawFieldKind {
    fn into_kind(self) -> RawFieldKind {
        self
    }
}

impl RawKind for RawFieldKind02 {
    fn into_kind(self) -> RawFieldKind {
        match self {
            Self::Label => RawFieldKind::Label,
            Self::Text(t) => RawFieldKind::Text(t),
            Self::Number(n) => RawFieldKind::Number(n),
            Self::Toggle(b) => RawFieldKind::Toggle(b),
            Self::Choice(c) => RawFieldKind::Choice(c),
            Self::Buttons(c) => RawFieldKind::Buttons(c),
            Self::Table(t) => RawFieldKind::Table(t),
            Self::Group(g) => RawFieldKind::Group(g),
            Self::Separator => RawFieldKind::Separator,
            Self::Pick(p) => RawFieldKind::Pick(p),
        }
    }
}

/// `field` roh.
#[derive(ComponentType, Lift)]
#[component(record)]
pub struct RawField<K> {
    pub id: WasmStr,
    #[component(name = "label-key")]
    pub label_key: WasmStr,
    pub kind: K,
}

/// `dialog` roh.
#[derive(ComponentType, Lift)]
#[component(record)]
pub struct RawDialog<K> {
    pub id: WasmStr,
    #[component(name = "title-key")]
    pub title_key: WasmStr,
    pub fields: WasmList<RawField<K>>,
}

/// `file-filter` roh.
#[derive(ComponentType, Lift)]
#[component(record)]
pub struct RawFilter {
    #[component(name = "label-key")]
    pub label_key: WasmStr,
    pub extensions: WasmList<WasmStr>,
}

/// `layer-info` roh (Vertrag 0.3).
#[derive(ComponentType, Lift)]
#[component(record)]
pub struct RawLayer {
    pub id: WasmStr,
    #[component(name = "label-key")]
    pub label_key: WasmStr,
    pub order: i32,
    pub visible: bool,
    pub selectable: bool,
    pub color: LayerColor,
}

/// `section` roh.
#[derive(ComponentType, Lift)]
#[component(record)]
pub struct RawSection {
    pub schema: u32,
    pub bytes: WasmList<u8>,
}

/// `status-button` roh (Vertrag 0.4).
#[derive(ComponentType, Lift)]
#[component(record)]
pub struct RawStatusButton {
    #[component(name = "label-key")]
    pub label_key: WasmStr,
    pub command: WasmStr,
}

/// `status` roh (Vertrag 0.4).
#[derive(ComponentType, Lift)]
#[component(record)]
pub struct RawStatus {
    pub level: StatusLevel,
    #[component(name = "text-key")]
    pub text_key: WasmStr,
    pub args: WasmList<(WasmStr, WasmStr)>,
    pub expires: u32,
    pub button: Option<RawStatusButton>,
}

// ---------------------------------------------------------------------------------------------
// Zählen und Kopieren.

/// Wie viele Bytes ein Wert noch kopieren darf. Abgezogen wird **vor** jeder Kopie (Text) bzw.
/// vor dem Anlegen einer Liste (Anzahl × Größe des Programmtyps).
pub struct Budget {
    pub left: usize,
    max: usize,
}

impl Budget {
    pub fn new(max: usize) -> Budget {
        Budget { left: max, max }
    }

    /// Zieht `n` Bytes ab; `Err`, wenn sie nicht mehr passen (dann bleibt das Budget gleich).
    pub fn take(&mut self, n: usize) -> Result<(), String> {
        match self.left.checked_sub(n) {
            Some(left) => {
                self.left = left;
                Ok(())
            }
            None => Err(tr!(
                "plugin-data-too-large",
                max = (self.max >> 20).max(1).to_string()
            )),
        }
    }
}

/// Zieht `n` Bytes ab und kopiert erst danach (`copy`).
fn counted<T>(budget: &mut Budget, n: usize, copy: impl FnOnce() -> T) -> Result<T, String> {
    budget.take(n)?;
    Ok(copy())
}

/// Eine leere Liste mit Platz für `n` Einträge, der Platz vorher vom Budget abgezogen.
fn reserve<T>(budget: &mut Budget, n: usize) -> Result<Vec<T>, String> {
    counted(budget, n.saturating_mul(size_of::<T>()), || {
        Vec::with_capacity(n)
    })
}

/// Eintrag `i` einer rohen Liste (gehoben, aber nicht kopiert).
fn element<S: AsContextMut, T: Lift>(
    store: &mut S,
    list: &WasmList<T>,
    i: usize,
) -> Result<T, String> {
    match list.get(store.as_context_mut(), i) {
        Some(Ok(v)) => Ok(v),
        _ => Err(bad_data()),
    }
}

/// Kopiert einen Text von höchstens `max` Bytes (sonst `too_long()`), vorher vom Budget
/// abgezogen. Bei UTF-8 (wit-bindgen) prüft `to_str` nur und kopiert nicht.
fn text_in<S: AsContextMut>(
    store: &mut S,
    s: &WasmStr,
    max: usize,
    too_long: &dyn Fn() -> String,
    budget: &mut Budget,
) -> Result<String, String> {
    let t = s.to_str(store.as_context()).map_err(|_| bad_data())?;
    if t.len() > max {
        return Err(too_long());
    }
    counted(budget, t.len(), || t.into_owned())
}

/// Kopiert einen Text von höchstens `max` Bytes; ein längerer ergibt `too_long()` ohne Kopie.
pub fn text<S: AsContextMut>(
    store: &mut S,
    s: &WasmStr,
    max: usize,
    too_long: &dyn Fn() -> String,
) -> Result<String, String> {
    text_in(store, s, max, too_long, &mut Budget::new(max))
}

/// Kürzt `text` auf höchstens `max` Bytes (an einer Zeichengrenze, mit „…“ am Ende).
pub fn clip_to(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let ellipsis = '\u{2026}';
    let mut end = max.saturating_sub(ellipsis.len_utf8());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = text[..end].to_string();
    out.push(ellipsis);
    out
}

/// Ein Text, vor dem Kopieren auf höchstens `max` Bytes gekürzt (wie `clip`). Ungültige Daten
/// ergeben die Meldung darüber.
pub fn text_clipped<S: AsContextMut>(store: &mut S, s: &WasmStr, max: usize) -> String {
    match s.to_str(store.as_context()) {
        Ok(t) => clip_to(&t, max),
        Err(_) => bad_data(),
    }
}

/// Kopiert Bytes, höchstens `max` (sonst ein Fehler, ohne zu kopieren).
pub fn bytes<S: AsContextMut>(
    store: &mut S,
    list: &WasmList<u8>,
    max: usize,
) -> Result<Vec<u8>, String> {
    if list.len() > max {
        return Err(tr!(
            "plugin-data-too-large",
            max = (max >> 20).max(1).to_string()
        ));
    }
    Ok(list.as_le_slice(store.as_context()).to_vec())
}

/// Ein Abschnitt (`document.set`), höchstens [`MAX_BYTES`].
pub fn section<S: AsContextMut>(store: &mut S, s: &RawSection) -> Result<Section, String> {
    Ok(Section {
        schema: s.schema,
        bytes: bytes(store, &s.bytes, MAX_BYTES)?,
    })
}

/// Hebt die Ebenen aus `canvas.set-layers`: höchstens [`MAX_LAYERS`], Kennung und Schlüssel je
/// höchstens [`MAX_COMMAND_STRING`] Bytes – geprüft vor dem Kopieren.
pub fn lift_layers<S: AsContextMut>(
    store: &mut S,
    layers: &WasmList<RawLayer>,
) -> Result<Vec<LayerInfo>, String> {
    if layers.len() > MAX_LAYERS {
        return Err(tr!(
            "plugin-canvas-too-many-layers",
            max = MAX_LAYERS.to_string()
        ));
    }
    let too_long = || {
        tr!(
            "plugin-command-string-too-long",
            max = MAX_COMMAND_STRING.to_string()
        )
    };
    let mut out = Vec::with_capacity(layers.len());
    for i in 0..layers.len() {
        let l = element(store, layers, i)?;
        out.push(LayerInfo {
            id: text(store, &l.id, MAX_COMMAND_STRING, &too_long)?,
            label_key: text(store, &l.label_key, MAX_COMMAND_STRING, &too_long)?,
            order: l.order,
            visible: l.visible,
            selectable: l.selectable,
            color: l.color,
        });
    }
    Ok(out)
}

/// Hebt einen Dialog: höchstens [`MAX_FIELDS`] Felder, [`MAX_OPTIONS`] Einträge,
/// [`MAX_TABLE_ROWS`] Zeilen und [`MAX_TABLE_COLUMNS`] Spalten (keine Zeile mit mehr Zellen), jeder
/// Text höchstens [`MAX_DIALOG_STRING`] Bytes und alles zusammen höchstens das Budget – alles
/// geprüft, bevor kopiert wird. Die übrigen Regeln (Kennungen, Gruppen) prüft danach
/// `check_dialog` auf dem fertigen Dialog.
pub fn lift_dialog<S: AsContextMut, K: RawKind>(
    store: &mut S,
    d: &RawDialog<K>,
    budget: &mut Budget,
) -> Result<Dialog, String> {
    let too_long = || {
        tr!(
            "plugin-dialog-string-too-long",
            max = MAX_DIALOG_STRING.to_string()
        )
    };
    let too_many_fields = || {
        tr!(
            "plugin-dialog-too-many-fields",
            max = MAX_FIELDS.to_string()
        )
    };
    if d.fields.len() > MAX_FIELDS {
        return Err(too_many_fields());
    }
    let id = text_in(store, &d.id, MAX_DIALOG_STRING, &too_long, budget)?;
    let title_key = text_in(store, &d.title_key, MAX_DIALOG_STRING, &too_long, budget)?;
    let mut fields = reserve::<Field>(budget, d.fields.len())?;
    for i in 0..d.fields.len() {
        let f = element(store, &d.fields, i)?;
        fields.push(Field {
            id: text_in(store, &f.id, MAX_DIALOG_STRING, &too_long, budget)?,
            label_key: text_in(store, &f.label_key, MAX_DIALOG_STRING, &too_long, budget)?,
            kind: lift_kind(store, f.kind.into_kind(), budget)?,
        });
    }
    Ok(Dialog {
        id,
        title_key,
        fields,
    })
}

/// Hebt eine Feldart (Grenzen wie [`lift_dialog`]).
fn lift_kind<S: AsContextMut>(
    store: &mut S,
    kind: RawFieldKind,
    budget: &mut Budget,
) -> Result<FieldKind, String> {
    let too_long = || {
        tr!(
            "plugin-dialog-string-too-long",
            max = MAX_DIALOG_STRING.to_string()
        )
    };
    let table_too_large = || {
        tr!(
            "plugin-dialog-table-too-large",
            rows = MAX_TABLE_ROWS.to_string(),
            columns = MAX_TABLE_COLUMNS.to_string()
        )
    };
    let t = |store: &mut S, s: &WasmStr, budget: &mut Budget| {
        text_in(store, s, MAX_DIALOG_STRING, &too_long, budget)
    };
    Ok(match kind {
        RawFieldKind::Label => FieldKind::Label,
        RawFieldKind::Separator => FieldKind::Separator,
        RawFieldKind::Toggle(b) => FieldKind::Toggle(b),
        RawFieldKind::Pick(p) => FieldKind::Pick(p),
        RawFieldKind::Text(s) => FieldKind::Text(t(store, &s, budget)?),
        RawFieldKind::Number(n) => FieldKind::Number(NumberField {
            value: n.value,
            unit: n.unit,
            formula: t(store, &n.formula, budget)?,
        }),
        RawFieldKind::Choice((options, selected)) => FieldKind::Choice((
            lift_options(store, &options, budget)?,
            t(store, &selected, budget)?,
        )),
        RawFieldKind::Buttons((options, selected)) => FieldKind::Buttons((
            lift_options(store, &options, budget)?,
            t(store, &selected, budget)?,
        )),
        RawFieldKind::Table((columns, rows, selected)) => {
            if columns.len() > MAX_TABLE_COLUMNS || rows.len() > MAX_TABLE_ROWS {
                return Err(table_too_large());
            }
            let mut cols = reserve::<Column>(budget, columns.len())?;
            for i in 0..columns.len() {
                let c = element(store, &columns, i)?;
                cols.push(Column {
                    id: t(store, &c.id, budget)?,
                    label_key: t(store, &c.label_key, budget)?,
                });
            }
            let mut out = reserve::<Row>(budget, rows.len())?;
            for i in 0..rows.len() {
                let r = element(store, &rows, i)?;
                if r.cells.len() > columns.len() {
                    return Err(table_too_large());
                }
                let id = t(store, &r.id, budget)?;
                let mut cells = reserve::<String>(budget, r.cells.len())?;
                for j in 0..r.cells.len() {
                    let c = element(store, &r.cells, j)?;
                    cells.push(t(store, &c, budget)?);
                }
                out.push(Row { id, cells });
            }
            let selected = match selected {
                Some(s) => Some(t(store, &s, budget)?),
                None => None,
            };
            FieldKind::Table((cols, out, selected))
        }
        RawFieldKind::Group((title_key, collapsed, members)) => {
            // Eine Gruppe nennt verschiedene Felder des Dialogs: mehr als `MAX_FIELDS` geht nie.
            if members.len() > MAX_FIELDS {
                return Err(tr!(
                    "plugin-dialog-too-many-fields",
                    max = MAX_FIELDS.to_string()
                ));
            }
            let title_key = t(store, &title_key, budget)?;
            let mut out = reserve::<String>(budget, members.len())?;
            for i in 0..members.len() {
                let m = element(store, &members, i)?;
                out.push(t(store, &m, budget)?);
            }
            FieldKind::Group((title_key, collapsed, out))
        }
        RawFieldKind::Preview((height, data)) => {
            let n = data.len();
            budget.take(n)?;
            FieldKind::Preview((height, data.as_le_slice(store.as_context()).to_vec()))
        }
    })
}

/// Die Einträge einer Auswahl, höchstens [`MAX_OPTIONS`].
fn lift_options<S: AsContextMut>(
    store: &mut S,
    options: &WasmList<RawOption>,
    budget: &mut Budget,
) -> Result<Vec<OptionItem>, String> {
    if options.len() > MAX_OPTIONS {
        return Err(tr!(
            "plugin-dialog-too-many-options",
            max = MAX_OPTIONS.to_string()
        ));
    }
    let too_long = || {
        tr!(
            "plugin-dialog-string-too-long",
            max = MAX_DIALOG_STRING.to_string()
        )
    };
    let mut out = reserve::<OptionItem>(budget, options.len())?;
    for i in 0..options.len() {
        let o = element(store, options, i)?;
        out.push(OptionItem {
            id: text_in(store, &o.id, MAX_DIALOG_STRING, &too_long, budget)?,
            label_key: text_in(store, &o.label_key, MAX_DIALOG_STRING, &too_long, budget)?,
        });
    }
    Ok(out)
}

/// Hebt die Filter und den Vorschlag des Datei-Dialogs: höchstens [`MAX_FILE_FILTERS`] Filter
/// und Endungen je Filter, Texte höchstens [`MAX_COMMAND_STRING`] Bytes, der Vorschlag höchstens
/// [`MAX_DIALOG_STRING`] – geprüft vor dem Kopieren (wie `check_file_dialog`).
pub fn lift_filters<S: AsContextMut>(
    store: &mut S,
    filters: &WasmList<RawFilter>,
    suggested: &WasmStr,
) -> Result<(Vec<FileFilter>, String), String> {
    let bad = || tr!("plugin-file-dialog-bad", max = MAX_FILE_FILTERS.to_string());
    if filters.len() > MAX_FILE_FILTERS {
        return Err(bad());
    }
    let suggested = text(store, suggested, MAX_DIALOG_STRING, &bad)?;
    let mut out = Vec::with_capacity(filters.len());
    for i in 0..filters.len() {
        let f = element(store, filters, i)?;
        if f.extensions.len() > MAX_FILE_FILTERS {
            return Err(bad());
        }
        let label_key = text(store, &f.label_key, MAX_COMMAND_STRING, &bad)?;
        let mut extensions = Vec::with_capacity(f.extensions.len());
        for j in 0..f.extensions.len() {
            let e = element(store, &f.extensions, j)?;
            extensions.push(text(store, &e, MAX_COMMAND_STRING, &bad)?);
        }
        out.push(FileFilter {
            label_key,
            extensions,
        });
    }
    Ok((out, suggested))
}

/// Hebt eine Meldung aus `ui.status`: Schlüssel und Befehl je höchstens [`MAX_COMMAND_STRING`]
/// Bytes, die Argumente (Namen und Werte) zusammen mit allen Texten höchstens `max` Bytes (wie
/// `i18n.text`) – gezählt vor dem Kopieren.
pub fn lift_status<S: AsContextMut>(
    store: &mut S,
    s: &RawStatus,
    max: usize,
) -> Result<Status, String> {
    let too_long = || {
        tr!(
            "plugin-command-string-too-long",
            max = MAX_COMMAND_STRING.to_string()
        )
    };
    // Ein Argument über der ganzen Grenze: dieselbe Meldung wie ein volles Budget.
    let too_large = || {
        tr!(
            "plugin-data-too-large",
            max = (max >> 20).max(1).to_string()
        )
    };
    let mut budget = Budget::new(max);
    let text_key = text_in(
        store,
        &s.text_key,
        MAX_COMMAND_STRING,
        &too_long,
        &mut budget,
    )?;
    let mut args = reserve::<(String, String)>(&mut budget, s.args.len())?;
    for i in 0..s.args.len() {
        let (name, value) = element(store, &s.args, i)?;
        let name = text_in(store, &name, max, &too_large, &mut budget)?;
        let value = text_in(store, &value, max, &too_large, &mut budget)?;
        args.push((name, value));
    }
    let button = match &s.button {
        None => None,
        Some(b) => Some(StatusButton {
            label_key: text_in(
                store,
                &b.label_key,
                MAX_COMMAND_STRING,
                &too_long,
                &mut budget,
            )?,
            command: text_in(
                store,
                &b.command,
                MAX_COMMAND_STRING,
                &too_long,
                &mut budget,
            )?,
        }),
    };
    Ok(Status {
        level: s.level,
        text_key,
        args,
        expires: s.expires,
        button,
    })
}

// ---------------------------------------------------------------------------------------------
// Ergebnisse der Exporte.

/// Ein Ergebnis eines Exports (oder ein Argument), das höchstens `B` Bytes ins Programm kopiert.
///
/// Roh lassen sich Ergebnisse nicht lesen: wasmtime 50 ruft `post-return` des Plug-ins schon in
/// `TypedFunc::call` auf, direkt nach dem Heben (`TypedFunc::post_return` ist veraltet und tut
/// nichts). wit-bindgen gibt dort die Listen und Texte des Ergebnisses frei; ein danach gelesener
/// `WasmStr`/`WasmList` zeigte auf freigegebenen Speicher, den der Allokator des Plug-ins schon
/// überschrieben hat. Stattdessen begrenzt `Begrenzt` das gewöhnliche Heben: jedes Heben beginnt
/// mit [`HOSTCALL_BYTES`] (`set_hostcall_fuel`), `Begrenzt` verbraucht davon vorab alles bis auf
/// `B`. wasmtime zieht vor jeder Kopie ab (Text: Länge, Liste: Anzahl × Größe des Programmtyps);
/// reicht der Rest nicht, bricht das Heben ab, bevor kopiert wird (ein Ausfall des Plug-ins).
/// Anzahl und Längen im Einzelnen prüft der Host danach auf dem fertigen Wert.
pub struct Begrenzt<T, const B: usize>(pub T);

/// Das Heben eines [`Begrenzt`] hat seine Grenze (Bytes) überschritten. Der Aufrufer macht daraus
/// den Grund des Ausfalls, der die Grenze nennt.
#[derive(Debug)]
pub struct Zuviel(pub usize);

impl std::fmt::Display for Zuviel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "more than {} bytes from the plug-in", self.0)
    }
}

impl std::error::Error for Zuviel {}

/// Macht aus dem erschöpften Brennstoff [`Zuviel`]; andere Fehler (ungültige Daten) bleiben.
/// wasmtime gibt den Fehler nur als privaten Typ heraus, erkannt wird er an seinem Text (der Test
/// `huge_tree_is_refused_before_copy` merkt, wenn er sich ändert).
fn zuviel<const B: usize>(e: wasmtime::Error) -> wasmtime::Error {
    if format!("{e:#}").contains("fuel allocated for hostcalls has been exhausted") {
        wasmtime::Error::new(Zuviel(B))
    } else {
        e
    }
}

impl<T, const B: usize> Begrenzt<T, B> {
    /// Verbraucht alles bis auf `B` (der Hebevorgang hat gerade erst begonnen).
    fn vorab(cx: &mut LiftContext<'_>) -> wasmtime::Result<()> {
        const { assert!(B <= HOSTCALL_BYTES) };
        cx.consume_fuel(HOSTCALL_BYTES - B)
    }
}

// SAFETY: Darstellung und Typprüfung sind die von `T`.
unsafe impl<T: ComponentType, const B: usize> ComponentType for Begrenzt<T, B> {
    type Lower = T::Lower;
    const ABI: CanonicalAbiInfo = T::ABI;

    fn typecheck(ty: &InterfaceType, types: &InstanceType<'_>) -> wasmtime::Result<()> {
        T::typecheck(ty, types)
    }
}

// SAFETY: hebt genau wie `T`, nur mit weniger Brennstoff.
unsafe impl<T: Lift, const B: usize> Lift for Begrenzt<T, B> {
    fn linear_lift_from_flat(
        cx: &mut LiftContext<'_>,
        ty: InterfaceType,
        src: &Self::Lower,
    ) -> wasmtime::Result<Self> {
        Self::vorab(cx)?;
        T::linear_lift_from_flat(cx, ty, src)
            .map(Begrenzt)
            .map_err(zuviel::<B>)
    }

    fn linear_lift_from_memory(
        cx: &mut LiftContext<'_>,
        ty: InterfaceType,
        bytes: &[u8],
    ) -> wasmtime::Result<Self> {
        Self::vorab(cx)?;
        T::linear_lift_from_memory(cx, ty, bytes)
            .map(Begrenzt)
            .map_err(zuviel::<B>)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn budget_counts_before_copy() {
        let mut b = Budget::new(10);
        let kopiert = Cell::new(0);
        let kopie = || {
            kopiert.set(kopiert.get() + 1);
            "x".repeat(6)
        };
        assert!(counted(&mut b, 6, kopie).is_ok());
        assert_eq!(b.left, 4);
        let zweiter = counted(&mut b, 6, kopie);
        assert!(zweiter.is_err());
        // Der zweite Text wurde nicht kopiert, das Budget blieb.
        assert_eq!(kopiert.get(), 1);
        assert_eq!(b.left, 4);
        assert!(reserve::<String>(&mut b, 1).is_err());
        assert_eq!(b.left, 4);
    }

    #[test]
    fn clip_keeps_char_boundaries() {
        let lang = "ä".repeat(100);
        let c = clip_to(&lang, 11);
        assert!(c.len() <= 11, "{}", c.len());
        assert!(c.ends_with('\u{2026}'));
        assert_eq!(clip_to("kurz", 11), "kurz");
    }
}
