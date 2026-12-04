use crate::data::airports::{AirportDef, LandmarkKind, TerminalStyle};
use crate::render::mesh::{inst, make_transform, InstanceRaw, MeshKind};
use crate::sim::aircraft::{Aircraft, EmergencyKind};
use crate::sim::environment::AmbientKind;
use crate::sim::ground::{GroundVehicleKind, PersonRole};
use crate::sim::tower::LightGunColor;
use crate::sim::Simulation;
use crate::state::story::WeatherType;
use glam::Vec3;

pub struct SceneBatches {
    pub opaque: [Vec<InstanceRaw>; 7],
    pub transparent: [Vec<InstanceRaw>; 7],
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

    // 1. Ground Terrain
    let ground_rgb = if snow {
        [0.82, 0.86, 0.90]
    } else if ap.icao == "KLAS" {
        [0.64, 0.54, 0.40]
    } else {
        [0.24, 0.36, 0.22]
    };
    batches.push(
        MeshKind::Box,
        inst(
            make_transform(Vec3::new(0.0, -0.6, 0.0), 0.0, 0.0, 0.0, Vec3::new(14000.0, 1.0, 14000.0)),
            ground_rgb,
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.95,
            0.0,
            2.0,
            false,
        ),
        false,
    );

    // Apron concrete base around terminals
    for term in ap.terminals {
        batches.push(
            MeshKind::Box,
            inst(
                make_transform(
                    Vec3::new(term.center[0], -0.06, term.center[1]),
                    term.yaw_deg,
                    0.0,
                    0.0,
                    Vec3::new(term.size[0] + 220.0, 0.12, term.size[2] + 220.0),
                ),
                [0.44, 0.45, 0.47],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.85,
                0.0,
                1.0,
                false,
            ),
            false,
        );
    }

    // 2. Runways & Markings & Lights
    for rw in ap.runways {
        // Main asphalt slab
        batches.push(
            MeshKind::Box,
            inst(
                make_transform(
                    Vec3::new(rw.center[0], 0.02, rw.center[1]),
                    rw.heading_deg,
                    0.0,
                    0.0,
                    Vec3::new(rw.width_m, 0.06, rw.length_m),
                ),
                [0.14, 0.15, 0.17],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.78,
                0.05,
                1.0,
                false,
            ),
            false,
        );

        let rad = rw.heading_deg.to_radians();
        let fx = rad.sin();
        let fz = -rad.cos();
        let rx = rad.cos();
        let rz = rad.sin();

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
            // Runway edge lights
            if night > 0.1 || sim.state.weather != WeatherType::Clear {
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
                            1.4,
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

        // Threshold piano keys + PAPI lights at both ends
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
            // PAPI 4-light box beside threshold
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
        }
    }

    // 3. Taxiways & Blue Edge Lights
    for edge in ap.taxi_edges {
        if edge.taxiway.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
            continue; // skip runway spine edges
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
            inst(
                make_transform(Vec3::new(mid_x, -0.02, mid_z), yaw, 0.0, 0.0, Vec3::new(22.0, 0.04, len)),
                [0.24, 0.25, 0.27],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.85,
                0.0,
                1.0,
                false,
            ),
            false,
        );
        // Yellow centerline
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
        if night > 0.2 {
            batches.push(
                MeshKind::Box,
                inst(
                    make_transform(Vec3::new(mid_x + 11.5, 0.25, mid_z), 0.0, 0.0, 0.0, Vec3::new(0.6, 0.45, 0.6)),
                    [0.12, 0.45, 1.0],
                    1.0,
                    [0.12, 0.55, 1.0],
                    1.3,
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

    // 5. Landmarks & Active Surroundings
    push_landmarks(batches, ap, time_s, night);

    // 6. Ambient Surrounding Traffic (Highway cars, Harbor ships, Maglev train)
    for ent in &sim.env.ambient_entities {
        match ent.kind {
            AmbientKind::HighwayCar => {
                batches.push(
                    MeshKind::Box,
                    inst(
                        make_transform(Vec3::from(ent.pos), ent.heading_deg, 0.0, 0.0, Vec3::new(2.2, 1.5, 4.4)),
                        ent.color,
                        1.0,
                        [1.0, 0.95, 0.75],
                        night * 0.85,
                        0.4,
                        0.3,
                        0.0,
                        false,
                    ),
                    false,
                );
            }
            AmbientKind::HarborShip => {
                batches.push(
                    MeshKind::Box,
                    inst(
                        make_transform(Vec3::new(ent.pos[0], 3.5, ent.pos[2]), ent.heading_deg, 0.0, 0.0, Vec3::new(16.0, 7.0, 72.0)),
                        ent.color,
                        1.0,
                        [0.0, 0.0, 0.0],
                        0.0,
                        0.6,
                        0.2,
                        0.0,
                        false,
                    ),
                    false,
                );
                batches.push(
                    MeshKind::Box,
                    inst(
                        make_transform(Vec3::new(ent.pos[0], 10.0, ent.pos[2]), ent.heading_deg, 0.0, 0.0, Vec3::new(10.0, 7.0, 14.0)),
                        [0.95, 0.96, 0.98],
                        1.0,
                        [1.0, 0.9, 0.6],
                        night * 0.7,
                        0.5,
                        0.1,
                        0.0,
                        false,
                    ),
                    false,
                );
            }
            AmbientKind::MaglevTrain => {
                batches.push(
                    MeshKind::Fuselage,
                    inst(
                        make_transform(Vec3::from(ent.pos), ent.heading_deg + 90.0, 0.0, 0.0, Vec3::new(3.8, 3.6, 54.0)),
                        [0.96, 0.97, 0.99],
                        1.0,
                        [0.3, 0.8, 1.0],
                        0.35 + night * 0.7,
                        0.25,
                        0.4,
                        0.0,
                        false,
                    ),
                    false,
                );
            }
        }
    }

    // 7. Control Towers (external structure for all towers)
    for (ti, tw) in ap.towers.iter().enumerate() {
        let is_current = ti == sim.state.current_tower_idx && sim.tower.cutscene != crate::sim::tower::CutsceneKind::TowerShuttle;
        push_tower_structure(batches, tw, is_current, night, time_s);
    }

    // 8. Control Tower Cab Interior (built at active tower's cab_height_m!)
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
            inst(
                make_transform(Vec3::new(cx, 4.6, cz), jb.heading_deg, 0.0, 0.0, Vec3::new(3.2, 2.8, ext_len)),
                [0.78, 0.81, 0.86],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.45,
                0.5,
                0.0,
                false,
            ),
            false,
        );
    }

    // 10. Ground Vehicles & Dropped Suitcases
    for v in &sim.ground.vehicles {
        push_ground_vehicle(batches, v, time_s);
    }

    // Runway FOD dropped bag during disaster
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

    // 12. Aircraft (multi-part 3D models with airline liveries, lights & gear!)
    for ac in &sim.aircraft {
        push_aircraft(batches, ac, time_s, night);
    }

    // 13. Weather Particles (Rain streaks / Snowflakes around player cab)
    if matches!(sim.state.weather, WeatherType::Rain | WeatherType::Thunderstorm | WeatherType::Snow) {
        let (cam_pos, _, _) = sim.tower.camera_world_pose(ap, sim.state.current_tower_idx);
        let is_snow = sim.state.weather == WeatherType::Snow;
        let count = if is_snow { 110 } else { 150 };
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
    let pmode = 3.0; // lit terminal windows at night!
    batches.push(
        MeshKind::Box,
        inst(
            make_transform(pos, term.yaw_deg, 0.0, 0.0, Vec3::from(term.size)),
            term.color,
            1.0,
            [0.9, 0.92, 0.98],
            night * 0.15,
            0.45,
            0.25,
            pmode,
            false,
        ),
        false,
    );

    match term.style {
        TerminalStyle::TentPeaks => {
            // Iconic Denver Jeppesen white fiberglass roof peaks!
            for i in -3..=3 {
                let px = term.center[0] + i as f32 * 36.0;
                batches.push(
                    MeshKind::Cone,
                    inst(
                        make_transform(Vec3::new(px, term.size[1] + 15.0, term.center[1]), 0.0, 0.0, 0.0, Vec3::new(42.0, 32.0, 68.0)),
                        [0.97, 0.97, 0.99],
                        1.0,
                        [0.9, 0.94, 1.0],
                        night * 0.45,
                        0.4,
                        0.0,
                        0.0,
                        false,
                    ),
                    false,
                );
            }
        }
        TerminalStyle::ThemeBuilding => {
            // LAX Space-Age Theme Building arches & saucer dome
            batches.push(
                MeshKind::Dome,
                inst(
                    make_transform(Vec3::new(term.center[0], 26.0, term.center[1]), 0.0, 0.0, 0.0, Vec3::new(48.0, 22.0, 48.0)),
                    [0.95, 0.96, 0.98],
                    1.0,
                    [0.2, 0.7, 1.0],
                    0.35 + night * 0.85,
                    0.25,
                    0.4,
                    0.0,
                    false,
                ),
                false,
            );
        }
        TerminalStyle::SaarinenSwoop | TerminalStyle::TwaWing | TerminalStyle::Lotus => {
            batches.push(
                MeshKind::SweptWing,
                inst(
                    make_transform(Vec3::new(term.center[0], term.size[1] + 6.0, term.center[1]), term.yaw_deg, 0.0, 0.0, Vec3::new(term.size[0] * 1.1, 14.0, term.size[2] * 1.15)),
                    [0.96, 0.96, 0.97],
                    1.0,
                    [1.0, 0.9, 0.7],
                    night * 0.3,
                    0.3,
                    0.2,
                    0.0,
                    false,
                ),
                false,
            );
        }
        TerminalStyle::DragonCurve => {
            // Beijing T3 crimson & gold roof ridge
            batches.push(
                MeshKind::Box,
                inst(
                    make_transform(Vec3::new(term.center[0], term.size[1] + 5.0, term.center[1]), term.yaw_deg, 0.0, 0.0, Vec3::new(term.size[0] * 0.9, 7.0, term.size[2] * 1.04)),
                    [0.88, 0.66, 0.18],
                    1.0,
                    [0.9, 0.6, 0.1],
                    night * 0.4,
                    0.3,
                    0.5,
                    0.0,
                    false,
                ),
                false,
            );
        }
        _ => {}
    }
}

fn push_landmarks(batches: &mut SceneBatches, ap: &AirportDef, time_s: f32, night: f32) {
    for lm in ap.landmarks {
        match lm.kind {
            LandmarkKind::WaterBay => {
                batches.push(
                    MeshKind::Box,
                    inst(
                        make_transform(Vec3::new(lm.center[0], -0.45, lm.center[1]), lm.yaw_deg, 0.0, 0.0, Vec3::new(lm.size[0], 0.4, lm.size[2])),
                        [0.08, 0.28, 0.48],
                        1.0,
                        [0.0, 0.0, 0.0],
                        0.0,
                        0.15,
                        0.3,
                        4.0,
                        false,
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
                        MeshKind::Cone,
                        inst(
                            make_transform(Vec3::new(px, h * 0.5 - 5.0, pz), lm.yaw_deg, 0.0, 0.0, Vec3::new(900.0, h, 900.0)),
                            if is_alps { [0.85, 0.88, 0.94] } else { [0.36, 0.40, 0.34] },
                            1.0,
                            [0.0, 0.0, 0.0],
                            0.0,
                            0.9,
                            0.0,
                            2.0,
                            false,
                        ),
                        false,
                    );
                }
            }
            LandmarkKind::Highway => {
                batches.push(
                    MeshKind::Box,
                    inst(
                        make_transform(Vec3::new(lm.center[0], 0.05, lm.center[1]), lm.yaw_deg + 90.0, 0.0, 0.0, Vec3::new(lm.size[2], 0.15, lm.size[0])),
                        [0.18, 0.19, 0.21],
                        1.0,
                        [0.0, 0.0, 0.0],
                        0.0,
                        0.8,
                        0.0,
                        1.0,
                        false,
                    ),
                    false,
                );
            }
            LandmarkKind::CitySkyline | LandmarkKind::CanaryWharf => {
                for ix in -3i32..=3 {
                    for iz in -1i32..=1 {
                        let bx = lm.center[0] + ix as f32 * 130.0;
                        let bz = lm.center[1] + iz as f32 * 140.0;
                        let bh = lm.size[1] * (0.45 + (((ix * 17 + iz * 31).abs() % 7) as f32) * 0.11);
                        batches.push(
                            MeshKind::Box,
                            inst(
                                make_transform(Vec3::new(bx, bh * 0.5, bz), 0.0, 0.0, 0.0, Vec3::new(56.0, bh, 56.0)),
                                [0.38, 0.44, 0.52],
                                1.0,
                                [0.8, 0.85, 1.0],
                                night * 0.2,
                                0.35,
                                0.4,
                                3.0,
                                false,
                            ),
                            false,
                        );
                    }
                }
            }
            LandmarkKind::KowloonActiveApartments => {
                // Active Kowloon Tong high-rises framing Kai Tak Runway 13 approach!
                for ix in -3i32..=3 {
                    for iz in -2i32..=2 {
                        let bx = lm.center[0] + ix as f32 * 145.0;
                        let bz = lm.center[1] + iz as f32 * 155.0;
                        let bh = 68.0 + (((ix * 13 + iz * 29).abs() % 6) as f32) * 14.0;
                        batches.push(
                            MeshKind::Box,
                            inst(
                                make_transform(Vec3::new(bx, bh * 0.5, bz), lm.yaw_deg, 0.0, 0.0, Vec3::new(48.0, bh, 48.0)),
                                [0.52, 0.50, 0.46],
                                1.0,
                                [1.0, 0.85, 0.55],
                                0.2 + night * 0.75,
                                0.65,
                                0.1,
                                3.0,
                                false,
                            ),
                            false,
                        );
                        // Rooftop neon/laundry/antenna sign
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
                // Iconic red-and-white Checkerboard Hill marker for Kai Tak!
                batches.push(
                    MeshKind::Cone,
                    inst(
                        make_transform(Vec3::new(lm.center[0], 45.0, lm.center[1]), lm.yaw_deg, 0.0, 0.0, Vec3::new(260.0, 110.0, 260.0)),
                        [0.24, 0.38, 0.22],
                        1.0,
                        [0.0, 0.0, 0.0],
                        0.0,
                        0.9,
                        0.0,
                        2.0,
                        false,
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
                    inst(
                        make_transform(Vec3::new(lm.center[0], 6.5, lm.center[1]), lm.yaw_deg + 90.0, 0.0, 0.0, Vec3::new(10.0, 2.2, lm.size[0])),
                        [0.72, 0.74, 0.78],
                        1.0,
                        [0.0, 0.0, 0.0],
                        0.0,
                        0.5,
                        0.3,
                        0.0,
                        false,
                    ),
                    false,
                );
            }
            LandmarkKind::TempelhofPark => {
                // Green park lawn strips alongside the abandoned Tempelhof runways!
                batches.push(
                    MeshKind::Box,
                    inst(
                        make_transform(Vec3::new(lm.center[0], -0.08, lm.center[1]), 0.0, 0.0, 0.0, Vec3::new(lm.size[0], 0.1, lm.size[2])),
                        [0.22, 0.48, 0.20],
                        1.0,
                        [0.0, 0.0, 0.0],
                        0.0,
                        0.9,
                        0.0,
                        2.0,
                        false,
                    ),
                    false,
                );
            }
            _ => {}
        }
    }
}

fn push_tower_structure(batches: &mut SceneBatches, tw: &crate::data::airports::TowerDef, is_current: bool, night: f32, time_s: f32) {
    let shaft_h = tw.cab_height_m - 2.0;
    // Tower concrete/steel shaft
    batches.push(
        MeshKind::Cylinder,
        inst(
            make_transform(Vec3::new(tw.pos[0], shaft_h * 0.5, tw.pos[2]), 0.0, 0.0, 0.0, Vec3::new(tw.cab_radius_m * 0.72, shaft_h, tw.cab_radius_m * 0.72)),
            [0.80, 0.82, 0.85],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.65,
            0.15,
            0.0,
            false,
        ),
        false,
    );
    // Cab base collar
    batches.push(
        MeshKind::Cylinder,
        inst(
            make_transform(Vec3::new(tw.pos[0], tw.cab_height_m - 0.6, tw.pos[2]), 0.0, 0.0, 0.0, Vec3::new(tw.cab_radius_m * 1.9, 1.2, tw.cab_radius_m * 1.9)),
            [0.32, 0.35, 0.40],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.4,
            0.4,
            0.0,
            false,
        ),
        false,
    );
    // Roof & rotating ASR radar dish
    batches.push(
        MeshKind::Cylinder,
        inst(
            make_transform(Vec3::new(tw.pos[0], tw.cab_height_m + 3.8, tw.pos[2]), 0.0, 0.0, 0.0, Vec3::new(tw.cab_radius_m * 2.15, 0.9, tw.cab_radius_m * 2.15)),
            [0.74, 0.77, 0.82],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.45,
            0.35,
            0.0,
            false,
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
    // Red obstruction beacon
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

    // If not currently inside this tower, draw solid exterior cab glass shell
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
    // Cab floor carpet
    batches.push(
        MeshKind::Cylinder,
        inst(
            make_transform(origin + Vec3::new(0.0, -0.05, 0.0), 0.0, 0.0, 0.0, Vec3::new(r * 1.9, 0.12, r * 1.9)),
            [0.20, 0.23, 0.27],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.85,
            0.0,
            0.0,
            false,
        ),
        false,
    );

    // 10 Panoramic Window Mullions + Tinted Glass Panels
    let segs = 10;
    for i in 0..segs {
        let ang = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let mx = ang.sin() * (r * 0.95);
        let mz = -ang.cos() * (r * 0.95);
        batches.push(
            MeshKind::Box,
            inst(
                make_transform(origin + Vec3::new(mx, 1.75, mz), ang.to_degrees(), 0.0, 0.0, Vec3::new(0.16, 3.6, 0.16)),
                [0.24, 0.27, 0.31],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.4,
                0.6,
                0.0,
                false,
            ),
            false,
        );
        let mid_ang = ((i as f32 + 0.5) / segs as f32) * std::f32::consts::TAU;
        let gx = mid_ang.sin() * (r * 0.96);
        let gz = -mid_ang.cos() * (r * 0.96);
        let panel_w = (r * 0.96) * 2.0 * (std::f32::consts::PI / segs as f32).sin();
        batches.push(
            MeshKind::Box,
            inst(
                make_transform(origin + Vec3::new(gx, 1.85, gz), mid_ang.to_degrees(), -12.0, 0.0, Vec3::new(panel_w, 3.3, 0.04)),
                [0.45, 0.72, 0.88],
                0.14 + sim.tower.blinds_tint,
                [0.0, 0.0, 0.0],
                0.0,
                0.08,
                0.4,
                0.0,
                true,
            ),
            true,
        );
    }

    // Main ATC Radar Console Desk (front arc)
    batches.push(
        MeshKind::Box,
        inst(
            make_transform(origin + Vec3::new(0.0, 0.52, -4.4), 0.0, 0.0, 0.0, Vec3::new(7.4, 0.85, 1.15)),
            [0.34, 0.36, 0.40],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.55,
            0.25,
            0.0,
            false,
        ),
        false,
    );
    // Glowing Yosemite ATC Computer Monitor (left, center, right)
    for mx in [-2.0, 0.0, 2.0] {
        batches.push(
            MeshKind::Box,
            inst(
                make_transform(origin + Vec3::new(mx, 1.24, -4.55), mx * -6.0, -8.0, 0.0, Vec3::new(1.15, 0.68, 0.08)),
                [0.14, 0.16, 0.18],
                1.0,
                [0.06, 0.58, 0.34],
                if mx == 0.0 { 0.95 } else { 0.75 },
                0.2,
                0.6,
                0.0,
                false,
            ),
            false,
        );
    }

    // Swiveling Office Chair
    let chair_yaw = if sim.tower.seated_in_chair { sim.tower.yaw_deg + sim.tower.chair_spin_deg } else { 0.0 };
    batches.push(
        MeshKind::Box,
        inst(
            make_transform(origin + Vec3::new(0.0, 0.48, -3.1), chair_yaw, 0.0, 0.0, Vec3::new(0.65, 0.12, 0.65)),
            [0.14, 0.15, 0.18],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.6,
            0.1,
            0.0,
            false,
        ),
        false,
    );
    batches.push(
        MeshKind::Box,
        inst(
            make_transform(origin + Vec3::new(0.0, 0.92, -2.8), chair_yaw, 0.0, 0.0, Vec3::new(0.58, 0.85, 0.12)),
            [0.14, 0.15, 0.18],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.6,
            0.1,
            0.0,
            false,
        ),
        false,
    );

    // Coffee Counter, Espresso Machine & Pink Donut Box!
    batches.push(
        MeshKind::Box,
        inst(
            make_transform(origin + Vec3::new(-3.8, 0.52, 2.3), 0.0, 0.0, 0.0, Vec3::new(2.2, 0.95, 0.9)),
            [0.45, 0.32, 0.22],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.65,
            0.0,
            0.0,
            false,
        ),
        false,
    );
    let brew_glow = if sim.tower.coffee_brewing_s > 0.0 { 1.4 } else { 0.2 };
    batches.push(
        MeshKind::Box,
        inst(
            make_transform(origin + Vec3::new(-4.2, 1.25, 2.2), 0.0, 0.0, 0.0, Vec3::new(0.55, 0.62, 0.48)),
            [0.72, 0.74, 0.78],
            1.0,
            [1.0, 0.42, 0.08],
            brew_glow,
            0.25,
            0.85,
            0.0,
            false,
        ),
        false,
    );
    // Pink Donut Box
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
        inst(
            make_transform(origin + Vec3::new(-0.55 - slide, 1.25, 5.2), 0.0, 0.0, 0.0, Vec3::new(0.95, 2.4, 0.14)),
            [0.64, 0.68, 0.74],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.3,
            0.8,
            0.0,
            false,
        ),
        false,
    );
    batches.push(
        MeshKind::Box,
        inst(
            make_transform(origin + Vec3::new(0.55 + slide, 1.25, 5.2), 0.0, 0.0, 0.0, Vec3::new(0.95, 2.4, 0.14)),
            [0.64, 0.68, 0.74],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.3,
            0.8,
            0.0,
            false,
        ),
        false,
    );

    // Binoculars, Light Gun, Potted Fern, Sticky Notes, Alarm Box, Paper Airplane
    batches.push(
        MeshKind::Cylinder,
        inst(
            make_transform(origin + Vec3::new(2.6, 1.28, -4.2), 0.0, 82.0, 0.0, Vec3::new(0.28, 0.46, 0.28)),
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
            make_transform(origin + Vec3::new(-2.4, 1.22, -4.1), 0.0, 85.0, 0.0, Vec3::new(0.24, 0.55, 0.24)),
            [0.24, 0.25, 0.28],
            1.0,
            lg_col,
            if sim.tower.light_gun_flash_s > 0.0 { 2.2 } else { 0.25 },
            0.3,
            0.7,
            0.0,
            false,
        ),
        false,
    );
    // Desk Fern
    batches.push(
        MeshKind::Cone,
        inst(
            make_transform(origin + Vec3::new(-1.4, 1.22, -4.2), 0.0, 0.0, 0.0, Vec3::new(0.45, 0.55, 0.45)),
            [0.16, 0.58, 0.22],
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
    // Emergency Alarm Box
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
    // Paper Airplane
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

    // 3D Colleagues working inside the cab!
    for col in &sim.tower.colleagues {
        let cp = origin + Vec3::from(col.local_pos);
        batches.push(
            MeshKind::Cylinder,
            inst(
                make_transform(cp + Vec3::new(0.0, 0.85, 0.0), col.yaw_deg, 0.0, 0.0, Vec3::new(0.55, 1.35, 0.42)),
                col.shirt_rgb,
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.75,
                0.0,
                0.0,
                false,
            ),
            false,
        );
        batches.push(
            MeshKind::Dome,
            inst(
                make_transform(cp + Vec3::new(0.0, 1.72, 0.0), col.yaw_deg, 0.0, 0.0, Vec3::new(0.42, 0.46, 0.42)),
                [0.86, 0.72, 0.62],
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

    batches.push(
        MeshKind::Box,
        inst(
            make_transform(pos + Vec3::new(0.0, size.y * 0.5, 0.0), v.heading_deg, 0.0, 0.0, size),
            col,
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.45,
            0.25,
            0.0,
            false,
        ),
        false,
    );

    if v.kind == GroundVehicleKind::FuelTruck {
        batches.push(
            MeshKind::Cylinder,
            inst(
                make_transform(pos + Vec3::new(0.0, 2.2, 0.0), v.heading_deg, 90.0, 0.0, Vec3::new(2.4, 6.2, 2.4)),
                [0.86, 0.88, 0.90],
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
    }

    // Animated lifting platform / boom (CargoLoader, StairTruck, DeIceTruck)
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

    // De-icing glycol spray mist!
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

    // Baggage carts trailing behind BaggageTractor + dropped suitcase!
    if v.kind == GroundVehicleKind::BaggageTractor {
        let rad = v.heading_deg.to_radians();
        for c in 1..=2 {
            let cx = v.pos[0] - rad.sin() * (c as f32 * 4.2);
            let cz = v.pos[2] + rad.cos() * (c as f32 * 4.2);
            batches.push(
                MeshKind::Box,
                inst(
                    make_transform(Vec3::new(cx, 0.7, cz), v.heading_deg, 0.0, 0.0, Vec3::new(1.7, 1.1, 2.6)),
                    [0.72, 0.75, 0.78],
                    1.0,
                    [0.0, 0.0, 0.0],
                    0.0,
                    0.5,
                    0.2,
                    0.0,
                    false,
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

    // Flashing beacons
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

    // Fuselage
    batches.push(
        MeshKind::Fuselage,
        inst(
            make_transform(root, ac.heading_deg, ac.pitch_deg, ac.bank_deg, Vec3::new(diam, diam, len)),
            ac.primary_rgb,
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.28,
            0.45,
            0.0,
            false,
        ),
        false,
    );

    // Swept Wings
    batches.push(
        MeshKind::SweptWing,
        inst(
            make_transform(root + Vec3::new(0.0, -diam * 0.12, 0.0), ac.heading_deg, ac.pitch_deg, ac.bank_deg, Vec3::new(span, diam * 0.55, len * 0.42)),
            ac.secondary_rgb,
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.35,
            0.4,
            0.0,
            false,
        ),
        false,
    );

    // Tailfin
    let rad = ac.heading_deg.to_radians();
    let tail_offset = Vec3::new(-rad.sin() * (len * 0.38), diam * 0.25, rad.cos() * (len * 0.38));
    batches.push(
        MeshKind::TailFin,
        inst(
            make_transform(root + tail_offset, ac.heading_deg, ac.pitch_deg, ac.bank_deg, Vec3::new(diam * 0.4, diam * 1.9, len * 0.18)),
            ac.tail_rgb,
            1.0,
            ac.tail_rgb,
            night * 0.28,
            0.35,
            0.3,
            0.0,
            false,
        ),
        false,
    );

    // Underwing Jet Engines
    let rx = rad.cos();
    let rz = rad.sin();
    for side in [-1.0f32, 1.0] {
        let ep = root + Vec3::new(rx * (span * 0.22 * side), -diam * 0.42, rz * (span * 0.22 * side));
        batches.push(
            MeshKind::Cylinder,
            inst(
                make_transform(ep, ac.heading_deg, ac.pitch_deg + 90.0, ac.bank_deg, Vec3::new(diam * 0.42, len * 0.12, diam * 0.42)),
                ac.secondary_rgb,
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.3,
                0.65,
                0.0,
                false,
            ),
            false,
        );
    }

    // Engine Fire emergency smoke/flame!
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

    // Strobe / Beacon Lights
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
        let nose = root + Vec3::new(rad.sin() * (len * 0.48), -0.3, -rad.cos() * (len * 0.48));
        batches.push(
            MeshKind::Box,
            inst(
                make_transform(nose, 0.0, 0.0, 0.0, Vec3::new(1.4, 1.1, 1.4)),
                [1.0, 0.98, 0.88],
                1.0,
                [1.0, 0.96, 0.82],
                2.0,
                0.2,
                0.0,
                0.0,
                true,
            ),
            false,
        );
    }
}
