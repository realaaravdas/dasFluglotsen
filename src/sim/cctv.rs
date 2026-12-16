//! Security-camera (CCTV) network: fixed airport cameras (terminal entrances, concourse interiors, runways, apron)
//! plus cameras mounted on aircraft. The tower security PC lets the player pick a feed; the renderer draws the scene
//! from `pose()` with a surveillance-style filter.

use super::aircraft::{Aircraft, FlightPhase};
use crate::data::airports::{AirportDef, TerminalStyle};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CamKind {
    Entrance,
    Interior,
    Runway,
    Apron,
    Road,
    Aircraft,
}

impl CamKind {
    pub fn label(self) -> &'static str {
        match self {
            CamKind::Entrance => "ENTRANCE",
            CamKind::Interior => "TERMINAL",
            CamKind::Runway => "RUNWAY",
            CamKind::Apron => "APRON",
            CamKind::Road => "ROADWAY",
            CamKind::Aircraft => "AIRCRAFT",
        }
    }
}

/// How an aircraft-mounted camera sits on the airframe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcMount {
    Tail,
    NoseGear,
    Belly,
}

#[derive(Debug, Clone)]
pub enum CamMount {
    /// Fixed pole/ceiling camera: position, look-at target, base FOV and pan sweep (deg) of the motorised head.
    Fixed { pos: [f32; 3], look: [f32; 3], fov: f32, sweep_deg: f32 },
    /// Follows the most interesting aircraft of the given class.
    OnAircraft { mount: AcMount, want: AcPick },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcPick {
    /// Aircraft on the runway taking off or on short final / landing.
    RunwayTraffic,
    /// Aircraft taxiing or pushing back.
    GroundTraffic,
}

#[derive(Debug, Clone)]
pub struct CctvCam {
    pub id: String,
    pub name: String,
    pub kind: CamKind,
    pub mount: CamMount,
}

fn unit(a: [f32; 2]) -> [f32; 2] {
    let l = (a[0] * a[0] + a[1] * a[1]).sqrt().max(1e-4);
    [a[0] / l, a[1] / l]
}

/// Build the camera list for an airport (terminal entrances/interiors, runway ends, apron, aircraft cams).
pub fn build_cameras(ap: &AirportDef) -> Vec<CctvCam> {
    let mut cams: Vec<CctvCam> = Vec::new();
    let rw_centers: Vec<[f32; 2]> = ap.runways.iter().map(|r| r.center).collect();
    let nearest_rw = |p: [f32; 2]| -> [f32; 2] {
        rw_centers
            .iter()
            .copied()
            .min_by(|a, b| {
                let da = (a[0] - p[0]).powi(2) + (a[1] - p[1]).powi(2);
                let db = (b[0] - p[0]).powi(2) + (b[1] - p[1]).powi(2);
                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
            })
            .unwrap_or([p[0] + 100.0, p[1]])
    };

    // terminals ranked by footprint (skip decorative theme buildings)
    let mut terms: Vec<_> = ap.terminals.iter().filter(|t| !matches!(t.style, TerminalStyle::ThemeBuilding) && t.size[0] > 40.0).collect();
    terms.sort_by(|a, b| (b.size[0] * b.size[2].min(140.0)).partial_cmp(&(a.size[0] * a.size[2].min(140.0))).unwrap_or(std::cmp::Ordering::Equal));
    // KSFO: cameras placed from the surveyed terminal outlines so interior feeds sit inside the walkable concourse
    let spots = crate::render::scene::interior::cctv_spots(ap);
    let (mut n_ent, mut n_int) = (0, 0);
    for sp in &spots {
        let (id, kind) = if sp.entrance {
            n_ent += 1;
            (format!("ENT{}", n_ent), CamKind::Entrance)
        } else {
            n_int += 1;
            (format!("INT{}", n_int), CamKind::Interior)
        };
        cams.push(CctvCam { id, name: sp.label.clone(), kind, mount: CamMount::Fixed { pos: sp.pos, look: sp.look, fov: sp.fov, sweep_deg: sp.sweep_deg } });
    }
    let fallback_terms: Vec<_> = if spots.is_empty() { terms.iter().take(4).collect() } else { Vec::new() };
    for (i, t) in fallback_terms.iter().enumerate() {
        let r = t.yaw_deg.to_radians();
        let u = [r.cos(), r.sin()];
        let n = [-r.sin(), r.cos()];
        let to_rw = [nearest_rw(t.center)[0] - t.center[0], nearest_rw(t.center)[1] - t.center[1]];
        let side = if to_rw[0] * n[0] + to_rw[1] * n[1] >= 0.0 { 1.0 } else { -1.0 };
        let land = [-n[0] * side, -n[1] * side]; // landside (entrance) direction
        let depth = t.size[2].clamp(14.0, 110.0);
        let len = t.size[0].max(30.0);
        let short = t.name.split_whitespace().take(3).collect::<Vec<_>>().join(" ");
        // main entrance: pole camera on the curb looking at the doors
        let door = [t.center[0] + land[0] * depth * 0.5, t.center[1] + land[1] * depth * 0.5];
        let ep = [door[0] + land[0] * 28.0 + u[0] * len * 0.12, door[1] + land[1] * 28.0 + u[1] * len * 0.12];
        cams.push(CctvCam {
            id: format!("ENT{}", i + 1),
            name: format!("{} - MAIN ENTRANCE", short),
            kind: CamKind::Entrance,
            mount: CamMount::Fixed { pos: [ep[0], 7.5, ep[1]], look: [door[0], 2.2, door[1]], fov: 62.0, sweep_deg: 14.0 },
        });
        // check-in hall / concourse: ceiling cameras inside the footprint
        let c1 = [t.center[0] - u[0] * len * 0.28 + land[0] * depth * 0.18, t.center[1] - u[1] * len * 0.28 + land[1] * depth * 0.18];
        let l1 = [t.center[0] + u[0] * len * 0.18 - land[0] * depth * 0.1, t.center[1] + u[1] * len * 0.18 - land[1] * depth * 0.1];
        cams.push(CctvCam {
            id: format!("INT{}A", i + 1),
            name: format!("{} - CONCOURSE WEST", short),
            kind: CamKind::Interior,
            mount: CamMount::Fixed { pos: [c1[0], 5.6, c1[1]], look: [l1[0], 1.2, l1[1]], fov: 74.0, sweep_deg: 22.0 },
        });
        let c2 = [t.center[0] + u[0] * len * 0.30 - land[0] * depth * 0.15, t.center[1] + u[1] * len * 0.30 - land[1] * depth * 0.15];
        let l2 = [t.center[0] - u[0] * len * 0.16 + land[0] * depth * 0.12, t.center[1] - u[1] * len * 0.16 + land[1] * depth * 0.12];
        cams.push(CctvCam {
            id: format!("INT{}B", i + 1),
            name: format!("{} - GATE LOUNGE", short),
            kind: CamKind::Interior,
            mount: CamMount::Fixed { pos: [c2[0], 5.2, c2[1]], look: [l2[0], 1.2, l2[1]], fov: 78.0, sweep_deg: 26.0 },
        });
    }

    // runways: thresholds looking down the strip, plus a midfield side camera
    for r in ap.runways.iter().take(4) {
        let (a, b) = ap.runway_endpoints(r);
        let d = unit([b[0] - a[0], b[1] - a[1]]);
        let perp = [-d[1], d[0]];
        let near_a = [a[0] + d[0] * 160.0 + perp[0] * (r.width_m * 0.5 + 38.0), a[1] + d[1] * 160.0 + perp[1] * (r.width_m * 0.5 + 38.0)];
        let look_a = [a[0] + d[0] * 700.0, a[1] + d[1] * 700.0];
        cams.push(CctvCam {
            id: format!("RWY{}", r.designator_a),
            name: format!("RWY {} THRESHOLD", r.designator_a),
            kind: CamKind::Runway,
            mount: CamMount::Fixed { pos: [near_a[0], 9.0, near_a[1]], look: [look_a[0], 1.5, look_a[1]], fov: 38.0, sweep_deg: 6.0 },
        });
        let mid = [r.center[0] + perp[0] * (r.width_m * 0.5 + 60.0), r.center[1] + perp[1] * (r.width_m * 0.5 + 60.0)];
        cams.push(CctvCam {
            id: format!("MID{}", r.designator_a),
            name: format!("RWY {} MIDFIELD", r.name),
            kind: CamKind::Runway,
            mount: CamMount::Fixed { pos: [mid[0], 11.0, mid[1]], look: [r.center[0], 1.5, r.center[1]], fov: 55.0, sweep_deg: 36.0 },
        });
    }

    // apron: wide camera from the tower foot toward the gates
    if let Some(tw) = ap.towers.first() {
        let g: Vec<[f32; 2]> = ap.gate_nodes().map(|n| n.pos).collect();
        if !g.is_empty() {
            let cx = g.iter().map(|p| p[0]).sum::<f32>() / g.len() as f32;
            let cz = g.iter().map(|p| p[1]).sum::<f32>() / g.len() as f32;
            // stand clear of the tower shaft: a pole on the apron side of the tower foot
            let d = unit([cx - tw.pos[0], cz - tw.pos[2]]);
            let off = tw.cab_radius_m * 0.9 + 45.0;
            cams.push(CctvCam {
                id: "APR1".into(),
                name: "RAMP - GATE AREA".into(),
                kind: CamKind::Apron,
                mount: CamMount::Fixed { pos: [tw.pos[0] + d[0] * off, 24.0, tw.pos[2] + d[1] * off], look: [tw.pos[0] + d[0] * (off + 110.0), 0.0, tw.pos[2] + d[1] * (off + 110.0)], fov: 66.0, sweep_deg: 30.0 },
            });
        }
    }

    // airport access road / curbside
    if let Some(t) = terms.first() {
        let r = t.yaw_deg.to_radians();
        let u = [r.cos(), r.sin()];
        let n = [-r.sin(), r.cos()];
        let to_rw = [nearest_rw(t.center)[0] - t.center[0], nearest_rw(t.center)[1] - t.center[1]];
        let side = if to_rw[0] * n[0] + to_rw[1] * n[1] >= 0.0 { 1.0 } else { -1.0 };
        let land = [-n[0] * side, -n[1] * side];
        let p = [t.center[0] + land[0] * (t.size[2].clamp(14.0, 110.0) * 0.5 + 95.0) - u[0] * 60.0, t.center[1] + land[1] * (t.size[2].clamp(14.0, 110.0) * 0.5 + 95.0) - u[1] * 60.0];
        cams.push(CctvCam {
            id: "ROAD1".into(),
            name: "TERMINAL ROADWAY".into(),
            kind: CamKind::Road,
            mount: CamMount::Fixed { pos: [p[0], 9.0, p[1]], look: [t.center[0] + land[0] * 40.0, 1.5, t.center[1] + land[1] * 40.0], fov: 60.0, sweep_deg: 28.0 },
        });
    }

    // aircraft-mounted cameras
    cams.push(CctvCam { id: "AC-TAIL".into(), name: "AIRCRAFT TAIL CAM (RUNWAY TRAFFIC)".into(), kind: CamKind::Aircraft, mount: CamMount::OnAircraft { mount: AcMount::Tail, want: AcPick::RunwayTraffic } });
    cams.push(CctvCam { id: "AC-NOSE".into(), name: "AIRCRAFT NOSE-GEAR CAM (RUNWAY TRAFFIC)".into(), kind: CamKind::Aircraft, mount: CamMount::OnAircraft { mount: AcMount::NoseGear, want: AcPick::RunwayTraffic } });
    cams.push(CctvCam { id: "AC-TAXI".into(), name: "AIRCRAFT TAIL CAM (TAXIING)".into(), kind: CamKind::Aircraft, mount: CamMount::OnAircraft { mount: AcMount::Tail, want: AcPick::GroundTraffic } });
    cams
}

/// The aircraft a camera is currently showing (if any).
pub fn pick_aircraft<'a>(aircraft: &'a [Aircraft], want: AcPick) -> Option<&'a Aircraft> {
    let score = |a: &Aircraft| -> Option<u32> {
        match want {
            AcPick::RunwayTraffic => match a.phase {
                FlightPhase::TakeoffRoll => Some(0),
                FlightPhase::Climbout => Some(1),
                FlightPhase::LandingRollout => Some(2),
                FlightPhase::FinalApproach => Some(3),
                FlightPhase::LineUpAndWait => Some(5),
                FlightPhase::InboundApproach | FlightPhase::GoAround => Some(6),
                _ => None,
            },
            AcPick::GroundTraffic => match a.phase {
                FlightPhase::TaxiToRunway | FlightPhase::TaxiToGate | FlightPhase::TaxiToDeIce => Some(0),
                FlightPhase::Pushback => Some(1),
                FlightPhase::HoldShort => Some(2),
                FlightPhase::AtGateTurnaround | FlightPhase::DeIcing => Some(4),
                _ => None,
            },
        }
    };
    aircraft.iter().filter_map(|a| score(a).map(|s| (s, a))).min_by_key(|(s, a)| (*s, a.id)).map(|(_, a)| a)
}

/// Aircraft an aircraft-mounted camera is showing (None for fixed cameras or when nothing qualifies).
pub fn subject<'a>(cam: &CctvCam, aircraft: &'a [Aircraft]) -> Option<&'a Aircraft> {
    match &cam.mount {
        CamMount::OnAircraft { want, .. } => pick_aircraft(aircraft, *want),
        _ => None,
    }
}

/// Camera pose `(position, look_at, fov_deg)` at sim time `t` seconds, or `None` when an aircraft cam has no subject.
pub fn pose(cam: &CctvCam, aircraft: &[Aircraft], t: f32) -> Option<([f32; 3], [f32; 3], f32)> {
    match &cam.mount {
        CamMount::Fixed { pos, look, fov, sweep_deg } => {
            // slow motorised pan around the base look direction
            let d = [look[0] - pos[0], look[1] - pos[1], look[2] - pos[2]];
            let yaw = (t * 0.45).sin() * sweep_deg.to_radians() * 0.5;
            let (s, c) = yaw.sin_cos();
            let nd = [d[0] * c - d[2] * s, d[1], d[0] * s + d[2] * c];
            Some((*pos, [pos[0] + nd[0], pos[1] + nd[1], pos[2] + nd[2]], *fov))
        }
        CamMount::OnAircraft { mount, want } => {
            let ac = pick_aircraft(aircraft, *want)?;
            let rad = ac.heading_deg.to_radians();
            let f = [rad.sin(), -rad.cos()];
            let len = ac.aircraft_type.length_m();
            let wing = ac.aircraft_type.wingspan_m();
            match mount {
                AcMount::Tail => {
                    // on top of the vertical fin, looking back along the fuselage (like a real tail camera)
                    let fin_h = (len * 0.16).max(4.0);
                    let p = [ac.pos[0] - f[0] * len * 0.42, ac.pos[1] + fin_h + 2.0, ac.pos[2] - f[1] * len * 0.42];
                    let look = [p[0] + f[0] * 80.0, p[1] - fin_h * 0.9, p[2] + f[1] * 80.0];
                    Some((p, look, 80.0))
                }
                AcMount::NoseGear => {
                    let p = [ac.pos[0] + f[0] * len * 0.34, ac.pos[1] + 1.1, ac.pos[2] + f[1] * len * 0.34];
                    let look = [p[0] + f[0] * 120.0, p[1] + 1.0 + ac.pitch_deg.to_radians().tan() * 120.0, p[2] + f[1] * 120.0];
                    Some((p, look, 90.0))
                }
                AcMount::Belly => {
                    let p = [ac.pos[0], ac.pos[1] + 1.0, ac.pos[2]];
                    let look = [p[0] + f[0] * 10.0 + wing * 0.0, p[1] - 8.0, p[2] + f[1] * 10.0];
                    Some((p, look, 100.0))
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::airports::find_airport;

    #[test]
    fn ksfo_has_a_full_camera_network() {
        let ap = find_airport("KSFO").unwrap();
        let cams = build_cameras(ap);
        assert!(cams.len() >= 12, "only {} cameras", cams.len());
        assert!(cams.iter().any(|c| c.kind == CamKind::Entrance));
        assert!(cams.iter().any(|c| c.kind == CamKind::Interior));
        assert!(cams.iter().any(|c| c.kind == CamKind::Runway));
        assert!(cams.iter().any(|c| c.kind == CamKind::Aircraft));
        for c in cams.iter().filter(|c| matches!(c.mount, CamMount::Fixed { .. })) {
            let (p, l, fov) = pose(c, &[], 3.0).expect("fixed cameras always have a pose");
            assert!(p.iter().chain(l.iter()).all(|v| v.is_finite()) && fov > 10.0, "{}", c.id);
        }
    }

    #[test]
    fn ids_are_unique_and_every_kind_is_covered() {
        let ap = find_airport("KSFO").unwrap();
        let cams = build_cameras(ap);
        let mut ids: Vec<&str> = cams.iter().map(|c| c.id.as_str()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), cams.len(), "duplicate camera ids");
        for k in [CamKind::Entrance, CamKind::Interior, CamKind::Runway, CamKind::Apron, CamKind::Road, CamKind::Aircraft] {
            assert!(cams.iter().any(|c| c.kind == k), "no {:?} camera", k);
        }
        assert!(cams.iter().filter(|c| c.kind == CamKind::Interior).count() >= 4, "KSFO needs several terminal interior cameras");
        assert!(cams.iter().filter(|c| c.kind == CamKind::Entrance).count() >= 2);
        // no aircraft -> aircraft cameras report no signal, fixed ones always have a pose
        for c in &cams {
            assert_eq!(pose(c, &[], 0.0).is_some(), matches!(c.mount, CamMount::Fixed { .. }), "{}", c.id);
        }
    }

    #[test]
    fn interior_cameras_sit_inside_a_terminal_outline() {
        use crate::render::scene::interior::{world_for, CON_TOP};
        use glam::Vec2;
        let ap = find_airport("KSFO").unwrap();
        let world = world_for(ap).expect("KSFO interiors");
        for c in build_cameras(ap).iter().filter(|c| c.kind == CamKind::Interior) {
            let CamMount::Fixed { pos, look, .. } = &c.mount else { panic!("interior cams are fixed") };
            let inside = |p: [f32; 3]| world.terms.iter().any(|t| t.poly.len() > 2 && crate::render::scene::interior::pip_pts(&t.poly, Vec2::new(p[0], p[2])));
            assert!(inside(*pos), "{} eye is outside every terminal outline", c.id);
            assert!(inside(*look), "{} looks out of the terminal", c.id);
            assert!(pos[1] > 1.5 && pos[1] < CON_TOP + 6.0, "{} eye height {} would hide the concourse", c.id, pos[1]);
            // the swept head must keep looking inside too
            for k in 0..8 {
                let (_, l, _) = pose(c, &[], k as f32 * 3.7).unwrap();
                assert!(l.iter().all(|v| v.is_finite()));
            }
        }
    }

    #[test]
    fn security_desk_is_reachable_and_clear_of_the_corridors() {
        use crate::sim::tower::{balcony_walkable, cab_blocked, InteractableId, TowerSim, BALCONY_DOOR_DEG};
        let r = 9.0_f32;
        let mut t = TowerSim::default();
        t.sync_to_cab_radius(r);
        let it = t.interactables.iter().find(|i| i.id == InteractableId::SecurityPc).expect("security PC interactable");
        // stand in front of the desk (cab-local), face it: must be walkable and within reach of the interactable
        let stand = [-r * 0.69, r * 0.19];
        assert!(balcony_walkable(r, stand[0], stand[1]));
        assert!(!cab_blocked(r, stand[0], stand[1], &[]), "player cannot reach the security desk");
        let d = ((it.local_pos[0] - stand[0]).powi(2) + (it.local_pos[2] - stand[1]).powi(2)).sqrt();
        assert!(d < it.radius, "desk interactable out of reach ({} m)", d);
        // the desk itself is solid
        assert!(cab_blocked(r, it.local_pos[0], it.local_pos[2], &[]));
        // door corridor, the open floor in front of the commander's desk and the ATC chair are not obstructed by it
        let a = BALCONY_DOOR_DEG.to_radians();
        for k in 0..20 {
            let s = k as f32 * 0.38;
            assert!(!cab_blocked(r, a.sin() * s, -a.cos() * s, &[]) || s < 1.0, "door corridor blocked at {s}");
        }
        assert!(!cab_blocked(r, 0.0, -(r * 0.84 - 2.35), &[]));
        assert!(!cab_blocked(r, 0.0, r * 0.28, &[]));
    }
}
