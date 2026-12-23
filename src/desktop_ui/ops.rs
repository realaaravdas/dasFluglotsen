//! Controller-facing helpers shared by the radar, flight strips and HUD: what an aircraft is waiting for, which
//! actions apply in each phase, and ATC phraseology for taxi routes.

use super::theme::{self, Kind};
use crate::sim::aircraft::{Aircraft, EmergencyKind, FlightPhase};
use crate::sim::taxinet::TaxiNet;
use crate::sim::{AtcCommand, Simulation};
use egui::Color32;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Sev {
    Ok,
    Info,
    Wait,
    Alert,
}

impl Sev {
    pub fn color(self) -> Color32 {
        match self {
            Sev::Ok => theme::GREEN,
            Sev::Info => theme::CYAN,
            Sev::Wait => theme::AMBER,
            Sev::Alert => theme::RED,
        }
    }
}

pub struct Status {
    /// 8-10 character tag for the radar data block / chips
    pub short: String,
    /// plain sentence: what the aircraft is waiting for (empty = nothing)
    pub long: String,
    pub sev: Sev,
    /// true when the aircraft is stopped or waiting on the controller
    pub waiting: bool,
}

pub fn phase_name(p: FlightPhase) -> &'static str {
    match p {
        FlightPhase::InboundApproach => "Inbound",
        FlightPhase::FinalApproach => "Final",
        FlightPhase::LandingRollout => "Rollout",
        FlightPhase::TaxiToGate => "Taxi to gate",
        FlightPhase::AtGateTurnaround => "At gate",
        FlightPhase::Pushback => "Pushback",
        FlightPhase::TaxiToDeIce => "Taxi to de-ice",
        FlightPhase::DeIcing => "De-icing",
        FlightPhase::TaxiToRunway => "Taxi to runway",
        FlightPhase::HoldShort => "Holding short",
        FlightPhase::LineUpAndWait => "Line up and wait",
        FlightPhase::TakeoffRoll => "Takeoff roll",
        FlightPhase::Climbout => "Climbout",
        FlightPhase::GoAround => "Go-around",
        FlightPhase::Departed => "Departed",
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lane {
    Arrival,
    Ground,
    Departure,
}

pub fn lane_of(p: FlightPhase) -> Lane {
    match p {
        FlightPhase::InboundApproach | FlightPhase::FinalApproach | FlightPhase::LandingRollout | FlightPhase::GoAround => Lane::Arrival,
        FlightPhase::TaxiToGate
        | FlightPhase::AtGateTurnaround
        | FlightPhase::Pushback
        | FlightPhase::TaxiToDeIce
        | FlightPhase::DeIcing
        | FlightPhase::TaxiToRunway => Lane::Ground,
        _ => Lane::Departure,
    }
}

pub fn is_airborne(p: FlightPhase) -> bool {
    matches!(
        p,
        FlightPhase::InboundApproach | FlightPhase::FinalApproach | FlightPhase::GoAround | FlightPhase::Climbout | FlightPhase::Departed
    )
}

/// An aircraft that is stopped and needs taxi instructions from the player.
pub fn needs_taxi(a: &Aircraft) -> bool {
    match a.phase {
        FlightPhase::TaxiToGate | FlightPhase::TaxiToRunway | FlightPhase::TaxiToDeIce => !a.taxi_cleared,
        FlightPhase::AtGateTurnaround => a.turnaround_timer_s <= 0.0 && !a.pushback_cleared,
        _ => false,
    }
}

/// Phases in which the route builder may be used.
pub fn can_route(a: &Aircraft) -> bool {
    matches!(
        a.phase,
        FlightPhase::TaxiToGate | FlightPhase::TaxiToRunway | FlightPhase::AtGateTurnaround | FlightPhase::Pushback
    )
}

pub fn status_of(a: &Aircraft) -> Status {
    let mk = |short: &str, long: &str, sev: Sev, waiting: bool| Status { short: short.to_string(), long: long.to_string(), sev, waiting };
    if a.pos[1] <= 1.0 && a.phase != FlightPhase::LandingRollout {
        match a.emergency {
            EmergencyKind::EngineFire => return mk("ENG FIRE", "engine fire on the ground: send the fire brigade", Sev::Alert, true),
            EmergencyKind::MedicalEmergency => return mk("MEDICAL", "medical emergency on board: send an ambulance", Sev::Alert, true),
            _ => {}
        }
    } else if a.emergency == EmergencyKind::EngineFire && !a.cleared_to_land {
        return mk("MAYDAY", "engine fire: grant emergency priority (cleared to land) before it is too late", Sev::Alert, true);
    }
    match a.phase {
        FlightPhase::TaxiToGate | FlightPhase::TaxiToRunway | FlightPhase::TaxiToDeIce => {
            let hm = a.hold_msg.as_str();
            if hm.contains("cross") {
                mk("HOLD XING", hm, Sev::Alert, true)
            } else if hm.contains("further taxi") {
                mk("ROUTE ENDS", hm, Sev::Alert, true)
            } else if hm.contains("continue") {
                mk("HOLD SHORT", hm, Sev::Wait, true)
            } else if !a.taxi_cleared {
                if a.phase == FlightPhase::TaxiToGate {
                    mk("WAIT TAXI", "stopped clear of the runway, request taxi to the gate", Sev::Alert, true)
                } else {
                    mk("WAIT TAXI", "request taxi", Sev::Alert, true)
                }
            } else if !hm.is_empty() {
                mk("HOLD", hm, Sev::Wait, true)
            } else {
                Status {
                    short: if a.current_taxiway.is_empty() { "TAXI".to_string() } else { format!("TAXI {}", a.current_taxiway) },
                    long: String::new(),
                    sev: Sev::Ok,
                    waiting: false,
                }
            }
        }
        FlightPhase::AtGateTurnaround => {
            if a.turnaround_timer_s <= 0.0 && !a.pushback_cleared {
                match a.ctot_s {
                    Some(c) => {
                        let s = c.max(0.0) as u32;
                        mk("READY PUSH", &format!("ready for pushback, slot time in {}:{:02} (window -0:30 / +1:00)", s / 60, s % 60), Sev::Alert, true)
                    }
                    None => mk("READY PUSH", "ready for pushback and start, request taxi clearance", Sev::Alert, true),
                }
            } else if a.pushback_cleared {
                mk("PUSH", "", Sev::Ok, false)
            } else {
                let s = a.turnaround_timer_s.max(0.0) as u32;
                Status { short: format!("TURN {}:{:02}", s / 60, s % 60), long: String::new(), sev: Sev::Info, waiting: false }
            }
        }
        FlightPhase::HoldShort | FlightPhase::LineUpAndWait if !a.cleared_for_takeoff && a.ctot_s.is_some() => {
            let c = a.ctot_s.unwrap_or(0.0);
            if c > crate::sim::SLOT_EARLY_S {
                let w = (c - crate::sim::SLOT_EARLY_S).ceil() as u32;
                mk(&format!("SLOT {}:{:02}", w / 60, w % 60), &format!("holding for its slot: the takeoff window opens in {}:{:02}", w / 60, w % 60), Sev::Wait, false)
            } else {
                let w = (c + crate::sim::SLOT_LATE_S).max(0.0) as u32;
                mk(&format!("SLOT OPEN {}:{:02}", w / 60, w % 60), &format!("inside its slot window: clear it for takeoff in the next {}:{:02}", w / 60, w % 60), Sev::Alert, true)
            }
        }
        FlightPhase::HoldShort | FlightPhase::LineUpAndWait if !a.cleared_for_takeoff => {
            mk("HOLD DEP", "holding for departure, request takeoff clearance", Sev::Alert, true)
        }
        FlightPhase::InboundApproach | FlightPhase::FinalApproach | FlightPhase::GoAround if a.fuel_s.is_some() => {
            let f = a.fuel_s.unwrap_or(0.0).max(0.0) as u32;
            if a.cleared_to_land {
                mk(&format!("MIN FUEL {}:{:02}", f / 60, f % 60), "minimum fuel, cleared to land", Sev::Wait, false)
            } else {
                mk(&format!("MIN FUEL {}:{:02}", f / 60, f % 60), &format!("minimum fuel, {f} s of reserve: clear it to land now or it diverts"), Sev::Alert, true)
            }
        }
        FlightPhase::InboundApproach | FlightPhase::FinalApproach if a.spacing.is_some() => {
            let (gap, need, lead) = a.spacing.clone().unwrap_or_default();
            let what = if a.orbit_s > 0.0 { "in a 360, still" } else if a.speed_restrict { "slowing, still" } else { "" };
            mk(
                &format!("SPACING {:.0}s", gap.max(0.0)),
                &format!("{what} {:.0} s behind {lead}, needs {:.0} s: reduce speed or make a 360, or it will have to go around", gap.max(0.0), need).trim().to_string(),
                Sev::Alert,
                true,
            )
        }
        FlightPhase::InboundApproach if a.orbit_s > 0.0 => {
            let s = a.orbit_s.ceil() as u32;
            mk(&format!("360 {}:{:02}", s / 60, s % 60), "making a 360 for spacing", Sev::Wait, !a.cleared_to_land)
        }
        FlightPhase::FinalApproach if !a.cleared_to_land => mk("REQ LAND", "on final, requesting landing clearance", Sev::Alert, true),
        FlightPhase::InboundApproach if !a.cleared_to_land => mk("INBOUND", "", Sev::Info, false),
        p => Status { short: phase_name(p).to_uppercase(), long: String::new(), sev: Sev::Ok, waiting: false },
    }
}

// ------------------------------------------------------------------ actions
pub enum Act {
    Cmd(AtcCommand),
    /// open the route builder for this aircraft on the radar
    Route(u32),
}

pub struct Action {
    pub label: String,
    pub kind: Kind,
    pub act: Act,
    pub enabled: bool,
    pub tip: String,
}

fn act(label: impl Into<String>, kind: Kind, act: Act, tip: &str) -> Action {
    Action { label: label.into(), kind, act, enabled: true, tip: tip.to_string() }
}

/// Context actions for one aircraft in its current phase (clear to land, taxi, cross, line up, take off, go around...).
/// The takeoff button: shows the wake-turbulence wait behind a heavy that just departed the same runway.
fn takeoff_action(sim: &Simulation, a: &Aircraft, rw: &str) -> Action {
    let cmd = Act::Cmd(AtcCommand::ClearTakeoff { aircraft_id: a.id });
    if let Some(c) = a.ctot_s.filter(|c| *c > crate::sim::SLOT_EARLY_S) {
        let w = (c - crate::sim::SLOT_EARLY_S).ceil() as u32;
        return act(
            format!("Takeoff {rw}  slot {}:{:02}", w / 60, w % 60),
            Kind::Danger,
            cmd,
            "Its slot window has not opened yet: departing early costs reputation (crews refuse below Senior Controller). Line it up and wait, or let others go first.",
        );
    }
    match sim.wake_wait(a) {
        Some((s, leader)) => {
            let s = s.ceil() as u32;
            act(
                format!("Takeoff {rw}  wake {}:{:02}", s / 60, s % 60),
                Kind::Danger,
                cmd,
                &format!("Wake turbulence: {leader} just departed this runway. Wait, or the crew flies into its wake (an incident above Trainee; pilots refuse below Senior Controller)."),
            )
        }
        None => act(format!("Cleared for takeoff {}", rw), Kind::Go, cmd, "Cleared for takeoff (runway must be clear)"),
    }
}

pub fn actions_for(sim: &Simulation, a: &Aircraft) -> Vec<Action> {
    let ap = sim.current_airport();
    let rwy = &ap.runways[a.assigned_runway % ap.runways.len()];
    let rw = if a.runway_dir_b { rwy.designator_b } else { rwy.designator_a };
    let diff = sim.state.difficulty;
    let id = a.id;
    let mut v: Vec<Action> = Vec::new();
    let hm = a.hold_msg.as_str();
    match a.phase {
        FlightPhase::InboundApproach | FlightPhase::FinalApproach => {
            let wind = if a.cleared_to_land { None } else { sim.wind_runway_issue(a, a.assigned_runway) };
            match wind {
                // the assigned runway is outside the crew's wind limits: offer the runway they ask for, or (on final,
                // too late to switch) a go-around
                Some((why, alt)) => {
                    let alt_n = ap.runways[alt].designator_a;
                    if a.phase == FlightPhase::InboundApproach {
                        v.push(act(
                            format!("Clear to land {alt_n}  (wind)"),
                            Kind::Go,
                            Act::Cmd(AtcCommand::ClearLand { aircraft_id: id, runway_idx: Some(alt) }),
                            &format!("Runway {rw}: {why}, outside this crew's limits. They request runway {alt_n}."),
                        ));
                        v.push(act("Go around", Kind::Danger, Act::Cmd(AtcCommand::GoAround { aircraft_id: id }), "Send the aircraft around"));
                    } else {
                        v.push(act(
                            format!("Go around  ({rw}: {why})"),
                            Kind::Danger,
                            Act::Cmd(AtcCommand::GoAround { aircraft_id: id }),
                            &format!("Runway {rw} is outside this crew's wind limits and they are too close in to switch: send them around, then clear runway {alt_n} on the next approach."),
                        ));
                    }
                }
                None => {
                    if !a.cleared_to_land {
                        v.push(act(format!("Clear to land {}", rw), Kind::Go, Act::Cmd(AtcCommand::ClearLand { aircraft_id: id, runway_idx: None }), "Cleared to land on the assigned runway"));
                    }
                    v.push(act("Go around", Kind::Danger, Act::Cmd(AtcCommand::GoAround { aircraft_id: id }), "Send the aircraft around"));
                }
            }
            // spacing tools: speed control (about 10 s) and a 360 (about a minute)
            let tight = a.spacing.is_some();
            if a.speed_restrict {
                v.push(act("Cancel speed", Kind::Ghost, Act::Cmd(AtcCommand::SpeedControl { aircraft_id: id, slow: false }), "Let it fly its normal approach speed again"));
            } else {
                v.push(act(
                    "Reduce speed",
                    if tight { Kind::Primary } else { Kind::Ghost },
                    Act::Cmd(AtcCommand::SpeedControl { aircraft_id: id, slow: true }),
                    "Slow to final approach speed: about 10 s more behind the traffic ahead",
                ));
            }
            if a.phase == FlightPhase::InboundApproach && a.orbit_s <= 0.0 {
                let d = crate::sim::aircraft::dist2d([a.pos[0], a.pos[2]], ap.runway_endpoints(rwy).0);
                if d >= crate::sim::ORBIT_MIN_DIST_M {
                    v.push(act(
                        "360 for spacing",
                        if tight { Kind::Primary } else { Kind::Ghost },
                        Act::Cmd(AtcCommand::Orbit { aircraft_id: id }),
                        "A right-hand 360: about a minute more behind the traffic ahead (only before final)",
                    ));
                }
            }
        }
        FlightPhase::TaxiToGate | FlightPhase::TaxiToRunway | FlightPhase::TaxiToDeIce => {
            if hm.contains("cross") {
                v.push(act("Cross runway", Kind::Go, Act::Cmd(AtcCommand::CrossRunway { aircraft_id: id }), "Clear the aircraft to cross the runway ahead (check it is clear first)"));
            }
            if hm.contains("continue") {
                v.push(act("Continue taxi", Kind::Go, Act::Cmd(AtcCommand::ContinueTaxi { aircraft_id: id }), "Release the aircraft from its hold-short point"));
            }
            if needs_taxi(a) || hm.contains("further taxi") || a.phase != FlightPhase::TaxiToDeIce {
                let kind = if needs_taxi(a) { Kind::Primary } else { Kind::Info };
                v.push(act("Route taxi", kind, Act::Route(id), "Open the route builder on the radar and pick the taxiways"));
            }
            if diff.auto_taxi() && (needs_taxi(a) || hm.contains("further taxi")) {
                if a.phase == FlightPhase::TaxiToGate {
                    v.push(act("Auto taxi to gate", Kind::Ghost, Act::Cmd(AtcCommand::TaxiToGate { aircraft_id: id }), "One-click shortest route to the gate"));
                } else {
                    v.push(act("Auto taxi to runway", Kind::Ghost, Act::Cmd(AtcCommand::TaxiToRunway { aircraft_id: id, runway_idx: a.assigned_runway }), "One-click shortest route to the runway"));
                }
            }
        }
        FlightPhase::AtGateTurnaround => {
            if needs_taxi(a) {
                v.push(act("Route taxi", Kind::Primary, Act::Route(id), "Open the route builder on the radar and pick the taxiways"));
                if diff.auto_taxi() {
                    v.push(act("Auto taxi to runway", Kind::Ghost, Act::Cmd(AtcCommand::TaxiToRunway { aircraft_id: id, runway_idx: a.assigned_runway }), "One-click shortest route to the runway"));
                }
            }
        }
        FlightPhase::HoldShort => {
            if !a.cleared_line_up && !a.cleared_for_takeoff {
                v.push(act("Line up and wait", Kind::Ghost, Act::Cmd(AtcCommand::LineUpAndWait { aircraft_id: id }), "Enter the runway and hold position"));
            }
            if !a.cleared_for_takeoff {
                v.push(takeoff_action(sim, a, rw));
            }
        }
        FlightPhase::LineUpAndWait => {
            if !a.cleared_for_takeoff {
                v.push(takeoff_action(sim, a, rw));
            }
        }
        _ => {}
    }
    if a.needs_deice && !a.deiced && matches!(a.phase, FlightPhase::AtGateTurnaround | FlightPhase::TaxiToRunway | FlightPhase::HoldShort) {
        v.push(act("De-ice", Kind::Info, Act::Cmd(AtcCommand::SendToDeIce { aircraft_id: id }), "Send to the de-icing pad"));
    }
    if a.emergency != EmergencyKind::None {
        let airborne = a.pos[1] > 1.0;
        if airborne && !a.cleared_to_land {
            v.push(act("Emergency priority", Kind::Danger, Act::Cmd(AtcCommand::GrantEmergencyPriority { aircraft_id: id }), "Acknowledge the MAYDAY: cleared to land with priority, fire brigade stands by at the runway"));
        }
        let sent = sim.arff.as_ref().map(|j| j.aircraft_id == Some(id)).unwrap_or(false);
        if a.emergency != EmergencyKind::RadioBlackout {
            let label = if a.emergency == EmergencyKind::MedicalEmergency { "Send ambulance" } else { "Send fire brigade" };
            let mut b = act(
                if sent { "Fire brigade en route".to_string() } else { label.to_string() },
                Kind::Danger,
                Act::Cmd(AtcCommand::DispatchArff { aircraft_id: Some(id) }),
                "Dispatch the airport fire tenders and ambulance to this aircraft (they wait beside the runway while it is still in the air)",
            );
            b.enabled = !sent;
            v.push(b);
        }
    }
    v
}

// ------------------------------------------------------------------ phraseology
pub fn phonetic_char(c: char) -> Option<&'static str> {
    Some(match c.to_ascii_uppercase() {
        'A' => "Alpha",
        'B' => "Bravo",
        'C' => "Charlie",
        'D' => "Delta",
        'E' => "Echo",
        'F' => "Foxtrot",
        'G' => "Golf",
        'H' => "Hotel",
        'I' => "India",
        'J' => "Juliet",
        'K' => "Kilo",
        'L' => "Lima",
        'M' => "Mike",
        'N' => "November",
        'O' => "Oscar",
        'P' => "Papa",
        'Q' => "Quebec",
        'R' => "Romeo",
        'S' => "Sierra",
        'T' => "Tango",
        'U' => "Uniform",
        'V' => "Victor",
        'W' => "Whiskey",
        'X' => "X-ray",
        'Y' => "Yankee",
        'Z' => "Zulu",
        '0' => "Zero",
        '1' => "One",
        '2' => "Two",
        '3' => "Three",
        '4' => "Four",
        '5' => "Five",
        '6' => "Six",
        '7' => "Seven",
        '8' => "Eight",
        '9' => "Niner",
        _ => return None,
    })
}

/// "B4" -> "Bravo Four"; long names are spoken as written.
pub fn phonetic(label: &str) -> String {
    if label.len() > 3 || label.is_empty() || !label.chars().all(|c| c.is_ascii_alphanumeric()) {
        return label.to_string();
    }
    label.chars().filter_map(phonetic_char).collect::<Vec<_>>().join(" ")
}

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

pub fn route_length(net: &TaxiNet, nodes: &[String]) -> f32 {
    nodes.windows(2).filter_map(|w| Some(dist(*net.pos.get(&w[0])?, *net.pos.get(&w[1])?))).fold(0.0, |a, b| a + b)
}

/// Taxi phraseology for a (partial) route.
pub fn readout(net: &TaxiNet, nodes: &[String], hold: Option<&str>, dest_prefix: &str, dest_suffix: &str) -> String {
    if nodes.len() < 2 {
        return "Select the first taxiway segment on the radar".to_string();
    }
    // merge consecutive edges by label
    struct Seg {
        label: String,
        rwy: bool,
        len: f32,
        end_idx: usize,
    }
    let mut segs: Vec<Seg> = Vec::new();
    for (i, w) in nodes.windows(2).enumerate() {
        let label = net.label(&w[0], &w[1]).unwrap_or("").to_string();
        let len = dist(net.pos.get(&w[0]).copied().unwrap_or([0.0; 2]), net.pos.get(&w[1]).copied().unwrap_or([0.0; 2]));
        let rwy = net.runway_labels.contains(&label);
        match segs.last_mut() {
            Some(s) if s.label == label => {
                s.len += len;
                s.end_idx = i + 1;
            }
            _ => segs.push(Seg { label, rwy, len, end_idx: i + 1 }),
        }
    }
    let hold_idx = hold.and_then(|h| nodes.iter().position(|n| n == h));
    let speak = |s: &Seg| -> String {
        if s.rwy {
            if s.len > 260.0 { format!("backtrack runway {}", s.label) } else { format!("cross runway {}", s.label) }
        } else {
            phonetic(&s.label)
        }
    };
    let mut before: Vec<String> = Vec::new();
    let mut after: Vec<String> = Vec::new();
    for s in &segs {
        let t = speak(s);
        match hold_idx {
            Some(hi) if s.end_idx > hi => {
                let dup = after.is_empty() && before.last() == Some(&t);
                if !dup && after.last() != Some(&t) {
                    after.push(t);
                }
            }
            _ => {
                if before.last() != Some(&t) {
                    before.push(t);
                }
            }
        }
    }
    let mut out = String::new();
    out.push_str(dest_prefix);
    out.push_str("Taxi via ");
    out.push_str(&before.join(", "));
    if let (Some(h), Some(_)) = (hold, hold_idx) {
        let what = if let Some(r) = net.hold_short.get(h) {
            format!("runway {}", r)
        } else if let Some(next) = segs
            .iter()
            .find(|s| s.end_idx > hold_idx.unwrap_or(0))
            .map(|s| s.label.clone())
            .filter(|l| phonetic(l) != before.last().cloned().unwrap_or_default())
        {
            format!("of {}", if net.runway_labels.contains(&next) { format!("runway {}", next) } else { phonetic(&next) })
        } else {
            "at the marked point".to_string()
        };
        out.push_str(&format!(", hold short {}", what));
        if !after.is_empty() {
            out.push_str(&format!(" (then {})", after.join(", ")));
        }
    }
    out.push_str(dest_suffix);
    out
}

/// Keys used to look up an aircraft quickly by id.
pub fn find_ac(sim: &Simulation, id: u32) -> Option<&Aircraft> {
    sim.aircraft.iter().find(|a| a.id == id)
}
