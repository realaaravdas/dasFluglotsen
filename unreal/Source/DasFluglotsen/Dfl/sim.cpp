// dfl::Simulation: public API, clock/weather/ATIS, spawning, tick order. Port of the non-aircraft parts of src/sim/mod.rs.
#include "Dfl/sim_impl.h"
#include <cmath>
#include <cstdio>

namespace dfl {

float Difficulty::traffic() const { return 0.35f + 1.35f * level; }

// ---------------------------------------------------------------------------------------------------------------------
//  Impl helpers
// ---------------------------------------------------------------------------------------------------------------------
void Simulation::Impl::runway_endpoints(const RunwayDef& rw, Vec2& a, Vec2& b) const {
    float rad = deg2rad(rw.heading_deg);
    float dx = std::sin(rad), dz = -std::cos(rad), half = rw.length_m * 0.5f;
    a.x = rw.center.x - dx * half; a.z = rw.center.z - dz * half;
    b.x = rw.center.x + dx * half; b.z = rw.center.z + dz * half;
}

void Simulation::Impl::log_event(LogKind kind, const std::string& cs, const std::string& text) {
    unsigned h = (unsigned)hours % 24u;
    unsigned m = (unsigned)((hours - std::floor(hours)) * 60.0f);
    unsigned sec = ((unsigned)(hours * 3600.0f)) % 60u;
    char clk[24]; std::snprintf(clk, sizeof clk, "%02u:%02u:%02uZ", h, m, sec);
    LogEntry e; e.clock = clk; e.kind = kind; e.callsign = cs; e.text = text;
    log.push_back(std::move(e));
    if (log.size() > 600) log.erase(log.begin(), log.begin() + 100);
}

void Simulation::Impl::say(RadioEvent::From from, const std::string& cs, const std::string& text, bool urgent) {
    RadioEvent e; e.from = from; e.callsign = cs; e.text = text; e.urgent = urgent;
    radio.push_back(std::move(e));
    if (radio.size() > 256) radio.erase(radio.begin(), radio.begin() + 64);
}
void Simulation::Impl::exchange(const std::string& cs, const phr::Exchange& ex) {
    say(RadioEvent::From::Tower, cs, ex.tower); say(RadioEvent::From::Aircraft, cs, ex.readback);
}
void Simulation::Impl::notice(NoticeCategory c, const std::string& speaker, const std::string& badge, const std::string& text, float dur) {
    Notice n; n.category = c; n.speaker = speaker; n.badge = badge; n.text = text; n.duration_s = dur;
    notices.push_back(std::move(n));
    if (notices.size() > 128) notices.erase(notices.begin(), notices.begin() + 32);
}
void Simulation::Impl::advance_atis() {
    int next = ((int)(atis - 'A') + 1) % 26; if (next < 0) next += 26;
    atis = (char)('A' + next);
    altimeter = altimeter_for_weather(weather);
}
void Simulation::Impl::record_movement(bool is_landing, const std::string& cs) {
    stats.movements += 1;
    if (is_landing) totals.landings += 1; else totals.takeoffs += 1;
    profile.xp += 120.0f; profile.budget += 220.0f;
    profile.reputation = std::min(profile.reputation + 0.8f, 100.0f);
    MovementEvent m; m.is_landing = is_landing; m.callsign = cs;
    movements.push_back(std::move(m));
    if (movements.size() > 256) movements.erase(movements.begin(), movements.begin() + 64);
}

// ---------------------------------------------------------------------------------------------------------------------
//  Lifecycle
// ---------------------------------------------------------------------------------------------------------------------
void Simulation::Impl::rebuild_for_airport() {
    net.build(ap);
    aircraft.clear(); has_disaster = false;
    airline_pool.clear();
    if (db) airline_pool = db->airlines_for_region(ap.region);
    ground.init_for_airport(ap, rng);
    env.init_for_airport(ap);
    populate_initial();
    spawn_timer = 6.0f;
}

void Simulation::Impl::tick_clock_and_weather(float dt) {
    if (mode == SimMode::Landing) return;
    float hours_per_sec = (1.0f / 45.0f) * time_scale;
    ShiftPeriod prev_shift = shift;
    hours += hours_per_sec * dt;
    if (hours >= 24.0f) { hours -= 24.0f; day_count += 1; }
    shift = shift_from_hour(hours);
    if (shift != prev_shift) {
        advance_atis();
        char b[200]; std::snprintf(b, sizeof b, "%s Shift underway \xE2\x80\x94 Information %c current, altimeter %.2f\" Hg.", shift_name(shift), atis, altimeter);
        notice(NoticeCategory::System, "Shift Handoff", "ROSTER", b, 6.0f);
    }
    float drain_mult = 1.0f / (1.0f + (float)up.espresso_bar * 0.4f);
    alertness = std::max(alertness - 0.18f * drain_mult * dt, 15.0f);

    if (mode == SimMode::Freeform) {
        weather_cycle -= dt;
        if (weather_cycle <= 0.0f) {
            weather_cycle = rng.range(90.0f, 150.0f);
            static const WeatherType opts[6] = {WeatherType::Clear, WeatherType::Cloudy, WeatherType::Rain, WeatherType::Fog, WeatherType::Snow, WeatherType::Thunderstorm};
            WeatherType next_w = opts[rng.index(6)];
            weather = next_w; wind_kts = wind_speed_for_weather(next_w);
            advance_atis();
            char b[240]; std::snprintf(b, sizeof b, "Information %c \xE2\x80\x94 Weather %s, wind %03d@%dkt, altimeter %.2f\" Hg.", atis, weather_name(next_w), (int)wind_dir, (int)wind_kts, altimeter);
            notice(NoticeCategory::Environment, "ATIS Update", ap.icao, b, 5.5f);
        }
    }
}

void Simulation::Impl::spawn_tick() {
    if (!spawn_enabled) return;
    float traffic = diff.traffic();
    int max_ac = mode == SimMode::Landing ? 5 : std::min(std::max((int)std::round(7.0f * traffic), 3), 13);
    if (!(spawn_timer <= 0.0f && (int)aircraft.size() < max_ac)) return;
    if (ap.runways.empty() || net.gates.empty() || airline_pool.empty()) { spawn_timer = 10.0f; return; }
    spawn_timer = rng.range(10.0f, 18.0f) / (mode == SimMode::Landing ? 1.0f : traffic);
    std::vector<std::string> used; used.reserve(aircraft.size());
    for (const auto& a : aircraft) used.push_back(a.assigned_gate_id);
    std::vector<std::string> gates = usable_gates(used);
    if (gates.empty()) return;
    std::string gid = gates[rng.index(gates.size())];
    int rw = rng.range_int(0, (int)ap.runways.size());
    bool inbound = rng.chance(0.55f);
    Aircraft ac = spawn_aircraft(next_ac_id, inbound, rw, gid);
    if (weather == WeatherType::Snow && !inbound) ac.needs_deice = true;
    next_ac_id += 1;
    if (mode != SimMode::Landing) {
        const std::string rw_name = ap.runways[(size_t)ac.assigned_runway].designator_a;
        if (inbound) say(RadioEvent::From::Aircraft, ac.radio_callsign, phr::inbound_checkin(ac.radio_callsign, rw_name, wx(), ac.squawk));
        else say(RadioEvent::From::Aircraft, ac.radio_callsign, phr::ramp_ready(ac.radio_callsign, TaxiNet::gate_name(gid), atis, ac.needs_deice));
    }
    aircraft.push_back(std::move(ac));
}

void Simulation::Impl::tick(float raw_dt) {
    if (!loaded) return;
    float dt = std::min(std::max(raw_dt, 0.0f), 0.1f);
    if (alarm_flash > 0.0f) alarm_flash = std::max(alarm_flash - dt, 0.0f);
    hit_cd = std::max(hit_cd - dt, 0.0f); rep_cd = std::max(rep_cd - dt, 0.0f);

    tick_clock_and_weather(dt);
    visibility = visibility_for_weather(weather);
    bool outage = has_disaster && disaster.kind == DisasterKind::TowerPowerOutage;
    env.update(hours, ap.latitude_deg, weather, outage, dt);

    tick_disasters(dt);
    spawn_timer -= dt;
    spawn_tick();
    step_aircraft(dt);

    float deice_mult = 1.0f + (float)up.express_deice * 0.35f;
    float crew_mult = 1.0f + (float)up.extra_ground_crew * 0.3f;
    bool emg = has_disaster || alarm_flash > 0.0f;
    ground.tick(ap, net, db, aircraft, emg, deice_mult, crew_mult, dt, rng);
    if (ground.bags_rescued_delta > 0) { totals.bags_rescued += (int)ground.bags_rescued_delta; ground.bags_rescued_delta = 0; }
}

// ---------------------------------------------------------------------------------------------------------------------
//  Public API
// ---------------------------------------------------------------------------------------------------------------------
Simulation::Simulation(const Database* db, uint32_t seed) : impl_(new Impl(db, seed)) {}
Simulation::~Simulation() { delete impl_; }

void Simulation::load_airport(const AirportDef& airport) { impl_->ap = airport; impl_->loaded = true; impl_->rebuild_for_airport(); }
void Simulation::set_difficulty(float level) { impl_->diff.level = std::min(std::max(level, 0.0f), 1.0f); }
void Simulation::set_clock_hours(float hours) {
    float h = std::fmod(hours, 24.0f); if (h < 0.0f) h += 24.0f;
    impl_->hours = h; impl_->shift = shift_from_hour(h);
    impl_->env.update(h, impl_->ap.latitude_deg, impl_->weather, impl_->has_disaster && impl_->disaster.kind == DisasterKind::TowerPowerOutage, 0.0f);
}
void Simulation::set_weather(WeatherType w) { impl_->weather = w; impl_->visibility = visibility_for_weather(w); }
void Simulation::tick(float dt_seconds) { impl_->tick(dt_seconds); }

const AirportDef& Simulation::airport() const { return impl_->ap; }
const std::vector<Aircraft>& Simulation::aircraft() const { return impl_->aircraft; }
const Aircraft* Simulation::find(uint32_t id) const { for (const auto& a : impl_->aircraft) if (a.id == id) return &a; return nullptr; }
CommandResult Simulation::issue(const Command& cmd) { return impl_->issue(cmd); }

const std::vector<LogEntry>& Simulation::log() const { return impl_->log; }
std::vector<RadioEvent> Simulation::drain_radio() { std::vector<RadioEvent> o; o.swap(impl_->radio); return o; }
const Profile& Simulation::profile() const { return impl_->profile; }
const ShiftStats& Simulation::stats() const { return impl_->stats; }
float Simulation::clock_hours() const { return impl_->hours; }
WeatherType Simulation::weather() const { return impl_->weather; }
int Simulation::atis_letter_index() const { return impl_->atis - 'A'; }
float Simulation::altimeter_inhg() const { return impl_->altimeter; }
float Simulation::wind_dir_deg() const { return impl_->wind_dir; }
float Simulation::wind_speed_kts() const { return impl_->wind_kts; }

std::vector<std::string> Simulation::neighbors(const std::string& id) const { return impl_->net.neighbor_ids(id); }
bool Simulation::node_pos(const std::string& id, Vec2& out) const { int i = impl_->net.find(id); if (i < 0) return false; out = impl_->net.node(i).pos; return true; }
std::string Simulation::nearest_node(Vec2 p) const { return impl_->net.nearest(p, false); }
std::string Simulation::edge_label(const std::string& a, const std::string& b) const { std::string l; return impl_->net.label(a, b, l) ? l : std::string(); }
std::string Simulation::validate_route(const std::vector<std::string>& nodes) const { return impl_->net.validate_route(nodes); }

void Simulation::set_mode(SimMode m) { impl_->mode = m; }
SimMode Simulation::mode() const { return impl_->mode; }
void Simulation::set_time_scale(float s) { impl_->time_scale = s; }
void Simulation::set_wind(float dir, float kts) { impl_->wind_dir = dir; impl_->wind_kts = kts; }
void Simulation::set_upgrades(const UpgradeLevels& u) { impl_->up = u; }
void Simulation::set_profile(const Profile& p) { impl_->profile = p; }
void Simulation::reset_stats() { impl_->stats = ShiftStats(); impl_->log.clear(); }
const Difficulty& Simulation::difficulty() const { return impl_->diff; }

Vec3 Simulation::sun_direction() const { return impl_->env.sun_dir; }
Vec3 Simulation::sun_color() const { return impl_->env.sun_color; }
Vec3 Simulation::ambient_color() const { return impl_->env.ambient_color; }
float Simulation::night_factor() const { return impl_->env.night_factor; }
float Simulation::aurora_strength() const { return impl_->env.aurora_strength; }
float Simulation::visibility_m() const { return impl_->visibility; }
ShiftPeriod Simulation::shift_period() const { return impl_->shift; }
int Simulation::day_count() const { return impl_->day_count; }
float Simulation::alertness() const { return impl_->alertness; }
char Simulation::atis_letter() const { return impl_->atis; }
const std::vector<AmbientTraffic>& Simulation::ambient_traffic() const { return impl_->env.ambient_entities; }

const ActiveDisaster* Simulation::active_disaster() const { return impl_->has_disaster ? &impl_->disaster : nullptr; }
bool Simulation::power_outage() const { return impl_->has_disaster && impl_->disaster.kind == DisasterKind::TowerPowerOutage; }
float Simulation::alarm_flash_s() const { return impl_->alarm_flash; }
const Totals& Simulation::totals() const { return impl_->totals; }

const std::vector<GroundVehicle>& Simulation::ground_vehicles() const { return impl_->ground.vehicles; }
const std::vector<Jetbridge>& Simulation::jetbridges() const { return impl_->ground.jetbridges; }
const std::vector<GroundPerson>& Simulation::ground_people() const { return impl_->ground.people; }

void Simulation::set_drone(bool active, Vec3 pos) { impl_->drone_active = active; impl_->drone_pos = pos; }
void Simulation::set_hazards(const std::vector<Hazard>& h) { impl_->hazards = h; }
std::vector<HazardHit> Simulation::drain_hazard_hits() { std::vector<HazardHit> o; o.swap(impl_->hazard_hits); return o; }
std::vector<MovementEvent> Simulation::drain_movements() { std::vector<MovementEvent> o; o.swap(impl_->movements); return o; }
std::vector<Notice> Simulation::drain_notices() { std::vector<Notice> o; o.swap(impl_->notices); return o; }
const TaxiNet& Simulation::taxinet() const { return impl_->net; }

int Simulation::max_aircraft() const {
    if (impl_->mode == SimMode::Landing) return 5;
    return std::min(std::max((int)std::round(7.0f * impl_->diff.traffic()), 3), 13);
}
void Simulation::set_spawn_enabled(bool on) { impl_->spawn_enabled = on; }
void Simulation::set_random_disasters(bool on) { impl_->random_disasters = on; }
void Simulation::clear_traffic() { impl_->aircraft.clear(); }
Aircraft* Simulation::find_mutable(uint32_t id) { return impl_->find_ac(id); }
uint32_t Simulation::spawn_now(bool inbound, int runway_idx, const std::string& gate_id) {
    Impl& s = *impl_;
    if (!s.loaded || s.ap.runways.empty() || s.net.gates.empty() || s.airline_pool.empty()) return 0;
    std::string gid = gate_id;
    if (gid.empty()) {
        std::vector<std::string> used; for (const auto& a : s.aircraft) used.push_back(a.assigned_gate_id);
        std::vector<std::string> g = s.usable_gates(used);
        gid = g[s.rng.index(g.size())];
    }
    Aircraft ac = s.spawn_aircraft(s.next_ac_id, inbound, runway_idx, gid);
    uint32_t id = ac.id; s.next_ac_id += 1; s.aircraft.push_back(std::move(ac));
    return id;
}

} // namespace dfl
