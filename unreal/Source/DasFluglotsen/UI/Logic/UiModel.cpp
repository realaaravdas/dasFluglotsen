#include "UI/Logic/UiModel.h"
#include <algorithm>
#include <cctype>
#include <cmath>
#include <cstdio>

namespace dfl_ui {

// ------------------------------------------------------------------ formatting
const char* weather_name(dfl::WeatherType w) {
    switch (w) {
        case dfl::WeatherType::Clear: return "Clear";
        case dfl::WeatherType::Cloudy: return "Cloudy";
        case dfl::WeatherType::Rain: return "Rain";
        case dfl::WeatherType::Fog: return "Fog";
        case dfl::WeatherType::Snow: return "Snow";
        case dfl::WeatherType::Thunderstorm: return "Thunderstorm";
        case dfl::WeatherType::WindShear: return "Wind shear";
    }
    return "";
}
float visibility_m(dfl::WeatherType w) {
    switch (w) {
        case dfl::WeatherType::Clear: return 16000.0f;
        case dfl::WeatherType::Cloudy: return 12000.0f;
        case dfl::WeatherType::Rain: return 5800.0f;
        case dfl::WeatherType::Snow: return 3400.0f;
        case dfl::WeatherType::Fog: return 1600.0f;
        case dfl::WeatherType::Thunderstorm: return 2800.0f;
        case dfl::WeatherType::WindShear: return 6200.0f;
    }
    return 10000.0f;
}
static std::string fmt(const char* f, double a = 0, double b = 0, double c = 0) {
    char buf[160]; std::snprintf(buf, sizeof buf, f, a, b, c); return buf;
}
std::string time_str(float hours) {
    float h = std::fmod(hours, 24.0f); if (h < 0) h += 24.0f;
    int total = (int)(h * 60.0f + 0.5f) % (24 * 60);
    char buf[16]; std::snprintf(buf, sizeof buf, "%02d:%02d", total / 60, total % 60); return buf;
}
std::string atis_letter(int index) { int i = ((index % 26) + 26) % 26; return std::string(1, (char)('A' + i)); }
std::string heading3(float deg) {
    int d = (int)std::lround(deg) % 360; if (d < 0) d += 360; if (d == 0) d = 360;   // aviation: 360 not 000
    char buf[8]; std::snprintf(buf, sizeof buf, "%03d", d); return buf;
}
std::string wind_str(float dir, float kts) { return heading3(dir) + "/" + std::to_string((int)std::lround(kts)) + " kt"; }
std::string atis_text(const std::string& icao, int letter, dfl::WeatherType w, float wd, float ws, float alt) {
    char buf[320];
    std::snprintf(buf, sizeof buf, "%s ATIS information %s.  %s.  Wind %s at %d kt.  Visibility %d m.  Altimeter %.2f inHg.",
                  icao.c_str(), atis_letter(letter).c_str(), weather_name(w), heading3(wd).c_str(), (int)std::lround(ws),
                  (int)visibility_m(w), (double)alt);
    return buf;
}
std::string altitude_ft_str(float m) { int ft = (int)(std::lround(m * 3.28084f / 10.0f) * 10); return std::to_string(ft); }
std::string region_name(dfl::RegionTag r) {
    switch (r) {
        case dfl::RegionTag::US: return "US"; case dfl::RegionTag::UK: return "UK"; case dfl::RegionTag::Sweden: return "Sweden";
        case dfl::RegionTag::Switzerland: return "Swiss"; case dfl::RegionTag::Germany: return "Germany"; case dfl::RegionTag::India: return "India";
        case dfl::RegionTag::ChinaHK: return "China/HK"; case dfl::RegionTag::Global: return "Global";
    }
    return "";
}
std::string clock_reputation_chip(float rep) { return "REP " + std::to_string((int)std::lround(rep)) + "%"; }
int reputation_class(float rep) { return rep > 70.0f ? 2 : (rep > 40.0f ? 1 : 0); }

// ------------------------------------------------------------------ difficulty
const char* difficulty_name(float l) {
    if (l < 0.2f) return "Trainee";
    if (l < 0.45f) return "Controller";
    if (l < 0.7f) return "Senior Controller";
    if (l < 0.9f) return "Supervisor";
    return "Realistic Hell";
}
static dfl::Rgb mixc(const dfl::Rgb& a, const dfl::Rgb& b, float t) {
    t = std::min(std::max(t, 0.0f), 1.0f); dfl::Rgb o; o.r = a.r + (b.r - a.r) * t; o.g = a.g + (b.g - a.g) * t; o.b = a.b + (b.b - a.b) * t; return o;
}
dfl::Rgb tier_color(float level) {
    const dfl::Rgb green{74 / 255.f, 222 / 255.f, 128 / 255.f}, amber{1.f, 176 / 255.f, 32 / 255.f}, red{250 / 255.f, 92 / 255.f, 84 / 255.f};
    return level < 0.5f ? mixc(green, amber, level / 0.5f) : mixc(amber, red, (level - 0.5f) / 0.5f);
}
float traffic_mult(float level) { return 0.35f + level * 1.35f; }
std::vector<std::string> difficulty_summary(float level) {
    dfl::Difficulty d; d.level = level;
    std::vector<std::string> v;
    v.push_back(fmt("Traffic volume x%.2f", traffic_mult(level)));
    v.push_back(d.auto_taxi() ? "Taxi routing: one-click auto taxi allowed" : "Taxi routing: you choose the taxiways on the radar");
    v.push_back(d.crossing_clearance() ? "Runway crossings: you clear every crossing" : "Runway crossings: automatic");
    v.push_back(d.hold_short_required() ? "Hold-short points: honoured" : "Hold-short points: optional");
    v.push_back(d.ground_conflicts() ? "Taxi conflicts between aircraft are possible" : "No ground conflicts between aircraft");
    return v;
}

// ------------------------------------------------------------------ captions
float CaptionLog::estimate_duration(const std::string& text) {
    int words = 0; bool in = false;
    for (char c : text) { bool sp = std::isspace((unsigned char)c) != 0; if (!sp && !in) ++words; in = !sp; }
    return std::min(std::max(1.2f + 0.38f * (float)words, 2.5f), 9.0f);
}
void CaptionLog::push(CaptionChannel ch, const std::string& badge, const std::string& speaker, const std::string& text, bool emergency, float duration_s) {
    Caption c; c.channel = ch; c.badge = badge; c.speaker = speaker; c.text = text; c.emergency = emergency; c.clock = clock_;
    c.total = c.ttl = duration_s > 0 ? duration_s : estimate_duration(text);
    active_.push_back(c);
    if (active_.size() > kMaxActive) active_.erase(active_.begin(), active_.begin() + (active_.size() - kMaxActive));
    history_.push_back(c);
    if (history_.size() > kMaxHistory) history_.erase(history_.begin(), history_.begin() + (history_.size() - kMaxHistory));
    ++version_;
}
void CaptionLog::push_radio(const dfl::RadioEvent& e) {
    const bool tower = e.from == dfl::RadioEvent::From::Tower;
    push(CaptionChannel::Radio, tower ? "TWR" : "PILOT", tower ? "Tower" : e.callsign, e.text, e.urgent);
}
void CaptionLog::tick(float dt) {
    bool changed = false;
    for (Caption& c : active_) c.ttl -= dt;
    size_t before = active_.size();
    active_.erase(std::remove_if(active_.begin(), active_.end(), [](const Caption& c) { return c.ttl <= 0; }), active_.end());
    changed = active_.size() != before;
    if (changed) ++version_;
}
void CaptionLog::clear() { active_.clear(); history_.clear(); ++version_; }

// ------------------------------------------------------------------ selection / waiting
uint32_t choose_selected(const std::vector<dfl::Aircraft>& ac, uint32_t current) {
    for (const dfl::Aircraft& a : ac) if (a.id == current && a.phase != dfl::FlightPhase::Departed) return current;
    uint32_t best = 0; float bw = -1;
    for (const dfl::Aircraft& a : ac) {
        if (a.phase == dfl::FlightPhase::Departed) continue;
        Status s = status_of(a);
        if (s.waiting && a.wait_s > bw) { bw = a.wait_s; best = a.id; }
    }
    if (best) return best;
    for (const dfl::Aircraft& a : ac) {
        if (a.phase == dfl::FlightPhase::Departed) continue;
        if (status_of(a).sev >= Sev::Wait) return a.id;
    }
    for (const dfl::Aircraft& a : ac) if (a.phase != dfl::FlightPhase::Departed) return a.id;
    return 0;
}
uint32_t cycle_selected(const std::vector<dfl::Aircraft>& ac, uint32_t current, int dir) {
    if (ac.empty()) return 0;
    long idx = -1;
    for (size_t i = 0; i < ac.size(); ++i) if (ac[i].id == current) { idx = (long)i; break; }
    const long n = (long)ac.size();
    long i = idx < 0 ? (dir > 0 ? 0 : n - 1) : ((idx + (dir >= 0 ? 1 : -1)) % n + n) % n;
    return ac[(size_t)i].id;
}
std::vector<WaitingRow> waiting_rows(const std::vector<dfl::Aircraft>& ac, size_t max_rows) {
    std::vector<WaitingRow> rows;
    for (const dfl::Aircraft& a : ac) {
        Status s = status_of(a);
        if (!(s.waiting && (a.wait_s > 3.0f || s.sev == Sev::Alert))) continue;
        WaitingRow r; r.id = a.id; r.callsign = a.radio_callsign.empty() ? a.callsign : a.radio_callsign;
        r.short_text = s.short_text; r.wait_s = a.wait_s; r.sev = s.sev; r.emergency = a.emergency != dfl::EmergencyKind::None;
        rows.push_back(r);
    }
    std::stable_sort(rows.begin(), rows.end(), [](const WaitingRow& x, const WaitingRow& y) { return x.wait_s > y.wait_s; });
    if (rows.size() > max_rows) rows.resize(max_rows);
    return rows;
}
int waiting_urgency(const std::vector<WaitingRow>& rows) {
    float worst = 0; for (const WaitingRow& r : rows) worst = std::max(worst, r.wait_s);
    return worst > 120.0f ? 2 : (worst > 45.0f ? 1 : 0);
}
int count_waiting(const std::vector<dfl::Aircraft>& ac) {
    int n = 0; for (const dfl::Aircraft& a : ac) if (status_of(a).waiting) ++n; return n;
}
std::vector<uint32_t> lane_ids(const std::vector<dfl::Aircraft>& ac, Lane lane) {
    struct K { uint32_t id; bool waiting; int sev; std::string cs; };
    std::vector<K> ks;
    for (const dfl::Aircraft& a : ac) {
        if (a.phase == dfl::FlightPhase::Departed || lane_of(a.phase) != lane) continue;
        Status s = status_of(a); ks.push_back({a.id, s.waiting, sev_rank(s.sev), a.callsign});
    }
    std::stable_sort(ks.begin(), ks.end(), [](const K& x, const K& y) {
        if (x.waiting != y.waiting) return x.waiting;
        if (x.sev != y.sev) return x.sev > y.sev;
        return x.cs < y.cs;
    });
    std::vector<uint32_t> out; for (const K& k : ks) out.push_back(k.id); return out;
}
std::string tag_line_alt_spd(const dfl::Aircraft& a) {
    return altitude_ft_str(a.pos.y) + " ft  " + std::to_string((int)std::lround(a.speed_kts)) + " kt";
}
std::string clearance_data_line(const dfl::AirportDef& ap, const dfl::Aircraft& a) {
    Status s = status_of(a);
    if (s.waiting && !s.long_text.empty()) return "Waiting: " + s.long_text;
    char sq[8]; std::snprintf(sq, sizeof sq, "%04u", (unsigned)a.squawk);
    return "RWY " + assigned_designator(ap, a) + "  SQK " + sq + "  " + tag_line_alt_spd(a);
}
bool parse_prompt(const std::string& p, std::string& key, std::string& text) {
    if (p.size() < 3 || p[0] != '[') return false;
    size_t e = p.find(']'); if (e == std::string::npos || e < 2) return false;
    key = p.substr(1, e - 1); text = trim(p.substr(e + 1));
    const std::string yos = "Yosemite ";
    if (text.compare(0, yos.size(), yos) == 0) text = text.substr(yos.size());
    return true;
}

// ------------------------------------------------------------------ menu
std::string trim(const std::string& s) {
    size_t a = 0, b = s.size();
    while (a < b && std::isspace((unsigned char)s[a])) ++a;
    while (b > a && std::isspace((unsigned char)s[b - 1])) --b;
    return s.substr(a, b - a);
}
std::vector<AirportRow> filter_airports(const std::vector<dfl::AirportSummary>& idx, int region_filter) {
    std::vector<AirportRow> rows;
    for (size_t i = 0; i < idx.size(); ++i) {
        const dfl::AirportSummary& a = idx[i];
        if (region_filter >= 0 && (int)a.region != region_filter) continue;
        AirportRow r; r.index = i;
        r.label = a.icao + (a.iata.empty() ? "" : " (" + a.iata + ")") + "  " + a.city + ", " + a.country + "   " + std::to_string(a.runways) + " RWY";
        rows.push_back(r);
    }
    std::sort(rows.begin(), rows.end(), [&](const AirportRow& x, const AirportRow& y) { return idx[x.index].icao < idx[y.index].icao; });
    return rows;
}
bool looks_like_save_code(const std::string& s) { std::string t = trim(s); return t.compare(0, 5, "DFL1:") == 0 && t.size() > 5; }

// ------------------------------------------------------------------ tutorial (src/tutorial.rs STEPS, verbatim)
static const TutorialStep kSteps[] = {
    {"Welcome to the tower",
     "You are the local controller. Everything outside the glass is live traffic. Look around by dragging the mouse and walk the cab with W A S D. A door on the east side of the cab leads out onto the balcony: step outside for an open view of the airfield.",
     "Mouse drag  |  W A S D  |  east door = balcony", false},
    {"Launch the camera drone",
     "Press B to launch a camera drone from the tower and fly it over the field: W A S D to fly, Space to climb, Ctrl or C to descend, Shift to boost. Press B again to recall it. Aircraft stop for a drone parked in their way, so do not hover over a runway.",
     "B launch / recall  |  Space up  |  Ctrl down  |  Shift boost", false},
    {"Leave the tower",
     "The elevator in the cab takes you down to the terminal concourse or the apron, where you can walk (Shift to sprint, C to crouch, F for the flashlight) and drive the electric buggies (E to get in). Before you go, ask a colleague to cover the console [H]. The handheld radio [R] clears the longest-waiting aircraft. Leave without cover and aircraft keep waiting - whatever goes wrong is on you.",
     "Elevator  |  H ask cover  |  R radio  |  E interact", false},
    {"Find your traffic",
     "Floating tags sit over each aircraft. A tag with a coloured outline and a short status (WAIT TAXI, HOLD XING, REQ LAND...) is waiting on you; the 'waiting on you' card on the left lists them too. Click a tag to select that aircraft; the clearance bar at the bottom shows what you can do with it.",
     "Click a tag  |  clearance bar", false},
    {"Open the ATC computer", "Your radar, flight strips and ATIS live on the console. Open it now.", "Press Tab", true},
    {"The radar: zoom and pan",
     "Scroll the mouse wheel to zoom around the cursor, drag to pan. The toolbar has zoom buttons, fit-airfield, centre on tower, centre on selected and a wide view. Runways show their numbers, taxiways their letters, gates their names, and yellow double bars mark the hold-short points before each runway. Labels appear as you zoom in.",
     "Wheel zoom  |  drag pan  |  toolbar", false},
    {"Arrivals",
     "An arrival on final shows REQ LAND. Select it and press 'Clear to land'. If the runway is not clear, press 'Go around'. Never clear two aircraft onto the same runway.",
     "Clear to land  |  Go around", false},
    {"Build a taxi route",
     "After landing, the aircraft vacates and stops: WAIT TAXI. Select it and press 'Route taxi'. The radar zooms to it, its gate is marked DEST, and the nodes you can go to next are highlighted with the taxiway name. Click them one after another, or click a far node to add the shortest connection. The readout shows what you will say: 'Taxi via Alpha, Bravo, to gate G10'. Undo with right-click or Backspace, then press 'Issue taxi route'.",
     "Route taxi  |  click nodes  |  Issue taxi route", false},
    {"Runway crossings and hold short",
     "Routes that cross a runway make the aircraft stop at the hold-short bars and call HOLD XING. Check the runway is clear, then press 'Cross runway'. From Senior Controller difficulty upwards you can also place your own hold-short marker on a route and release the aircraft with 'Continue taxi'. If your route ends early, the pilot stops and asks for further instructions.",
     "Cross runway  |  Continue taxi  |  Add hold-short", false},
    {"Departures",
     "A turned-around aircraft at the gate shows READY PUSH. Route it to the runway threshold the same way. At the runway it holds short: press 'Line up and wait', then 'Cleared for takeoff' once the runway is empty. Use 'De-ice' in winter weather.",
     "Route taxi  |  Line up and wait  |  Cleared for takeoff", false},
    {"Strips and ATIS",
     "The Flight Strips tab lists arrivals, ground traffic and departures, with what each aircraft is waiting for and the right buttons for its phase: Clear to land, Route taxi, Cross runway, Line up, Take off, Go around. The ATIS tab sets weather and time of day.",
     "Strips  |  ATIS", false},
    {"Difficulty",
     "Press Esc for the menu and drag the Difficulty slider. Trainee and Controller allow one-click auto taxi; from Controller upwards aircraft wait for your runway-crossing clearance; Senior Controller honours hold-short points; higher tiers add traffic and taxi conflicts. This tutorial runs at Controller.",
     "Esc  |  Difficulty slider", false},
    {"Emergencies",
     "Aircraft with an emergency show red. Grant priority, clear their runway and keep everything else away. Fire trucks and ambulances respond on their own.",
     "Emergency priority", false},
    {"Make the cab yours",
     "Aim at objects in the cab and press E: coffee, light gun, binoculars, blinds, the elevator and more. Tab closes the computer, F11 toggles fullscreen and the menu saves your game.",
     "E  |  Tab  |  F11  |  Esc", false},
    {"You have the tower", "Keep aircraft separated, keep the runways flowing, and keep everyone safe. Good luck, Controller.", "", false},
};
int Tutorial::step_count() { return (int)(sizeof(kSteps) / sizeof(kSteps[0])); }
const TutorialStep& Tutorial::step_at(int i) { return kSteps[std::min(std::max(i, 0), step_count() - 1)]; }
void Tutorial::next() { if (!active()) return; ++step; if (step >= step_count()) step = -1; }
void Tutorial::prev() {
    if (!active()) return;
    int t = std::max(step - 1, 0);
    if (kSteps[t].wait_computer_open && t > 0) --t;
    step = t;
}
void Tutorial::on_computer_state(bool open) { if (active() && kSteps[step].wait_computer_open && open) next(); }
bool Tutorial::waiting_for_computer(bool open) const { return active() && kSteps[step].wait_computer_open && !open; }

// ------------------------------------------------------------------ hotkeys
UiAct route_key(UiKey k, const UiFlags& f) {
    if (!f.in_game) return k == UiKey::Escape && f.pause_open ? UiAct::ClosePause : UiAct::None;
    if (k == UiKey::Escape) {
        if (f.pause_open) return UiAct::ClosePause;
        if (f.computer_open) {
            if (f.route_active && f.radar_tab) return f.route_placing_hold ? UiAct::CancelRouteHold : UiAct::CloseRouteBuilder;
            return UiAct::CloseComputer;
        }
        return UiAct::TogglePause;
    }
    if (f.text_focused || f.pause_open) return UiAct::None;
    switch (k) {
        case UiKey::Tab: return f.computer_open ? UiAct::CloseComputer : UiAct::ToggleComputer;
        case UiKey::Num1: return UiAct::HudAction1;
        case UiKey::Num2: return UiAct::HudAction2;
        case UiKey::Num3: return UiAct::HudAction3;
        case UiKey::Num4: return UiAct::HudAction4;
        case UiKey::Backspace: return (f.computer_open && f.radar_tab && f.route_active) ? UiAct::RouteUndo : UiAct::None;
        case UiKey::Comma: return UiAct::SelectPrev;
        case UiKey::Period: return UiAct::SelectNext;
        default: return UiAct::None;
    }
}

} // namespace dfl_ui
