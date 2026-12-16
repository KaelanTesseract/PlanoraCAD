//! Drehen eines ganzen Profils (Außenschleife und Löcher) um eine Achse mit Start- und
//! Öffnungswinkel. Anders als [`crate::revolve`] muss das Profil keine Kante auf der Achse haben:
//! Ringe (Profil neben der Achse), Profile mit einer Ecke oder Kante auf der Achse und
//! Teilwinkel mit zwei ebenen Stirnflächen.
//!
//! Darstellung: je Profilsegment eine Seitenfläche (Ebene, Zylinder, Kegel, Kugel oder Torus wie
//! in `revolve`), Parallelkreise bzw. Kreisbögen nur an Punkten neben der Achse. Bei voller
//! Drehung ist jedes Band geschlossen und hat eine Naht als Meridiankante (wie `revolve` und der
//! STEP-Import), bei Teilwinkel hat jede Seitenfläche zwei Meridiankanten (bei `start` und
//! `start + sweep`), die sie mit den Stirnflächen „Anfang“ und „Ende“ teilt. Ein Profil aus einem
//! einzigen Kreis wird eine Torusfläche mit zwei Nähten wie `make_torus`; ein Loch wird bei
//! voller Drehung ein eingeschlossener Hohlraum (eigene Schale).

use crate::error::KernelError;
use crate::geometry::{Curve, Surface, UvRect};
use crate::ids::Id;
use crate::profile::{
    Profile, ProfileLoop, Segment, check_hole_layout, check_loop_input, check_self_intersection,
    segment_end,
};
use crate::revolve::{
    Curved, SegmentSurface, add_planar_face, nurbs_curved, outward_same_sense, prepare_rz, revolve,
    segment_surface,
};
use crate::revolve_chain::{AxisMap, SIDE_CHECK_STEPS_PER_TURN, revolve_chain};
use crate::topology::{Edge, Face, FaceTag, HalfEdge, Loop, Solid, Vertex, connected_shells};
use crate::validate::validate;
use planora_i18n::tr;
use planora_math::{DVec2, DVec3, Frame, TAU, Tolerance};

/// Das ganze Profil (Außenschleife und Löcher) in der (r, z)-Halbebene (r ≥ 0) und das
/// Achssystem (z = Achse von `pa` nach `pb`, x = Seite des Profils, y = z × x) für das Drehen um
/// die Strecke `pa`–`pb` der Ebene `frame`. Dieselbe Abbildung wie [`crate::revolve_chain`],
/// aber ohne Pflicht zu einer Kante auf der Achse und mit Löchern.
///
/// Fehler: `RevolveAxisZero` (Achse nicht endlich oder höchstens `tol` lang),
/// `RevolveBothSides` (Profil kreuzt die Achse), `InvalidCurve` (Freiformkurve nicht umrechenbar).
pub fn axis_profile(
    profile: &Profile,
    pa: DVec2,
    pb: DVec2,
    frame: &Frame,
    tol: f64,
) -> Result<(Profile, Frame), KernelError> {
    let mut map = AxisMap::new(pa, pb, tol)?;
    let loops = || std::iter::once(&profile.outer).chain(profile.holes.iter());
    map.choose_side(
        loops().flat_map(|lp| lp.sample(SIDE_CHECK_STEPS_PER_TURN)),
        tol,
    )?;
    let map_loop = |lp: &ProfileLoop| -> Result<ProfileLoop, KernelError> {
        let mut at = lp.start;
        let mut segments = Vec::with_capacity(lp.segments.len());
        for seg in &lp.segments {
            let end = segment_end(at, seg);
            segments.push(map.map_segment(seg, end)?);
            at = end;
        }
        Ok(ProfileLoop {
            start: map.to_rz(lp.start),
            segments,
        })
    };
    let outer = map_loop(&profile.outer)?;
    let holes = profile
        .holes
        .iter()
        .map(map_loop)
        .collect::<Result<Vec<_>, _>>()?;
    Ok((Profile { outer, holes }, map.frame(frame)))
}

/// Dreht `profile` (in der Ebene `frame`) um die Strecke `pa`–`pb` von `start` um `sweep`
/// (Bogenmaß, Rechtsdrehung um die Achsrichtung `pa` → `pb`). Einstieg für Feature und Plug-ins.
///
/// Wo der alte Weg ging (volle Drehung, `start == 0`, kein Loch, genau eine Linie auf der Achse:
/// [`crate::revolve_chain`] gelingt), entsteht der Körper wie bisher über [`crate::revolve`]
/// (bitgleich, alte Dokumente bleiben gleich). Meldet `revolve_chain` `RevolveHole` oder
/// `RevolveNoAxisEdge`, geht es über [`axis_profile`] und [`revolve_sweep`] weiter; jeder andere
/// Fehler des alten Wegs wird unverändert zurückgegeben. Alle übrigen Fälle (Teilwinkel,
/// Startwinkel) nehmen gleich den neuen Weg.
pub fn revolve_about_line(
    profile: &Profile,
    pa: DVec2,
    pb: DVec2,
    frame: &Frame,
    start: f64,
    sweep: f64,
    tol: &Tolerance,
) -> Result<Solid, KernelError> {
    if start == 0.0 && sweep <= TAU && is_full(sweep, tol) {
        match revolve_chain(profile, pa, pb, frame, tol.linear) {
            Ok((chain, axis_frame)) => return revolve(&chain, &axis_frame, tol),
            Err(KernelError::RevolveHole | KernelError::RevolveNoAxisEdge) => {}
            Err(e) => return Err(e),
        }
    }
    let (rz, axis_frame) = axis_profile(profile, pa, pb, frame, tol.linear)?;
    revolve_sweep(&rz, &axis_frame, start, sweep, tol)
}

/// Gilt `sweep` als volle Drehung? (nahtlose Bänder, keine Stirnflächen)
fn is_full(sweep: f64, tol: &Tolerance) -> bool {
    sweep >= TAU - tol.angular
}

/// `frame` um seine z-Achse um `angle` gedreht (Rechtsdrehung).
fn rotated(frame: &Frame, angle: f64) -> Frame {
    let (sin, cos) = angle.sin_cos();
    Frame {
        origin: frame.origin,
        x: frame.x * cos + frame.y * sin,
        y: frame.y * cos - frame.x * sin,
        z: frame.z,
    }
}

/// Punkt (r, z) im Achssystem `frame` (Lage bei u = 0).
fn to3(frame: &Frame, p: DVec2) -> DVec3 {
    frame.origin + frame.x * p.x + frame.z * p.y
}

/// Ebene einer Stirnfläche durch die Achse in der Lage `frame` (u = 0): Achsen x und z, die
/// natürliche Normale ist x × z = −y (zeigt gegen die Drehrichtung).
fn cap_plane(frame: &Frame) -> Surface {
    Surface::Plane {
        frame: Frame {
            origin: frame.origin,
            x: frame.x,
            y: frame.z,
            z: frame.x.cross(frame.z),
        },
    }
}

/// Halbkanten einer Profilschleife in den beiden Stirnflächen, in Laufrichtung der orientierten
/// Schleife (bei voller Drehung leer).
struct CapEdges {
    start: Vec<HalfEdge>,
    end: Vec<HalfEdge>,
}

/// Dreht das Profil `profile` in der (r, z)-Halbebene (x = r ≥ 0, y = z) um die z-Achse von
/// `frame`: von `start` (Bogenmaß, Rechtsdrehung um `frame.z`, gemessen ab `frame.x`) um `sweep`
/// ∈ (0, TAU]. `sweep ≥ TAU − tol.angular` gilt als volle Drehung: nahtlose Bänder, keine
/// Stirnflächen. Sonst zwei ebene Stirnflächen „Anfang“ und „Ende“.
///
/// Seitenflächen heißen „Fläche n“, gezählt über die Segmente in Schleifenreihenfolge (erst die
/// Außenschleife, dann die Löcher, jeweils in der Eingabereihenfolge; Segmente auf der Achse
/// zählen mit, ergeben aber keine Fläche).
///
/// Fehler: `RevolveAngle` für einen Winkel außerhalb (0, TAU] oder nicht endlich (auch für
/// `sweep ≤ tol.angular` und nicht endliches `start`, weil daraus entartete Bögen entstünden),
/// `ProfileCrossesAxis`, wenn das Profil links der Achse (r < 0) liegt, sonst die Fehler der
/// Profilprüfung wie beim Extrudieren und der Freiform-Vorbereitung wie in `revolve`. Als
/// Sicherheitsnetz wird jeder Körper, der `validate` nicht besteht, benannt abgelehnt
/// (`UnsupportedSegment`).
///
/// Löcher bekommen eigene Seitenflächen; bei Teilwinkel sind sie Löcher der Stirnflächen, bei
/// voller Drehung eingeschlossene Hohlräume (je eine eigene Schale). Freiformsegmente werden zu
/// exakten rationalen Drehflächen; ihre Enden auf der Achse rasten dort ein (Pol).
// Die negierten Vergleiche lehnen absichtlich auch NaN ab.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub fn revolve_sweep(
    profile: &Profile,
    frame: &Frame,
    start: f64,
    sweep: f64,
    tol: &Tolerance,
) -> Result<Solid, KernelError> {
    if !(start.is_finite() && sweep.is_finite() && sweep > tol.angular && sweep <= TAU) {
        return Err(KernelError::RevolveAngle);
    }
    if !frame.is_orthonormal(tol.linear) {
        return Err(KernelError::InvalidFrame);
    }
    let loops = || std::iter::once(&profile.outer).chain(profile.holes.iter());
    // Erst prüfen, dann orientieren: `try_oriented()` tastet die Bögen ab.
    for lp in loops() {
        check_loop_input(lp, tol)?;
        if !lp.is_closed(tol) {
            return Err(KernelError::ProfileNotClosed);
        }
        if lp
            .sample(SIDE_CHECK_STEPS_PER_TURN)
            .iter()
            .any(|p| !(p.x >= -tol.linear))
        {
            return Err(KernelError::ProfileCrossesAxis);
        }
    }
    check_self_intersection(profile, tol)?;
    check_hole_layout(profile, tol)?;
    // Welche Schleifen dreht `try_oriented()` um? Nötig, um die Flächennummern auf die
    // eingegebene Reihenfolge zurückzurechnen (gleiche Bedingungen wie in `Profile::try_oriented`).
    let reversed: Vec<bool> = std::iter::once(profile.outer.signed_area() < 0.0)
        .chain(profile.holes.iter().map(|h| h.signed_area() > 0.0))
        .collect();
    let oriented = profile.try_oriented()?;
    let oriented_loops: Vec<&ProfileLoop> = std::iter::once(&oriented.outer)
        .chain(oriented.holes.iter())
        .collect();
    for lp in &oriented_loops {
        let area = lp.signed_area();
        if !(area.is_finite() && area.abs() > 1e-12) {
            return Err(KernelError::ZeroAreaProfile);
        }
    }

    let full = is_full(sweep, tol);
    let f0 = rotated(frame, start);
    let f1 = rotated(frame, start + sweep);
    let mut solid = Solid::new();
    let mut first_number = 0;
    let mut caps = Vec::with_capacity(oriented_loops.len());
    for (lp, &rev) in oriented_loops.iter().zip(&reversed) {
        let sweeper = Sweeper {
            f0: &f0,
            f1: &f1,
            sweep,
            full,
            tol,
        };
        caps.push(sweeper.add_loop(&mut solid, lp, rev, first_number)?);
        first_number += lp.segments.len();
    }

    if !full {
        let as_loop = |edges: &[HalfEdge]| Loop {
            half_edges: edges.to_vec(),
        };
        // Anfang: natürliche Normale −y bei `start` zeigt nach außen; die Schleifen laufen wie
        // das orientierte Profil (außen gegen den Uhrzeigersinn, Löcher im Uhrzeigersinn).
        solid.add_face(Face {
            surface: cap_plane(&f0),
            same_sense: true,
            outer: as_loop(&caps[0].start),
            inner: caps[1..].iter().map(|c| as_loop(&c.start)).collect(),
            patch: None,
            tag: Some(FaceTag {
                origin: 0,
                role: "Anfang".into(),
            }),
        });
        // Ende: natürliche Normale −y bei `start + sweep` zeigt nach innen, also umgekehrt.
        solid.add_face(Face {
            surface: cap_plane(&f1),
            same_sense: false,
            outer: as_loop(&caps[0].end).reversed(),
            inner: caps[1..]
                .iter()
                .map(|c| as_loop(&c.end).reversed())
                .collect(),
            patch: None,
            tag: Some(FaceTag {
                origin: 0,
                role: "Ende".into(),
            }),
        });
    }

    // Schalen aus dem Zusammenhang: bei voller Drehung ist jedes Loch ein eigener Hohlraum.
    solid.shells = connected_shells(&solid);
    // Sicherheitsnetz: Ein Körper, der die Prüfung nicht besteht, verlässt den Kernel nicht.
    if validate(&solid).is_err() {
        return Err(KernelError::UnsupportedSegment(tr!(
            "kernel-revolve-sweep-invalid"
        )));
    }
    Ok(solid)
}

/// Gemeinsame Werte beim Aufbau der Seitenflächen einer Schleife.
struct Sweeper<'a> {
    /// Achssystem in der Lage `start` bzw. `start + sweep`.
    f0: &'a Frame,
    f1: &'a Frame,
    sweep: f64,
    full: bool,
    tol: &'a Tolerance,
}

impl Sweeper<'_> {
    /// Ecken, Parallelkreise bzw. -bögen und Seitenflächen einer orientierten Schleife (das
    /// Material liegt links der Laufrichtung). `reversed`: die Schleife war in der Eingabe
    /// andersherum (für die Flächennummern), `first_number`: Segmente der Schleifen davor.
    // Die negierten Vergleiche lehnen absichtlich auch NaN ab.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    fn add_loop(
        &self,
        solid: &mut Solid,
        lp: &ProfileLoop,
        reversed: bool,
        first_number: usize,
    ) -> Result<CapEdges, KernelError> {
        let (f0, f1, tol) = (self.f0, self.f1, self.tol);
        let m = lp.segments.len();
        // Kreisprofil (ein einziger Vollkreis): Torusfläche mit zwei Nähten wie `make_torus`.
        if let [Segment::Arc { center, sweep }] = lp.segments.as_slice()
            && sweep.abs() >= TAU - tol.angular
        {
            let radius = (lp.start - *center).length();
            return self.add_circle_loop(solid, *center, radius, *sweep > 0.0, first_number);
        }
        let span = if self.full { TAU } else { self.sweep };
        let raw = lp.chain_points();
        // Punkte auf der Achse genau auf r = 0 legen (dort Pol bzw. Kegelspitze).
        let on_axis: Vec<bool> = raw[..m].iter().map(|p| p.x <= tol.linear).collect();
        let pts: Vec<DVec2> = (0..m)
            .map(|i| {
                if on_axis[i] {
                    DVec2::new(0.0, raw[i].y)
                } else {
                    raw[i]
                }
            })
            .collect();
        let v0: Vec<Id<Vertex>> = pts.iter().map(|&p| solid.add_vertex(to3(f0, p))).collect();
        let v1: Vec<Id<Vertex>> = (0..m)
            .map(|i| {
                if self.full || on_axis[i] {
                    v0[i]
                } else {
                    solid.add_vertex(to3(f1, pts[i]))
                }
            })
            .collect();
        // Parallelkreise (voll) bzw. Kreisbögen von `start` bis `start + sweep` neben der Achse.
        let parallels: Vec<Option<Id<Edge>>> = (0..m)
            .map(|i| {
                (!on_axis[i]).then(|| {
                    let p = pts[i];
                    let circle_frame = Frame {
                        origin: f0.origin + f0.z * p.y,
                        ..*f0
                    };
                    solid.add_edge(
                        Curve::Circle {
                            frame: circle_frame,
                            radius: p.x,
                        },
                        0.0,
                        span,
                        v0[i],
                        v1[i],
                    )
                })
            })
            .collect();

        let mut cap = CapEdges {
            start: Vec::with_capacity(m),
            end: Vec::with_capacity(m),
        };
        for i in 0..m {
            let j = (i + 1) % m;
            let (p, q) = (pts[i], pts[j]);
            let seg = &lp.segments[i];
            let tag = Some(FaceTag {
                origin: 0,
                role: format!(
                    "Fläche {}",
                    first_number + if reversed { m - i } else { i + 1 }
                ),
            });
            let ends = Ends {
                v0: (v0[i], v0[j]),
                v1: (v1[i], v1[j]),
                par: (parallels[i], parallels[j]),
            };

            // Segment auf der Achse: keine Fläche, bei Teilwinkel eine gemeinsame Kante beider
            // Stirnflächen.
            if matches!(seg, Segment::Line { .. }) && on_axis[i] && on_axis[j] {
                if !self.full {
                    let len = (q - p).length();
                    if !(len > tol.linear) {
                        return Err(KernelError::DegenerateSegment);
                    }
                    let e = solid.add_edge(
                        Curve::Line {
                            origin: to3(f0, p),
                            dir: (to3(f0, q) - to3(f0, p)) / len,
                        },
                        0.0,
                        len,
                        v0[i],
                        v0[j],
                    );
                    cap.start.push(forward(e));
                    cap.end.push(forward(e));
                }
                continue;
            }

            // Freiformsegment: Enden auf der Achse einrasten (Pol), im Inneren echt neben der
            // Achse (wie `revolve`). Eine geschlossene Kurve als ganze Schleife (etwa eine
            // Vollellipse) wird ein in v geschlossenes Band wie der Torus.
            let whole_loop = m == 1;
            let prepared = match seg {
                Segment::Nurbs { curve } => {
                    Some(prepare_rz(curve, on_axis[i], on_axis[j], whole_loop, tol)?)
                }
                _ => None,
            };
            let surface_at = |f: &Frame| match &prepared {
                Some(rz) => Ok(SegmentSurface::Curved(Box::new(nurbs_curved(
                    rz, f, span, whole_loop,
                )?))),
                None => segment_surface(seg, p, q, f, None, tol),
            };
            match surface_at(f0)? {
                SegmentSurface::Planar if self.full => {
                    add_planar_face(solid, f0, &[parallels[i], parallels[j]], 0, p, q, tag);
                }
                SegmentSurface::Planar => {
                    let (s, e) = self.add_sector(solid, p, q, &ends, tag);
                    cap.start.push(forward(s));
                    cap.end.push(forward(e));
                }
                SegmentSurface::Curved(curved) => {
                    let end_meridian = if self.full {
                        None
                    } else {
                        match surface_at(f1)? {
                            SegmentSurface::Curved(c) => Some((c.meridian, c.t0, c.t1)),
                            SegmentSurface::Planar => return Err(KernelError::DegenerateSegment),
                        }
                    };
                    let (s, e) = self.add_band(solid, *curved, end_meridian, &ends, tag);
                    if let (Some(s), Some(e)) = (s, e) {
                        cap.start.push(forward(s));
                        cap.end.push(forward(e));
                    }
                }
            }
        }
        Ok(cap)
    }

    /// Kreisprofil (Mitte `center` neben der Achse, Radius `radius`, `ccw`: gegen den
    /// Uhrzeigersinn, also Außenschleife; `first_number`: Segmente der Schleifen davor) → Torus
    /// bzw. Torusstück. Wie `make_torus`, unabhängig
    /// vom Anfangspunkt des Kreises: eine Ecke am äußeren Parallelkreis (v = 0), Meridiankreis bei
    /// u = 0 und äußerer Parallelkreis als Nähte. Bei Teilwinkel ein zweiter Meridiankreis bei
    /// `start + sweep`; die Meridiankreise sind die Ränder der beiden Kreisscheiben. Berührt der
    /// Kreis die Achse bis auf `tol.linear`, rastet er ein (Horntorus, minor = major).
    // Die negierten Vergleiche lehnen absichtlich auch NaN ab.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    fn add_circle_loop(
        &self,
        solid: &mut Solid,
        center: DVec2,
        radius: f64,
        ccw: bool,
        first_number: usize,
    ) -> Result<CapEdges, KernelError> {
        let (f0, f1, tol) = (self.f0, self.f1, self.tol);
        let gap = center.x - radius;
        if !(radius > tol.linear) {
            return Err(KernelError::DegenerateSegment);
        }
        if !(gap >= -tol.linear) {
            return Err(KernelError::ProfileCrossesAxis);
        }
        let minor = if gap <= tol.linear { center.x } else { radius };
        let span = if self.full { TAU } else { self.sweep };
        let outer = DVec2::new(center.x + minor, center.y);
        let v0 = solid.add_vertex(to3(f0, outer));
        let v1 = if self.full {
            v0
        } else {
            solid.add_vertex(to3(f1, outer))
        };
        // Meridiankreis in der Lage `f`: Punkt(t) = Torus(u = 0 in `f`, v = t).
        let mut meridian = |f: &Frame, v: Id<Vertex>| {
            solid.add_edge(
                Curve::Circle {
                    frame: Frame {
                        origin: to3(f, center),
                        x: f.x,
                        y: f.z,
                        z: f.x.cross(f.z),
                    },
                    radius: minor,
                },
                0.0,
                TAU,
                v,
                v,
            )
        };
        let start_edge = meridian(f0, v0);
        let end_edge = if self.full {
            start_edge
        } else {
            meridian(f1, v1)
        };
        let shifted = Frame {
            origin: f0.origin + f0.z * center.y,
            ..*f0
        };
        // Äußerer Parallelkreis bzw. -bogen bei v = 0: Punkt(t) = Torus(u = t, v = 0).
        let parallel = solid.add_edge(
            Curve::Circle {
                frame: shifted,
                radius: center.x + minor,
            },
            0.0,
            span,
            v0,
            v1,
        );
        // Kanonische Schleife wie `make_torus`: unten vorwärts, Ende nach +v, oben rückwärts,
        // Anfang nach −v. Die natürliche Normale zeigt aus dem Rohr heraus: für die
        // Außenschleife nach außen, für ein Loch umgekehrt.
        let he = |edge: Id<Edge>, forward: bool| HalfEdge { edge, forward };
        let mut outer_loop = Loop {
            half_edges: vec![
                he(parallel, true),
                he(end_edge, true),
                he(parallel, false),
                he(start_edge, false),
            ],
        };
        if !ccw {
            outer_loop = outer_loop.reversed();
        }
        solid.add_face(Face {
            surface: Surface::Torus {
                frame: shifted,
                major: center.x,
                minor,
            },
            same_sense: ccw,
            outer: outer_loop,
            inner: vec![],
            patch: Some(UvRect {
                u0: 0.0,
                u1: span,
                v0: 0.0,
                v1: TAU,
            }),
            tag: Some(FaceTag {
                origin: 0,
                role: format!("Fläche {}", first_number + 1),
            }),
        });
        // Die Meridiankreise laufen in der Stirnebene (Achsen x, z) gegen den Uhrzeigersinn.
        Ok(if self.full {
            CapEdges {
                start: vec![],
                end: vec![],
            }
        } else {
            CapEdges {
                start: vec![he(start_edge, ccw)],
                end: vec![he(end_edge, ccw)],
            }
        })
    }

    /// Gekrümmte Seitenfläche eines Segments. Voll: geschlossenes Band mit einer Naht; sonst mit
    /// Meridiankanten bei `start` (`curved.meridian`) und `start + sweep` (`end_meridian`).
    /// Gibt die beiden Meridiankanten für die Stirnflächen zurück (voll: keine).
    fn add_band(
        &self,
        solid: &mut Solid,
        curved: Curved,
        end_meridian: Option<(Curve, f64, f64)>,
        ends: &Ends,
        tag: Option<FaceTag>,
    ) -> (Option<Id<Edge>>, Option<Id<Edge>>) {
        // Welche Kreise liegen am unteren / oberen Ende des v-Bereichs?
        let along_v = curved.v_end > curved.v_start;
        let (lo, hi) = if along_v {
            (ends.par.0, ends.par.1)
        } else {
            (ends.par.1, ends.par.0)
        };
        let span = if self.full { TAU } else { self.sweep };
        // Nach außen = rechts der Laufrichtung (das Material liegt links).
        let same_sense = outward_same_sense(&curved, self.f0, 0.5 * span);
        let start_edge =
            solid.add_edge(curved.meridian, curved.t0, curved.t1, ends.v0.0, ends.v0.1);
        // Bei voller Drehung ist die Meridiankante zugleich die Naht am Ende.
        let end_edge = match end_meridian {
            Some((c, t0, t1)) => solid.add_edge(c, t0, t1, ends.v1.0, ends.v1.1),
            None => start_edge,
        };

        // Kanonische Schleife (gegen den Uhrzeigersinn im (u, v)-Rechteck, also um die
        // natürliche Normale): unten Kreis vorwärts, rechts Ende nach +v, oben Kreis rückwärts,
        // links Anfang nach −v.
        let mut half_edges = Vec::with_capacity(4);
        if let Some(e) = lo {
            half_edges.push(HalfEdge {
                edge: e,
                forward: true,
            });
        }
        half_edges.push(HalfEdge {
            edge: end_edge,
            forward: along_v,
        });
        if let Some(e) = hi {
            half_edges.push(HalfEdge {
                edge: e,
                forward: false,
            });
        }
        half_edges.push(HalfEdge {
            edge: start_edge,
            forward: !along_v,
        });
        let mut outer = Loop { half_edges };
        if !same_sense {
            outer = outer.reversed();
        }
        solid.add_face(Face {
            surface: curved.surface,
            same_sense,
            outer,
            inner: vec![],
            patch: Some(UvRect {
                u0: 0.0,
                u1: span,
                v0: curved.v_start.min(curved.v_end),
                v1: curved.v_start.max(curved.v_end),
            }),
            tag,
        });
        if self.full {
            (None, None)
        } else {
            (Some(start_edge), Some(end_edge))
        }
    }

    /// Ebene Seitenfläche eines Segments senkrecht zur Achse bei Teilwinkel: Kreisringsektor
    /// (bzw. Kreissektor, wenn ein Ende auf der Achse liegt) zwischen den Meridiankanten bei
    /// `start` und `start + sweep`. Gibt die beiden Meridiankanten zurück.
    fn add_sector(
        &self,
        solid: &mut Solid,
        p: DVec2,
        q: DVec2,
        ends: &Ends,
        tag: Option<FaceTag>,
    ) -> (Id<Edge>, Id<Edge>) {
        let (f0, f1) = (self.f0, self.f1);
        let len = (q - p).length();
        let mut meridian = |f: &Frame, a: Id<Vertex>, b: Id<Vertex>| {
            solid.add_edge(
                Curve::Line {
                    origin: to3(f, p),
                    dir: (to3(f, q) - to3(f, p)) / len,
                },
                0.0,
                len,
                a,
                b,
            )
        };
        let start_edge = meridian(f0, ends.v0.0, ends.v0.1);
        let end_edge = meridian(f1, ends.v1.0, ends.v1.1);
        // Gegen den Uhrzeigersinn um +z: äußerer Bogen vorwärts, Ende nach innen, innerer Bogen
        // rückwärts, Anfang nach außen. Läuft das Segment nach außen (q.x > p.x), ist q außen.
        let outward = q.x > p.x;
        let (big, small) = if outward {
            (ends.par.1, ends.par.0)
        } else {
            (ends.par.0, ends.par.1)
        };
        let mut half_edges = Vec::with_capacity(4);
        if let Some(e) = big {
            half_edges.push(HalfEdge {
                edge: e,
                forward: true,
            });
        }
        half_edges.push(HalfEdge {
            edge: end_edge,
            forward: !outward,
        });
        if let Some(e) = small {
            half_edges.push(HalfEdge {
                edge: e,
                forward: false,
            });
        }
        half_edges.push(HalfEdge {
            edge: start_edge,
            forward: outward,
        });
        let mut outer = Loop { half_edges };
        // Läuft das Segment nach außen, zeigt die Außennormale nach −z (wie `add_planar_face`).
        let same_sense = !outward;
        if !same_sense {
            outer = outer.reversed();
        }
        solid.add_face(Face {
            surface: Surface::Plane {
                frame: Frame {
                    origin: f0.origin + f0.z * p.y,
                    ..*f0
                },
            },
            same_sense,
            outer,
            inner: vec![],
            patch: None,
            tag,
        });
        (start_edge, end_edge)
    }
}

/// Halbkante in Kantenrichtung.
fn forward(edge: Id<Edge>) -> HalfEdge {
    HalfEdge {
        edge,
        forward: true,
    }
}

/// Ecken und Kreise an Anfang (`.0`) und Ende (`.1`) eines Segments.
struct Ends {
    /// Ecken bei `start`.
    v0: (Id<Vertex>, Id<Vertex>),
    /// Ecken bei `start + sweep` (auf der Achse und bei voller Drehung dieselben wie `v0`).
    v1: (Id<Vertex>, Id<Vertex>),
    /// Parallelkreise bzw. -bögen (keiner auf der Achse).
    par: (Option<Id<Edge>>, Option<Id<Edge>>),
}
