//! Fenster „Eigenschaften“ (Rechtsklick auf Körper → Eigenschaften, Material 10b, Task 5, Spec
//! §8), wie Fusions „Properties“: Name und Material, Masse, Volumen, Dichte, Fläche, Ausdehnung
//! (Welt X / Y / Z), Schwerpunkt, Trägheitstensoren am Schwerpunkt und am Ursprung sowie die
//! Hauptachsen, für einen oder mehrere Körper. Die Werte rechnet der [`MassCache`] genau im
//! Hintergrund; bis dahin steht „rechnet …“ da.
//!
//! Das Fenster gilt für die Körper, auf die geklickt wurde (es folgt der Auswahl nicht, wie
//! Fusion); Änderungen an Modell oder Material zeigt es sofort. Die Genauigkeit wird in
//! `config.json` gemerkt. Es ist kein Befehl: Es sperrt Rückgängig nicht und schließt nichts.
//!
//! Einheiten nach der Längeneinheit des Dokuments (mm → g, mm³, g/mm³ …; Zoll → lb, in³ …),
//! drei Nachkommastellen, Dezimaltrenner der Sprache, Tausender mit Leerzeichen getrennt.
//! Trägheit mit Vorzeichen `Ixy = −∫xy dm`.

use crate::dialog::{Dialog, DialogSize};
use crate::mass_cache::{MassCache, MassState, body_index};
use crate::state::AppState;
use crate::theme;
use crate::workspace::{DocTab, Workspace};
use planora_drawing::BodyKey;
use planora_i18n::{DisplayUnit, tr};
use planora_material::{Accuracy, LengthUnit, MassUnits, mass_units};
use planora_math::{DMat3, DVec3};
use planora_measure::BodyMass;
use planora_project::config::Config;

/// Wählbare Genauigkeiten in der Reihenfolge der Liste.
pub const ACCURACIES: [Accuracy; 4] = [
    Accuracy::Low,
    Accuracy::Medium,
    Accuracy::High,
    Accuracy::VeryHigh,
];

/// Name einer Genauigkeit in der Oberfläche.
pub fn accuracy_label(a: Accuracy) -> String {
    match a {
        Accuracy::Low => tr!("properties-accuracy-low"),
        Accuracy::Medium => tr!("properties-accuracy-medium"),
        Accuracy::High => tr!("properties-accuracy-high"),
        Accuracy::VeryHigh => tr!("properties-accuracy-very-high"),
    }
}

/// Längeneinheit der Masseangaben zur Anzeigeeinheit des Dokuments (R1: eigene Aufzählung in
/// `planora-material`). Zentimeter und Meter zeigen g bzw. kg.
pub fn length_unit(u: DisplayUnit) -> LengthUnit {
    match u {
        DisplayUnit::Millimeter => LengthUnit::Mm,
        DisplayUnit::Zentimeter => LengthUnit::Cm,
        DisplayUnit::Meter => LengthUnit::M,
        DisplayUnit::Zoll => LengthUnit::In,
    }
}

/// Masseeinheiten der aktuellen Anzeigeeinheit.
pub fn current_mass_units() -> MassUnits {
    mass_units(length_unit(planora_i18n::current_unit()))
}

/// Zahl mit drei Nachkommastellen, Dezimaltrenner der Sprache und Leerzeichen zwischen
/// den Tausendern („6 000,000“). Nicht endliche Werte ergeben „–“ (nie NaN in der Anzeige).
pub fn fmt3(v: f64) -> String {
    group_digits(v, |v| planora_i18n::fmt_num(v, 3))
}

/// Wie [`fmt3`], bei kleinen Werten mit mehr Nachkommastellen (bis drei gültige Ziffern, höchstens
/// neun): für Flächen, Volumen und Trägheit, damit sie in Meter nicht als „0,000“ verschwinden.
pub fn fmt3_sig(v: f64) -> String {
    group_digits(v, |v| planora_i18n::fmt_num_min_sig(v, 3))
}

/// Wie [`fmt3_sig`] für zusammengehörige Werte (Trägheitsmatrix, Hauptmomente): gleiche
/// Nachkommastellen nach dem größten Betrag, Rundungsreste ≤ 1e-9 · Maximum zeigen „0“.
pub fn fmt3_sig_group(values: &[f64]) -> Vec<String> {
    let texts = planora_i18n::fmt_num_group_sig(values, 3);
    values
        .iter()
        .zip(texts)
        .map(|(&v, t)| group_digits(v, |_| t.clone()))
        .collect()
}

fn group_digits(v: f64, format: impl Fn(f64) -> String) -> String {
    if !v.is_finite() {
        return dash();
    }
    let s = format(v);
    let sep = planora_i18n::current().decimal();
    let (sign, rest) = match s.strip_prefix('-') {
        Some(r) => ("-", r),
        None => ("", s.as_str()),
    };
    let (int, frac) = match rest.find(sep) {
        Some(k) => rest.split_at(k),
        None => (rest, ""),
    };
    let mut grouped = String::new();
    for (k, c) in int.chars().enumerate() {
        if k > 0 && (int.len() - k).is_multiple_of(3) {
            grouped.push(' ');
        }
        grouped.push(c);
    }
    format!("{sign}{grouped}{frac}")
}

/// „–“ für fehlende Werte.
pub fn dash() -> String {
    "\u{2013}".to_string()
}

/// „rechnet …“, solange die Rechnung läuft.
pub fn computing() -> String {
    tr!("properties-computing")
}

/// Drei Zahlen „a / b / c“.
fn fmt3_triple(v: DVec3) -> String {
    format!("{} / {} / {}", fmt3(v.x), fmt3(v.y), fmt3(v.z))
}

/// Eine Zeile: Bezeichnung, Wert (mit „≈ “, „–“ oder „rechnet …“) und Einheit.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub label: String,
    pub value: String,
    pub unit: String,
}

impl Row {
    fn new(label: String, value: String, unit: &str) -> Row {
        Row {
            label,
            value,
            unit: unit.to_string(),
        }
    }

    /// Wert mit Einheit, wie das Fenster ihn zeigt (ohne Einheit bei „–“ und „rechnet …“).
    pub fn shown(&self) -> String {
        if self.unit.is_empty() || self.value == dash() || self.value == computing() {
            self.value.clone()
        } else {
            format!("{} {}", self.value, self.unit)
        }
    }
}

/// Alles, was das Fenster zeigt (auch für die Zwischenablage).
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    /// Name, Material.
    pub general: Vec<Row>,
    /// Masse, Volumen, Dichte, Fläche, Welt X / Y / Z, Schwerpunkt.
    pub physical: Vec<Row>,
    /// Ixx … Izz am Schwerpunkt.
    pub inertia_cm: Vec<Row>,
    /// Ixx … Izz am Ursprung.
    pub inertia_origin: Vec<Row>,
    /// Hauptmomente und Hauptachsen.
    pub principal: Vec<Row>,
    /// Hinweise unter den Werten („aus dem Netz gerechnet“, „Netz ist nicht geschlossen“, …).
    pub hints: Vec<String>,
    /// Mindestens ein Körper rechnet noch.
    pub pending: bool,
    pub units: MassUnits,
}

/// Was sich aus den Ergebnissen der Körper zusammen sagen lässt.
enum Total {
    Pending,
    Failed,
    /// Offenes Netz dabei: nur Fläche und Rahmen (mm², mm).
    Open {
        area: f64,
        bbox: (DVec3, DVec3),
    },
    /// Alles bekannt; `approx`: ein Netz-Körper ist dabei.
    Known {
        /// Bei Körpern ohne Material mit Dichte 1 gerechnet (geometrisch).
        mass: BodyMass,
        /// Gesamtmasse in kg.
        mass_kg: f64,
        /// Dichte in kg/m³ (bei gleichem Material dessen Dichte, sonst Masse / Volumen).
        density: f64,
        approx: bool,
        /// Welche Körper ein Material haben (Spec §6).
        cover: Cover,
    },
}

/// Material der gewählten Körper (Spec §6): alle mit, alle ohne, gemischt.
#[derive(Clone, Copy, PartialEq)]
enum Cover {
    /// Alle mit Material: Masse, Dichte, Trägheit und Schwerpunkt massengewichtet.
    All,
    /// Keiner: geometrischer Mittelpunkt, Masse, Dichte und Trägheit „–“.
    None,
    /// Gemischt: Volumen und Fläche, sonst „–“ (auch der Mittelpunkt, wie beim Schwerpunkt-Befehl).
    Mixed,
}

fn push_hint(hints: &mut Vec<String>, h: String) {
    if !hints.contains(&h) {
        hints.push(h);
    }
}

/// Bezeichnungen der neun Tensorkomponenten (Zeile, Spalte).
fn tensor_labels() -> [(usize, usize, String); 9] {
    let ax = ['x', 'y', 'z'];
    let l = |r: usize, c: usize| (r, c, format!("I{}{}", ax[r], ax[c]));
    [
        l(0, 0),
        l(0, 1),
        l(0, 2),
        l(1, 0),
        l(1, 1),
        l(1, 2),
        l(2, 0),
        l(2, 1),
        l(2, 2),
    ]
}

/// Inhalt des Fensters für die Körper `keys` bei Genauigkeit `acc` (startet fehlende
/// Rechnungen).
pub fn sheet(state: &AppState, cache: &mut MassCache, keys: &[BodyKey], acc: Accuracy) -> Sheet {
    let units = current_mass_units();
    let present: Vec<(BodyKey, usize)> = keys
        .iter()
        .filter_map(|&k| body_index(state, k).map(|i| (k, i)))
        .collect();
    let mut hints = Vec::new();
    // Allgemein: Name und Material.
    let materials: Vec<Option<planora_material::Material>> = present
        .iter()
        .map(|(k, _)| state.document.body_material(*k))
        .collect();
    // Körper ohne Material (Namen für den Hinweis).
    let missing: Vec<String> = present
        .iter()
        .zip(&materials)
        .filter(|(_, m)| m.is_none())
        .map(|((_, i), _)| state.bodies[*i].name.clone())
        .collect();
    let cover = match missing.len() {
        0 => Cover::All,
        n if n == present.len() => Cover::None,
        _ => Cover::Mixed,
    };
    let name = match present.as_slice() {
        [] => dash(),
        [(_, i)] => state.bodies[*i].name.clone(),
        many => tr!("properties-n-bodies", n = many.len()),
    };
    let id = |m: &Option<planora_material::Material>| m.as_ref().map(|m| m.id.clone());
    let same_material = materials.windows(2).all(|w| id(&w[0]) == id(&w[1]));
    let material = match materials.first() {
        None => dash(),
        Some(m) if same_material => m.as_ref().map_or_else(dash, |m| m.display_name()),
        Some(_) => tr!("properties-material-mixed"),
    };
    let general = vec![
        Row::new(tr!("properties-name"), name, ""),
        Row::new(tr!("properties-material"), material, ""),
    ];
    // Ergebnisse der Körper zusammenfassen.
    let states: Vec<MassState> = present
        .iter()
        .map(|(k, _)| cache.get(state, *k, acc))
        .collect();
    let total = if present.is_empty() {
        push_hint(&mut hints, tr!("properties-no-bodies"));
        Total::Failed
    } else if states.iter().any(MassState::is_pending) {
        Total::Pending
    } else if states.iter().any(|s| matches!(s, MassState::Failed(_))) {
        for s in &states {
            if let MassState::Failed(r) = s {
                push_hint(&mut hints, r.text());
            }
        }
        Total::Failed
    } else if states.iter().any(|s| matches!(s, MassState::Open { .. })) {
        push_hint(&mut hints, tr!("properties-mesh-open"));
        let mut area = 0.0;
        let mut bbox: Option<(DVec3, DVec3)> = None;
        for s in &states {
            let (a, b) = match s {
                MassState::Open { area, bbox } => (*area, *bbox),
                MassState::Exact(m) | MassState::Approx(m) => (m.area, m.bbox),
                _ => continue,
            };
            area += a;
            bbox = Some(bbox.map_or(b, |o| (o.0.min(b.0), o.1.max(b.1))));
        }
        Total::Open {
            area,
            bbox: bbox.unwrap_or((DVec3::ZERO, DVec3::ZERO)),
        }
    } else {
        let approx = states.iter().any(|s| matches!(s, MassState::Approx(_)));
        if approx {
            push_hint(&mut hints, tr!("properties-from-mesh"));
        }
        // Ohne Material zählt Dichte 1 (gleiche Dichte: geometrischer Mittelpunkt).
        let parts: Vec<(BodyMass, f64)> = states
            .iter()
            .zip(&materials)
            .filter_map(|(s, m)| match s {
                MassState::Exact(b) | MassState::Approx(b) => {
                    Some((*b, m.as_ref().map_or(1.0, |m| m.density)))
                }
                _ => None,
            })
            .collect();
        if parts.iter().any(|(b, _)| !b.reached) {
            push_hint(&mut hints, tr!("properties-not-reached"));
        }
        match cover {
            Cover::All => {}
            Cover::None => push_hint(&mut hints, tr!("properties-no-material")),
            Cover::Mixed => push_hint(
                &mut hints,
                tr!("properties-material-missing", names = missing.join(", ")),
            ),
        }
        // Dichte kg/m³, Volumen mm³: die Gesamtmasse `raw` ist kg · 10⁹.
        let (mass, raw) = BodyMass::combine(&parts);
        let mass_kg = raw * 1e-9;
        let density = match materials.first() {
            Some(Some(m)) if same_material => m.density,
            _ if mass.volume > 0.0 => raw / mass.volume,
            _ => f64::NAN,
        };
        Total::Known {
            mass,
            mass_kg,
            density,
            approx,
            cover,
        }
    };
    // Umrechnung: mm → Längeneinheit, kg → Masseeinheit.
    let k = 1e-3 / units.length_m;
    let m_unit = units.mass_kg;
    let dens = |rho: f64| rho * units.length_m.powi(3) / m_unit;
    let labels = [
        tr!("properties-mass"),
        tr!("properties-volume"),
        tr!("properties-density"),
        tr!("properties-area"),
        tr!("properties-world-xyz"),
        tr!("properties-centroid"),
    ];
    let unit_of = [
        units.mass,
        units.volume,
        units.density,
        units.area,
        units.length,
        units.length,
    ];
    let pending = matches!(total, Total::Pending);
    let mut values: [String; 6] = std::array::from_fn(|_| dash());
    let mut tensors: Option<(DMat3, DMat3, [f64; 3], [DVec3; 3])> = None;
    let mut prefix = "";
    match &total {
        Total::Pending => values = std::array::from_fn(|_| computing()),
        Total::Failed => {}
        Total::Open { area, bbox } => {
            prefix = "\u{2248} ";
            values[3] = fmt3_sig(area * k * k);
            values[4] = fmt3_triple((bbox.1 - bbox.0) * k);
        }
        Total::Known {
            mass,
            mass_kg,
            density,
            approx,
            cover,
        } => {
            if *approx {
                prefix = "\u{2248} ";
            }
            values[1] = fmt3_sig(mass.volume * k.powi(3));
            values[3] = fmt3_sig(mass.area * k * k);
            values[4] = fmt3_triple((mass.bbox.1 - mass.bbox.0) * k);
            // Gemischt ohne Mittelpunkt (wie der Schwerpunkt-Befehl, Spec §6).
            if *cover != Cover::Mixed {
                values[5] = fmt3_triple(mass.centroid * k);
            }
            // Masse, Dichte und Trägheit nur, wenn alle Körper ein Material haben.
            if *cover == Cover::All {
                values[0] = fmt3(mass_kg / m_unit);
                values[2] = fmt3(dens(*density));
                // Tensor auf mittlere Dichte bezogen (kg/m³ · mm⁵) → kg·m² → Einheit.
                let mean = if mass.volume > 0.0 {
                    mass_kg * 1e9 / mass.volume
                } else {
                    0.0
                };
                let f = mean * 1e-15 / (m_unit * units.length_m * units.length_m);
                let (moments, axes) = mass.principal();
                tensors = Some((
                    mass.inertia_cm * f,
                    mass.inertia_at(DVec3::ZERO) * f,
                    moments.map(|m| m * f),
                    axes,
                ));
            }
        }
    }
    let physical: Vec<Row> = labels
        .into_iter()
        .zip(values)
        .zip(unit_of)
        .map(|((l, v), u)| {
            let v = if v == dash() || v == computing() {
                v
            } else {
                format!("{prefix}{v}")
            };
            Row::new(l, v, u)
        })
        .collect();
    // Trägheit und Hauptachsen.
    let fill = |m: Option<DMat3>| -> Vec<Row> {
        let labels = tensor_labels();
        // Alle neun Einträge zusammen: gleiche Nachkommastellen, Rundungsreste als 0.
        let texts = m.map(|m| {
            let all: Vec<f64> = labels.iter().map(|(r, c, _)| m.col(*c)[*r]).collect();
            fmt3_sig_group(&all)
        });
        labels
            .into_iter()
            .enumerate()
            .map(|(i, (_, _, l))| {
                let v = match &texts {
                    Some(t) => format!("{prefix}{}", t[i]),
                    None if pending => computing(),
                    None => dash(),
                };
                Row::new(l, v, units.inertia)
            })
            .collect()
    };
    let inertia_cm = fill(tensors.map(|t| t.0));
    let inertia_origin = fill(tensors.map(|t| t.1));
    let mut principal = Vec::new();
    let principal_texts = tensors.map(|t| fmt3_sig_group(&t.2));
    for n in 0..3 {
        let v = match &principal_texts {
            Some(t) => format!("{prefix}{}", t[n]),
            None if pending => computing(),
            None => dash(),
        };
        principal.push(Row::new(
            tr!("properties-principal-moment", n = n + 1),
            v,
            units.inertia,
        ));
    }
    for n in 0..3 {
        let v = match tensors {
            Some(t) => fmt3_triple(t.3[n]),
            None if pending => computing(),
            None => dash(),
        };
        principal.push(Row::new(tr!("properties-principal-axis", n = n + 1), v, ""));
    }
    Sheet {
        general,
        physical,
        inertia_cm,
        inertia_origin,
        principal,
        hints,
        pending,
        units,
    }
}

/// Text für die Zwischenablage: je Zeile „Bezeichnung Tab Wert Tab Einheit“; die Zeilen der
/// Trägheitsblöcke tragen den Namen ihres Blocks vor der Bezeichnung.
pub fn sheet_text(s: &Sheet) -> String {
    let mut out = Vec::new();
    let line = |prefix: &str, r: &Row| {
        let label = if prefix.is_empty() {
            r.label.clone()
        } else {
            format!("{prefix} {}", r.label)
        };
        format!("{label}\t{}\t{}", r.value, r.unit)
    };
    for r in s.general.iter().chain(&s.physical) {
        out.push(line("", r));
    }
    let cm = tr!("properties-inertia-cm-short");
    let origin = tr!("properties-inertia-origin-short");
    for r in &s.inertia_cm {
        out.push(line(&cm, r));
    }
    for r in &s.inertia_origin {
        out.push(line(&origin, r));
    }
    for r in &s.principal {
        out.push(line("", r));
    }
    out.join("\n")
}

/// Das Fenster „Eigenschaften“ eines Tabs.
#[derive(Debug)]
pub struct PropertiesDialog {
    /// Die Körper, auf die geklickt wurde (bleiben, auch wenn sich die Auswahl ändert).
    pub bodies: Vec<BodyKey>,
    /// Gewählte Genauigkeit; [`show_in_ws`] merkt sie in `config.json`.
    pub accuracy: Accuracy,
    /// Das letzte Merken der Genauigkeit misslang (Hinweis im Fenster).
    save_failed: bool,
}

impl PropertiesDialog {
    pub fn new(bodies: Vec<BodyKey>, accuracy: Accuracy) -> PropertiesDialog {
        PropertiesDialog {
            bodies,
            accuracy,
            save_failed: false,
        }
    }

    /// Misslang das letzte Merken der Genauigkeit?
    pub fn save_failed(&self) -> bool {
        self.save_failed
    }

    /// Inhalt des Fensters (startet fehlende Rechnungen).
    pub fn sheet(&self, state: &AppState, cache: &mut MassCache) -> Sheet {
        sheet(state, cache, &self.bodies, self.accuracy)
    }

    /// Text für „In Zwischenablage“ (Tab-getrennte Zeilen).
    pub fn copy_text(&self, state: &AppState, cache: &mut MassCache) -> String {
        sheet_text(&self.sheet(state, cache))
    }

    /// Zeigt das Fenster; `true`, solange es offen bleibt.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        state: &mut AppState,
        cache: &mut MassCache,
    ) -> bool {
        let sheet = self.sheet(state, cache);
        if sheet.pending || cache.busy() {
            // Ergebnis abholen, sobald es da ist (das Bild selbst wartet nie).
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        }
        let mut open = true;
        let (mut esc, mut close) = (false, false);
        let popup_open = egui::Popup::is_any_open(ctx);
        let save_failed = self.save_failed;
        let accuracy = &mut self.accuracy;
        let inertia = sheet.units.inertia;
        Dialog::new(tr!("properties-title"), DialogSize::Normal)
            .dock_key("properties")
            .id(egui::Id::unique("planora_properties_dialog"))
            .open(&mut open)
            .show_with_footer(
                ctx,
                |ui| {
                    ui.label(egui::RichText::new(tr!("properties-general")).strong());
                    rows(ui, "general", &sheet.general, true);
                    ui.add_space(theme::SPACE_1);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(tr!("properties-physical")).strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            egui::ComboBox::from_id_salt("planora_properties_accuracy")
                                .selected_text(accuracy_label(*accuracy))
                                .show_ui(ui, |ui| {
                                    for a in ACCURACIES {
                                        ui.selectable_value(accuracy, a, accuracy_label(a));
                                    }
                                });
                            ui.label(tr!("properties-accuracy"));
                        });
                    });
                    rows(ui, "physical", &sheet.physical, true);
                    let blocks = [
                        (
                            "inertia_cm",
                            tr!("properties-inertia-cm", unit = inertia),
                            &sheet.inertia_cm,
                            false,
                        ),
                        (
                            "inertia_origin",
                            tr!("properties-inertia-origin", unit = inertia),
                            &sheet.inertia_origin,
                            false,
                        ),
                        (
                            "principal",
                            tr!("properties-principal"),
                            &sheet.principal,
                            true,
                        ),
                    ];
                    for (id, title, block, with_unit) in blocks {
                        egui::CollapsingHeader::new(title)
                            .id_salt(("planora_properties_block", id))
                            .default_open(false)
                            .show(ui, |ui| rows(ui, id, block, with_unit));
                    }
                    for h in &sheet.hints {
                        ui.weak(h);
                    }
                    if save_failed {
                        let dark = ui.visuals().dark_mode;
                        ui.colored_label(
                            crate::browser::error_color(dark),
                            tr!("properties-not-saved"),
                        );
                    }
                    if !popup_open && crate::dialog::escape_pressed(ui, true) {
                        esc = true;
                    }
                },
                |ui| {
                    // Eigene Zeile: sonst belegt die Rechts-nach-links-Anordnung die ganze freie Höhe,
                    // der Dialog stünde riesig da und der Inhalt darüber rollte in einem schmalen Streifen.
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button(tr!("properties-ok")).clicked() {
                                close = true;
                            }
                            if ui.button(tr!("properties-copy")).clicked() {
                                ui.ctx().copy_text(sheet_text(&sheet));
                            }
                        });
                    });
                },
            );
        open && !close && !esc
    }
}

/// Zeilen als zweispaltiges Gitter; `with_unit`: Einheit hinter dem Wert (in den
/// Trägheitsblöcken steht sie in der Überschrift).
fn rows(ui: &mut egui::Ui, id: &str, rows: &[Row], with_unit: bool) {
    egui::Grid::new(("planora_properties_rows", id))
        .num_columns(2)
        .spacing([theme::SPACE_2 * 2.0, theme::SPACE_1])
        .show(ui, |ui| {
            for r in rows {
                ui.label(&r.label);
                let text = if with_unit {
                    r.shown()
                } else {
                    r.value.clone()
                };
                ui.add(egui::Label::new(theme::value(text)).extend());
                ui.end_row();
            }
        });
}

/// Menüeintrag „Eigenschaften“ mit seiner Taste aus der Belegung.
pub fn properties_entry(ui: &mut egui::Ui, km: &crate::keymap::Keymap) -> egui::Response {
    let keys = crate::keymap::shortcut_hint(km, crate::keymap::Action::Properties);
    let mut b = crate::icons::button(crate::icons::Icon::About, tr!("menu-properties"));
    if !keys.is_empty() {
        b = b.shortcut_text(egui::RichText::new(keys).font(theme::kbd_font()));
    }
    ui.add(b)
}

// ---- Arbeitsbereich ---------------------------------------------------------------------------

/// Öffnet das Fenster des Tabs für die Körper `indices` (Indizes in `bodies`); ein offenes
/// Fenster gilt danach für sie. Ohne Körper ein Hinweis; in der Zeichnung ohne Wirkung.
fn open_for(tab: &mut DocTab, indices: &[usize], accuracy: Accuracy) {
    if matches!(
        tab.state.drawing_ui.area,
        crate::drawing_state::WorkArea::Drawing(_)
    ) {
        return;
    }
    let keys: Vec<BodyKey> = indices
        .iter()
        .filter_map(|&i| tab.state.bodies.get(i))
        .map(|b| tab.state.document.body_key(b.source))
        .collect();
    if keys.is_empty() {
        tab.state.info = Some(tr!("properties-pick-body"));
        return;
    }
    let accuracy = tab
        .properties_dialog
        .as_ref()
        .map_or(accuracy, |d| d.accuracy);
    tab.properties_dialog = Some(PropertiesDialog::new(keys, accuracy));
}

/// Befehl „Eigenschaften“: das Fenster für die gewählten Körper.
pub fn open(ws: &mut Workspace) {
    let accuracy = ws.config.materials.accuracy();
    let tab = ws.active_tab_mut();
    let sel = tab.state.body_selection();
    open_for(tab, &sel, accuracy);
}

/// Zeigt das Fenster des aktiven Tabs (und öffnet es auf Wunsch aus einem Kontextmenü). Setzt
/// je Bild die Genauigkeit des Eigenschaftenfelds aus der Einstellung; eine im Fenster
/// geänderte Genauigkeit wird sofort in `config.json` geschrieben.
pub fn show_in_ws(ctx: &egui::Context, ws: &mut Workspace) {
    let configured = ws.config.materials.accuracy();
    let tab = ws.active_tab_mut();
    tab.state.mass_cache.accuracy = configured;
    if let Some(indices) = tab.state.properties_request.take() {
        open_for(tab, &indices, configured);
    }
    let Some(mut dialog) = tab.properties_dialog.take() else {
        return;
    };
    let mut cache = std::mem::take(&mut tab.state.mass_cache);
    let keep = dialog.show(ctx, &mut tab.state, &mut cache);
    tab.state.mass_cache = cache;
    if dialog.accuracy != configured {
        ws.config.materials.set_accuracy(dialog.accuracy);
        let id = ws.config.materials.accuracy.clone();
        // Misslingt das Schreiben, gilt die Genauigkeit bis zum Beenden; das Fenster sagt es.
        dialog.save_failed =
            Config::update_at(&ws.config_path, |c| c.materials.accuracy = id).is_err();
    }
    if keep {
        ws.active_tab_mut().properties_dialog = Some(dialog);
    }
}
