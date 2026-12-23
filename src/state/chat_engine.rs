use crate::data::airports::{AirportDef, SpecialFeature};
use crate::state::story::{ShiftPeriod, WeatherType};
use rand::Rng;
use std::collections::{HashSet, VecDeque};

const NATO_PHONETIC: &[&str] = &[
    "Alpha", "Bravo", "Charlie", "Delta", "Echo", "Foxtrot", "Golf", "Hotel", "India", "Juliett",
    "Kilo", "Lima", "Mike", "November", "Oscar", "Papa", "Quebec", "Romeo", "Sierra", "Tango",
    "Uniform", "Victor", "Whiskey", "X-ray", "Yankee", "Zulu",
];

pub fn atis_word(letter: char) -> &'static str {
    let idx = (letter.to_ascii_uppercase() as u8).saturating_sub(b'A') as usize;
    NATO_PHONETIC.get(idx).copied().unwrap_or("Alpha")
}

#[derive(Debug, Clone)]
pub struct ChatEngine {
    recent_templates: VecDeque<u32>,
    pub swearing_enabled: bool,
    /// Callsigns that already had first contact (later calls use the abbreviated form where allowed).
    contacted: HashSet<String>,
    /// Wrong readbacks the player has not corrected yet: (callsign, instruction key, age s).
    corrections: Vec<(String, String, f32)>,
}

impl Default for ChatEngine {
    fn default() -> Self {
        Self {
            recent_templates: VecDeque::new(),
            swearing_enabled: true,
            contacted: HashSet::new(),
            corrections: Vec::new(),
        }
    }
}

impl ChatEngine {
    fn pick_unique<R: Rng>(&mut self, rng: &mut R, domain: u32, count: usize) -> usize {
        for _ in 0..8 {
            let choice = rng.gen_range(0..count);
            let key = domain * 100 + choice as u32;
            if !self.recent_templates.contains(&key) {
                self.recent_templates.push_back(key);
                if self.recent_templates.len() > 14 {
                    self.recent_templates.pop_front();
                }
                return choice;
            }
        }
        rng.gen_range(0..count)
    }

    pub fn gen_inbound_checkin<R: Rng>(
        &mut self,
        rng: &mut R,
        ap: &AirportDef,
        callsign: &str,
        rwy: &str,
        atis: char,
        altimeter: f32,
        weather: WeatherType,
        squawk: u16,
    ) -> String {
        let atis_name = atis_word(atis);
        let alt_str = format!("{:.2}", altimeter);
        let wx_remark = match weather {
            WeatherType::Fog => "breaking out near minimums",
            WeatherType::Rain => "light chop on the glidepath",
            WeatherType::Snow => "snow showers on final, braking action check requested",
            WeatherType::Thunderstorm => "deviating slightly around cells",
            WeatherType::WindShear => "reporting +/-15 kt airspeed bumps on short final",
            _ => "smooth air on approach",
        };
        let app_kind = match ap.special_feature {
            SpecialFeature::KowloonBuildingApproach => "IGS 13 Checkerboard visual",
            SpecialFeature::SteepGlideslope => "steep 5.5-degree glideslope",
            SpecialFeature::SimultaneousParallel => "parallel ILS offset",
            _ => "ILS",
        };

        let t = self.pick_unique(rng, 1, 6);
        let miles = rng.gen_range(4..=12);
        match t {
            0 => format!(
                "{} Tower, {}, {} runway {}, {} miles out, with information {}. {}.",
                ap.city, callsign, app_kind, rwy, miles, atis_name, wx_remark
            ),
            1 => format!(
                "Tower, {}, {} miles from the airport on the {} for runway {}, information {}, altimeter {}.",
                callsign, miles, app_kind, rwy, atis_name, alt_str
            ),
            2 => format!(
                "{} Tower, {}, squawking {:04}, established {} runway {}, request landing clearance.",
                ap.city, callsign, squawk, app_kind, rwy
            ),
            3 => format!(
                "{} Tower, good day, {} inbound runway {}, {}, information {} current, {}.",
                ap.city, callsign, rwy, app_kind, atis_name, wx_remark
            ),
            4 => format!(
                "Tower, {}, {} final runway {}, {}, request landing clearance.",
                callsign, app_kind, rwy, wx_remark
            ),
            _ => format!(
                "{} Tower, {}, outer marker runway {}, we have information {} and altimeter {}.",
                ap.city, callsign, rwy, atis_name, alt_str
            ),
        }
    }

    pub fn gen_ramp_ready<R: Rng>(
        &mut self,
        rng: &mut R,
        ap: &AirportDef,
        callsign: &str,
        gate: &str,
        atis: char,
        needs_deice: bool,
    ) -> String {
        let atis_name = atis_word(atis);
        if needs_deice {
            let t = self.pick_unique(rng, 2, 3);
            return match t {
                0 => format!(
                    "{} Ground, {} at Gate {} with {}, requesting push and Type IV de-icing.",
                    ap.city, callsign, gate, atis_name
                ),
                1 => format!(
                    "Ground, {} buttoned up at {} — frost on the wings, ready for pushback to the de-ice pad.",
                    callsign, gate
                ),
                _ => format!(
                    "{} ready to push from {} with Information {}, we'll need a glycol spray before departure.",
                    callsign, gate, atis_name
                ),
            };
        }
        let t = self.pick_unique(rng, 3, 5);
        match t {
            0 => format!(
                "{} Ground, {}, gate {}, information {}, ready for pushback.",
                ap.city, callsign, gate, atis_name
            ),
            1 => format!(
                "Ground, {} at gate {}, request pushback and taxi, we have {}.",
                callsign, gate, atis_name
            ),
            2 => format!(
                "{} Ground, {} ready for pushback and engine start, gate {}, information {}.",
                ap.city, callsign, gate, atis_name
            ),
            3 => format!(
                "{}, gate {}, information {}, request pushback and taxi clearance.",
                callsign, gate, atis_name
            ),
            _ => format!(
                "Ground, {}, stand {}, doors closed, ready to push, information {}.",
                callsign, gate, atis_name
            ),
        }
    }

    pub fn gen_clearance_readback<R: Rng>(
        &mut self,
        rng: &mut R,
        kind: &str,
        callsign: &str,
        rwy: &str,
        detail: &str,
        altimeter: f32,
    ) -> String {
        let t = self.pick_unique(rng, 4, 4);
        match kind {
            "LAND" => match t {
                0 => format!("Cleared to land Runway {}, altimeter {:.2}, {}.", rwy, altimeter, callsign),
                1 => format!("Copy cleared to land {}, gear down three green, {}.", rwy, callsign),
                2 => format!("Runway {}, cleared to land, we'll keep roll speed up to clear, {}.", rwy, callsign),
                _ => format!("Roger, cleared to land Runway {}, {}.", rwy, callsign),
            },
            "TAKEOFF" => match t {
                0 => format!("Cleared for takeoff Runway {}, winds copied, {}.", rwy, callsign),
                1 => format!("Rolling Runway {}, cleared for takeoff, {} — see ya!", rwy, callsign),
                2 => format!("Runway {}, cleared for immediate takeoff, advancing throttles, {}.", rwy, callsign),
                _ => format!("Cleared for takeoff {}, switching Departure airborne, {}.", rwy, callsign),
            },
            "LINEUP" => match t {
                0 => format!("Line up and wait Runway {}, {}.", rwy, callsign),
                1 => format!("Into position and hold Runway {}, {}.", rwy, callsign),
                2 => format!("Taxiing onto {} to line up and wait, {}.", rwy, callsign),
                _ => format!("Holding on Runway {}, waiting for takeoff release, {}.", rwy, callsign),
            },
            "HOLD" => match t {
                0 => format!("Holding short of Runway {}, {}.", rwy, callsign),
                1 => format!("Roger, brakes set, holding short as instructed, {}.", callsign),
                _ => format!("Wilco, stopping short of {}, {}.", rwy, callsign),
            },
            "TAXIRWY" => match t {
                0 => format!("Taxiing to Runway {} via {}, {}.", rwy, detail, callsign),
                1 => format!("Rolling to {} via {}, keeping a lookout on the apron, {}.", rwy, detail, callsign),
                _ => format!("Cleared to Runway {} via {}, {}.", rwy, detail, callsign),
            },
            "TAXIGATE" => match t {
                0 => format!("Taxiing to Gate {} via {}, {}.", detail, rwy, callsign),
                1 => format!("Clear of the active, rolling to {} on {}, {}.", detail, rwy, callsign),
                _ => format!("Following the yellow line to Gate {}, {}.", detail, callsign),
            },
            "GOAROUND" => {
                if self.swearing_enabled {
                    match t {
                        0 => format!("Shit, going around! Runway {} isn't clear, TOGA power, {}!", rwy, callsign),
                        1 => format!("Damn it, rolling TOGA off Runway {} — executing missed approach, {}!", rwy, callsign),
                        2 => format!("What the hell, we're climbing out on the go-around off {}, {}!", rwy, callsign),
                        _ => format!("Crap, aborting approach Runway {}, climbing 3,000, say heading, {}!", rwy, callsign),
                    }
                } else {
                    match t {
                        0 => format!("Going around, {}.", callsign),
                        1 => format!("Going around runway {}, {}.", rwy, callsign),
                        _ => format!("{}, going around, runway heading, 3,000.", callsign),
                    }
                }
            }
            _ => format!("Wilco, {}, {}.", detail, callsign),
        }
    }

    pub fn gen_emergency_callout<R: Rng>(
        &mut self,
        rng: &mut R,
        kind: &str,
        callsign: &str,
        rwy: &str,
    ) -> String {
        let t = self.pick_unique(rng, 9, 3);
        if self.swearing_enabled {
            match kind {
                "ENGINE_FIRE" => match t {
                    0 => format!("MAYDAY, MAYDAY, MAYDAY! Oh shit, {} squawking 7700, number 2 engine is on fire, clear runway {} now!", callsign, rwy),
                    1 => format!("Holy shit, {} lost #2 engine in a bird strike — compressor stall and fire! Priority landing {}!", callsign, rwy),
                    _ => format!("MAYDAY, MAYDAY, MAYDAY! Goddamn bird strike took out our right engine, {} squawking 7700, need trucks at runway {}!", callsign, rwy),
                },
                "GEAR" => match t {
                    0 => format!("PAN-PAN! Damn nose gear won't lock green on {} — squawking 7700, roll ARFF to Runway {}!", callsign, rwy),
                    1 => format!("Shit, {}'s nose gear indicator is stuck red! Squawking 7700, get foam on Runway {}!", callsign, rwy),
                    _ => format!("Hell of a hydraulic leak — {} showing unsafe gear! Priority Runway {}, emergency crews please!", callsign, rwy),
                },
                "MEDICAL" => match t {
                    0 => format!("MEDEVAC PRIORITY! {} squawking 7700 — passenger's crashing back there, clear us straight onto {} damn fast!", callsign, rwy),
                    1 => format!("Shit, flight attendants calling cardiac emergency on {} — 7700 set, need shortest vector to {}!", callsign, rwy),
                    _ => format!("PRIORITY! Medical crisis aboard {}, squawking 7700 — get paramedics waiting at Runway {}!", callsign, rwy),
                },
                "NORDO" => match t {
                    0 => format!("NORDO ALERT: {}'s damn VHF transceiver just died (7600) — aim that Light Gun and flash GREEN!", callsign),
                    1 => format!("Shit, {} went total radio blackout on 7600! Grab the Light Gun on the console!", callsign),
                    _ => format!("Lost every damn comm frequency on {} (squawking 7600) — watching the tower for GREEN light gun!", callsign),
                },
                "FOD" => match t {
                    0 => format!("FOD ALERT on Runway {}: Some dumbass baggage cart spilled a suitcase onto the active! Ops dispatching!", rwy),
                    1 => format!("Shit, suitcase right in the touchdown zone of Runway {}! Ops truck rolling to grab it!", rwy),
                    _ => format!("Damn bag fell straight off a tug onto Runway {} — hold short till Ops clears the FOD!", rwy),
                },
                "POWER" => match t {
                    0 => "GRID POWER LOSS! Everything just went black — hit that damn red Emergency Alarm switch to kick in the generator!".to_string(),
                    1 => "Shit, main transformer tripped! Tower cab on battery — slam the Emergency Alarm switch now!".to_string(),
                    _ => "What the hell, lost main grid power! Hit the red Emergency Alarm switch for backup generators!".to_string(),
                },
                _ => match t {
                    0 => "MICROBURST ALERT: Holy shit, +/-25 kt wind shear slamming short final! Expect go-arounds!".to_string(),
                    1 => "Windshear warning! Damn microburst sitting right over final — airspeed jumping everywhere!".to_string(),
                    _ => "Oh shit, severe microburst & downdrafts on final — +/-25 kt shear, warn inbound crews!".to_string(),
                },
            }
        } else {
            match kind {
                "ENGINE_FIRE" => format!("MAYDAY, MAYDAY, MAYDAY, {} squawking 7700, number 2 engine fire after a bird strike, requesting immediate priority landing runway {}!", callsign, rwy),
                "GEAR" => format!("PAN-PAN, PAN-PAN, PAN-PAN, {} squawking 7700, unsafe nose gear indication, requesting runway {} and fire trucks standing by!", callsign, rwy),
                "MEDICAL" => format!("MEDEVAC PRIORITY! {} squawking 7700 — ill passenger aboard, requesting direct clearance to {}!", callsign, rwy),
                "NORDO" => format!("NORDO ALERT: {} squawking 7600 — lost VHF radio! Look at them and flash GREEN Light Gun to clear!", callsign),
                "FOD" => format!("FOD ALERT on Runway {}: A rogue suitcase fell off a baggage tug! Ops truck dispatching!", rwy),
                "POWER" => "GRID POWER LOSS! Hit the red Emergency Alarm switch to kick in the backup generator!".to_string(),
                _ => "MICROBURST ALERT: Severe +/-25 kt wind shear on short final! Expect go-arounds.".to_string(),
            }
        }
    }

    pub fn gen_colleague_chatter<R: Rng>(
        &mut self,
        rng: &mut R,
        _colleague_name: &str,
        role: &str,
        ap: &AirportDef,
        ac_callsign: &str,
        taxiway: &str,
        is_heavy: bool,
        weather: WeatherType,
        shift: ShiftPeriod,
        visibility_m: i32,
        alertness: f32,
    ) -> String {
        let t = self.pick_unique(rng, 5, 6);
        if is_heavy && t == 0 {
            return format!(
                "Watch wake turbulence behind {} — give the next arrival an extra mile.",
                ac_callsign
            );
        }
        if alertness < 55.0 && t == 1 {
            if self.swearing_enabled {
                return "You look wrecked over there — grab a damn espresso before we lose separation!".to_string();
            }
            return "You're looking a bit faded over there — brew a fresh cup from the espresso counter!".to_string();
        }
        if matches!(weather, WeatherType::Thunderstorm | WeatherType::WindShear) && t == 2 {
            if self.swearing_enabled {
                return format!("This weather at {} is absolute hell today — brace for missed approaches.", ap.icao);
            }
            return format!("Heavy convective weather around {} today — stay sharp on go-arounds.", ap.icao);
        }
        match role {
            "Ground Controller" => match t {
                0 => format!("{} just crossed taxiway {} — tug crews are hustling today.", ac_callsign, taxiway),
                1 => format!("Baggage train #2 almost dropped another load near {}'s stand.", ac_callsign),
                2 => format!("Ramp supervisor says fuel and lavatory trucks are keeping up at {}.", ap.icao),
                3 => format!("Ground picture looks tidy around {}; watch for pushback conflicts.", ac_callsign),
                4 => {
                    if ap.icao == "EDDI" {
                        format!("Somebody tell those kite-flyers on runway {} there's a Cessna inbound!", ap.runways[0].designator_a)
                    } else if ap.icao == "VHHX" {
                        "You can practically see people cooking dinner in Kowloon Tong from here.".to_string()
                    } else {
                        format!("Apron traffic moving smoothly around taxiway {}.", taxiway)
                    }
                }
                _ => format!("Coordinating gate turnarounds for {}; tell me when you want them on {}.", ac_callsign, taxiway),
            },
            "Local Controller" => match t {
                0 => format!("Keeping binoculars on {} — clean spacing on final.", ac_callsign),
                1 => format!("Light gun's charged on the rail in case anyone loses VHF on this {} shift.", format!("{:?}", shift).to_lowercase()),
                2 => format!("Winds picking up slightly for {}; check the PAPI lights out the front glass.", ac_callsign),
                3 => {
                    if ap.has_shuttle() {
                        format!("Need a view from the other side? Hit the shuttle over to the second {} tower.", ap.icao)
                    } else {
                        format!("Visuals on {} look solid through the cab glass.", ac_callsign)
                    }
                }
                _ => format!("{} is tracking nicely; radar sweep looks clean.", ac_callsign),
            },
            _ => match t {
                0 => format!("Visibility holding at {}m in {:?} conditions at {}.", visibility_m, weather, ap.icao),
                1 => "Quiet professionalism, folks — keep those readbacks tight and watch the hold-short bars.".to_string(),
                2 => format!("{:?} shift traffic wave building at {} — grab a donut if you need sugar.", shift, ap.city),
                3 => format!("Remember {}'s quirk: {}.", ap.icao, ap.famous_for),
                _ => "Headquarters commended last hour's on-time movements. Keep it rolling.".to_string(),
            },
        }
    }

    pub fn gen_ground_baggage_drop<R: Rng>(&mut self, rng: &mut R, rescued: bool) -> String {
        let t = self.pick_unique(rng, 6, 3);
        if !rescued {
            if self.swearing_enabled {
                match t {
                    0 => "Ramp Baggage #2: Oh shit, took that turn too fast — suitcase just flew off Cart 2! Stopping to grab it.".to_string(),
                    1 => "Ramp Crew: Damn it, hold ramp behind Tug 2, someone's bag just bounced onto the apron!".to_string(),
                    _ => "Tug Driver: Crap, lost a red duffel off the trailer again — hopping out to grab it!".to_string(),
                }
            } else {
                match t {
                    0 => "Ramp Baggage #2: Whoa, hard left turn — suitcase bounced off Cart 2! Stopping to grab it.".to_string(),
                    1 => "Ramp Crew: Hold ramp behind Tug 2, someone's hard-shell roller just popped onto the tarmac!".to_string(),
                    _ => "Tug Driver: Hey, lost a bright red duffel off the trailer — hopping out to retrieve it!".to_string(),
                }
            }
        } else {
            match t {
                0 => "Ramp Baggage #2: Suitcase strapped back in tight. Clear behind us, rolling to the belt!".to_string(),
                1 => "Ramp Crew: Rogue bag recovered and stowed — zero FOD left on the apron.".to_string(),
                _ => "Tug Driver: Got it! Back on the tractor and heading to the terminal.".to_string(),
            }
        }
    }

    pub fn gen_handoff_or_landed<R: Rng>(&mut self, rng: &mut R, is_landing: bool, callsign: &str, rwy: &str) -> String {
        let t = self.pick_unique(rng, 7, 4);
        if is_landing {
            match t {
                0 => format!("{} down smoothly on {}, vacating high-speed.", callsign, rwy),
                1 => format!("Touchdown Runway {}, reverse thrust out, clearing active for Ground, {}.", rwy, callsign),
                2 => format!("{} clear of Runway {}, switching over to Ground.", callsign, rwy),
                _ => format!("Safe arrival on {}, taxiing off the stripe, {}.", rwy, callsign),
            }
        } else {
            match t {
                0 => format!("{} airborne off {}, over to Departure — good day!", callsign, rwy),
                1 => format!("Positive rate, gear up, {} switching Departure. Thanks for the climb!", callsign),
                2 => format!("Leaving your airspace out of {}, see you next leg, {}!", rwy, callsign),
                _ => format!("{} passing 2,500 feet, contacting Departure now.", callsign),
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Controller calls + pilot readbacks (FAA/ICAO style phraseology)
// ---------------------------------------------------------------------------------------------

/// Where a taxi route must stop.
#[derive(Debug, Clone)]
pub struct HoldShort {
    /// Runway label the hold-short point protects, when known.
    pub rwy: Option<String>,
    /// Taxi node id (spoken only when the runway is unknown).
    pub node: String,
}

/// What the player (controller) tells an aircraft.
#[derive(Debug, Clone)]
pub enum Instr {
    ClearLand { rwy: String },
    ClearTakeoff { rwy: String },
    LineUp { rwy: String },
    HoldShort { rwy: String },
    Taxi { dest_rwy: Option<String>, to_gate: Option<String>, via: Vec<String>, hold_short: Option<HoldShort> },
    CrossRunway { rwy: Option<String> },
    ContinueTaxi,
    GoAround { rwy: String },
    /// "contact tower 118.3" (facility: "tower" | "ground" | "departure" | "approach")
    Handoff { facility: String },
    DeIce { pad: String },
    EmergencyPriority { rwy: String },
    /// approach speed control / its cancellation, and a 360 for spacing
    ReduceSpeed,
    ResumeSpeed,
    Orbit,
}

impl Instr {
    fn key(&self) -> &'static str {
        match self {
            Instr::ClearLand { .. } => "land",
            Instr::ClearTakeoff { .. } => "takeoff",
            Instr::LineUp { .. } => "lineup",
            Instr::HoldShort { .. } => "hold",
            Instr::Taxi { .. } => "taxi",
            Instr::CrossRunway { .. } => "cross",
            Instr::ContinueTaxi => "continue",
            Instr::GoAround { .. } => "goaround",
            Instr::Handoff { .. } => "handoff",
            Instr::DeIce { .. } => "deice",
            Instr::EmergencyPriority { .. } => "priority",
            Instr::ReduceSpeed | Instr::ResumeSpeed => "speed",
            Instr::Orbit => "orbit",
        }
    }
    fn is_ground(&self) -> bool {
        match self {
            Instr::Taxi { .. } | Instr::CrossRunway { .. } | Instr::ContinueTaxi | Instr::DeIce { .. } => true,
            Instr::Handoff { facility } => facility == "tower",
            _ => false,
        }
    }
    fn badge(&self) -> &'static str {
        match self {
            Instr::ClearLand { .. } | Instr::EmergencyPriority { .. } => "CLEARANCE",
            Instr::ClearTakeoff { .. } => "TAKEOFF",
            Instr::LineUp { .. } => "LINE UP",
            Instr::HoldShort { .. } => "HOLD",
            Instr::GoAround { .. } => "GO AROUND",
            Instr::Handoff { .. } => "HANDOFF",
            Instr::DeIce { .. } => "DE-ICE",
            Instr::ReduceSpeed | Instr::ResumeSpeed => "SPEED",
            Instr::Orbit => "360",
            _ => "GROUND",
        }
    }
}

pub struct ExchangeCtx<'a> {
    pub ap: &'a AirportDef,
    /// Radio callsign as the aircraft carries it, e.g. "UNITED 456 Heavy".
    pub callsign: &'a str,
    pub wind_dir_deg: f32,
    pub wind_kts: f32,
    pub altimeter: f32,
    pub atis: char,
    /// `state.difficulty.level` (>= 0.7 allows wrong readbacks).
    pub difficulty: f32,
}

/// A controller call and the pilot's readback, to be pushed in this order.
#[derive(Debug, Clone)]
pub struct Exchange {
    /// "Tower" or "Ground".
    pub speaker: &'static str,
    pub badge: String,
    pub call: String,
    pub readback: String,
    /// The pilot read something back wrongly (the player has to repeat the instruction to correct it).
    pub wrong: bool,
    /// This exchange corrected an earlier wrong readback.
    pub corrected: bool,
}

/// "UNITED 456 Heavy" -> "United 456 Heavy"; short words (KLM) and registrations stay upper case.
pub fn fmt_callsign(cs: &str) -> String {
    cs.split_whitespace()
        .map(|w| {
            let has_digit = w.chars().any(|c| c.is_ascii_digit());
            if has_digit || w.len() <= 3 {
                w.to_string()
            } else {
                let mut c = w.chars();
                let f = c.next().unwrap().to_uppercase().to_string();
                f + &c.as_str().to_lowercase()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_registration(cs: &str) -> bool {
    !cs.contains(' ') && cs.len() >= 4 && cs.chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false) && cs.chars().any(|c| c.is_ascii_digit())
}

fn cap_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn wind_phrase(dir: f32, kts: f32) -> String {
    if kts < 3.0 {
        "wind calm".to_string()
    } else {
        let mut d = ((dir / 10.0).round() as i32 * 10).rem_euclid(360);
        if d == 0 {
            d = 360;
        }
        format!("wind {:03} at {}", d, kts.round() as i32)
    }
}

/// Deterministic, plausible frequency per airport and facility, e.g. 118.3 / 121.9.
pub fn airport_freq(ap: &AirportDef, facility: &str) -> String {
    let h = ap.icao.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let f = match facility {
        "tower" => 118.0 + (h % 99) as f32 * 0.1,
        "ground" => 121.6 + ((h / 7) % 4) as f32 * 0.1,
        "approach" => 119.0 + ((h / 11) % 90) as f32 * 0.1,
        _ => 124.0 + ((h / 13) % 110) as f32 * 0.1,
    };
    format!("{:.1}", f)
}

impl ChatEngine {
    /// Advance the "uncorrected wrong readback" timers; returns callsigns whose error was never corrected.
    pub fn tick_corrections(&mut self, dt: f32) -> Vec<String> {
        let mut expired = Vec::new();
        for c in &mut self.corrections {
            c.2 += dt;
        }
        self.corrections.retain(|c| {
            if c.2 > 25.0 {
                expired.push(c.0.clone());
                false
            } else {
                true
            }
        });
        expired
    }

    fn wrong_runway<R: Rng>(rng: &mut R, ap: &AirportDef, rwy: &str) -> String {
        let mut all: Vec<&str> = Vec::new();
        for r in ap.runways {
            all.push(r.designator_a);
            all.push(r.designator_b);
        }
        all.retain(|d| *d != rwy && !d.is_empty());
        if all.is_empty() {
            return rwy.to_string();
        }
        all[rng.gen_range(0..all.len())].to_string()
    }

    /// Generate the controller's call and the pilot's readback for one player instruction.
    pub fn gen_exchange<R: Rng>(&mut self, rng: &mut R, ctx: &ExchangeCtx, instr: &Instr) -> Exchange {
        let full = fmt_callsign(ctx.callsign);
        let first = !self.contacted.contains(ctx.callsign);
        self.contacted.insert(ctx.callsign.to_string());
        if self.contacted.len() > 200 {
            self.contacted.clear();
        }
        let cs = if !first && is_registration(&full) { full[full.len() - 3..].to_string() } else { full.clone() };
        let key = instr.key();
        let was_wrong = self.corrections.iter().any(|c| c.0 == ctx.callsign && c.1 == key);
        self.corrections.retain(|c| c.0 != ctx.callsign);

        let wind = wind_phrase(ctx.wind_dir_deg, ctx.wind_kts);
        let v = self.pick_unique(rng, 10, 3);
        let ap = ctx.ap;
        let hold_text = |h: &HoldShort| match &h.rwy {
            Some(r) => format!("hold short of runway {}", r),
            None => format!("hold short at {}", h.node),
        };
        let taxi_text = |dest_rwy: &Option<String>, to_gate: &Option<String>, via: &[String], hs: &Option<HoldShort>| {
            let prefix = dest_rwy.as_ref().map(|r| format!("runway {}, ", r)).unwrap_or_default();
            let via_s = via.join(", ");
            let body = match (to_gate, via.is_empty()) {
                (Some(g), true) => format!("taxi to gate {}", g),
                (Some(g), false) => format!("taxi to gate {} via {}", g, via_s),
                (None, true) => "taxi via the ramp".to_string(),
                (None, false) => format!("taxi via {}", via_s),
            };
            let hold = hs.as_ref().map(|h| format!(", {}", hold_text(h))).unwrap_or_default();
            (prefix, body, hold)
        };

        // possibly wrong readback at high difficulty (never when correcting a previous error)
        let can_err = ctx.difficulty >= 0.7 && !was_wrong && rng.gen_bool(0.25);
        let mut wrong = false;
        let (call, readback): (String, String) = match instr {
            Instr::ClearLand { rwy } => {
                let call = match v {
                    0 => format!("{cs}, {wind}, runway {rwy}, cleared to land."),
                    1 => format!("{cs}, runway {rwy}, cleared to land, {wind}."),
                    _ => format!("{cs}, {wind}, runway {rwy} cleared to land."),
                };
                let rb_rwy = if can_err { wrong = true; Self::wrong_runway(rng, ap, rwy) } else { rwy.clone() };
                let rb = if rng.gen_bool(0.5) { format!("Cleared to land runway {rb_rwy}, {cs}.") } else { format!("Runway {rb_rwy}, cleared to land, {cs}.") };
                (call, rb)
            }
            Instr::ClearTakeoff { rwy } => {
                let call = if v == 0 { format!("{cs}, {wind}, runway {rwy}, cleared for takeoff.") } else { format!("{cs}, runway {rwy}, {wind}, cleared for takeoff.") };
                let rb_rwy = if can_err { wrong = true; Self::wrong_runway(rng, ap, rwy) } else { rwy.clone() };
                (call, format!("Runway {rb_rwy}, cleared for takeoff, {cs}."))
            }
            Instr::LineUp { rwy } => {
                let rb_rwy = if can_err { wrong = true; Self::wrong_runway(rng, ap, rwy) } else { rwy.clone() };
                (format!("{cs}, runway {rwy}, line up and wait."), format!("Runway {rb_rwy}, line up and wait, {cs}."))
            }
            Instr::HoldShort { rwy } => {
                let rb_rwy = if can_err { wrong = true; Self::wrong_runway(rng, ap, rwy) } else { rwy.clone() };
                (format!("{cs}, hold short of runway {rwy}."), format!("Hold short of runway {rb_rwy}, {cs}."))
            }
            Instr::Taxi { dest_rwy, to_gate, via, hold_short } => {
                let (p, b, h) = taxi_text(dest_rwy, to_gate, via, hold_short);
                let call = format!("{cs}, {p}{b}{h}.");
                let (mut rdest, mut rvia) = (dest_rwy.clone(), via.to_vec());
                if can_err {
                    if let Some(r) = dest_rwy {
                        rdest = Some(Self::wrong_runway(rng, ap, r));
                        wrong = true;
                    } else if let Some(l) = rvia.iter_mut().find(|t| t.len() == 1 && t.chars().all(|c| c.is_ascii_uppercase() && c != 'Z')) {
                        let c = l.chars().next().unwrap();
                        *l = ((c as u8 + 1) as char).to_string();
                        wrong = true;
                    }
                }
                let (p2, b2, h2) = taxi_text(&rdest, to_gate, &rvia, hold_short);
                (call, format!("{}{}{}, {cs}.", cap_first(&p2), if p2.is_empty() { cap_first(&b2) } else { b2 }, h2))
            }
            Instr::CrossRunway { rwy } => {
                let r = rwy.clone().map(|r| format!("runway {r}")).unwrap_or_else(|| "the runway".to_string());
                let rb_r = if can_err && rwy.is_some() {
                    wrong = true;
                    format!("runway {}", Self::wrong_runway(rng, ap, rwy.as_deref().unwrap_or("")))
                } else {
                    r.clone()
                };
                (format!("{cs}, cross {r}."), format!("Cross {rb_r}, {cs}."))
            }
            Instr::ContinueTaxi => (format!("{cs}, continue taxi."), if v == 0 { format!("Continue taxi, {cs}.") } else { format!("Continuing, {cs}.") }),
            Instr::GoAround { rwy } => {
                let rb = if self.swearing_enabled && rng.gen_bool(0.3) {
                    format!("Going around — damn, runway {rwy} isn't clear! Runway heading, 3,000, {cs}.")
                } else {
                    format!("Going around, runway heading, 3,000, {cs}.")
                };
                (format!("{cs}, go around, fly runway heading, climb and maintain 3,000."), rb)
            }
            Instr::Handoff { facility } => {
                let f = airport_freq(ap, facility);
                (format!("{cs}, contact {facility} {f}, good day."), format!("Contact {facility} {f}, good day, {cs}."))
            }
            Instr::DeIce { pad } => (format!("{cs}, taxi to de-icing pad {pad}."), format!("Taxi to de-icing pad {pad}, {cs}.")),
            Instr::EmergencyPriority { rwy } => (
                format!("{cs}, roger, emergency priority granted, runway {rwy}, cleared to land, emergency services standing by."),
                format!("Cleared to land runway {rwy}, {cs}."),
            ),
            Instr::ReduceSpeed => (
                if v == 0 { format!("{cs}, reduce to final approach speed, traffic ahead on final.") } else { format!("{cs}, reduce speed, final approach speed, for spacing.") },
                format!("Reduce to final approach speed, {cs}."),
            ),
            Instr::ResumeSpeed => (format!("{cs}, cancel speed control."), format!("Cancel speed control, {cs}.")),
            Instr::Orbit => (
                format!("{cs}, turn right three sixty for spacing, traffic ahead on final."),
                if v == 0 { format!("Right three sixty for spacing, {cs}.") } else { format!("Turn right three sixty, {cs}.") },
            ),
        };

        let (call, readback) = if was_wrong {
            (format!("{cs}, negative. {}", call.strip_prefix(&format!("{cs}, ")).map(|r| cap_first(r)).unwrap_or(call.clone())), format!("Sorry, {}", {
                let r = readback.clone();
                let mut c = r.chars();
                match c.next() { Some(f) => f.to_lowercase().collect::<String>() + c.as_str(), None => r }
            }))
        } else {
            (call, readback)
        };
        if wrong {
            self.corrections.push((ctx.callsign.to_string(), key.to_string(), 0.0));
        }
        Exchange { speaker: if instr.is_ground() { "Ground" } else { "Tower" }, badge: instr.badge().to_string(), call, readback, wrong, corrected: was_wrong }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::airports::find_airport;
    use rand::rngs::StdRng;
    use rand::SeedableRng;
    use std::collections::HashSet;

    #[test]
    fn chat_engine_generates_varied_non_repetitive_lines() {
        let mut eng = ChatEngine::default();
        let mut rng = StdRng::seed_from_u64(99);
        let ap = find_airport("KSFO").unwrap();
        let mut seen = HashSet::new();
        for _ in 0..10 {
            seen.insert(eng.gen_inbound_checkin(&mut rng, ap, "UNITED 889 Heavy", "28R", 'C', 29.96, WeatherType::Fog, 4312));
        }
        assert!(seen.len() >= 5, "Expected >=5 distinct lines, got {}", seen.len());
    }

    #[test]
    fn chat_engine_swearing_toggle_gates_profanity() {
        let mut eng = ChatEngine::default();
        let mut rng = StdRng::seed_from_u64(77);
        let swear_words = ["shit", "damn", "hell", "crap", "dumbass"];

        eng.swearing_enabled = false;
        for kind in ["ENGINE_FIRE", "GEAR", "MEDICAL", "NORDO", "FOD", "POWER", "MICROBURST"] {
            for _ in 0..4 {
                let s = eng.gen_emergency_callout(&mut rng, kind, "UAL889", "28R").to_lowercase();
                assert!(
                    !swear_words.iter().any(|w| s.contains(w)),
                    "Clean mode should never emit profanity, got: {s}"
                );
            }
        }

        eng.swearing_enabled = true;
        let mut saw_profanity = false;
        for kind in ["ENGINE_FIRE", "GEAR", "MEDICAL", "NORDO", "FOD", "POWER", "MICROBURST"] {
            let s = eng.gen_emergency_callout(&mut rng, kind, "UAL889", "28R").to_lowercase();
            if swear_words.iter().any(|w| s.contains(w)) {
                saw_profanity = true;
                break;
            }
        }
        assert!(saw_profanity, "Swearing ON mode must emit profanity on bad events");
    }

    #[test]
    fn caption_queue_is_half_duplex() {
        use crate::state::captions::{CaptionCategory, CaptionQueue};
        let mut q = CaptionQueue::default();
        q.push_paced("UAL889", "APP", CaptionCategory::Radio, "First long radio transmission on approach", 6.0, 1020.0, false, false);
        q.push_paced("DAL104", "APP", CaptionCategory::Radio, "Second queued radio call", 6.0, 1020.0, false, true);
        q.tick(0.1);
        assert_eq!(q.active.len(), 1);
        assert_eq!(q.pending.len(), 1);
        q.push_paced("SWA412", "BREAK", CaptionCategory::Radio, "Southwest 412 ready", 5.0, 1020.0, true, true);
        q.tick(0.1);
        assert_eq!(q.active.len(), 1, "nobody steps on anybody");
        assert!(!q.active[0].text.contains("STEPPED"));
        assert!(!q.active[0].interrupted);
    }

    fn ctx<'a>(ap: &'a AirportDef, cs: &'a str, diff: f32) -> ExchangeCtx<'a> {
        ExchangeCtx { ap, callsign: cs, wind_dir_deg: 272.0, wind_kts: 11.0, altimeter: 29.98, atis: 'C', difficulty: diff }
    }

    #[test]
    fn controller_calls_use_proper_phraseology() {
        let mut eng = ChatEngine::default();
        let mut rng = StdRng::seed_from_u64(5);
        let ap = find_airport("KSFO").unwrap();
        let rwy = ap.runways[0].designator_a.to_string();
        let x = eng.gen_exchange(&mut rng, &ctx(ap, "UNITED 456 Heavy", 0.2), &Instr::ClearLand { rwy: rwy.clone() });
        assert!(x.call.starts_with("United 456 Heavy") || x.call.contains("cleared to land"), "{}", x.call);
        assert!(x.call.contains("cleared to land") && x.call.contains(&rwy) && x.call.contains("wind 270 at 11"), "{}", x.call);
        assert!(x.readback.to_lowercase().contains("cleared to land") && x.readback.contains(&rwy) && x.readback.contains("Heavy"), "{}", x.readback);
        assert!(!x.wrong);
        let t = eng.gen_exchange(
            &mut rng,
            &ctx(ap, "DELTA 12", 0.2),
            &Instr::Taxi { dest_rwy: Some(rwy.clone()), to_gate: None, via: vec!["A".into(), "B".into()], hold_short: Some(HoldShort { rwy: Some("28L".into()), node: "T4".into() }) },
        );
        assert!(t.call.contains("taxi via A, B") && t.call.contains("hold short of runway 28L"), "{}", t.call);
        assert!(t.readback.contains("taxi via A, B") && t.readback.contains("hold short of runway 28L"), "{}", t.readback);
        assert_eq!(t.speaker, "Ground");
        let calm = eng.gen_exchange(&mut rng, &ExchangeCtx { wind_kts: 1.0, ..ctx(ap, "DELTA 12", 0.2) }, &Instr::ClearTakeoff { rwy: rwy.clone() });
        assert!(calm.call.contains("wind calm") && calm.call.contains("cleared for takeoff"), "{}", calm.call);
        let h = eng.gen_exchange(&mut rng, &ctx(ap, "DELTA 12", 0.2), &Instr::Handoff { facility: "tower".into() });
        assert!(h.call.contains("contact tower 1") && h.readback.to_lowercase().contains("contact tower"), "{}", h.call);
    }

    #[test]
    fn high_difficulty_produces_correctable_wrong_readbacks() {
        let mut eng = ChatEngine::default();
        let mut rng = StdRng::seed_from_u64(11);
        let ap = find_airport("KSFO").unwrap();
        let rwy = ap.runways[0].designator_a.to_string();
        let mut wrong_seen = 0;
        for i in 0..80 {
            let cs = format!("UNITED {}", 100 + i);
            let x = eng.gen_exchange(&mut rng, &ctx(ap, &cs, 0.9), &Instr::ClearLand { rwy: rwy.clone() });
            if x.wrong {
                wrong_seen += 1;
                assert!(!x.readback.contains(&format!("runway {}", rwy)) || x.readback.contains("negative"), "{}", x.readback);
                let fix = eng.gen_exchange(&mut rng, &ctx(ap, &cs, 0.9), &Instr::ClearLand { rwy: rwy.clone() });
                assert!(fix.corrected && !fix.wrong && fix.call.to_lowercase().contains("negative"), "{}", fix.call);
                assert!(fix.readback.contains(&rwy));
            }
        }
        assert!(wrong_seen >= 2, "expected some wrong readbacks at high difficulty, got {wrong_seen}");
        let mut eng = ChatEngine::default();
        for i in 0..80 {
            let cs = format!("UNITED {}", 100 + i);
            assert!(!eng.gen_exchange(&mut rng, &ctx(ap, &cs, 0.3), &Instr::ClearLand { rwy: rwy.clone() }).wrong);
        }
    }

    #[test]
    fn registration_callsigns_are_abbreviated_after_first_contact() {
        let mut eng = ChatEngine::default();
        let mut rng = StdRng::seed_from_u64(1);
        let ap = find_airport("KSFO").unwrap();
        let a = eng.gen_exchange(&mut rng, &ctx(ap, "N123AB", 0.1), &Instr::ContinueTaxi);
        let b = eng.gen_exchange(&mut rng, &ctx(ap, "N123AB", 0.1), &Instr::ContinueTaxi);
        assert!(a.call.contains("N123AB"), "{}", a.call);
        assert!(b.call.contains("3AB") && !b.call.contains("N123AB"), "{}", b.call);
    }
}
