//! Gemeinsame Profil- und Klicklogik der Fenster „Extrudieren“ und „Drehen“ (TP 5b): Zeile und
//! Liste der Profile, Flächenwahl, Wahlmodus der Ansicht, Klicks aus Ansicht und Browser und der
//! Abschluss beim Anlegen bzw. Übernehmen.
//!
//! Die Fenster behalten ihre Eingaben; hier stehen nur die Schritte, die bei beiden gleich sind.

use crate::extrude_dialog::{ProfileInput, sketch_choice};
use crate::icons::{Icon, IconSource};
use crate::msg::Msg;
use crate::plane_dialog::{PlaneClick, PlanePick};
use crate::profile_pick;
use crate::state::{AppState, PickFilter};
use planora_feature::{BodyRef, FaceRef, FeatureId, FeatureKind};
use planora_i18n::tr;
use planora_math::Frame;
use planora_sketch::plane_of_face;

/// Ist die Meldung „Profile lassen sich nicht mischen“ erledigt, weil keine Skizzenprofile mehr
/// gewählt sind?
pub fn mix_resolved(profiles: &ProfileInput, error: &Option<Msg>) -> bool {
    let mixing = matches!(profiles, ProfileInput::Sketch(sel) if !sel.is_empty());
    !mixing && *error == Some(crate::msg!("extrude-profile-mix"))
}

/// Ergebnis von [`profile_rows`].
#[derive(Clone, Copy, Debug, Default)]
pub struct RowsOut {
    /// Ein Klick auf die Zusammenfassung macht das Feld zum aktiven.
    pub activated: bool,
    /// Eine andere Skizze wurde gewählt (die Profile sind auf deren Vorgabe gesetzt).
    pub sketch_changed: bool,
    /// Die Liste hat die Wahl geändert.
    pub list_changed: bool,
}

/// Das Löschkreuz neben einer Wahl; `name` steht im Hinweis und für Bildschirmleser.
pub(crate) fn clear_cross(ui: &mut egui::Ui, name: String) -> bool {
    let icon = IconSource::Font(Icon::Close);
    let dark = ui.visuals().dark_mode;
    let button = crate::icons::source_icon_button(ui, icon, &name, dark);
    button.on_hover_text(name).clicked()
}

/// Zeile „Profil“ mit Zusammenfassung; bei Skizzenprofilen dazu Skizzenwahl und Liste.
/// `label` ist die Beschriftung, `own` der Platz des bearbeiteten Features (Skizzen davor
/// gelten), `lost` zeigt den Hinweis „Profil nicht mehr vorhanden“.
#[expect(
    clippy::too_many_arguments,
    reason = "Zustand beider Fenster, ohne Struktur"
)]
pub fn profile_rows(
    ui: &mut egui::Ui,
    state: &AppState,
    label: String,
    active: bool,
    profiles: &mut ProfileInput,
    sketch: &mut FeatureId,
    own: usize,
    lost: bool,
) -> RowsOut {
    let mut out = RowsOut::default();
    let summary = match &*profiles {
        ProfileInput::Sketch(sel) => tr!("extrude-profiles-picked", n = sel.len()),
        ProfileInput::Faces(v) => tr!("extrude-faces-picked", n = v.len()),
        ProfileInput::Curves(v) => tr!("extrude-curves-picked", n = v.len()),
    };
    ui.horizontal(|ui| {
        ui.label(label);
        if ui.selectable_label(active, summary).clicked() {
            out.activated = true;
        }
        // Wie in Fusion leert ein Kreuz das ganze Feld (E2-005).
        let filled = match &*profiles {
            ProfileInput::Sketch(sel) => !sel.is_empty(),
            ProfileInput::Faces(v) => !v.is_empty(),
            ProfileInput::Curves(v) => !v.is_empty(),
        };
        if filled && clear_cross(ui, tr!("slot-clear")) {
            match profiles {
                ProfileInput::Sketch(sel) => sel.clear(),
                ProfileInput::Faces(v) => v.clear(),
                ProfileInput::Curves(v) => v.clear(),
            }
            out.activated = true;
            out.list_changed = true;
        }
    });
    if let ProfileInput::Sketch(sel) = profiles {
        let before = *sketch;
        sketch_choice(ui, state, own, sketch);
        if *sketch != before {
            *sel = state.default_profiles(*sketch);
            out.sketch_changed = true;
        }
        match state.document.sketch_of(*sketch) {
            Some(sk) => {
                let groups = state.profile_cache.groups(sk);
                if profile_pick::list(ui, &state.profile_cache.get(sk), &groups, sk, sel) {
                    out.list_changed = true;
                }
            }
            None => {
                ui.weak(tr!("create-sketch-missing"));
            }
        }
        if lost && !out.sketch_changed && !out.list_changed {
            ui.weak(tr!("edit-profile-lost"));
        }
    }
    out
}

/// Schaltet die ebene Körperfläche `p` in `v` um. Ist danach genau eine gewählt, kommen das
/// Feature des Körpers und die Ebene der Fläche zurück.
pub fn toggle_face(
    state: &AppState,
    v: &mut Vec<FaceRef>,
    p: planora_render::FaceRef,
) -> Result<Option<(FeatureId, Option<Frame>)>, Msg> {
    let b = state
        .bodies
        .get(p.body)
        .filter(|_| !state.is_mesh(p.body))
        .ok_or_else(|| crate::msg!("extrude-face-not-planar"))?;
    if plane_of_face(&b.solid, p.face).is_none() {
        return Err(crate::msg!("extrude-face-not-planar"));
    }
    let r = FaceRef::from_face(&b.solid, p.face, &state.kernel.tolerance)
        .map_err(|e| Msg::Raw(e.to_string()))?;
    match v.iter().position(|x| *x == r) {
        Some(i) => {
            v.remove(i);
        }
        None => v.push(r),
    }
    Ok((v.len() == 1).then(|| (b.source.feature, plane_of_face(&b.solid, p.face))))
}

/// Meldet Profilwahl bzw. Wahlmodus der Ansicht an: `filter` `None` heißt Skizzenprofile (dazu
/// wählt ein Klick daneben, was `extra` zulässt), sonst ein Wahlmodus mit diesem Filter.
pub fn publish(
    state: &mut AppState,
    sketch: FeatureId,
    profiles: &ProfileInput,
    filter: Option<PickFilter>,
    extra: PickFilter,
) {
    let filter = match filter {
        None => {
            if let ProfileInput::Sketch(sel) = profiles {
                profile_pick::publish(state, sketch, sel);
            }
            extra
        }
        Some(f) => {
            state.profile_pick = None;
            f
        }
    };
    // Diese Fenster heben selbst nichts hervor: Reste eines anderen Fensters weg.
    state.set_dialog_marks(Vec::new());
    publish_filter(state, filter);
}

/// Wahlmodus der Ansicht mit dem Filter `filter`, ohne Profilwahl.
pub fn publish_filter(state: &mut AppState, filter: PickFilter) {
    state.plane_pick = Some(PlanePick {
        filter,
        clicked: None,
        hit: None,
        missed: false,
        preview: None,
        axis_preview: None,
        point_preview: None,
        grip: None,
        second: None,
    });
    state.extrude_view_pick = true;
}

/// Ein Klick in der Ansicht für das Fenster (holt ihn ab).
pub fn take_view_click(state: &mut AppState) -> Option<PlaneClick> {
    if !state.extrude_view_pick {
        return None;
    }
    state.plane_pick.as_mut().and_then(|p| p.clicked.take())
}

/// Ein Klick in der Ansicht ging ins Leere (holt ihn ab): `true`, wenn das geschah.
pub fn take_missed_click(state: &mut AppState) -> bool {
    if !state.extrude_view_pick {
        return false;
    }
    state
        .plane_pick
        .as_mut()
        .is_some_and(|p| std::mem::take(&mut p.missed))
}

/// Prüft, ob Fläche `p` als Profil taugt (eben, an einem Volumenkörper), ohne etwas zu wählen.
pub fn check_profile_face(state: &AppState, p: planora_render::FaceRef) -> Result<(), Msg> {
    let planar = state
        .bodies
        .get(p.body)
        .filter(|_| !state.is_mesh(p.body))
        .is_some_and(|b| plane_of_face(&b.solid, p.face).is_some());
    if planar {
        Ok(())
    } else {
        Err(crate::msg!("extrude-face-not-planar"))
    }
}

/// Eine im Browser neu gewählte Skizze (nur einmal je Wahl).
pub fn new_browser_sketch(
    state: &AppState,
    seen: &mut Option<(u64, FeatureId)>,
) -> Option<FeatureId> {
    if state.browser_select == *seen {
        return None;
    }
    *seen = state.browser_select;
    state.browser_select.map(|(_, id)| id)
}

/// Ein im Browser gewählter ganzer Körper ist kein Objekt für „Auf Objekt“: Die Wahl wird
/// zurückgenommen; `true`, wenn das geschah (nur bei aktivem Zielfeld).
pub fn reject_body_as_target(
    state: &mut AppState,
    seen: &mut Option<usize>,
    target_active: bool,
) -> bool {
    if state.selected_body == *seen {
        return false;
    }
    *seen = state.selected_body;
    if target_active && state.selected_body.is_some() {
        state.selected_body = None;
        *seen = None;
        return true;
    }
    false
}

/// Anzahl Profile der Skizze `id`, die eine im Browser gewählte Skizze ganz nimmt; `None`, wenn
/// sie keine Skizze ist oder (beim Bearbeiten von `editing`) nicht davor liegt.
pub fn whole_sketch_count(
    state: &AppState,
    id: FeatureId,
    editing: Option<FeatureId>,
) -> Option<usize> {
    let sk = state.document.sketch_of(id)?;
    if !matches!(
        state.document.feature(id).map(|f| &f.kind),
        Some(FeatureKind::Sketch(_))
    ) {
        return None;
    }
    if let Some(e) = editing {
        let (a, b) = (state.document.index_of(id)?, state.document.index_of(e)?);
        if a >= b {
            return None;
        }
    }
    Some(state.profile_cache.get(sk).profiles.len())
}

/// Abschluss von „Erzeugen“ bzw. „Übernehmen“: legt an (`create`) bzw. übernimmt (`edit`) und
/// setzt `error`; beim Bearbeiten wird vorher geprüft, ob sich das Feature seit dem Öffnen
/// geändert hat (`editing` = Feature und Stand). `true` bei Erfolg.
pub fn finish_run<T: Clone + Send + 'static>(
    state: &mut AppState,
    spec: T,
    error: &mut Option<Msg>,
    editing: Option<(FeatureId, u64)>,
    repicked: Vec<BodyRef>,
    create: impl FnOnce(&mut AppState, T) -> Result<(), String> + Copy + Send + 'static,
    edit: impl FnOnce(&mut AppState, T, FeatureId, &[BodyRef]) -> Result<(), String>
    + Copy
    + Send
    + 'static,
) -> bool {
    crate::background::in_window(state, error, move |state, error| {
        let result = match editing {
            None => create(state, spec),
            Some((id, version)) => {
                if state.document.feature(id).map(|f| f.version()) != Some(version) {
                    let m = crate::feature_dialog::stale_message();
                    state.message = Some(m.text());
                    *error = Some(m);
                    return false;
                }
                edit(state, spec, id, &repicked).map(|()| state.end_edit_of(id))
            }
        };
        match result {
            Ok(()) => {
                *error = None;
                true
            }
            Err(e) => {
                *error = Some(Msg::Raw(e));
                false
            }
        }
    })
}
