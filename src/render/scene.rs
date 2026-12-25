use crate::data::airports::{AirportDef, LandmarkKind, TerminalStyle};
use crate::render::mesh::{inst, inst_tex, make_transform, InstanceRaw, MeshKind};
use crate::sim::aircraft::{Aircraft, EmergencyKind};
use crate::sim::environment::AmbientKind;
use crate::sim::ground::{GroundVehicleKind, PersonRole};
use crate::sim::tower::LightGunColor;
use crate::sim::Simulation;
use crate::state::story::WeatherType;
use glam::{Mat4, Vec3};

#[path = "airlights.rs"]
pub mod airlights;
#[path = "dress.rs"]
pub mod dress;
#[path = "interior.rs"]
pub mod interior;
#[path = "walkmap.rs"]
pub mod walkmap;

pub use crate::sim::tower::{balcony_glass_r, balcony_outer_r, BALCONY_DOOR_DEG};
/// Height of the balcony railing above the grating.
pub const BALCONY_RAIL_H: f32 = 1.1;

// Texture array layers (match src/render/textures.rs)
pub(crate) const TEX_ASPHALT: u32 = 0;
pub(crate) const TEX_TERRAIN: u32 = 1;
pub(crate) const TEX_CONCRETE: u32 = 2;
pub(crate) const TEX_WINDOWS: u32 = 3;
pub(crate) const TEX_WOOD: u32 = 4;
pub(crate) const TEX_FUSELAGE: u32 = 5;
pub(crate) const TEX_WATER: u32 = 6;
pub(crate) const TEX_ENAMEL: u32 = 7;
pub(crate) const TEX_ATC_SCREEN: u32 = 8;
pub(crate) const TEX_HOUSE_ROOF: u32 = 9;
pub(crate) const TEX_TERRAZZO: u32 = 18;
pub(crate) const TEX_PLASTER: u32 = 19;
pub(crate) const TEX_ACOUSTIC: u32 = 20;
pub(crate) const TEX_GRATING: u32 = 21;
pub(crate) const TEX_LIVE_SCREEN: u32 = 22;

pub struct SceneBatches {
    pub opaque: Vec<Vec<InstanceRaw>>,
    pub transparent: Vec<Vec<InstanceRaw>>,
    /// When true, `push` drops instances (used to skip procedural stand-ins that real-world geometry replaces).
    pub suppress: bool,
}

impl SceneBatches {
    pub fn new() -> Self {
        Self {
            opaque: vec![Vec::new(); crate::render::models::total_kinds()],
            transparent: vec![Vec::new(); crate::render::models::total_kinds()],
            suppress: false,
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

    /// Push by raw mesh index (authored-model parts live after the built-in kinds).
    #[inline]
    pub(crate) fn push_idx(&mut self, idx: usize, item: InstanceRaw, trans: bool) {
        if self.suppress {
            return;
        }
        if trans {
            self.transparent[idx].push(item);
        } else {
            self.opaque[idx].push(item);
        }
    }

    #[inline]
    pub(crate) fn push(&mut self, kind: MeshKind, item: InstanceRaw, trans: bool) {
        if self.suppress {
            return;
        }
        let idx = kind as usize;
        if trans {
            self.transparent[idx].push(item);
        } else {
            self.opaque[idx].push(item);
        }
    }
}

/// Profiler section mark (`DFL_PROFILE`, see `profiler.rs`); nothing on the web.
macro_rules! sec {
    ($l:expr) => {
        #[cfg(not(target_arch = "wasm32"))]
        crate::render::profiler::section($l);
    };
}

pub fn build_scene(sim: &Simulation, batches: &mut SceneBatches, time_s: f32) {
    #[cfg(not(target_arch = "wasm32"))]
    crate::render::profiler::section_start();
    batches.clear();
    {
        // authored-model triangle statistics of the previous frame (DFL_DBG=1)
        let (full, lod, skipped) = crate::render::models::take_tri_stats();
        if std::env::var("DFL_DBG").is_ok() && (full + lod) > 0 {
            eprintln!("models: {full} tris full-detail, {lod} tris LOD, {skipped} tris skipped by LOD/detail cull");
        }
    }
    crate::render::crew::begin_frame(sim);
    airlights::begin_frame(sim, sim.env.night_factor, time_s);
    let ap = sim.current_airport();
    let night = sim.env.night_factor;
    let snow = sim.state.weather == WeatherType::Snow;
    // Airports with baked real-world data replace the procedural terrain, pads, taxiways, terminals & landmarks
    let real = crate::data::real::has_geo(ap.icao);
    batches.suppress = real;

    sec!("begin");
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
    let has_water_bay = ap.landmarks.iter().any(|l| l.kind == LandmarkKind::WaterBay);
    let hills_radius = if has_water_bay { 8400.0 } else { 6600.0 };
    batches.push(
        MeshKind::TerrainHills,
        inst_tex(
            make_transform(Vec3::new(0.0, -1.5, 0.0), 18.0, 0.0, 0.0, Vec3::new(hills_radius, hill_height, hills_radius)),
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

    batches.suppress = false;
    sec!("terrain");
    // 2. Textured Runways, Reclaimed Peninsula Embankment Pads, Markings, Edge Lights & Rabbit-Strobe Lights
    for rw in ap.runways {
        // Concrete seawall / shoulder pad around runways (clean riprap embankment at bay airports)
        let rw_pad_rgb = if snow {
            [0.82, 0.86, 0.92]
        } else if has_water_bay {
            [0.34, 0.35, 0.37]
        } else {
            [0.28, 0.34, 0.24]
        };
        batches.suppress = real;
        batches.push(
            MeshKind::Box,
            inst_tex(
                make_transform(
                    Vec3::new(rw.center[0], -0.055, rw.center[1]),
                    rw.heading_deg,
                    0.0,
                    0.0,
                    Vec3::new(rw.width_m + 115.0, 0.05, rw.length_m + 180.0),
                ),
                rw_pad_rgb,
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.90,
                0.0,
                1.2,
                false,
                if has_water_bay && !snow { TEX_CONCRETE } else { TEX_TERRAIN },
                [6.0, (rw.length_m / 90.0).max(6.0)],
                0.85,
            ),
            false,
        );
        batches.suppress = false;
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
            let always_lit = night > 0.02 || sim.env.sun_dir[1] < 0.45 || sim.state.weather != WeatherType::Clear;
            // airports with baked real data get their airfield lighting from airlights.rs (true-size fixtures)
            if always_lit && !real {
                for side in [-1.0f32, 1.0] {
                    let ex = cx + rx * (rw.width_m * 0.52 * side);
                    let ez = cz + rz * (rw.width_m * 0.52 * side);
                    batches.push(
                        MeshKind::Box,
                        inst(
                            make_transform(Vec3::new(ex, 0.35, ez), 0.0, 0.0, 0.0, Vec3::new(0.85, 0.65, 0.85)),
                            [1.0, 0.96, 0.82],
                            1.0,
                            [1.0, 0.92, 0.68],
                            2.4,
                            0.25,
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
                        make_transform(Vec3::new(px, 0.6, pz), 0.0, 0.0, 0.0, Vec3::new(1.65, 0.95, 1.65)),
                        col,
                        1.0,
                        col,
                        2.8,
                        0.15,
                        0.0,
                        0.0,
                        true,
                    ),
                    false,
                );
            }
            // Green threshold edge light bar + twin white Aiming Point blocks + weathered rubber Tire-Skid Touchdown Zone
            let thr_dist = end_sign * (rw.length_m * 0.5 - 4.0);
            for side in [-1.0_f32, 1.0] {
                let gx = rw.center[0] + fx * thr_dist + rx * (side * rw.width_m * 0.34);
                let gz = rw.center[1] + fz * thr_dist + rz * (side * rw.width_m * 0.34);
                batches.push(
                    MeshKind::Box,
                    inst(
                        make_transform(Vec3::new(gx, 0.32, gz), rw.heading_deg, 0.0, 0.0, Vec3::new(10.0, 0.45, 0.7)),
                        [0.14, 1.0, 0.36],
                        1.0,
                        [0.14, 1.0, 0.36],
                        2.6,
                        0.15,
                        0.0,
                        0.0,
                        true,
                    ),
                    false,
                );
                // Twin white aiming point markers (1000ft mark) + rubber tire skid zone
                let aim_d = end_sign * (rw.length_m * 0.5 - 295.0).max(rw.length_m * 0.18);
                let ax = rw.center[0] + fx * aim_d + rx * (side * rw.width_m * 0.24);
                let az = rw.center[1] + fz * aim_d + rz * (side * rw.width_m * 0.24);
                batches.push(
                    MeshKind::Box,
                    inst(
                        make_transform(Vec3::new(ax, 0.075, az), rw.heading_deg, 0.0, 0.0, Vec3::new(5.8, 0.025, 42.0)),
                        [0.94, 0.95, 0.96],
                        1.0,
                        [0.8, 0.8, 0.8],
                        night * 0.3,
                        0.6,
                        0.0,
                        0.0,
                        false,
                    ),
                    false,
                );
                let skid_d = end_sign * (rw.length_m * 0.5 - 245.0).max(rw.length_m * 0.14);
                let sx = rw.center[0] + fx * skid_d + rx * (side * 3.8);
                let sz = rw.center[1] + fz * skid_d + rz * (side * 3.8);
                batches.push(
                    MeshKind::Box,
                    inst(
                        make_transform(Vec3::new(sx, 0.068, sz), rw.heading_deg, 0.0, 0.0, Vec3::new(5.2, 0.02, 165.0)),
                        [0.06, 0.06, 0.07],
                        0.55,
                        [0.0, 0.0, 0.0],
                        0.0,
                        0.45,
                        0.0,
                        0.0,
                        false,
                    ),
                    true,
                );
            }
            // ALSF-2 Approach Lead-In Piers, Horizontal Decision Crossbar & Animated Rabbit-Strobe Sequence
            if end_sign < 0.0 {
                let active_rabbit = ((time_s * 12.0) as usize) % 7;
                for r_idx in 0..7 {
                    let dist_back = rw.length_m * 0.5 + 65.0 + (6 - r_idx) as f32 * 52.0;
                    let ax = rw.center[0] - fx * dist_back;
                    let az = rw.center[1] - fz * dist_back;
                    let is_flash = r_idx == active_rabbit;
                    let bar_w = if r_idx == 2 { 16.0 } else { 6.8 };
                    // Concrete pier stanchion
                    batches.push(
                        MeshKind::Box,
                        inst(
                            make_transform(Vec3::new(ax, 0.55, az), rw.heading_deg, 0.0, 0.0, Vec3::new(1.1, 1.1, 1.1)),
                            [0.42, 0.44, 0.48],
                            1.0,
                            [0.0, 0.0, 0.0],
                            0.0,
                            0.80,
                            0.05,
                            0.0,
                            false,
                        ),
                        false,
                    );
                    // Horizontal illuminated light bar
                    batches.push(
                        MeshKind::Box,
                        inst(
                            make_transform(Vec3::new(ax, 1.25, az), rw.heading_deg, 0.0, 0.0, Vec3::new(bar_w, 0.45, 0.85)),
                            [0.96, 0.98, 1.0],
                            1.0,
                            [0.94, 0.97, 1.0],
                            if is_flash { 8.5 } else { 1.4 + night * 1.2 },
                            0.18,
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

    sec!("runways");
    // 3. Textured Taxiways & Blue Edge Lights (procedural airports only: with real data every instance here would be
    // suppressed, so skip the loop and its node look-ups)
    batches.suppress = real;
    for edge in ap.taxi_edges.iter().filter(|_| !real) {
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
        let num_blue = ((len / 75.0).floor() as i32).clamp(1, 5);
        let nx = -dz / len;
        let nz = dx / len;
        for bi in 0..num_blue {
            let t = (bi as f32 + 0.5) / num_blue as f32;
            let bx = a.pos[0] + dx * t;
            let bz = a.pos[1] + dz * t;
            for side in [-1.0_f32, 1.0] {
                let sx = bx + nx * (11.2 * side);
                let sz = bz + nz * (11.2 * side);
                batches.push(
                    MeshKind::Dome,
                    inst(
                        make_transform(Vec3::new(sx, 0.28, sz), 0.0, 0.0, 0.0, Vec3::new(0.45, 0.45, 0.45)),
                        [0.12, 0.54, 1.0],
                        1.0,
                        [0.14, 0.64, 1.0],
                        2.2 + night * 2.6,
                        0.15,
                        0.0,
                        0.0,
                        true,
                    ),
                    false,
                );
            }
        }
    }

    batches.suppress = false;
    // 3b. Hold-Short Runway Guard Wig-Wag Lights, Signage & Airfield Windsock
    let wigwag_a = ((time_s * 3.4).sin() > 0.0) as u8 as f32;
    let wigwag_b = 1.0 - wigwag_a;
    for n in ap.taxi_nodes {
        if n.kind == crate::data::airports::TaxiNodeKind::HoldShort {
            // Yellow/black illuminated taxiway guidance sign & alternating amber wig-wag guard pair
            batches.push(
                MeshKind::ChamferBox,
                inst(
                    make_transform(Vec3::new(n.pos[0] + 13.0, 1.0, n.pos[1]), 0.0, 0.0, 0.0, Vec3::new(3.6, 1.3, 0.6)),
                    [0.95, 0.16, 0.12],
                    1.0,
                    [1.0, 0.22, 0.14],
                    1.4,
                    0.25,
                    0.0,
                    0.0,
                    true,
                ),
                false,
            );
            for (wi, glow) in [(0.0_f32, wigwag_a), (1.0_f32, wigwag_b)] {
                batches.push(
                    MeshKind::Dome,
                    inst(
                        make_transform(Vec3::new(n.pos[0] + 11.5 + wi * 1.4, 0.9, n.pos[1] - 1.5), 0.0, 0.0, 0.0, Vec3::new(0.65, 0.65, 0.65)),
                        [1.0, 0.68, 0.12],
                        1.0,
                        [1.0, 0.68, 0.12],
                        3.2 * glow,
                        0.15,
                        0.0,
                        0.0,
                        true,
                    ),
                    false,
                );
            }
        }
    }
    if let Some(rw0) = ap.runways.first() {
        let rad0 = rw0.heading_deg.to_radians();
        let ws_x = rw0.center[0] + rad0.cos() * (rw0.width_m + 55.0);
        let ws_z = rw0.center[1] + rad0.sin() * (rw0.width_m + 55.0);
        batches.push(
            MeshKind::Cylinder,
            inst(
                make_transform(Vec3::new(ws_x, 4.5, ws_z), 0.0, 0.0, 0.0, Vec3::new(0.28, 9.0, 0.28)),
                [0.92, 0.93, 0.95],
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
        batches.push(
            MeshKind::Cone,
            inst(
                make_transform(Vec3::new(ws_x + 1.8, 8.6, ws_z), sim.state.wind_dir_deg as f32, 76.0, 0.0, Vec3::new(1.1, 4.2, 1.1)),
                [0.96, 0.32, 0.10],
                1.0,
                [1.0, 0.45, 0.15],
                0.45,
                0.65,
                0.0,
                0.0,
                false,
            ),
            false,
        );
    }

    sec!("taxiways_signs");
    // 4. Terminals & Famous Architectural Silhouettes + Populated Gate Aircraft Fleets & Jetbridges
    batches.suppress = real;
    for term in ap.terminals {
        push_terminal(batches, term, night);
    }
    sec!("terminals");
    batches.suppress = false;
    if real {
        push_gate_fleet(batches, ap, sim, night, time_s);
    } else {
        push_populated_terminal_fleet(batches, ap, &sim.aircraft, night, time_s);
    }
    sec!("gate_fleet");
    batches.suppress = real;

    // 4b. Dense Real-World Airport Infrastructure (Hangars, Fuel Tank Farm, ASR-9 Radar, Parking Garage, ULD Yards, Floodlight Masts)
    push_airport_infrastructure(batches, ap, night, snow, time_s);
    sec!("infrastructure");

    // 5. Landmarks, Iconic 3D Airport Signatures (all 28 airports), Forests & Surroundings
    push_landmarks(batches, ap, time_s, night, snow);
    crate::render::iconic::push_airport_iconic_landmarks(batches, ap, night, snow, time_s);
    push_pine_forests(batches, ap, snow);
    batches.suppress = false;
    sec!("landmarks_forests");
    crate::render::landmarks::push_ksfo_landmarks(batches, ap, night); // KSFO-only authored terminal architecture
    sec!("ksfo_landmarks");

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

    sec!("ambient_traffic");
    // 7. Control Towers
    for (ti, tw) in ap.towers.iter().enumerate() {
        let is_current = ti == sim.state.current_tower_idx && sim.tower.cutscene != crate::sim::tower::CutsceneKind::TowerShuttle;
        push_tower_structure(batches, tw, is_current, night, time_s);
    }

    sec!("tower_structure");
    // 8. Cozy Wood-Trimmed Watchtower Cab Interior
    let active_tw = &ap.towers[sim.state.current_tower_idx % ap.towers.len()];
    push_tower_cab_interior(batches, sim, active_tw.pos[0], active_tw.cab_height_m, active_tw.pos[2], active_tw.cab_radius_m, time_s, night);
    sec!("cab_interior");

    // 9. Glass-Walled Concourse Jetbridges with Wheel Bogie Pillar & Rubber Docking Hood
    for jb in &sim.ground.jetbridges {
        let ext_len = 8.0 + jb.extension * 15.0;
        let rad = jb.heading_deg.to_radians();
        let fx = rad.sin();
        let fz = -rad.cos();
        let cx = jb.base_pos[0] + fx * (ext_len * 0.5);
        let cz = jb.base_pos[1] + fz * (ext_len * 0.5);
        // Main glass-and-aluminum telescoping bridge tunnel
        batches.push(
            MeshKind::ChamferBox,
            inst_tex(
                make_transform(Vec3::new(cx, 4.6, cz), jb.heading_deg, 0.0, 0.0, Vec3::new(3.2, 2.8, ext_len)),
                [0.42, 0.54, 0.66],
                1.0,
                [1.0, 0.90, 0.70],
                night * 0.35 + 0.08,
                0.14,
                0.68,
                0.0,
                false,
                TEX_WINDOWS,
                [(ext_len / 5.0).max(2.0), 1.0],
                0.85,
            ),
            false,
        );
        // White anodized roof & underside structural spine
        batches.push(
            MeshKind::ChamferBox,
            inst_tex(
                make_transform(Vec3::new(cx, 6.05, cz), jb.heading_deg, 0.0, 0.0, Vec3::new(3.35, 0.45, ext_len * 1.02)),
                [0.84, 0.87, 0.91],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.28,
                0.55,
                0.0,
                false,
                TEX_ENAMEL,
                [1.0, 3.0],
                0.8,
            ),
            false,
        );
        // Support drive column + wheel bogie near outer end
        let bog_x = jb.base_pos[0] + fx * (ext_len * 0.82);
        let bog_z = jb.base_pos[1] + fz * (ext_len * 0.82);
        batches.push(
            MeshKind::Cylinder,
            inst(
                make_transform(Vec3::new(bog_x, 2.1, bog_z), 0.0, 0.0, 0.0, Vec3::new(0.65, 4.2, 0.65)),
                [0.72, 0.74, 0.78],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.35,
                0.75,
                0.0,
                false,
            ),
            false,
        );
        // Black pleated rubber aircraft docking hood
        let hood_x = jb.base_pos[0] + fx * ext_len;
        let hood_z = jb.base_pos[1] + fz * ext_len;
        batches.push(
            MeshKind::ChamferBox,
            inst(
                make_transform(Vec3::new(hood_x, 4.55, hood_z), jb.heading_deg, 0.0, 0.0, Vec3::new(3.5, 3.0, 1.4)),
                [0.10, 0.11, 0.13],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.85,
                0.05,
                0.0,
                false,
            ),
            false,
        );
    }

    sec!("jetbridges");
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

    sec!("vehicles");
    // 11. People (Passengers, Marshals, Tempelhof Joggers & Kite Flyers). Everybody except kite flyers is an articulated
    // worker drawn by `crew::sim_crew` together with the seated drivers, fuelling and baggage choreography.
    crate::render::crew::sim_crew(batches, sim, time_s, night);
    crate::render::worldplay::push_world_play(batches, sim, time_s, night);
    for p in &sim.ground.people {
        if !p.active {
            continue;
        }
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

    sec!("people");
    // 12. AAA Multi-Part Aircraft
    crate::render::fx::update(sim, time_s);
    // during a cutscene the shift is frozen (sim/mod.rs `frozen`): leave out live aircraft that would hang in the
    // air or sit on a runway, so only the scripted props move through the shots
    let in_cutscene = sim.tower.cutscene != crate::sim::tower::CutsceneKind::None;
    for ac in &sim.aircraft {
        use crate::sim::aircraft::FlightPhase as P;
        if in_cutscene
            && matches!(ac.phase, P::InboundApproach | P::FinalApproach | P::LandingRollout | P::TakeoffRoll | P::Climbout | P::GoAround | P::Departed | P::LineUpAndWait)
        {
            continue;
        }
        push_aircraft(batches, ac, time_s, night);
        if real && matches!(ac.phase, crate::sim::aircraft::FlightPhase::AtGateTurnaround) && ac.pos[1] < 1.0 {
            let sv = batches.suppress;
            batches.suppress = false;
            push_dock_bridge(batches, ap, ac.pos, ac.heading_deg, ac.aircraft_type.length_m(), night, time_s);
            batches.suppress = sv;
        }
    }
    sec!("aircraft");
    push_wrecks(batches, sim, time_s, night);
    crate::render::fx::push(batches, night);

    // 12b. Ambient road traffic: cars loop along the baked road centrelines at plausible speeds
    if real {
        push_road_traffic(batches, ap, time_s, night);
    }

    // Debug: DFL_SHOWCASE=1 lines up every authored aircraft / vehicle model near the airport origin.
    if std::env::var("DFL_SHOWCASE").is_ok() {
        let types = ["A320", "B737", "B777", "B787", "A350", "A380", "B747F", "MD11F", "E190", "C172"];
        let pal = [[[0.1, 0.3, 0.7], [0.9, 0.8, 0.1], [0.1, 0.3, 0.7]], [[0.8, 0.1, 0.1], [0.9, 0.9, 0.9], [0.8, 0.1, 0.1]], [[0.05, 0.4, 0.3], [0.9, 0.7, 0.1], [0.05, 0.4, 0.3]], [[0.15, 0.15, 0.2], [0.85, 0.1, 0.2], [0.15, 0.15, 0.2]]];
        let pv: Vec<f32> = std::env::var("DFL_POSE").unwrap_or_default().split(',').filter_map(|x| x.parse().ok()).collect();
        let mut pose = Pose::STATIC;
        if pv.len() >= 4 {
            pose = Pose { gear: pv[0], flap: pv[1], slat: (pv[1] * 1.8).min(1.0), spoiler: pv[2], roll: pv[3], pitch: pv.get(4).copied().unwrap_or(0.0), yaw: 0.0, spin: time_s * 20.0 };
        }
        for (i, t) in types.iter().enumerate() {
            let x = -300.0 + i as f32 * 85.0;
            let lv = Livery { primary: pal[i % 4][0], secondary: pal[i % 4][1], tail: pal[i % 4][2], pattern: i as u32 };
            push_model(batches, t, make_transform(Vec3::new(x, 0.0, -200.0), 90.0, 0.0, 0.0, Vec3::ONE), Some(&lv), &pose, night);
        }
        let vehs = ["tug", "stair_truck", "pax_bus", "bag_tractor", "bag_cart", "fuel_truck", "cargo_loader", "toilet_truck", "deice_truck", "fire_truck", "ambulance", "shuttle_van", "crew_buggy", "person", "suitcase", "catering_truck", "gpu_cart", "water_truck"];
        for (i, n) in vehs.iter().enumerate() {
            push_veh_model(batches, n, Vec3::new(-300.0 + i as f32 * 14.0, 0.0, -150.0), 0.0);
        }
        // Second row (z=-120, x=-300+9*i): ambient road traffic.
        let road = ["car_sedan", "car_suv", "car_hatch", "car_taxi", "van_delivery", "truck_box", "bus_city", "airport_shuttle_coach"];
        for (i, n) in road.iter().enumerate() {
            push_veh_model(batches, n, Vec3::new(-300.0 + i as f32 * 9.0, 0.0, -120.0), 0.0);
        }
    }

    // 12a. Active 3D Volumetric Tower Light Gun Signal Beam
    if sim.tower.light_gun_flash_s > 0.0 {
        let tw = &ap.towers[sim.state.current_tower_idx % ap.towers.len()];
        let origin = Vec3::new(
            tw.pos[0] + sim.tower.player_local_pos[0],
            tw.cab_height_m + 1.55,
            tw.pos[2] + sim.tower.player_local_pos[2],
        );
        let dir = if let Some(nordo) = sim.aircraft.iter().find(|a| a.emergency == EmergencyKind::RadioBlackout) {
            (Vec3::from(nordo.pos) + Vec3::Y * 4.0 - origin).normalize_or_zero()
        } else {
            let yr = sim.tower.yaw_deg.to_radians();
            let pr = sim.tower.pitch_deg.to_radians();
            Vec3::new(yr.sin() * pr.cos(), pr.sin(), -yr.cos() * pr.cos()).normalize_or_zero()
        };
        let b_yaw = dir.x.atan2(-dir.z).to_degrees();
        let b_pitch = dir.y.asin().to_degrees() + 90.0;
        let b_col = match sim.tower.light_gun_color {
            LightGunColor::Green => [0.16, 1.0, 0.36],
            LightGunColor::Red => [1.0, 0.16, 0.14],
            LightGunColor::White => [0.96, 0.98, 1.0],
        };
        let pulse = 0.72 + 0.28 * (time_s * 18.0).sin();
        batches.push(
            MeshKind::Cone,
            inst(
                make_transform(origin + dir * 130.0, b_yaw, b_pitch, 0.0, Vec3::new(14.0, 260.0, 14.0)),
                b_col,
                0.8 * pulse,
                b_col,
                3.0 * pulse,
                0.2,
                0.0,
                7.0,
                true,
            ),
            true,
        );
    }

    // 12b. Cutscene 3D Props (Airside Shuttle Van & Story Ending Heritage Formation)
    if let Some((van_pos, van_hdg)) = sim.tower.shuttle_van_pose(ap) {
        push_airside_shuttle_van(batches, van_pos, van_hdg, night, time_s);
    }
    let formation = sim.tower.ending_formation_poses(ap, sim.state.current_tower_idx);
    if !formation.is_empty() {
        push_ending_formation(batches, &formation, time_s, night);
    }
    if sim.tower.cutscene != crate::sim::tower::CutsceneKind::None {
        let props = sim.tower.cutscene_props(ap, sim.state.current_tower_idx);
        push_cutscene_props(batches, ap, &props, time_s, night);
    }

    // 12c. Night / dusk airfield lighting (runway, approach, PAPI, masts, signs, pools, halos, beacon)
    batches.suppress = false;
    sec!("road_traffic_props");
    airlights::push_airfield_lights(batches, sim, night, time_s);
    sec!("airfield_lights");
    dress::push_building_dressing(batches, ap, night, crate::render::crew::cam_pos());
    sec!("building_dressing");
    interior::push_ksfo_interiors(batches, ap, night, crate::render::crew::cam_pos(), time_s);
    sec!("ksfo_interiors");
    if std::env::var("DFL_COLLIDE").is_ok() && ap.icao == "KSFO" {
        push_walkmap_debug(batches, ap, crate::render::crew::cam_pos());
    }

    // 13. Weather particles (rain streaks, snow flakes, splashes, lightning) are rendered per pixel in shader.wgsl
    // with true depth layering, so no particle geometry is emitted here.
}

/// DFL_COLLIDE=1: draw the on-foot terminal collision map (boxes = magenta slabs on their top, walls = cyan slabs)
/// within 70 m of the camera, to spot invisible blockers / missing collision.
fn push_walkmap_debug(batches: &mut SceneBatches, ap: &AirportDef, cam: Vec3) {
    let map = walkmap::terminal_walk_map(ap);
    let near = |p: [f32; 2]| (p[0] - cam.x).abs() < 70.0 && (p[1] - cam.z).abs() < 70.0;
    for b in &map.boxes {
        if !near(b.c) {
            continue;
        }
        let col = [1.0, 0.1, 0.9];
        let h = (b.y1 - b.y0).max(0.05);
        batches.push(
            MeshKind::Box,
            inst(make_transform(Vec3::new(b.c[0], b.y0 + h * 0.5, b.c[1]), b.yaw_deg, 0.0, 0.0, Vec3::new(b.half[0] * 2.0, h, b.half[1] * 2.0)), col, 1.0, col, 0.35, 0.3, 0.0, 0.0, true),
            false,
        );
    }
    for w in &map.walls {
        if !near(w.a) && !near(w.b) {
            continue;
        }
        let (dx, dz) = (w.b[0] - w.a[0], w.b[1] - w.a[1]);
        let l = dx.hypot(dz);
        if l < 0.05 {
            continue;
        }
        let col = [0.1, 0.9, 1.0];
        let h = (w.y1 - w.y0).max(0.05);
        let yaw = dx.atan2(-dz).to_degrees();
        batches.push(
            MeshKind::Box,
            inst(make_transform(Vec3::new((w.a[0] + w.b[0]) * 0.5, w.y0 + h * 0.5, (w.a[1] + w.b[1]) * 0.5), yaw, 0.0, 0.0, Vec3::new(w.thickness.max(0.06), h, l)), col, 1.0, col, 0.35, 0.3, 0.0, 0.0, true),
            false,
        );
    }
}

fn push_terminal(batches: &mut SceneBatches, term: &crate::data::airports::TerminalDef, night: f32) {
    let pos = Vec3::new(term.center[0], term.size[1] * 0.5, term.center[1]);
    let tile_u = (term.size[0] / 34.0).max(2.0);
    let tile_v = (term.size[1] / 11.0).max(1.0);
    let rad = term.yaw_deg.to_radians();
    let ux = rad.cos();
    let uz = rad.sin();
    let nx = -rad.sin();
    let nz = rad.cos();

    // Main dark mirrored curtain-wall concourse core
    let glass_tint = [
        term.color[0] * 0.48 + 0.14,
        term.color[1] * 0.52 + 0.18,
        term.color[2] * 0.58 + 0.24,
    ];
    batches.push(
        MeshKind::ChamferBox,
        inst_tex(
            make_transform(pos, term.yaw_deg, 0.0, 0.0, Vec3::from(term.size)),
            glass_tint,
            1.0,
            [1.0, 0.88, 0.72],
            night * 0.42 + 0.12,
            0.09,
            0.78,
            0.0,
            false,
            TEX_WINDOWS,
            [tile_u, tile_v],
            0.94,
        ),
        false,
    );

    // Architectural ground-level concrete plinth base
    batches.push(
        MeshKind::ChamferBox,
        inst_tex(
            make_transform(
                Vec3::new(term.center[0], 1.1, term.center[1]),
                term.yaw_deg,
                0.0,
                0.0,
                Vec3::new(term.size[0] * 1.02, 2.2, term.size[2] * 1.03),
            ),
            [0.24, 0.25, 0.27],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.78,
            0.12,
            0.0,
            false,
            TEX_CONCRETE,
            [tile_u * 2.0, 1.0],
            0.85,
        ),
        false,
    );

    // Exterior anodized aluminum structural facade columns along concourse bays
    let col_count = ((term.size[0] / 36.0) as i32).clamp(3, 12);
    for c in 0..=col_count {
        let frac = (c as f32 / col_count as f32) - 0.5;
        let along = frac * term.size[0] * 0.92;
        for side in [-1.0_f32, 1.0] {
            let off_n = side * (term.size[2] * 0.51);
            let cx = term.center[0] + ux * along + nx * off_n;
            let cz = term.center[1] + uz * along + nz * off_n;
            batches.push(
                MeshKind::ChamferBox,
                inst_tex(
                    make_transform(Vec3::new(cx, term.size[1] * 0.52, cz), term.yaw_deg, 0.0, 0.0, Vec3::new(1.5, term.size[1] * 1.04, 1.9)),
                    [0.72, 0.75, 0.80],
                    1.0,
                    [0.0, 0.0, 0.0],
                    0.0,
                    0.28,
                    0.75,
                    0.0,
                    false,
                    TEX_ENAMEL,
                    [1.0, 3.0],
                    0.8,
                ),
                false,
            );
        }
    }

    // Cantilevered architectural roof canopy fascia + warm concourse apron cove strip
    batches.push(
        MeshKind::ChamferBox,
        inst_tex(
            make_transform(
                Vec3::new(term.center[0], term.size[1] + 0.75, term.center[1]),
                term.yaw_deg,
                0.0,
                0.0,
                Vec3::new(term.size[0] * 1.05, 1.65, term.size[2] * 1.08),
            ),
            [0.82, 0.85, 0.89],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.32,
            0.55,
            0.0,
            false,
            TEX_CONCRETE,
            [4.0, 2.0],
            0.70,
        ),
        false,
    );
    for side in [-1.0_f32, 1.0] {
        let strip_n = side * (term.size[2] * 0.52);
        batches.push(
            MeshKind::Box,
            inst(
                make_transform(
                    Vec3::new(term.center[0] + nx * strip_n, term.size[1] - 0.15, term.center[1] + nz * strip_n),
                    term.yaw_deg,
                    0.0,
                    0.0,
                    Vec3::new(term.size[0] * 0.96, 0.35, 0.45),
                ),
                [1.0, 0.90, 0.68],
                1.0,
                [1.0, 0.86, 0.60],
                1.35 + night * 0.8,
                0.2,
                0.0,
                0.0,
                true,
            ),
            false,
        );
    }

    // Rooftop HVAC chiller penthouses, central glazed atrium skylight spine & landside drop-off canopy
    batches.push(
        MeshKind::ChamferBox,
        inst_tex(
            make_transform(Vec3::new(term.center[0], term.size[1] + 2.0, term.center[1]), term.yaw_deg, 0.0, 0.0, Vec3::new(term.size[0] * 0.74, 2.2, term.size[2] * 0.28)),
            [0.18, 0.28, 0.40],
            1.0,
            [1.0, 0.90, 0.72],
            0.32 + night * 0.85,
            0.06,
            0.85,
            0.0,
            false,
            TEX_WINDOWS,
            [tile_u * 1.5, 1.0],
            0.94,
        ),
        false,
    );
    batches.push(
        MeshKind::ChamferBox,
        inst(
            make_transform(
                Vec3::new(term.center[0] - nx * (term.size[2] * 0.56), 5.4, term.center[1] - nz * (term.size[2] * 0.56)),
                term.yaw_deg,
                0.0,
                0.0,
                Vec3::new(term.size[0] * 0.78, 0.65, 10.5),
            ),
            [0.84, 0.86, 0.90],
            1.0,
            [1.0, 0.88, 0.65],
            0.65 + night * 0.9,
            0.25,
            0.65,
            0.0,
            false,
        ),
        false,
    );
    let hvac_n = ((term.size[0] / 75.0) as i32).clamp(1, 5);
    for h in 0..hvac_n {
        let frac = if hvac_n == 1 { 0.0 } else { (h as f32 / (hvac_n - 1) as f32) - 0.5 };
        let hx = term.center[0] + ux * (frac * term.size[0] * 0.65);
        let hz = term.center[1] + uz * (frac * term.size[0] * 0.65);
        batches.push(
            MeshKind::ChamferBox,
            inst_tex(
                make_transform(Vec3::new(hx, term.size[1] + 2.4, hz), term.yaw_deg, 0.0, 0.0, Vec3::new(14.0, 2.2, 8.5)),
                [0.44, 0.47, 0.51],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.55,
                0.45,
                0.0,
                false,
                TEX_CONCRETE,
                [2.0, 1.0],
                0.75,
            ),
            false,
        );
    }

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

fn is_clear_of_pavements(ap: &AirportDef, x: f32, z: f32, margin: f32) -> bool {
    for rw in ap.runways {
        let rad = rw.heading_deg.to_radians();
        let fx = rad.sin();
        let fz = -rad.cos();
        let rx = rad.cos();
        let rz = rad.sin();
        let dx = x - rw.center[0];
        let dz = z - rw.center[1];
        let along = (dx * fx + dz * fz).abs();
        let cross = (dx * rx + dz * rz).abs();
        if along < rw.length_m * 0.5 + margin + 70.0 && cross < rw.width_m * 0.5 + margin + 52.0 {
            return false;
        }
    }
    for n in ap.taxi_nodes {
        let dx = x - n.pos[0];
        let dz = z - n.pos[1];
        if (dx * dx + dz * dz).sqrt() < margin + 30.0 {
            return false;
        }
    }
    for tw in ap.towers {
        let dx = x - tw.pos[0];
        let dz = z - tw.pos[1];
        if (dx * dx + dz * dz).sqrt() < margin + 28.0 {
            return false;
        }
    }
    for term in ap.terminals {
        let rad = term.yaw_deg.to_radians();
        let ux = rad.cos();
        let uz = rad.sin();
        let nx = -rad.sin();
        let nz = rad.cos();
        let dx = x - term.center[0];
        let dz = z - term.center[1];
        if (dx * ux + dz * uz).abs() < term.size[0] * 0.5 + margin + 12.0
            && (dx * nx + dz * nz).abs() < term.size[2] * 0.5 + margin + 12.0
        {
            return false;
        }
    }
    for lm in ap.landmarks {
        if lm.kind == LandmarkKind::WaterBay {
            let rad = lm.yaw_deg.to_radians();
            let ux = rad.cos();
            let uz = rad.sin();
            let nx = -rad.sin();
            let nz = rad.cos();
            let dx = x - lm.center[0];
            let dz = z - lm.center[1];
            if (dx * ux + dz * uz).abs() < lm.size[0] * 0.5 + margin
                && (dx * nx + dz * nz).abs() < lm.size[2] * 0.5 + margin
            {
                return false;
            }
        }
    }
    true
}

fn find_safe_site(ap: &AirportDef, candidates: &[(f32, f32)], margin: f32) -> Option<(f32, f32)> {
    for &(cx, cz) in candidates {
        if is_clear_of_pavements(ap, cx, cz, margin) {
            return Some((cx, cz));
        }
    }
    None
}

fn push_airport_infrastructure(
    batches: &mut SceneBatches,
    ap: &AirportDef,
    night: f32,
    _snow: bool,
    time_s: f32,
) {
    let base_term = ap.terminals.first();
    let (tx, tz, tyaw, tspan, tdepth) = if let Some(t) = base_term {
        (t.center[0], t.center[1], t.yaw_deg, t.size[0], t.size[2])
    } else {
        (ap.towers[0].pos[0], ap.towers[0].pos[1], 0.0, 140.0, 50.0)
    };
    let rad = tyaw.to_radians();
    let ux = rad.cos();
    let uz = rad.sin();
    let nx = -rad.sin();
    let nz = rad.cos();

    // 1. Multi-Level Airport Parking Garage behind the Main Terminal
    let garage_candidates = [
        (tx - nx * (tdepth * 0.5 + 95.0), tz - nz * (tdepth * 0.5 + 95.0)),
        (tx + nx * (tdepth * 0.5 + 95.0), tz + nz * (tdepth * 0.5 + 95.0)),
        (tx - ux * (tspan * 0.65), tz - uz * (tspan * 0.65)),
    ];
    if let Some((gx, gz)) = find_safe_site(ap, &garage_candidates, 42.0) {
        let gw = 128.0_f32;
        let gd = 56.0_f32;
        // 4 concrete parking deck tiers
        for tier in 0..4 {
            let py = 2.6 + tier as f32 * 4.2;
            batches.push(
                MeshKind::ChamferBox,
                inst_tex(
                    make_transform(Vec3::new(gx, py, gz), tyaw, 0.0, 0.0, Vec3::new(gw, 1.35, gd)),
                    [0.54, 0.56, 0.59],
                    1.0,
                    [0.0, 0.0, 0.0],
                    0.0,
                    0.78,
                    0.12,
                    0.0,
                    false,
                    TEX_CONCRETE,
                    [6.0, 3.0],
                    0.85,
                ),
                false,
            );
            if tier < 3 {
                // Warm soffit light strips between decks
                batches.push(
                    MeshKind::Box,
                    inst(
                        make_transform(Vec3::new(gx, py + 1.85, gz), tyaw, 0.0, 0.0, Vec3::new(gw * 0.94, 0.55, gd * 0.94)),
                        [1.0, 0.86, 0.62],
                        1.0,
                        [1.0, 0.82, 0.55],
                        0.75 + night * 0.85,
                        0.3,
                        0.0,
                        0.0,
                        true,
                    ),
                    false,
                );
            }
        }
        // Glazed elevator/stairwell cores at ends
        for side in [-1.0_f32, 1.0] {
            let ex = gx + ux * (side * (gw * 0.45));
            let ez = gz + uz * (side * (gw * 0.45));
            batches.push(
                MeshKind::ChamferBox,
                inst_tex(
                    make_transform(Vec3::new(ex, 9.2, ez), tyaw, 0.0, 0.0, Vec3::new(11.0, 18.4, 14.0)),
                    [0.24, 0.34, 0.44],
                    1.0,
                    [1.0, 0.90, 0.72],
                    0.35 + night * 0.7,
                    0.12,
                    0.75,
                    0.0,
                    false,
                    TEX_WINDOWS,
                    [1.5, 3.0],
                    0.9,
                ),
                false,
            );
        }
        // Parked cars on the top open-air deck (y = 16.4)
        for ix in -4i32..=4 {
            for iz in -1i32..=1 {
                if (ix + iz).abs() % 3 == 0 {
                    continue;
                }
                let cx = gx + ux * (ix as f32 * 11.0) + nx * (iz as f32 * 15.0);
                let cz = gz + uz * (ix as f32 * 11.0) + nz * (iz as f32 * 15.0);
                let car_col = match (ix.abs() + iz.abs()) % 4 {
                    0 => [0.80, 0.82, 0.85],
                    1 => [0.22, 0.25, 0.30],
                    2 => [0.58, 0.16, 0.16],
                    _ => [0.22, 0.36, 0.52],
                };
                batches.push(
                    MeshKind::VehicleBody,
                    inst(
                        make_transform(Vec3::new(cx, 16.5, cz), tyaw + 90.0, 0.0, 0.0, Vec3::new(2.1, 1.5, 4.4)),
                        car_col,
                        1.0,
                        [0.0, 0.0, 0.0],
                        0.0,
                        0.28,
                        0.65,
                        0.0,
                        false,
                    ),
                    false,
                );
            }
        }
    }

    // 2. Maintenance & Widebody Cargo Hangar Row (steel bays + vaulted arched roofs + glowing bay interiors)
    let hangar_base_candidates = [
        (tx - ux * (tspan * 0.72 + 120.0), tz - uz * (tspan * 0.72 + 120.0)),
        (tx + ux * (tspan * 0.72 + 120.0), tz + uz * (tspan * 0.72 + 120.0)),
        (ap.towers[0].pos[0] - 260.0, ap.towers[0].pos[1] - 220.0),
    ];
    if let Some((hx0, hz0)) = find_safe_site(ap, &hangar_base_candidates, 60.0) {
        for h in 0..3 {
            let hx = hx0 + ux * (h as f32 * 76.0);
            let hz = hz0 + uz * (h as f32 * 76.0);
            if !is_clear_of_pavements(ap, hx, hz, 34.0) {
                continue;
            }
            // Main structural steel hangar box
            batches.push(
                MeshKind::ChamferBox,
                inst_tex(
                    make_transform(Vec3::new(hx, 11.0, hz), tyaw, 0.0, 0.0, Vec3::new(62.0, 22.0, 54.0)),
                    [0.58, 0.62, 0.68],
                    1.0,
                    [0.0, 0.0, 0.0],
                    0.0,
                    0.46,
                    0.55,
                    0.0,
                    false,
                    TEX_ENAMEL,
                    [4.0, 2.0],
                    0.82,
                ),
                false,
            );
            // Vaulted cylindrical/dome roof truss shell
            batches.push(
                MeshKind::Dome,
                inst_tex(
                    make_transform(Vec3::new(hx, 21.5, hz), tyaw, 0.0, 0.0, Vec3::new(64.0, 12.0, 55.0)),
                    [0.72, 0.75, 0.80],
                    1.0,
                    [0.0, 0.0, 0.0],
                    0.0,
                    0.40,
                    0.62,
                    0.0,
                    false,
                    TEX_CONCRETE,
                    [4.0, 3.0],
                    0.75,
                ),
                false,
            );
            // Airline / Maintenance branding stripe & warm open bay light strip
            batches.push(
                MeshKind::Box,
                inst(
                    make_transform(
                        Vec3::new(hx + nx * 27.3, 18.2, hz + nz * 27.3),
                        tyaw,
                        0.0,
                        0.0,
                        Vec3::new(56.0, 2.2, 0.8),
                    ),
                    [0.14, 0.40, 0.78],
                    1.0,
                    [0.18, 0.45, 0.85],
                    0.25 + night * 0.45,
                    0.3,
                    0.4,
                    0.0,
                    false,
                ),
                false,
            );
            batches.push(
                MeshKind::Box,
                inst(
                    make_transform(
                        Vec3::new(hx + nx * 26.8, 7.5, hz + nz * 26.8),
                        tyaw,
                        0.0,
                        0.0,
                        Vec3::new(42.0, 13.5, 1.2),
                    ),
                    [0.14, 0.14, 0.16],
                    1.0,
                    [1.0, 0.78, 0.42],
                    1.15 + night * 1.1,
                    0.4,
                    0.2,
                    0.0,
                    false,
                ),
                false,
            );
        }
    }

    // 3. Jet-A Aviation Fuel Tank Farm (white pressurized tanks + hazardous red bands + containment berm)
    let fuel_candidates = [
        (tx - nx * 240.0 + ux * 240.0, tz - nz * 240.0 + uz * 240.0),
        (ap.towers[0].pos[0] + 320.0, ap.towers[0].pos[1] - 280.0),
        (tx + ux * (tspan * 0.85 + 220.0), tz + uz * (tspan * 0.85 + 220.0)),
    ];
    if let Some((fx, fz)) = find_safe_site(ap, &fuel_candidates, 45.0) {
        // Concrete containment pad
        batches.push(
            MeshKind::Box,
            inst_tex(
                make_transform(Vec3::new(fx, 0.6, fz), tyaw, 0.0, 0.0, Vec3::new(76.0, 1.2, 56.0)),
                [0.42, 0.43, 0.44],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.88,
                0.0,
                0.0,
                false,
                TEX_CONCRETE,
                [4.0, 3.0],
                0.85,
            ),
            false,
        );
        for row in 0..2 {
            for col in 0..3 {
                let tank_x = fx + ux * ((col as f32 - 1.0) * 22.0) + nx * ((row as f32 - 0.5) * 22.0);
                let tank_z = fz + uz * ((col as f32 - 1.0) * 22.0) + nz * ((row as f32 - 0.5) * 22.0);
                batches.push(
                    MeshKind::Cylinder,
                    inst_tex(
                        make_transform(Vec3::new(tank_x, 8.2, tank_z), 0.0, 0.0, 0.0, Vec3::new(16.0, 15.0, 16.0)),
                        [0.92, 0.93, 0.94],
                        1.0,
                        [0.0, 0.0, 0.0],
                        0.0,
                        0.32,
                        0.65,
                        0.0,
                        false,
                        TEX_ENAMEL,
                        [3.0, 2.0],
                        0.85,
                    ),
                    false,
                );
                // Red/amber hazard band
                batches.push(
                    MeshKind::Cylinder,
                    inst(
                        make_transform(Vec3::new(tank_x, 12.8, tank_z), 0.0, 0.0, 0.0, Vec3::new(16.25, 1.6, 16.25)),
                        [0.86, 0.22, 0.16],
                        1.0,
                        [0.0, 0.0, 0.0],
                        0.0,
                        0.42,
                        0.3,
                        0.0,
                        false,
                    ),
                    false,
                );
            }
        }
    }

    // 4. ASR-9 Airport Surveillance Radar Tower + Rotating Geodesic Sail
    let radar_candidates = [
        (ap.towers[0].pos[0] + 190.0, ap.towers[0].pos[1] - 180.0),
        (ap.towers[0].pos[0] - 210.0, ap.towers[0].pos[1] + 220.0),
        (tx - nx * 165.0 - ux * 160.0, tz - nz * 165.0 - uz * 160.0),
    ];
    if let Some((rx, rz)) = find_safe_site(ap, &radar_candidates, 18.0) {
        // Tapered steel truss pedestal
        batches.push(
            MeshKind::Cylinder,
            inst_tex(
                make_transform(Vec3::new(rx, 14.0, rz), 0.0, 0.0, 0.0, Vec3::new(7.5, 28.0, 7.5)),
                [0.64, 0.67, 0.72],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.45,
                0.65,
                0.0,
                false,
                TEX_ENAMEL,
                [2.0, 6.0],
                0.8,
            ),
            false,
        );
        // Platform collar + geodesic white radome base
        batches.push(
            MeshKind::Cylinder,
            inst(
                make_transform(Vec3::new(rx, 28.5, rz), 0.0, 0.0, 0.0, Vec3::new(11.5, 1.8, 11.5)),
                [0.78, 0.80, 0.83],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.4,
                0.7,
                0.0,
                false,
            ),
            false,
        );
        // Rotating ASR-9 curved primary reflector sail
        batches.push(
            MeshKind::ChamferBox,
            inst(
                make_transform(Vec3::new(rx, 31.8, rz), time_s * 54.0, 0.0, 0.0, Vec3::new(11.0, 4.4, 2.0)),
                [0.95, 0.96, 0.98],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.28,
                0.6,
                0.0,
                false,
            ),
            false,
        );
        // Secondary ATC beacon bar atop primary reflector
        batches.push(
            MeshKind::Box,
            inst(
                make_transform(Vec3::new(rx, 34.8, rz), time_s * 54.0, 0.0, 0.0, Vec3::new(8.2, 1.1, 0.8)),
                [0.92, 0.30, 0.16],
                1.0,
                [1.0, 0.35, 0.12],
                0.6,
                0.35,
                0.4,
                0.0,
                false,
            ),
            false,
        );
        // HDR Red obstruction strobe on top of ASR-9
        let rad_blink = ((time_s * 2.4).sin() > 0.25) as u8 as f32;
        batches.push(
            MeshKind::Dome,
            inst(
                make_transform(Vec3::new(rx, 36.2, rz), 0.0, 0.0, 0.0, Vec3::new(1.2, 1.2, 1.2)),
                [1.0, 0.14, 0.12],
                1.0,
                [1.0, 0.14, 0.12],
                3.4 * rad_blink,
                0.2,
                0.0,
                0.0,
                true,
            ),
            false,
        );
    }

    // 5. Tall Apron Floodlight Masts & ULD Cargo Container Stacks near stands/gates
    let mut mast_count = 0usize;
    let mut cargo_count = 0usize;
    for (ni, n) in ap.taxi_nodes.iter().enumerate() {
        if !matches!(
            n.kind,
            crate::data::airports::TaxiNodeKind::Gate | crate::data::airports::TaxiNodeKind::RemoteStand
        ) {
            continue;
        }
        // Check a safe perpendicular offset behind the stand for an apron light pole + cargo LD3 dolly
        let lx = n.pos[0] + nx * 36.0;
        let lz = n.pos[1] + nz * 36.0;
        if ni % 2 == 0 && mast_count < 8 && is_clear_of_pavements(ap, lx, lz, 14.0) {
            mast_count += 1;
            batches.push(
                MeshKind::Cylinder,
                inst(
                    make_transform(Vec3::new(lx, 12.5, lz), 0.0, 0.0, 0.0, Vec3::new(0.9, 25.0, 0.9)),
                    [0.52, 0.56, 0.62],
                    1.0,
                    [0.0, 0.0, 0.0],
                    0.0,
                    0.35,
                    0.8,
                    0.0,
                    false,
                ),
                false,
            );
            // High-intensity HDR apron halogen light bank (cleanly blooms in Rgba16Float)
            batches.push(
                MeshKind::Box,
                inst(
                    make_transform(Vec3::new(lx, 25.2, lz), tyaw, 20.0, 0.0, Vec3::new(4.2, 1.1, 1.6)),
                    [1.0, 0.97, 0.90],
                    1.0,
                    [1.0, 0.94, 0.80],
                    3.2,
                    0.15,
                    0.0,
                    0.0,
                    true,
                ),
                false,
            );
        }
        let cx = n.pos[0] + ux * 18.0 + nx * 24.0;
        let cz = n.pos[1] + uz * 18.0 + nz * 24.0;
        if cargo_count < 10 && is_clear_of_pavements(ap, cx, cz, 8.0) {
            cargo_count += 1;
            let uld_col = if cargo_count % 3 == 0 {
                [0.86, 0.42, 0.14]
            } else if cargo_count % 2 == 0 {
                [0.24, 0.46, 0.72]
            } else {
                [0.78, 0.81, 0.85]
            };
            batches.push(
                MeshKind::ChamferBox,
                inst(
                    make_transform(Vec3::new(cx, 1.1, cz), tyaw, 0.0, 0.0, Vec3::new(3.4, 2.0, 2.4)),
                    uld_col,
                    1.0,
                    [0.0, 0.0, 0.0],
                    0.0,
                    0.32,
                    0.78,
                    0.0,
                    false,
                ),
                false,
            );
        }
    }

    // 6. ARFF Airport Crash Fire & Rescue Station (concrete bays + 3 red apparatus doors + emergency roof beacon)
    let arff_candidates = [
        (ap.towers[0].pos[0] + 240.0, ap.towers[0].pos[1] - 90.0),
        (ap.towers[0].pos[0] - 250.0, ap.towers[0].pos[1] - 110.0),
        (tx + ux * (tspan * 0.65 + 160.0), tz + uz * (tspan * 0.65 + 160.0)),
    ];
    if let Some((ax, az)) = find_safe_site(ap, &arff_candidates, 32.0) {
        batches.push(
            MeshKind::ChamferBox,
            inst_tex(
                make_transform(Vec3::new(ax, 4.8, az), tyaw, 0.0, 0.0, Vec3::new(38.0, 9.6, 22.0)),
                [0.82, 0.83, 0.85],
                1.0,
                [0.0, 0.0, 0.0],
                0.0,
                0.68,
                0.15,
                0.0,
                false,
                TEX_CONCRETE,
                [3.0, 1.5],
                0.85,
            ),
            false,
        );
        // Bright red hazard fascia + 3 roll-up fire engine apparatus bay doors
        batches.push(
            MeshKind::Box,
            inst(
                make_transform(Vec3::new(ax, 8.6, az), tyaw, 0.0, 0.0, Vec3::new(38.6, 1.4, 22.6)),
                [0.88, 0.14, 0.12],
                1.0,
                [1.0, 0.18, 0.14],
                0.45 + night * 0.6,
                0.35,
                0.3,
                0.0,
                false,
            ),
            false,
        );
        for d in -1i32..=1 {
            batches.push(
                MeshKind::Box,
                inst(
                    make_transform(
                        Vec3::new(ax + ux * (d as f32 * 10.5) + nx * 11.1, 3.6, az + uz * (d as f32 * 10.5) + nz * 11.1),
                        tyaw,
                        0.0,
                        0.0,
                        Vec3::new(7.4, 6.4, 0.5),
                    ),
                    [0.82, 0.16, 0.14],
                    1.0,
                    [1.0, 0.78, 0.45],
                    0.3 + night * 0.7,
                    0.28,
                    0.55,
                    0.0,
                    false,
                ),
                false,
            );
        }
    }
}

fn push_landmarks(batches: &mut SceneBatches, ap: &AirportDef, time_s: f32, night: f32, snow: bool) {
    for lm in ap.landmarks {
        match lm.kind {
            LandmarkKind::WaterBay => {
                // Raised water surface (-0.08) sits cleanly above ground basin (-0.10) & beneath runways/taxiways (-0.04..+0.05)
                batches.push(
                    MeshKind::Box,
                    inst_tex(
                        make_transform(Vec3::new(lm.center[0], -0.14, lm.center[1]), lm.yaw_deg, 0.0, 0.0, Vec3::new(lm.size[0], 0.12, lm.size[2])),
                        [0.09, 0.30, 0.50],
                        1.0,
                        [0.0, 0.0, 0.0],
                        0.0,
                        0.04,
                        0.45,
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
                let hw_rad = lm.yaw_deg.to_radians();
                let hx_dir = hw_rad.cos();
                let hz_dir = hw_rad.sin();
                let nx_dir = -hw_rad.sin();
                let nz_dir = hw_rad.cos();
                // Multi-lane asphalt highway deck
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
                // Concrete Jersey center median barrier
                batches.push(
                    MeshKind::ChamferBox,
                    inst_tex(
                        make_transform(Vec3::new(lm.center[0], 0.55, lm.center[1]), lm.yaw_deg + 90.0, 0.0, 0.0, Vec3::new(1.1, 0.95, lm.size[0])),
                        [0.62, 0.63, 0.65],
                        1.0,
                        [0.0, 0.0, 0.0],
                        0.0,
                        0.82,
                        0.0,
                        0.0,
                        false,
                        TEX_CONCRETE,
                        [1.0, 40.0],
                        0.85,
                    ),
                    false,
                );
                // Cobra-head highway streetlamps along the median
                let num_lamps = 14i32;
                for l_i in -num_lamps / 2..=num_lamps / 2 {
                    let along = (l_i as f32 / (num_lamps as f32 * 0.5)) * (lm.size[0] * 0.44);
                    let lx = lm.center[0] + hx_dir * along;
                    let lz = lm.center[1] + hz_dir * along;
                    if !is_clear_of_pavements(ap, lx, lz, 8.0) {
                        continue;
                    }
                    batches.push(
                        MeshKind::Cylinder,
                        inst(
                            make_transform(Vec3::new(lx, 5.2, lz), 0.0, 0.0, 0.0, Vec3::new(0.42, 10.4, 0.42)),
                            [0.48, 0.50, 0.54],
                            1.0,
                            [0.0, 0.0, 0.0],
                            0.0,
                            0.35,
                            0.78,
                            0.0,
                            false,
                        ),
                        false,
                    );
                    if night > 0.02 || sim_twilight_glow(night) {
                        for &side in &[-1.0_f32, 1.0] {
                            batches.push(
                                MeshKind::Box,
                                inst(
                                    make_transform(
                                        Vec3::new(lx + nx_dir * side * 2.2, 10.3, lz + nz_dir * side * 2.2),
                                        lm.yaw_deg,
                                        0.0,
                                        0.0,
                                        Vec3::new(1.8, 0.45, 0.9),
                                    ),
                                    [1.0, 0.86, 0.52],
                                    1.0,
                                    [1.0, 0.80, 0.42],
                                    2.8,
                                    0.15,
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
            LandmarkKind::CitySkyline | LandmarkKind::CanaryWharf => {
                // Dark metropolitan asphalt ground plinth & illuminated avenue grid
                batches.push(
                    MeshKind::Box,
                    inst_tex(
                        make_transform(Vec3::new(lm.center[0], -0.04, lm.center[1]), 0.0, 0.0, 0.0, Vec3::new(1150.0, 0.16, 980.0)),
                        [0.14, 0.15, 0.17],
                        1.0,
                        [0.0, 0.0, 0.0],
                        0.0,
                        0.84,
                        0.0,
                        1.0,
                        false,
                        TEX_ASPHALT,
                        [18.0, 16.0],
                        0.90,
                    ),
                    false,
                );
                // Core Financial District Architectural Skyscrapers (multi-shape: setback towers, glass cylinders, stone monoliths + retail podiums & HVAC spires)
                for ix in -4i32..=4 {
                    for iz in -2i32..=2 {
                        let seed_u = (ix * 17 + iz * 31).abs() as u32;
                        let h_seed = (seed_u % 9) as f32;
                        let bx = lm.center[0] + ix as f32 * 102.0 + (iz as f32 * 18.0);
                        let bz = lm.center[1] + iz as f32 * 112.0;
                        let dist_center = (ix.abs() + iz.abs()) as f32;
                        let taper_h = (1.08 - dist_center * 0.075).max(0.45);
                        let total_h = lm.size[1] * (0.40 + h_seed * 0.115) * taper_h;
                        let bw = 46.0 + (h_seed % 3.0) * 14.0;
                        let glass_tint = match seed_u % 4 {
                            0 => [0.12, 0.20, 0.32],
                            1 => [0.18, 0.24, 0.30],
                            2 => [0.24, 0.22, 0.20],
                            _ => [0.16, 0.18, 0.24],
                        };
                        let tower_mesh = match seed_u % 3 {
                            0 => MeshKind::Skyscraper,
                            1 => MeshKind::Cylinder,
                            _ => MeshKind::ChamferBox,
                        };
                        let tower_yaw = ((ix * 13 + iz * 7) as f32 * 3.0).rem_euclid(90.0);
                        // Ground-floor architectural retail/lobby podium
                        batches.push(
                            MeshKind::ChamferBox,
                            inst_tex(
                                make_transform(Vec3::new(bx, 7.0, bz), tower_yaw, 0.0, 0.0, Vec3::new(bw * 1.24, 14.0, bw * 1.24)),
                                [0.26, 0.27, 0.29],
                                1.0,
                                [1.0, 0.88, 0.65],
                                night * 0.45,
                                0.52,
                                0.25,
                                0.0,
                                false,
                                TEX_CONCRETE,
                                [2.5, 1.5],
                                0.85,
                            ),
                            false,
                        );
                        // Main tower shaft
                        batches.push(
                            tower_mesh,
                            inst_tex(
                                make_transform(Vec3::new(bx, total_h * 0.5, bz), tower_yaw, 0.0, 0.0, Vec3::new(bw, total_h, bw)),
                                glass_tint,
                                1.0,
                                [1.0, 0.88, 0.72],
                                night * 0.55,
                                0.06,
                                0.88,
                                0.0,
                                false,
                                TEX_WINDOWS,
                                [2.5, (total_h / 22.0).max(2.0)],
                                0.94,
                            ),
                            false,
                        );
                        // Rooftop mechanical penthouse / communications mast on tall towers
                        if h_seed >= 4.0 {
                            batches.push(
                                MeshKind::ChamferBox,
                                inst_tex(
                                    make_transform(Vec3::new(bx, total_h + 4.5, bz), tower_yaw, 0.0, 0.0, Vec3::new(bw * 0.44, 9.0, bw * 0.44)),
                                    [0.34, 0.36, 0.40],
                                    1.0,
                                    [0.0, 0.0, 0.0],
                                    0.0,
                                    0.45,
                                    0.55,
                                    0.0,
                                    false,
                                    TEX_ENAMEL,
                                    [1.5, 1.0],
                                    0.8,
                                ),
                                false,
                            );
                            batches.push(
                                MeshKind::Box,
                                inst(
                                    make_transform(Vec3::new(bx, total_h - 3.5, bz), tower_yaw, 0.0, 0.0, Vec3::new(bw * 0.86, 2.4, bw * 0.86)),
                                    [0.85, 0.92, 1.0],
                                    1.0,
                                    if h_seed > 6.0 { [0.35, 0.78, 1.0] } else { [1.0, 0.86, 0.62] },
                                    0.15 + night * 1.6,
                                    0.15,
                                    0.4,
                                    0.0,
                                    true,
                                ),
                                false,
                            );
                        }
                        // Tall spire + blinking aviation obstruction beacon on tallest towers
                        if h_seed >= 6.0 {
                            batches.push(
                                MeshKind::Cylinder,
                                inst(
                                    make_transform(Vec3::new(bx, total_h + 22.0, bz), 0.0, 0.0, 0.0, Vec3::new(1.8, 28.0, 1.8)),
                                    [0.72, 0.75, 0.80],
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
                            let blink = ((time_s * 1.8 + h_seed).sin() > 0.1) as u8 as f32;
                            batches.push(
                                MeshKind::Dome,
                                inst(
                                    make_transform(Vec3::new(bx, total_h + 36.5, bz), 0.0, 0.0, 0.0, Vec3::new(4.2, 4.2, 4.2)),
                                    [1.0, 0.14, 0.12],
                                    1.0,
                                    [1.0, 0.15, 0.12],
                                    3.2 * blink,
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
                // Surrounding Mid-Rise Metropolitan Transition Belt (6–14 story blocks around the downtown perimeter)
                for m in 0..20 {
                    let ang = (m as f32 / 20.0) * std::f32::consts::TAU + 0.15;
                    let rx = 560.0 + ((m * 19) % 5) as f32 * 45.0;
                    let rz = 460.0 + ((m * 29) % 5) as f32 * 45.0;
                    let mx = lm.center[0] + ang.cos() * rx;
                    let mz = lm.center[1] + ang.sin() * rz;
                    if !is_clear_of_pavements(ap, mx, mz, 28.0) {
                        continue;
                    }
                    let mh = 28.0 + ((m * 11) % 5) as f32 * 10.0;
                    let mw = 36.0 + ((m * 7) % 3) as f32 * 10.0;
                    batches.push(
                        MeshKind::ChamferBox,
                        inst_tex(
                            make_transform(Vec3::new(mx, mh * 0.5, mz), ang.to_degrees(), 0.0, 0.0, Vec3::new(mw, mh, mw * 0.85)),
                            [0.36, 0.35, 0.34],
                            1.0,
                            [1.0, 0.86, 0.58],
                            night * 0.45,
                            0.55,
                            0.18,
                            0.0,
                            false,
                            TEX_WINDOWS,
                            [2.0, (mh / 14.0).max(1.5)],
                            0.92,
                        ),
                        false,
                    );
                }
                // Iconic City Landmark Towers & Bridges in real-world direction!
                match ap.icao {
                    "KSFO" => {
                        // Transamerica Pyramid silhouette forward-right of SF Financial District
                        batches.push(
                            MeshKind::Cone,
                            inst_tex(
                                make_transform(Vec3::new(lm.center[0] + 240.0, 145.0, lm.center[1] + 180.0), 45.0, 0.0, 0.0, Vec3::new(72.0, 290.0, 72.0)),
                                [0.84, 0.86, 0.90],
                                1.0,
                                [1.0, 0.92, 0.75],
                                night * 0.65,
                                0.22,
                                0.35,
                                0.0,
                                false,
                                TEX_CONCRETE,
                                [3.0, 8.0],
                                0.85,
                            ),
                            false,
                        );
                        // Transamerica glowing glass lantern crown
                        batches.push(
                            MeshKind::Cone,
                            inst(
                                make_transform(Vec3::new(lm.center[0] + 240.0, 296.0, lm.center[1] + 180.0), 45.0, 0.0, 0.0, Vec3::new(14.0, 28.0, 14.0)),
                                [1.0, 0.96, 0.88],
                                1.0,
                                [1.0, 0.95, 0.82],
                                2.4,
                                0.1,
                                0.0,
                                0.0,
                                true,
                            ),
                            false,
                        );
                        // Salesforce Tower (tallest SF obelisk + glowing HDR crown LED ring)
                        batches.push(
                            MeshKind::Skyscraper,
                            inst_tex(
                                make_transform(Vec3::new(lm.center[0] - 180.0, 175.0, lm.center[1] + 220.0), 15.0, 0.0, 0.0, Vec3::new(62.0, 350.0, 62.0)),
                                [0.14, 0.22, 0.34],
                                1.0,
                                [0.45, 0.80, 1.0],
                                night * 0.65,
                                0.06,
                                0.90,
                                0.0,
                                false,
                                TEX_WINDOWS,
                                [3.0, 12.0],
                                0.95,
                            ),
                            false,
                        );
                        batches.push(
                            MeshKind::Cylinder,
                            inst(
                                make_transform(Vec3::new(lm.center[0] - 180.0, 342.0, lm.center[1] + 220.0), 0.0, 0.0, 0.0, Vec3::new(42.0, 22.0, 42.0)),
                                [0.55, 0.82, 1.0],
                                1.0,
                                [0.55, 0.85, 1.0],
                                2.2,
                                0.1,
                                0.0,
                                0.0,
                                true,
                            ),
                            false,
                        );
                        // San Mateo–Hayward / SF Bay Bridge spans across eastern bay (z ~ +2200 & -2600)
                        for &(bx_start, bz_bridge) in &[(2100.0_f32, 2250.0_f32), (2400.0_f32, -2500.0_f32)] {
                            // Main bridge causeway & high steel span deck
                            batches.push(
                                MeshKind::Box,
                                inst_tex(
                                    make_transform(Vec3::new(bx_start + 1200.0, 28.0, bz_bridge), 0.0, 0.0, 0.0, Vec3::new(2600.0, 6.0, 24.0)),
                                    [0.44, 0.46, 0.50],
                                    1.0,
                                    [0.0, 0.0, 0.0],
                                    0.0,
                                    0.6,
                                    0.5,
                                    0.0,
                                    false,
                                    TEX_CONCRETE,
                                    [35.0, 1.0],
                                    0.8,
                                ),
                                false,
                            );
                            // Suspension towers + amber roadway lamps
                            for p in 0..8 {
                                let px = bx_start + 150.0 + p as f32 * 330.0;
                                let is_susp = p == 3 || p == 5;
                                let ph = if is_susp { 145.0 } else { 32.0 };
                                batches.push(
                                    MeshKind::ChamferBox,
                                    inst(
                                        make_transform(Vec3::new(px, ph * 0.5, bz_bridge), 0.0, 0.0, 0.0, Vec3::new(14.0, ph, 26.0)),
                                        [0.58, 0.60, 0.64],
                                        1.0,
                                        [0.0, 0.0, 0.0],
                                        0.0,
                                        0.4,
                                        0.75,
                                        0.0,
                                        false,
                                    ),
                                    false,
                                );
                                // Warm amber highway deck lamp glow
                                batches.push(
                                    MeshKind::Box,
                                    inst(
                                        make_transform(Vec3::new(px, 34.0, bz_bridge), 0.0, 0.0, 0.0, Vec3::new(3.5, 2.0, 18.0)),
                                        [1.0, 0.80, 0.45],
                                        1.0,
                                        [1.0, 0.78, 0.40],
                                        2.2,
                                        0.2,
                                        0.0,
                                        0.0,
                                        true,
                                    ),
                                    false,
                                );
                                if is_susp {
                                    batches.push(
                                        MeshKind::Dome,
                                        inst(
                                            make_transform(Vec3::new(px, ph + 2.5, bz_bridge), 0.0, 0.0, 0.0, Vec3::new(4.0, 4.0, 4.0)),
                                            [1.0, 0.15, 0.12],
                                            1.0,
                                            [1.0, 0.15, 0.12],
                                            3.0,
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
                    "VHHX" => {
                        // Famous Kowloon Checkerboard Hill approach marker (RWY 13 curved turn visual reference!)
                        for r in 0..3 {
                            for c in 0..4 {
                                let col = if (r + c) % 2 == 0 { [0.92, 0.16, 0.14] } else { [0.96, 0.96, 0.96] };
                                batches.push(
                                    MeshKind::Box,
                                    inst(
                                        make_transform(
                                            Vec3::new(-980.0 + c as f32 * 22.0, 118.0 + r as f32 * 18.0, -760.0),
                                            35.0,
                                            -22.0,
                                            0.0,
                                            Vec3::new(22.0, 18.0, 4.0),
                                        ),
                                        col,
                                        1.0,
                                        col,
                                        0.2 + night * 0.4,
                                        0.7,
                                        0.0,
                                        0.0,
                                        false,
                                    ),
                                    false,
                                );
                            }
                        }
                        // Vivid Hong Kong Kowloon HDR Neon Signs
                        for s in 0..8 {
                            let sx = lm.center[0] + ((s as f32 - 3.5) * 110.0);
                            let sz = lm.center[1] + ((s % 3) as f32 - 1.0) * 110.0;
                            let neon_col = match s % 3 {
                                0 => [1.0, 0.18, 0.55],
                                1 => [0.18, 0.88, 1.0],
                                _ => [1.0, 0.72, 0.18],
                            };
                            batches.push(
                                MeshKind::Box,
                                inst(
                                    make_transform(Vec3::new(sx, 75.0 + (s % 4) as f32 * 24.0, sz), 20.0, 0.0, 0.0, Vec3::new(34.0, 8.0, 4.0)),
                                    neon_col,
                                    1.0,
                                    neon_col,
                                    2.8,
                                    0.15,
                                    0.0,
                                    0.0,
                                    true,
                                ),
                                false,
                            );
                        }
                    }
                    "ESUP" => {
                        // Authentic Pajala Nordic Falu-red timber cottages with white trim & pitched roofs
                        for c in 0..8 {
                            let cx = lm.center[0] + (c as f32 - 3.5) * 85.0;
                            let cz = lm.center[1] + ((c % 3) as f32 - 1.0) * 95.0;
                            batches.push(
                                MeshKind::ChamferBox,
                                inst_tex(
                                    make_transform(Vec3::new(cx, 4.2, cz), (c as f32) * 17.0, 0.0, 0.0, Vec3::new(14.0, 7.6, 10.0)),
                                    [0.54, 0.14, 0.12],
                                    1.0,
                                    [1.0, 0.82, 0.45],
                                    0.55 + night * 0.9,
                                    0.68,
                                    0.0,
                                    0.0,
                                    false,
                                    TEX_WINDOWS,
                                    [1.2, 1.0],
                                    0.55,
                                ),
                                false,
                            );
                            batches.push(
                                MeshKind::PitchedRoof,
                                inst(
                                    make_transform(Vec3::new(cx, 10.5, cz), (c as f32) * 17.0, 0.0, 0.0, Vec3::new(15.2, 5.2, 11.2)),
                                    if snow { [0.94, 0.96, 0.99] } else { [0.20, 0.22, 0.24] },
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
                        }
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
                // Detailed Multi-Part Suburban & Urban House Neighborhoods with Paved Street Grid, Garages, Chimneys, Porches, Yard Trees & Streetlamps!
                let cols = (lm.size[0] / 85.0).clamp(4.0, 10.0) as i32;
                let rows = (lm.size[2] / 85.0).clamp(4.0, 10.0) as i32;
                let h_rad = lm.yaw_deg.to_radians();
                let ux = h_rad.cos();
                let uz = h_rad.sin();
                let nx = -h_rad.sin();
                let nz = h_rad.cos();

                // Paved asphalt residential street grid intersecting the blocks
                let span_w = (cols as f32 + 1.0) * 85.0;
                let span_d = (rows as f32 + 1.0) * 85.0;
                for ix in (-cols / 2..=cols / 2).step_by(2) {
                    let sx = lm.center[0] + ux * (ix as f32 * 85.0 + 42.5);
                    let sz = lm.center[1] + uz * (ix as f32 * 85.0 + 42.5);
                    if is_clear_of_pavements(ap, sx, sz, 12.0) {
                        batches.push(
                            MeshKind::Box,
                            inst_tex(
                                make_transform(Vec3::new(sx, 0.03, sz), lm.yaw_deg, 0.0, 0.0, Vec3::new(11.0, 0.06, span_d)),
                                [0.20, 0.21, 0.23],
                                1.0,
                                [0.0, 0.0, 0.0],
                                0.0,
                                0.85,
                                0.0,
                                1.0,
                                false,
                                TEX_ASPHALT,
                                [1.0, 22.0],
                                0.88,
                            ),
                            false,
                        );
                    }
                }
                for iz in (-rows / 2..=rows / 2).step_by(2) {
                    let sx = lm.center[0] + nx * (iz as f32 * 85.0 + 42.5);
                    let sz = lm.center[1] + nz * (iz as f32 * 85.0 + 42.5);
                    if is_clear_of_pavements(ap, sx, sz, 12.0) {
                        batches.push(
                            MeshKind::Box,
                            inst_tex(
                                make_transform(Vec3::new(sx, 0.035, sz), lm.yaw_deg, 0.0, 0.0, Vec3::new(span_w, 0.06, 11.0)),
                                [0.20, 0.21, 0.23],
                                1.0,
                                [0.0, 0.0, 0.0],
                                0.0,
                                0.85,
                                0.0,
                                1.0,
                                false,
                                TEX_ASPHALT,
                                [22.0, 1.0],
                                0.88,
                            ),
                            false,
                        );
                    }
                }

                let wall_palette = [
                    [0.86, 0.82, 0.76],
                    [0.76, 0.82, 0.85],
                    [0.84, 0.70, 0.58],
                    [0.72, 0.76, 0.70],
                    [0.64, 0.34, 0.28],
                ];
                let roof_palette = if snow {
                    [[0.88, 0.91, 0.95], [0.84, 0.88, 0.93], [0.86, 0.89, 0.94]]
                } else if matches!(ap.region, crate::data::airlines::RegionTag::Germany | crate::data::airlines::RegionTag::Switzerland | crate::data::airlines::RegionTag::UK) {
                    [[0.58, 0.26, 0.20], [0.36, 0.34, 0.34], [0.64, 0.32, 0.22]]
                } else {
                    [[0.30, 0.32, 0.36], [0.44, 0.30, 0.22], [0.24, 0.28, 0.33]]
                };
                for ix in -cols / 2..=cols / 2 {
                    for iz in -rows / 2..=rows / 2 {
                        let seed = (ix * 37 + iz * 53).abs() as usize;
                        if seed % 5 == 0 {
                            continue;
                        }
                        let hx = lm.center[0] + ux * (ix as f32 * 85.0) + nx * (iz as f32 * 85.0) + ((seed % 7) as f32 - 3.0) * 3.5;
                        let hz = lm.center[1] + uz * (ix as f32 * 85.0) + nz * (iz as f32 * 85.0) + (((seed / 3) % 7) as f32 - 3.0) * 3.5;
                        if !is_clear_of_pavements(ap, hx, hz, 18.0) {
                            continue;
                        }
                        let hw = 18.0 + (seed % 4) as f32 * 2.5;
                        let hh = 8.4 + (seed % 3) as f32 * 2.4;
                        let hd = 16.0 + ((seed / 2) % 4) as f32 * 2.5;
                        let yaw = if seed % 2 == 0 { lm.yaw_deg } else { lm.yaw_deg + 90.0 };
                        let yrad = yaw.to_radians();
                        let h_ux = yrad.cos();
                        let h_uz = yrad.sin();
                        let h_nx = -yrad.sin();
                        let h_nz = yrad.cos();

                        // 1. Main 2-story residence structure
                        batches.push(
                            MeshKind::ChamferBox,
                            inst_tex(
                                make_transform(Vec3::new(hx, hh * 0.5, hz), yaw, 0.0, 0.0, Vec3::new(hw, hh, hd)),
                                wall_palette[seed % wall_palette.len()],
                                1.0,
                                [1.0, 0.85, 0.55],
                                night * 0.28,
                                0.72,
                                0.0,
                                0.0,
                                false,
                                TEX_WINDOWS,
                                [1.5, 1.0],
                                0.85,
                            ),
                            false,
                        );
                        // 2. Shingled / terracotta Pitched Roof
                        batches.push(
                            MeshKind::PitchedRoof,
                            inst_tex(
                                make_transform(Vec3::new(hx, hh + 3.1, hz), yaw, 0.0, 0.0, Vec3::new(hw * 1.10, 6.2, hd * 1.08)),
                                roof_palette[seed % roof_palette.len()],
                                1.0,
                                [0.0, 0.0, 0.0],
                                0.0,
                                0.84,
                                0.0,
                                0.0,
                                false,
                                TEX_HOUSE_ROOF,
                                [2.0, 2.0],
                                0.90,
                            ),
                            false,
                        );
                        // 3. Attached side garage / wing with contrasting garage door
                        let gx = hx + h_ux * (hw * 0.68);
                        let gz = hz + h_uz * (hw * 0.68);
                        batches.push(
                            MeshKind::ChamferBox,
                            inst_tex(
                                make_transform(Vec3::new(gx, 3.0, gz), yaw, 0.0, 0.0, Vec3::new(hw * 0.52, 6.0, hd * 0.72)),
                                wall_palette[(seed + 1) % wall_palette.len()],
                                1.0,
                                [0.0, 0.0, 0.0],
                                0.0,
                                0.76,
                                0.0,
                                0.0,
                                false,
                                TEX_CONCRETE,
                                [1.5, 1.0],
                                0.75,
                            ),
                            false,
                        );
                        // 4. Brick chimney stack rising through roof ridge
                        if seed % 3 != 0 {
                            batches.push(
                                MeshKind::Box,
                                inst(
                                    make_transform(Vec3::new(hx - h_ux * (hw * 0.24), hh + 4.8, hz - h_uz * (hw * 0.24)), yaw, 0.0, 0.0, Vec3::new(2.2, 5.4, 2.2)),
                                    [0.48, 0.22, 0.18],
                                    1.0,
                                    [0.0, 0.0, 0.0],
                                    0.0,
                                    0.88,
                                    0.0,
                                    0.0,
                                    false,
                                ),
                                false,
                            );
                        }
                        // 5. Front porch canopy & warm porch entry light at dusk/night
                        let px = hx + h_nx * (hd * 0.54);
                        let pz = hz + h_nz * (hd * 0.54);
                        batches.push(
                            MeshKind::Box,
                            inst(
                                make_transform(Vec3::new(px, 3.8, pz), yaw, 0.0, 0.0, Vec3::new(hw * 0.42, 0.5, 3.2)),
                                [0.92, 0.91, 0.89],
                                1.0,
                                [1.0, 0.84, 0.52],
                                night * 0.65,
                                0.6,
                                0.0,
                                0.0,
                                false,
                            ),
                            false,
                        );
                        // 6. Neighborhood shade tree in side yard
                        if seed % 2 == 0 {
                            batches.push(
                                MeshKind::PineTree,
                                inst_tex(
                                    make_transform(Vec3::new(hx - h_ux * (hw * 0.85), 7.5, hz - h_uz * (hw * 0.85)), seed as f32 * 37.0, 0.0, 0.0, Vec3::new(9.5, 15.0, 9.5)),
                                    if snow { [0.24, 0.36, 0.28] } else { [0.16, 0.30, 0.16] },
                                    1.0,
                                    [0.0, 0.0, 0.0],
                                    0.0,
                                    0.88,
                                    0.0,
                                    0.0,
                                    false,
                                    TEX_TERRAIN,
                                    [2.0, 2.0],
                                    0.78,
                                ),
                                false,
                            );
                        }
                        // 7. Streetlamp pole + glowing warm sodium/LED bulb along neighborhood streets
                        if seed % 4 == 1 {
                            let lx = hx + h_nx * (hd * 0.88);
                            let lz = hz + h_nz * (hd * 0.88);
                            batches.push(
                                MeshKind::Cylinder,
                                inst(
                                    make_transform(Vec3::new(lx, 3.8, lz), 0.0, 0.0, 0.0, Vec3::new(0.35, 7.6, 0.35)),
                                    [0.32, 0.34, 0.38],
                                    1.0,
                                    [0.0, 0.0, 0.0],
                                    0.0,
                                    0.4,
                                    0.7,
                                    0.0,
                                    false,
                                ),
                                false,
                            );
                            if night > 0.05 || sim_twilight_glow(night) {
                                batches.push(
                                    MeshKind::Dome,
                                    inst(
                                        make_transform(Vec3::new(lx, 7.7, lz), 0.0, 0.0, 0.0, Vec3::new(1.1, 0.8, 1.1)),
                                        [1.0, 0.86, 0.55],
                                        1.0,
                                        [1.0, 0.80, 0.44],
                                        2.6,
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
                // Iconic 105m Checkerboard Hill with colossal 6x8 illuminated Red/White Checkerboard Board & hill-crest beacons
                batches.push(
                    MeshKind::Cone,
                    inst_tex(
                        make_transform(Vec3::new(lm.center[0], 54.0, lm.center[1]), lm.yaw_deg, 0.0, 0.0, Vec3::new(340.0, 132.0, 340.0)),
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
                let face_rad = (lm.yaw_deg + 90.0).to_radians();
                let ux = face_rad.cos();
                let uz = face_rad.sin();
                let nx = -face_rad.sin();
                let nz = face_rad.cos();
                let board_cx = lm.center[0] + nx * 74.0;
                let board_cz = lm.center[1] + nz * 74.0;
                // Dark concrete retaining wall backing behind the 6x8 checkerboard grid
                batches.push(
                    MeshKind::ChamferBox,
                    inst(
                        make_transform(Vec3::new(board_cx - nx * 3.0, 48.0, board_cz - nz * 3.0), lm.yaw_deg + 90.0, -24.0, 0.0, Vec3::new(76.0, 56.0, 6.0)),
                        [0.14, 0.16, 0.19],
                        1.0,
                        [0.0, 0.0, 0.0],
                        0.0,
                        0.72,
                        0.0,
                        0.0,
                        false,
                    ),
                    false,
                );
                for r in 0..6 {
                    for c in 0..8 {
                        let is_red = (r + c) % 2 == 0;
                        let col = if is_red { [0.94, 0.14, 0.12] } else { [0.97, 0.97, 0.97] };
                        let cu = (c as f32 - 3.5) * 9.0;
                        let cv = (r as f32 - 2.5) * 8.2;
                        let slope_back = -cv * 0.42;
                        batches.push(
                            MeshKind::Box,
                            inst(
                                make_transform(
                                    Vec3::new(board_cx + ux * cu + nx * slope_back, 48.0 + cv * 0.90, board_cz + uz * cu + nz * slope_back),
                                    lm.yaw_deg + 90.0,
                                    -24.0,
                                    0.0,
                                    Vec3::new(8.8, 8.0, 3.2),
                                ),
                                col,
                                1.0,
                                col,
                                0.55 + night * 1.15,
                                0.42,
                                0.0,
                                0.0,
                                false,
                            ),
                            false,
                        );
                    }
                }
                // Twin flashing red hill-crest obstruction strobes atop Checkerboard Hill
                let flash = if (time_s * 2.2).fract() < 0.35 { 5.2 } else { 0.8 };
                for &side in &[-26.0_f32, 26.0_f32] {
                    batches.push(
                        MeshKind::Dome,
                        inst(
                            make_transform(Vec3::new(board_cx + ux * side - nx * 16.0, 82.0, board_cz + uz * side - nz * 16.0), 0.0, 0.0, 0.0, Vec3::new(3.2, 3.2, 3.2)),
                            [1.0, 0.12, 0.10],
                            1.0,
                            [1.0, 0.14, 0.10],
                            flash,
                            0.15,
                            0.0,
                            0.0,
                            true,
                        ),
                        false,
                    );
                }
            }
            LandmarkKind::MaglevTrack => {
                batches.push(
                    MeshKind::Box,
                    inst_tex(
                        make_transform(Vec3::new(lm.center[0], 7.5, lm.center[1]), lm.yaw_deg + 90.0, 0.0, 0.0, Vec3::new(11.0, 2.2, lm.size[0])),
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
                // Concrete T-piers every 75m supporting the elevated Maglev viaduct
                let mr = lm.yaw_deg.to_radians();
                let mx = mr.cos();
                let mz = mr.sin();
                let num_piers = ((lm.size[0] / 75.0) as i32).clamp(6, 36);
                for pi in -num_piers / 2..=num_piers / 2 {
                    let along = pi as f32 * 75.0;
                    batches.push(
                        MeshKind::ChamferBox,
                        inst_tex(
                            make_transform(Vec3::new(lm.center[0] + mx * along, 3.5, lm.center[1] + mz * along), lm.yaw_deg + 90.0, 0.0, 0.0, Vec3::new(9.5, 7.0, 3.2)),
                            [0.64, 0.66, 0.70],
                            1.0,
                            [0.0, 0.0, 0.0],
                            0.0,
                            0.68,
                            0.15,
                            0.0,
                            false,
                            TEX_CONCRETE,
                            [1.0, 2.0],
                            0.75,
                        ),
                        false,
                    );
                }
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

    // Iconic SF Bay Suspension Bridge across NE Bay horizon at KSFO
    if ap.icao == "KSFO" {
        let bx = 2150.0_f32;
        let bz = -1750.0_f32;
        let deck_y = 48.0_f32;
        let bridge_len = 1950.0_f32;
        let red_orange = [0.84, 0.24, 0.14];
        // Main bridge deck & concrete anchor caissons
        batches.push(
            MeshKind::Box,
            inst(make_transform(Vec3::new(bx, deck_y, bz), 14.0, 0.0, 0.0, Vec3::new(bridge_len, 5.0, 26.0)), [0.36, 0.38, 0.42], 1.0, [0.0, 0.0, 0.0], 0.0, 0.65, 0.25, 0.0, false),
            false,
        );
        // Twin stepped Art Deco suspension towers + cross-bracing + glowing aviation warning beacons
        let rad = 14.0_f32.to_radians();
        let tx_dir = rad.cos();
        let tz_dir = -rad.sin();
        for &offset in &[-440.0_f32, 440.0_f32] {
            let cx = bx + tx_dir * offset;
            let cz = bz + tz_dir * offset;
            for &side in &[-10.5_f32, 10.5_f32] {
                let px = cx - tz_dir * side;
                let pz = cz + tx_dir * side;
                batches.push(
                    MeshKind::ChamferBox,
                    inst(make_transform(Vec3::new(px, 88.0, pz), 14.0, 0.0, 0.0, Vec3::new(9.5, 176.0, 9.5)), red_orange, 1.0, [0.0, 0.0, 0.0], 0.0, 0.35, 0.62, 0.0, false),
                    false,
                );
            }
            for &cy in &[76.0_f32, 128.0_f32, 172.0_f32] {
                batches.push(
                    MeshKind::Box,
                    inst(make_transform(Vec3::new(cx, cy, cz), 14.0, 0.0, 0.0, Vec3::new(8.0, 7.5, 24.0)), red_orange, 1.0, [0.0, 0.0, 0.0], 0.0, 0.35, 0.62, 0.0, false),
                    false,
                );
            }
            let blink = ((time_s * 1.8).sin() > 0.1) as u8 as f32;
            batches.push(
                MeshKind::Dome,
                inst(make_transform(Vec3::new(cx, 179.0, cz), 0.0, 0.0, 0.0, Vec3::new(3.2, 3.2, 3.2)), [1.0, 0.16, 0.10], 1.0, [1.0, 0.18, 0.10], 3.8 * blink + night * 1.0, 0.15, 0.0, 0.0, true),
                false,
            );
        }
        // Suspended parabolic catenary cable profile + bridge roadway lights (clamped cleanly within tower-to-anchor span)
        for si in -10i32..=10 {
            let along = (si as f32 / 10.0) * 820.0;
            let px = bx + tx_dir * along;
            let pz = bz + tz_dir * along;
            let cable_y = if along.abs() <= 440.0 {
                let u = along / 440.0;
                deck_y + 10.0 + u * u * 116.0
            } else {
                let u = (1.0 - (along.abs() - 440.0) / 400.0).clamp(0.0, 1.0);
                deck_y + u * u * 126.0
            };
            let h = (cable_y - deck_y).max(2.0);
            batches.push(
                MeshKind::Cylinder,
                inst(make_transform(Vec3::new(px, deck_y + h * 0.5, pz), 0.0, 0.0, 0.0, Vec3::new(1.0, h, 1.0)), red_orange, 1.0, [0.0, 0.0, 0.0], 0.0, 0.4, 0.6, 0.0, false),
                false,
            );
            batches.push(
                MeshKind::Box,
                inst(make_transform(Vec3::new(px, deck_y + 4.5, pz), 14.0, 0.0, 0.0, Vec3::new(3.0, 1.5, 22.0)), [1.0, 0.88, 0.58], 1.0, [1.0, 0.84, 0.50], 1.6 + night * 2.4, 0.2, 0.0, 0.0, true),
                false,
            );
        }
    }
}

fn sim_twilight_glow(night: f32) -> bool {
    night > 0.01
}

/// Painterly multi-tier evergreen / pine tree clusters guarded against runways, taxiways & ocean water
fn push_pine_forests(batches: &mut SceneBatches, ap: &AirportDef, snow: bool) {
    if ap.icao == "KLAS" {
        return;
    }
    let density = match ap.icao {
        "ESUP" | "ESSA" | "LSGG" | "LSZH" | "KSEA" | "EDDI" => 84,
        _ => 48,
    };
    let foliage_col = if snow { [0.24, 0.38, 0.30] } else { [0.15, 0.29, 0.16] };
    for i in 0..density {
        let ang = (i as f32 / density as f32) * std::f32::consts::TAU + ((i % 3) as f32 * 0.11);
        let dist = 880.0 + ((i * 73) % 9) as f32 * 145.0;
        let tx = ang.cos() * dist;
        let tz = ang.sin() * dist;
        if !is_clear_of_pavements(ap, tx, tz, 25.0) {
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

/// External catwalk ring around the cab: grating floor, toe plate, posts + three rails, an access door with exit sign and
/// small wall lamps under the visor roof.
/// How far the cab's sun-visor roof reaches past the glazing (m).
const VISOR_OUT_M: f32 = 1.2;

fn push_tower_balcony(batches: &mut SceneBatches, tw: &crate::data::airports::TowerDef, night: f32) {
    let out_r = balcony_outer_r(tw.cab_radius_m);
    // grating top is flush with the cab floor (no step at the door)
    let floor_y = tw.cab_height_m - 0.03;
    let o = Vec3::new(tw.pos[0], 0.0, tw.pos[2]);
    let n = 48usize;
    let steel = [0.30, 0.32, 0.35];
    let rail_col = [0.88, 0.89, 0.91];
    // the grating starts at the glazing line (the cab carpet / console zone is inside it)
    let in_r = 8.38 * tw.cab_radius_m / 9.0;
    let mid_r = (in_r + out_r) * 0.5;
    let wdt = out_r - in_r;
    for i in 0..n {
        let ang = i as f32 / n as f32 * std::f32::consts::TAU;
        let (sa, ca) = (ang.sin(), -ang.cos());
        let yaw = ang.to_degrees() + 90.0;
        let seg = std::f32::consts::TAU / n as f32;
        // galvanised bar-grating deck panels (30 x 100 mm mesh texture, 0.6 m per repeat), bolted down on two radial joists
        let arc = mid_r * seg * 1.06;
        batches.push(
            MeshKind::Box,
            inst_tex(
                make_transform(o + Vec3::new(sa * mid_r, floor_y, ca * mid_r), yaw, 0.0, 0.0, Vec3::new(wdt, 0.07, arc)),
                [0.92, 0.93, 0.95],
                1.0,
                [0.0; 3],
                0.0,
                0.5,
                0.85,
                0.0,
                false,
                TEX_GRATING,
                [wdt / 0.6, arc / 0.6],
                1.0,
            ),
            false,
        );
        // panel seam: a flat bar between neighbouring grating panels
        batches.push(
            MeshKind::Box,
            inst(make_transform(o + Vec3::new((ang + seg * 0.5).sin() * mid_r, floor_y + 0.037, -(ang + seg * 0.5).cos() * mid_r), (ang + seg * 0.5).to_degrees() + 90.0, 0.0, 0.0, Vec3::new(wdt, 0.006, 0.03)), [0.42, 0.44, 0.46], 1.0, [0.0; 3], 0.0, 0.45, 0.85, 0.0, false),
            false,
        );
        // toe plate
        batches.push(
            MeshKind::Box,
            inst(make_transform(o + Vec3::new(sa * (out_r - 0.03), floor_y + 0.1, ca * (out_r - 0.03)), yaw, 0.0, 0.0, Vec3::new(0.05, 0.16, out_r * seg * 1.03)), steel, 1.0, [0.0; 3], 0.0, 0.5, 0.7, 0.0, false),
            false,
        );
        // posts every other segment
        if i % 2 == 0 {
            batches.push(
                MeshKind::Cylinder,
                inst(make_transform(o + Vec3::new(sa * (out_r - 0.06), floor_y + BALCONY_RAIL_H * 0.5, ca * (out_r - 0.06)), 0.0, 0.0, 0.0, Vec3::new(0.06, BALCONY_RAIL_H, 0.06)), rail_col, 1.0, [0.0; 3], 0.0, 0.35, 0.8, 0.0, false),
                false,
            );
        }
        // top rail (fat), mid rail and knee rail
        for (h, th, wd) in [(BALCONY_RAIL_H, 0.07, 0.07), (BALCONY_RAIL_H * 0.62, 0.035, 0.035), (0.3, 0.035, 0.035)] {
            batches.push(
                MeshKind::Box,
                inst(make_transform(o + Vec3::new(sa * (out_r - 0.06), floor_y + h, ca * (out_r - 0.06)), yaw, 0.0, 0.0, Vec3::new(wd, th, out_r * seg * 1.04)), rail_col, 1.0, [0.0; 3], 0.0, 0.32, 0.8, 0.0, false),
                false,
            );
        }
    }
    // access door through the cab glass: a 1.1 m opening at the door bearing, framed, with the leaf swung open outwards
    let b = BALCONY_DOOR_DEG.to_radians();
    let (sb, cb) = (b.sin(), -b.cos());
    let sc = tw.cab_radius_m / 9.0;
    let rg = (8.5 + (2.0 - 0.85) * 8.0_f32.to_radians().tan()) * sc; // radius of the glazing
    let dp = |tan: f32, y: f32, rad: f32| -> Vec3 { o + Vec3::new(sb * rad + b.cos() * tan, y, cb * rad + b.sin() * tan) };
    let dyaw = BALCONY_DOOR_DEG;
    let frame = [0.10, 0.11, 0.13];
    let fy = tw.cab_height_m;
    for sg in [-1.0f32, 1.0] {
        batches.push(MeshKind::Box, inst(make_transform(dp(sg * 0.575, fy + 1.15, rg), dyaw, 0.0, 0.0, Vec3::new(0.07, 2.3, 0.14)), frame, 1.0, [0.0; 3], 0.0, 0.4, 0.6, 0.0, false), false);
    }
    batches.push(MeshKind::Box, inst(make_transform(dp(0.0, fy + 2.3, rg), dyaw, 0.0, 0.0, Vec3::new(1.22, 0.09, 0.14)), frame, 1.0, [0.0; 3], 0.0, 0.4, 0.6, 0.0, false), false);
    batches.push(MeshKind::Box, inst(make_transform(dp(0.0, fy + 0.005, rg - 0.05), dyaw, 0.0, 0.0, Vec3::new(1.12, 0.02, 0.5)), frame, 1.0, [0.0; 3], 0.0, 0.4, 0.6, 0.0, false), false);
    // open leaf: hinged on the +tangent jamb and swung through 180 degrees so it lies flat against the outside of the glazing
    let leaf_c = dp(0.55 + 0.52, fy + 1.1, rg + 0.14);
    batches.push(MeshKind::Box, inst(make_transform(leaf_c, dyaw, 0.0, 0.0, Vec3::new(1.04, 2.14, 0.04)), [0.05, 0.08, 0.11], 0.5, [0.0; 3], 0.0, 0.05, 0.6, 0.0, false), true);
    batches.push(MeshKind::Box, inst(make_transform(dp(0.55 + 0.52, fy + 1.05, rg + 0.19), dyaw, 0.0, 0.0, Vec3::new(1.08, 2.18, 0.03)), frame, 1.0, [0.0; 3], 0.0, 0.4, 0.6, 0.0, false), false);
    batches.push(MeshKind::Box, inst(make_transform(dp(0.55 + 0.95, fy + 1.0, rg + 0.22), dyaw, 0.0, 0.0, Vec3::new(0.05, 0.04, 0.5)), [0.7, 0.72, 0.75], 1.0, [0.0; 3], 0.0, 0.3, 0.8, 0.0, false), false);
    // lit exit sign above the opening + a lamp lighting the landing
    batches.push(MeshKind::Box, inst(make_transform(dp(0.0, fy + 2.5, rg + 0.1), dyaw, 0.0, 0.0, Vec3::new(0.46, 0.17, 0.05)), [0.05, 0.6, 0.2], 1.0, [0.1, 1.0, 0.3], 1.6 + night * 1.6, 0.4, 0.0, 0.0, true), false);
    // recessed downlights in the visor soffit over the walkway (they used to hang in mid-air below the visor and showed up
    // as floating boxes at the top of the cab glazing): a trim ring flush with the soffit and a lens that glows at dusk/night
    let soffit_y = tw.cab_height_m + 3.85 - 0.95 * 0.5;
    let lamp_r = balcony_glass_r(tw.cab_radius_m) + VISOR_OUT_M - 0.45;
    for i in 0..6 {
        let ang = (BALCONY_DOOR_DEG + 30.0 + i as f32 * 60.0).to_radians();
        let p = o + Vec3::new(ang.sin() * lamp_r, soffit_y - 0.012, -ang.cos() * lamp_r);
        batches.push(MeshKind::Cylinder, inst(make_transform(p, 0.0, 0.0, 0.0, Vec3::new(0.30, 0.03, 0.30)), [0.62, 0.63, 0.65], 1.0, [0.0; 3], 0.0, 0.35, 0.8, 0.0, false), false);
        let lit = 0.15 + night * 3.2;
        batches.push(MeshKind::Cylinder, inst(make_transform(p - Vec3::Y * 0.006, 0.0, 0.0, 0.0, Vec3::new(0.22, 0.03, 0.22)), [1.0, 0.95, 0.85], 1.0, [1.0, 0.84, 0.6], lit, 0.2, 0.0, 0.0, true), false);
        if night > 0.05 {
            airlights::light(batches, p - Vec3::Y * 0.08, [1.0, 0.85, 0.6], 3.0, 0.2, 0.9, 0.12);
        }
    }
}

fn push_tower_structure(batches: &mut SceneBatches, tw: &crate::data::airports::TowerDef, is_current: bool, night: f32, time_s: f32) {
    push_tower_balcony(batches, tw, night);
    let shaft_h = (tw.cab_height_m - 2.6).max(12.0);
    let is_twisted = tw.name.contains("Twisted");

    // the KSFO tower is the real "torch" (shaft + base building from `landmarks`); everywhere else the generic tower
    let ksfo_shaft = tw.id.starts_with("KSFO") && crate::render::landmarks::push_ksfo_tower_shaft(batches, tw.pos, night);
    if !ksfo_shaft {
    // 1. Multi-story Concrete TRACON Operations Base Podium + Glazed Lobby Entrance
    let base_w = tw.cab_radius_m * 2.35;
    batches.push(
        MeshKind::ChamferBox,
        inst_tex(
            make_transform(Vec3::new(tw.pos[0], 4.8, tw.pos[2]), 0.0, 0.0, 0.0, Vec3::new(base_w, 9.6, base_w * 0.85)),
            [0.44, 0.46, 0.49],
            1.0,
            [1.0, 0.88, 0.65],
            night * 0.35,
            0.62,
            0.18,
            0.0,
            false,
            TEX_CONCRETE,
            [4.0, 2.0],
            0.85,
        ),
        false,
    );
    batches.push(
        MeshKind::ChamferBox,
        inst_tex(
            make_transform(Vec3::new(tw.pos[0], 4.4, tw.pos[2] - base_w * 0.43), 0.0, 0.0, 0.0, Vec3::new(base_w * 0.58, 7.6, 1.4)),
            [0.14, 0.22, 0.32],
            1.0,
            [1.0, 0.88, 0.65],
            0.25 + night * 0.8,
            0.06,
            0.82,
            0.0,
            false,
            TEX_WINDOWS,
            [3.0, 2.0],
            0.94,
        ),
        false,
    );

    }
    // 2. Central Reinforced Concrete Core Shaft
    if !ksfo_shaft {
    batches.push(
        MeshKind::Cylinder,
        inst_tex(
            make_transform(Vec3::new(tw.pos[0], shaft_h * 0.5, tw.pos[2]), 0.0, 0.0, 0.0, Vec3::new(tw.cab_radius_m * 0.68, shaft_h, tw.cab_radius_m * 0.68)),
            [0.74, 0.77, 0.82],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.58,
            0.22,
            0.0,
            false,
            TEX_CONCRETE,
            [3.0, (shaft_h / 12.0).max(2.0)],
            0.85,
        ),
        false,
    );

    // 3. 6 Architectural Structural Vertical / Spiral-Twisted Exterior Fins along the Shaft
    let tiers = if is_twisted { 4 } else { 1 };
    for t_idx in 0..tiers {
        let th = shaft_h / tiers as f32;
        let ty = th * (t_idx as f32 + 0.5);
        let twist_deg = if is_twisted { t_idx as f32 * 14.0 } else { 0.0 };
        for f in 0..6 {
            let ang = ((f as f32 / 6.0) * 360.0 + twist_deg).to_radians();
            let fr = tw.cab_radius_m * 0.44;
            let fx = tw.pos[0] + ang.sin() * fr;
            let fz = tw.pos[2] - ang.cos() * fr;
            batches.push(
                MeshKind::ChamferBox,
                inst_tex(
                    make_transform(Vec3::new(fx, ty, fz), ang.to_degrees(), 0.0, 0.0, Vec3::new(1.1, th * 1.03, tw.cab_radius_m * 0.34)),
                    if is_twisted { [0.80, 0.85, 0.92] } else { [0.62, 0.65, 0.70] },
                    1.0,
                    [0.0, 0.0, 0.0],
                    0.0,
                    0.34,
                    0.58,
                    0.0,
                    false,
                    TEX_ENAMEL,
                    [1.0, 3.0],
                    0.80,
                ),
                false,
            );
        }
    }

    }
    // 4. Sub-Cab Mechanical Equipment Deck & Louvered Equipment Collar (the KSFO flare already closes under the cab)
    if !ksfo_shaft {
    batches.push(
        MeshKind::Cylinder,
        inst_tex(
            make_transform(Vec3::new(tw.pos[0], tw.cab_height_m - 1.9, tw.pos[2]), 0.0, 0.0, 0.0, Vec3::new(tw.cab_radius_m * 1.38, 2.2, tw.cab_radius_m * 1.38)),
            [0.26, 0.29, 0.34],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.38,
            0.65,
            0.0,
            false,
            TEX_ENAMEL,
            [5.0, 1.0],
            0.85,
        ),
        false,
    );
    }
    batches.push(
        MeshKind::Cylinder,
        inst_tex(
            make_transform(Vec3::new(tw.pos[0], tw.cab_height_m - 0.6, tw.pos[2]), 0.0, 0.0, 0.0, Vec3::new(tw.cab_radius_m * 2.02, 1.1, tw.cab_radius_m * 2.02)),
            if ksfo_shaft { [0.70, 0.72, 0.74] } else { [0.32, 0.35, 0.40] },
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.38,
            0.52,
            0.0,
            false,
            TEX_ENAMEL,
            [4.0, 1.0],
            0.75,
        ),
        false,
    );
    // balcony support slab: the catwalk floor rests on a steel ring beam + cantilever brackets
    {
        let br = balcony_outer_r(tw.cab_radius_m);
        batches.push(
            MeshKind::Cylinder,
            inst_tex(
                make_transform(Vec3::new(tw.pos[0], tw.cab_height_m - 0.28, tw.pos[2]), 0.0, 0.0, 0.0, Vec3::new(br * 2.0 - 0.1, 0.42, br * 2.0 - 0.1)),
                [0.60, 0.62, 0.65], 1.0, [0.0; 3], 0.0, 0.5, 0.6, 0.0, false, TEX_ENAMEL, [6.0, 1.0], 0.8,
            ),
            false,
        );
        for k in 0..12 {
            let ang = (k as f32 * 30.0 + 15.0).to_radians();
            // radial outrigger under the deck: from inside the cab skirt to just short of the edge beam (it used to poke out past the railing)
            let (r0, r1) = (tw.cab_radius_m * 0.8, br - 0.15);
            let mr = (r0 + r1) * 0.5;
            batches.push(
                MeshKind::Box,
                inst(make_transform(Vec3::new(tw.pos[0] + ang.sin() * mr, tw.cab_height_m - 0.62, tw.pos[2] - ang.cos() * mr), ang.to_degrees() + 90.0, 0.0, 0.0, Vec3::new(r1 - r0, 0.2, 0.14)), [0.2, 0.22, 0.26], 1.0, [0.0; 3], 0.0, 0.5, 0.6, 0.0, false),
                false,
            );
        }
    }
    // 4 VHF/UHF whip antennas mounted on mechanical gallery
    for a in 0..4 {
        let ang = (a as f32 * 90.0 + 45.0).to_radians();
        let ax = tw.pos[0] + ang.sin() * (tw.cab_radius_m * 1.05);
        let az = tw.pos[2] - ang.cos() * (tw.cab_radius_m * 1.05);
        batches.push(
            MeshKind::Cylinder,
            inst(
                make_transform(Vec3::new(ax, tw.cab_height_m + 5.8, az), 0.0, 0.0, 0.0, Vec3::new(0.18, 4.2, 0.18)),
                [0.78, 0.80, 0.84],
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
    }

    // a sun visor 1.2 m past the glazing (it used to cover the whole 3 m catwalk, which kept every sun ray off the cab
    // floor at any sun height): it still cuts the high summer sun, a low or winter sun reaches into the room
    let roof_d = 2.0 * (balcony_glass_r(tw.cab_radius_m) + VISOR_OUT_M);
    // 5. Cantilevered Sun-Visor Roof Overhang + White ASDE-X Geodesic Radome + Rotating Radar Sail
    batches.push(
        MeshKind::Cylinder,
        inst_tex(
            make_transform(Vec3::new(tw.pos[0], tw.cab_height_m + 3.85, tw.pos[2]), 0.0, 0.0, 0.0, Vec3::new(roof_d, 0.95, roof_d)),
            [0.74, 0.77, 0.82],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.40,
            0.45,
            0.0,
            false,
            TEX_CONCRETE,
            [4.0, 1.0],
            0.7,
        ),
        false,
    );
    if !ksfo_shaft {
    batches.push(
        MeshKind::Dome,
        inst_tex(
            make_transform(Vec3::new(tw.pos[0], tw.cab_height_m + 4.35, tw.pos[2]), 0.0, 0.0, 0.0, Vec3::new(4.2, 2.8, 4.2)),
            [0.95, 0.96, 0.98],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.35,
            0.25,
            0.0,
            false,
            TEX_ENAMEL,
            [2.0, 2.0],
            0.6,
        ),
        false,
    );
    batches.push(
        MeshKind::Box,
        inst(
            make_transform(Vec3::new(tw.pos[0], tw.cab_height_m + 6.3, tw.pos[2]), time_s * 75.0, 0.0, 0.0, Vec3::new(4.4, 1.5, 0.85)),
            [0.92, 0.94, 0.96],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.28,
            0.75,
            0.0,
            false,
        ),
        false,
    );
    }
    let blink = ((time_s * 2.0).sin() > 0.2) as u8 as f32;
    batches.push(
        MeshKind::Dome,
        inst(
            make_transform(Vec3::new(tw.pos[0], tw.cab_height_m + if ksfo_shaft { 4.7 } else { 7.5 }, tw.pos[2]), 0.0, 0.0, 0.0, Vec3::new(0.85, 0.85, 0.85)),
            [1.0, 0.12, 0.10],
            1.0,
            [1.0, 0.14, 0.10],
            3.6 * blink + night * 0.8,
            0.15,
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

/// Security (CCTV) workstation against the west glass line: a desk, a bank of small camera monitors on a rack, a main
/// CRT, a PTZ joystick and a chair. The monitors show flickering green-tinted feeds with a REC LED.
fn push_security_desk(batches: &mut SceneBatches, origin: Vec3, r: f32, time_s: f32, night: f32) {
    let base = make_transform(origin + Vec3::new(-0.84 * r, 0.0, 0.19 * r), 270.0, 0.0, 0.0, Vec3::ONE);
    let bx = |b: &mut SceneBatches, p: [f32; 3], sz: [f32; 3], rgb: [f32; 3], rough: f32, metal: f32| {
        b.push(MeshKind::Box, inst(base * make_transform(Vec3::from(p), 0.0, 0.0, 0.0, Vec3::from(sz)), rgb, 1.0, [0.0; 3], 0.0, rough, metal, 0.0, false), false);
    };
    let em = |b: &mut SceneBatches, xf: Mat4, rgb: [f32; 3], k: f32| {
        b.push(MeshKind::Box, inst(xf, [rgb[0] * 0.25, rgb[1] * 0.25, rgb[2] * 0.25], 1.0, rgb, k, 0.15, 0.0, 0.0, true), false);
    };
    // desk carcass, top, kick plate, keyboard shelf
    bx(batches, [0.0, 0.36, 0.0], [2.30, 0.70, 0.90], [0.10, 0.11, 0.13], 0.55, 0.3);
    bx(batches, [0.0, 0.73, 0.02], [2.36, 0.05, 0.96], [0.05, 0.055, 0.065], 0.35, 0.2);
    bx(batches, [0.0, 0.05, 0.46], [2.20, 0.10, 0.04], [0.02, 0.02, 0.02], 0.8, 0.0);
    // equipment rack behind the desk: side cheeks and a back panel carrying the monitor wall
    bx(batches, [0.0, 1.55, -0.40], [2.36, 1.30, 0.07], [0.05, 0.055, 0.06], 0.45, 0.4);
    for sg in [-1.0f32, 1.0] {
        bx(batches, [sg * 1.17, 1.15, -0.2], [0.06, 2.15, 0.46], [0.08, 0.085, 0.09], 0.5, 0.4);
    }
    bx(batches, [0.0, 2.27, -0.2], [2.4, 0.06, 0.46], [0.08, 0.085, 0.09], 0.5, 0.4);
    // 2 x 4 wall of small camera monitors
    for row in 0..2 {
        for col in 0..4 {
            let k = (row * 4 + col) as f32;
            let (cx, cy) = (-0.84 + col as f32 * 0.56, 1.30 + row as f32 * 0.52);
            let mxf = base * make_transform(Vec3::new(cx, cy, -0.355), 0.0, 0.0, 0.0, Vec3::new(0.52, 0.40, 0.05));
            batches.push(MeshKind::Box, inst(mxf, [0.03, 0.03, 0.035], 1.0, [0.0; 3], 0.0, 0.4, 0.2, 0.0, false), false);
            // each screen has its own flicker / roll; a few drop out now and then
            let fl = 0.78 + 0.22 * (time_s * (7.0 + k * 1.3) + k).sin() * (time_s * 2.1 + k * 2.0).sin();
            let drop = ((time_s * 0.31 + k * 1.7).sin() > 0.93) as i32 as f32;
            let tint = if (row + col) % 3 == 0 { [0.20, 0.85, 0.60] } else if (row + col) % 3 == 1 { [0.30, 0.80, 0.42] } else { [0.18, 0.70, 0.72] };
            let g = (0.55 + 0.35 * (1.0 - night * 0.3)) * fl * (1.0 - 0.8 * drop);
            let sxf = base * make_transform(Vec3::new(cx, cy, -0.326), 0.0, 0.0, 0.0, Vec3::new(0.46, 0.34, 0.012));
            em(batches, sxf, tint, g * 1.0);
            // scanline roll bar across the glass
            let roll = (time_s * (0.35 + 0.05 * k) + k * 0.31).fract();
            let bxf = base * make_transform(Vec3::new(cx, cy - 0.17 + roll * 0.34, -0.318), 0.0, 0.0, 0.0, Vec3::new(0.46, 0.035, 0.012));
            em(batches, bxf, [tint[0] * 0.5, tint[1] * 0.5, tint[2] * 0.5], 0.9);
            // REC LED
            let on = ((time_s * 0.9 + k * 0.37).fract() < 0.55) as i32 as f32;
            let lxf = base * make_transform(Vec3::new(cx + 0.21, cy + 0.16, -0.318), 0.0, 0.0, 0.0, Vec3::new(0.025, 0.025, 0.012));
            em(batches, lxf, [1.0, 0.1, 0.08], 0.3 + 2.4 * on);
        }
    }
    // main CRT on the desk (beige tube body, angled glass) with the selected-feed picture
    bx(batches, [0.0, 0.76, -0.12], [0.34, 0.04, 0.30], [0.14, 0.14, 0.15], 0.6, 0.3);
    bx(batches, [0.0, 1.00, -0.14], [0.70, 0.46, 0.42], [0.62, 0.60, 0.55], 0.6, 0.0);
    bx(batches, [0.0, 0.98, -0.30], [0.60, 0.40, 0.18], [0.55, 0.53, 0.49], 0.6, 0.0);
    let mfl = 0.85 + 0.15 * (time_s * 11.0).sin() * (time_s * 3.3).sin();
    let main = base * make_transform(Vec3::new(0.0, 1.00, 0.0705), 0.0, -4.0, 0.0, Vec3::new(0.52, 0.34, 0.012));
    em(batches, main, [0.28, 0.95, 0.62], 1.7 * mfl);
    let sweep = (time_s * 0.4).fract();
    let sw = base * make_transform(Vec3::new(0.0, 1.17 - sweep * 0.34, 0.077), 0.0, -4.0, 0.0, Vec3::new(0.52, 0.04, 0.012));
    em(batches, sw, [0.14, 0.5, 0.33], 1.0);
    // keyboard, mouse pad, PTZ joystick with its button pad, mug
    bx(batches, [0.0, 0.765, 0.28], [0.52, 0.02, 0.17], [0.07, 0.07, 0.08], 0.6, 0.1);
    bx(batches, [0.5, 0.757, 0.26], [0.22, 0.006, 0.19], [0.03, 0.05, 0.09], 0.9, 0.0);
    bx(batches, [-0.62, 0.77, 0.22], [0.26, 0.04, 0.26], [0.10, 0.10, 0.11], 0.5, 0.4);
    bx(batches, [-0.62, 0.84, 0.22], [0.05, 0.12, 0.05], [0.04, 0.04, 0.045], 0.5, 0.2);
    batches.push(MeshKind::Cylinder, inst(base * make_transform(Vec3::new(-0.62, 0.915, 0.22), 0.0, 0.0, 0.0, Vec3::new(0.07, 0.07, 0.07)), [0.10, 0.10, 0.11], 1.0, [0.0; 3], 0.0, 0.4, 0.1, 0.0, false), false);
    for (i, c) in [[0.2, 0.9, 0.3], [0.95, 0.75, 0.15], [0.9, 0.2, 0.15]].iter().enumerate() {
        em(batches, base * make_transform(Vec3::new(-0.72 + i as f32 * 0.08, 0.797, 0.30), 0.0, 0.0, 0.0, Vec3::new(0.035, 0.012, 0.035)), *c, 0.6 + 0.8 * ((time_s * 1.7 + i as f32).sin() > 0.0) as i32 as f32);
    }
    batches.push(MeshKind::Cylinder, inst(base * make_transform(Vec3::new(0.9, 0.82, 0.14), 0.0, 0.0, 0.0, Vec3::new(0.085, 0.14, 0.085)), [0.92, 0.92, 0.9], 1.0, [0.0; 3], 0.0, 0.4, 0.0, 0.0, false), false);
    // pixel-font SECURITY plate over the monitor wall, legible from the operator side
    let text = "SECURITY";
    let px = 0.032;
    let mut cx = -(text.len() as f32 * 6.0 - 1.0) * px * 0.5;
    for ch in text.chars() {
        for (ry, bits) in airlights::glyph(ch).iter().enumerate() {
            for c in 0..5 {
                if bits & (1 << (4 - c)) != 0 {
                    let xf = base * make_transform(Vec3::new(cx + c as f32 * px, 2.12 - ry as f32 * px, -0.16), 0.0, 0.0, 0.0, Vec3::new(px * 0.95, px * 0.95, 0.02));
                    em(batches, xf, [0.25, 0.95, 0.55], 1.3);
                }
            }
        }
        cx += 6.0 * px;
    }
    // swivel chair pulled up to the desk (slightly turned)
    put_model_local(batches, "tower_chair", base * make_transform(Vec3::new(-0.15, 0.0, 1.05), 15.0, 0.0, 0.0, Vec3::ONE), night);
}

fn put_model_local(batches: &mut SceneBatches, name: &str, xf: Mat4, night: f32) {
    push_model(batches, name, xf, None, &Pose::STATIC, night);
}

/// Control tower cab interior. The static furniture lives in `assets/models/tower_*.glb` (authored by
/// `tools/tower_models.py` at a reference cab radius of 9 m and stretched in the horizontal plane by `r / 9`); this
/// function places those models and draws the live parts (windows, ATC screens, LEDs, coffee, donuts, light-gun
/// lens, alarm glow, colleagues).
fn push_tower_cab_interior(batches: &mut SceneBatches, sim: &Simulation, tx: f32, ty: f32, tz: f32, r: f32, time_s: f32, night: f32) {
    let origin = Vec3::new(tx, ty, tz);
    let s = r / 9.0;
    let sv = Vec3::new(s, 1.0, s);
    let edge_r = (r * 0.84).max(4.4); // same clamp as TowerSim::sync_to_cab_radius
    let sb = edge_r / 7.56; // bay models are authored at an arc radius of 7.56 m
    let sbv = Vec3::new(sb, 1.0, sb);
    let pose = Pose::STATIC;
    let put = |b: &mut SceneBatches, name: &str, xf: Mat4| {
        push_model(b, name, xf, None, &pose, night);
    };
    // thin emissive ATC screen quad (live texture) placed through a parent transform
    // Colleagues' screens animate in the shader (pmode 90..99 = per-screen seed taken from the screen's position)
    let screen = |b: &mut SceneBatches, xf: Mat4, tint: [f32; 3], glow: f32| {
        let p = xf.w_axis;
        let seed = ((p.x * 7.13 + p.z * 3.71 + p.y * 1.37).abs() * 10.0) as i32 % 10;
        b.push(
            MeshKind::Box,
            inst_tex(xf, [0.95, 0.97, 1.0], 1.0, tint, glow, 0.08, 0.2, 90.0 + seed as f32, true, TEX_ATC_SCREEN, [1.0, 1.0], 1.0),
            false,
        );
    };
    // the player's own position (LOCAL) shows the live radar / strips picture of the ATC computer (render/livescreen.rs)
    let live_screen = |b: &mut SceneBatches, xf: Mat4, glow: f32| {
        b.push(
            MeshKind::Box,
            inst_tex(xf, [0.95, 0.97, 1.0], 1.0, [0.10, 0.16, 0.24], glow, 0.08, 0.2, 0.0, true, TEX_LIVE_SCREEN, [1.0, 1.0], 1.0),
            false,
        );
    };

    // --- static shell: floor, walls / knee wall, mullions, ceiling with troffers and the light-gun housing ---
    put(batches, "tower_floor", make_transform(origin + Vec3::new(0.0, 0.03, 0.0), 0.0, 0.0, 0.0, sv));
    put(batches, "tower_shell", make_transform(origin, 0.0, 0.0, 0.0, sv));

    // --- glazing: 20 sloped panes (alpha follows the blind tint) ---
    {
        let n = 20;
        let tilt = 8.0_f32.to_radians();
        let rho = (8.5 + (2.0 - 0.85) * tilt.tan()) * s;
        let w = 2.0 * rho * (std::f32::consts::PI / n as f32).tan() * 1.0;
        let door_deg = BALCONY_DOOR_DEG;
        let half_door_deg = (0.55 / rho).to_degrees();
        let tint_a = 0.025 + sim.tower.blinds_tint * 0.45;
        for k in 0..n {
            let a_deg = k as f32 / n as f32 * 360.0;
            let hw = 180.0 / n as f32;
            // pieces of this pane as angular spans; the pane that contains the door bearing is split around the opening
            let dd = (door_deg - a_deg + 540.0).rem_euclid(360.0) - 180.0;
            let spans: Vec<(f32, f32)> = if dd.abs() < hw {
                vec![(-hw, dd - half_door_deg), (dd + half_door_deg, hw)]
            } else {
                vec![(-hw, hw)]
            };
            for (lo, hi) in spans {
                if hi - lo < 0.2 {
                    continue;
                }
                let ac = (a_deg + (lo + hi) * 0.5).to_radians();
                let wp = if (hi - lo - 2.0 * hw).abs() < 1e-3 { w } else { 2.0 * rho * ((hi - lo) * 0.5).to_radians().tan() };
                batches.push(
                    MeshKind::Box,
                    inst(
                        make_transform(origin + Vec3::new(ac.sin() * rho, 2.0, -ac.cos() * rho), ac.to_degrees(), -8.0, 0.0, Vec3::new(wp, 2.32, 0.02)),
                        [0.82, 0.92, 1.0],
                        tint_a,
                        [0.0, 0.0, 0.0],
                        0.0,
                        0.02,
                        0.12,
                        8.0, // pattern 8 = rain-beaded cab glazing (see shader.wgsl)
                        true,
                    ),
                    true,
                );
            }
        }
    }

    // --- overhead instrument pods with live screens ---
    for &pod_deg in &[-30.0_f32, 0.0, 30.0] {
        let prad = pod_deg.to_radians();
        let pxf = make_transform(origin + Vec3::new(prad.sin() * edge_r, 3.06, -prad.cos() * edge_r), pod_deg, 16.0, 0.0, Vec3::ONE);
        put(batches, "tower_pod", pxf);
        for &ox in &[-0.76_f32, 0.0, 0.76] {
            let tint = if ox.abs() < 0.1 { [0.22, 0.82, 1.0] } else { [1.0, 0.68, 0.24] };
            screen(batches, pxf * make_transform(Vec3::new(ox, -0.02, 0.116), 0.0, 0.0, 0.0, Vec3::new(0.64, 0.20, 0.008)), tint, 1.4);
        }
    }

    // --- deck slab under the cab floor and balcony grating ---
    let segs = 10;
    // Exterior Perimeter Catwalk Steel Deck & Stanchion Guardrail around the Tower Cab
    let cat_r = r * 1.18;
    batches.push(
        MeshKind::Cylinder,
        inst_tex(
            make_transform(origin + Vec3::new(0.0, -0.08, 0.0), 0.0, 0.0, 0.0, Vec3::new(cat_r * 2.0, 0.10, cat_r * 2.0)),
            [0.32, 0.35, 0.40],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.55,
            0.72,
            0.0,
            false,
            TEX_CONCRETE,
            [5.0, 5.0],
            0.75,
        ),
        false,
    );
    // (the old decagon guard rail that used to stand here cut straight chords across the balcony walkway; the real
    // railing is drawn with the grating in `push_tower_balcony`)
    let _ = segs;

    // --- console bays: horseshoe of workstations from -87 to +87 degrees; each position gets its own sign / kit ---
    const TOP_Y: f32 = 0.745;
    for &bay_deg in &[-87.0_f32, -58.0, -29.0, 0.0, 29.0, 58.0] {
        let brad = bay_deg.to_radians();
        let bpos = origin + Vec3::new(brad.sin() * edge_r, 0.0, -brad.cos() * edge_r);
        let bxf = make_transform(bpos, bay_deg, 0.0, 0.0, sbv);
        if bay_deg.abs() < 65.0 {
            put(batches, "tower_bay", bxf);
            // main STARS display + VCCS touch panel
            let main_xf = bxf * make_transform(Vec3::new(0.0, 1.005, -0.133), 0.0, -10.0, 0.0, Vec3::new(0.77, 0.38, 0.012));
            if bay_deg == 0.0 {
                // same transform the computer UI is fitted to (sim::tower::main_screen_xf)
                let _ = main_xf;
                let tw = &sim.current_airport().towers[sim.state.current_tower_idx % sim.current_airport().towers.len()];
                live_screen(batches, crate::sim::tower::main_screen_xf(tw), 0.30);
            } else {
                screen(batches, main_xf, [0.10, 0.26, 0.44], 0.42);
            }
            screen(batches, bxf * make_transform(Vec3::new(-0.82, 0.885, -0.082), -14.0, -24.0, 0.0, Vec3::new(0.30, 0.20, 0.01)), [1.0, 0.72, 0.25], 1.0);
            let (label, kit) = match bay_deg as i32 {
                -58 => ("tower_lbl_clearance", 1),
                -29 => ("tower_lbl_ground", 2),
                0 => ("tower_lbl_local", 3),
                29 => ("tower_lbl_tower", 4),
                _ => ("tower_lbl_fdm", 1),
            };
            match kit {
                1 => put(batches, "tower_printer", bxf * make_transform(Vec3::new(0.98, TOP_Y, -0.1), -10.0, 0.0, 0.0, Vec3::ONE)),
                2 => {
                    // ground: ASDE-X surface-movement display
                    let m2 = bxf * make_transform(Vec3::new(0.98, TOP_Y, -0.08), -12.0, 0.0, 0.0, Vec3::ONE);
                    put(batches, "tower_mon2", m2);
                    screen(batches, m2 * make_transform(Vec3::new(0.0, 0.26, -0.013), 0.0, -10.0, 0.0, Vec3::new(0.77, 0.38, 0.012)), [0.10, 0.45, 0.22], 0.6);
                }
                3 => {
                    // local: second, larger radar display
                    let m2 = bxf * make_transform(Vec3::new(1.12, TOP_Y, -0.06), -14.0, 0.0, 0.0, Vec3::splat(1.3));
                    put(batches, "tower_mon2", m2);
                    live_screen(batches, m2 * make_transform(Vec3::new(0.0, 0.26, -0.013), 0.0, -10.0, 0.0, Vec3::new(0.77, 0.38, 0.012)), 0.34);
                }
                _ => {
                    let m2 = bxf * make_transform(Vec3::new(0.98, TOP_Y, -0.08), -12.0, 0.0, 0.0, Vec3::ONE);
                    put(batches, "tower_mon2", m2);
                    screen(batches, m2 * make_transform(Vec3::new(0.0, 0.26, -0.013), 0.0, -10.0, 0.0, Vec3::new(0.77, 0.38, 0.012)), [0.22, 0.40, 0.55], 0.45);
                }
            }
            let lr = edge_r + 0.6 * s;
            put(batches, label, make_transform(origin + Vec3::new(brad.sin() * lr, 2.72, -brad.cos() * lr), bay_deg, 0.0, 0.0, Vec3::ONE));
        } else {
            put(batches, "tower_bay_wing", bxf);
        }
    }

    // --- flight-data desk (two seats behind it) and the strip-marking island, either side of the aisle ---
    {
        let dxf = make_transform(origin + Vec3::new(-3.3 * s, 0.0, -0.9 * s), 12.0, 0.0, 0.0, Vec3::ONE);
        put(batches, "tower_supdesk", dxf);
        for &sx in &[-0.62_f32, 0.62] {
            screen(batches, dxf * make_transform(Vec3::new(sx, 1.108, -0.17), 0.0, -8.0, 0.0, Vec3::new(0.55, 0.31, 0.01)), [0.10, 0.26, 0.44], 0.45);
            put(batches, "tower_chair", dxf * make_transform(Vec3::new(sx * 0.95, 0.0, 1.05), if sx < 0.0 { 14.0 } else { -20.0 }, 0.0, 0.0, Vec3::ONE));
        }
        let sp = origin + Vec3::new(-3.3 * s, 2.72, -0.9 * s);
        put(batches, "tower_lbl_fdm", make_transform(sp, 12.0, 0.0, 0.0, Vec3::ONE));
        put(batches, "tower_island", make_transform(origin + Vec3::new(3.3 * s, 0.0, -0.9 * s), -12.0, 0.0, 0.0, Vec3::ONE));
    }

    push_security_desk(batches, origin, r, time_s, night);

    // DFL_COLLIDE=1: debug overlay of every cab-local cell the player cannot stand on (red) - ghost-collision hunting
    {
        use std::sync::OnceLock;
        static ON: OnceLock<bool> = OnceLock::new();
        if *ON.get_or_init(|| std::env::var("DFL_COLLIDE").is_ok()) {
            let rr = crate::sim::tower::balcony_outer_r(r) + 0.5;
            let n = (rr / 0.2) as i32;
            for ix in -n..=n {
                for iz in -n..=n {
                    let (x, z) = (ix as f32 * 0.2, iz as f32 * 0.2);
                    if x * x + z * z > rr * rr {
                        continue;
                    }
                    let walk = crate::sim::tower::balcony_walkable(r, x, z);
                    let blocked = walk && (x * x + z * z).sqrt() <= (r - 1.4).max(3.5) && crate::sim::tower::cab_blocked(r, x, z, &[]);
                    if walk && !blocked {
                        continue;
                    }
                    let col = if blocked { [1.0, 0.1, 0.1] } else { [0.1, 0.3, 1.0] };
                    batches.push(
                        MeshKind::Box,
                        inst(make_transform(origin + Vec3::new(x, 0.06, z), 0.0, 0.0, 0.0, Vec3::new(0.17, 0.012, 0.17)), col, 1.0, col, 1.2, 0.3, 0.0, 0.0, true),
                        false,
                    );
                }
            }
        }
    }

    // --- task chairs (the centre one follows the seated player's swivel) ---
    let center_chair_yaw = if sim.tower.seated_in_chair { sim.tower.yaw_deg + sim.tower.chair_spin_deg } else { 0.0 };
    for &ch_deg in &[-29.0_f32, 0.0, 29.0] {
        let ch_rad = ch_deg.to_radians();
        let ch_r = edge_r - 1.15;
        let cyaw = if ch_deg.abs() < 0.5 { center_chair_yaw } else { ch_deg * 0.55 };
        put(batches, "tower_chair", make_transform(origin + Vec3::new(ch_rad.sin() * ch_r, 0.0, -ch_rad.cos() * ch_r), cyaw, 0.0, 0.0, Vec3::ONE));
    }

    // --- coffee station ---
    let coffee_x = -r * 0.38;
    let coffee_z = r * 0.34;
    let cxf = make_transform(origin + Vec3::new(coffee_x, 0.0, coffee_z), 0.0, 0.0, 0.0, Vec3::ONE);
    put(batches, "tower_coffee", cxf);
    let brewing = sim.tower.coffee_brewing_s > 0.0;
    batches.push(
        MeshKind::Box,
        inst(
            cxf * make_transform(Vec3::new(-0.36, 1.2, -0.122), 0.0, 0.0, 0.0, Vec3::new(0.30, 0.025, 0.008)),
            [1.0, 0.55, 0.15],
            1.0,
            [1.0, 0.45, 0.08],
            if brewing { 2.2 } else { 0.3 },
            0.3,
            0.0,
            0.0,
            true,
        ),
        false,
    );
    if brewing {
        for p in 0..4 {
            let rise = ((time_s * 1.4 + p as f32 * 0.25) % 1.0) * 0.7;
            batches.push(
                MeshKind::Dome,
                inst(
                    make_transform(origin + Vec3::new(coffee_x - 0.5, 1.42 + rise, coffee_z - 0.12), 0.0, 0.0, 0.0, Vec3::new(0.16, 0.16, 0.16)),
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
    // pink donut box with the remaining donuts
    let db = cxf * make_transform(Vec3::new(0.62, 0.99, 0.0), 12.0, 0.0, 0.0, Vec3::ONE);
    batches.push(
        MeshKind::Box,
        inst(db * make_transform(Vec3::ZERO, 0.0, 0.0, 0.0, Vec3::new(0.46, 0.04, 0.36)), [0.96, 0.62, 0.74], 1.0, [0.0, 0.0, 0.0], 0.0, 0.7, 0.0, 0.0, false),
        false,
    );
    for d in 0..(sim.tower.donuts_remaining as usize).min(6) {
        let col = (d % 3) as f32 - 1.0;
        let row = (d / 3) as f32 - 0.5;
        let d_col = if d % 2 == 0 { [0.96, 0.48, 0.68] } else { [0.38, 0.22, 0.14] };
        batches.push(
            MeshKind::Cylinder,
            inst(db * make_transform(Vec3::new(col * 0.13, 0.04, row * 0.13), 0.0, 0.0, 0.0, Vec3::new(0.10, 0.035, 0.10)), d_col, 1.0, [0.0, 0.0, 0.0], 0.0, 0.45, 0.0, 0.0, false),
            false,
        );
    }

    // --- watch commander's double-L desk on the back wall (the elevator core was removed), briefing podium, pillar ---
    {
        let zd = crate::sim::tower::cmd_desk_z(r);
        let cxf = make_transform(origin + Vec3::new(0.0, 0.0, zd), 0.0, 0.0, 0.0, Vec3::ONE);
        put(batches, "tower_cmddesk", cxf);
        for &(sx, a) in &[(0.0_f32, 0.0_f32), (-0.78, 24.0), (0.78, -24.0)] {
            let ar = a.to_radians();
            let p = Vec3::new(sx + 0.017 * ar.sin(), 1.13, -0.12 + 0.017 * ar.cos());
            screen(batches, cxf * make_transform(p, -a, -8.0, 0.0, Vec3::new(0.60, 0.36, 0.01)), [0.10, 0.26, 0.44], 0.45);
        }
        put(batches, "tower_chair", cxf * make_transform(Vec3::new(0.0, 0.0, 0.95), 0.0, 0.0, 0.0, Vec3::ONE));
        put(batches, "tower_lbl_cmdr", make_transform(origin + Vec3::new(-0.3, 2.72, zd - 0.45), 180.0, 0.0, 0.0, Vec3::ONE));
        // stairwell head-house east of the desk, fire door facing the room (-Z); the leaf swings out into the cab
        // while the stairwell menu is open (sim::tower::stair_pos / STAIR_HALF)
        let sp = crate::sim::tower::stair_pos(r);
        let sxf = make_transform(origin + Vec3::new(sp[0], 0.0, sp[1]), 0.0, 0.0, 0.0, Vec3::ONE);
        put(batches, "tower_stairhouse", sxf);
        let o = sim.tower.stair_door_open.clamp(0.0, 1.0);
        let swing = -100.0 * (o * o * (3.0 - 2.0 * o));
        let half_d = crate::sim::tower::STAIR_HALF[1];
        put(batches, "tower_stair_door", sxf * make_transform(Vec3::new(-0.49, 0.0, -half_d + 0.035), swing, 0.0, 0.0, Vec3::ONE));
        // STAIRS lettering on the green exit-sign panel over the door, read from the room (viewer looks along +Z,
        // so the text runs towards -X)
        let text = "STAIRS";
        let px = 0.0134;
        let mut cx = (text.len() as f32 * 6.0 - 1.0) * px * 0.5;
        for ch in text.chars() {
            for (ry, bits) in airlights::glyph(ch).iter().enumerate() {
                for c in 0..5 {
                    if bits & (1 << (4 - c)) != 0 {
                        let lp = Vec3::new(cx - c as f32 * px, 2.32 + 0.047 - ry as f32 * px, -half_d - 0.077);
                        batches.push(MeshKind::Box, inst(sxf * make_transform(lp, 0.0, 0.0, 0.0, Vec3::new(px * 0.92, px * 0.92, 0.004)), [0.95, 1.0, 0.95], 1.0, [0.9, 1.0, 0.9], 1.6, 0.4, 0.0, 0.0, false), false);
                    }
                }
            }
            cx -= 6.0 * px;
        }
    }
    let podxf = make_transform(origin + Vec3::new(2.05, 0.0, r * 0.46 - 1.35), 168.0, 0.0, 0.0, Vec3::ONE);
    put(batches, "tower_podium", podxf);
    screen(batches, podxf * make_transform(Vec3::new(0.0, 1.19, -0.038), 0.0, -32.0, 0.0, Vec3::new(0.46, 0.31, 0.008)), [0.22, 0.72, 1.0], 0.95);
    put(batches, "tower_pillar", make_transform(origin + Vec3::new(r * 0.42, 0.0, r * 0.32), 0.0, 0.0, 0.0, Vec3::ONE));
    let alarm_glow = if sim.tower.alarm_flash_s > 0.0 && ((time_s * 8.0).sin() > 0.0) { 2.0 } else { 0.25 };
    for &(zo, yw) in &[(0.178_f32, 0.0_f32), (-0.178, 180.0)] {
        batches.push(
            MeshKind::Box,
            inst(
                make_transform(origin + Vec3::new(r * 0.42, 1.4, r * 0.32 + zo), yw, 0.0, 0.0, Vec3::new(0.16, 0.12, 0.012)),
                [0.88, 0.12, 0.12],
                1.0,
                [1.0, 0.1, 0.1],
                alarm_glow,
                0.3,
                0.2,
                0.0,
                true,
            ),
            false,
        );
    }

    // --- equipment racks (blinking LEDs), strip printer bench ---
    for &a_deg in &[152.0_f32, 172.0, 218.0, 242.0] {
        let a = a_deg.to_radians();
        let rad = r * 0.86;
        let rxf = make_transform(origin + Vec3::new(a.sin() * rad, 0.0, -a.cos() * rad), a_deg, 0.0, 0.0, Vec3::ONE);
        put(batches, "tower_rack", rxf);
        for k in 0..9 {
            let blink = ((time_s * (0.7 + 0.31 * k as f32) + a_deg).sin() > 0.2) as i32 as f32;
            let col = if k % 3 == 0 { [0.2, 1.0, 0.35] } else if k % 3 == 1 { [1.0, 0.7, 0.2] } else { [0.3, 0.7, 1.0] };
            batches.push(
                MeshKind::Box,
                inst(
                    rxf * make_transform(Vec3::new(((k % 2) as f32 - 0.5) * 0.4, 0.3 + k as f32 * 0.19, 0.42), 0.0, 0.0, 0.0, Vec3::new(0.035, 0.02, 0.012)),
                    col,
                    1.0,
                    col,
                    0.4 + blink * 2.4,
                    0.3,
                    0.0,
                    0.0,
                    true,
                ),
                false,
            );
        }
    }
    {
        let a = 196.0_f32.to_radians();
        put(batches, "tower_bench", make_transform(origin + Vec3::new(a.sin() * r * 0.8, 0.0, -a.cos() * r * 0.8), 196.0, 0.0, 0.0, Vec3::ONE));
    }

    // --- desk props: binoculars, light gun, fern ---
    {
        let bw = |deg: f32, lx: f32, ly: f32, lz: f32| -> Vec3 {
            let b = deg.to_radians();
            let y = b;
            origin + Vec3::new(b.sin() * edge_r, 0.0, -b.cos() * edge_r) + Vec3::new(lx * sb * y.cos() + lz * sb * -y.sin(), ly, lx * sb * y.sin() + lz * sb * y.cos())
        };
        put(batches, "tower_binoculars", make_transform(bw(29.0, 1.2, 0.745, 0.12), 29.0 - 12.0, 0.0, 0.0, Vec3::ONE));
        let lg_p = bw(-29.0, -1.2, 0.745, 0.12);
        put(batches, "tower_lightgun", make_transform(lg_p, -29.0 + 8.0, 0.0, 0.0, Vec3::ONE));
        let lg_col = match sim.tower.light_gun_color {
            LightGunColor::Green => [0.1, 1.0, 0.3],
            LightGunColor::Red => [1.0, 0.15, 0.12],
            LightGunColor::White => [1.0, 1.0, 0.95],
        };
        let lg_yaw = (-29.0_f32 + 8.0).to_radians();
        let lens = lg_p + Vec3::new(lg_yaw.sin(), 0.0, -lg_yaw.cos()) * 0.305 + Vec3::new(0.0, 0.12, 0.0);
        batches.push(
            MeshKind::Cylinder,
            inst(
                make_transform(lens, -29.0 + 8.0, 90.0, 0.0, Vec3::new(0.14, 0.012, 0.14)),
                lg_col,
                1.0,
                lg_col,
                if sim.tower.light_gun_flash_s > 0.0 { 3.0 } else { 0.4 },
                0.2,
                0.0,
                0.0,
                true,
            ),
            false,
        );
    }
    // --- colleagues (articulated, working / walking: sim/colwork.rs) ---
    for col in &sim.tower.colleagues {
        crate::render::crew::colleague(batches, col, origin, time_s, night);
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
        GroundVehicleKind::CrewBuggy => (Vec3::new(1.5, 1.5, 2.9), [0.95, 0.95, 0.96]),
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

    let model_name = match v.kind {
        GroundVehicleKind::PushbackTug => "tug",
        GroundVehicleKind::StairTruck => "stair_truck",
        GroundVehicleKind::PaxBus => "pax_bus",
        GroundVehicleKind::BaggageTractor => "bag_tractor",
        GroundVehicleKind::FuelTruck => "fuel_truck",
        GroundVehicleKind::CargoLoader => "cargo_loader",
        GroundVehicleKind::ToiletTruck => "toilet_truck",
        GroundVehicleKind::DeIceTruck => "deice_truck",
        GroundVehicleKind::FireTruck => "fire_truck",
        GroundVehicleKind::Ambulance => "ambulance",
        GroundVehicleKind::AirportShuttle => "shuttle_van",
        GroundVehicleKind::CrewBuggy => "crew_buggy",
    };
    let has_model = push_veh_model(batches, model_name, pos, v.heading_deg);
    if !has_model {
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

    }

    if v.lift_height_m > 0.1 && (!has_model || v.kind == GroundVehicleKind::DeIceTruck) {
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
        let mut bags_left = v.bags as i32;
        for (ci, c) in v.carts.iter().enumerate() {
            let cr = c[2].to_radians();
            let (sf, cf) = (cr.sin(), -cr.cos());
            if !push_veh_model(batches, "bag_cart", Vec3::new(c[0], 0.0, c[1]), c[2]) {
                batches.push(MeshKind::Box, inst(make_transform(Vec3::new(c[0], 0.62, c[1]), c[2], 0.0, 0.0, Vec3::new(1.9, 0.55, 3.0)), [0.42, 0.45, 0.50], 1.0, [0.0, 0.0, 0.0], 0.0, 0.5, 0.3, 0.0, false), false);
            }
            // stacked suitcases
            let per = if ci == 0 { 12 } else { 10 };
            let n = bags_left.clamp(0, per);
            bags_left -= per;
            for k in 0..n {
                let col = k as usize + ci * 5 + v.id as usize;
                let row = k / 4;
                let col_i = k % 4;
                let lx = ((col_i % 2) as f32 - 0.5) * 0.85;
                let lz = ((col_i / 2) as f32 - 0.5) * 1.15 + (row as f32 % 2.0) * 0.18;
                let palette = [[0.10, 0.11, 0.13], [0.62, 0.12, 0.10], [0.16, 0.26, 0.48], [0.30, 0.30, 0.33], [0.46, 0.34, 0.20]];
                batches.push(
                    MeshKind::ChamferBox,
                    inst(
                        make_transform(
                            Vec3::new(c[0] + cr.cos() * lx + sf * lz, 1.2 + row as f32 * 0.46, c[1] + cr.sin() * lx + cf * lz),
                            c[2] + (col as f32 * 37.0) % 12.0 - 6.0, 0.0, 0.0, Vec3::new(0.72, 0.44, 0.52),
                        ),
                        palette[col % palette.len()], 1.0, [0.0, 0.0, 0.0], 0.0, 0.55, 0.05, 0.0, false,
                    ),
                    false,
                );
            }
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

    if v.kind == GroundVehicleKind::CargoLoader && v.lift_height_m > 0.2 {
        // inclined conveyor belt reaching the cargo door, with bags riding up it
        let r = v.heading_deg.to_radians();
        let (fx, fz) = (r.sin(), -r.cos());
        let tilt = (v.lift_height_m / 2.9) * 17.0;
        let belt_c = Vec3::new(pos.x + fx * 4.1, 1.5 + v.lift_height_m * 0.62, pos.z + fz * 4.1);
        push_model(batches, "loader_belt", make_transform(Vec3::new(pos.x + fx * 1.6, 1.45, pos.z + fz * 1.6), v.heading_deg, tilt, 0.0, Vec3::ONE), None, &Pose::STATIC, 0.0);
        let _ = (belt_c, time_s);
    }
    if v.kind == GroundVehicleKind::CrewBuggy {
        // seated driver + passenger and a little roof canopy
        let r = v.heading_deg.to_radians();
        let _ = r;
        batches.push(
            MeshKind::Box,
            inst(make_transform(pos + Vec3::new(0.0, 2.05, 0.0), v.heading_deg, 0.0, 0.0, Vec3::new(1.5, 0.07, 2.2)), [0.92, 0.93, 0.95], 1.0, [0.0, 0.0, 0.0], 0.0, 0.4, 0.2, 0.0, false),
            false,
        );
    }

    airlights::vehicle_lights(
        batches,
        pos,
        v.heading_deg,
        size.x * 0.5,
        size.z * 0.5,
        size.y + 0.35,
        v.speed_mps > 0.3,
        matches!(v.kind, GroundVehicleKind::FireTruck | GroundVehicleKind::Ambulance),
        v.beacon_on || matches!(v.kind, GroundVehicleKind::FireTruck | GroundVehicleKind::Ambulance) && v.speed_mps > 0.3,
        v.id,
        false,
    );
}

fn push_aircraft(batches: &mut SceneBatches, ac: &Aircraft, time_s: f32, night: f32) {
    let len = ac.aircraft_type.length_m();
    let span = ac.aircraft_type.wingspan_m();
    let diam = (len * 0.095).clamp(1.6, 7.2);
    let model = crate::render::models::get(ac.aircraft_type.model_name());
    let body_y = match model {
        Some(m) => m.meta.axis,
        None => if ac.gear_down { diam * 0.85 } else { 0.0 },
    };
    let root = Vec3::new(ac.pos[0], ac.pos[1] + body_y, ac.pos[2]);
    // authored model: pivot about the fuselage axis so pitch/bank look right
    let model_xf = Mat4::from_translation(root) * make_transform(Vec3::ZERO, ac.heading_deg, ac.pitch_deg, ac.bank_deg, Vec3::ONE) * Mat4::from_translation(Vec3::new(0.0, -body_y, 0.0));
    if model.is_some() {
        push_model(batches, ac.aircraft_type.model_name(), model_xf, Some(&livery_for(ac)), &Pose::for_aircraft(ac, time_s), night);
    }

    let rad = ac.heading_deg.to_radians();
    let fx = rad.sin();
    let fz = -rad.cos();
    let rx = rad.cos();
    let rz = rad.sin();

    // Soft ground contact shadow when close to ground
    if model.is_none() && ac.pos[1] < 24.0 {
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

    if model.is_none() {
    // Glossy Clearcoat Fuselage with Panel Seams & Cabin Window Strip!
    batches.push(
        MeshKind::Fuselage,
        inst_tex(
            make_transform(root, ac.heading_deg, ac.pitch_deg, ac.bank_deg, Vec3::new(diam, diam, len)),
            ac.primary_rgb,
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.14,
            0.34,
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

    }

    // Full external lighting rig: nav / double-flash strobes / beacons / landing lights with glare and ground pools
    airlights::aircraft_lights(batches, ac, model.map(|m| &m.meta), model_xf, root, len, span, diam);

    if model.is_none() {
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

    }

    // (engine fire / gear sparks / tyre smoke / crash fire are particles: see render/fx.rs)
    if ac.emergency == EmergencyKind::RadioBlackout {
        let nordo_pulse = if (time_s * 3.0).fract() < 0.4 { 4.8 } else { 1.0 };
        batches.push(
            MeshKind::Dome,
            inst(
                make_transform(root + Vec3::new(0.0, diam * 1.25, 0.0), 0.0, 0.0, 0.0, Vec3::new(2.8, 2.8, 2.8)),
                [1.0, 0.22, 0.12],
                0.9,
                [1.0, 0.24, 0.12],
                nordo_pulse,
                0.2,
                0.0,
                0.0,
                true,
            ),
            false,
        );
    }

    if ac.landing_lights && (night > 0.02 || ac.pos[1] > 5.0) {
        // Subtle volumetric landing light beam: real landing lights are nearly invisible in clear air, only a faint
        // scatter haze, stronger in fog / rain
        let nose = root + Vec3::new(fx * (len * 0.48), -0.3, fz * (len * 0.48));
        let beam_alpha = (0.05 * night + 0.012) * (1.0 + 2.0 * airlights::haze());
        batches.push(
            MeshKind::Cone,
            inst(
                make_transform(nose + Vec3::new(fx * 40.0, -4.0, fz * 40.0), ac.heading_deg, 96.0, 0.0, Vec3::new(14.0, 80.0, 14.0)),
                [1.0, 0.96, 0.84],
                beam_alpha,
                [1.0, 0.95, 0.80],
                1.8,
                0.3,
                0.0,
                7.0,
                true,
            ),
            true,
        );
    }
    // High-speed approach / climbout wingtip aerodynamic vapor trails so distant aircraft stand out in the sky!
    if ac.pos[1] > 18.0 && ac.speed_kts > 110.0 {
        for side in [-1.0_f32, 1.0] {
            let trail_pos = root + Vec3::new(rx * (span * 0.48 * side) - fx * (len * 0.85), diam * 0.22, rz * (span * 0.48 * side) - fz * (len * 0.85));
            batches.push(
                MeshKind::Cylinder,
                inst(
                    make_transform(trail_pos, ac.heading_deg, ac.pitch_deg + 90.0, 0.0, Vec3::new(0.45, len * 1.4, 0.45)),
                    [0.94, 0.97, 1.0],
                    0.18,
                    [0.94, 0.97, 1.0],
                    0.25,
                    0.6,
                    0.0,
                    0.0,
                    true,
                ),
                true,
            );
        }
    }
}

fn push_airside_shuttle_van(batches: &mut SceneBatches, pos: [f32; 3], heading_deg: f32, night: f32, time_s: f32) {
    let base = Vec3::new(pos[0], 0.0, pos[2]);
    let size = Vec3::new(2.7, 2.5, 7.6);
    let rad = heading_deg.to_radians();
    let fx = rad.sin();
    let fz = -rad.cos();
    let rx = rad.cos();
    let rz = rad.sin();

    // Soft ground shadow
    batches.push(
        MeshKind::Box,
        inst(
            make_transform(base + Vec3::new(0.0, 0.05, 0.0), heading_deg, 0.0, 0.0, Vec3::new(size.x * 1.18, 0.02, size.z * 1.12)),
            [0.04, 0.05, 0.07],
            0.46,
            [0.0, 0.0, 0.0],
            0.0,
            1.0,
            0.0,
            0.0,
            true,
        ),
        true,
    );
    // Crisp white & navy Airport Ops shuttle chassis
    batches.push(
        MeshKind::VehicleBody,
        inst_tex(
            make_transform(base + Vec3::new(0.0, size.y * 0.5 + 0.35, 0.0), heading_deg, 0.0, 0.0, size),
            [0.94, 0.96, 0.99],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.22,
            0.45,
            0.0,
            false,
            TEX_ENAMEL,
            [1.0, 1.5],
            0.85,
        ),
        false,
    );
    // Navy FAA stripe along lower hull
    batches.push(
        MeshKind::ChamferBox,
        inst(
            make_transform(base + Vec3::new(-fx * 0.35, 1.05, -fz * 0.35), heading_deg, 0.0, 0.0, Vec3::new(size.x * 1.02, 0.36, size.z * 0.82)),
            [0.08, 0.24, 0.56],
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.28,
            0.35,
            0.0,
            false,
        ),
        false,
    );
    // Tinted panoramic shuttle side windows + windshield band
    batches.push(
        MeshKind::ChamferBox,
        inst(
            make_transform(base + Vec3::new(fx * 0.55, 2.02, fz * 0.55), heading_deg, 0.0, 0.0, Vec3::new(size.x * 0.96, 0.72, size.z * 0.68)),
            [0.10, 0.16, 0.24],
            1.0,
            [0.16, 0.32, 0.48],
            0.28 + night * 0.35,
            0.08,
            0.85,
            0.0,
            false,
        ),
        false,
    );
    // 4 Rubber wheels + silver hubs
    for &sx in &[-1.0_f32, 1.0] {
        for &sz in &[-1.0_f32, 1.0] {
            let wp = base + Vec3::new(rx * (size.x * 0.45 * sx) + fx * (size.z * 0.32 * sz), 0.44, rz * (size.x * 0.45 * sx) + fz * (size.z * 0.32 * sz));
            batches.push(
                MeshKind::Cylinder,
                inst(
                    make_transform(wp, heading_deg, 0.0, 90.0, Vec3::new(0.86, 0.34, 0.86)),
                    [0.09, 0.10, 0.12],
                    1.0,
                    [0.0, 0.0, 0.0],
                    0.0,
                    0.82,
                    0.05,
                    0.0,
                    false,
                ),
                false,
            );
        }
    }
    // Dual blazing headlights & red brake tail lights + flashing amber roof strobe beacon
    for &sx in &[-0.85_f32, 0.85] {
        let hl = base + Vec3::new(fx * (size.z * 0.49) + rx * sx, 0.92, fz * (size.z * 0.49) + rz * sx);
        batches.push(
            MeshKind::Dome,
            inst(make_transform(hl, 0.0, 0.0, 0.0, Vec3::new(0.28, 0.24, 0.28)), [1.0, 0.96, 0.82], 1.0, [1.0, 0.96, 0.82], 3.8, 0.1, 0.0, 0.0, true),
            false,
        );
        let tl = base + Vec3::new(-fx * (size.z * 0.49) + rx * sx, 0.98, -fz * (size.z * 0.49) + rz * sx);
        batches.push(
            MeshKind::Dome,
            inst(make_transform(tl, 0.0, 0.0, 0.0, Vec3::new(0.26, 0.22, 0.26)), [1.0, 0.12, 0.10], 1.0, [1.0, 0.14, 0.10], 2.6, 0.15, 0.0, 0.0, true),
            false,
        );
    }
    let beacon_on = if (time_s * 3.4).fract() < 0.35 { 5.2 } else { 0.4 };
    batches.push(
        MeshKind::Dome,
        inst(
            make_transform(base + Vec3::new(fx * 0.9, size.y + 0.42, fz * 0.9), 0.0, 0.0, 0.0, Vec3::new(0.42, 0.32, 0.42)),
            [1.0, 0.65, 0.10],
            1.0,
            [1.0, 0.65, 0.10],
            beacon_on,
            0.12,
            0.0,
            0.0,
            true,
        ),
        false,
    );
}

/// Ambient cutscene dressing: arrivals/departures on the runway, kerbside traffic, ramp crews.
fn push_cutscene_props(batches: &mut SceneBatches, ap: &AirportDef, props: &crate::sim::tower::CutsceneProps, time_s: f32, night: f32) {
    use rand::SeedableRng;
    use crate::sim::aircraft::FlightPhase;
    for pa in &props.aircraft {
        let mut rng = rand::rngs::StdRng::seed_from_u64(pa.seed as u64 * 7919 + 13);
        let mut ac = crate::sim::aircraft::spawn_aircraft(&mut rng, 9500 + pa.seed, ap, true, 0, String::new());
        ac.aircraft_type = if pa.heavy { crate::data::airlines::AircraftType::B777 } else { crate::data::airlines::AircraftType::A320 };
        ac.phase = if pa.rollout { FlightPhase::LandingRollout } else if pa.pos[1] > 3.0 && pa.heavy { FlightPhase::Climbout } else { FlightPhase::FinalApproach };
        ac.pos = pa.pos;
        ac.heading_deg = pa.hdg;
        ac.pitch_deg = pa.pitch;
        ac.bank_deg = pa.bank;
        ac.gear_down = pa.gear_down;
        ac.landing_lights = true;
        ac.speed_kts = if pa.rollout { 80.0 } else { 140.0 };
        push_aircraft(batches, &ac, time_s, night);
    }
    for v in &props.vehicles {
        let lv = Livery { primary: v.paint, secondary: v.paint, tail: v.paint, pattern: 0 };
        let xf = make_transform(Vec3::new(v.pos[0], v.pos[1], v.pos[2]), v.hdg, 0.0, 0.0, Vec3::ONE);
        push_model(batches, v.model, xf, Some(&lv), &Pose::STATIC, night);
    }
    for p in &props.crew {
        push_person(batches, Vec3::new(p.pos[0], p.pos[1], p.pos[2]), p.hdg, p.shirt, p.bob, p.carrying);
    }
}

fn push_ending_formation(batches: &mut SceneBatches, poses: &[([f32; 3], f32, f32)], time_s: f32, night: f32) {
    let livery = [
        ([0.96, 0.97, 0.99], [0.12, 0.34, 0.72], [0.95, 0.72, 0.16]),
        ([0.95, 0.96, 0.98], [0.16, 0.56, 0.84], [0.22, 0.68, 0.92]),
        ([0.95, 0.96, 0.98], [0.76, 0.18, 0.22], [0.92, 0.28, 0.24]),
    ];
    for (idx, &(pos, hdg_deg, bank_deg)) in poses.iter().enumerate() {
        let (fus_col, wing_col, tail_col) = livery[idx % livery.len()];
        let len = if idx == 0 { 44.0 } else { 36.0 };
        let span = if idx == 0 { 42.0 } else { 35.0 };
        let diam = len * 0.095;
        let root = Vec3::from(pos);
        let rad = hdg_deg.to_radians();
        let fx = rad.sin();
        let fz = -rad.cos();
        let rx = rad.cos();
        let rz = rad.sin();

        batches.push(
            MeshKind::Fuselage,
            inst_tex(make_transform(root, hdg_deg, -2.5, bank_deg, Vec3::new(diam, diam, len)), fus_col, 1.0, [0.0, 0.0, 0.0], 0.0, 0.14, 0.38, 0.0, false, TEX_FUSELAGE, [1.0, 1.0], 0.95),
            false,
        );
        batches.push(
            MeshKind::SweptWing,
            inst_tex(make_transform(root + Vec3::new(0.0, -diam * 0.12, 0.0), hdg_deg, -2.5, bank_deg, Vec3::new(span, diam * 0.52, len * 0.42)), wing_col, 1.0, [0.0, 0.0, 0.0], 0.0, 0.28, 0.50, 0.0, false, TEX_ENAMEL, [3.0, 2.0], 0.72),
            false,
        );
        let tail_offset = Vec3::new(-fx * (len * 0.38), diam * 0.22, -fz * (len * 0.38));
        batches.push(
            MeshKind::TailFin,
            inst_tex(make_transform(root + tail_offset, hdg_deg, -2.5, bank_deg, Vec3::new(diam * 0.4, diam * 1.9, len * 0.18)), tail_col, 1.0, tail_col, 0.25 + night * 0.35, 0.28, 0.40, 0.0, false, TEX_ENAMEL, [1.0, 1.0], 0.68),
            false,
        );
        for side in [-1.0_f32, 1.0] {
            let eng = root + Vec3::new(rx * (span * 0.20 * side), -diam * 0.32, rz * (span * 0.20 * side));
            batches.push(
                MeshKind::EngineNacelle,
                inst(make_transform(eng, hdg_deg, -2.5, bank_deg, Vec3::new(diam * 0.45, diam * 0.45, len * 0.14)), [0.84, 0.86, 0.90], 1.0, [0.0, 0.0, 0.0], 0.0, 0.25, 0.72, 0.0, false),
                false,
            );
            // Celebratory wingtip contrail/smoke ribbons trailing aft!
            let trail_col = if idx == 0 { [1.0, 0.82, 0.32] } else { tail_col };
            let strobe = if ((time_s * 3.0 + idx as f32 * 0.4).fract()) < 0.25 { 4.2 } else { 1.1 };
            let tip = root + Vec3::new(rx * (span * 0.49 * side), diam * 0.18, rz * (span * 0.49 * side));
            batches.push(
                MeshKind::Dome,
                inst(make_transform(tip, 0.0, 0.0, 0.0, Vec3::new(0.7, 0.6, 0.7)), [1.0, 0.96, 0.85], 1.0, trail_col, strobe, 0.15, 0.0, 0.0, true),
                false,
            );
            let trail_pos = tip - Vec3::new(fx * 58.0, -1.2, fz * 58.0);
            batches.push(
                MeshKind::Cylinder,
                inst(make_transform(trail_pos, hdg_deg, 88.0, 0.0, Vec3::new(0.85, 115.0, 0.85)), trail_col, 0.32, trail_col, 0.85, 0.5, 0.0, 0.0, true),
                true,
            );
        }
    }
}

fn is_clear_of_runways(ap: &AirportDef, x: f32, z: f32, margin: f32) -> bool {
    for rw in ap.runways {
        let rad = rw.heading_deg.to_radians();
        let fx = rad.sin();
        let fz = -rad.cos();
        let rx = rad.cos();
        let rz = rad.sin();
        let dx = x - rw.center[0];
        let dz = z - rw.center[1];
        let along = (dx * fx + dz * fz).abs();
        let cross = (dx * rx + dz * rz).abs();
        if along < rw.length_m * 0.5 + margin + 40.0 && cross < rw.width_m * 0.5 + margin + 35.0 {
            return false;
        }
    }
    true
}

fn push_populated_terminal_fleet(
    batches: &mut SceneBatches,
    ap: &AirportDef,
    live_aircraft: &[Aircraft],
    night: f32,
    time_s: f32,
) {
    // Real-world airline livery palette: (fuselage, wings/trim, tailfin)
    let liveries = [
        ([0.96, 0.97, 0.99], [0.10, 0.28, 0.62], [0.10, 0.28, 0.68]), // United blue/white
        ([0.96, 0.97, 0.98], [0.12, 0.20, 0.44], [0.76, 0.14, 0.20]), // Delta navy/red
        ([0.84, 0.86, 0.90], [0.12, 0.34, 0.70], [0.80, 0.16, 0.18]), // American metallic
        ([0.96, 0.96, 0.97], [0.06, 0.30, 0.34], [0.08, 0.48, 0.46]), // Alaska/Cathay teal
        ([0.95, 0.96, 0.98], [0.08, 0.18, 0.42], [0.95, 0.72, 0.10]), // Lufthansa gold/navy
        ([0.12, 0.34, 0.72], [0.86, 0.24, 0.16], [0.92, 0.68, 0.12]), // Southwest bold
        ([0.96, 0.96, 0.98], [0.10, 0.24, 0.54], [0.14, 0.40, 0.78]), // ANA/Air France blue
    ];

    let mut total_spawned = 0usize;
    for (t_idx, term) in ap.terminals.iter().enumerate() {
        if matches!(term.style, TerminalStyle::ThemeBuilding) {
            continue;
        }
        let rad = term.yaw_deg.to_radians();
        let ux = rad.cos();
        let uz = rad.sin();
        let nx = -rad.sin();
        let nz = rad.cos();

        // High-mast apron floodlight poles flanking every concourse
        for &end_sign in &[-1.0_f32, 1.0] {
            let mx = term.center[0] + ux * (term.size[0] * 0.46 * end_sign) + nx * (term.size[2] * 0.68);
            let mz = term.center[1] + uz * (term.size[0] * 0.46 * end_sign) + nz * (term.size[2] * 0.68);
            if is_clear_of_runways(ap, mx, mz, 25.0) {
                batches.push(
                    MeshKind::Cylinder,
                    inst(make_transform(Vec3::new(mx, 12.0, mz), 0.0, 0.0, 0.0, Vec3::new(0.45, 24.0, 0.45)), [0.52, 0.55, 0.60], 1.0, [0.0, 0.0, 0.0], 0.0, 0.32, 0.78, 0.0, false),
                    false,
                );
                batches.push(
                    MeshKind::Box,
                    inst(make_transform(Vec3::new(mx, 24.2, mz), term.yaw_deg, 0.0, 0.0, Vec3::new(4.2, 0.9, 1.2)), [1.0, 0.95, 0.85], 1.0, [1.0, 0.92, 0.72], 2.2 + night * 2.4, 0.15, 0.0, 0.0, true),
                    false,
                );
            }
        }

        if total_spawned >= 14 {
            continue;
        }
        let long_span = term.size[0].max(term.size[2]);
        let along_ux = if term.size[0] >= term.size[2] { ux } else { nx };
        let along_uz = if term.size[0] >= term.size[2] { uz } else { nz };
        let out_nx = if term.size[0] >= term.size[2] { nx } else { ux };
        let out_nz = if term.size[0] >= term.size[2] { nz } else { uz };
        let depth_half = if term.size[0] >= term.size[2] { term.size[2] * 0.5 } else { term.size[0] * 0.5 };

        let stand_count = ((long_span / 62.0).floor() as usize).clamp(1, 4);
        for s_idx in 0..stand_count {
            if total_spawned >= 14 {
                break;
            }
            for &side_sign in &[-1.0_f32, 1.0_f32] {
                if total_spawned >= 14 {
                    break;
                }
                let u_frac = if stand_count == 1 { 0.0 } else { (s_idx as f32 / (stand_count - 1) as f32) * 2.0 - 1.0 };
                let along_off = u_frac * (long_span * 0.36);
                let out_dist = depth_half + 42.0;
                let gx = term.center[0] + along_ux * along_off + out_nx * (out_dist * side_sign);
                let gz = term.center[1] + along_uz * along_off + out_nz * (out_dist * side_sign);

                if !is_clear_of_runways(ap, gx, gz, 48.0) {
                    continue;
                }
                let too_close_live = live_aircraft.iter().any(|ac| {
                    let dx = ac.pos[0] - gx;
                    let dz = ac.pos[2] - gz;
                    dx * dx + dz * dz < 72.0 * 72.0
                });
                if too_close_live {
                    continue;
                }

                // Nose faces toward terminal facade
                let nose_dir_x = -out_nx * side_sign;
                let nose_dir_z = -out_nz * side_sign;
                let hdg_deg = nose_dir_x.atan2(-nose_dir_z).to_degrees();
                let rad_j = hdg_deg.to_radians();
                let fx = rad_j.sin();
                let fz = -rad_j.cos();
                let rx = rad_j.cos();
                let rz = rad_j.sin();

                let is_wide = (s_idx + t_idx) % 2 == 0;
                let len = if is_wide { 58.0_f32 } else { 39.0_f32 };
                let span = if is_wide { 56.0_f32 } else { 35.0_f32 };
                let diam = len * 0.095;
                let body_y = diam * 0.85;
                let root = Vec3::new(gx, body_y, gz);
                let (fus_col, wing_col, tail_col) = liveries[(total_spawned + t_idx) % liveries.len()];

                // Ground contact shadow
                batches.push(
                    MeshKind::Box,
                    inst(make_transform(Vec3::new(gx, 0.06, gz), hdg_deg, 0.0, 0.0, Vec3::new(span * 0.72, 0.02, len * 0.85)), [0.04, 0.05, 0.07], 0.45, [0.0, 0.0, 0.0], 0.0, 1.0, 0.0, 0.0, true),
                    true,
                );
                // Airliner fuselage, windshield, swept wings, horizontal tail, livery tailfin & twin engines
                batches.push(
                    MeshKind::Fuselage,
                    inst_tex(make_transform(root, hdg_deg, 0.0, 0.0, Vec3::new(diam, diam, len)), fus_col, 1.0, [0.0, 0.0, 0.0], 0.0, 0.14, 0.34, 0.0, false, TEX_FUSELAGE, [1.0, 1.0], 0.95),
                    false,
                );
                batches.push(
                    MeshKind::ChamferBox,
                    inst(make_transform(root + Vec3::new(fx * (len * 0.39), diam * 0.22, fz * (len * 0.39)), hdg_deg, 18.0, 0.0, Vec3::new(diam * 0.62, diam * 0.20, len * 0.06)), [0.07, 0.11, 0.18], 1.0, [0.1, 0.25, 0.45], 0.3, 0.10, 0.85, 0.0, false),
                    false,
                );
                batches.push(
                    MeshKind::SweptWing,
                    inst_tex(make_transform(root + Vec3::new(0.0, -diam * 0.12, 0.0), hdg_deg, 0.0, 0.0, Vec3::new(span, diam * 0.55, len * 0.42)), wing_col, 1.0, [0.0, 0.0, 0.0], 0.0, 0.28, 0.50, 0.0, false, TEX_ENAMEL, [3.0, 2.0], 0.70),
                    false,
                );
                let tail_off = Vec3::new(-fx * (len * 0.38), diam * 0.22, -fz * (len * 0.38));
                batches.push(
                    MeshKind::SweptWing,
                    inst(make_transform(root + tail_off, hdg_deg, 0.0, 0.0, Vec3::new(span * 0.34, diam * 0.28, len * 0.16)), wing_col, 1.0, [0.0, 0.0, 0.0], 0.0, 0.30, 0.45, 0.0, false),
                    false,
                );
                batches.push(
                    MeshKind::TailFin,
                    inst_tex(make_transform(root + tail_off, hdg_deg, 0.0, 0.0, Vec3::new(diam * 0.4, diam * 1.9, len * 0.18)), tail_col, 1.0, tail_col, 0.18 + night * 0.45, 0.28, 0.38, 0.0, false, TEX_ENAMEL, [1.0, 1.0], 0.65),
                    false,
                );
                for &side in &[-1.0_f32, 1.0_f32] {
                    batches.push(
                        MeshKind::EngineNacelle,
                        inst(make_transform(root + Vec3::new(rx * (span * 0.19 * side), -diam * 0.32, rz * (span * 0.19 * side)), hdg_deg, 0.0, 0.0, Vec3::new(diam * 0.45, diam * 0.45, len * 0.14)), [0.82, 0.84, 0.88], 1.0, [0.0, 0.0, 0.0], 0.0, 0.26, 0.72, 0.0, false),
                        false,
                    );
                }

                // Docked telescoping glass jetbridge from terminal wall to port forward cabin door
                let term_edge_x = term.center[0] + along_ux * (along_off - 4.0) + out_nx * (depth_half * side_sign);
                let term_edge_z = term.center[1] + along_uz * (along_off - 4.0) + out_nz * (depth_half * side_sign);
                let door_x = gx + fx * (len * 0.24) - rx * (diam * 0.55);
                let door_z = gz + fz * (len * 0.24) - rz * (diam * 0.55);
                let jdx = door_x - term_edge_x;
                let jdz = door_z - term_edge_z;
                let jlen = (jdx * jdx + jdz * jdz).sqrt().clamp(8.0, 32.0);
                let jhdg = jdx.atan2(-jdz).to_degrees();
                batches.push(
                    MeshKind::ChamferBox,
                    inst_tex(make_transform(Vec3::new((term_edge_x + door_x) * 0.5, 4.6, (term_edge_z + door_z) * 0.5), jhdg, 0.0, 0.0, Vec3::new(2.8, 2.5, jlen)), [0.46, 0.58, 0.70], 1.0, [1.0, 0.9, 0.7], night * 0.45 + 0.12, 0.14, 0.68, 0.0, false, TEX_WINDOWS, [3.0, 1.0], 0.82),
                    false,
                );

                // Pushback tug parked right ahead of the nose gear
                let tug_x = gx + fx * (len * 0.56);
                let tug_z = gz + fz * (len * 0.56);
                batches.push(
                    MeshKind::VehicleBody,
                    inst_tex(make_transform(Vec3::new(tug_x, 0.95, tug_z), hdg_deg, 0.0, 0.0, Vec3::new(2.6, 1.4, 4.8)), [0.95, 0.74, 0.12], 1.0, [0.0, 0.0, 0.0], 0.0, 0.34, 0.35, 0.0, false, TEX_ENAMEL, [1.0, 1.0], 0.78),
                    false,
                );
                // Flashing red aircraft anti-collision beacon on top fuselage
                let b_on = if ((time_s * 1.4 + total_spawned as f32 * 0.37).fract()) < 0.22 { 4.2 } else { 0.0 };
                batches.push(
                    MeshKind::Dome,
                    inst(make_transform(root + Vec3::new(0.0, diam * 0.55, 0.0), 0.0, 0.0, 0.0, Vec3::new(0.45, 0.45, 0.45)), [1.0, 0.14, 0.10], 1.0, [1.0, 0.14, 0.10], b_on, 0.15, 0.0, 0.0, true),
                    false,
                );

                total_spawned += 1;
            }
        }
    }
}




fn hash_str(s: &str) -> u32 {
    let mut h: u32 = 2166136261;
    for b in s.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(16777619);
    }
    h
}

fn push_person(batches: &mut SceneBatches, pos: Vec3, heading: f32, shirt: [f32; 3], bob: f32, carrying: bool) {
    batches.push(
        MeshKind::Cylinder,
        inst(make_transform(Vec3::new(pos.x, 0.95 + bob, pos.z), heading, 0.0, 0.0, Vec3::new(0.55, 1.35, 0.45)), shirt, 1.0, [0.0, 0.0, 0.0], 0.0, 0.8, 0.0, 0.0, false),
        false,
    );
    batches.push(
        MeshKind::Cylinder,
        inst(make_transform(Vec3::new(pos.x, 0.45, pos.z), heading, 0.0, 0.0, Vec3::new(0.42, 0.9, 0.34)), [0.12, 0.14, 0.20], 1.0, [0.0, 0.0, 0.0], 0.0, 0.85, 0.0, 0.0, false),
        false,
    );
    batches.push(
        MeshKind::Dome,
        inst(make_transform(Vec3::new(pos.x, 1.78 + bob, pos.z), 0.0, 0.0, 0.0, Vec3::new(0.45, 0.48, 0.45)), [0.88, 0.72, 0.60], 1.0, [0.0, 0.0, 0.0], 0.0, 0.7, 0.0, 0.0, false),
        false,
    );
    // ear defenders
    batches.push(
        MeshKind::Dome,
        inst(make_transform(Vec3::new(pos.x, 1.9 + bob, pos.z), 0.0, 0.0, 0.0, Vec3::new(0.5, 0.3, 0.5)), [0.95, 0.5, 0.08], 1.0, [0.0, 0.0, 0.0], 0.0, 0.5, 0.0, 0.0, false),
        false,
    );
    if carrying {
        let r = heading.to_radians();
        batches.push(
            MeshKind::ChamferBox,
            inst(make_transform(Vec3::new(pos.x + r.sin() * 0.45, 0.95 + bob, pos.z - r.cos() * 0.45), heading, 0.0, 0.0, Vec3::new(0.62, 0.42, 0.34)), [0.12, 0.13, 0.16], 1.0, [0.0, 0.0, 0.0], 0.0, 0.55, 0.05, 0.0, false),
            false,
        );
    }
}

thread_local! {
    // parked gate aircraft by (airport, stand, slot), see `push_gate_fleet`
    static GATE_AC: std::cell::RefCell<std::collections::HashMap<(&'static str, &'static str, usize), std::rc::Rc<Aircraft>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// Aircraft parked on the real stands of a surveyed airport, each with its own animated turnaround crew.
fn push_gate_fleet(batches: &mut SceneBatches, ap: &AirportDef, sim: &Simulation, night: f32, time_s: f32) {
    use rand::SeedableRng;
    let mut count = 0usize;
    for g in ap.gate_nodes() {
        let h = hash_str(g.id) ^ hash_str(ap.icao);
        if h % 100 >= 58 || count >= 46 {
            continue;
        }
        // keep the stand clear of sim-controlled traffic
        let busy = sim.aircraft.iter().any(|a| {
            (a.assigned_gate_id == g.id && !matches!(a.phase, crate::sim::aircraft::FlightPhase::Departed))
                || ((a.pos[0] - g.pos[0]).powi(2) + (a.pos[2] - g.pos[1]).powi(2) < 55.0 * 55.0 && a.pos[1] < 30.0)
        });
        if busy {
            continue;
        }
        // The parked aircraft is a pure function of (airport, stand, slot number): build it once and reuse it
        // (spawn_aircraft fits the type to the stand against every building footprint, too slow for every frame).
        let key = (ap.icao, g.id, count);
        let ac = GATE_AC.with(|c| {
            c.borrow_mut()
                .entry(key)
                .or_insert_with(|| {
                    let mut rng = rand::rngs::StdRng::seed_from_u64(h as u64 + 77);
                    let mut ac = crate::sim::aircraft::spawn_aircraft(&mut rng, 9000 + count as u32, ap, false, 0, g.id.to_string());
                    // remote stands take narrow-bodies only
                    if g.kind == crate::data::airports::TaxiNodeKind::RemoteStand && ac.aircraft_type.length_m() > 56.0 {
                        ac.aircraft_type = crate::data::airlines::AircraftType::A320;
                    }
                    let l = ac.aircraft_type.length_m();
                    ac.phase = crate::sim::aircraft::FlightPhase::AtGateTurnaround;
                    ac.gear_down = true;
                    ac.heading_deg = g.heading_deg;
                    let f = crate::sim::ground::unit_fwd(g.heading_deg);
                    // stand node marks the nose-gear spot: centre the fuselage behind it
                    ac.pos = [g.pos[0] - f[0] * l * 0.34, 0.0, g.pos[1] - f[1] * l * 0.34];
                    ac.landing_lights = false;
                    std::rc::Rc::new(ac)
                })
                .clone()
        });
        let l = ac.aircraft_type.length_m();
        sec!("gf_spawn");
        push_aircraft(batches, &ac, time_s, night);
        sec!("gf_aircraft");
        push_dock_bridge(batches, ap, ac.pos, g.heading_deg, l, night, time_s);
        sec!("gf_bridge");
        count += 1;

        // --- ground crew around the parked aircraft: chocks, marshaller, loader belt + handlers, fuelling, drivers ---
        let rhd = ap.icao.starts_with("EG") || ap.icao.starts_with("VI") || ap.icao.starts_with("VA") || ap.icao.starts_with("VH");
        let stand = crate::render::crew::Stand::new(Vec3::new(ac.pos[0], 0.0, ac.pos[2]), g.heading_deg, l, ac.aircraft_type.wingspan_m());
        crate::render::crew::gate_stand_ops(batches, &stand, h, time_s, night, rhd);
        sec!("gf_crew");
    }
}


/// Passenger boarding bridge from the nearest terminal wall to the forward-left door of a parked aircraft:
/// rotunda at the wall, telescoping tunnel, support column on wheels, canopy docked at the door.
fn push_dock_bridge(batches: &mut SceneBatches, ap: &AirportDef, pos: [f32; 3], heading: f32, l: f32, night: f32, time_s: f32) {
    let diam = (l * 0.095).clamp(1.6, 7.2);
    if l < 30.0 {
        return;
    }
    let f = crate::sim::ground::unit_fwd(heading);
    let r = crate::sim::ground::unit_rgt(heading);
    let door = [pos[0] + f[0] * l * 0.27 - r[0] * (diam * 0.5 + 0.35), pos[2] + f[1] * l * 0.27 - r[1] * (diam * 0.5 + 0.35)];
    // aim at the wall just ahead and to the left of the nose so the tunnel passes beside the nose, not through it
    let aim = [door[0] + f[0] * (l * 0.23 + 6.0) - r[0] * 6.0, door[1] + f[1] * (l * 0.23 + 6.0) - r[1] * 6.0];
    let Some(w) = crate::data::airports::nearest_wall(ap.icao, aim, 80.0) else { return };
    // the hold-room glass is the real wall the bridge docks onto
    let w = interior::dock_point(ap, w).unwrap_or(w);
    let (dx, dz) = (door[0] - w[0], door[1] - w[1]);
    let d = (dx * dx + dz * dz).sqrt();
    if d < 5.0 {
        return;
    }
    let hdg = dx.atan2(-dz).to_degrees();
    let sill = (diam * 0.62 + 0.9).clamp(2.6, 5.4);
    let cy = sill + 1.0;
    let dir = Vec3::new(dx / d, 0.0, dz / d);
    if crate::render::models::get("jb_section").is_some() {
        // authored bridge: rotunda on the wall, two telescoping tunnels, operator cab with bellows on the door
        let rot_c = Vec3::new(w[0], cy, w[1]) + dir * 1.9;
        let cab_c = Vec3::new(door[0], cy, door[1]) - dir * 2.75;
        let t0 = rot_c;
        let t1 = cab_c - dir * 1.55;
        let lt = (t1 - t0).dot(dir).max(4.0);
        let st = Pose::STATIC;
        // near the camera the tunnel windows go clear and the corridor shows boarding passengers walking to the door
        crate::render::crew::set_glass_clear(true);
        push_model(batches, "jb_rotunda", make_transform(rot_c, hdg, 0.0, 0.0, Vec3::ONE), None, &st, night);
        let la = lt * 0.58;
        let lb = lt - la + 1.2;
        push_model(batches, "jb_section", make_transform(t0 + dir * (la * 0.5), hdg, 0.0, 0.0, Vec3::new(1.0, 1.0, la / 8.0)), None, &st, night);
        push_model(batches, "jb_section", make_transform(t1 - dir * (lb * 0.5), hdg, 0.0, 0.0, Vec3::new(0.92, 0.95, lb / 8.0)), None, &st, night);
        push_model(batches, "jb_cab", make_transform(cab_c, hdg, 0.0, 0.0, Vec3::ONE), None, &st, night);
        let top = cy - 1.4;
        push_model(batches, "jb_column", make_transform(cab_c - dir * 0.3 + Vec3::new(0.0, top, 0.0) - Vec3::new(0.0, 0.0, 0.0), hdg, 0.0, 0.0, Vec3::new(1.0, top / 4.25, 1.0)), None, &st, night);
        crate::render::crew::set_glass_clear(false);
        interior::jetbridge_interior(batches, t0, t1, cy - 1.19, hdg, time_s, night, (door[0] * 31.0 + door[1] * 17.0) as i32 as u32);
        return;
    }
    let mid = Vec3::new((w[0] + door[0]) * 0.5, cy, (w[1] + door[1]) * 0.5);
    let tunnel = |len: f32, wdt: f32, c: Vec3, col: [f32; 3]| {
        inst_tex(make_transform(c, hdg, 0.0, 0.0, Vec3::new(wdt, 2.5, len)), col, 1.0, [1.0, 0.9, 0.7], night * 0.35 + 0.05, 0.16, 0.55, 0.0, false, TEX_WINDOWS, [(len / 4.0).max(1.0), 1.0], 0.8)
    };
    // two telescoping sections
    let a = d * 0.56;
    let b = d - a + 2.0;
    let c1 = Vec3::new(w[0], cy, w[1]) + dir * (a * 0.5);
    let c2 = Vec3::new(door[0], cy, door[1]) - dir * (b * 0.5 - 0.5);
    batches.push(MeshKind::ChamferBox, tunnel(a, 3.1, c1, [0.80, 0.82, 0.86]), false);
    batches.push(MeshKind::ChamferBox, tunnel(b, 2.7, c2, [0.74, 0.77, 0.82]), false);
    // rotunda on the wall
    batches.push(MeshKind::Cylinder, inst(make_transform(Vec3::new(w[0], cy, w[1]) + dir * 0.4, 0.0, 0.0, 0.0, Vec3::new(4.4, 2.9, 4.4)), [0.62, 0.64, 0.68], 1.0, [0.0, 0.0, 0.0], 0.0, 0.5, 0.4, 0.0, false), false);
    // docked canopy / bellows at the door
    let hood = Vec3::new(door[0], cy, door[1]) + dir * 0.4;
    batches.push(MeshKind::Box, inst(make_transform(hood, hdg, 0.0, 0.0, Vec3::new(3.0, 3.0, 1.0)), [0.08, 0.08, 0.09], 1.0, [0.0, 0.0, 0.0], 0.0, 0.9, 0.0, 0.0, false), false);
    // support column + wheel bogie under the outer section
    let col_c = Vec3::new(door[0], 0.0, door[1]) - dir * (b * 0.45);
    batches.push(MeshKind::Cylinder, inst(make_transform(col_c + Vec3::new(0.0, cy * 0.5 - 1.2, 0.0), 0.0, 0.0, 0.0, Vec3::new(0.7, cy - 1.2, 0.7)), [0.9, 0.78, 0.15], 1.0, [0.0, 0.0, 0.0], 0.0, 0.5, 0.4, 0.0, false), false);
    batches.push(MeshKind::Box, inst(make_transform(col_c + Vec3::new(0.0, 0.3, 0.0), hdg, 0.0, 0.0, Vec3::new(2.4, 0.6, 1.0)), [0.08, 0.08, 0.09], 1.0, [0.0, 0.0, 0.0], 0.0, 0.9, 0.0, 0.0, false), false);
    let _ = mid;
}


// ======================= authored-model drawing =======================
/// Airline colours for the authored aircraft models.
pub struct Livery {
    pub primary: [f32; 3],
    pub secondary: [f32; 3],
    pub tail: [f32; 3],
    pub pattern: u32,
}

const LIVERY_LAYER0: u32 = 11;
const LIVERY_TAIL_LAYER: u32 = 15;

/// Draw every part of an authored model with the given world transform. Returns false if the model is not loaded.
/// Animation state of an aircraft model: every channel 0..1 (control inputs -1..1), `spin` in radians.
#[derive(Clone, Copy)]
pub struct Pose {
    pub gear: f32,
    pub flap: f32,
    pub slat: f32,
    pub spoiler: f32,
    pub roll: f32,
    pub pitch: f32,
    pub yaw: f32,
    pub spin: f32,
}

impl Pose {
    pub const STATIC: Pose = Pose { gear: 1.0, flap: 0.0, slat: 0.0, spoiler: 0.0, roll: 0.0, pitch: 0.0, yaw: 0.0, spin: 0.0 };

    pub fn for_aircraft(ac: &Aircraft, time_s: f32) -> Pose {
        use crate::sim::aircraft::FlightPhase as P;
        let alt = ac.pos[1];
        let sstep = |a: f32, b: f32, x: f32| {
            let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let airborne_up = matches!(ac.phase, P::Climbout | P::GoAround | P::Departed | P::TakeoffRoll);
        let gear = if ac.gear_down { 1.0 } else if airborne_up { 1.0 - sstep(3.0, 45.0, alt) } else { 0.0 };
        let flap = match ac.phase {
            P::InboundApproach => 0.35,
            P::FinalApproach => 0.9,
            P::LandingRollout => if ac.speed_kts > 50.0 { 1.0 } else { 0.0 },
            P::TakeoffRoll | P::LineUpAndWait => 0.45,
            P::Climbout | P::GoAround => 0.45 * (1.0 - sstep(60.0, 320.0, alt)),
            _ => 0.0,
        };
        let spoiler = if matches!(ac.phase, P::LandingRollout) { sstep(45.0, 85.0, ac.speed_kts) } else { 0.0 };
        let rate = match ac.phase {
            P::AtGateTurnaround => 0.0,
            P::Pushback => 3.0,
            P::TaxiToGate | P::TaxiToDeIce | P::TaxiToRunway | P::HoldShort | P::DeIcing | P::LineUpAndWait => 9.0,
            _ => 38.0,
        };
        Pose {
            gear,
            flap,
            slat: (flap * 1.8).min(1.0),
            spoiler,
            roll: (ac.bank_deg / 30.0).clamp(-1.0, 1.0),
            pitch: (ac.pitch_deg / 15.0).clamp(-1.0, 1.0),
            yaw: 0.0,
            spin: time_s * rate + ac.id as f32 * 1.7,
        }
    }
}

pub(crate) fn push_model(batches: &mut SceneBatches, name: &str, xf: Mat4, livery: Option<&Livery>, pose: &Pose, night: f32) -> bool {
    use crate::render::models::Ch;
    let Some(md) = crate::render::models::get(name) else { return false };
    // distance LOD: far parts switch to a clustered copy of the mesh, sub-pixel surface detail is dropped
    let cam_d = (xf.w_axis.truncate() - crate::render::crew::cam_pos()).length();
    let is_airliner = (Vec3::from(md.meta.nose) - Vec3::from(md.meta.tail)).length() > 14.0;
    for part in &md.parts {
        let mut pxf = xf;
        if let Some(a) = &part.anim {
            let val = match a.ch {
                Ch::Gear => pose.gear,
                Ch::GDoor => pose.gear * (1.0 - pose.gear) * 4.0,
                Ch::Flap => pose.flap,
                Ch::Slat => pose.slat,
                Ch::Roll => pose.roll,
                Ch::Pitch => pose.pitch,
                Ch::Yaw => pose.yaw,
                Ch::Spoiler => pose.spoiler,
                Ch::Spin => pose.spin,
                Ch::Joint(_) => 0.0,
            };
            let angle = match a.ch {
                Ch::Gear => a.k * (1.0 - pose.gear),
                _ => a.k * val,
            };
            if a.ch == Ch::Gear && pose.gear < 0.02 {
                continue; // fully stowed
            }
            if a.ch == Ch::GDoor && val < 0.01 {
                continue; // closed doors are flush with the belly
            }
            let piv = Vec3::from(a.pivot);
            pxf = xf * Mat4::from_translation(piv) * Mat4::from_axis_angle(Vec3::from(a.axis).normalize_or_zero(), angle) * Mat4::from_translation(-piv);
        }
        let xf = pxf;
        if part.gear && pose.gear < 0.5 {
            continue;
        }
        let mut base = part.base;
        let mut emissive = [part.emissive[0], part.emissive[1], part.emissive[2]];
        let mut estr = 0.0;
        let (mut layer, mut blend, mut rough, mut metal) = (0u32, 0.0f32, part.rough, part.metal);
        let is_light = part.slot.starts_with("light_") || part.slot.starts_with("beacon_");
        if is_light {
            estr = 1.6 + night * 2.4;
        }
        if let Some(l) = livery {
            match part.slot.as_str() {
                "livery_body" => {
                    base = l.primary;
                    emissive = l.secondary;
                    layer = LIVERY_LAYER0 + (l.pattern % 4);
                    blend = 1.0;
                }
                "livery_tail" => {
                    base = l.tail;
                    emissive = l.secondary;
                    layer = LIVERY_TAIL_LAYER;
                    blend = 1.0;
                }
                "livery_trim" => {
                    base = l.secondary;
                }
                "car_paint" => {
                    base = l.primary;
                }
                _ => {}
            }
        }
        if part.slot == "glass" {
            rough = 0.03;
            metal = 0.9;
            // coated glass reflects ~10 % of the sky: lift the near-black authored tint so panes show reflections, not holes
            base = [base[0].max(0.075), base[1].max(0.09), base[2].max(0.105)];
        }
        let clear = part.slot == "glass" && crate::render::crew::glass_clear_at(&xf);
        if part.detail && cam_d > 320.0 {
            crate::render::models::count_skipped(part.tris);
            continue;
        }
        // airliner skin shading (shader pmode 64 painted / 65 structure): only on aircraft-sized models
        let skin_mode = if is_airliner && !clear {
            match part.slot.as_str() {
                "livery_body" | "livery_tail" | "livery_trim" | "radome" => 64.0,
                "wing" | "belly" | "nacelle" => 65.0,
                _ => 0.0,
            }
        } else {
            0.0
        };
        let item = InstanceRaw {
            model: xf.to_cols_array_2d(),
            base_color_alpha: [base[0], base[1], base[2], if clear { 0.22 } else { 1.0 }],
            emissive_rgb_str: [emissive[0], emissive[1], emissive[2], estr],
            material_params: [rough, metal, skin_mode, 0.0],
            tex_params: part.tex_params(layer, blend),
        };
        match &part.lod {
            Some(l) if cam_d > 520.0 && !clear => {
                crate::render::models::count_tris(l.tris, true);
                crate::render::models::count_skipped(part.tris - l.tris.min(part.tris));
                batches.push_idx(l.kind, item, clear);
            }
            _ => {
                crate::render::models::count_tris(part.tris, false);
                batches.push_idx(part.kind, item, clear);
            }
        }
    }
    true
}

pub(crate) fn push_veh_model(batches: &mut SceneBatches, name: &str, pos: Vec3, heading_deg: f32) -> bool {
    crate::render::crew::set_glass_clear(true);
    let r = push_model(batches, name, make_transform(pos, heading_deg, 0.0, 0.0, Vec3::ONE), None, &Pose::STATIC, 0.0);
    crate::render::crew::set_glass_clear(false);
    r
}

/// Burnt-out aircraft wrecks: charred model resting nose-down with a wing dropped, scorch mark and scattered debris.
fn push_wrecks(batches: &mut SceneBatches, sim: &Simulation, time_s: f32, night: f32) {
    for c in &sim.crash_sites {
        let pos = Vec3::new(c.pos[0], 0.0, c.pos[1]);
        let hdg = c.heading_deg;
        let mname = c.ty.model_name();
        let seed = (c.id as f32 * 12.9898).sin() * 43758.547;
        let rnd = |k: f32| ((seed + k * 78.233).sin() * 43758.547).fract().abs();
        // scorched ground: dark soot stain, wider once the fire has been burning
        for (sc, a) in [(1.0f32, 0.55f32), (0.72, 0.5), (0.45, 0.45)] {
            batches.push(
                MeshKind::Cylinder,
                inst(make_transform(pos + Vec3::new(0.0, 0.05, 0.0), hdg, 0.0, 0.0, Vec3::new(c.span_m * 1.25 * sc, 0.02, c.length_m * 0.95 * sc)), [0.012, 0.011, 0.01], a, [0.0; 3], 0.0, 0.95, 0.0, 0.0, false),
                true,
            );
        }
        if let Some(m) = crate::render::models::get(mname) {
            let axis = m.meta.axis;
            let xf = Mat4::from_translation(pos + Vec3::new(0.0, axis * 0.78, 0.0))
                * make_transform(Vec3::ZERO, hdg, -6.0, 11.0, Vec3::ONE)
                * Mat4::from_translation(Vec3::new(0.0, -axis, 0.0));
            // soot-black airframe with a few bare-metal glints left
            let charred = Livery { primary: [0.035, 0.033, 0.032], secondary: [0.03, 0.03, 0.03], tail: [0.05, 0.045, 0.04], pattern: 0 };
            let pose = Pose { gear: 0.0, flap: 0.0, slat: 0.0, spoiler: 0.0, roll: 0.0, pitch: 0.0, yaw: 0.0, spin: 0.0 };
            push_model(batches, mname, xf, Some(&charred), &pose, night);
        }
        // debris field
        let rad = hdg.to_radians();
        let (f, r) = (Vec3::new(rad.sin(), 0.0, -rad.cos()), Vec3::new(rad.cos(), 0.0, rad.sin()));
        for i in 0..22 {
            let a = rnd(i as f32 * 3.1);
            let b = rnd(i as f32 * 5.7 + 1.0);
            let sz = 0.4 + 2.6 * rnd(i as f32 * 2.3 + 4.0).powi(2);
            let p = pos + f * ((a - 0.35) * c.length_m * 1.6) + r * ((b - 0.5) * c.span_m * 1.5) + Vec3::new(0.0, sz * 0.08, 0.0);
            batches.push(
                MeshKind::ChamferBox,
                inst(make_transform(p, rnd(i as f32 + 9.0) * 360.0, rnd(i as f32 + 3.0) * 30.0 - 15.0, rnd(i as f32 + 6.0) * 30.0 - 15.0, Vec3::new(sz, sz * 0.12, sz * 0.7)), [0.10, 0.10, 0.11], 1.0, [0.0; 3], 0.0, 0.55, 0.7, 0.0, false),
                false,
            );
        }
        let _ = time_s;
    }
}

fn livery_for(ac: &Aircraft) -> Livery {
    Livery { primary: ac.primary_rgb, secondary: ac.secondary_rgb, tail: ac.tail_rgb, pattern: hash_str(&ac.airline_icao) }
}


/// Ambient traffic on the surrounding roads. Cars never leave their road loop, but move continuously, keep to
/// their lane (left-hand traffic in the UK, India and Hong Kong) and wrap at the road ends.
fn push_road_traffic(batches: &mut SceneBatches, ap: &AirportDef, time_s: f32, night: f32) {
    const KINDS: [&str; 10] = ["car_sedan", "car_suv", "car_hatch", "car_sedan", "car_taxi", "van_delivery", "car_suv", "truck_box", "car_hatch", "bus_city"];
    const PAINT: [[f32; 3]; 10] = [
        [0.92, 0.92, 0.93], [0.08, 0.08, 0.09], [0.55, 0.56, 0.58], [0.70, 0.10, 0.10], [0.12, 0.25, 0.55],
        [0.78, 0.76, 0.70], [0.14, 0.32, 0.22], [0.30, 0.30, 0.32], [0.85, 0.55, 0.12], [0.35, 0.10, 0.12],
    ];
    let avail: Vec<&str> = KINDS.iter().copied().filter(|k| crate::render::models::get(k).is_some()).collect();
    let fallback = ["shuttle_van"];
    let kinds: &[&str] = if avail.is_empty() { &fallback } else { &avail };
    if crate::render::models::get(kinds[0]).is_none() {
        return;
    }
    let left_hand = ap.icao.starts_with("EG") || ap.icao.starts_with("VI") || ap.icao.starts_with("VA") || ap.icao.starts_with("VH");
    let roads = crate::render::geomesh::road_paths(ap.icao, ap.elevation_ft);
    let mut budget = 260usize;
    if std::env::var("DFL_DBG").is_ok() { eprintln!("traffic: {} roads ({} cut at buildings), kinds {:?}", roads.len(), roads.iter().filter(|r| r.dead_end).count(), kinds); }
    for (ri, rd) in roads.iter().enumerate() {
        if budget == 0 {
            break;
        }
        let n = ((rd.total / if rd.major { 38.0 } else { 70.0 }) as usize).clamp(1, if rd.major { 14 } else { 6 });
        for k in 0..n.min(budget) {
            let h = hash_u32(ri as u32 * 977 + k as u32 * 131 + 17);
            let dir = if k % 2 == 0 { 1.0f32 } else { -1.0 };
            let speed = if rd.major { 9.0 + (h % 700) as f32 / 100.0 } else { 4.5 + (h % 350) as f32 / 100.0 };
            let off = (h >> 8) as f32 / 16_777_216.0 * rd.total;
            let s = (off + dir * speed * time_s).rem_euclid(rd.total);
            // a road cut short by a building: the car turns off out of sight before the wall
            // (and a new one pulls in at the other end) rather than driving into it
            if rd.dead_end && (s < 7.0 || s > rd.total - 7.0) {
                continue;
            }
            // locate the segment
            let i = match rd.cum.binary_search_by(|c| c.partial_cmp(&s).unwrap_or(std::cmp::Ordering::Equal)) {
                Ok(i) => i.min(rd.pts.len() - 2),
                Err(i) => i.saturating_sub(1).min(rd.pts.len() - 2),
            };
            let (a, b) = (rd.pts[i], rd.pts[i + 1]);
            let sl = (rd.cum[i + 1] - rd.cum[i]).max(1e-3);
            let t = ((s - rd.cum[i]) / sl).clamp(0.0, 1.0);
            let fwd = Vec3::new(b[0] - a[0], 0.0, b[2] - a[2]).normalize_or_zero() * dir;
            if fwd == Vec3::ZERO {
                continue;
            }
            // lane offset: driving side relative to the direction of travel
            let side = if left_hand { -1.0 } else { 1.0 };
            let rgt = Vec3::new(-fwd.z, 0.0, fwd.x) * -1.0;
            let lane = rd.width * 0.25;
            let pos = Vec3::new(a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t) + rgt * (side * lane);
            let heading = fwd.x.atan2(-fwd.z).to_degrees();
            // gentle body motion: suspension heave and a touch of pitch on bumps
            let bob = ((time_s * 7.0 + h as f32).sin() * 0.012).abs();
            let kind = kinds[(h as usize >> 4) % kinds.len()];
            let paint = if kind == "car_taxi" { [0.95, 0.74, 0.08] } else if kind == "bus_city" { [0.12, 0.38, 0.74] } else { PAINT[(h as usize >> 12) % PAINT.len()] };
            let lv = Livery { primary: paint, secondary: paint, tail: paint, pattern: 0 };
            let xf = make_transform(pos + Vec3::new(0.0, bob, 0.0), heading, 0.0, 0.0, Vec3::ONE);
            let near_cam = crate::render::crew::near_cam(pos, 95.0);
            crate::render::crew::set_glass_clear(near_cam);
            push_model(batches, kind, xf, Some(&lv), &Pose::STATIC, night);
            crate::render::crew::set_glass_clear(false);
            if near_cam || crate::render::crew::near_cam(pos, 420.0) {
                airlights::vehicle_lights(batches, pos + Vec3::new(0.0, bob, 0.0), heading, 0.85, if kind == "bus_city" { 5.2 } else { 2.2 }, 1.45, true, false, false, h, false);
            }
            if near_cam {
                crate::render::crew::road_driver(batches, kind, pos, heading, bob, time_s, h >> 5, left_hand, night);
            }
            budget -= 1;
            if budget == 0 {
                break;
            }
        }
    }
}

fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}
