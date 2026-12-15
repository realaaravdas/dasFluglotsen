//! Camera-drone flight model: a small quadcopter flown like a real one (GPS mode).
//!
//! The sticks command velocity, the flight controller turns that into a body tilt, and the tilt into acceleration
//! (`g·tan(tilt)`) against quadratic air drag, so the drone has inertia: it leans into a move, overshoots a little,
//! brakes by tilting back and drifts in gusts. Height is held when the throttle is centred. It flies on a battery,
//! inside an airport geofence and under a 120 m ceiling, and is lost if it touches an aircraft, a building or the
//! ground too hard. Jet blast and wake turbulence knock it about.

use super::aircraft::{Aircraft, FlightPhase};
use super::tower::{balcony_glass_r, balcony_outer_r};
use super::walk::{point_in_poly, StaticWorld};
use crate::data::airports::TowerDef;

pub const G: f32 = 9.81;
/// Max body tilt in normal / sport mode (degrees).
pub const TILT_N: f32 = 22.0;
pub const TILT_S: f32 = 33.0;
/// Commanded top speed in normal / sport mode (m/s).
pub const VMAX_N: f32 = 11.0;
pub const VMAX_S: f32 = 18.0;
/// Quadratic drag coefficient (1/m): terminal speed at max tilt ≈ 13 m/s (normal), ≈ 16.5 m/s (sport).
pub const CD: f32 = 0.0234;
/// Height ceiling above the field (m), as for a real drone near an airport.
pub const CEILING: f32 = 120.0;
/// Margin around the airport's roam area that still counts as airport territory (m).
pub const FENCE_MARGIN: f32 = 250.0;
/// Seconds until a replacement drone is ready after one is lost.
pub const REPLACE_S: f32 = 45.0;
/// Collision radius of the airframe (m).
const R: f32 = 0.35;

pub const WARN_FENCE: u8 = 1;
pub const WARN_ALT: u8 = 2;
pub const WARN_BATT: u8 = 4;
pub const WARN_PROX: u8 = 8;
pub const WARN_TURB: u8 = 16;

/// What brought a drone down.
#[derive(Debug, Clone, PartialEq)]
pub enum DroneLoss {
    /// Hit an aircraft: (radio callsign, aircraft id, struck near the engines / wing, aircraft moving fast).
    Aircraft { callsign: String, id: u32, engine: bool, fast: bool },
    Building,
    HardLanding,
    Battery,
}

/// Everything the flight model reads from the world for one step.
pub struct DroneWorld<'a> {
    pub aircraft: &'a [Aircraft],
    pub world: &'a StaticWorld,
    pub towers: &'a [TowerDef],
    /// Surface wind vector (m/s, the direction the air moves toward), and the sim clock for gusts.
    pub wind: [f32; 2],
    pub t: f32,
}

/// Nearest-surface distance from `p` to an aircraft's airframe (fuselage, wing and fin boxes) and whether the closest
/// part is the wing / engine box.
pub fn airframe_distance(ac: &Aircraft, p: [f32; 3]) -> (f32, bool) {
    let len = ac.aircraft_type.length_m();
    let span = ac.aircraft_type.wingspan_m();
    let h = ac.heading_deg.to_radians();
    let (fx, fz) = (h.sin(), -h.cos());
    let (rx, rz) = (h.cos(), h.sin());
    let d = [p[0] - ac.pos[0], p[2] - ac.pos[2]];
    let along = d[0] * fx + d[1] * fz;
    let across = d[0] * rx + d[1] * rz;
    let fus_r = (len * 0.05).clamp(0.8, 3.2);
    let fus_y = ac.pos[1] + (len * 0.075).clamp(1.2, 6.0);
    let up = p[1] - fus_y;
    let boxd = |c: [f32; 3], half: [f32; 3]| {
        let q = [(along - c[0]).abs() - half[0], (across - c[1]).abs() - half[1], (up - c[2]).abs() - half[2]];
        let o = [q[0].max(0.0), q[1].max(0.0), q[2].max(0.0)];
        (o[0] * o[0] + o[1] * o[1] + o[2] * o[2]).sqrt() + q[0].max(q[1]).max(q[2]).min(0.0)
    };
    let fus = boxd([0.0, 0.0, 0.0], [len * 0.5, fus_r, fus_r]);
    // wings (and the engines slung under them) sit a little ahead of mid-fuselage
    let wing = boxd([len * 0.04, 0.0, -fus_r * 0.55], [(len * 0.12).max(1.0), span * 0.5, fus_r * 0.6 + 0.4]);
    let fin = boxd([-len * 0.43, 0.0, fus_r + len * 0.07], [len * 0.07, 0.35, len * 0.07]);
    let best = fus.min(fin);
    if wing < best {
        (wing, true)
    } else {
        (best, false)
    }
}

fn hash(n: f32) -> f32 {
    (n.sin() * 43758.547).fract()
}

/// Smooth 1-D value noise in -1..1.
fn noise1(x: f32) -> f32 {
    let i = x.floor();
    let f = x - i;
    let u = f * f * (3.0 - 2.0 * f);
    (hash(i) * (1.0 - u) + hash(i + 1.0) * u) * 2.0 - 1.0
}

impl super::tower::DroneState {
    /// Put a fresh, fully charged drone at `pos` facing `yaw_deg`, gimbal at `gimbal_deg`.
    pub fn launch(&mut self, pos: [f32; 3], yaw_deg: f32, gimbal_deg: f32) {
        let lost = self.lost_cd;
        let crash = self.crash;
        *self = Self::default();
        self.lost_cd = lost;
        self.crash = crash;
        self.active = true;
        self.pos = pos;
        self.home = pos;
        self.yaw_deg = yaw_deg;
        self.pitch_deg = gimbal_deg.clamp(-90.0, 25.0);
        self.battery = 1.0;
    }

    /// Ground (or roof / balcony) height under the drone, if it stands on something solid.
    fn floor_under(&self, w: &DroneWorld) -> f32 {
        let p2 = [self.pos[0], self.pos[2]];
        let mut floor: f32 = 0.0;
        for tw in w.towers {
            let d = (p2[0] - tw.pos[0]).hypot(p2[1] - tw.pos[2]);
            // the cab roof and balcony deck
            let glass = balcony_glass_r(tw.cab_radius_m);
            if d < balcony_outer_r(tw.cab_radius_m) && self.pos[1] > tw.cab_height_m - 0.5 {
                let top = if d < glass + 0.2 { tw.cab_height_m + 4.2 } else { tw.cab_height_m };
                if self.pos[1] >= top - 0.6 {
                    floor = floor.max(top);
                }
            }
        }
        for f in w.world.buildings.iter().chain(w.world.terminals.iter()) {
            if p2[0] < f.bb[0] || p2[0] > f.bb[2] || p2[1] < f.bb[1] || p2[1] > f.bb[3] {
                continue;
            }
            if self.pos[1] >= f.h - 0.6 && point_in_poly(p2, &f.pts) {
                floor = floor.max(f.h);
            }
        }
        floor
    }

    /// True when the airframe at `p` is inside a building, terminal or the tower shaft / cab.
    fn solid_at(p: [f32; 3], w: &DroneWorld) -> bool {
        let p2 = [p[0], p[2]];
        for tw in w.towers {
            let d = (p2[0] - tw.pos[0]).hypot(p2[1] - tw.pos[2]);
            let shaft = tw.cab_radius_m * 0.55;
            if p[1] < tw.cab_height_m - 1.0 && d < shaft + R {
                return true;
            }
            // the glass cab itself (the balcony ring around it is open air the drone may fly over)
            if p[1] >= tw.cab_height_m - 1.0 && p[1] < tw.cab_height_m + 4.0 && d < balcony_glass_r(tw.cab_radius_m) + R {
                return true;
            }
        }
        for f in w.world.buildings.iter().chain(w.world.terminals.iter()) {
            if p2[0] < f.bb[0] - R || p2[0] > f.bb[2] + R || p2[1] < f.bb[1] - R || p2[1] > f.bb[3] + R {
                continue;
            }
            if p[1] < f.h - 0.3 && point_in_poly(p2, &f.pts) {
                return true;
            }
        }
        false
    }

    /// Advance the flight model by `dt`. Returns the reason if the drone was lost this step.
    pub fn step(&mut self, w: &DroneWorld, dt: f32) -> Option<DroneLoss> {
        if !self.active || dt <= 0.0 {
            return None;
        }
        let dt = dt.min(0.05);
        self.warn = 0;
        self.age_s += dt;
        let sport = self.boost;
        let tilt_max = if sport { TILT_S } else { TILT_N };
        let vmax = if sport { VMAX_S } else { VMAX_N };

        // ---- battery: ~21 min hovering, less when flying fast or climbing; forced landing at 10 %
        let vh = self.vel[0].hypot(self.vel[2]);
        let drain = if self.landed { 0.00004 } else { 0.00078 + 0.0000045 * vh * vh + 0.00012 * self.vel[1].max(0.0) };
        self.battery = (self.battery - drain * dt).max(0.0);
        let forced_land = self.battery < 0.10;
        if self.battery < 0.25 {
            self.warn |= WARN_BATT;
        }

        // ---- yaw: the mouse sets a heading the drone turns to at up to 120 deg/s
        let turn = self.yaw_cmd.clamp(-120.0 * dt, 120.0 * dt);
        if !self.landed {
            self.yaw_deg = (self.yaw_deg + turn).rem_euclid(360.0);
            self.yaw_rate = turn / dt;
        } else {
            self.yaw_rate = 0.0;
        }
        self.yaw_cmd -= turn;
        let h = self.yaw_deg.to_radians();
        let (fwd, rgt) = ([h.sin(), -h.cos()], [h.cos(), h.sin()]);

        // ---- wind with gusts, weaker near the ground
        let agl = self.pos[1];
        let shear = 0.55 + 0.45 * (agl / 60.0).clamp(0.0, 1.0);
        let gust = [noise1(w.t * 0.7 + 3.1) * 0.35 + noise1(w.t * 2.3 + 9.0) * 0.12, noise1(w.t * 0.6 + 17.0) * 0.35 + noise1(w.t * 2.1 + 5.0) * 0.12];
        let ws = w.wind[0].hypot(w.wind[1]);
        let mut wind = [w.wind[0] * shear + gust[0] * ws, w.wind[1] * shear + gust[1] * ws];
        let mut wind_y = noise1(w.t * 1.3 + 41.0) * ws * 0.06;

        // ---- jet blast behind running engines and wake turbulence behind / below airborne aircraft
        let mut turb = 0.0f32;
        let mut prox = f32::MAX;
        for ac in w.aircraft.iter().filter(|a| a.phase != FlightPhase::Departed) {
            let (d, _) = airframe_distance(ac, self.pos);
            prox = prox.min(d);
            let len = ac.aircraft_type.length_m();
            let ah = ac.heading_deg.to_radians();
            let (afx, afz) = (ah.sin(), -ah.cos());
            let rel = [self.pos[0] - ac.pos[0], self.pos[2] - ac.pos[2]];
            let behind = -(rel[0] * afx + rel[1] * afz) - len * 0.5;
            let lat = (rel[0] * afz - rel[1] * afx).abs();
            let dy = self.pos[1] - ac.pos[1];
            let airborne = !matches!(
                ac.phase,
                FlightPhase::AtGateTurnaround | FlightPhase::Pushback | FlightPhase::TaxiToGate | FlightPhase::TaxiToRunway | FlightPhase::TaxiToDeIce | FlightPhase::HoldShort | FlightPhase::LineUpAndWait | FlightPhase::DeIcing
            ) && ac.pos[1] > 3.0;
            let engines_on = !matches!(ac.phase, FlightPhase::AtGateTurnaround) || ac.speed_kts > 0.5;
            if engines_on && !airborne && behind > 0.0 && behind < len * 2.5 && lat < 6.0 + behind * 0.12 && dy < 12.0 {
                // jet blast: a hot, violent stream pushing straight back along the aircraft's axis
                let k = (1.0 - behind / (len * 2.5)) * (1.0 - lat / (6.0 + behind * 0.12)) * (0.35 + 0.65 * (ac.speed_kts / 30.0).min(1.0));
                let blast = 34.0 * k;
                wind[0] -= afx * blast;
                wind[1] -= afz * blast;
                wind_y += 3.0 * k;
                turb = turb.max(k);
            } else if airborne && behind > 0.0 && behind < 260.0 && lat < 40.0 && dy < 10.0 && dy > -60.0 {
                // wake vortices: descend behind the aircraft and roll anything that flies into them
                let k = (1.0 - behind / 260.0) * (1.0 - lat / 40.0);
                wind_y -= 6.0 * k;
                turb = turb.max(k);
            }
        }
        self.prox_m = prox;
        if prox < 60.0 {
            self.warn |= WARN_PROX;
        }
        if turb > 0.05 {
            self.warn |= WARN_TURB;
        }

        // ---- flight controller: velocity command (body frame) -> tilt target
        let mut stick = self.stick;
        if forced_land {
            stick = [0.0, 0.0];
        }
        let v = [self.vel[0], self.vel[2]];
        let v_body = [v[0] * fwd[0] + v[1] * fwd[1], v[0] * rgt[0] + v[1] * rgt[1]];
        let mut v_des = [stick[0] * vmax, stick[1] * vmax * 0.8];
        // geofence: stop the drone at the edge of airport territory and push it back in
        let b = w.world.bounds;
        let fence = [b[0] - FENCE_MARGIN, b[1] - FENCE_MARGIN, b[2] + FENCE_MARGIN, b[3] + FENCE_MARGIN];
        let mut push = [0.0f32, 0.0];
        let edge = 40.0;
        let p2 = [self.pos[0], self.pos[2]];
        if p2[0] < fence[0] + edge {
            push[0] = (fence[0] + edge - p2[0]) / edge;
        }
        if p2[0] > fence[2] - edge {
            push[0] = -(p2[0] - (fence[2] - edge)) / edge;
        }
        if p2[1] < fence[1] + edge {
            push[1] = (fence[1] + edge - p2[1]) / edge;
        }
        if p2[1] > fence[3] - edge {
            push[1] = -(p2[1] - (fence[3] - edge)) / edge;
        }
        if push[0] != 0.0 || push[1] != 0.0 {
            self.warn |= WARN_FENCE;
            // remove the outward part of the command, add an inward one
            let world_des = [v_des[0] * fwd[0] + v_des[1] * rgt[0], v_des[0] * fwd[1] + v_des[1] * rgt[1]];
            let mut wd = world_des;
            for k in 0..2 {
                if push[k] != 0.0 && wd[k] * push[k] < 0.0 {
                    wd[k] = 0.0;
                }
                wd[k] += push[k].clamp(-1.5, 1.5) * 4.0;
            }
            v_des = [wd[0] * fwd[0] + wd[1] * fwd[1], wd[0] * rgt[0] + wd[1] * rgt[1]];
        }
        // feed-forward: the tilt that holds the commanded airspeed against drag (wind in the body frame), then a
        // proportional correction of the ground-speed error; gusts the controller hasn't caught yet still push it
        let air_ff = [v_des[0] - (wind[0] * fwd[0] + wind[1] * fwd[1]) * 0.85, v_des[1] - (wind[0] * rgt[0] + wind[1] * rgt[1]) * 0.85];
        let ff = |va: f32| (CD * va * va.abs() / G).atan().to_degrees();
        let kp = 2.6;
        let tilt_t = [
            (ff(air_ff[0]) + kp * (v_des[0] - v_body[0])).clamp(-tilt_max, tilt_max),
            (ff(air_ff[1]) + kp * (v_des[1] - v_body[1])).clamp(-tilt_max, tilt_max),
        ];
        // the airframe follows the target attitude with a short lag (motor spool / inertia)
        let ka = 1.0 - (-dt / 0.16).exp();
        for k in 0..2 {
            self.tilt[k] += (tilt_t[k] - self.tilt[k]) * ka;
        }
        // turbulence rattles the attitude
        if turb > 0.0 {
            self.tilt[0] += noise1(w.t * 11.0 + 1.7) * 40.0 * turb * dt * 8.0;
            self.tilt[1] += noise1(w.t * 13.0 + 7.3) * 55.0 * turb * dt * 8.0;
            self.tilt[0] = self.tilt[0].clamp(-45.0, 45.0);
            self.tilt[1] = self.tilt[1].clamp(-45.0, 45.0);
        }

        // ---- vertical: throttle commands climb rate, centred throttle holds height
        let mut vz_t = if self.up > 0.0 { self.up * if sport { 6.0 } else { 5.0 } } else { self.up * if sport { 5.0 } else { 3.5 } };
        if forced_land {
            vz_t = -2.5;
        }
        if agl > CEILING - 4.0 {
            self.warn |= WARN_ALT;
            vz_t = vz_t.min(((CEILING - agl) * 0.8).min(0.0));
        }
        if self.landed {
            if vz_t > 0.4 && !forced_land {
                self.landed = false;
                self.vel = [0.0, 0.8, 0.0];
            } else {
                // idle on the ground: nothing moves
                self.vel = [0.0; 3];
                self.tilt = [0.0, 0.0];
                return None;
            }
        }
        if self.battery <= 0.0 {
            // empty: the motors cut and it drops
            vz_t = -30.0;
        }
        let tilt_cos = self.tilt[0].to_radians().cos() * self.tilt[1].to_radians().cos();
        let az = ((vz_t - self.vel[1]) * 2.4).clamp(-7.0, 8.0) * tilt_cos.max(0.5) + (wind_y - self.vel[1]) * 0.18;
        let az = if self.battery <= 0.0 { -G } else { az };

        // ---- horizontal acceleration: thrust tilt minus drag on the air-relative velocity
        let a_fwd = G * self.tilt[0].to_radians().tan();
        let a_rgt = G * self.tilt[1].to_radians().tan();
        let va = [v[0] - wind[0], v[1] - wind[1]];
        let vas = va[0].hypot(va[1]);
        let ax = a_fwd * fwd[0] + a_rgt * rgt[0] - CD * vas * va[0];
        let azz = a_fwd * fwd[1] + a_rgt * rgt[1] - CD * vas * va[1];
        self.vel[0] += ax * dt;
        self.vel[2] += azz * dt;
        self.vel[1] += az * dt;

        // ---- integrate with collision
        let speed = (self.vel[0] * self.vel[0] + self.vel[1] * self.vel[1] + self.vel[2] * self.vel[2]).sqrt();
        let np = [self.pos[0] + self.vel[0] * dt, self.pos[1] + self.vel[1] * dt, self.pos[2] + self.vel[2] * dt];
        for ac in w.aircraft.iter().filter(|a| a.phase != FlightPhase::Departed) {
            let (d, wing) = airframe_distance(ac, np);
            if d < R {
                let fast = ac.speed_kts > 60.0;
                return Some(self.lose(np, DroneLoss::Aircraft { callsign: ac.radio_callsign.clone(), id: ac.id, engine: wing, fast }));
            }
        }
        if Self::solid_at(np, w) {
            if speed > 4.0 {
                return Some(self.lose(np, DroneLoss::Building));
            }
            // a gentle bump: stop against the wall
            self.vel = [-self.vel[0] * 0.3, self.vel[1].min(0.0) * 0.3, -self.vel[2] * 0.3];
        } else {
            self.pos = np;
        }
        let floor = self.floor_under(w);
        if self.pos[1] < floor + 0.12 {
            let vz = self.vel[1];
            self.pos[1] = floor + 0.12;
            if vz < -3.6 || vh > 6.0 {
                let why = if self.battery <= 0.0 { DroneLoss::Battery } else { DroneLoss::HardLanding };
                return Some(self.lose(self.pos, why));
            }
            if self.up <= 0.0 || forced_land {
                self.landed = true;
                self.vel = [0.0; 3];
                self.tilt = [0.0, 0.0];
            } else {
                self.vel[1] = self.vel[1].max(0.0);
            }
        }
        // camera vibration: props + airflow, more when fast / in turbulence
        self.shake = 0.04 + (vh / 18.0) * 0.10 + turb * 0.9;
        None
    }

    fn lose(&mut self, at: [f32; 3], why: DroneLoss) -> DroneLoss {
        self.active = false;
        self.crash = Some((at, 0.0));
        self.lost_cd = REPLACE_S;
        self.vel = [0.0; 3];
        why
    }

    /// Camera pose: (eye, look target, roll degrees). The 3-axis gimbal cancels most of the airframe's attitude but
    /// lets a little roll through, plus prop / airflow vibration.
    pub fn camera(&self, t: f32) -> ([f32; 3], [f32; 3], f32) {
        let j = self.shake;
        let jit = [noise1(t * 37.0) * 0.015 * j, noise1(t * 41.0 + 5.0) * 0.015 * j, noise1(t * 43.0 + 9.0) * 0.015 * j];
        let yr = (self.yaw_deg + noise1(t * 23.0 + 2.0) * 0.6 * j).to_radians();
        let pr = (self.pitch_deg + noise1(t * 29.0 + 4.0) * 0.6 * j).to_radians();
        let p = [self.pos[0] + jit[0], self.pos[1] - 0.12 + jit[1], self.pos[2] + jit[2]];
        let look = [p[0] + yr.sin() * pr.cos() * 100.0, p[1] + pr.sin() * 100.0, p[2] - yr.cos() * pr.cos() * 100.0];
        (p, look, self.tilt[1] * 0.10 + noise1(t * 31.0 + 7.0) * 0.8 * j)
    }
}
