#include "Dfl/types.h"
#include "Dfl/json.h"
#include <fstream>
#include <sstream>

namespace dfl {

RegionTag region_from_string(const std::string& s) {
    static const char* names[] = {"US", "UK", "Sweden", "Switzerland", "Germany", "India", "ChinaHK", "Global"};
    for (int i = 0; i < 8; ++i) { if (s == names[i]) return static_cast<RegionTag>(i); }
    return RegionTag::Global;
}
TaxiNodeKind node_kind_from_string(const std::string& s) {
    static const char* names[] = {"Gate", "RemoteStand", "DeIcePad", "Taxi", "HoldShort", "RunwayEnd"};
    for (int i = 0; i < 6; ++i) { if (s == names[i]) return static_cast<TaxiNodeKind>(i); }
    return TaxiNodeKind::Taxi;
}
TerminalStyle terminal_style_from_string(const std::string& s) {
    static const char* names[] = {"Concourse", "Crescent", "TentPeaks", "SaarinenSwoop", "ThemeBuilding", "TwaWing", "DragonCurve", "Lotus", "TempelhofArc", "Pier"};
    for (int i = 0; i < 10; ++i) { if (s == names[i]) return static_cast<TerminalStyle>(i); }
    return TerminalStyle::Concourse;
}

namespace {
bool read_file(const std::string& path, std::string& out, std::string* err) {
    std::ifstream f(path, std::ios::binary);
    if (!f) { if (err) *err = "cannot open " + path; return false; }
    std::stringstream ss; ss << f.rdbuf(); out = ss.str(); return true;
}
bool read_json(const std::string& path, Json& j, std::string* err) {
    std::string text; if (!read_file(path, text, err)) return false;
    if (!JsonParser::parse(text, j)) { if (err) *err = "invalid JSON in " + path; return false; }
    return true;
}
Vec2 v2(const Json& j, const char* k) { const auto& a = j.arr(k); Vec2 v; if (a.size() >= 2) { v.x = (float)a[0].n; v.z = (float)a[1].n; } return v; }
Vec3 v3(const Json& j, const char* k) { const auto& a = j.arr(k); Vec3 v; if (a.size() >= 3) { v.x = (float)a[0].n; v.y = (float)a[1].n; v.z = (float)a[2].n; } return v; }
Rgb rgb(const Json& j, const char* k) { const auto& a = j.arr(k); Rgb c; if (a.size() >= 3) { c.r = (float)a[0].n; c.g = (float)a[1].n; c.b = (float)a[2].n; } return c; }
} // namespace

bool Database::load_tables(const std::string& dir, std::string* err) {
    Json j;
    if (!read_json(dir + "/aircraft_types.json", j, err)) return false;
    aircraft_types.clear();
    for (const Json& t : j.arr("aircraft_types")) {
        AircraftTypeDef d; d.id = t.str("id"); d.label = t.str("label"); d.model = t.str("model");
        d.heavy = t.boolean("heavy"); d.super_heavy = t.boolean("super"); d.approach_speed_kts = (float)t.num("approach_speed_kts");
        d.wingspan_m = (float)t.num("wingspan_m"); d.length_m = (float)t.num("length_m"); aircraft_types.push_back(d);
    }
    Json a;
    if (!read_json(dir + "/airlines.json", a, err)) return false;
    airlines.clear();
    for (const Json& t : a.arr("airlines")) {
        AirlineDef d; d.icao = t.str("icao"); d.name = t.str("name"); d.callsign = t.str("callsign");
        d.primary = rgb(t, "primary_rgb"); d.secondary = rgb(t, "secondary_rgb"); d.tail = rgb(t, "tail_rgb"); d.is_cargo = t.boolean("is_cargo");
        for (const Json& f : t.arr("fleet")) d.fleet.push_back(f.s);
        for (const Json& r : t.arr("regions")) d.regions.push_back(region_from_string(r.s));
        airlines.push_back(d);
    }
    Json x;
    if (!read_json(dir + "/airports_index.json", x, err)) return false;
    airport_index.clear();
    for (const Json& t : x.arr("airports")) {
        AirportSummary s; s.icao = t.str("icao"); s.iata = t.str("iata"); s.name = t.str("name"); s.city = t.str("city"); s.country = t.str("country");
        s.region = region_from_string(t.str("region")); s.difficulty = (int)t.num("difficulty"); s.unlock_cost = (int)t.num("unlock_cost");
        s.runways = (int)t.num("runways"); s.towers = (int)t.num("towers"); s.has_real_geo = t.boolean("has_real_geo"); airport_index.push_back(s);
    }
    return true;
}

bool Database::load_airport(const std::string& dir, const std::string& icao, AirportDef& o, std::string* err) {
    Json j; if (!read_json(dir + "/Airports/" + icao + ".json", j, err)) return false;
    o = AirportDef();
    o.icao = j.str("icao"); o.iata = j.str("iata"); o.name = j.str("name"); o.city = j.str("city"); o.country = j.str("country");
    o.region = region_from_string(j.str("region")); o.difficulty = (int)j.num("difficulty"); o.unlock_cost = (int)j.num("unlock_cost");
    o.latitude_deg = (float)j.num("latitude_deg"); o.elevation_ft = (int)j.num("elevation_ft");
    o.description = j.str("description"); o.famous_for = j.str("famous_for"); o.special_feature = j.str("special_feature"); o.has_real_geo = j.boolean("has_real_geo");
    for (const Json& r : j.arr("runways")) {
        RunwayDef d; d.name = r.str("name"); d.designator_a = r.str("designator_a"); d.designator_b = r.str("designator_b");
        d.heading_deg = (float)r.num("heading_deg"); d.center = v2(r, "center"); d.length_m = (float)r.num("length_m"); d.width_m = (float)r.num("width_m");
        d.has_ils = r.boolean("has_ils"); d.simultaneous_pair = r.str("simultaneous_pair"); d.steep_approach_deg = (float)r.num("steep_approach_deg", 3);
        d.curved_approach = r.boolean("curved_approach"); d.node_a = r.str("node_a"); d.node_b = r.str("node_b"); o.runways.push_back(d);
    }
    for (const Json& n : j.arr("taxi_nodes")) {
        TaxiNodeDef d; d.id = n.str("id"); d.pos = v2(n, "pos"); d.kind = node_kind_from_string(n.str("kind")); d.heading_deg = (float)n.num("heading_deg"); d.is_cargo = n.boolean("is_cargo"); o.taxi_nodes.push_back(d);
    }
    for (const Json& e : j.arr("taxi_edges")) { TaxiEdgeDef d; d.from = e.str("from"); d.to = e.str("to"); d.taxiway = e.str("taxiway"); o.taxi_edges.push_back(d); }
    for (const Json& t : j.arr("terminals")) {
        TerminalDef d; d.name = t.str("name"); d.center = v2(t, "center"); d.size = v3(t, "size"); d.yaw_deg = (float)t.num("yaw_deg"); d.style = terminal_style_from_string(t.str("style")); d.color = rgb(t, "color"); o.terminals.push_back(d);
    }
    for (const Json& t : j.arr("towers")) {
        TowerDef d; d.id = t.str("id"); d.name = t.str("name"); d.pos = v3(t, "pos"); d.cab_height_m = (float)t.num("cab_height_m"); d.cab_radius_m = (float)t.num("cab_radius_m"); d.is_primary = t.boolean("is_primary"); o.towers.push_back(d);
    }
    for (const Json& l : j.arr("landmarks")) { LandmarkDef d; d.kind = l.str("kind"); d.center = v2(l, "center"); d.size = v3(l, "size"); d.yaw_deg = (float)l.num("yaw_deg"); o.landmarks.push_back(d); }
    return true;
}

const AircraftTypeDef* Database::find_type(const std::string& id) const { for (const auto& t : aircraft_types) if (t.id == id) return &t; return nullptr; }
const AirlineDef* Database::find_airline(const std::string& icao) const { for (const auto& a : airlines) if (a.icao == icao) return &a; return nullptr; }
std::vector<const AirlineDef*> Database::airlines_for_region(RegionTag r) const {
    std::vector<const AirlineDef*> out;
    for (const auto& a : airlines) { bool m = false; for (RegionTag t : a.regions) if (t == r || t == RegionTag::Global) m = true; if (m) out.push_back(&a); }
    if (out.empty()) for (const auto& a : airlines) out.push_back(&a);
    return out;
}

} // namespace dfl
