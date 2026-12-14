#include "Dfl/comms.h"
#include <cstdio>

#define DFL_EM "\xE2\x80\x94"   // em dash

namespace dfl {

std::string runway_label(const AirportDef& ap, int runway_idx, bool dir_b) {
    if (ap.runways.empty()) return "";
    const size_t i = static_cast<size_t>(runway_idx < 0 ? 0 : runway_idx) % ap.runways.size();
    return dir_b ? ap.runways[i].designator_b : ap.runways[i].designator_a;
}

const char* emergency_key(EmergencyKind k) {
    switch (k) {
        case EmergencyKind::EngineFire: return "ENGINE_FIRE";
        case EmergencyKind::GearMalfunction: return "GEAR";
        case EmergencyKind::MedicalEmergency: return "MEDICAL";
        case EmergencyKind::RadioBlackout: return "NORDO";
        case EmergencyKind::None: return "";
    }
    return "";
}

bool instr_from_command(const Command& cmd, const Aircraft& ac, const AirportDef& ap, const CommandDetail& d, Instr& out) {
    const int ri = cmd.runway_idx >= 0 ? cmd.runway_idx : ac.assigned_runway;
    const std::string rwy = runway_label(ap, ri);
    switch (cmd.kind) {
        case CmdKind::ClearLand: out = Instr::clear_land(rwy); return true;
        case CmdKind::ClearTakeoff: out = Instr::clear_takeoff(runway_label(ap, ac.assigned_runway)); return true;
        case CmdKind::LineUpAndWait: out = Instr::line_up(runway_label(ap, ac.assigned_runway)); return true;
        case CmdKind::HoldShort: out = Instr::hold_short_of(runway_label(ap, ac.assigned_runway)); return true;
        case CmdKind::TaxiToRunway:
            out = Instr::taxi(d.dest_rwy ? d.dest_rwy : std::optional<std::string>(rwy), std::nullopt, d.via, std::nullopt); return true;
        case CmdKind::TaxiToGate:
            out = Instr::taxi(std::nullopt, d.to_gate ? d.to_gate : std::optional<std::string>(ac.assigned_gate_id), d.via, std::nullopt); return true;
        case CmdKind::TaxiRoute: out = Instr::taxi(d.dest_rwy, d.to_gate, d.via, d.hold_short); return true;
        case CmdKind::CrossRunway: out = Instr::cross_runway(d.crossing_rwy); return true;
        case CmdKind::ContinueTaxi: out = Instr::continue_taxi(); return true;
        case CmdKind::GoAround: out = Instr::go_around(runway_label(ap, ac.assigned_runway)); return true;
        case CmdKind::SendToDeIce: out = Instr::de_ice(d.deice_pad); return true;
        case CmdKind::GrantEmergencyPriority: out = Instr::emergency_priority(runway_label(ap, ac.assigned_runway)); return true;
        case CmdKind::ShooRunwayPark: return false;
    }
    return false;
}

// ---- text generation --------------------------------------------------------------------------------------------------
std::string Comms::inbound_checkin_text(const Aircraft& ac, const CommsWorld& w) {
    return chat.gen_inbound_checkin(rng, *w.airport, ac.radio_callsign, runway_label(*w.airport, ac.assigned_runway), w.atis_letter, w.altimeter_inhg, w.weather, ac.squawk);
}
std::string Comms::ramp_ready_text(const Aircraft& ac, const CommsWorld& w) {
    return chat.gen_ramp_ready(rng, *w.airport, ac.radio_callsign, ac.assigned_gate_id, w.atis_letter, ac.needs_deice);
}
std::string Comms::go_around_text(const Aircraft& ac, const CommsWorld& w) {
    return chat.gen_clearance_readback(rng, "GOAROUND", ac.radio_callsign, runway_label(*w.airport, ac.assigned_runway), "", w.altimeter_inhg);
}
std::string Comms::emergency_text(const Aircraft& ac, const CommsWorld& w) {
    return chat.gen_emergency_callout(rng, emergency_key(ac.emergency), ac.radio_callsign, runway_label(*w.airport, ac.assigned_runway));
}
std::string Comms::emergency_text(const char* key, const std::string& callsign, const CommsWorld& w) {
    return chat.gen_emergency_callout(rng, key, callsign, w.airport && !w.airport->runways.empty() ? w.airport->runways[0].designator_a : std::string());
}
std::string Comms::landed_or_handoff_text(bool is_landing, const Aircraft& ac, const CommsWorld& w) {
    return chat.gen_handoff_or_landed(rng, is_landing, ac.radio_callsign, runway_label(*w.airport, ac.assigned_runway));
}
std::string Comms::colleague_text(const std::string& name, const std::string& role, const Aircraft* about, const CommsWorld& w) {
    const std::string cs = about ? about->radio_callsign : std::string("traffic");
    const std::string twy = about ? about->current_taxiway : std::string();
    // Rust: is_heavy = is_cargo || label contains "747"/"380"/"777" - the labels are B74F/A388/B77W so in practice only cargo counts.
    const bool heavy = about && about->is_cargo;
    return chat.gen_colleague_chatter(rng, name, role, *w.airport, cs, twy, heavy, w.weather, w.shift, static_cast<int>(w.visibility_m), w.alertness);
}
std::string Comms::baggage_text(bool rescued) { return chat.gen_ground_baggage_drop(rng, rescued); }

Exchange Comms::exchange_text(const std::string& cs, const Instr& instr, const CommsWorld& w) {
    ExchangeCtx ctx; ctx.ap = w.airport; ctx.callsign = cs; ctx.wind_dir_deg = w.wind_dir_deg; ctx.wind_kts = w.wind_speed_kts;
    ctx.altimeter = w.altimeter_inhg; ctx.atis = w.atis_letter; ctx.difficulty = w.difficulty;
    return chat.gen_exchange(rng, ctx, instr);
}

std::string Comms::atis_update_text(char letter, WeatherType wx, float wind_dir_deg, float wind_kts, float altimeter) {
    char b[160];
    std::snprintf(b, sizeof b, "Information %c " DFL_EM " Weather %s, wind %03d@%dkt, altimeter %.2f\" Hg.", letter, weather_name(wx),
                  static_cast<int>(wind_dir_deg), static_cast<int>(wind_kts), static_cast<double>(altimeter));
    return b;
}
std::string Comms::shift_handoff_text(ShiftPeriod shift, char letter, float altimeter) {
    char b[160];
    std::snprintf(b, sizeof b, "%s Shift underway " DFL_EM " Information %c current, altimeter %.2f\" Hg.", shift_name(shift), letter, static_cast<double>(altimeter));
    return b;
}

// ---- queueing -----------------------------------------------------------------------------------------------------------
void Comms::say_new_aircraft(const Aircraft& ac, bool inbound, const CommsWorld& w) {
    if (inbound) captions.push_paced(ac.radio_callsign, "APPROACH", CaptionCategory::Radio, inbound_checkin_text(ac, w), 5.5f, w.clock_min, false, false);
    else captions.push_paced(ac.radio_callsign, "RAMP", CaptionCategory::Radio, ramp_ready_text(ac, w), 5.0f, w.clock_min, false, false);
}

Exchange Comms::say_instruction(const std::string& cs, const Instr& instr, const CommsWorld& w, bool ambient) {
    Exchange ex = exchange_text(cs, instr, w);
    const TxPriority prio = ambient ? TxPriority::Routine : TxPriority::Instruction;
    const float ttl = ambient ? 20.0f : 60.0f;
    captions.push_exchange_with(prio, ttl, ex.speaker, "ATC", ex.call, cs, ex.badge, ex.readback, w.clock_min);
    return ex;
}

bool Comms::say_command(const Command& cmd, const Aircraft& ac, const CommandDetail& detail, const CommsWorld& w, Exchange* out) {
    Instr in;
    if (!instr_from_command(cmd, ac, *w.airport, detail, in)) return false;
    Exchange ex = say_instruction(ac.radio_callsign, in, w, false);
    if (out) *out = ex;
    return true;
}

void Comms::say_go_around(const Aircraft& ac, const CommsWorld& w) {
    captions.push_paced(ac.radio_callsign, "GO AROUND", CaptionCategory::Radio, go_around_text(ac, w), 5.5f, w.clock_min, true, false);
}

void Comms::say_emergency(const Aircraft& ac, const CommsWorld& w) {
    captions.push_paced(ac.radio_callsign, "MAYDAY", CaptionCategory::Emergency, emergency_text(ac, w), 8.0f, w.clock_min, true, false);
}

void Comms::say_ambient_emergency(const char* key, const std::string& speaker, const std::string& badge, const CommsWorld& w, float duration_s) {
    captions.push(speaker, badge, CaptionCategory::Emergency, emergency_text(key, speaker, w), duration_s, w.clock_min);
}

void Comms::say_emergency_resolved(const std::string& callsign, const CommsWorld& w) {
    TxRequest r(callsign, "SAFE", CaptionCategory::Emergency, callsign + " safely handled emergency!");
    r.with_min_duration(5.0f).with_clock(w.clock_min).as_silent();
    captions.submit(std::move(r));
}

void Comms::say_colleague(const std::string& name, const std::string& role, const Aircraft* about, const CommsWorld& w) {
    captions.push_paced(name, role, CaptionCategory::Colleague, colleague_text(name, role, about, w), 5.2f, w.clock_min, false, false);
}

void Comms::say_baggage(bool rescued, const CommsWorld& w) {
    captions.push_paced("Ramp Crew", "BAGGAGE", CaptionCategory::GroundCrew, baggage_text(rescued), 5.5f, w.clock_min, false, false);
}

void Comms::say_local(const std::string& speaker, const std::string& badge, CaptionCategory cat, const std::string& text, float duration_s, const CommsWorld& w) {
    captions.push(speaker, badge, cat, text, duration_s, w.clock_min);
}

void Comms::ingest(const std::vector<RadioEvent>& events, float clock_min) {
    for (const RadioEvent& e : events) {
        const bool tower = e.from == RadioEvent::From::Tower;
        bool emergency = false;
        if (e.urgent && !tower) {
            static const char* const MARKS[] = {"MAYDAY", "PAN-PAN", "NORDO", "MEDEVAC", "PRIORITY"};
            for (const char* m : MARKS) if (e.text.compare(0, std::char_traits<char>::length(m), m) == 0) emergency = true;
        }
        const std::string speaker = tower ? std::string("Tower") : e.callsign;
        TxRequest r(speaker, tower ? "TWR" : (emergency ? "MAYDAY" : "RADIO"), emergency ? CaptionCategory::Emergency : CaptionCategory::Radio, e.text);
        r.with_clock(clock_min).with_min_duration(5.0f).with_kind(tower ? SpeakerKind::Controller : SpeakerKind::Pilot);
        r.with_priority(emergency ? TxPriority::Emergency : (e.urgent ? TxPriority::Instruction : TxPriority::Routine));
        captions.submit(std::move(r));
    }
}

void Comms::tick(float dt) {
    captions.tick(dt);
    for (std::string& cs : chat.tick_corrections(dt)) expired_.push_back(std::move(cs));
}

} // namespace dfl
