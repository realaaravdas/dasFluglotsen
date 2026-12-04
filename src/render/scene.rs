use crate::data::airports::{AirportDef, LandmarkKind, TerminalStyle};
use crate::render::mesh::{inst, inst_tex, make_transform, InstanceRaw, MeshKind, MESH_COUNT};
use crate::sim::aircraft::{Aircraft, EmergencyKind};
use crate::sim::environment::AmbientKind;
use crate::sim::ground::{GroundVehicleKind, PersonRole};
use crate::sim::tower::LightGunColor;
use crate::sim::Simulation;
use crate::state::story::WeatherType;
use glam::Vec3;

// Texture array layers (match src/render/textures.rs)
const TEX_ASPHALT: u32 = 0;
const TEX_TERRAIN: u32 = 1;
const TEX_CONCRETE: u32 = 2;
const TEX_WINDOWS: u32 = 3;
const TEX_WOOD: u32 = 4;
const TEX_FUSELAGE: u32 = 5;
const TEX_WATER: u32 = 6;
const TEX_ENAMEL: u32 = 7;
const TEX_ATC_SCREEN: u32 = 8;
const TEX_HOUSE_ROOF: u32 = 9;

pub struct SceneBatches {
    pub opaque: [Vec<InstanceRaw>; MESH_COUNT],
    pub transparent: [Vec<InstanceRaw>; MESH_COUNT],
}

impl SceneBatches {
    pub fn new() -> Self {
        Self {
            opaque: Default::default(),
            transparent: Default::default(),
        }
    }

    pub fn clear(&mut self) {
        for v in &mut self.opaque {
            v.clear();
        }
        for v in &mut self.transparent {
            v.clear();
        }
    }

    #[inline]
    fn push(&mut self, kind: MeshKind, item: InstanceRaw, trans: bool) {
        let idx = kind as usize;
        if trans {
            self.transparent[idx].push(item);
        } else {
            self.opaque[idx].push(item);
        }
    }
}

pub fn build_scene(sim: &Simulation, batches: &mut SceneBatches, time_s: f32) {
    batches.clear();
    let ap = sim.current_airport();
    let night = sim.env.night_factor;
    let snow = sim.state.weather == WeatherType::Snow;

    // 1. Natural Terrain Basin + 360-degree Sculpted Horizon Mountain/Hill Ring
    let ground_rgb = if snow {
        [0.84, 0.88, 0.92]
    } else if ap.icao == "KLAS" {
        [0.58, 0.48, 0.36]
    } else {
        [0.24, 0.34, 0.21]
    };
    batches.push(
        MeshKind::Box,
        inst_tex(
            make_transform(Vec3::new(0.0, -0.6, 0.0), 0.0, 0.0, 0.0, Vec3::new(14000.0, 1.0, 14000.0)),
            ground_rgb,
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.94,
            0.0,
            2.0,
            false,
            TEX_TERRAIN,
            [85.0, 85.0],
            0.90,
        ),
        false,
    );

    let hill_height = match ap.icao {
        "LSGG" | "LSZH" | "VHHX" | "VHHH" | "ESUP" | "KSEA" => 310.0,
        "KSFO" | "KSAN" | "KLAX" | "KDEN" | "KLAS" | "EDDM" | "ZSPD" => 195.0,
        _ => 105.0,
    };
    let hill_tint = if snow {
        [0.84, 0.88, 0.94]
    } else if ap.icao == "KLAS" {
        [0.56, 0.44, 0.34]
    } else {
        [0.26, 0.35, 0.24]
    };
    batches.push(
        MeshKind::TerrainHills,
        inst_tex(
            make_transform(Vec3::new(0.0, -1.5, 0.0), 18.0, 0.0, 0.0, Vec3::new(6600.0, hill_height, 6600.0)),
            hill_tint,
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.94,
            0.0,
            2.0,
            false,
            TEX_TERRAIN,
            [18.0, 18.0],
            0.92,
        ),
        false,
    );

    // Apron concrete base around terminals (textured concrete slabs)
    for term in ap.terminals {
        batches.push(
            MeshKind::Box,
            inst_tex(
                make_transform(
                    Vec3::new(term.center[0], -0.06, term.center[1]),
                    term.yaw_deg,
                    0.0,
                    0.0,
                    Vec3::new(term.size[0] + 240.0, 0.12, term.size[2] + 240.0),
                ),
                [0.46, 0.47, 0.49],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.86,
                0.0,
                1.0,
                false,
                TEX_CONCRETE,
                [18.0, 18.0],
                0.85,
            ),
            false,
        );
    }

    // 2. Textured Runways, Markings, Edge Lights & Sequential Rabbit-Strobe Approach Lights
    for rw in ap.runways {
        batches.push(
            MeshKind::Box,
            inst_tex(
                make_transform(
                    Vec3::new(rw.center[0], 0.02, rw.center[1]),
                    rw.heading_deg,
                    0.0,
                    0.0,
                    Vec3::new(rw.width_m, 0.06, rw.length_m),
                ),
                [0.16, 0.17, 0.19],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.76,
                0.06,
                1.0,
                false,
                TEX_ASPHALT,
                [2.5, (rw.length_m / 90.0).max(6.0)],
                0.95,
            ),
            false,
        );

        let rad = rw.heading_deg.to_radians();
        let fx = rad.sin();
        let fz = -rad.cos();
        let rx = rad.cos();
        let rz = rad.sin();

        // White outer runway edge stripes
        for side in [-1.0f32, 1.0] {
            let ex = rw.center[0] + rx * (rw.width_m * 0.46 * side);
            let ez = rw.center[1] + rz * (rw.width_m * 0.46 * side);
            batches.push(
                MeshKind::Box,
                inst(
                    make_transform(Vec3::new(ex, 0.065, ez), rw.heading_deg, 0.0, 0.0, Vec3::new(0.9, 0.02, rw.length_m * 0.98)),
                    [0.92, 0.93, 0.94],
                    1.0,
                    [0.7, 0.7, 0.7],
                    night * 0.25,
                    0.6,
                    0.0,
                    0.0,
                    false,
                ),
                false,
            );
        }

        // Dashed Centerline & Edge Lights
        let num_dashes = (rw.length_m / 90.0) as i32;
        for i in -num_dashes / 2..=num_dashes / 2 {
            let d = i as f32 * 90.0;
            let cx = rw.center[0] + fx * d;
            let cz = rw.center[1] + fz * d;
            batches.push(
                MeshKind::Box,
                inst(
                    make_transform(Vec3::new(cx, 0.07, cz), rw.heading_deg, 0.0, 0.0, Vec3::new(1.2, 0.03, 32.0)),
                    [0.95, 0.96, 0.96],
                    1.0,
                    [0.9, 0.9, 0.85],
                    night * 0.55,
                    0.6,
                    0.0,
                    0.0,
                    false,
                ),
                false,
            );
            if night > 0.08 || sim.state.weather != WeatherType::Clear {
                for side in [-1.0f32, 1.0] {
                    let ex = cx + rx * (rw.width_m * 0.52 * side);
                    let ez = cz + rz * (rw.width_m * 0.52 * side);
                    batches.push(
                        MeshKind::Box,
                        inst(
                            make_transform(Vec3::new(ex, 0.35, ez), 0.0, 0.0, 0.0, Vec3::new(0.8, 0.6, 0.8)),
                            [1.0, 0.96, 0.80],
                            1.0,
                            [1.0, 0.92, 0.68],
                            1.6,
                            0.3,
                            0.0,
                            0.0,
                            true,
                        ),
                        false,
                    );
                }
            }
        }

        // Threshold piano keys, green threshold lights, PAPI, and animated Rabbit-Strobe approach lead-in!
        for end_sign in [-1.0f32, 1.0] {
            let td = end_sign * (rw.length_m * 0.5 - 35.0);
            for k in -4..=4 {
                if k == 0 {
                    continue;
                }
                let px = rw.center[0] + fx * td + rx * (k as f32 * 4.5);
                let pz = rw.center[1] + fz * td + rz * (k as f32 * 4.5);
                batches.push(
                    MeshKind::Box,
                    inst(
                        make_transform(Vec3::new(px, 0.08, pz), rw.heading_deg, 0.0, 0.0, Vec3::new(2.2, 0.03, 34.0)),
                        [0.95, 0.95, 0.95],
                        1.0,
                        [0.8, 0.8, 0.8],
                        night * 0.35,
                        0.6,
                        0.0,
                        0.0,
                        false,
                    ),
                    false,
                );
            }
            for p in 0..4 {
                let px = rw.center[0] + fx * (td * 0.88) + rx * (rw.width_m * 0.72 + p as f32 * 4.5);
                let pz = rw.center[1] + fz * (td * 0.88) + rz * (rw.width_m * 0.72 + p as f32 * 4.5);
                let col = if p < 2 { [1.0, 0.15, 0.1] } else { [1.0, 0.98, 0.92] };
                batches.push(
                    MeshKind::Box,
                    inst(
                        make_transform(Vec3::new(px, 0.6, pz), 0.0, 0.0, 0.0, Vec3::new(1.5, 0.9, 1.5)),
                        col,
                        1.0,
                        col,
                        1.5,
                        0.2,
                        0.0,
                        0.0,
                        true,
                    ),
                    false,
                );
            }
            // Rabbit-Strobe Approach Lead-in Sequence (at primary arrival threshold end_sign = -1)
            if end_sign < 0.0 {
                let active_rabbit = ((time_s * 11.0) as usize) % 7;
                for r_idx in 0..7 {
                    let dist_back = rw.length_m * 0.5 + 75.0 + (6 - r_idx) as f32 * 65.0;
                    let ax = rw.center[0] - fx * dist_back;
                    let az = rw.center[1] - fz * dist_back;
                    let is_flash = r_idx == active_rabbit;
                    let str_val = if is_flash { 2.6 } else { 0.4 + night * 0.5 };
                    batches.push(
                        MeshKind::Box,
                        inst(
                            make_transform(Vec3::new(ax, 1.2, az), rw.heading_deg, 0.0, 0.0, Vec3::new(5.5, 0.7, 1.2)),
                            [0.95, 0.98, 1.0],
                            1.0,
                            [0.90, 0.96, 1.0],
                            str_val,
                            0.2,
                            0.0,
                            0.0,
                            true,
                        ),
                        false,
                    );
                }
            }
        }
    }

    // 3. Textured Taxiways & Blue Edge Lights
    for edge in ap.taxi_edges {
        if edge.taxiway.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
            continue;
        }
        let Some(a) = ap.taxi_nodes.iter().find(|n| n.id == edge.from) else { continue };
        let Some(b) = ap.taxi_nodes.iter().find(|n| n.id == edge.to) else { continue };
        let dx = b.pos[0] - a.pos[0];
        let dz = b.pos[1] - a.pos[1];
        let len = (dx * dx + dz * dz).sqrt();
        if len < 2.0 {
            continue;
        }
        let mid_x = (a.pos[0] + b.pos[0]) * 0.5;
        let mid_z = (a.pos[1] + b.pos[1]) * 0.5;
        let yaw = dx.atan2(-dz).to_degrees();
        batches.push(
            MeshKind::Box,
            inst_tex(
                make_transform(Vec3::new(mid_x, -0.02, mid_z), yaw, 0.0, 0.0, Vec3::new(22.0, 0.04, len)),
                [0.24, 0.25, 0.27],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.85,
                0.0,
                1.0,
                false,
                TEX_ASPHALT,
                [1.0, (len / 40.0).max(1.0)],
                0.90,
            ),
            false,
        );
        batches.push(
            MeshKind::Box,
            inst(
                make_transform(Vec3::new(mid_x, 0.01, mid_z), yaw, 0.0, 0.0, Vec3::new(0.65, 0.03, len)),
                [0.92, 0.76, 0.14],
                1.0,
                [0.2, 0.9, 0.3],
                night * 0.3,
                0.5,
                0.0,
                0.0,
                false,
            ),
            false,
        );
        if night > 0.15 {
            batches.push(
                MeshKind::Box,
                inst(
                    make_transform(Vec3::new(mid_x + 11.5, 0.25, mid_z), 0.0, 0.0, 0.0, Vec3::new(0.6, 0.45, 0.6)),
                    [0.12, 0.45, 1.0],
                    1.0,
                    [0.12, 0.55, 1.0],
                    1.4,
                    0.2,
                    0.0,
                    0.0,
                    true,
                ),
                false,
            );
        }
    }

    // 4. Terminals & Famous Architectural Silhouettes
    for term in ap.terminals {
        push_terminal(batches, term, night);
    }

    // 5. Landmarks, Painterly Pine Forests & Active Surroundings
    push_landmarks(batches, ap, time_s, night, snow);
    push_pine_forests(batches, ap, snow);

    // 6. Ambient Surrounding Traffic (Highway cars, Harbor ships, Maglev train)
    for ent in &sim.env.ambient_entities {
        match ent.kind {
            AmbientKind::HighwayCar => {
                batches.push(
                    MeshKind::Box,
                    inst_tex(
                        make_transform(Vec3::from(ent.pos), ent.heading_deg, 0.0, 0.0, Vec3::new(2.2, 1.5, 4.4)),
                        ent.color,
                        1.0,
                        [1.0, 0.95, 0.75],
                        night * 0.85,
                        0.4,
                        0.3,
                        0.0,
                        false,
                        TEX_ENAMEL,
                        [1.0, 1.0],
                        0.7,
                    ),
                    false,
                );
            }
            AmbientKind::HarborShip => {
                batches.push(
                    MeshKind::Box,
                    inst_tex(
                        make_transform(Vec3::new(ent.pos[0], 3.5, ent.pos[2]), ent.heading_deg, 0.0, 0.0, Vec3::new(16.0, 7.0, 72.0)),
                        ent.color,
                        1.0,
                        [0.0, 0.0, 0.0],
                        0.0,
                        0.6,
                        0.2,
                        0.0,
                        false,
                        TEX_ENAMEL,
                        [2.0, 5.0],
                        0.75,
                    ),
                    false,
                );
                batches.push(
                    MeshKind::Box,
                    inst_tex(
                        make_transform(Vec3::new(ent.pos[0], 10.0, ent.pos[2]), ent.heading_deg, 0.0, 0.0, Vec3::new(10.0, 7.0, 14.0)),
                        [0.95, 0.96, 0.98],
                        1.0,
                        [1.0, 0.9, 0.6],
                        night * 0.7,
                        0.5,
                        0.1,
                        0.0,
                        false,
                        TEX_WINDOWS,
                        [1.5, 1.0],
                        0.8,
                    ),
                    false,
                );
            }
            AmbientKind::MaglevTrain => {
                batches.push(
                    MeshKind::Fuselage,
                    inst_tex(
                        make_transform(Vec3::from(ent.pos), ent.heading_deg + 90.0, 0.0, 0.0, Vec3::new(3.8, 3.6, 54.0)),
                        [0.96, 0.97, 0.99],
                        1.0,
                        [0.3, 0.8, 1.0],
                        0.35 + night * 0.7,
                        0.22,
                        0.45,
                        0.0,
                        false,
                        TEX_FUSELAGE,
                        [2.0, 1.0],
                        0.85,
                    ),
                    false,
                );
            }
        }
    }

    // 7. Control Towers
    for (ti, tw) in ap.towers.iter().enumerate() {
        let is_current = ti == sim.state.current_tower_idx && sim.tower.cutscene != crate::sim::tower::CutsceneKind::TowerShuttle;
        push_tower_structure(batches, tw, is_current, night, time_s);
    }

    // 8. Cozy Wood-Trimmed Watchtower Cab Interior
    let active_tw = &ap.towers[sim.state.current_tower_idx % ap.towers.len()];
    push_tower_cab_interior(batches, sim, active_tw.pos[0], active_tw.cab_height_m, active_tw.pos[2], active_tw.cab_radius_m, time_s);

    // 9. Jetbridges
    for jb in &sim.ground.jetbridges {
        let ext_len = 8.0 + jb.extension * 15.0;
        let rad = jb.heading_deg.to_radians();
        let cx = jb.base_pos[0] + rad.sin() * (ext_len * 0.5);
        let cz = jb.base_pos[1] - rad.cos() * (ext_len * 0.5);
        batches.push(
            MeshKind::Box,
            inst_tex(
                make_transform(Vec3::new(cx, 4.6, cz), jb.heading_deg, 0.0, 0.0, Vec3::new(3.2, 2.8, ext_len)),
                [0.78, 0.81, 0.86],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.45,
                0.5,
                0.0,
                false,
                TEX_CONCRETE,
                [1.0, 3.0],
                0.75,
            ),
            false,
        );
    }

    // 10. Ground Vehicles & Contact Shadows
    for v in &sim.ground.vehicles {
        push_ground_vehicle(batches, v, time_s);
    }

    if let Some(d) = &sim.active_disaster {
        if let Some(fod) = d.runway_fod_pos {
            batches.push(
                MeshKind::Box,
                inst(
                    make_transform(Vec3::from(fod), time_s * 30.0, 0.0, 0.0, Vec3::new(1.6, 1.1, 1.1)),
                    [0.92, 0.25, 0.16],
                    1.0,
                    [1.0, 0.4, 0.1],
                    0.9,
                    0.4,
                    0.0,
                    0.0,
                    false,
                ),
                false,
            );
        }
    }

    // 11. People (Passengers, Marshals, Tempelhof Joggers & Kite Flyers)
    for p in &sim.ground.people {
        if !p.active {
            continue;
        }
        let bob = (p.walk_phase.sin()).abs() * 0.18;
        batches.push(
            MeshKind::Cylinder,
            inst(
                make_transform(Vec3::new(p.pos[0], 0.95 + bob, p.pos[2]), p.heading_deg, 0.0, 0.0, Vec3::new(0.55, 1.35, 0.45)),
                p.shirt_rgb,
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.8,
                0.0,
                0.0,
                false,
            ),
            false,
        );
        batches.push(
            MeshKind::Dome,
            inst(
                make_transform(Vec3::new(p.pos[0], 1.78 + bob, p.pos[2]), 0.0, 0.0, 0.0, Vec3::new(0.45, 0.48, 0.45)),
                [0.88, 0.72, 0.60],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.7,
                0.0,
                0.0,
                false,
            ),
            false,
        );
        if p.role == PersonRole::KiteFlyer {
            let kx = p.pos[0] + (time_s * 1.4 + p.id as f32).sin() * 6.0;
            let kz = p.pos[2] + (time_s * 1.1).cos() * 4.0;
            batches.push(
                MeshKind::SweptWing,
                inst(
                    make_transform(Vec3::new(kx, 28.0 + (time_s * 2.0).sin() * 2.0, kz), time_s * 18.0, 25.0, 12.0, Vec3::new(2.8, 0.4, 2.4)),
                    [0.98, 0.25, 0.42],
                    1.0,
                    [0.3, 0.1, 0.2],
                    0.3,
                    0.5,
                    0.0,
                    0.0,
                    false,
                ),
                false,
            );
        }
    }

    // 12. AAA Multi-Part Aircraft
    for ac in &sim.aircraft {
        push_aircraft(batches, ac, time_s, night);
    }

    // 13. Weather Particles (Rain / Snowflakes)
    if matches!(sim.state.weather, WeatherType::Rain | WeatherType::Thunderstorm | WeatherType::Snow) {
        let (cam_pos, _, _) = sim.tower.camera_world_pose(ap, sim.state.current_tower_idx);
        let is_snow = sim.state.weather == WeatherType::Snow;
        let count = if is_snow { 120 } else { 160 };
        for i in 0..count {
            let fi = i as f32;
            let px = cam_pos[0] + ((fi * 73.1).sin() * 55.0);
            let pz = cam_pos[2] + ((fi * 137.7).cos() * 55.0);
            let fall_spd = if is_snow { 5.5 } else { 32.0 };
            let py = cam_pos[1] + 22.0 - ((time_s * fall_spd + fi * 3.7) % 44.0);
            let scale = if is_snow {
                Vec3::new(0.28, 0.28, 0.28)
            } else {
                Vec3::new(0.06, 1.4, 0.06)
            };
            let col = if is_snow { [0.95, 0.97, 1.0] } else { [0.68, 0.80, 0.95] };
            batches.push(
                MeshKind::Box,
                inst(
                    make_transform(Vec3::new(px, py, pz), 0.0, 0.0, 0.0, scale),
                    col,
                    0.55,
                    col,
                    0.25,
                    0.3,
                    0.0,
                    0.0,
                    true,
                ),
                true,
            );
        }
    }
}

fn push_terminal(batches: &mut SceneBatches, term: &crate::data::airports::TerminalDef, night: f32) {
    let pos = Vec3::new(term.center[0], term.size[1] * 0.5, term.center[1]);
    let tile_u = (term.size[0] / 38.0).max(2.0);
    let tile_v = (term.size[1] / 12.0).max(1.0);
    batches.push(
        MeshKind::ChamferBox,
        inst_tex(
            make_transform(pos, term.yaw_deg, 0.0, 0.0, Vec3::from(term.size)),
            term.color,
            1.0,
            [0.9, 0.92, 0.98],
            night * 0.14,
            0.32,
            0.38,
            0.0,
            false,
            TEX_WINDOWS,
            [tile_u, tile_v],
            0.85,
        ),
        false,
    );
    // Cantilevered architectural roof canopy fascia
    batches.push(
        MeshKind::ChamferBox,
        inst_tex(
            make_transform(
                Vec3::new(term.center[0], term.size[1] + 0.7, term.center[1]),
                term.yaw_deg,
                0.0,
                0.0,
                Vec3::new(term.size[0] * 1.04, 1.6, term.size[2] * 1.06),
            ),
            [0.84, 0.86, 0.90],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.35,
            0.45,
            0.0,
            false,
            TEX_CONCRETE,
            [4.0, 2.0],
            0.70,
        ),
        false,
    );

    match term.style {
        TerminalStyle::TentPeaks => {
            for i in -3..=3 {
                let px = term.center[0] + i as f32 * 36.0;
                batches.push(
                    MeshKind::Cone,
                    inst_tex(
                        make_transform(Vec3::new(px, term.size[1] + 15.0, term.center[1]), 0.0, 0.0, 0.0, Vec3::new(42.0, 32.0, 68.0)),
                        [0.97, 0.97, 0.99],
                        1.0,
                        [0.9, 0.94, 1.0],
                        night * 0.45,
                        0.4,
                        0.0,
                        0.0,
                        false,
                        TEX_CONCRETE,
                        [2.0, 2.0],
                        0.6,
                    ),
                    false,
                );
            }
        }
        TerminalStyle::ThemeBuilding => {
            batches.push(
                MeshKind::Dome,
                inst_tex(
                    make_transform(Vec3::new(term.center[0], 26.0, term.center[1]), 0.0, 0.0, 0.0, Vec3::new(48.0, 22.0, 48.0)),
                    [0.95, 0.96, 0.98],
                    1.0,
                    [0.2, 0.7, 1.0],
                    0.35 + night * 0.85,
                    0.22,
                    0.45,
                    0.0,
                    false,
                    TEX_CONCRETE,
                    [3.0, 2.0],
                    0.5,
                ),
                false,
            );
        }
        TerminalStyle::SaarinenSwoop | TerminalStyle::TwaWing | TerminalStyle::Lotus => {
            batches.push(
                MeshKind::SweptWing,
                inst_tex(
                    make_transform(Vec3::new(term.center[0], term.size[1] + 6.0, term.center[1]), term.yaw_deg, 0.0, 0.0, Vec3::new(term.size[0] * 1.1, 14.0, term.size[2] * 1.15)),
                    [0.96, 0.96, 0.97],
                    1.0,
                    [1.0, 0.9, 0.7],
                    night * 0.3,
                    0.28,
                    0.2,
                    0.0,
                    false,
                    TEX_CONCRETE,
                    [4.0, 2.0],
                    0.65,
                ),
                false,
            );
        }
        TerminalStyle::DragonCurve => {
            batches.push(
                MeshKind::Box,
                inst_tex(
                    make_transform(Vec3::new(term.center[0], term.size[1] + 5.0, term.center[1]), term.yaw_deg, 0.0, 0.0, Vec3::new(term.size[0] * 0.9, 7.0, term.size[2] * 1.04)),
                    [0.88, 0.66, 0.18],
                    1.0,
                    [0.9, 0.6, 0.1],
                    night * 0.4,
                    0.28,
                    0.55,
                    0.0,
                    false,
                    TEX_CONCRETE,
                    [6.0, 2.0],
                    0.55,
                ),
                false,
            );
        }
        _ => {}
    }
}

fn push_landmarks(batches: &mut SceneBatches, ap: &AirportDef, time_s: f32, night: f32, snow: bool) {
    for lm in ap.landmarks {
        match lm.kind {
            LandmarkKind::WaterBay => {
                batches.push(
                    MeshKind::Box,
                    inst_tex(
                        make_transform(Vec3::new(lm.center[0], -0.45, lm.center[1]), lm.yaw_deg, 0.0, 0.0, Vec3::new(lm.size[0], 0.4, lm.size[2])),
                        [0.09, 0.30, 0.50],
                        1.0,
                        [0.0, 0.0, 0.0],
                        0.0,
                        0.12,
                        0.38,
                        4.0,
                        false,
                        TEX_WATER,
                        [38.0, 38.0],
                        0.90,
                    ),
                    false,
                );
            }
            LandmarkKind::MountainRange | LandmarkKind::AlpsPeaks => {
                let is_alps = lm.kind == LandmarkKind::AlpsPeaks;
                for i in -3i32..=3 {
                    let px = lm.center[0] + i as f32 * (lm.size[0] * 0.16);
                    let pz = lm.center[1] + ((i * 37) % 5) as f32 * 140.0;
                    let h = lm.size[1] * (0.75 + ((i.abs() as f32 * 0.27).sin()).abs() * 0.45);
                    batches.push(
                        MeshKind::Dome,
                        inst_tex(
                            make_transform(Vec3::new(px, -4.0, pz), lm.yaw_deg + i as f32 * 21.0, 0.0, 0.0, Vec3::new(1150.0, h * 1.8, 980.0)),
                            if is_alps || snow { [0.88, 0.90, 0.95] } else { [0.30, 0.37, 0.28] },
                            1.0,
                            [0.0, 0.0, 0.0],
                            0.0,
                            0.92,
                            0.0,
                            2.0,
                            false,
                            TEX_TERRAIN,
                            [8.0, 6.0],
                            0.92,
                        ),
                        false,
                    );
                }
            }
            LandmarkKind::Highway => {
                batches.push(
                    MeshKind::Box,
                    inst_tex(
                        make_transform(Vec3::new(lm.center[0], 0.05, lm.center[1]), lm.yaw_deg + 90.0, 0.0, 0.0, Vec3::new(lm.size[2], 0.15, lm.size[0])),
                        [0.18, 0.19, 0.21],
                        1.0,
                        [0.0, 0.0, 0.0],
                        0.0,
                        0.8,
                        0.0,
                        1.0,
                        false,
                        TEX_ASPHALT,
                        [1.5, 45.0],
                        0.90,
                    ),
                    false,
                );
            }
            LandmarkKind::CitySkyline | LandmarkKind::CanaryWharf => {
                for ix in -4i32..=4 {
                    for iz in -2i32..=2 {
                        let h_seed = ((ix * 17 + iz * 31).abs() % 9) as f32;
                        let bx = lm.center[0] + ix as f32 * 115.0 + (iz as f32 * 22.0);
                        let bz = lm.center[1] + iz as f32 * 120.0;
                        let total_h = lm.size[1] * (0.46 + h_seed * 0.105);
                        let bw = 54.0 + (h_seed % 3.0) * 12.0;
                        let glass_tint = if h_seed > 5.0 {
                            [0.32, 0.44, 0.58]
                        } else if h_seed > 2.0 {
                            [0.44, 0.48, 0.54]
                        } else {
                            [0.52, 0.50, 0.48]
                        };
                        // Multi-tier architectural Skyscraper (podium + tower + setback crown + penthouse + spire)
                        batches.push(
                            MeshKind::Skyscraper,
                            inst_tex(
                                make_transform(Vec3::new(bx, total_h * 0.5, bz), ((ix * 13 + iz * 7) as f32 * 3.0).rem_euclid(90.0), 0.0, 0.0, Vec3::new(bw, total_h, bw)),
                                glass_tint,
                                1.0,
                                [0.88, 0.90, 1.0],
                                night * 0.18,
                                0.16,
                                0.65,
                                0.0,
                                false,
                                TEX_WINDOWS,
                                [2.5, (total_h / 24.0).max(2.0)],
                                0.90,
                            ),
                            false,
                        );
                        // Aviation obstruction beacon on tall towers
                        if h_seed >= 6.0 {
                            let blink = ((time_s * 1.8 + h_seed).sin() > 0.1) as u8 as f32;
                            batches.push(
                                MeshKind::Dome,
                                inst(
                                    make_transform(Vec3::new(bx, total_h + 1.0, bz), 0.0, 0.0, 0.0, Vec3::new(3.6, 3.6, 3.6)),
                                    [1.0, 0.14, 0.12],
                                    1.0,
                                    [1.0, 0.15, 0.12],
                                    2.0 * blink,
                                    0.2,
                                    0.0,
                                    0.0,
                                    true,
                                ),
                                false,
                            );
                        }
                    }
                }
                // Iconic City Landmark Towers in real-world direction!
                match ap.icao {
                    "KSFO" => {
                        // Transamerica Pyramid silhouette in SF Downtown
                        batches.push(
                            MeshKind::Cone,
                            inst_tex(
                                make_transform(Vec3::new(lm.center[0] + 120.0, 145.0, lm.center[1] - 40.0), 45.0, 0.0, 0.0, Vec3::new(72.0, 290.0, 72.0)),
                                [0.88, 0.89, 0.91],
                                1.0,
                                [1.0, 0.92, 0.75],
                                night * 0.45,
                                0.3,
                                0.2,
                                0.0,
                                false,
                                TEX_CONCRETE,
                                [3.0, 8.0],
                                0.85,
                            ),
                            false,
                        );
                    }
                    "KSEA" | "EDDI" => {
                        // Space Needle (SEA) / Fernsehturm TV Tower (BER)
                        batches.push(
                            MeshKind::Cylinder,
                            inst(
                                make_transform(Vec3::new(lm.center[0], 130.0, lm.center[1]), 0.0, 0.0, 0.0, Vec3::new(14.0, 260.0, 14.0)),
                                [0.85, 0.87, 0.90],
                                1.0,
                                [0.0, 0.0, 0.0],
                                0.0,
                                0.35,
                                0.6,
                                0.0,
                                false,
                            ),
                            false,
                        );
                        batches.push(
                            MeshKind::Dome,
                            inst(
                                make_transform(Vec3::new(lm.center[0], 205.0, lm.center[1]), 0.0, 0.0, 0.0, Vec3::new(54.0, 28.0, 54.0)),
                                [0.92, 0.94, 0.96],
                                1.0,
                                [0.4, 0.8, 1.0],
                                0.4 + night * 0.8,
                                0.2,
                                0.8,
                                0.0,
                                false,
                            ),
                            false,
                        );
                    }
                    "ZSPD" => {
                        // Oriental Pearl Tower in Pudong Lujiazui
                        batches.push(
                            MeshKind::Cylinder,
                            inst(
                                make_transform(Vec3::new(lm.center[0] - 80.0, 190.0, lm.center[1]), 0.0, 0.0, 0.0, Vec3::new(16.0, 380.0, 16.0)),
                                [0.88, 0.86, 0.90],
                                1.0,
                                [0.9, 0.2, 0.55],
                                0.4 + night * 0.8,
                                0.25,
                                0.7,
                                0.0,
                                false,
                            ),
                            false,
                        );
                        for sy in [140.0, 260.0] {
                            batches.push(
                                MeshKind::Dome,
                                inst(
                                    make_transform(Vec3::new(lm.center[0] - 80.0, sy, lm.center[1]), 0.0, 0.0, 0.0, Vec3::new(52.0, 52.0, 52.0)),
                                    [0.95, 0.28, 0.58],
                                    1.0,
                                    [1.0, 0.25, 0.65],
                                    0.55 + night * 0.9,
                                    0.18,
                                    0.8,
                                    0.0,
                                    false,
                                ),
                                false,
                            );
                        }
                    }
                    _ => {}
                }
            }
            LandmarkKind::ResidentialHouses => {
                // Dense suburban/urban house neighborhoods with pitched shingle/terracotta/snow roofs & streetlamps!
                let cols = (lm.size[0] / 85.0).clamp(4.0, 14.0) as i32;
                let rows = (lm.size[2] / 85.0).clamp(4.0, 14.0) as i32;
                let wall_palette = [
                    [0.86, 0.82, 0.76],
                    [0.78, 0.84, 0.86],
                    [0.88, 0.76, 0.66],
                    [0.74, 0.78, 0.72],
                ];
                let roof_palette = if snow {
                    [[0.88, 0.91, 0.95], [0.84, 0.88, 0.93], [0.86, 0.89, 0.94]]
                } else if matches!(ap.region, crate::data::airlines::RegionTag::Germany | crate::data::airlines::RegionTag::Switzerland | crate::data::airlines::RegionTag::UK) {
                    [[0.58, 0.26, 0.20], [0.36, 0.34, 0.34], [0.64, 0.32, 0.22]]
                } else {
                    [[0.32, 0.34, 0.38], [0.46, 0.32, 0.24], [0.26, 0.30, 0.35]]
                };
                for ix in -cols / 2..=cols / 2 {
                    for iz in -rows / 2..=rows / 2 {
                        let seed = (ix * 37 + iz * 53).abs() as usize;
                        if seed % 5 == 0 {
                            continue; // street / yard spacing
                        }
                        let hx = lm.center[0] + ix as f32 * 85.0 + ((seed % 7) as f32 - 3.0) * 4.0;
                        let hz = lm.center[1] + iz as f32 * 85.0 + (((seed / 3) % 7) as f32 - 3.0) * 4.0;
                        let hw = 18.0 + (seed % 4) as f32 * 3.0;
                        let hh = 8.0 + (seed % 3) as f32 * 2.5;
                        let hd = 16.0 + ((seed / 2) % 4) as f32 * 2.5;
                        let yaw = if seed % 2 == 0 { lm.yaw_deg } else { lm.yaw_deg + 90.0 };

                        batches.push(
                            MeshKind::ChamferBox,
                            inst_tex(
                                make_transform(Vec3::new(hx, hh * 0.5, hz), yaw, 0.0, 0.0, Vec3::new(hw, hh, hd)),
                                wall_palette[seed % wall_palette.len()],
                                1.0,
                                [1.0, 0.85, 0.55],
                                night * 0.14,
                                0.78,
                                0.0,
                                0.0,
                                false,
                                TEX_WINDOWS,
                                [1.0, 0.5],
                                0.85,
                            ),
                            false,
                        );
                        batches.push(
                            MeshKind::PitchedRoof,
                            inst_tex(
                                make_transform(Vec3::new(hx, hh + 3.2, hz), yaw, 0.0, 0.0, Vec3::new(hw * 1.08, 6.4, hd * 1.06)),
                                roof_palette[seed % roof_palette.len()],
                                1.0,
                                [0.0, 0.0, 0.0],
                                0.0,
                                0.85,
                                0.0,
                                0.0,
                                false,
                                TEX_HOUSE_ROOF,
                                [2.0, 2.0],
                                0.90,
                            ),
                            false,
                        );
                        // Warm neighborhood streetlamp every few houses at dusk/night
                        if night > 0.12 && seed % 7 == 1 {
                            batches.push(
                                MeshKind::Box,
                                inst(
                                    make_transform(Vec3::new(hx + hw * 0.8, 6.5, hz), 0.0, 0.0, 0.0, Vec3::new(1.2, 1.2, 1.2)),
                                    [1.0, 0.86, 0.55],
                                    1.0,
                                    [1.0, 0.82, 0.45],
                                    1.6 * night,
                                    0.3,
                                    0.0,
                                    0.0,
                                    true,
                                ),
                                false,
                            );
                        }
                    }
                }
            }
            LandmarkKind::KowloonActiveApartments => {
                for ix in -3i32..=3 {
                    for iz in -2i32..=2 {
                        let bx = lm.center[0] + ix as f32 * 145.0;
                        let bz = lm.center[1] + iz as f32 * 155.0;
                        let bh = 68.0 + (((ix * 13 + iz * 29).abs() % 6) as f32) * 14.0;
                        batches.push(
                            MeshKind::ChamferBox,
                            inst_tex(
                                make_transform(Vec3::new(bx, bh * 0.5, bz), lm.yaw_deg, 0.0, 0.0, Vec3::new(48.0, bh, 48.0)),
                                [0.54, 0.52, 0.48],
                                1.0,
                                [1.0, 0.85, 0.55],
                                0.18 + night * 0.65,
                                0.62,
                                0.1,
                                0.0,
                                false,
                                TEX_WINDOWS,
                                [2.0, 4.0],
                                0.92,
                            ),
                            false,
                        );
                        let pulse = 0.5 + 0.5 * (time_s * 2.5 + ix as f32).sin();
                        batches.push(
                            MeshKind::Box,
                            inst(
                                make_transform(Vec3::new(bx, bh + 3.0, bz), 0.0, 0.0, 0.0, Vec3::new(14.0, 4.0, 3.0)),
                                [1.0, 0.18, 0.35],
                                1.0,
                                [1.0, 0.2, 0.45],
                                0.7 * pulse + night * 0.8,
                                0.3,
                                0.0,
                                0.0,
                                true,
                            ),
                            false,
                        );
                    }
                }
            }
            LandmarkKind::CheckerboardHill => {
                batches.push(
                    MeshKind::Cone,
                    inst_tex(
                        make_transform(Vec3::new(lm.center[0], 45.0, lm.center[1]), lm.yaw_deg, 0.0, 0.0, Vec3::new(260.0, 110.0, 260.0)),
                        [0.24, 0.38, 0.22],
                        1.0,
                        [0.0, 0.0, 0.0],
                        0.0,
                        0.9,
                        0.0,
                        2.0,
                        false,
                        TEX_TERRAIN,
                        [4.0, 4.0],
                        0.9,
                    ),
                    false,
                );
                for r in 0..3 {
                    for c in 0..4 {
                        let is_red = (r + c) % 2 == 0;
                        let col = if is_red { [0.92, 0.14, 0.12] } else { [0.96, 0.96, 0.96] };
                        batches.push(
                            MeshKind::Box,
                            inst(
                                make_transform(
                                    Vec3::new(lm.center[0] + 68.0 + c as f32 * 8.0, 32.0 + r as f32 * 10.0, lm.center[1] + 55.0),
                                    lm.yaw_deg,
                                    -25.0,
                                    0.0,
                                    Vec3::new(8.0, 10.0, 4.0),
                                ),
                                col,
                                1.0,
                                col,
                                0.35,
                                0.5,
                                0.0,
                                0.0,
                                false,
                            ),
                            false,
                        );
                    }
                }
            }
            LandmarkKind::MaglevTrack => {
                batches.push(
                    MeshKind::Box,
                    inst_tex(
                        make_transform(Vec3::new(lm.center[0], 6.5, lm.center[1]), lm.yaw_deg + 90.0, 0.0, 0.0, Vec3::new(10.0, 2.2, lm.size[0])),
                        [0.72, 0.74, 0.78],
                        1.0,
                        [0.0, 0.0, 0.0],
                        0.0,
                        0.5,
                        0.3,
                        0.0,
                        false,
                        TEX_CONCRETE,
                        [1.0, 40.0],
                        0.8,
                    ),
                    false,
                );
            }
            LandmarkKind::TempelhofPark => {
                batches.push(
                    MeshKind::Box,
                    inst_tex(
                        make_transform(Vec3::new(lm.center[0], -0.08, lm.center[1]), 0.0, 0.0, 0.0, Vec3::new(lm.size[0], 0.1, lm.size[2])),
                        [0.24, 0.50, 0.22],
                        1.0,
                        [0.0, 0.0, 0.0],
                        0.0,
                        0.9,
                        0.0,
                        2.0,
                        false,
                        TEX_TERRAIN,
                        [16.0, 8.0],
                        0.9,
                    ),
                    false,
                );
            }
            _ => {}
        }
    }
}

/// Painterly multi-tier evergreen / pine tree clusters (The Long Dark signature atmosphere)
fn push_pine_forests(batches: &mut SceneBatches, ap: &AirportDef, snow: bool) {
    if ap.icao == "KLAS" {
        return;
    }
    let density = match ap.icao {
        "ESUP" | "ESSA" | "LSGG" | "LSZH" | "KSEA" | "EDDI" => 56,
        _ => 28,
    };
    let foliage_col = if snow { [0.24, 0.38, 0.30] } else { [0.15, 0.29, 0.16] };
    for i in 0..density {
        let ang = (i as f32 / density as f32) * std::f32::consts::TAU + 0.35;
        let dist = 910.0 + ((i * 73) % 7) as f32 * 145.0;
        let tx = ang.cos() * dist;
        let tz = ang.sin() * dist;
        if ap.runways.iter().any(|r| (tx - r.center[0]).abs() < 240.0 && (tz - r.center[1]).abs() < 240.0) {
            continue;
        }
        let h_scale = 0.85 + ((i * 19) % 5) as f32 * 0.20;
        let total_h = 18.0 * h_scale;
        batches.push(
            MeshKind::PineTree,
            inst_tex(
                make_transform(Vec3::new(tx, total_h * 0.5, tz), i as f32 * 27.0, 0.0, 0.0, Vec3::new(11.5 * h_scale, total_h, 11.5 * h_scale)),
                foliage_col,
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.90,
                0.0,
                0.0,
                false,
                TEX_TERRAIN,
                [2.5, 2.5],
                0.78,
            ),
            false,
        );
    }
}

fn push_tower_structure(batches: &mut SceneBatches, tw: &crate::data::airports::TowerDef, is_current: bool, night: f32, time_s: f32) {
    let shaft_h = tw.cab_height_m - 2.0;
    batches.push(
        MeshKind::Cylinder,
        inst_tex(
            make_transform(Vec3::new(tw.pos[0], shaft_h * 0.5, tw.pos[2]), 0.0, 0.0, 0.0, Vec3::new(tw.cab_radius_m * 0.72, shaft_h, tw.cab_radius_m * 0.72)),
            [0.80, 0.82, 0.85],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.65,
            0.15,
            0.0,
            false,
            TEX_CONCRETE,
            [3.0, (shaft_h / 14.0).max(2.0)],
            0.85,
        ),
        false,
    );
    batches.push(
        MeshKind::Cylinder,
        inst_tex(
            make_transform(Vec3::new(tw.pos[0], tw.cab_height_m - 0.6, tw.pos[2]), 0.0, 0.0, 0.0, Vec3::new(tw.cab_radius_m * 1.9, 1.2, tw.cab_radius_m * 1.9)),
            [0.32, 0.35, 0.40],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.4,
            0.4,
            0.0,
            false,
            TEX_ENAMEL,
            [4.0, 1.0],
            0.7,
        ),
        false,
    );
    batches.push(
        MeshKind::Cylinder,
        inst_tex(
            make_transform(Vec3::new(tw.pos[0], tw.cab_height_m + 3.8, tw.pos[2]), 0.0, 0.0, 0.0, Vec3::new(tw.cab_radius_m * 2.15, 0.9, tw.cab_radius_m * 2.15)),
            [0.74, 0.77, 0.82],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.45,
            0.35,
            0.0,
            false,
            TEX_CONCRETE,
            [4.0, 1.0],
            0.7,
        ),
        false,
    );
    batches.push(
        MeshKind::Box,
        inst(
            make_transform(Vec3::new(tw.pos[0], tw.cab_height_m + 6.2, tw.pos[2]), time_s * 75.0, 0.0, 0.0, Vec3::new(4.2, 1.6, 0.9)),
            [0.92, 0.94, 0.96],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.3,
            0.7,
            0.0,
            false,
        ),
        false,
    );
    let blink = ((time_s * 2.0).sin() > 0.2) as u8 as f32;
    batches.push(
        MeshKind::Box,
        inst(
            make_transform(Vec3::new(tw.pos[0], tw.cab_height_m + 7.5, tw.pos[2]), 0.0, 0.0, 0.0, Vec3::new(0.7, 0.7, 0.7)),
            [1.0, 0.1, 0.1],
            1.0,
            [1.0, 0.12, 0.1],
            1.5 * blink + night * 0.6,
            0.2,
            0.0,
            0.0,
            true,
        ),
        false,
    );

    if !is_current {
        batches.push(
            MeshKind::Cylinder,
            inst(
                make_transform(Vec3::new(tw.pos[0], tw.cab_height_m + 1.8, tw.pos[2]), 0.0, 0.0, 0.0, Vec3::new(tw.cab_radius_m * 2.0, 3.6, tw.cab_radius_m * 2.0)),
                [0.20, 0.42, 0.56],
                0.78,
                [0.3, 0.7, 0.9],
                night * 0.6,
                0.1,
                0.6,
                0.0,
                false,
            ),
            true,
        );
    }
}

fn push_tower_cab_interior(batches: &mut SceneBatches, sim: &Simulation, tx: f32, ty: f32, tz: f32, r: f32, time_s: f32) {
    let origin = Vec3::new(tx, ty, tz);
    // Warm cozy textured cab floor
    batches.push(
        MeshKind::Cylinder,
        inst_tex(
            make_transform(origin + Vec3::new(0.0, -0.05, 0.0), 0.0, 0.0, 0.0, Vec3::new(r * 1.9, 0.12, r * 1.9)),
            [0.34, 0.28, 0.24],
            1.0,
            [0.06, 0.04, 0.03],
            0.15,
            0.85,
            0.0,
            0.0,
            false,
            TEX_WOOD,
            [5.0, 5.0],
            0.85,
        ),
        false,
    );

    // Panoramic Outward-Canted Window Mullions + Glass Panels (offset half-bay so center sightline is unobstructed!)
    let segs = 10;
    for i in 0..segs {
        let m_ang = ((i as f32 + 0.5) / segs as f32) * std::f32::consts::TAU;
        let mx = m_ang.sin() * (r * 0.96);
        let mz = -m_ang.cos() * (r * 0.96);
        batches.push(
            MeshKind::ChamferBox,
            inst_tex(
                make_transform(origin + Vec3::new(mx, 1.85, mz), m_ang.to_degrees(), -12.0, 0.0, Vec3::new(0.11, 3.6, 0.13)),
                [0.24, 0.27, 0.32],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.30,
                0.72,
                0.0,
                false,
                TEX_ENAMEL,
                [1.0, 3.0],
                0.75,
            ),
            false,
        );
        let g_ang = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let gx = g_ang.sin() * (r * 0.96);
        let gz = -g_ang.cos() * (r * 0.96);
        let panel_w = (r * 0.96) * 2.0 * (std::f32::consts::PI / segs as f32).sin();
        batches.push(
            MeshKind::Box,
            inst(
                make_transform(origin + Vec3::new(gx, 1.85, gz), g_ang.to_degrees(), -12.0, 0.0, Vec3::new(panel_w, 3.3, 0.035)),
                [0.42, 0.68, 0.86],
                0.10 + sim.tower.blinds_tint,
                [0.0, 0.0, 0.0],
                0.0,
                0.05,
                0.45,
                0.0,
                true,
            ),
            true,
        );
    }

    // Wrap-Around Ergonomic ATC Control Consoles (Star-Citizen-inspired anodized frame + warm walnut worktop)
    for mx in [-2.40_f32, 0.0, 2.40] {
        let cyaw = mx * -5.2;
        let cpos = origin + Vec3::new(mx, 0.44, -4.35 + mx.abs() * 0.11);
        batches.push(
            MeshKind::DeskConsole,
            inst_tex(
                make_transform(cpos, cyaw, 0.0, 0.0, Vec3::new(2.18, 0.82, 1.15)),
                [0.26, 0.29, 0.34],
                1.0,
                [0.04, 0.06, 0.09],
                0.15,
                0.36,
                0.52,
                0.0,
                false,
                TEX_ENAMEL,
                [2.0, 1.5],
                0.82,
            ),
            false,
        );
        // Warm walnut wrist-rest worktop trim strip
        batches.push(
            MeshKind::ChamferBox,
            inst_tex(
                make_transform(cpos + Vec3::new(0.0, 0.16, 0.18), cyaw, 0.0, 0.0, Vec3::new(2.12, 0.05, 0.62)),
                [0.54, 0.38, 0.26],
                1.0,
                [0.06, 0.04, 0.02],
                0.12,
                0.42,
                0.05,
                0.0,
                false,
                TEX_WOOD,
                [2.5, 1.0],
                0.90,
            ),
            false,
        );
    }

    // Sleek 3D iMac Yosemite ATC Monitors centered cleanly on each DeskConsole bay
    for mx in [-2.40_f32, 0.0, 2.40] {
        let myaw = mx * -5.2;
        let cz = -4.55 + mx.abs() * 0.11;
        // Aluminum L-stand column
        batches.push(
            MeshKind::Cylinder,
            inst(
                make_transform(origin + Vec3::new(mx, 0.935, cz - 0.035), myaw, -6.0, 0.0, Vec3::new(0.11, 0.24, 0.07)),
                [0.82, 0.84, 0.88],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.20,
                0.88,
                0.0,
                false,
            ),
            false,
        );
        // Beveled aluminum base foot (resting flush on DeskConsole rear shelf y=0.825)
        batches.push(
            MeshKind::ChamferBox,
            inst(
                make_transform(origin + Vec3::new(mx, 0.835, cz + 0.03), myaw, 0.0, 0.0, Vec3::new(0.24, 0.018, 0.18)),
                [0.82, 0.84, 0.88],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.20,
                0.88,
                0.0,
                false,
            ),
            false,
        );
        // Chamfered glossy black display bezel backing
        batches.push(
            MeshKind::ChamferBox,
            inst(
                make_transform(origin + Vec3::new(mx, 1.105, cz), myaw, -10.0, 0.0, Vec3::new(0.86, 0.49, 0.04)),
                [0.07, 0.08, 0.10],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.12,
                0.72,
                0.0,
                false,
            ),
            false,
        );
        // Brushed aluminum iMac chin strip
        batches.push(
            MeshKind::ChamferBox,
            inst(
                make_transform(origin + Vec3::new(mx, 0.885, cz + 0.04), myaw, -10.0, 0.0, Vec3::new(0.85, 0.07, 0.045)),
                [0.84, 0.86, 0.90],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.20,
                0.88,
                0.0,
                false,
            ),
            false,
        );
        // Live Yosemite + STARS Radar Display Panel (Layer 8!)
        batches.push(
            MeshKind::Box,
            inst_tex(
                make_transform(origin + Vec3::new(mx, 1.125, cz + 0.025), myaw, -10.0, 0.0, Vec3::new(0.79, 0.41, 0.018)),
                [0.95, 0.97, 1.0],
                1.0,
                [0.10, 0.25, 0.42],
                0.38,
                0.06,
                0.40,
                0.0,
                false,
                TEX_ATC_SCREEN,
                [1.0, 1.0],
                1.0,
            ),
            false,
        );
        // Beveled aluminum wireless keyboard on desk
        batches.push(
            MeshKind::ChamferBox,
            inst(
                make_transform(origin + Vec3::new(mx, 0.635, cz + 0.37), myaw, 4.0, 0.0, Vec3::new(0.38, 0.022, 0.13)),
                [0.86, 0.88, 0.91],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.24,
                0.78,
                0.0,
                false,
            ),
            false,
        );
    }

    // Sculpted Ergonomic Task Chair
    let chair_yaw = if sim.tower.seated_in_chair { sim.tower.yaw_deg + sim.tower.chair_spin_deg } else { 0.0 };
    batches.push(
        MeshKind::OfficeChair,
        inst_tex(
            make_transform(origin + Vec3::new(0.0, 0.52, -3.15), chair_yaw, 0.0, 0.0, Vec3::new(0.70, 1.04, 0.70)),
            [0.20, 0.23, 0.28],
            1.0,
            [0.04, 0.04, 0.05],
            0.12,
            0.52,
            0.22,
            0.0,
            false,
            TEX_ENAMEL,
            [1.0, 1.0],
            0.65,
        ),
        false,
    );

    // Cozy Walnut Coffee Counter, Espresso Machine + Rising Steam Puffs & Pink Donut Box!
    batches.push(
        MeshKind::ChamferBox,
        inst_tex(
            make_transform(origin + Vec3::new(-3.8, 0.52, 2.3), 0.0, 0.0, 0.0, Vec3::new(2.2, 0.95, 0.9)),
            [0.56, 0.40, 0.26],
            1.0,
            [0.10, 0.07, 0.04],
            0.2,
            0.62,
            0.0,
            0.0,
            false,
            TEX_WOOD,
            [2.0, 1.0],
            0.90,
        ),
        false,
    );
    let brew_glow = if sim.tower.coffee_brewing_s > 0.0 { 1.5 } else { 0.25 };
    batches.push(
        MeshKind::Box,
        inst_tex(
            make_transform(origin + Vec3::new(-4.2, 1.25, 2.2), 0.0, 0.0, 0.0, Vec3::new(0.55, 0.62, 0.48)),
            [0.74, 0.76, 0.80],
            1.0,
            [1.0, 0.45, 0.08],
            brew_glow,
            0.22,
            0.88,
            0.0,
            false,
            TEX_ENAMEL,
            [1.0, 1.0],
            0.6,
        ),
        false,
    );
    if sim.tower.coffee_brewing_s > 0.0 {
        for p in 0..4 {
            let rise = ((time_s * 1.4 + p as f32 * 0.25) % 1.0) * 0.7;
            batches.push(
                MeshKind::Dome,
                inst(
                    make_transform(origin + Vec3::new(-4.2, 1.6 + rise, 2.2), 0.0, 0.0, 0.0, Vec3::new(0.16, 0.16, 0.16)),
                    [0.95, 0.96, 0.98],
                    0.45 * (1.0 - rise),
                    [0.9, 0.9, 0.95],
                    0.3,
                    0.5,
                    0.0,
                    0.0,
                    true,
                ),
                true,
            );
        }
    }
    batches.push(
        MeshKind::Box,
        inst(
            make_transform(origin + Vec3::new(-3.3, 1.06, 2.4), 12.0, 0.0, 0.0, Vec3::new(0.52, 0.16, 0.42)),
            [0.96, 0.62, 0.74],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.7,
            0.0,
            0.0,
            false,
        ),
        false,
    );

    // Elevator Shaft & Sliding Doors
    let slide = sim.tower.elevator_door_open * 0.72;
    batches.push(
        MeshKind::Box,
        inst_tex(
            make_transform(origin + Vec3::new(-0.55 - slide, 1.25, 5.2), 0.0, 0.0, 0.0, Vec3::new(0.95, 2.4, 0.14)),
            [0.64, 0.68, 0.74],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.3,
            0.8,
            0.0,
            false,
            TEX_ENAMEL,
            [1.0, 2.0],
            0.7,
        ),
        false,
    );
    batches.push(
        MeshKind::Box,
        inst_tex(
            make_transform(origin + Vec3::new(0.55 + slide, 1.25, 5.2), 0.0, 0.0, 0.0, Vec3::new(0.95, 2.4, 0.14)),
            [0.64, 0.68, 0.74],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.3,
            0.8,
            0.0,
            false,
            TEX_ENAMEL,
            [1.0, 2.0],
            0.7,
        ),
        false,
    );

    // Binoculars, Light Gun, Multi-Frond Fern (flush on desk surfaces without bezel clipping)
    batches.push(
        MeshKind::Cylinder,
        inst(
            make_transform(origin + Vec3::new(2.90, 0.90, -4.35), 0.0, 82.0, 0.0, Vec3::new(0.22, 0.40, 0.22)),
            [0.14, 0.15, 0.18],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.4,
            0.5,
            0.0,
            false,
        ),
        false,
    );
    let lg_col = match sim.tower.light_gun_color {
        LightGunColor::Green => [0.1, 1.0, 0.3],
        LightGunColor::Red => [1.0, 0.15, 0.12],
        LightGunColor::White => [1.0, 1.0, 0.95],
    };
    batches.push(
        MeshKind::Cylinder,
        inst(
            make_transform(origin + Vec3::new(-2.85, 0.69, -4.05), 18.0, 88.0, 0.0, Vec3::new(0.10, 0.34, 0.10)),
            [0.24, 0.25, 0.28],
            1.0,
            lg_col,
            if sim.tower.light_gun_flash_s > 0.0 { 2.4 } else { 0.3 },
            0.3,
            0.7,
            0.0,
            false,
        ),
        false,
    );
    // Detailed Multi-Frond Potted Fern (seated cleanly on walnut center bay corner y=0.625)
    batches.push(
        MeshKind::Cylinder,
        inst_tex(
            make_transform(origin + Vec3::new(-0.88, 0.735, -4.12), 0.0, 0.0, 0.0, Vec3::new(0.24, 0.22, 0.24)),
            [0.68, 0.34, 0.20],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.75,
            0.0,
            0.0,
            false,
            TEX_CONCRETE,
            [2.0, 1.0],
            0.7,
        ),
        false,
    );
    batches.push(
        MeshKind::Cylinder,
        inst(
            make_transform(origin + Vec3::new(-0.88, 0.845, -4.12), 0.0, 0.0, 0.0, Vec3::new(0.21, 0.03, 0.21)),
            [0.20, 0.14, 0.10],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.95,
            0.0,
            0.0,
            false,
        ),
        false,
    );
    for f in 0..10 {
        let ang = (f as f32 / 10.0) * std::f32::consts::TAU;
        let tilt = 28.0 + ((f % 3) as f32) * 14.0;
        let fx = -0.88 + ang.sin() * 0.11;
        let fz = -4.12 - ang.cos() * 0.11;
        let leaf_col = if f % 2 == 0 { [0.16, 0.48, 0.20] } else { [0.22, 0.56, 0.26] };
        batches.push(
            MeshKind::SweptWing,
            inst_tex(
                make_transform(origin + Vec3::new(fx, 0.94 + ((f % 2) as f32) * 0.05, fz), ang.to_degrees(), tilt, 0.0, Vec3::new(0.14, 0.04, 0.30)),
                leaf_col,
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.78,
                0.0,
                0.0,
                false,
                TEX_TERRAIN,
                [1.0, 1.0],
                0.65,
            ),
            false,
        );
    }
    let alarm_glow = if sim.tower.alarm_flash_s > 0.0 && ((time_s * 8.0).sin() > 0.0) { 2.0 } else { 0.25 };
    batches.push(
        MeshKind::Box,
        inst(
            make_transform(origin + Vec3::new(4.0, 1.4, 2.2), 0.0, 0.0, 0.0, Vec3::new(0.36, 0.48, 0.22)),
            [0.88, 0.12, 0.12],
            1.0,
            [1.0, 0.1, 0.1],
            alarm_glow,
            0.3,
            0.2,
            0.0,
            false,
        ),
        false,
    );
    batches.push(
        MeshKind::SweptWing,
        inst(
            make_transform(origin + Vec3::from(sim.tower.paper_plane.local_pos), sim.tower.paper_plane.yaw_deg, 0.0, 0.0, Vec3::new(0.32, 0.12, 0.42)),
            [0.98, 0.98, 0.96],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.8,
            0.0,
            0.0,
            false,
        ),
        false,
    );

    // 3D Colleagues working inside the cab (articulated slacks, shirt, head, headset!)
    for col in &sim.tower.colleagues {
        let cp = origin + Vec3::from(col.local_pos);
        batches.push(
            MeshKind::Box,
            inst(
                make_transform(cp + Vec3::new(0.0, 0.40, 0.0), col.yaw_deg, 0.0, 0.0, Vec3::new(0.36, 0.78, 0.24)),
                [0.16, 0.18, 0.24],
                1.0,
                [0.04, 0.04, 0.06],
                0.2,
                0.85,
                0.0,
                0.0,
                false,
            ),
            false,
        );
        batches.push(
            MeshKind::Box,
            inst_tex(
                make_transform(cp + Vec3::new(0.0, 1.06, 0.0), col.yaw_deg, 0.0, 0.0, Vec3::new(0.42, 0.56, 0.26)),
                col.shirt_rgb,
                1.0,
                col.shirt_rgb,
                0.14,
                0.75,
                0.0,
                0.0,
                false,
                TEX_ENAMEL,
                [1.0, 1.0],
                0.5,
            ),
            false,
        );
        batches.push(
            MeshKind::Dome,
            inst(
                make_transform(cp + Vec3::new(0.0, 1.48, 0.0), col.yaw_deg, 0.0, 0.0, Vec3::new(0.28, 0.34, 0.28)),
                [0.86, 0.72, 0.62],
                1.0,
                [0.2, 0.15, 0.12],
                0.12,
                0.7,
                0.0,
                0.0,
                false,
            ),
            false,
        );
    }
}

fn push_ground_vehicle(batches: &mut SceneBatches, v: &crate::sim::ground::GroundVehicle, time_s: f32) {
    let pos = Vec3::new(v.pos[0], 0.0, v.pos[2]);
    let (size, col) = match v.kind {
        GroundVehicleKind::PushbackTug => (Vec3::new(2.8, 1.6, 5.2), [0.94, 0.72, 0.10]),
        GroundVehicleKind::StairTruck => (Vec3::new(2.8, 2.2, 6.8), [0.92, 0.94, 0.96]),
        GroundVehicleKind::PaxBus => (Vec3::new(3.2, 3.0, 11.5), [0.14, 0.42, 0.78]),
        GroundVehicleKind::BaggageTractor => (Vec3::new(1.8, 1.4, 3.2), [0.94, 0.78, 0.14]),
        GroundVehicleKind::FuelTruck => (Vec3::new(2.9, 3.1, 9.2), [0.92, 0.93, 0.95]),
        GroundVehicleKind::CargoLoader => (Vec3::new(3.0, 2.1, 7.6), [0.22, 0.56, 0.84]),
        GroundVehicleKind::ToiletTruck => (Vec3::new(2.5, 2.3, 6.4), [0.22, 0.62, 0.46]),
        GroundVehicleKind::DeIceTruck => (Vec3::new(2.9, 3.2, 8.8), [0.92, 0.44, 0.10]),
        GroundVehicleKind::FireTruck => (Vec3::new(3.4, 3.6, 10.5), [0.88, 0.12, 0.10]),
        GroundVehicleKind::Ambulance => (Vec3::new(2.6, 2.7, 6.6), [0.96, 0.96, 0.96]),
        GroundVehicleKind::AirportShuttle => (Vec3::new(2.8, 2.9, 8.5), [0.20, 0.45, 0.75]),
    };

    // Soft contact shadow under vehicle
    batches.push(
        MeshKind::Box,
        inst(
            make_transform(pos + Vec3::new(0.0, 0.05, 0.0), v.heading_deg, 0.0, 0.0, Vec3::new(size.x * 1.15, 0.02, size.z * 1.10)),
            [0.05, 0.06, 0.08],
            0.42,
            [0.0, 0.0, 0.0],
            0.0,
            1.0,
            0.0,
            0.0,
            true,
        ),
        true,
    );

    // Sculpted ground support chassis (sloped windshield cab + deck)
    batches.push(
        MeshKind::VehicleBody,
        inst_tex(
            make_transform(pos + Vec3::new(0.0, size.y * 0.5 + 0.35, 0.0), v.heading_deg, 0.0, 0.0, size),
            col,
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.34,
            0.35,
            0.0,
            false,
            TEX_ENAMEL,
            [1.0, 1.5],
            0.80,
        ),
        false,
    );
    // 4 Rubber Wheels at vehicle corners
    let rad_v = v.heading_deg.to_radians();
    let v_fx = rad_v.sin();
    let v_fz = -rad_v.cos();
    let v_rx = rad_v.cos();
    let v_rz = rad_v.sin();
    for &sx in &[-1.0_f32, 1.0] {
        for &sz in &[-1.0_f32, 1.0] {
            let wp = pos
                + Vec3::new(
                    v_rx * (size.x * 0.45 * sx) + v_fx * (size.z * 0.33 * sz),
                    0.42,
                    v_rz * (size.x * 0.45 * sx) + v_fz * (size.z * 0.33 * sz),
                );
            batches.push(
                MeshKind::Cylinder,
                inst(
                    make_transform(wp, v.heading_deg, 0.0, 90.0, Vec3::new(0.84, 0.32, 0.84)),
                    [0.09, 0.10, 0.11],
                    1.0,
                    [0.0, 0.0, 0.0],
                    0.0,
                    0.82,
                    0.12,
                    0.0,
                    false,
                ),
                false,
            );
        }
    }

    if v.kind == GroundVehicleKind::FuelTruck {
        batches.push(
            MeshKind::Cylinder,
            inst_tex(
                make_transform(pos + Vec3::new(0.0, 2.2, 0.0), v.heading_deg, 90.0, 0.0, Vec3::new(2.4, 6.2, 2.4)),
                [0.86, 0.88, 0.90],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.28,
                0.72,
                0.0,
                false,
                TEX_ENAMEL,
                [2.0, 1.0],
                0.65,
            ),
            false,
        );
    }

    if v.lift_height_m > 0.1 {
        batches.push(
            MeshKind::Box,
            inst(
                make_transform(pos + Vec3::new(0.0, 2.2 + v.lift_height_m, 0.0), v.heading_deg, 0.0, 0.0, Vec3::new(2.6, 0.5, 5.0)),
                [0.92, 0.76, 0.16],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.5,
                0.4,
                0.0,
                false,
            ),
            false,
        );
    }

    if v.active_spray {
        batches.push(
            MeshKind::Cone,
            inst(
                make_transform(pos + Vec3::new(0.0, 5.5, 0.0), v.heading_deg, -45.0, 0.0, Vec3::new(4.2, 9.0, 4.2)),
                [0.45, 0.92, 0.65],
                0.45,
                [0.4, 0.95, 0.6],
                0.6,
                0.3,
                0.0,
                0.0,
                true,
            ),
            true,
        );
    }

    if v.kind == GroundVehicleKind::BaggageTractor {
        let rad = v.heading_deg.to_radians();
        for c in 1..=2 {
            let cx = v.pos[0] - rad.sin() * (c as f32 * 4.2);
            let cz = v.pos[2] + rad.cos() * (c as f32 * 4.2);
            batches.push(
                MeshKind::Box,
                inst_tex(
                    make_transform(Vec3::new(cx, 0.7, cz), v.heading_deg, 0.0, 0.0, Vec3::new(1.7, 1.1, 2.6)),
                    [0.72, 0.75, 0.78],
                    1.0,
                    [0.0, 0.0, 0.0],
                    0.0,
                    0.5,
                    0.2,
                    0.0,
                    false,
                    TEX_ENAMEL,
                    [1.0, 1.0],
                    0.7,
                ),
                false,
            );
        }
        if let Some(bag) = v.dropped_bag_pos {
            batches.push(
                MeshKind::Box,
                inst(
                    make_transform(Vec3::from(bag), 35.0, 0.0, 0.0, Vec3::new(1.1, 0.75, 0.75)),
                    [0.92, 0.22, 0.18],
                    1.0,
                    [1.0, 0.4, 0.2],
                    0.6,
                    0.5,
                    0.0,
                    0.0,
                    false,
                ),
                false,
            );
        }
    }

    if v.beacon_on && ((time_s * 6.0 + v.id as f32).sin() > 0.0) {
        let bcol = if matches!(v.kind, GroundVehicleKind::FireTruck | GroundVehicleKind::Ambulance) {
            [1.0, 0.15, 0.15]
        } else {
            [1.0, 0.72, 0.10]
        };
        batches.push(
            MeshKind::Box,
            inst(
                make_transform(pos + Vec3::new(0.0, size.y + 0.35, 0.0), 0.0, 0.0, 0.0, Vec3::new(0.6, 0.4, 0.6)),
                bcol,
                1.0,
                bcol,
                1.8,
                0.2,
                0.0,
                0.0,
                true,
            ),
            false,
        );
    }
}

fn push_aircraft(batches: &mut SceneBatches, ac: &Aircraft, time_s: f32, night: f32) {
    let len = ac.aircraft_type.length_m();
    let span = ac.aircraft_type.wingspan_m();
    let diam = (len * 0.095).clamp(1.6, 7.2);
    let body_y = if ac.gear_down { diam * 0.85 } else { 0.0 };
    let root = Vec3::new(ac.pos[0], ac.pos[1] + body_y, ac.pos[2]);

    let rad = ac.heading_deg.to_radians();
    let fx = rad.sin();
    let fz = -rad.cos();
    let rx = rad.cos();
    let rz = rad.sin();

    // Soft ground contact shadow when close to ground
    if ac.pos[1] < 24.0 {
        let fade = 0.45 * (1.0 - ac.pos[1] / 24.0);
        batches.push(
            MeshKind::Box,
            inst(
                make_transform(Vec3::new(ac.pos[0], 0.06, ac.pos[2]), ac.heading_deg, 0.0, 0.0, Vec3::new(span * 0.72, 0.02, len * 0.85)),
                [0.04, 0.05, 0.07],
                fade,
                [0.0, 0.0, 0.0],
                0.0,
                1.0,
                0.0,
                0.0,
                true,
            ),
            true,
        );
    }

    // Fuselage with Panel Seams & Cabin Window Strip!
    batches.push(
        MeshKind::Fuselage,
        inst_tex(
            make_transform(root, ac.heading_deg, ac.pitch_deg, ac.bank_deg, Vec3::new(diam, diam, len)),
            ac.primary_rgb,
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.24,
            0.52,
            0.0,
            false,
            TEX_FUSELAGE,
            [1.0, 1.0],
            0.95,
        ),
        false,
    );

    // Dark Reflective Cockpit Windshield Band aligned to sculpted Fuselage step
    let nose_wind = root + Vec3::new(fx * (len * 0.39), diam * 0.22, fz * (len * 0.39));
    batches.push(
        MeshKind::ChamferBox,
        inst(
            make_transform(nose_wind, ac.heading_deg, ac.pitch_deg + 18.0, ac.bank_deg, Vec3::new(diam * 0.62, diam * 0.20, len * 0.06)),
            [0.07, 0.11, 0.18],
            1.0,
            [0.10, 0.25, 0.45],
            0.35,
            0.10,
            0.85,
            0.0,
            false,
        ),
        false,
    );

    // Swept Main Wings
    batches.push(
        MeshKind::SweptWing,
        inst_tex(
            make_transform(root + Vec3::new(0.0, -diam * 0.12, 0.0), ac.heading_deg, ac.pitch_deg, ac.bank_deg, Vec3::new(span, diam * 0.55, len * 0.42)),
            ac.secondary_rgb,
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.30,
            0.48,
            0.0,
            false,
            TEX_ENAMEL,
            [3.0, 2.0],
            0.70,
        ),
        false,
    );

    // Horizontal Tail Stabilizers
    let tail_offset = Vec3::new(-fx * (len * 0.38), diam * 0.22, -fz * (len * 0.38));
    batches.push(
        MeshKind::SweptWing,
        inst(
            make_transform(root + tail_offset, ac.heading_deg, ac.pitch_deg, ac.bank_deg, Vec3::new(span * 0.34, diam * 0.28, len * 0.16)),
            ac.secondary_rgb,
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.32,
            0.45,
            0.0,
            false,
        ),
        false,
    );

    // Vertical Tailfin
    batches.push(
        MeshKind::TailFin,
        inst_tex(
            make_transform(root + tail_offset, ac.heading_deg, ac.pitch_deg, ac.bank_deg, Vec3::new(diam * 0.4, diam * 1.9, len * 0.18)),
            ac.tail_rgb,
            1.0,
            ac.tail_rgb,
            night * 0.32,
            0.32,
            0.35,
            0.0,
            false,
            TEX_ENAMEL,
            [1.0, 1.0],
            0.65,
        ),
        false,
    );

    // Wingtip Nav Lights mounted at the sculpted SweptWing sharklet tips!
    for side in [-1.0f32, 1.0] {
        let tip = root + Vec3::new(rx * (span * 0.50 * side) - fx * (len * 0.11), diam * 0.25, rz * (span * 0.50 * side) - fz * (len * 0.11));
        let nav_col = if side < 0.0 { [1.0, 0.12, 0.12] } else { [0.12, 1.0, 0.32] };
        batches.push(
            MeshKind::Dome,
            inst(
                make_transform(tip, 0.0, 0.0, 0.0, Vec3::new(0.50, 0.45, 0.50)),
                nav_col,
                1.0,
                nav_col,
                1.5 + night * 0.8,
                0.15,
                0.0,
                0.0,
                true,
            ),
            false,
        );
    }

    // Sculpted High-Bypass Turbofan Engine Nacelles (-Z intake spinner -> +Z exhaust) + Landing Gear
    for side in [-1.0f32, 1.0] {
        let ep = root + Vec3::new(rx * (span * 0.22 * side) + fx * (len * 0.03), -diam * 0.42, rz * (span * 0.22 * side) + fz * (len * 0.03));
        batches.push(
            MeshKind::EngineNacelle,
            inst_tex(
                make_transform(ep, ac.heading_deg, ac.pitch_deg, ac.bank_deg, Vec3::new(diam * 0.46, diam * 0.46, len * 0.14)),
                ac.secondary_rgb,
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.24,
                0.76,
                0.0,
                false,
                TEX_ENAMEL,
                [1.0, 1.0],
                0.72,
            ),
            false,
        );
        if ac.gear_down {
            let gp = root + Vec3::new(rx * (span * 0.12 * side), -diam * 0.58, rz * (span * 0.12 * side));
            batches.push(
                MeshKind::Cylinder,
                inst(
                    make_transform(gp, ac.heading_deg, 0.0, 0.0, Vec3::new(0.32, diam * 0.60, 0.32)),
                    [0.72, 0.74, 0.78],
                    1.0,
                    [0.0, 0.0, 0.0],
                    0.0,
                    0.28,
                    0.85,
                    0.0,
                    false,
                ),
                false,
            );
            batches.push(
                MeshKind::Cylinder,
                inst(
                    make_transform(gp + Vec3::new(0.0, -diam * 0.28, 0.0), ac.heading_deg, 0.0, 90.0, Vec3::new(diam * 0.24, diam * 0.18, diam * 0.24)),
                    [0.08, 0.09, 0.10],
                    1.0,
                    [0.0, 0.0, 0.0],
                    0.0,
                    0.85,
                    0.1,
                    0.0,
                    false,
                ),
                false,
            );
        }
    }

    if ac.emergency == EmergencyKind::EngineFire {
        let flame = 0.7 + 0.3 * (time_s * 16.0).sin();
        batches.push(
            MeshKind::Cone,
            inst(
                make_transform(root + Vec3::new(rx * span * 0.22, -diam * 0.35, rz * span * 0.22), ac.heading_deg, -90.0, 0.0, Vec3::new(4.5, 16.0 * flame, 4.5)),
                [1.0, 0.42, 0.08],
                0.85,
                [1.0, 0.45, 0.05],
                2.2,
                0.4,
                0.0,
                0.0,
                true,
            ),
            true,
        );
    }

    if ac.beacon_flash > 0.75 {
        batches.push(
            MeshKind::Box,
            inst(
                make_transform(root + Vec3::new(0.0, diam * 0.65, 0.0), 0.0, 0.0, 0.0, Vec3::new(0.9, 0.9, 0.9)),
                [1.0, 0.15, 0.12],
                1.0,
                [1.0, 0.15, 0.10],
                2.0,
                0.2,
                0.0,
                0.0,
                true,
            ),
            false,
        );
    }
    if ac.landing_lights {
        let nose = root + Vec3::new(fx * (len * 0.48), -0.3, fz * (len * 0.48));
        batches.push(
            MeshKind::Box,
            inst(
                make_transform(nose, 0.0, 0.0, 0.0, Vec3::new(1.4, 1.1, 1.4)),
                [1.0, 0.98, 0.88],
                1.0,
                [1.0, 0.96, 0.82],
                2.2,
                0.2,
                0.0,
                0.0,
                true,
            ),
            false,
        );
        // Volumetric-look landing light beam cone!
        if night > 0.15 {
            batches.push(
                MeshKind::Cone,
                inst(
                    make_transform(nose + Vec3::new(fx * 18.0, -2.5, fz * 18.0), ac.heading_deg, 96.0, 0.0, Vec3::new(7.5, 36.0, 7.5)),
                    [1.0, 0.95, 0.80],
                    0.14 * night,
                    [1.0, 0.95, 0.78],
                    0.45,
                    0.3,
                    0.0,
                    0.0,
                    true,
                ),
                true,
            );
        }
    }
}
