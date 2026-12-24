//! Relief controller: hand the position to a colleague while you step away. They work the traffic with a hidden
//! skill level (random per handover). When they get buried — or are about to blunder — they phone you and a crisis
//! timer starts. Ignore it and the blunder happens on your shift record.

use super::aircraft::{find_taxi_path, nearest_node_id, Aircraft, EmergencyKind, FlightPhase};
use super::{AtcCommand, Simulation};
use crate::state::captions::CaptionCategory;
use crate::state::LogKind;
use rand::Rng;

#[derive(Debug, Clone)]
pub struct ReliefState {
    pub active: bool,
    pub colleague: usize,
    /// Hidden competence 0..1 rolled at handover.
    pub skill: f32,
    pub on_duty_s: f32,
    think_s: f32,
    /// Counts down once trouble starts; at zero the situation blows up (None = calm).
    pub crisis_s: Option<f32>,
    pub crisis_total_s: f32,
    call_cd_s: f32,
    /// Random blunder countdown independent of workload (low skill colleagues blunder sooner).
    pub(super) blunder_s: f32,
    overwhelmed_s: f32,
    pub handled: u32,
    pub disasters: u32,
}

impl Default for ReliefState {
    fn default() -> Self {
        Self {
            active: false,
            colleague: 0,
            skill: 0.7,
            on_duty_s: 0.0,
            think_s: 3.0,
            crisis_s: None,
            crisis_total_s: 0.0,
            call_cd_s: 0.0,
            blunder_s: 999.0,
            overwhelmed_s: 0.0,
            handled: 0,
            disasters: 0,
        }
    }
}

impl Simulation {
    fn colleague_name(&self) -> String {
        self.tower
            .colleagues
            .get(self.relief.colleague)
            .map(|c| c.name.to_string())
            .unwrap_or_else(|| "Your colleague".to_string())
    }

    /// Hand the position over. `idx` picks which colleague (0 = ground, 1 = local, 2 = supervisor).
    pub fn hand_over(&mut self, idx: usize) -> Result<String, String> {
        if self.state.mode == crate::state::GameMode::Landing {
            return Err("Not available here".to_string());
        }
        if self.relief.active {
            return Err("A colleague already has the position".to_string());
        }
        let n = self.tower.colleagues.len().max(1);
        let idx = idx % n;
        // skill: usually decent, sometimes brilliant, sometimes a disaster waiting to happen
        let r: f32 = self.rng.gen();
        let skill = (0.28 + 0.7 * r.powf(0.8)).clamp(0.25, 0.98);
        self.state.game_feat(crate::state::gamify::Feat::Handover);
        self.relief = ReliefState {
            active: true,
            colleague: idx,
            skill,
            blunder_s: 70.0 + skill * 260.0 + self.rng.gen_range(0.0..60.0),
            ..ReliefState::default()
        };
        let name = self.colleague_name();
        self.state.push_caption(&name, "RELIEF", CaptionCategory::Colleague, format!("{name}: I've got the position. Go take your break — I'll call you if I need you."), 5.0);
        self.state.log_event(LogKind::Info, "", format!("Position handed to {name}. Anything that goes wrong now is on your record."));
        Ok(format!("{name} has the position"))
    }

    /// Take the position back (any time).
    pub fn take_back(&mut self) -> Result<String, String> {
        if !self.relief.active {
            return Err("You already have the position".to_string());
        }
        let name = self.colleague_name();
        let saved = self.relief.crisis_s.is_some();
        let waiting = self.aircraft.iter().filter(|a| a.wait_s > 10.0).count();
        self.relief.active = false;
        self.relief.crisis_s = None;
        self.state.push_caption(
            &name,
            "RELIEF",
            CaptionCategory::Colleague,
            if saved {
                format!("{name}: Thank god. {waiting} aircraft waiting — it's yours.")
            } else {
                format!("{name}: Position is yours. {waiting} waiting, nothing hot.")
            },
            5.0,
        );
        if saved {
            self.state.log_event(LogKind::Score, "", format!("You took the position back before it blew up. {name} owes you one."));
            self.state.profile.reputation = (self.state.profile.reputation + 1.0).min(100.0);
        } else {
            self.state.log_event(LogKind::Info, "", format!("Position back with you ({} handled by {name}).", self.relief.handled));
        }
        Ok("Position taken back".to_string())
    }

    fn runway_busy(&self, rw: usize, except: u32) -> bool {
        self.aircraft.iter().any(|a| {
            a.id != except
                && a.assigned_runway == rw
                && (matches!(a.phase, FlightPhase::TakeoffRoll | FlightPhase::LineUpAndWait | FlightPhase::LandingRollout)
                    || (a.phase == FlightPhase::TaxiToGate && !a.taxi_cleared && a.speed_kts < 1.0))
        })
    }

    fn arrival_close(&self, rw: usize, except: u32) -> bool {
        let ap = self.current_airport();
        let (a_pt, _) = ap.runway_endpoints(&ap.runways[rw % ap.runways.len()]);
        self.aircraft.iter().any(|a| {
            a.id != except
                && a.assigned_runway == rw
                && matches!(a.phase, FlightPhase::FinalApproach | FlightPhase::InboundApproach)
                && a.cleared_to_land
                && super::aircraft::dist2d([a.pos[0], a.pos[2]], a_pt) < 3200.0
        })
    }

    /// What the colleague does about an arrival that is too close behind the one ahead: slow it down when that is
    /// enough (or a 360 is no longer possible), otherwise a 360. Emergencies are never slowed or sent round.
    fn relief_spacing(&self, a: &Aircraft) -> Option<AtcCommand> {
        let (gap, need, _) = a.spacing.clone()?;
        if a.orbit_s > 0.0 || a.emergency != EmergencyKind::None {
            return None;
        }
        let ap = self.current_airport();
        let rw = &ap.runways[a.assigned_runway % ap.runways.len()];
        let d = super::aircraft::dist2d([a.pos[0], a.pos[2]], ap.runway_endpoints(rw).0);
        let can_orbit = a.phase == FlightPhase::InboundApproach && d >= super::ORBIT_MIN_DIST_M;
        if !a.speed_restrict {
            let eta = self.arrival_eta_s(a)?;
            let mut slow = a.clone();
            slow.speed_restrict = true;
            let gain = self.arrival_eta_s(&slow).unwrap_or(eta) - eta;
            if gain >= need - gap || !can_orbit {
                return Some(AtcCommand::SpeedControl { aircraft_id: a.id, slow: true });
            }
        }
        can_orbit.then_some(AtcCommand::Orbit { aircraft_id: a.id })
    }

    /// One colleague decision: returns true if they issued something.
    fn relief_decide(&mut self) -> bool {
        let skill = self.relief.skill;
        let ap = self.current_airport();
        // sloppy colleagues sometimes just do not see an aircraft
        let miss = self.rng.gen::<f32>() > (0.55 + skill * 0.45);
        let careless = self.rng.gen::<f32>() > (0.3 + skill * 0.7); // skip safety checks this time
        let mut order: Vec<usize> = (0..self.aircraft.len()).collect();
        // most urgent first: airborne arrivals, then oldest waiting
        order.sort_by(|&i, &j| {
            let (a, b) = (&self.aircraft[i], &self.aircraft[j]);
            let pa = matches!(a.phase, FlightPhase::FinalApproach) as i32;
            let pb = matches!(b.phase, FlightPhase::FinalApproach) as i32;
            pb.cmp(&pa).then(b.wait_s.partial_cmp(&a.wait_s).unwrap_or(std::cmp::Ordering::Equal))
        });
        for i in order {
            let a = &self.aircraft[i];
            let id = a.id;
            let rw = a.assigned_runway;
            let pos = [a.pos[0], a.pos[2]];
            // a careful colleague keeps the slot times and wake gaps; a careless one rolls them anyway
            let must_wait = !careless && (a.ctot_s.map(|c| c > super::SLOT_EARLY_S).unwrap_or(false) || self.wake_wait(a).is_some());
            let spacing = if careless { None } else { self.relief_spacing(a) };
            let cmd: Option<AtcCommand> = match a.phase {
                FlightPhase::InboundApproach | FlightPhase::FinalApproach if spacing.is_some() => spacing,
                FlightPhase::InboundApproach | FlightPhase::FinalApproach if !a.cleared_to_land => {
                    let d = super::aircraft::dist2d(pos, ap.runway_endpoints(&ap.runways[rw % ap.runways.len()]).0);
                    if d < 5200.0 && (careless || !self.runway_busy(rw, id)) {
                        Some(AtcCommand::ClearLand { aircraft_id: id, runway_idx: Some(self.wind_runway(a)) })
                    } else {
                        None
                    }
                }
                FlightPhase::TaxiToGate if !a.taxi_cleared && a.speed_kts < 1.0 => {
                    let start = nearest_node_id(ap, pos, None);
                    let path = find_taxi_path(ap, &start, &a.assigned_gate_id);
                    if path.len() >= 2 { Some(AtcCommand::TaxiRoute { aircraft_id: id, nodes: path, hold_short: None }) } else { None }
                }
                FlightPhase::AtGateTurnaround if a.turnaround_timer_s <= 0.0 && !a.pushback_cleared => {
                    let start = nearest_node_id(ap, pos, None);
                    let path = find_taxi_path(ap, &start, ap.runways[rw % ap.runways.len()].node_a);
                    if path.len() >= 2 { Some(AtcCommand::TaxiRoute { aircraft_id: id, nodes: path, hold_short: None }) } else { None }
                }
                FlightPhase::TaxiToGate | FlightPhase::TaxiToRunway | FlightPhase::TaxiToDeIce if a.hold_msg.contains("cross") => {
                    if careless || !self.runway_busy(rw, id) {
                        Some(AtcCommand::CrossRunway { aircraft_id: id })
                    } else {
                        None
                    }
                }
                FlightPhase::TaxiToRunway if !a.taxi_cleared => {
                    let start = nearest_node_id(ap, pos, None);
                    let path = find_taxi_path(ap, &start, ap.runways[rw % ap.runways.len()].node_a);
                    if path.len() >= 2 { Some(AtcCommand::TaxiRoute { aircraft_id: id, nodes: path, hold_short: None }) } else { None }
                }
                FlightPhase::HoldShort if !a.cleared_for_takeoff => {
                    if !must_wait && (careless || (!self.runway_busy(rw, id) && !self.arrival_close(rw, id))) {
                        Some(AtcCommand::ClearTakeoff { aircraft_id: id })
                    } else {
                        None
                    }
                }
                FlightPhase::LineUpAndWait if !a.cleared_for_takeoff => {
                    if !must_wait && (careless || !self.arrival_close(rw, id)) {
                        Some(AtcCommand::ClearTakeoff { aircraft_id: id })
                    } else {
                        None
                    }
                }
                _ => None,
            };
            if let Some(c) = cmd {
                if miss && self.rng.gen_bool(0.5) {
                    continue; // overlooked this one for now
                }
                if self.issue_command(c).is_ok() {
                    self.relief.handled += 1;
                    return true;
                }
            }
        }
        false
    }

    /// Blow the situation up: an unsafe clearance that produces a real incursion.
    fn relief_blunder(&mut self) {
        let name = self.colleague_name();
        // find a departure to clear onto a busy runway, or an arrival to clear onto an occupied one
        let busy_rw = self
            .aircraft
            .iter()
            .find(|a| matches!(a.phase, FlightPhase::LandingRollout | FlightPhase::TakeoffRoll))
            .map(|a| a.assigned_runway);
        let victim = self.aircraft.iter().find(|a| matches!(a.phase, FlightPhase::HoldShort | FlightPhase::LineUpAndWait) && Some(a.assigned_runway) == busy_rw).map(|a| a.id);
        if let Some(id) = victim {
            let _ = self.issue_command(AtcCommand::ClearTakeoff { aircraft_id: id });
        }
        self.state.stats.incidents += 1;
        self.state.lose_reputation(15.0);
        self.relief.disasters += 1;
        self.state.push_caption("TOWER", "INCIDENT", CaptionCategory::Emergency, format!("{name} lost the picture — traffic conflict on the runway!"), 6.0);
        self.state.log_event(
            LogKind::Incident,
            "",
            format!("{name} cleared traffic into conflict while you were away. Investigation opened — this is on YOUR record (-15 reputation)."),
        );
    }

    pub(super) fn step_relief(&mut self, dt: f32) {
        if !self.relief.active {
            return;
        }
        self.relief.on_duty_s += dt;
        let skill = self.relief.skill;
        let name = self.colleague_name();

        // work the traffic
        self.relief.think_s -= dt;
        if self.relief.think_s <= 0.0 {
            self.relief.think_s = 5.2 - skill * 3.2 + self.rng.gen_range(0.0..1.5);
            self.relief_decide();
        }

        // workload: aircraft waiting a long time
        let waiting = self.aircraft.iter().filter(|a| a.wait_s > 25.0).count() as f32;
        let capacity = 1.5 + skill * 3.5;
        if waiting > capacity {
            self.relief.overwhelmed_s += dt;
        } else {
            self.relief.overwhelmed_s = (self.relief.overwhelmed_s - dt * 0.5).max(0.0);
        }
        self.relief.blunder_s -= dt;
        let trouble = self.relief.overwhelmed_s > 14.0 || self.relief.blunder_s <= 0.0;
        if trouble && self.relief.crisis_s.is_none() {
            let t = 35.0 + skill * 55.0 + self.rng.gen_range(0.0..20.0);
            self.relief.crisis_s = Some(t);
            self.relief.crisis_total_s = t;
            self.relief.call_cd_s = 0.0;
            self.state.log_event(LogKind::Warning, "", format!("{name} is in trouble. A {:.0}s clock is running before it goes wrong.", t));
        }
        if let Some(c) = self.relief.crisis_s.as_mut() {
            *c -= dt;
            self.relief.call_cd_s -= dt;
            let left = *c;
            if self.relief.call_cd_s <= 0.0 && left > 0.0 {
                self.relief.call_cd_s = 16.0;
                let line = if left > self.relief.crisis_total_s * 0.6 {
                    format!("{name}: Hey — I'm getting stacked up out here. Can you come back to the scope?")
                } else if left > self.relief.crisis_total_s * 0.3 {
                    format!("{name}: I NEED you back on position. This is getting out of hand!")
                } else {
                    format!("{name}: Please! I'm losing it — get back here NOW!")
                };
                self.state.push_caption(&name, "PHONE", CaptionCategory::Colleague, line, 5.0);
            }
            if left <= 0.0 {
                self.relief.crisis_s = None;
                self.relief.blunder_s = 80.0 + skill * 200.0;
                self.relief.overwhelmed_s = 0.0;
                self.relief_blunder();
            }
        }
    }
}
