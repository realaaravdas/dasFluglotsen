//! Exports the Rust game's static data to JSON for the Unreal Engine project.
//!
//! The data modules are compiled straight from `../../../src/data`, so the JSON always matches
//! what the Rust game actually uses (including the runtime stand clean-up done by `find_airport`).
//!
//! Usage:  cargo run --release -- <output_dir>
//!   (default output_dir: ../../Content/Data)

#[path = "../../../../src/data/mod.rs"]
#[allow(dead_code)]
mod data;

use data::airlines::{AircraftType, AIRLINES};
use data::airports::{all_airports, find_airport};
use serde_json::{json, Value};
use std::{fs, path::PathBuf};

fn dbg<T: std::fmt::Debug>(v: T) -> String {
    format!("{:?}", v)
}

fn main() {
    let out: PathBuf = std::env::args().nth(1).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("../../Content/Data"));
    let ap_dir = out.join("Airports");
    fs::create_dir_all(&ap_dir).expect("create output dir");

    // ---- aircraft types ----
    let all_types = [
        AircraftType::A320, AircraftType::B737, AircraftType::B777, AircraftType::B787, AircraftType::A350,
        AircraftType::A380, AircraftType::B747F, AircraftType::MD11F, AircraftType::E190, AircraftType::C172,
    ];
    let types: Vec<Value> = all_types
        .iter()
        .map(|t| {
            json!({
                "id": dbg(t), "label": t.label(), "model": t.model_name(),
                "heavy": t.is_heavy(), "super": t.is_super(),
                "approach_speed_kts": t.approach_speed_kts(),
                "wingspan_m": t.wingspan_m(), "length_m": t.length_m(),
            })
        })
        .collect();
    write(&out.join("aircraft_types.json"), &json!({ "aircraft_types": types }));

    // ---- airlines ----
    let airlines: Vec<Value> = AIRLINES
        .iter()
        .map(|a| {
            json!({
                "icao": a.icao, "name": a.name, "callsign": a.callsign,
                "primary_rgb": a.primary_rgb, "secondary_rgb": a.secondary_rgb, "tail_rgb": a.tail_rgb,
                "is_cargo": a.is_cargo,
                "fleet": a.fleet.iter().map(dbg).collect::<Vec<_>>(),
                "regions": a.regions.iter().map(dbg).collect::<Vec<_>>(),
            })
        })
        .collect();
    write(&out.join("airlines.json"), &json!({ "airlines": airlines }));

    // ---- airports ----
    let mut index: Vec<Value> = Vec::new();
    for base in all_airports() {
        let a = find_airport(base.icao).unwrap_or(base);
        let v = json!({
            "icao": a.icao, "iata": a.iata, "name": a.name, "city": a.city, "country": a.country,
            "region": dbg(a.region), "difficulty": a.difficulty, "unlock_cost": a.unlock_cost,
            "latitude_deg": a.latitude_deg, "elevation_ft": a.elevation_ft,
            "description": a.description, "famous_for": a.famous_for,
            "special_feature": dbg(a.special_feature),
            "has_real_geo": data::real::has_geo(a.icao),
            // Coordinates: [x_east_m, z_south_m] in the Rust game's world frame (Y up, metres).
            "runways": a.runways.iter().map(|r| json!({
                "name": r.name, "designator_a": r.designator_a, "designator_b": r.designator_b,
                "heading_deg": r.heading_deg, "center": r.center, "length_m": r.length_m, "width_m": r.width_m,
                "has_ils": r.has_ils, "simultaneous_pair": r.simultaneous_pair,
                "steep_approach_deg": r.steep_approach_deg, "curved_approach": r.curved_approach,
                "node_a": r.node_a, "node_b": r.node_b,
            })).collect::<Vec<_>>(),
            "taxi_nodes": a.taxi_nodes.iter().map(|n| json!({
                "id": n.id, "pos": n.pos, "kind": dbg(n.kind), "heading_deg": n.heading_deg, "is_cargo": n.is_cargo,
            })).collect::<Vec<_>>(),
            "taxi_edges": a.taxi_edges.iter().map(|e| json!({
                "from": e.from, "to": e.to, "taxiway": e.taxiway,
            })).collect::<Vec<_>>(),
            "terminals": a.terminals.iter().map(|t| json!({
                "name": t.name, "center": t.center, "size": t.size, "yaw_deg": t.yaw_deg,
                "style": dbg(t.style), "color": t.color,
            })).collect::<Vec<_>>(),
            "towers": a.towers.iter().map(|t| json!({
                "id": t.id, "name": t.name, "pos": t.pos, "cab_height_m": t.cab_height_m,
                "cab_radius_m": t.cab_radius_m, "is_primary": t.is_primary,
            })).collect::<Vec<_>>(),
            "landmarks": a.landmarks.iter().map(|l| json!({
                "kind": dbg(l.kind), "center": l.center, "size": l.size, "yaw_deg": l.yaw_deg,
            })).collect::<Vec<_>>(),
        });
        write(&ap_dir.join(format!("{}.json", a.icao)), &v);
        index.push(json!({
            "icao": a.icao, "iata": a.iata, "name": a.name, "city": a.city, "country": a.country,
            "region": dbg(a.region), "difficulty": a.difficulty, "unlock_cost": a.unlock_cost,
            "runways": a.runways.len(), "towers": a.towers.len(), "has_real_geo": data::real::has_geo(a.icao),
        }));
    }
    write(&out.join("airports_index.json"), &json!({ "airports": index }));
    println!("Exported {} airports, {} airlines, {} aircraft types -> {}", index.len(), airlines.len(), types.len(), out.display());
}

fn write(path: &PathBuf, v: &Value) {
    fs::write(path, serde_json::to_string_pretty(v).unwrap()).unwrap_or_else(|e| panic!("write {}: {}", path.display(), e));
}
