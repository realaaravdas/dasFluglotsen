#include "Dfl/chat.h"
#include <algorithm>
#include <cmath>
#include <cstdio>

#define DFL_EM "\xE2\x80\x94"   // em dash (explicit bytes: independent of the compiler's source charset)

namespace dfl {
namespace {

const char* const NATO_PHONETIC[26] = {"Alpha", "Bravo", "Charlie", "Delta", "Echo", "Foxtrot", "Golf", "Hotel", "India", "Juliett", "Kilo", "Lima", "Mike",
                                       "November", "Oscar", "Papa", "Quebec", "Romeo", "Sierra", "Tango", "Uniform", "Victor", "Whiskey", "X-ray", "Yankee", "Zulu"};

std::string fixed(float v, int decimals) { char b[64]; std::snprintf(b, sizeof b, "%.*f", decimals, static_cast<double>(v)); return b; }
std::string padded(long v, int width) { char b[32]; std::snprintf(b, sizeof b, "%0*ld", width, v); return b; }
std::string num(long v) { return std::to_string(v); }

std::string lower(std::string s) { for (char& c : s) if (c >= 'A' && c <= 'Z') c = static_cast<char>(c + 32); return s; }
std::string cap_first(std::string s) { if (!s.empty() && s[0] >= 'a' && s[0] <= 'z') s[0] = static_cast<char>(s[0] - 32); return s; }
std::string lower_first(std::string s) { if (!s.empty() && s[0] >= 'A' && s[0] <= 'Z') s[0] = static_cast<char>(s[0] + 32); return s; }
bool starts_with(const std::string& s, const std::string& p) { return s.size() >= p.size() && s.compare(0, p.size(), p) == 0; }

bool has_digit(const std::string& s) { for (char c : s) if (c >= '0' && c <= '9') return true; return false; }

bool is_registration(const std::string& cs) {
    if (cs.find(' ') != std::string::npos || cs.size() < 4) return false;
    char f = cs[0];
    return ((f >= 'A' && f <= 'Z') || (f >= 'a' && f <= 'z')) && has_digit(cs);
}

std::string wind_phrase(float dir, float kts) {
    if (kts < 3.0f) return "wind calm";
    int d = static_cast<int>(std::round(dir / 10.0f)) * 10;
    d = ((d % 360) + 360) % 360;
    if (d == 0) d = 360;
    return "wind " + padded(d, 3) + " at " + num(static_cast<long>(std::round(kts)));
}

std::string join(const std::vector<std::string>& v, const char* sep) {
    std::string r; for (size_t i = 0; i < v.size(); ++i) { if (i) r += sep; r += v[i]; } return r;
}

} // namespace

std::string atis_word(char letter) {
    int up = (letter >= 'a' && letter <= 'z') ? letter - 32 : letter;
    int idx = up - 'A';
    if (up < 'A') idx = 0;   // saturating_sub
    return (idx >= 0 && idx < 26) ? NATO_PHONETIC[idx] : "Alpha";
}

std::string fmt_callsign(const std::string& cs) {
    std::vector<std::string> out; std::string cur;
    auto flush = [&] {
        if (cur.empty()) return;
        if (has_digit(cur) || cur.size() <= 3) out.push_back(cur);
        else out.push_back(cap_first(lower(cur)));
        cur.clear();
    };
    for (char c : cs) { if (c == ' ' || c == '\t' || c == '\n' || c == '\r') flush(); else cur += c; }
    flush();
    return join(out, " ");
}

std::string airport_freq(const AirportDef& ap, const std::string& facility) {
    uint32_t h = 7;
    for (unsigned char b : ap.icao) h = h * 31u + b;
    float f;
    if (facility == "tower") f = 118.0f + static_cast<float>(h % 99) * 0.1f;
    else if (facility == "ground") f = 121.6f + static_cast<float>((h / 7) % 4) * 0.1f;
    else if (facility == "approach") f = 119.0f + static_cast<float>((h / 11) % 90) * 0.1f;
    else f = 124.0f + static_cast<float>((h / 13) % 110) * 0.1f;
    return fixed(f, 1);
}

size_t ChatEngine::pick_unique(StdRng& rng, uint32_t domain, size_t count) {
    for (int i = 0; i < 8; ++i) {
        size_t choice = rng.gen_range(count);
        uint32_t key = domain * 100u + static_cast<uint32_t>(choice);
        if (std::find(recent_templates_.begin(), recent_templates_.end(), key) == recent_templates_.end()) {
            recent_templates_.push_back(key);
            if (recent_templates_.size() > 14) recent_templates_.pop_front();
            return choice;
        }
    }
    return rng.gen_range(count);
}

std::string ChatEngine::gen_inbound_checkin(StdRng& rng, const AirportDef& ap, const std::string& callsign, const std::string& rwy, char atis,
                                            float altimeter, WeatherType weather, uint16_t squawk) {
    const std::string atis_name = atis_word(atis);
    const std::string alt_str = fixed(altimeter, 2);
    const char* wx_remark;
    switch (weather) {
        case WeatherType::Fog: wx_remark = "breaking out near minimums"; break;
        case WeatherType::Rain: wx_remark = "light chop on the glidepath"; break;
        case WeatherType::Snow: wx_remark = "snow showers on final, braking action check requested"; break;
        case WeatherType::Thunderstorm: wx_remark = "deviating slightly around cells"; break;
        case WeatherType::WindShear: wx_remark = "reporting +/-15 kt airspeed bumps on short final"; break;
        default: wx_remark = "smooth air on approach"; break;
    }
    std::string app_kind = "ILS";
    if (ap.special_feature == "KowloonBuildingApproach") app_kind = "IGS 13 Checkerboard visual";
    else if (ap.special_feature == "SteepGlideslope") app_kind = "steep 5.5-degree glideslope";
    else if (ap.special_feature == "SimultaneousParallel") app_kind = "parallel ILS offset";

    const size_t t = pick_unique(rng, 1, 6);
    const std::string miles = num(rng.gen_range_i32_incl(4, 12));
    const std::string wx = wx_remark;
    switch (t) {
        case 0: return ap.city + " Tower, " + callsign + ", " + app_kind + " runway " + rwy + ", " + miles + " miles out, with information " + atis_name + ". " + wx + ".";
        case 1: return "Tower, " + callsign + ", " + miles + " miles from the airport on the " + app_kind + " for runway " + rwy + ", information " + atis_name + ", altimeter " + alt_str + ".";
        case 2: return ap.city + " Tower, " + callsign + ", squawking " + padded(squawk, 4) + ", established " + app_kind + " runway " + rwy + ", request landing clearance.";
        case 3: return ap.city + " Tower, good day, " + callsign + " inbound runway " + rwy + ", " + app_kind + ", information " + atis_name + " current, " + wx + ".";
        case 4: return "Tower, " + callsign + ", " + app_kind + " final runway " + rwy + ", " + wx + ", request landing clearance.";
        default: return ap.city + " Tower, " + callsign + ", outer marker runway " + rwy + ", we have information " + atis_name + " and altimeter " + alt_str + ".";
    }
}

std::string ChatEngine::gen_ramp_ready(StdRng& rng, const AirportDef& ap, const std::string& callsign, const std::string& gate, char atis, bool needs_deice) {
    const std::string atis_name = atis_word(atis);
    if (needs_deice) {
        switch (pick_unique(rng, 2, 3)) {
            case 0: return ap.city + " Ground, " + callsign + " at Gate " + gate + " with " + atis_name + ", requesting push and Type IV de-icing.";
            case 1: return "Ground, " + callsign + " buttoned up at " + gate + " " DFL_EM " frost on the wings, ready for pushback to the de-ice pad.";
            default: return callsign + " ready to push from " + gate + " with Information " + atis_name + ", we'll need a glycol spray before departure.";
        }
    }
    switch (pick_unique(rng, 3, 5)) {
        case 0: return ap.city + " Ground, " + callsign + ", gate " + gate + ", information " + atis_name + ", ready for pushback.";
        case 1: return "Ground, " + callsign + " at gate " + gate + ", request pushback and taxi, we have " + atis_name + ".";
        case 2: return ap.city + " Ground, " + callsign + " ready for pushback and engine start, gate " + gate + ", information " + atis_name + ".";
        case 3: return callsign + ", gate " + gate + ", information " + atis_name + ", request pushback and taxi clearance.";
        default: return "Ground, " + callsign + ", stand " + gate + ", doors closed, ready to push, information " + atis_name + ".";
    }
}

std::string ChatEngine::gen_clearance_readback(StdRng& rng, const std::string& kind, const std::string& cs, const std::string& rwy,
                                               const std::string& detail, float altimeter) {
    const size_t t = pick_unique(rng, 4, 4);
    if (kind == "LAND") {
        switch (t) {
            case 0: return "Cleared to land Runway " + rwy + ", altimeter " + fixed(altimeter, 2) + ", " + cs + ".";
            case 1: return "Copy cleared to land " + rwy + ", gear down three green, " + cs + ".";
            case 2: return "Runway " + rwy + ", cleared to land, we'll keep roll speed up to clear, " + cs + ".";
            default: return "Roger, cleared to land Runway " + rwy + ", " + cs + ".";
        }
    }
    if (kind == "TAKEOFF") {
        switch (t) {
            case 0: return "Cleared for takeoff Runway " + rwy + ", winds copied, " + cs + ".";
            case 1: return "Rolling Runway " + rwy + ", cleared for takeoff, " + cs + " " DFL_EM " see ya!";
            case 2: return "Runway " + rwy + ", cleared for immediate takeoff, advancing throttles, " + cs + ".";
            default: return "Cleared for takeoff " + rwy + ", switching Departure airborne, " + cs + ".";
        }
    }
    if (kind == "LINEUP") {
        switch (t) {
            case 0: return "Line up and wait Runway " + rwy + ", " + cs + ".";
            case 1: return "Into position and hold Runway " + rwy + ", " + cs + ".";
            case 2: return "Taxiing onto " + rwy + " to line up and wait, " + cs + ".";
            default: return "Holding on Runway " + rwy + ", waiting for takeoff release, " + cs + ".";
        }
    }
    if (kind == "HOLD") {
        switch (t) {
            case 0: return "Holding short of Runway " + rwy + ", " + cs + ".";
            case 1: return "Roger, brakes set, holding short as instructed, " + cs + ".";
            default: return "Wilco, stopping short of " + rwy + ", " + cs + ".";
        }
    }
    if (kind == "TAXIRWY") {
        switch (t) {
            case 0: return "Taxiing to Runway " + rwy + " via " + detail + ", " + cs + ".";
            case 1: return "Rolling to " + rwy + " via " + detail + ", keeping a lookout on the apron, " + cs + ".";
            default: return "Cleared to Runway " + rwy + " via " + detail + ", " + cs + ".";
        }
    }
    if (kind == "TAXIGATE") {
        switch (t) {
            case 0: return "Taxiing to Gate " + detail + " via " + rwy + ", " + cs + ".";
            case 1: return "Clear of the active, rolling to " + detail + " on " + rwy + ", " + cs + ".";
            default: return "Following the yellow line to Gate " + detail + ", " + cs + ".";
        }
    }
    if (kind == "GOAROUND") {
        if (swearing_enabled) {
            switch (t) {
                case 0: return "Shit, going around! Runway " + rwy + " isn't clear, TOGA power, " + cs + "!";
                case 1: return "Damn it, rolling TOGA off Runway " + rwy + " " DFL_EM " executing missed approach, " + cs + "!";
                case 2: return "What the hell, we're climbing out on the go-around off " + rwy + ", " + cs + "!";
                default: return "Crap, aborting approach Runway " + rwy + ", climbing 3,000, say heading, " + cs + "!";
            }
        }
        switch (t) {
            case 0: return "Going around, " + cs + ".";
            case 1: return "Going around runway " + rwy + ", " + cs + ".";
            default: return cs + ", going around, runway heading, 3,000.";
        }
    }
    return "Wilco, " + detail + ", " + cs + ".";
}

std::string ChatEngine::gen_emergency_callout(StdRng& rng, const std::string& kind, const std::string& cs, const std::string& rwy) {
    const size_t t = pick_unique(rng, 9, 3);
    if (swearing_enabled) {
        if (kind == "ENGINE_FIRE") switch (t) {
            case 0: return "MAYDAY, MAYDAY, MAYDAY! Oh shit, " + cs + " squawking 7700, number 2 engine is on fire, clear runway " + rwy + " now!";
            case 1: return "Holy shit, " + cs + " lost #2 engine in a bird strike " DFL_EM " compressor stall and fire! Priority landing " + rwy + "!";
            default: return "MAYDAY, MAYDAY, MAYDAY! Goddamn bird strike took out our right engine, " + cs + " squawking 7700, need trucks at runway " + rwy + "!";
        }
        if (kind == "GEAR") switch (t) {
            case 0: return "PAN-PAN! Damn nose gear won't lock green on " + cs + " " DFL_EM " squawking 7700, roll ARFF to Runway " + rwy + "!";
            case 1: return "Shit, " + cs + "'s nose gear indicator is stuck red! Squawking 7700, get foam on Runway " + rwy + "!";
            default: return "Hell of a hydraulic leak " DFL_EM " " + cs + " showing unsafe gear! Priority Runway " + rwy + ", emergency crews please!";
        }
        if (kind == "MEDICAL") switch (t) {
            case 0: return "MEDEVAC PRIORITY! " + cs + " squawking 7700 " DFL_EM " passenger's crashing back there, clear us straight onto " + rwy + " damn fast!";
            case 1: return "Shit, flight attendants calling cardiac emergency on " + cs + " " DFL_EM " 7700 set, need shortest vector to " + rwy + "!";
            default: return "PRIORITY! Medical crisis aboard " + cs + ", squawking 7700 " DFL_EM " get paramedics waiting at Runway " + rwy + "!";
        }
        if (kind == "NORDO") switch (t) {
            case 0: return "NORDO ALERT: " + cs + "'s damn VHF transceiver just died (7600) " DFL_EM " aim that Light Gun and flash GREEN!";
            case 1: return "Shit, " + cs + " went total radio blackout on 7600! Grab the Light Gun on the console!";
            default: return "Lost every damn comm frequency on " + cs + " (squawking 7600) " DFL_EM " watching the tower for GREEN light gun!";
        }
        if (kind == "FOD") switch (t) {
            case 0: return "FOD ALERT on Runway " + rwy + ": Some dumbass baggage cart spilled a suitcase onto the active! Ops dispatching!";
            case 1: return "Shit, suitcase right in the touchdown zone of Runway " + rwy + "! Ops truck rolling to grab it!";
            default: return "Damn bag fell straight off a tug onto Runway " + rwy + " " DFL_EM " hold short till Ops clears the FOD!";
        }
        if (kind == "POWER") switch (t) {
            case 0: return "GRID POWER LOSS! Everything just went black " DFL_EM " hit that damn red Emergency Alarm switch to kick in the generator!";
            case 1: return "Shit, main transformer tripped! Tower cab on battery " DFL_EM " slam the Emergency Alarm switch now!";
            default: return "What the hell, lost main grid power! Hit the red Emergency Alarm switch for backup generators!";
        }
        switch (t) {
            case 0: return "MICROBURST ALERT: Holy shit, +/-25 kt wind shear slamming short final! Expect go-arounds!";
            case 1: return "Windshear warning! Damn microburst sitting right over final " DFL_EM " airspeed jumping everywhere!";
            default: return "Oh shit, severe microburst & downdrafts on final " DFL_EM " +/-25 kt shear, warn inbound crews!";
        }
    }
    if (kind == "ENGINE_FIRE") return "MAYDAY, MAYDAY, MAYDAY, " + cs + " squawking 7700, number 2 engine fire after a bird strike, requesting immediate priority landing runway " + rwy + "!";
    if (kind == "GEAR") return "PAN-PAN, PAN-PAN, PAN-PAN, " + cs + " squawking 7700, unsafe nose gear indication, requesting runway " + rwy + " and fire trucks standing by!";
    if (kind == "MEDICAL") return "MEDEVAC PRIORITY! " + cs + " squawking 7700 " DFL_EM " ill passenger aboard, requesting direct clearance to " + rwy + "!";
    if (kind == "NORDO") return "NORDO ALERT: " + cs + " squawking 7600 " DFL_EM " lost VHF radio! Look at them and flash GREEN Light Gun to clear!";
    if (kind == "FOD") return "FOD ALERT on Runway " + rwy + ": A rogue suitcase fell off a baggage tug! Ops truck dispatching!";
    if (kind == "POWER") return "GRID POWER LOSS! Hit the red Emergency Alarm switch to kick in the backup generator!";
    return "MICROBURST ALERT: Severe +/-25 kt wind shear on short final! Expect go-arounds.";
}

std::string ChatEngine::gen_colleague_chatter(StdRng& rng, const std::string& /*colleague_name*/, const std::string& role, const AirportDef& ap,
                                              const std::string& ac, const std::string& taxiway, bool is_heavy, WeatherType weather,
                                              ShiftPeriod shift, int visibility_m, float alertness) {
    const size_t t = pick_unique(rng, 5, 6);
    if (is_heavy && t == 0) return "Watch wake turbulence behind " + ac + " " DFL_EM " give the next arrival an extra mile.";
    if (alertness < 55.0f && t == 1) {
        if (swearing_enabled) return "You look wrecked over there " DFL_EM " grab a damn espresso before we lose separation!";
        return "You're looking a bit faded over there " DFL_EM " brew a fresh cup from the espresso counter!";
    }
    if ((weather == WeatherType::Thunderstorm || weather == WeatherType::WindShear) && t == 2) {
        if (swearing_enabled) return "This weather at " + ap.icao + " is absolute hell today " DFL_EM " brace for missed approaches.";
        return "Heavy convective weather around " + ap.icao + " today " DFL_EM " stay sharp on go-arounds.";
    }
    if (role == "Ground Controller") {
        switch (t) {
            case 0: return ac + " just crossed taxiway " + taxiway + " " DFL_EM " tug crews are hustling today.";
            case 1: return "Baggage train #2 almost dropped another load near " + ac + "'s stand.";
            case 2: return "Ramp supervisor says fuel and lavatory trucks are keeping up at " + ap.icao + ".";
            case 3: return "Ground picture looks tidy around " + ac + "; watch for pushback conflicts.";
            case 4:
                if (ap.icao == "EDDI") return "Somebody tell those kite-flyers on Runway 27R there's a Cessna inbound!";
                if (ap.icao == "VHHX") return "You can practically see people cooking dinner in Kowloon Tong from here.";
                return "Apron traffic moving smoothly around taxiway " + taxiway + ".";
            default: return "Coordinating gate turnarounds for " + ac + "; tell me when you want them on " + taxiway + ".";
        }
    }
    if (role == "Local Controller") {
        switch (t) {
            case 0: return "Keeping binoculars on " + ac + " " DFL_EM " clean spacing on final.";
            case 1: return "Light gun's charged on the rail in case anyone loses VHF on this " + lower(shift_name(shift)) + " shift.";
            case 2: return "Winds picking up slightly for " + ac + "; check the PAPI lights out the front glass.";
            case 3:
                if (ap.has_shuttle()) return "Need a view from the other side? Hit the shuttle over to the second " + ap.icao + " tower.";
                return "Visuals on " + ac + " look solid through the cab glass.";
            default: return ac + " is tracking nicely; radar sweep looks clean.";
        }
    }
    switch (t) {
        case 0: return "Visibility holding at " + num(visibility_m) + "m in " + weather_name(weather) + " conditions at " + ap.icao + ".";
        case 1: return "Quiet professionalism, folks " DFL_EM " keep those readbacks tight and watch the hold-short bars.";
        case 2: return std::string(shift_name(shift)) + " shift traffic wave building at " + ap.city + " " DFL_EM " grab a donut if you need sugar.";
        case 3: return "Remember " + ap.icao + "'s quirk: " + ap.famous_for + ".";
        default: return "Headquarters commended last hour's on-time movements. Keep it rolling.";
    }
}

std::string ChatEngine::gen_ground_baggage_drop(StdRng& rng, bool rescued) {
    const size_t t = pick_unique(rng, 6, 3);
    if (!rescued) {
        if (swearing_enabled) switch (t) {
            case 0: return "Ramp Baggage #2: Oh shit, took that turn too fast " DFL_EM " suitcase just flew off Cart 2! Stopping to grab it.";
            case 1: return "Ramp Crew: Damn it, hold ramp behind Tug 2, someone's bag just bounced onto the apron!";
            default: return "Tug Driver: Crap, lost a red duffel off the trailer again " DFL_EM " hopping out to grab it!";
        }
        switch (t) {
            case 0: return "Ramp Baggage #2: Whoa, hard left turn " DFL_EM " suitcase bounced off Cart 2! Stopping to grab it.";
            case 1: return "Ramp Crew: Hold ramp behind Tug 2, someone's hard-shell roller just popped onto the tarmac!";
            default: return "Tug Driver: Hey, lost a bright red duffel off the trailer " DFL_EM " hopping out to retrieve it!";
        }
    }
    switch (t) {
        case 0: return "Ramp Baggage #2: Suitcase strapped back in tight. Clear behind us, rolling to the belt!";
        case 1: return "Ramp Crew: Rogue bag recovered and stowed " DFL_EM " zero FOD left on the apron.";
        default: return "Tug Driver: Got it! Back on the tractor and heading to the terminal.";
    }
}

std::string ChatEngine::gen_handoff_or_landed(StdRng& rng, bool is_landing, const std::string& cs, const std::string& rwy) {
    const size_t t = pick_unique(rng, 7, 4);
    if (is_landing) {
        switch (t) {
            case 0: return cs + " down smoothly on " + rwy + ", vacating high-speed.";
            case 1: return "Touchdown Runway " + rwy + ", reverse thrust out, clearing active for Ground, " + cs + ".";
            case 2: return cs + " clear of Runway " + rwy + ", switching over to Ground.";
            default: return "Safe arrival on " + rwy + ", taxiing off the stripe, " + cs + ".";
        }
    }
    switch (t) {
        case 0: return cs + " airborne off " + rwy + ", over to Departure " DFL_EM " good day!";
        case 1: return "Positive rate, gear up, " + cs + " switching Departure. Thanks for the climb!";
        case 2: return "Leaving your airspace out of " + rwy + ", see you next leg, " + cs + "!";
        default: return cs + " passing 2,500 feet, contacting Departure now.";
    }
}

std::vector<std::string> ChatEngine::tick_corrections(float dt) {
    std::vector<std::string> expired;
    for (Correction& c : corrections_) c.age_s += dt;
    std::vector<Correction> kept;
    for (Correction& c : corrections_) {
        if (c.age_s > 25.0f) expired.push_back(c.callsign); else kept.push_back(std::move(c));
    }
    corrections_ = std::move(kept);
    return expired;
}

std::string ChatEngine::wrong_runway(StdRng& rng, const AirportDef& ap, const std::string& rwy) {
    std::vector<std::string> all;
    for (const RunwayDef& r : ap.runways) { all.push_back(r.designator_a); all.push_back(r.designator_b); }
    all.erase(std::remove_if(all.begin(), all.end(), [&](const std::string& d) { return d == rwy || d.empty(); }), all.end());
    if (all.empty()) return rwy;
    return all[rng.gen_range(all.size())];
}

Exchange ChatEngine::gen_exchange(StdRng& rng, const ExchangeCtx& ctx, const Instr& instr) {
    const std::string full = fmt_callsign(ctx.callsign);
    const bool first = contacted_.find(ctx.callsign) == contacted_.end();
    contacted_.insert(ctx.callsign);
    if (contacted_.size() > 200) contacted_.clear();
    const std::string cs = (!first && is_registration(full)) ? full.substr(full.size() - 3) : full;

    const char* key = "";
    const char* badge = "GROUND";
    bool is_ground = false;
    switch (instr.kind) {
        case Instr::Kind::ClearLand: key = "land"; badge = "CLEARANCE"; break;
        case Instr::Kind::ClearTakeoff: key = "takeoff"; badge = "TAKEOFF"; break;
        case Instr::Kind::LineUp: key = "lineup"; badge = "LINE UP"; break;
        case Instr::Kind::HoldShort: key = "hold"; badge = "HOLD"; break;
        case Instr::Kind::Taxi: key = "taxi"; is_ground = true; break;
        case Instr::Kind::CrossRunway: key = "cross"; is_ground = true; break;
        case Instr::Kind::ContinueTaxi: key = "continue"; is_ground = true; break;
        case Instr::Kind::GoAround: key = "goaround"; badge = "GO AROUND"; break;
        case Instr::Kind::Handoff: key = "handoff"; badge = "HANDOFF"; is_ground = instr.facility == "tower"; break;
        case Instr::Kind::DeIce: key = "deice"; badge = "DE-ICE"; is_ground = true; break;
        case Instr::Kind::EmergencyPriority: key = "priority"; badge = "CLEARANCE"; break;
    }

    bool was_wrong = false;
    for (const Correction& c : corrections_) if (c.callsign == ctx.callsign && c.key == key) was_wrong = true;
    corrections_.erase(std::remove_if(corrections_.begin(), corrections_.end(), [&](const Correction& c) { return c.callsign == ctx.callsign; }), corrections_.end());

    const std::string wind = wind_phrase(ctx.wind_dir_deg, ctx.wind_kts);
    const size_t v = pick_unique(rng, 10, 3);
    const AirportDef& ap = *ctx.ap;
    const std::string rwy = instr.rwy ? *instr.rwy : std::string();

    auto hold_text = [](const HoldShortPoint& h) { return h.rwy ? "hold short of runway " + *h.rwy : "hold short at " + h.node; };
    struct TaxiText { std::string prefix, body, hold; };
    auto taxi_text = [&](const std::optional<std::string>& dest_rwy, const std::optional<std::string>& to_gate, const std::vector<std::string>& via,
                         const std::optional<HoldShortPoint>& hs) {
        TaxiText r;
        if (dest_rwy) r.prefix = "runway " + *dest_rwy + ", ";
        const std::string via_s = join(via, ", ");
        if (to_gate && via.empty()) r.body = "taxi to gate " + *to_gate;
        else if (to_gate) r.body = "taxi to gate " + *to_gate + " via " + via_s;
        else if (via.empty()) r.body = "taxi via the ramp";
        else r.body = "taxi via " + via_s;
        if (hs) r.hold = ", " + hold_text(*hs);
        return r;
    };

    // possibly wrong readback at high difficulty (never when correcting a previous error)
    const bool can_err = ctx.difficulty >= 0.7f && !was_wrong && rng.gen_bool(0.25);
    bool wrong = false;
    std::string call, readback;
    switch (instr.kind) {
        case Instr::Kind::ClearLand: {
            if (v == 0) call = cs + ", " + wind + ", runway " + rwy + ", cleared to land.";
            else if (v == 1) call = cs + ", runway " + rwy + ", cleared to land, " + wind + ".";
            else call = cs + ", " + wind + ", runway " + rwy + " cleared to land.";
            std::string rb_rwy = rwy;
            if (can_err) { wrong = true; rb_rwy = wrong_runway(rng, ap, rwy); }
            if (rng.gen_bool(0.5)) readback = "Cleared to land runway " + rb_rwy + ", " + cs + ".";
            else readback = "Runway " + rb_rwy + ", cleared to land, " + cs + ".";
            break;
        }
        case Instr::Kind::ClearTakeoff: {
            if (v == 0) call = cs + ", " + wind + ", runway " + rwy + ", cleared for takeoff.";
            else call = cs + ", runway " + rwy + ", " + wind + ", cleared for takeoff.";
            std::string rb_rwy = rwy;
            if (can_err) { wrong = true; rb_rwy = wrong_runway(rng, ap, rwy); }
            readback = "Runway " + rb_rwy + ", cleared for takeoff, " + cs + ".";
            break;
        }
        case Instr::Kind::LineUp: {
            std::string rb_rwy = rwy;
            if (can_err) { wrong = true; rb_rwy = wrong_runway(rng, ap, rwy); }
            call = cs + ", runway " + rwy + ", line up and wait.";
            readback = "Runway " + rb_rwy + ", line up and wait, " + cs + ".";
            break;
        }
        case Instr::Kind::HoldShort: {
            std::string rb_rwy = rwy;
            if (can_err) { wrong = true; rb_rwy = wrong_runway(rng, ap, rwy); }
            call = cs + ", hold short of runway " + rwy + ".";
            readback = "Hold short of runway " + rb_rwy + ", " + cs + ".";
            break;
        }
        case Instr::Kind::Taxi: {
            TaxiText tt = taxi_text(instr.rwy, instr.to_gate, instr.via, instr.hold_short);
            call = cs + ", " + tt.prefix + tt.body + tt.hold + ".";
            std::optional<std::string> rdest = instr.rwy;
            std::vector<std::string> rvia = instr.via;
            if (can_err) {
                if (instr.rwy) { rdest = wrong_runway(rng, ap, *instr.rwy); wrong = true; }
                else {
                    for (std::string& l : rvia) {
                        if (l.size() == 1 && l[0] >= 'A' && l[0] <= 'Z' && l[0] != 'Z') { l[0] = static_cast<char>(l[0] + 1); wrong = true; break; }
                    }
                }
            }
            TaxiText t2 = taxi_text(rdest, instr.to_gate, rvia, instr.hold_short);
            readback = cap_first(t2.prefix) + (t2.prefix.empty() ? cap_first(t2.body) : t2.body) + t2.hold + ", " + cs + ".";
            break;
        }
        case Instr::Kind::CrossRunway: {
            const std::string r = instr.rwy ? "runway " + *instr.rwy : std::string("the runway");
            std::string rb_r = r;
            if (can_err && instr.rwy) { wrong = true; rb_r = "runway " + wrong_runway(rng, ap, *instr.rwy); }
            call = cs + ", cross " + r + ".";
            readback = "Cross " + rb_r + ", " + cs + ".";
            break;
        }
        case Instr::Kind::ContinueTaxi:
            call = cs + ", continue taxi.";
            readback = v == 0 ? "Continue taxi, " + cs + "." : "Continuing, " + cs + ".";
            break;
        case Instr::Kind::GoAround: {
            if (swearing_enabled && rng.gen_bool(0.3)) readback = "Going around " DFL_EM " damn, runway " + rwy + " isn't clear! Runway heading, 3,000, " + cs + ".";
            else readback = "Going around, runway heading, 3,000, " + cs + ".";
            call = cs + ", go around, fly runway heading, climb and maintain 3,000.";
            break;
        }
        case Instr::Kind::Handoff: {
            const std::string f = airport_freq(ap, instr.facility);
            call = cs + ", contact " + instr.facility + " " + f + ", good day.";
            readback = "Contact " + instr.facility + " " + f + ", good day, " + cs + ".";
            break;
        }
        case Instr::Kind::DeIce:
            call = cs + ", taxi to de-icing pad " + instr.pad + ".";
            readback = "Taxi to de-icing pad " + instr.pad + ", " + cs + ".";
            break;
        case Instr::Kind::EmergencyPriority:
            call = cs + ", roger, emergency priority granted, runway " + rwy + ", cleared to land, emergency services standing by.";
            readback = "Cleared to land runway " + rwy + ", " + cs + ".";
            break;
    }

    if (was_wrong) {
        const std::string prefix = cs + ", ";
        const std::string rest = starts_with(call, prefix) ? cap_first(call.substr(prefix.size())) : call;
        call = cs + ", negative. " + rest;
        readback = "Sorry, " + lower_first(readback);
    }
    if (wrong) corrections_.push_back({ctx.callsign, key, 0.0f});

    Exchange x;
    x.speaker = is_ground ? "Ground" : "Tower";
    x.badge = badge; x.call = std::move(call); x.readback = std::move(readback); x.wrong = wrong; x.corrected = was_wrong;
    return x;
}

} // namespace dfl
