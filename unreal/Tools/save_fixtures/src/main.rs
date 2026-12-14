//! Generates golden fixtures from the REAL Rust game code (state/, chat_engine, captions, normaliser) for the plain-C++
//! port in `unreal/Source/DasFluglotsen/Dfl`. The game modules are compiled straight from `src/`, nothing is copied.
//!
//! Usage:  DFL_ASSETS=<repo>/assets cargo run --release -- <output_dir>
//! Output: save_codes.json, rng.json, chat.json, captions.json, speech.json, story.json

#[path = "../../../../src/data/mod.rs"]
#[allow(dead_code)]
mod data;
#[path = "audio_shim.rs"]
#[allow(dead_code)]
mod audio;
#[path = "../../../../src/state/mod.rs"]
#[allow(dead_code)]
mod state;

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use data::airports::{all_airports, find_airport, AirportDef};
use rand::rngs::StdRng;
use rand::{Rng, RngCore, SeedableRng};
use serde_json::{json, Value};
use state::captions::{estimate_speech_s, CaptionCategory, CaptionQueue, SpeakerKind, TxPriority, TxRequest};
use state::chat_engine::{airport_freq, fmt_callsign, ChatEngine, ExchangeCtx, HoldShort, Instr};
use state::story::{get_chapter, ShiftPeriod, WeatherType};
use state::upgrades::{upgrade_cost, UpgradeId, UPGRADES};
use state::{GameMode, GameState, LogKind};
use std::{fs, path::PathBuf};

fn write(dir: &PathBuf, name: &str, v: &Value) {
    let big = matches!(name, "captions.json" | "chat.json" | "speech.json");
    let text = if big { serde_json::to_string(v).unwrap() } else { serde_json::to_string_pretty(v).unwrap() };
    fs::write(dir.join(name), text + "\n").expect("write fixture");
}

fn profile_json(st: &GameState) -> Value {
    let p = &st.profile;
    let mut un: Vec<&String> = p.unlocked_airports.iter().collect();
    un.sort();
    let mut up: Vec<(String, u8)> = p.upgrades.iter().map(|(k, v)| (format!("{:?}", k), *v)).collect();
    up.sort();
    json!({
        "callsign": p.callsign, "rank": p.rank, "xp": p.xp, "budget": p.budget,
        "reputation": p.reputation as f64, "alertness": p.alertness as f64,
        "unlocked": un, "upgrades": up.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
        "story_chapter": p.story_chapter, "story_completed": p.story_completed,
        "total_landings": p.total_landings, "total_takeoffs": p.total_takeoffs,
        "total_emergencies_handled": p.total_emergencies_handled, "total_bags_rescued": p.total_bags_rescued,
        "swearing_enabled": p.swearing_enabled,
    })
}

fn state_json(st: &GameState) -> Value {
    json!({
        "mode": format!("{:?}", st.mode), "current_airport": st.current_airport,
        "time_of_day_hours": st.time_of_day_hours as f64, "weather": format!("{:?}", st.weather),
        "shift_period": format!("{:?}", st.shift_period), "shift_movements": st.shift_movements,
        "story_chapter_state": st.profile.story_chapter, "first_tower_entry_seen": st.first_tower_entry_seen,
        "story_ending_triggered": st.story_ending_triggered,
        "swearing_engine": st.chat_engine.swearing_enabled,
        "profile": profile_json(st),
    })
}

fn digest(st: &GameState) -> Value {
    json!({
        "active": st.captions.active.iter().map(|c| json!([c.speaker, c.badge, c.text, c.total_s as f64, cat_name(c.category)])).collect::<Vec<_>>(),
        "pending": st.captions.pending.iter().map(|c| json!([c.speaker, c.badge, c.text, c.duration_s as f64, cat_name(c.category)])).collect::<Vec<_>>(),
    })
}

fn last_caption(st: &GameState) -> Value {
    // push_caption on a fresh queue: tick once so the (System) caption lands in `active`
    match st.captions.active.last() {
        Some(c) => json!({"speaker": c.speaker, "badge": c.badge, "text": c.text, "total_s": c.total_s as f64}),
        None => Value::Null,
    }
}

fn save_cases() -> Value {
    let mut cases = vec![];
    let mut add = |name: &str, st: &GameState| {
        let code = st.export_save_code();
        let json_text = String::from_utf8(B64.decode(code.trim_start_matches("DFL1:")).unwrap()).unwrap();
        let mut loaded = GameState::default();
        loaded.import_save_code(&code).expect("import");
        cases.push(json!({"name": name, "code": code, "json": json_text, "imported": state_json(&loaded), "welcome": last_caption(&loaded)}));
    };

    let mut st = GameState::default();
    add("default", &st);

    st.start_freeform("VHHX", Some(20.25), Some(WeatherType::Rain));
    st.profile.budget = 4321;
    st.profile.xp = 999;
    add("freeform_vhhx_rain", &st);

    let mut st = GameState::default();
    st.start_story_chapter(3);
    st.profile.upgrades.insert(UpgradeId::ExpressDeIce, 2);
    st.profile.reputation = 87.3333;
    st.profile.alertness = 61.5;
    st.profile.callsign = "Tower \"Zed\" \\ Ünï".to_string();
    st.profile.swearing_enabled = false;
    st.shift_movements = 3;
    st.time_of_day_hours = 16.123457;
    st.profile.update_rank();
    add("story3_one_upgrade_odd_callsign", &st);

    let mut st = GameState::default();
    st.start_story_chapter(5);
    for (i, u) in UPGRADES.iter().enumerate() {
        st.profile.upgrades.insert(u.id, (i % 3) as u8 + 1);
    }
    st.profile.xp = 2500;
    st.profile.budget = 12;
    st.profile.total_landings = 41;
    st.profile.total_takeoffs = 37;
    st.profile.total_emergencies_handled = 5;
    st.profile.total_bags_rescued = 9;
    st.profile.update_rank();
    st.weather = WeatherType::WindShear;
    st.shift_period = ShiftPeriod::Night;
    add("story5_all_upgrades_windshear_night", &st);

    let mut st = GameState::default();
    st.start_story_chapter(1);
    for ch in 1..=7u8 {
        let target = get_chapter(ch).unwrap().target_movements;
        for i in 0..target {
            st.record_movement(i % 2 == 0);
        }
    }
    add("story_completed_all_airports", &st);

    let mut st = GameState::default();
    st.profile.reputation = 0.1;
    st.profile.alertness = 15.0;
    st.time_of_day_hours = 0.0;
    st.weather = WeatherType::Thunderstorm;
    st.shift_period = ShiftPeriod::Morning;
    add("landing_mode_loads_as_freeform", &st);

    let mut st = GameState::default();
    st.start_freeform("KJFK", Some(23.99), Some(WeatherType::Snow));
    st.profile.xp = 6000;
    st.profile.budget = 4_000_000_000;
    st.profile.reputation = 100.0;
    st.profile.update_rank();
    add("big_numbers_chief_rank", &st);

    // legacy / hand-made codes
    let legacy_json = r#"{"version":1,"mode":"Story","current_airport":"KSAN","time_of_day_hours":10.5,"weather":"Cloudy","shift_period":"Morning","shift_movements":2,"profile":{"callsign":"OLD","rank":"Trainee Controller","xp":10,"budget":20,"reputation":50.0,"alertness":90.0,"unlocked_airports":["KSAN"],"upgrades":{"AdvancedRadar":1},"story_chapter":2,"story_completed":false,"total_landings":1,"total_takeoffs":1,"total_emergencies_handled":0,"total_bags_rescued":0}}"#;
    let code = format!("DFL1:{}", B64.encode(legacy_json.as_bytes()));
    let mut loaded = GameState::default();
    loaded.import_save_code(&code).expect("legacy import");
    cases.push(json!({"name": "legacy_no_swearing_field", "code": code, "json": legacy_json, "imported": state_json(&loaded), "welcome": last_caption(&loaded), "legacy": true}));

    // whitespace around the code is trimmed
    let st = GameState::default();
    let padded = format!("  \n{}\r\n ", st.export_save_code());
    let mut loaded = GameState::default();
    loaded.import_save_code(&padded).expect("padded import");
    cases.push(json!({"name": "padded_default", "code": padded, "json": "", "imported": state_json(&loaded), "welcome": last_caption(&loaded), "legacy": true}));

    // failures
    let mut bad = vec![];
    let mut try_bad = |name: &str, code: &str| {
        let mut st = GameState::default();
        let e = st.import_save_code(code).err().unwrap_or_default();
        bad.push(json!({"name": name, "code": code, "error": e, "state_untouched": state_json(&st)}));
    };
    try_bad("no_prefix", "hello");
    try_bad("empty", "");
    try_bad("wrong_prefix", "DFL2:e30=");
    try_bad("bad_base64", "DFL1:!!!notbase64***");
    try_bad("not_json", &format!("DFL1:{}", B64.encode(b"garbage")));
    try_bad("missing_fields", &format!("DFL1:{}", B64.encode(br#"{"version":1}"#)));
    try_bad("bad_enum", &format!("DFL1:{}", B64.encode(legacy_json.replace("\"Story\"", "\"Nope\"").as_bytes())));

    json!({ "cases": cases, "bad": bad })
}

fn rng_golden() -> Value {
    let mut out = vec![];
    for seed in [0u64, 1, 99, 42_1337, 0xDEADBEEFCAFEBABE] {
        let mut r = StdRng::seed_from_u64(seed);
        let u32s: Vec<u32> = (0..10).map(|_| r.next_u32()).collect();
        let u64s: Vec<u64> = (0..5).map(|_| r.next_u64()).collect();
        let mut r = StdRng::seed_from_u64(seed);
        // mixed usage mirroring the chat engine: usize ranges, i32 inclusive ranges, bools
        let mut mixed = vec![];
        for i in 0..200usize {
            match i % 4 {
                0 => mixed.push(json!(r.gen_range(0..(3 + i % 5)) as u64)),
                1 => mixed.push(json!(r.gen_range(4..=12) as i64)),
                2 => mixed.push(json!(r.gen_bool(0.25))),
                _ => mixed.push(json!(r.gen_bool(0.3))),
            }
        }
        // crosses the 64-word buffer boundary many times
        let mut r2 = StdRng::seed_from_u64(seed);
        let long: Vec<u32> = (0..300).map(|_| r2.next_u32()).collect();
        let tail: Vec<u32> = long[250..260].to_vec();
        out.push(json!({"seed": seed.to_string(), "u32": u32s, "u64": u64s.iter().map(|v| v.to_string()).collect::<Vec<_>>(), "mixed": mixed, "u32_250_260": tail, "u32_299": long[299]}));
    }
    json!(out)
}

fn weather_name(w: WeatherType) -> String {
    format!("{:?}", w)
}
fn weather_from(s: &str) -> WeatherType {
    match s {
        "Clear" => WeatherType::Clear,
        "Cloudy" => WeatherType::Cloudy,
        "Rain" => WeatherType::Rain,
        "Fog" => WeatherType::Fog,
        "Snow" => WeatherType::Snow,
        "Thunderstorm" => WeatherType::Thunderstorm,
        _ => WeatherType::WindShear,
    }
}

fn chat_golden() -> Value {
    let mut sessions = vec![];

    // ---- session 1: every simple generator, swearing on/off, several airports -------------------------------
    for (seed, icao, swear) in [(99u64, "KSFO", true), (7, "VHHX", false), (3, "EDDI", true), (11, "LSGG", false), (5, "EGLL", true), (21, "KATL", true)] {
        let ap = find_airport(icao).unwrap();
        let mut eng = ChatEngine::default();
        eng.swearing_enabled = swear;
        let mut rng = StdRng::seed_from_u64(seed);
        let mut ops: Vec<Value> = vec![];
        let r0 = ap.runways[0].designator_a;
        let r1 = ap.runways.last().unwrap().designator_b;
        for (i, w) in ["Clear", "Fog", "Rain", "Snow", "Thunderstorm", "WindShear", "Cloudy", "Fog"].iter().enumerate() {
            let cs = format!("UNITED {} Heavy", 880 + i);
            let rw = if i % 2 == 0 { r0 } else { r1 };
            let sq = 4300 + i as u16 * 7;
            let o = eng.gen_inbound_checkin(&mut rng, ap, &cs, rw, (b'A' + i as u8) as char, 29.96 + i as f32 * 0.01, weather_from(w), sq);
            ops.push(json!({"op":"inbound","cs":cs,"rwy":rw,"atis":((b'A' + i as u8) as char).to_string(),"alt":(29.96f32 + i as f32 * 0.01) as f64,"weather":w,"squawk":sq,"out":o}));
        }
        for (i, de) in [false, true, false, true, false, false, true, false].iter().enumerate() {
            let cs = format!("DELTA {}", 100 + i);
            let gate = format!("G{}", 10 + i);
            let o = eng.gen_ramp_ready(&mut rng, ap, &cs, &gate, (b'C' + i as u8) as char, *de);
            ops.push(json!({"op":"ramp","cs":cs,"gate":gate,"atis":((b'C' + i as u8) as char).to_string(),"deice":de,"out":o}));
        }
        for kind in ["LAND", "TAKEOFF", "LINEUP", "HOLD", "TAXIRWY", "TAXIGATE", "GOAROUND", "OTHER", "LAND", "TAKEOFF", "GOAROUND", "GOAROUND", "HOLD"] {
            let o = eng.gen_clearance_readback(&mut rng, kind, "AAL12", r0, "A, B", 30.12);
            ops.push(json!({"op":"clearance","kind":kind,"cs":"AAL12","rwy":r0,"detail":"A, B","alt":30.12f32 as f64,"out":o}));
        }
        for kind in ["ENGINE_FIRE", "GEAR", "MEDICAL", "NORDO", "FOD", "POWER", "MICROBURST", "ENGINE_FIRE", "GEAR", "MEDICAL", "NORDO", "FOD", "POWER", "MICROBURST"] {
            let o = eng.gen_emergency_callout(&mut rng, kind, "UAL889", r0);
            ops.push(json!({"op":"emergency","kind":kind,"cs":"UAL889","rwy":r0,"out":o}));
        }
        for i in 0..24 {
            let role = ["Ground Controller", "Local Controller", "Supervisor"][i % 3];
            let heavy = i % 5 == 0;
            let weather = [WeatherType::Clear, WeatherType::Thunderstorm, WeatherType::Fog, WeatherType::WindShear][i % 4];
            let shift = [ShiftPeriod::Morning, ShiftPeriod::Afternoon, ShiftPeriod::Night][i % 3];
            let vis = 1600 + (i as i32) * 500;
            let alert = if i % 2 == 0 { 40.0f32 } else { 90.0 };
            let o = eng.gen_colleague_chatter(&mut rng, "Anna", role, ap, "UAL889", "B", heavy, weather, shift, vis, alert);
            ops.push(json!({"op":"colleague","role":role,"cs":"UAL889","taxiway":"B","heavy":heavy,"weather":weather_name(weather),"shift":format!("{:?}",shift),"vis":vis,"alertness":alert as f64,"out":o}));
        }
        for rescued in [false, true, false, false, true, true] {
            let o = eng.gen_ground_baggage_drop(&mut rng, rescued);
            ops.push(json!({"op":"baggage","rescued":rescued,"out":o}));
        }
        for landing in [true, false, true, true, false, false, true, false] {
            let o = eng.gen_handoff_or_landed(&mut rng, landing, "SWA412", r1);
            ops.push(json!({"op":"handoff","landing":landing,"cs":"SWA412","rwy":r1,"out":o}));
        }
        sessions.push(json!({"seed": seed.to_string(), "airport": icao, "swearing": swear, "ops": ops}));
    }

    // ---- session 2: exchanges (all Instr variants, difficulty gates, wrong readbacks & corrections) ---------
    for (seed, icao, diff) in [(5u64, "KSFO", 0.2f32), (11, "KSFO", 0.9), (13, "VHHX", 0.95), (17, "EGLL", 0.7), (19, "KATL", 0.69), (23, "ESUP", 1.0)] {
        let ap = find_airport(icao).unwrap();
        let mut eng = ChatEngine::default();
        let mut rng = StdRng::seed_from_u64(seed);
        let mut ops: Vec<Value> = vec![];
        let r0 = ap.runways[0].designator_a.to_string();
        let r1 = ap.runways.last().unwrap().designator_b.to_string();
        let calls = ["UNITED 456 Heavy", "DELTA 12", "N123AB", "SPEEDBIRD 117 Super", "CATHAY 251 Heavy", "KLM 604", "N123AB", "UNITED 456 Heavy", "G-ABCD"];
        for round in 0..14 {
            for (ci, cs) in calls.iter().enumerate() {
                let instrs: Vec<(Value, Instr)> = vec![
                    (json!({"k":"land","rwy":r0}), Instr::ClearLand { rwy: r0.clone() }),
                    (json!({"k":"takeoff","rwy":r1}), Instr::ClearTakeoff { rwy: r1.clone() }),
                    (json!({"k":"lineup","rwy":r0}), Instr::LineUp { rwy: r0.clone() }),
                    (json!({"k":"hold","rwy":r1}), Instr::HoldShort { rwy: r1.clone() }),
                    (
                        json!({"k":"taxi","dest_rwy":r0,"to_gate":null,"via":["A","B","Z"],"hs_rwy":"28L","hs_node":"T4"}),
                        Instr::Taxi { dest_rwy: Some(r0.clone()), to_gate: None, via: vec!["A".into(), "B".into(), "Z".into()], hold_short: Some(HoldShort { rwy: Some("28L".into()), node: "T4".into() }) },
                    ),
                    (
                        json!({"k":"taxi","dest_rwy":null,"to_gate":"G10","via":["C"],"hs_rwy":null,"hs_node":"N77"}),
                        Instr::Taxi { dest_rwy: None, to_gate: Some("G10".into()), via: vec!["C".into()], hold_short: Some(HoldShort { rwy: None, node: "N77".into() }) },
                    ),
                    (json!({"k":"taxi","dest_rwy":null,"to_gate":null,"via":[],"hs_rwy":null,"hs_node":null}), Instr::Taxi { dest_rwy: None, to_gate: None, via: vec![], hold_short: None }),
                    (json!({"k":"taxi","dest_rwy":null,"to_gate":"B5","via":[],"hs_rwy":null,"hs_node":null}), Instr::Taxi { dest_rwy: None, to_gate: Some("B5".into()), via: vec![], hold_short: None }),
                    (json!({"k":"cross","rwy":r0}), Instr::CrossRunway { rwy: Some(r0.clone()) }),
                    (json!({"k":"cross","rwy":null}), Instr::CrossRunway { rwy: None }),
                    (json!({"k":"continue"}), Instr::ContinueTaxi),
                    (json!({"k":"goaround","rwy":r0}), Instr::GoAround { rwy: r0.clone() }),
                    (json!({"k":"handoff","facility":"tower"}), Instr::Handoff { facility: "tower".into() }),
                    (json!({"k":"handoff","facility":"approach"}), Instr::Handoff { facility: "approach".into() }),
                    (json!({"k":"deice","pad":"DP1"}), Instr::DeIce { pad: "DP1".into() }),
                    (json!({"k":"priority","rwy":r1}), Instr::EmergencyPriority { rwy: r1.clone() }),
                ];
                // vary which instructions are used per (round, call) to keep the fixture small but broad
                let pick = (round * 7 + ci * 3) % instrs.len();
                let repeat = if round % 3 == 0 { 2 } else { 1 };
                for _ in 0..repeat {
                    let (ij, ins) = &instrs[pick];
                    let wind_kts = if round % 5 == 0 { 1.0 } else { 11.0 + round as f32 };
                    let wdir = 272.0 + (round as f32) * 37.0;
                    let ctx = ExchangeCtx { ap, callsign: cs, wind_dir_deg: wdir, wind_kts, altimeter: 29.98, atis: 'C', difficulty: diff };
                    let x = eng.gen_exchange(&mut rng, &ctx, ins);
                    ops.push(json!({"op":"exchange","cs":cs,"wind_dir":wdir as f64,"wind_kts":wind_kts as f64,"difficulty":diff as f64,"instr":ij,
                        "speaker":x.speaker,"badge":x.badge,"call":x.call,"readback":x.readback,"wrong":x.wrong,"corrected":x.corrected}));
                    if x.wrong && round % 2 == 0 {
                        // immediately repeat the instruction to correct it
                        let x2 = eng.gen_exchange(&mut rng, &ctx, ins);
                        ops.push(json!({"op":"exchange","cs":cs,"wind_dir":wdir as f64,"wind_kts":wind_kts as f64,"difficulty":diff as f64,"instr":ij,
                            "speaker":x2.speaker,"badge":x2.badge,"call":x2.call,"readback":x2.readback,"wrong":x2.wrong,"corrected":x2.corrected}));
                    }
                }
                if ci % 3 == 2 {
                    let expired = eng.tick_corrections(9.0);
                    ops.push(json!({"op":"tick_corrections","dt":9.0,"expired":expired}));
                }
            }
            let expired = eng.tick_corrections(30.0);
            ops.push(json!({"op":"tick_corrections","dt":30.0,"expired":expired}));
        }
        sessions.push(json!({"seed": seed.to_string(), "airport": icao, "swearing": true, "ops": ops, "exchange_session": true}));
    }

    // ---- freq table -------------------------------------------------------------------------------------------
    let mut freqs = vec![];
    for ap in all_airports() {
        let mut row = serde_json::Map::new();
        row.insert("icao".into(), json!(ap.icao));
        for f in ["tower", "ground", "approach", "departure"] {
            row.insert(f.into(), json!(airport_freq(ap, f)));
        }
        freqs.push(Value::Object(row));
    }

    let callsigns: Vec<Value> = ["UNITED 456 Heavy", "KLM 604", "N123AB", "SPEEDBIRD 117 Super", "G-ABCD", "ba 12", "Lufthansa 8", "UPS 41 HEAVY", "X"]
        .iter()
        .map(|c| json!([c, fmt_callsign(c)]))
        .collect();

    let mut atis = vec![];
    for c in ['A', 'b', 'Z', 'x', 'Q'] {
        atis.push(json!([c.to_string(), state::chat_engine::atis_word(c)]));
    }

    json!({ "sessions": sessions, "freqs": freqs, "fmt_callsign": callsigns, "atis_word": atis })
}

// ------------------------------------------------------------------------------------------------------------
// Captions
// ------------------------------------------------------------------------------------------------------------

fn cat_name(c: CaptionCategory) -> &'static str {
    match c {
        CaptionCategory::Radio => "Radio",
        CaptionCategory::Colleague => "Colleague",
        CaptionCategory::GroundCrew => "GroundCrew",
        CaptionCategory::System => "System",
        CaptionCategory::Emergency => "Emergency",
        CaptionCategory::Environment => "Environment",
    }
}
fn cat_from(s: &str) -> CaptionCategory {
    match s {
        "Radio" => CaptionCategory::Radio,
        "Colleague" => CaptionCategory::Colleague,
        "GroundCrew" => CaptionCategory::GroundCrew,
        "System" => CaptionCategory::System,
        "Emergency" => CaptionCategory::Emergency,
        _ => CaptionCategory::Environment,
    }
}
fn prio_name(p: TxPriority) -> &'static str {
    match p {
        TxPriority::Emergency => "Emergency",
        TxPriority::Urgent => "Urgent",
        TxPriority::Instruction => "Instruction",
        TxPriority::Routine => "Routine",
        TxPriority::Chatter => "Chatter",
    }
}
fn prio_from(s: &str) -> TxPriority {
    match s {
        "Emergency" => TxPriority::Emergency,
        "Urgent" => TxPriority::Urgent,
        "Instruction" => TxPriority::Instruction,
        "Routine" => TxPriority::Routine,
        _ => TxPriority::Chatter,
    }
}
fn kind_name(k: SpeakerKind) -> &'static str {
    match k {
        SpeakerKind::Controller => "Controller",
        SpeakerKind::Pilot => "Pilot",
        SpeakerKind::Ground => "Ground",
        SpeakerKind::Colleague => "Colleague",
        SpeakerKind::Other => "Other",
    }
}
fn kind_from(s: &str) -> SpeakerKind {
    match s {
        "Controller" => SpeakerKind::Controller,
        "Pilot" => SpeakerKind::Pilot,
        "Ground" => SpeakerKind::Ground,
        "Colleague" => SpeakerKind::Colleague,
        _ => SpeakerKind::Other,
    }
}

struct Xs(u64);
impl Xs {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

/// Applies one scripted op to the queue (the C++ test replays the same JSON).
fn apply_op(q: &mut CaptionQueue, op: &Value) {
    let s = |k: &str| op[k].as_str().unwrap_or("").to_string();
    let f = |k: &str| op[k].as_f64().unwrap_or(0.0) as f32;
    match op["t"].as_str().unwrap() {
        "push" => q.push(s("speaker"), s("badge"), cat_from(&s("cat")), s("text"), f("dur"), f("clock")),
        "paced" => q.push_paced(s("speaker"), s("badge"), cat_from(&s("cat")), s("text"), f("dur"), f("clock"), op["urgent"].as_bool().unwrap(), op["interrupt"].as_bool().unwrap()),
        "exchange" => q.push_exchange(&s("cs"), &s("cb"), s("call"), &s("ps"), &s("pb"), s("rb"), f("clock")),
        "exchange_with" => q.push_exchange_with(prio_from(&s("prio")), f("ttl"), &s("cs"), &s("cb"), s("call"), &s("ps"), &s("pb"), s("rb"), f("clock")),
        "submit" => {
            let mut r = TxRequest::new(s("speaker"), s("badge"), cat_from(&s("cat")), s("text")).min_duration(f("dur")).clock(f("clock"));
            if let Some(k) = op["kind"].as_str() {
                r = r.kind(kind_from(k));
            }
            if let Some(p) = op["prio"].as_str() {
                r = r.priority(prio_from(p));
            }
            if !op["ttl"].is_null() {
                r = r.ttl(f("ttl"));
            }
            if !op["gap"].is_null() {
                r = r.gap(f("gap"));
            }
            if !op["signal"].is_null() {
                r = r.signal(f("signal"));
            }
            if op["silent"].as_bool() == Some(true) {
                r = r.silent();
            }
            if let Some(d) = op["dedupe"].as_str() {
                r = r.dedupe(d);
            }
            if let Some(v) = op["voice"].as_str() {
                r = r.voice_key(v);
            }
            q.submit(r);
        }
        o => panic!("unknown op {o}"),
    }
}

fn run_caption_scenario(name: &str, steps: usize, dt: f32, ops_at: &[(usize, Value)], feedback: bool) -> Value {
    let mut q = CaptionQueue::default();
    let mut emitted = vec![];
    let mut seen = std::collections::HashSet::new();
    let mut started_log = vec![];
    for step in 0..steps {
        for (at, op) in ops_at.iter().filter(|(a, _)| *a == step) {
            let _ = at;
            apply_op(&mut q, op);
        }
        q.tick(dt);
        let started = q.take_started();
        for tx in &started {
            started_log.push(json!({"step": step, "id": tx.id, "speaker": tx.speaker, "text": tx.text, "channel": tx.channel,
                "kind": kind_name(tx.speaker_kind), "voice": tx.voice_key, "prio": prio_name(tx.priority), "signal": tx.signal.map(|v| v as f64), "est": tx.est_duration_s as f64}));
            if feedback {
                q.set_spoken_duration(tx.id, tx.est_duration_s * 0.8);
            }
        }
        for c in &q.active {
            if seen.insert(c.id) {
                emitted.push(json!({"step": step, "id": c.id, "speaker": c.speaker, "badge": c.badge, "text": c.text, "channel": c.channel,
                    "sfx": c.sfx_kind, "cat": cat_name(c.category), "kind": kind_name(c.speaker_kind), "voice": c.voice_key, "prio": prio_name(c.priority),
                    "spoken": c.spoken, "total_s": c.total_s as f64, "stamp": c.timestamp_str}));
            }
        }
    }
    json!({
        "name": name, "steps": steps, "dt": dt as f64, "feedback": feedback, "ops": ops_at.iter().map(|(a, o)| { let mut o = o.clone(); o["at"] = json!(a); o }).collect::<Vec<_>>(),
        "emitted": emitted, "started": started_log,
        "final": {"pending": q.pending.len(), "active": q.active.len(), "history": q.history.len(), "radio_idle": q.radio_idle_s as f64, "local_idle": q.local_idle_s as f64},
    })
}

fn captions_golden() -> Value {
    let mut scenarios = vec![];

    // 1: random heavy load, mixed push kinds (as in the Rust half-duplex test)
    let mut x = Xs(12345);
    let cats = ["Radio", "GroundCrew", "Emergency", "Radio", "Colleague"];
    let mut ops: Vec<(usize, Value)> = vec![];
    for step in 0..4000usize {
        if x.next() % 4 == 0 {
            let r = x.next();
            let cat = cats[(r % cats.len() as u64) as usize];
            let who = format!("UNITED {}", 100 + (x.next() % 30));
            let text = format!("Tower, {} request taxi with information {} number {} for departure", who, r % 9, step);
            match r % 3 {
                0 => ops.push((step, json!({"t":"push","speaker":who,"badge":"REQUEST","cat":cat,"text":text,"dur":4.0,"clock":600.0}))),
                1 => ops.push((step, json!({"t":"paced","speaker":who,"badge":"RAMP","cat":cat,"text":text,"dur":5.0,"clock":600.0,"urgent":r % 2 == 0,"interrupt":true}))),
                _ => ops.push((step, json!({"t":"exchange","cs":"Tower","cb":"TWR","call":format!("{who}, runway 28L cleared to land"),"ps":who,"pb":"CLR","rb":format!("Cleared to land runway 28L {who} #{step}"),"clock":600.0}))),
            }
        }
    }
    scenarios.push(run_caption_scenario("heavy_load", 4000, 0.05, &ops, false));
    scenarios.push(run_caption_scenario("heavy_load_audio_feedback", 4000, 0.05, &ops, true));

    // 2: ordering (instructions before routine, chain stays together, emergency first)
    let ops2: Vec<(usize, Value)> = vec![
        (0, json!({"t":"push","speaker":"A1","badge":"X","cat":"Radio","text":"Tower, Alpha one on the ramp ready to taxi","dur":3.0,"clock":0.0})),
        (1, json!({"t":"paced","speaker":"B2","badge":"REQ","cat":"Radio","text":"Tower, Bravo two ready","dur":3.0,"clock":0.0,"urgent":false,"interrupt":false})),
        (1, json!({"t":"paced","speaker":"C3","badge":"REQ","cat":"Radio","text":"Tower, Charlie three ready","dur":3.0,"clock":0.0,"urgent":false,"interrupt":false})),
        (1, json!({"t":"exchange","cs":"Tower","cb":"TWR","call":"Delta four, cleared to land","ps":"D4","pb":"RB","rb":"Cleared to land Delta four","clock":0.0})),
        (1, json!({"t":"paced","speaker":"E5","badge":"MAYDAY","cat":"Emergency","text":"Mayday mayday mayday Echo five","dur":3.0,"clock":0.0,"urgent":true,"interrupt":false})),
    ];
    scenarios.push(run_caption_scenario("ordering", 2000, 0.05, &ops2, false));

    // 3: nags collapse, cap, dedupe, identical text
    let mut ops3: Vec<(usize, Value)> = vec![(0, json!({"t":"push","speaker":"X1","badge":"Y","cat":"Radio","text":"Tower, long transmission one two three four five six seven","dur":3.0,"clock":0.0}))];
    for i in 0..6 {
        ops3.push((2, json!({"t":"push","speaker":"N9","badge":"REQUEST","cat":"Radio","text":format!("Tower, November nine again, holding short {i}"),"dur":4.0,"clock":0.0})));
    }
    for i in 0..40 {
        ops3.push((3, json!({"t":"push","speaker":format!("P{i}"),"badge":"R","cat":"Radio","text":format!("Tower request number {i}"),"dur":3.0,"clock":0.0})));
    }
    scenarios.push(run_caption_scenario("nags_and_cap", 3000, 0.05, &ops3, false));

    // 4: identical line twice within 12 s -> one caption; system + local overlap; silent; ttl expiry
    let ops4: Vec<(usize, Value)> = vec![
        (0, json!({"t":"push","speaker":"UAL1","badge":"X","cat":"Radio","text":"Tower, United one checking in","dur":3.0,"clock":0.0})),
        (1, json!({"t":"push","speaker":"Anna","badge":"GND","cat":"Colleague","text":"Looks busy today","dur":3.0,"clock":0.0})),
        (1, json!({"t":"push","speaker":"Ben","badge":"LOC","cat":"Colleague","text":"Coffee anyone","dur":3.0,"clock":0.0})),
        (2, json!({"t":"push","speaker":"System","badge":"INFO","cat":"System","text":"Saved.","dur":2.0,"clock":0.0})),
        (200, json!({"t":"push","speaker":"UAL1","badge":"X","cat":"Radio","text":"Tower, United one checking in","dur":3.0,"clock":0.0})),
        (210, json!({"t":"push","speaker":"UAL1","badge":"X","cat":"Radio","text":"Tower, United one checking in","dur":3.0,"clock":0.0})),
        (400, json!({"t":"submit","speaker":"Narrator","badge":"N","cat":"Radio","text":"X safely handled emergency","dur":2.0,"clock":1234.5,"silent":true,"prio":"Routine"})),
        (401, json!({"t":"submit","speaker":"Tower","badge":"TWR","cat":"Radio","text":"Wilco","dur":1.0,"clock":1234.5,"kind":"Controller","prio":"Urgent","gap":0.1,"signal":0.9,"ttl":1.0})),
        (402, json!({"t":"submit","speaker":"Late","badge":"TWR","cat":"Radio","text":"Never aired because stale","dur":1.0,"clock":1234.5,"prio":"Routine","ttl":0.5})),
        (600, json!({"t":"submit","speaker":"UNITED 9 Heavy","badge":"CR","cat":"Radio","text":"Heavy voice","dur":1.0,"clock":2000.0,"dedupe":"k1","voice":"custom:voice"})),
        (601, json!({"t":"push","speaker":"Ground","badge":"G","cat":"Radio","text":"Taxi via alpha","dur":1.0,"clock":1500.0})),
        (601, json!({"t":"push","speaker":"Ops Truck 4","badge":"G","cat":"GroundCrew","text":"On the runway now","dur":1.0,"clock":1500.0})),
        (601, json!({"t":"push","speaker":"Wind","badge":"ENV","cat":"Environment","text":"Gust","dur":1.0,"clock":1500.0})),
    ];
    scenarios.push(run_caption_scenario("misc", 1500, 0.05, &ops4, false));

    // 5: big dt steps
    scenarios.push(run_caption_scenario("coarse_dt", 400, 0.5, &ops, false));

    json!(scenarios)
}

fn speech_golden() -> Value {
    let mut texts: Vec<String> = vec![];
    let basics = [
        "runway 28L", "Runway 10R, cleared to land", "runway 4C", "28R", "121.9", "contact tower 118.10", "altimeter 29.98", "QNH 30.12", "3.2 miles",
        "climb FL240", "squawk 7700", "at 17:25Z", "1720Z", "United 456 Heavy", "SPEEDBIRD 2156, cleared", "N123AB", "taxi via A, B, hold short", "T12",
        "Gate 14B", "taxiway T", "G_5", "A rogue suitcase", "taxi via A to the ramp", "climbing 3,000 feet", "passing 2,500 feet", "500 feet", "+/-15 kt",
        "#2 engine", "PAN-PAN", "X-ray", "wind 270 at 11", "Cleared to land, runway 28L. Wind calm!", "Ramp Crew: Rogue bag recovered",
        "FOD ALERT on Runway 28R: suitcase", "Tower \u{2014} request", "ILS runway", "TW_A to G_12", "UAL889 heading 280", "12:30 12:30Z 12:30:45", "10000 feet 12,500 feet 45,000",
        "I see a bird, A moment", "Kai Tak \u{00e4}\u{00f6}\u{00fc}\u{00df} Z\u{00fc}rich", "100% of 50\u{00b0}", "Tom & Jerry...", "wx at ap: dep app gnd twr rwy twy info approx vs ok mins min",
        "", "   ", "...", ", , ,", "Hello,, world!!", "it's the pilot's", "3 4 5 6 7 8 9 0 1 2", "99999 100000", "A B C D", "A1 B22 C333 D4444", "UAL 889 HEAVY", "ZZ9",
        "runway 28 left", "RWY 28L/10R", "FL 240", "fl240", "0.5", "118.1", "118.00", "30.1", "29.9", "28.50", "119.30", "5,5", "3,000.5",
    ];
    for b in basics {
        texts.push(b.to_string());
    }
    // every chapter text
    for ch in 1..=7u8 {
        let c = get_chapter(ch).unwrap();
        texts.push(c.title.to_string());
        texts.push(c.briefing.to_string());
        texts.push(c.completion_caption.to_string());
        for (_, _, t) in c.intro_captions {
            texts.push(t.to_string());
        }
    }
    // text from the chat engine, in both swearing modes
    let mut eng = ChatEngine::default();
    let mut rng = StdRng::seed_from_u64(2024);
    for icao in ["KSFO", "VHHX", "EGLL"] {
        let ap = find_airport(icao).unwrap();
        for swear in [true, false] {
            eng.swearing_enabled = swear;
            for i in 0..12 {
                texts.push(eng.gen_inbound_checkin(&mut rng, ap, "UNITED 889 Heavy", ap.runways[0].designator_a, 'C', 29.96, WeatherType::Fog, 4312 + i));
                texts.push(eng.gen_ramp_ready(&mut rng, ap, "DELTA 104", "G10", 'D', i % 2 == 0));
                for k in ["LAND", "TAKEOFF", "LINEUP", "HOLD", "TAXIRWY", "TAXIGATE", "GOAROUND"] {
                    texts.push(eng.gen_clearance_readback(&mut rng, k, "AAL12", ap.runways[0].designator_a, "A, B", 30.12));
                }
                for k in ["ENGINE_FIRE", "GEAR", "MEDICAL", "NORDO", "FOD", "POWER", "MICROBURST"] {
                    texts.push(eng.gen_emergency_callout(&mut rng, k, "UAL889", ap.runways[0].designator_a));
                }
                texts.push(eng.gen_colleague_chatter(&mut rng, "Anna", "Ground Controller", ap, "UAL889", "B", i % 2 == 0, WeatherType::Thunderstorm, ShiftPeriod::Night, 1600, 40.0));
                texts.push(eng.gen_ground_baggage_drop(&mut rng, i % 2 == 0));
                texts.push(eng.gen_handoff_or_landed(&mut rng, i % 2 == 0, "SWA412", ap.runways[0].designator_b));
            }
        }
    }
    texts.sort();
    texts.dedup();
    let mut rows = vec![];
    for t in &texts {
        let norm = audio::normalise::spoken_string(t);
        rows.push(json!({
            "text": t,
            "spoken": norm,
            "est_controller": estimate_speech_s(t, SpeakerKind::Controller) as f64,
            "est_pilot": estimate_speech_s(t, SpeakerKind::Pilot) as f64,
            "est_other": estimate_speech_s(t, SpeakerKind::Ground) as f64,
            "stripped": audio::normalise::strip_speaker_prefix(t),
        }));
    }
    // infer_speaker_kind / voice_key_for
    let mut kinds = vec![];
    for (sp, cat) in [("Tower", CaptionCategory::Radio), ("tower 2", CaptionCategory::Radio), ("Ground Control", CaptionCategory::Radio), ("ground ", CaptionCategory::Radio),
        ("ATIS", CaptionCategory::Radio), ("you", CaptionCategory::Emergency), ("Ops Patrol", CaptionCategory::Radio), ("Ramp Crew", CaptionCategory::Radio),
        ("Tug Driver", CaptionCategory::GroundCrew), ("ARFF 1", CaptionCategory::Radio), ("Fire Chief", CaptionCategory::Emergency), ("UNITED 889 Heavy", CaptionCategory::Radio),
        ("Anna", CaptionCategory::Colleague), ("Ben", CaptionCategory::GroundCrew), ("Wind", CaptionCategory::Environment), ("System", CaptionCategory::System),
        ("SPEEDBIRD 117 Super", CaptionCategory::Emergency), ("  Delta 5 Heavy Super ", CaptionCategory::Radio)] {
        let k = state::captions::infer_speaker_kind(sp, cat);
        kinds.push(json!({"speaker": sp, "cat": cat_name(cat), "kind": kind_name(k), "voice": state::captions::voice_key_for(sp, k)}));
        for kk in [SpeakerKind::Controller, SpeakerKind::Pilot, SpeakerKind::Ground, SpeakerKind::Colleague, SpeakerKind::Other] {
            kinds.push(json!({"speaker": sp, "forced_kind": kind_name(kk), "voice": state::captions::voice_key_for(sp, kk)}));
        }
    }
    json!({"rows": rows, "kinds": kinds})
}

// ------------------------------------------------------------------------------------------------------------
// Story / upgrades / difficulty
// ------------------------------------------------------------------------------------------------------------

fn story_golden() -> Value {
    // chapters (data)
    let mut chapters = vec![];
    for c in state::story::STORY_CHAPTERS {
        chapters.push(json!({
            "n": c.chapter_num, "title": c.title, "airport": c.airport_icao, "briefing": c.briefing, "target": c.target_movements, "start_hour": c.start_hour as f64,
            "weather": weather_name(c.initial_weather), "disaster": c.scripted_disaster, "reward": c.reward_budget,
            "intro": c.intro_captions.iter().map(|(a, b, t)| json!([a, b, t])).collect::<Vec<_>>(), "completion": c.completion_caption,
        }));
    }
    let upgrades: Vec<Value> = UPGRADES.iter().map(|u| json!({"id": format!("{:?}", u.id), "name": u.name, "desc": u.description, "base": u.base_cost, "max": u.max_level})).collect();
    let mut costs = vec![];
    for u in UPGRADES {
        for l in 0..5u8 {
            costs.push(json!([format!("{:?}", u.id), l, upgrade_cost(u.id, l)]));
        }
    }

    // full career trace through record_movement with a caption/state digest after each movement
    let mut st = GameState::default();
    st.start_story_chapter(1);
    let mut trace = vec![];
    let caps_after_start = digest(&st);
    for n in 1..=7u8 {
        let target = get_chapter(n).unwrap().target_movements;
        for i in 0..target {
            st.record_movement(i % 2 == 0);
            trace.push(json!({
                "after_movement": i + 1, "chapter": n, "mode": format!("{:?}", st.mode), "airport": st.current_airport, "hour": st.time_of_day_hours as f64,
                "weather": weather_name(st.weather), "shift_movements": st.shift_movements, "xp": st.profile.xp, "budget": st.profile.budget,
                "rep": st.profile.reputation as f64, "rank": st.profile.rank, "story_chapter": st.profile.story_chapter, "completed": st.profile.story_completed,
                "ending": st.story_ending_triggered, "landings": st.profile.total_landings, "takeoffs": st.profile.total_takeoffs, "unlocked": st.profile.unlocked_airports.len(),
                "pending_captions": st.captions.pending.len(), "active_captions": st.captions.active.len(),
            }));
        }
    }

    // rank thresholds
    let mut ranks = vec![];
    for xp in [0u32, 1, 699, 700, 701, 1799, 1800, 3499, 3500, 5999, 6000, 100000] {
        let mut st = GameState::default();
        st.profile.xp = xp;
        st.profile.update_rank();
        ranks.push(json!([xp, st.profile.rank]));
    }
    let mut st = GameState::default();
    st.profile.story_completed = true;
    st.profile.update_rank();
    ranks.push(json!(["completed", st.profile.rank]));

    // difficulty
    let mut diffs = vec![];
    for l in [0.0f32, 0.1, 0.19, 0.2, 0.24, 0.25, 0.29, 0.3, 0.4, 0.44, 0.45, 0.49, 0.5, 0.69, 0.7, 0.89, 0.9, 1.0] {
        let d = state::Difficulty { level: l };
        diffs.push(json!({"level": l as f64, "name": d.name(), "traffic": d.traffic_mult() as f64, "auto_taxi": d.auto_taxi(), "crossing": d.crossing_clearance(),
            "hold_short": d.hold_short_required(), "ground_conflicts": d.ground_conflicts(), "impatience": d.impatience() as f64, "penalty": d.penalty_mult() as f64}));
    }

    // buy_upgrade / transfers / freeform
    let mut buy = vec![];
    let mut st = GameState::default();
    st.profile.budget = 2000;
    for id in [UpgradeId::AdvancedRadar, UpgradeId::AdvancedRadar, UpgradeId::EspressoBar, UpgradeId::HighSpeedShuttle, UpgradeId::HighSpeedShuttle, UpgradeId::HighSpeedShuttle, UpgradeId::ArffRapidResponse, UpgradeId::CatIiiIls, UpgradeId::CatIiiIls] {
        let before = st.profile.budget;
        let r = st.buy_upgrade(id);
        let cap = st.captions.active.last().map(|c| c.text.clone());
        buy.push(json!({"id": format!("{:?}", id), "before": before, "result": match &r { Ok(l) => json!({"ok": l}), Err(e) => json!({"err": e}) }, "budget": st.profile.budget, "caption": cap}));
    }

    let mut transfers = vec![];
    for (mode, budget, icao) in [("Freeform", 1500u32, "KSFO"), ("Freeform", 100, "KSFO"), ("Story", 99999, "KSFO"), ("Freeform", 99999, "ESUP"), ("Freeform", 50000, "KATL"), ("Landing", 99999, "KLAX")] {
        let mut st = GameState::default();
        st.mode = match mode { "Freeform" => GameMode::Freeform, "Story" => GameMode::Story, _ => GameMode::Landing };
        st.profile.budget = budget;
        st.shift_movements = 5;
        st.shift_elapsed_s = 77.0;
        let ap = find_airport(icao).unwrap();
        let r = st.unlock_or_transfer_airport(icao);
        let cap = st.captions.active.last().map(|c| json!([c.speaker, c.badge, c.text, c.total_s as f64]));
        transfers.push(json!({"mode": mode, "budget": budget, "icao": icao, "unlock_cost": ap.unlock_cost,
            "result": match &r { Ok(_) => json!("ok"), Err(e) => json!({"err": e}) }, "after_budget": st.profile.budget, "airport": st.current_airport,
            "shift_movements": st.shift_movements, "unlocked": st.profile.unlocked_airports.contains(icao), "caption": cap}));
    }
    // unknown airport
    {
        let mut st = GameState::default();
        let r = st.unlock_or_transfer_airport("ZZZZ");
        transfers.push(json!({"icao": "ZZZZ", "result": match &r { Ok(_) => json!("ok"), Err(e) => json!({"err": e}) }}));
    }

    let mut ff = vec![];
    for (icao, hour, w) in [("KSFO", Some(14.0f32), Some(WeatherType::Clear)), ("VHHX", Some(-1.5), None), ("KJFK", Some(26.25), Some(WeatherType::Fog)), ("EGLL", None, None)] {
        let mut st = GameState::default();
        st.start_freeform(icao, hour, w);
        let cap = st.captions.active.last().map(|c| json!([c.speaker, c.badge, c.text, c.total_s as f64]));
        ff.push(json!({"icao": icao, "hour": hour.map(|h| h as f64), "state": state_json(&st), "caption": cap}));
    }

    // story chapter start digest
    let mut starts = vec![];
    for n in [1u8, 4, 7, 9, 0] {
        let mut st = GameState::default();
        st.start_story_chapter(n);
        starts.push(json!({"asked": n, "state": state_json(&st), "captions": digest(&st)}));
    }

    // advance_atis
    let mut atis = vec![];
    let mut st = GameState::default();
    for w in [WeatherType::Clear, WeatherType::Thunderstorm, WeatherType::Rain, WeatherType::WindShear, WeatherType::Snow, WeatherType::Fog, WeatherType::Cloudy] {
        st.weather = w;
        st.advance_atis();
        atis.push(json!([weather_name(w), st.atis_letter.to_string(), st.altimeter_inhg as f64]));
    }
    let mut st = GameState::default();
    st.atis_letter = 'Y';
    let mut wrap = vec![];
    for _ in 0..4 {
        st.advance_atis();
        wrap.push(st.atis_letter.to_string());
    }

    // log_event formatting
    let mut logs = vec![];
    for h in [0.0f32, 1.5, 9.999, 17.25, 23.9999, 12.3456] {
        let mut st = GameState::default();
        st.time_of_day_hours = h;
        st.log_event(LogKind::Info, "UAL1", "x");
        logs.push(json!([h as f64, st.log[0].clock]));
    }
    let mut st = GameState::default();
    for i in 0..650 {
        st.log_event(LogKind::Score, "", format!("entry {i}"));
    }
    let log_len = st.log.len();
    let log_first = st.log[0].text.clone();

    json!({ "chapters": chapters, "upgrades": upgrades, "costs": costs, "trace": trace, "caps_after_start": caps_after_start, "ranks": ranks, "difficulty": diffs,
        "buy": buy, "transfers": transfers, "freeform": ff, "starts": starts, "atis": atis, "atis_wrap": wrap, "logs": logs, "log_cap": {"len": log_len, "first": log_first} })
}

/// `save_fixtures --check <file>`: imports every DFL1 code (one per line) with the real Rust game code and prints the result.
fn check_codes(path: &str) {
    let text = fs::read_to_string(path).expect("read codes");
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let mut st = GameState::default();
        match st.import_save_code(line) {
            Ok(()) => println!("OK  {} {:?} {} xp={} budget={} rep={} up={} reexport_ok={}", st.current_airport, st.mode, st.profile.callsign, st.profile.xp, st.profile.budget, st.profile.reputation, st.profile.upgrades.len(), st.export_save_code().starts_with("DFL1:")),
            Err(e) => println!("ERR {}", e),
        }
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--check") {
        check_codes(&std::env::args().nth(2).expect("codes file"));
        return;
    }
    let out: PathBuf = std::env::args().nth(1).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("../../coretests/tests/fixtures"));
    fs::create_dir_all(&out).expect("create output dir");
    let _ = AirportDef::has_shuttle; // keep the import honest
    write(&out, "save_codes.json", &save_cases());
    write(&out, "rng.json", &rng_golden());
    write(&out, "chat.json", &chat_golden());
    write(&out, "captions.json", &captions_golden());
    write(&out, "speech.json", &speech_golden());
    write(&out, "story.json", &story_golden());
    println!("fixtures written to {}", out.display());
}
