//! Körper der Plug-ins schreiben (Vertrag 0.6, `bodies`): die Bauanleitung der Schnittstelle in
//! die Rohfassung des Dokuments ([`NewRecipe`]), ihre Prüfung beim Schreiben (dieselben Prüfungen
//! wie beim Rechnen, [`probe_recipe`] mit Herkunft 0) und die Angaben für `bodies.own`.
//!
//! Fehler tragen die festen Kennungen des Vertrags: `params-too-large`, `invalid-recipe: …` und
//! `unsupported: …` (Text nach „: “ in der Sprache des Programms).
//!
//! Seit Vertrag 1.1 auch Verbund-Körper (`insert-compound`/`replace-compound`,
//! [`compound_from_wit`], [`check_compound_body`]): Fehler eines Schritts heißen
//! `invalid-recipe: Schritt n (key): …` bzw. `unsupported: Schritt n (key): …`.

use planora_compound as pc;
use planora_exchange::ExchangeMesh;
use planora_feature::plugin_codes as codes;
use planora_feature::{
    Document, ExtrudeDirection, FeatureId, MAX_PARAMS_BYTES, NewPluginBody, NewRecipe, RecipeError,
    check_compound_recipe, check_props, probe_recipe, rigid_pose, step_shape_from_bytes,
};
use planora_i18n::tr;
use planora_kernel::{ProfileLoop, Segment as KSegment};
use planora_math::{DVec2, DVec3, Frame};
use planora_plugin_host::codes::with_text;
use planora_plugin_host::runtime::{
    BodyInfo, BodyProps, BodyRecipe, CompoundRecipe, CompoundStep, Copies as WitCopies,
    EdgePick as WitEdgePick, ExtrudeDirection as WitDirection, FaceKind as WitFaceKind,
    FacePick as WitFacePick, Placement, Pose, Profile, Segment, Shape as WitShape,
    StepOp as WitStepOp,
};
use std::f64::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// Größte Lücke zwischen zwei Segmenten eines Profils (mm).
const GAP_MM: f64 = 1e-6;
/// Abweichung, ab der x-Richtung und Normale nicht mehr senkrecht stehen (Skalarprodukt der
/// Einheitsvektoren).
const PERP_EPS: f64 = 1e-6;

/// `invalid-recipe: <text>`.
fn invalid(text: String) -> String {
    with_text(codes::INVALID_RECIPE, &text)
}

/// Ein abgelehntes Rezept mit der Kennung des Vertrags.
pub fn refusal(e: RecipeError) -> String {
    match e {
        RecipeError::Unsupported(m) => with_text(codes::UNSUPPORTED, &m),
        RecipeError::Invalid(m) => invalid(m),
        RecipeError::Cancelled(m) => with_text(codes::CANCELLED, &m),
    }
}

fn vec3(t: (f64, f64, f64)) -> DVec3 {
    DVec3::new(t.0, t.1, t.2)
}

/// Die Ebene der Schnittstelle als Rahmen: x = x-Richtung, z = Normale, y = z × x (beide
/// normiert). Nicht senkrecht, Länge 0 oder nicht endlich ⇒ `invalid-recipe`.
fn frame_from_wit(p: &Placement) -> Result<Frame, String> {
    let bad = || invalid(tr!("plugin-body-placement"));
    let (origin, x, z) = (vec3(p.origin), vec3(p.x_dir), vec3(p.normal));
    if !(origin.is_finite() && x.is_finite() && z.is_finite()) {
        return Err(bad());
    }
    let (x, z) = (
        x.try_normalize().ok_or_else(bad)?,
        z.try_normalize().ok_or_else(bad)?,
    );
    if x.dot(z).abs() > PERP_EPS {
        return Err(bad());
    }
    Ok(Frame {
        origin,
        x,
        y: z.cross(x),
        z,
    })
}

/// Anfang und Ende eines Segments der Schnittstelle.
fn ends(s: &Segment) -> Result<(DVec2, DVec2), String> {
    let bad = || invalid(tr!("plugin-body-segment"));
    let (a, b) = match s {
        Segment::Line((x1, y1, x2, y2)) => (DVec2::new(*x1, *y1), DVec2::new(*x2, *y2)),
        Segment::Arc((cx, cy, r, a0, a1, _)) => {
            if !(r.is_finite() && *r > 0.0) {
                return Err(bad());
            }
            let c = DVec2::new(*cx, *cy);
            let at = |deg: f64| {
                let w = deg.to_radians();
                c + *r * DVec2::new(w.cos(), w.sin())
            };
            (at(*a0), at(*a1))
        }
        Segment::Polyline(p) => match (p.first(), p.last()) {
            (Some(a), Some(b)) if p.len() >= 2 => (DVec2::new(a.0, a.1), DVec2::new(b.0, b.1)),
            _ => return Err(bad()),
        },
    };
    if a.is_finite() && b.is_finite() {
        Ok((a, b))
    } else {
        Err(bad())
    }
}

/// Eine Schleife der Schnittstelle als Kernschleife.
fn loop_from_wit(segments: &[Segment]) -> Result<ProfileLoop, String> {
    let Some(first) = segments.first() else {
        return Err(invalid(tr!("plugin-body-segment")));
    };
    let start = ends(first)?.0;
    let mut out = Vec::with_capacity(segments.len());
    let mut at = start;
    for s in segments {
        let (a, b) = ends(s)?;
        if a.distance(at) > GAP_MM {
            return Err(invalid(tr!("plugin-body-gap")));
        }
        match s {
            Segment::Line(_) => out.push(KSegment::Line { to: b }),
            Segment::Arc((cx, cy, _, a0, a1, ccw)) => {
                // Gleicher Start- und Endwinkel: der volle Kreis (wie `model.profiles` ihn
                // liefert, 0° bis 360°).
                let turn = if *ccw { a1 - a0 } else { a0 - a1 }.rem_euclid(360.0);
                let turn = if turn < 1e-9 { 360.0 } else { turn };
                let sweep = turn.to_radians().min(TAU);
                out.push(KSegment::Arc {
                    center: DVec2::new(*cx, *cy),
                    sweep: if *ccw { sweep } else { -sweep },
                });
            }
            Segment::Polyline(p) => {
                out.extend(p[1..].iter().map(|q| KSegment::Line {
                    to: DVec2::new(q.0, q.1),
                }));
            }
        }
        at = b;
    }
    Ok(ProfileLoop {
        start,
        segments: out,
    })
}

/// Das Profil der Schnittstelle als Kernprofil: Linie, Bogen (Mitte, Radius, Start- und
/// Endwinkel, Richtung) und Polylinie (je Punkt eine Linie). Eine Lücke zwischen zwei Segmenten
/// über 1e-6 mm ⇒ `invalid-recipe`; ob die Schleifen geschlossen sind, prüft
/// [`probe_recipe`].
pub fn profile_from_wit(p: &Profile) -> Result<planora_kernel::Profile, String> {
    Ok(planora_kernel::Profile {
        outer: loop_from_wit(&p.outer)?,
        holes: p
            .holes
            .iter()
            .map(|h| loop_from_wit(h))
            .collect::<Result<_, _>>()?,
    })
}

/// Die Lage (3×4 zeilenweise) als Drehung und Verschiebung; nur starr.
fn pose_from_wit(p: &Pose) -> Result<(planora_math::DQuat, DVec3), String> {
    let row = |r: (f64, f64, f64, f64)| [r.0, r.1, r.2, r.3];
    rigid_pose([row(p.r0), row(p.r1), row(p.r2)]).map_err(refusal)
}

/// Die Anleitung der Schnittstelle in die Rohfassung (Ebene aus `placement`: x = x-Richtung,
/// z = Normale, y = z × x; nicht senkrecht oder Länge 0 ⇒ `invalid-recipe`). Gebaut wird hier
/// noch nicht ([`check_body`]).
pub fn recipe_from_wit(r: BodyRecipe) -> Result<NewRecipe, String> {
    Ok(match r {
        BodyRecipe::Extrude(e) => NewRecipe::Extrude {
            frame: frame_from_wit(&e.plane)?,
            profile: profile_from_wit(&e.profile)?,
            depth: e.depth,
            direction: match e.direction {
                WitDirection::OneSide => ExtrudeDirection::OneSide,
                WitDirection::Symmetric => ExtrudeDirection::Symmetric,
                WitDirection::Reverse => ExtrudeDirection::Reverse,
            },
        },
        BodyRecipe::Revolve(d) => NewRecipe::Revolve {
            frame: frame_from_wit(&d.plane)?,
            profile: profile_from_wit(&d.profile)?,
            axis: (
                DVec2::new(d.axis.0, d.axis.1),
                DVec2::new(d.axis.2, d.axis.3),
            ),
            angle_deg: d.angle,
        },
        BodyRecipe::Step(s) => {
            let (rotation, offset) = pose_from_wit(&s.pose)?;
            NewRecipe::Step {
                shape: step_shape_from_bytes(&s.bytes).map_err(refusal)?,
                rotation,
                offset,
            }
        }
        BodyRecipe::Mesh(m) => {
            let (rotation, offset) = pose_from_wit(&m.pose)?;
            let mesh = ExchangeMesh {
                positions: m.points.iter().map(|p| [p.0, p.1, p.2]).collect(),
                indices: m.indices,
            };
            mesh.validate().map_err(|e| invalid(e.to_string()))?;
            NewRecipe::Mesh {
                mesh: Arc::new(mesh),
                rotation,
                offset,
            }
        }
    })
}

/// Ein Fehler `invalid-recipe: <text>` aus Ebene oder Profil im Schritt `step` (ab 1) mit
/// dem Schlüssel `key`: `invalid-recipe: Schritt n (key): <text>`.
fn in_step(step: usize, key: &str, error: String) -> String {
    let prefix = format!("{}: ", codes::INVALID_RECIPE);
    match error.strip_prefix(&prefix) {
        Some(reason) => invalid(tr!(
            "feature-plugin-compound-step",
            step = step,
            key = key,
            reason = reason
        )),
        None => error,
    }
}

fn direction_from_wit(d: WitDirection) -> pc::Direction {
    match d {
        WitDirection::OneSide => pc::Direction::OneSide,
        WitDirection::Symmetric => pc::Direction::Symmetric,
        WitDirection::Reverse => pc::Direction::Reverse,
    }
}

fn face_from_wit(f: WitFacePick) -> pc::FacePick {
    pc::FacePick {
        key: f.key,
        instance: f.instance,
        face: match f.face {
            WitFaceKind::Top => pc::FaceKind::Top,
            WitFaceKind::Bottom => pc::FaceKind::Bottom,
            WitFaceKind::Side(n) => pc::FaceKind::Side(n),
            WitFaceKind::HoleSide((j, n)) => pc::FaceKind::HoleSide(j, n),
            WitFaceKind::AllSides => pc::FaceKind::AllSides,
            WitFaceKind::Any => pc::FaceKind::Any,
        },
    }
}

fn edges_from_wit(edges: Vec<WitEdgePick>) -> Vec<pc::EdgePick> {
    edges
        .into_iter()
        .map(|e| pc::EdgePick {
            a: face_from_wit(e.a),
            b: face_from_wit(e.b),
        })
        .collect()
}

/// Die Verbund-Anleitung der Schnittstelle in die Fassung von `planora-compound`: Ebene und
/// Profile je Formteil wie [`recipe_from_wit`] (Fehler mit „Schritt n (key)“), danach die
/// Grenzen, die das Programm vor dem Bau prüft ([`check_compound_recipe`]: Aufbau, Zahlen,
/// Punkte, geschlossene Konturen). Gebaut wird hier noch nicht ([`check_compound_body`]).
pub fn compound_from_wit(r: CompoundRecipe) -> Result<pc::CompoundRecipe, String> {
    let mut steps = Vec::with_capacity(r.steps.len());
    for (i, step) in r.steps.into_iter().enumerate() {
        let n = i + 1;
        steps.push(match step {
            CompoundStep::Shape(s) => {
                let at = |e: String| in_step(n, &s.key, e);
                let shape = match &s.shape {
                    WitShape::Extrude(e) => pc::Shape::Extrude {
                        frame: frame_from_wit(&e.base.plane).map_err(at)?,
                        profile: profile_from_wit(&e.base.profile).map_err(at)?,
                        depth: e.base.depth,
                        direction: direction_from_wit(e.base.direction),
                        taper_deg: e.taper,
                    },
                    WitShape::Revolve(d) => pc::Shape::Revolve {
                        frame: frame_from_wit(&d.plane).map_err(at)?,
                        profile: profile_from_wit(&d.profile).map_err(at)?,
                        axis: (
                            DVec2::new(d.axis.0, d.axis.1),
                            DVec2::new(d.axis.2, d.axis.3),
                        ),
                        angle_deg: d.angle,
                    },
                };
                pc::Step::Shape(pc::ShapeStep {
                    op: match s.op {
                        WitStepOp::New => pc::StepOp::New,
                        WitStepOp::Join => pc::StepOp::Join,
                        WitStepOp::Cut => pc::StepOp::Cut,
                        WitStepOp::Intersect => pc::StepOp::Intersect,
                    },
                    shape,
                    copies: match s.copies {
                        WitCopies::Once => pc::Copies::Once,
                        WitCopies::Grid(g) => pc::Copies::Grid {
                            count1: g.count_1,
                            count2: g.count_2,
                            step1: g.step_1,
                            step2: g.step_2,
                        },
                        WitCopies::At(list) => pc::Copies::At(list.into_iter().map(vec3).collect()),
                    },
                    key: s.key,
                })
            }
            CompoundStep::Fillet(b) => pc::Step::Fillet(pc::BlendStep {
                key: b.key,
                edges: edges_from_wit(b.edges),
                size: b.size,
            }),
            CompoundStep::Chamfer(b) => pc::Step::Chamfer(pc::BlendStep {
                key: b.key,
                edges: edges_from_wit(b.edges),
                size: b.size,
            }),
        });
    }
    let recipe = pc::CompoundRecipe { steps };
    check_compound_recipe(&recipe).map_err(refusal)?;
    Ok(recipe)
}

/// Prüft `params` (`params-too-large`) und Name, Ordner und Bemerkung (gemeinsam für einfache
/// und Verbund-Körper).
fn check_params_and_props(props: &BodyProps, params: &[u8]) -> Result<(), String> {
    if params.len() > MAX_PARAMS_BYTES {
        return Err(codes::PARAMS_TOO_LARGE.to_string());
    }
    check_props(
        &props.name,
        props.folder.as_deref(),
        props.note.as_deref(),
        params.len(),
    )
    .map_err(refusal)
}

/// Prüft einen Verbund-Körper beim Schreiben wie [`check_body`]: `params`, Eigenschaften,
/// [`compound_from_wit`], dann zur Probe gebaut (Herkunft 0, `build_recipe`). `cancel` beendet
/// den Bau mit `cancelled: Schritt n (key): …`.
pub fn check_compound_body(
    recipe: CompoundRecipe,
    props: BodyProps,
    params: Vec<u8>,
    cancel: Option<&AtomicBool>,
) -> Result<(String, NewPluginBody), String> {
    check_params_and_props(&props, &params)?;
    let recipe = NewRecipe::Compound(compound_from_wit(recipe)?);
    probed_body(recipe, props, params, cancel)
}

/// Prüft einen Körper beim Schreiben wie beim Rechnen: `params` (`params-too-large`), Name,
/// Ordner und Bemerkung, dann die Anleitung, zur Probe gebaut (Herkunft 0). Liefert den Namen
/// und die Schreibfassung für [`planora_feature::PluginBodyOp`].
pub fn check_body(
    recipe: BodyRecipe,
    props: BodyProps,
    params: Vec<u8>,
) -> Result<(String, NewPluginBody), String> {
    check_params_and_props(&props, &params)?;
    let recipe = recipe_from_wit(recipe)?;
    probed_body(recipe, props, params, None)
}

/// Baut `recipe` zur Probe (Herkunft 0) und liefert Namen und Schreibfassung.
fn probed_body(
    recipe: NewRecipe,
    props: BodyProps,
    params: Vec<u8>,
    cancel: Option<&AtomicBool>,
) -> Result<(String, NewPluginBody), String> {
    // Die Probe (Herkunft 0) reist mit dem Körper: Prüfung beim Anlegen und Neuberechnung
    // übernehmen sie, statt die Anleitung noch zweimal zu bauen.
    let probe = probe_recipe(&recipe, cancel).map_err(refusal)?;
    Ok((
        props.name,
        NewPluginBody {
            recipe,
            color: props.color,
            folder: props.folder,
            note: props.note,
            params: params.into(),
            probe: Some(probe),
        },
    ))
}

fn tuple(v: DVec3) -> (f64, f64, f64) {
    (v.x, v.y, v.z)
}

/// Die Angaben für `bodies.own` zum Plug-in-Körper `creator`: Name, Besitzer, Hülle und Volumen
/// ([`Document::creator_extent`]). `None`, wenn es kein Plug-in-Körper ist oder keiner seiner
/// Körper sichtbar ist.
pub fn body_info(doc: &Document, creator: FeatureId) -> Option<BodyInfo> {
    let body = doc.plugin_body(creator)?;
    let extent = doc.creator_extent(creator)?;
    Some(BodyInfo {
        id: creator.0,
        name: doc.feature(creator)?.name.clone(),
        owner: Some(body.owner.clone()),
        min: tuple(extent.min),
        max: tuple(extent.max),
        volume: extent.volume,
    })
}

/// Gibt die „Bearbeiten“-Wünsche des aktiven Tabs ([`crate::state::AppState::plugin_edit_requests`])
/// an die Besitzer der Körper: je Kennung `on-edit-body(body, params)` mit den gespeicherten
/// Werten. Läuft der Besitzer nicht (nicht installiert, aus, ausgefallen, lädt), steht eine
/// Warnung in der Statuszeile („Bearbeiten geht erst wieder mit dem Plug-in“) und nichts
/// ändert sich. Was das Plug-in dabei schreibt, wird gleich danach übernommen.
pub fn deliver_edits(ws: &mut crate::workspace::Workspace) {
    let ids = std::mem::take(&mut ws.active_tab_mut().state.plugin_edit_requests);
    for id in ids {
        let Some(body) = ws.active_tab().state.document.plugin_body(id) else {
            continue;
        };
        let (owner, owner_name, params) = (
            body.owner.clone(),
            body.owner_name.clone(),
            body.params.to_vec(),
        );
        crate::plugin_document::publish(ws);
        // Fenster zum Anlegen zeigten den Stand am Ende des Verlaufs.
        ws.active_tab_mut().close_create_windows();
        if ws.plugins.host.edit_body(&owner, id.0, params) {
            // Was das Plug-in dabei öffnet (Dialog), kommt erst mit dem nächsten Abholen:
            // bis dahin bleibt das Bearbeiten offen.
            let tab = ws.active_tab().id;
            ws.plugins.document.edits_unpolled.insert(tab);
        } else {
            // Der Name des Plug-ins, wenn es noch installiert ist, sonst der gespeicherte.
            let name = match ws.plugins.plugin_name(&owner) {
                n if n == owner => owner_name,
                n => n,
            };
            ws.plugins
                .warn(&owner, tr!("plugin-body-owner-missing", name = name));
            // Niemand bearbeitet: Der Marker kehrt gleich zurück (Spec §4.10).
            ws.active_tab_mut().state.end_edit_of(id);
        }
        crate::plugin_document::apply_commits(ws);
    }
    settle_edits(ws);
}

/// Beendet das Bearbeiten eines Plug-in-Körpers (Markersprung, Spec §4.10, Ruling F2), sobald
/// sein Besitzer nichts mehr offen hat: keinen Schritt (auch keinen langen), kein Werkzeug auf
/// seiner Fläche und keinen Dialog. Ein Tab, der nicht mehr aktiv ist, beendet es auch (seine
/// langen Schritte und Werkzeuge enden dort ohnehin). Solange der Host die Ereignisse nach
/// `on-edit-body` noch nicht abgeholt hat, bleibt es offen ([`PluginDocument::edits_unpolled`]).
/// Ein Ergebnis (`commit`) beendet es schon in [`crate::plugin_document::apply_commits`].
///
/// [`PluginDocument::edits_unpolled`]: crate::plugin_document::PluginDocument
pub fn settle_edits(ws: &mut crate::workspace::Workspace) {
    let active = ws.active_tab().id;
    for i in 0..ws.tabs.len() {
        let tab = &ws.tabs[i];
        let Some(e) = tab.state.edit_marker else {
            continue;
        };
        let Some(owner) = tab.edit_owner() else {
            continue;
        };
        if tab.state.plugin_edit_requests.contains(&e.step) {
            continue;
        }
        let id = tab.id;
        let open = id == active
            && (ws.plugins.document.edits_unpolled.contains(&id)
                || ws.plugins.document.has_open_step(&owner, id)
                || ws.plugins.document.canvas.tool_running(id, &owner)
                || ws.plugins.dialogs.iter().any(|d| d.plugin == owner));
        if !open {
            ws.tabs[i].state.end_edit_marker();
        }
    }
}

/// Bricht ein offenes Bearbeiten eines Plug-in-Körpers im aktiven Tab ab (Strg+Z, Restpunkte-
/// Regel): Der Marker kehrt zurück, die Dialoge des Besitzers schließen, und der Besitzer
/// bekommt für jeden `cancel`, wie beim Knopf „Abbrechen“. `true`, wenn eines offen war.
pub fn cancel_edit(ws: &mut crate::workspace::Workspace) -> bool {
    let tab = ws.active_tab_mut();
    let Some(owner) = tab.edit_owner() else {
        return false;
    };
    tab.state.end_edit_marker();
    let ids: Vec<String> = ws
        .plugins
        .dialogs
        .iter()
        .filter(|d| d.plugin == owner)
        .map(|d| d.spec.id.clone())
        .collect();
    ws.plugins.dialogs.retain(|d| d.plugin != owner);
    for id in ids {
        ws.plugins.host.dialog_event(
            &owner,
            &id,
            planora_plugin_host::runtime::DialogEvent::Cancel,
        );
    }
    true
}

/// Nach dem Abholen der Ereignisse des Hosts ([`crate::plugins::show`]): Was ein Plug-in nach
/// `on-edit-body` geöffnet hat, ist jetzt bekannt; ohne Offenes endet das Bearbeiten.
pub fn after_poll(ws: &mut crate::workspace::Workspace) {
    ws.plugins.document.edits_unpolled.clear();
    settle_edits(ws);
}
