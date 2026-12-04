use crate::data::airports::{AirportDef, SpecialFeature};
use crate::state::story::{ShiftPeriod, WeatherType};
use rand::Rng;
use std::collections::VecDeque;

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
}

impl Default for ChatEngine {
    fn default() -> Self {
        Self {
            recent_templates: VecDeque::new(),
            swearing_enabled: true,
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
        match t {
            0 => format!(
                "{} Tower, {} established {} Runway {}, with Information {}, {}.",
                ap.city, callsign, app_kind, rwy, atis_name, wx_remark
            ),
            1 => format!(
                "Tower, good day, {} 6 miles out on the {} for {}, altimeter {}, have {}.",
                callsign, app_kind, rwy, alt_str, atis_name
            ),
            2 => format!(
                "{} Tower, {} squawking {:04}, descending on {} Runway {} — request landing clearance.",
                ap.city, callsign, squawk, app_kind, rwy
            ),
            3 => format!(
                "{} inbound Runway {}, {}, Information {} current, {}.",
                callsign, rwy, app_kind, atis_name, wx_remark
            ),
            4 => format!(
                "Checking in on Tower, {} on {} final for {}, {} — ready for landing clearance.",
                callsign, app_kind, rwy, wx_remark
            ),
            _ => format!(
                "{} Tower, {} crossing outer marker Runway {}, we've got {} and {} on the box.",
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
                "{} Ground, {} at {}, doors closed, Information {} copied, ready to push.",
                ap.city, callsign, gate, atis_name
            ),
            1 => format!(
                "Ground, {} at Gate {}, tug is hooked up — request pushback and taxi.",
                callsign, gate
            ),
            2 => format!(
                "{} Ground, {} ready for engine start at {}, we have {}.",
                ap.city, callsign, gate, atis_name
            ),
            3 => format!(
                "{} requesting push and clearance to the active from Stand {}.",
                callsign, gate
            ),
            _ => format!(
                "Ramp to Ground, {} at {}, transponder set, ready to roll with {}.",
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
                        0 => format!("Going around! TOGA power set, climbing 3,000, {}!", callsign),
                        1 => format!("Roger, executing missed approach Runway {}, gear coming up, {}.", rwy, callsign),
                        _ => format!("Climbing out on the go-around, say heading for vectors, {}.", callsign),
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
                    0 => format!("MAYDAY MAYDAY! Oh shit, {} squawking 7700 — #2 engine's on fire, clear Runway {} now!", callsign, rwy),
                    1 => format!("Holy shit, {} lost #2 engine in a bird strike — compressor stall and fire! Priority landing {}!", callsign, rwy),
                    _ => format!("MAYDAY! Goddamn bird strike took out our right engine, {} squawking 7700 — need trucks at Runway {}!", callsign, rwy),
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
                "ENGINE_FIRE" => format!("MAYDAY MAYDAY! {} squawking 7700 — #2 engine fire / bird strike, requesting immediate priority landing Runway {}!", callsign, rwy),
                "GEAR" => format!("PAN-PAN! {} squawking 7700 — unsafe nose gear indication, requesting emergency Runway {} & ARFF standing by!", callsign, rwy),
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
                        "Somebody tell those kite-flyers on Runway 27R there's a Cessna inbound!".to_string()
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

    pub fn gen_interruption_callout<R: Rng>(&mut self, rng: &mut R, callsign: &str) -> String {
        let t = self.pick_unique(rng, 8, 3);
        if self.swearing_enabled {
            match t {
                0 => format!("Break, break! Damn frequency is jammed — {} stepping in, say again Tower?", callsign),
                1 => format!("Two at once! Hell, blocked transmission — {} standing by, go ahead!", callsign),
                _ => format!("Shit, stepped on again — {} checking in, did you copy our last?", callsign),
            }
        } else {
            match t {
                0 => format!("Break, break! {} stepping on frequency — say again, Tower?", callsign),
                1 => format!("Two at once! {} — sorry, go ahead after that last station!", callsign),
                _ => format!("Blocked transmission — {} checking in, did you copy our last?", callsign),
            }
        }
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
    fn caption_queue_paces_and_supports_interruptions() {
        use crate::state::captions::{CaptionCategory, CaptionQueue};
        let mut q = CaptionQueue::default();
        q.push_paced("UAL889", "APP", CaptionCategory::Radio, "First long radio transmission on approach", 6.0, 1020.0, false, false);
        q.push_paced("DAL104", "APP", CaptionCategory::Radio, "Second queued radio call", 6.0, 1020.0, false, false);
        q.tick(0.1);
        assert_eq!(q.active.len(), 1);
        assert_eq!(q.pending.len(), 1);

        // Rare interruption truncates active radio call with [STEPPED ON]
        q.push_paced("SWA412", "BREAK", CaptionCategory::Radio, "Break break! Southwest 412 stepped on!", 5.0, 1020.0, true, true);
        assert_eq!(q.active.len(), 2);
        assert!(q.active[0].interrupted);
        assert!(q.active[0].text.contains("[STEPPED ON]"));
        assert_eq!(q.active[1].sfx_kind, "stepped_on");
    }
}
