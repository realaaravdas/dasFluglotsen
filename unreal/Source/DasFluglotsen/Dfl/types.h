// Static game data types shared by the whole plain-C++ core. Mirrors src/data/ of the Rust game.
// Frame: metres, x = east, z = SOUTH, y = up. Headings: compass degrees, 0 = N (-z), 90 = E (+x).
#pragma once
#include <cstdint>
#include <string>
#include <vector>

namespace dfl {

struct Vec2 { float x = 0, z = 0; };
struct Vec3 { float x = 0, y = 0, z = 0; };
struct Rgb { float r = 1, g = 1, b = 1; };

enum class RegionTag { US, UK, Sweden, Switzerland, Germany, India, ChinaHK, Global };
enum class TaxiNodeKind { Gate, RemoteStand, DeIcePad, Taxi, HoldShort, RunwayEnd };
enum class TerminalStyle { Concourse, Crescent, TentPeaks, SaarinenSwoop, ThemeBuilding, TwaWing, DragonCurve, Lotus, TempelhofArc, Pier };

struct AircraftTypeDef {
    std::string id;      // "A320", "B737", ... (the Rust enum name)
    std::string label;   // "A320", "B738", "B77W" ...
    std::string model;   // glb name in assets/models
    bool heavy = false, super_heavy = false;
    float approach_speed_kts = 0, wingspan_m = 0, length_m = 0;
};

struct AirlineDef {
    std::string icao, name, callsign;
    Rgb primary, secondary, tail;
    bool is_cargo = false;
    std::vector<std::string> fleet;    // AircraftTypeDef::id
    std::vector<RegionTag> regions;
};

struct RunwayDef {
    std::string name, designator_a, designator_b;
    float heading_deg = 0;             // heading when going toward designator_a
    Vec2 center; float length_m = 0, width_m = 0;
    bool has_ils = false; std::string simultaneous_pair;   // empty = none
    float steep_approach_deg = 3; bool curved_approach = false;
    std::string node_a, node_b;
};
struct TaxiNodeDef { std::string id; Vec2 pos; TaxiNodeKind kind = TaxiNodeKind::Taxi; float heading_deg = 0; bool is_cargo = false; };
struct TaxiEdgeDef { std::string from, to, taxiway; };
struct TerminalDef { std::string name; Vec2 center; Vec3 size; float yaw_deg = 0; TerminalStyle style = TerminalStyle::Concourse; Rgb color; };
struct TowerDef { std::string id, name; Vec3 pos; float cab_height_m = 0, cab_radius_m = 0; bool is_primary = false; };
struct LandmarkDef { std::string kind; Vec2 center; Vec3 size; float yaw_deg = 0; };

struct AirportDef {
    std::string icao, iata, name, city, country;
    RegionTag region = RegionTag::US;
    int difficulty = 1, unlock_cost = 0;
    float latitude_deg = 0; int elevation_ft = 0;
    std::string description, famous_for, special_feature;
    bool has_real_geo = false;
    std::vector<RunwayDef> runways; std::vector<TaxiNodeDef> taxi_nodes; std::vector<TaxiEdgeDef> taxi_edges;
    std::vector<TerminalDef> terminals; std::vector<TowerDef> towers; std::vector<LandmarkDef> landmarks;
    bool has_shuttle() const { return towers.size() > 1; }
};
struct AirportSummary { std::string icao, iata, name, city, country; RegionTag region = RegionTag::US; int difficulty = 1, unlock_cost = 0, runways = 0, towers = 0; bool has_real_geo = false; };

/** Loads the JSON exported by unreal/Tools/export_data into plain structs. */
struct Database {
    std::vector<AircraftTypeDef> aircraft_types;
    std::vector<AirlineDef> airlines;
    std::vector<AirportSummary> airport_index;

    /** data_dir = unreal/Content/Data. Returns false and fills `error` on failure. */
    bool load_tables(const std::string& data_dir, std::string* error = nullptr);
    static bool load_airport(const std::string& data_dir, const std::string& icao, AirportDef& out, std::string* error = nullptr);

    const AircraftTypeDef* find_type(const std::string& id) const;
    const AirlineDef* find_airline(const std::string& icao) const;
    std::vector<const AirlineDef*> airlines_for_region(RegionTag r) const;
};

RegionTag region_from_string(const std::string& s);
TaxiNodeKind node_kind_from_string(const std::string& s);
TerminalStyle terminal_style_from_string(const std::string& s);

} // namespace dfl
