use crate::data::airports::AirportDef;
use crate::render::mesh::{inst, inst_tex, make_transform, MeshKind};
use crate::render::scene::{
    SceneBatches, TEX_CONCRETE, TEX_ENAMEL, TEX_TERRAIN, TEX_WINDOWS, TEX_WOOD,
};
use glam::Vec3;

#[inline]
fn emissive_box(
    batches: &mut SceneBatches,
    pos: Vec3,
    yaw: f32,
    pitch: f32,
    roll: f32,
    scale: Vec3,
    col: [f32; 3],
    glow: [f32; 3],
    str_val: f32,
) {
    batches.push(
        MeshKind::Box,
        inst(
            make_transform(pos, yaw, pitch, roll, scale),
            col,
            1.0,
            glow,
            str_val,
            0.22,
            0.15,
            0.0,
            str_val > 1.2,
        ),
        false,
    );
}

#[inline]
fn concrete_pier(
    batches: &mut SceneBatches,
    pos: Vec3,
    yaw: f32,
    scale: Vec3,
    col: [f32; 3],
) {
    batches.push(
        MeshKind::ChamferBox,
        inst_tex(
            make_transform(pos, yaw, 0.0, 0.0, scale),
            col,
            1.0,
            [0.0, 0.0, 0.0],
            0.0,
            0.52,
            0.20,
            0.0,
            false,
            TEX_CONCRETE,
            [2.0, 2.0],
            0.72,
        ),
        false,
    );
}

/// Physically construct each of the 28 airports' real-world iconic landmarks and signature terminal architecture in 3D.
pub fn push_airport_iconic_landmarks(
    batches: &mut SceneBatches,
    ap: &AirportDef,
    night: f32,
    snow: bool,
    time_s: f32,
) {
    match ap.icao {
        // 1. KSFO — International Terminal Seagull-Wing Steel Roof, Elevated AirTrain Loop & Pods, Transamerica Pyramid & Salesforce Tower
        "KSFO" => {
            // Swooping Seagull-Wing Steel Cantilevered Roof over International Terminal (-190, 410, yaw 14)
            let it_x = -190.0_f32;
            let it_z = 410.0_f32;
            let yaw = 14.0_f32;
            let rad = yaw.to_radians();
            let rx = rad.cos();
            let rz = rad.sin();
            for &side in &[-1.0_f32, 1.0_f32] {
                batches.push(
                    MeshKind::SweptWing,
                    inst_tex(
                        make_transform(
                            Vec3::new(it_x + rx * (72.0 * side), 27.5, it_z + rz * (72.0 * side)),
                            yaw,
                            0.0,
                            -11.0 * side,
                            Vec3::new(150.0, 4.5, 92.0),
                        ),
                        [0.95, 0.97, 0.99],
                        1.0,
                        [1.0, 0.90, 0.72],
                        0.15 + night * 0.65,
                        0.26,
                        0.45,
                        0.0,
                        false,
                        TEX_ENAMEL,
                        [4.0, 2.0],
                        0.65,
                    ),
                    false,
                );
            }
            // Central clerestory glass skylight ridge
            emissive_box(
                batches,
                Vec3::new(it_x, 26.0, it_z),
                yaw,
                0.0,
                0.0,
                Vec3::new(250.0, 4.0, 18.0),
                [0.42, 0.68, 0.88],
                [0.55, 0.85, 1.0],
                0.35 + night * 0.85,
            );

            // Elevated SFO AirTrain Guideway + Animated Gliding AirTrain Pods looping terminals (-520..-90, z=260..390)
            let piers = [
                [-520.0_f32, 265.0],
                [-420.0, 305.0],
                [-305.0, 340.0],
                [-190.0, 355.0],
                [-95.0, 325.0],
                [-75.0, 210.0],
            ];
            for w in piers.windows(2) {
                let (p0, p1) = (w[0], w[1]);
                let dx = p1[0] - p0[0];
                let dz = p1[1] - p0[1];
                let len = (dx * dx + dz * dz).sqrt();
                let hdg = dx.atan2(-dz).to_degrees();
                concrete_pier(
                    batches,
                    Vec3::new(p0[0], 4.8, p0[1]),
                    hdg,
                    Vec3::new(3.2, 9.6, 3.2),
                    [0.74, 0.76, 0.80],
                );
                concrete_pier(
                    batches,
                    Vec3::new((p0[0] + p1[0]) * 0.5, 9.8, (p0[1] + p1[1]) * 0.5),
                    hdg,
                    Vec3::new(5.4, 1.6, len + 2.0),
                    [0.80, 0.82, 0.86],
                );
            }
            concrete_pier(
                batches,
                Vec3::new(piers[5][0], 4.8, piers[5][1]),
                0.0,
                Vec3::new(3.2, 9.6, 3.2),
                [0.74, 0.76, 0.80],
            );
            // Animated AirTrain Pods running continuously along the elevated track
            for train_i in 0..2 {
                let t_u = ((time_s * 0.08 + train_i as f32 * 0.5).fract()) * ((piers.len() - 1) as f32);
                let seg = (t_u as usize).min(piers.len() - 2);
                let frac = t_u - seg as f32;
                let p0 = piers[seg];
                let p1 = piers[seg + 1];
                let tx = p0[0] + (p1[0] - p0[0]) * frac;
                let tz = p0[1] + (p1[1] - p0[1]) * frac;
                let hdg = (p1[0] - p0[0]).atan2(-(p1[1] - p0[1])).to_degrees();
                batches.push(
                    MeshKind::Fuselage,
                    inst_tex(
                        make_transform(Vec3::new(tx, 12.1, tz), hdg, 0.0, 0.0, Vec3::new(3.4, 3.2, 32.0)),
                        [0.92, 0.95, 0.98],
                        1.0,
                        [0.16, 0.65, 1.0],
                        0.45 + night * 0.85,
                        0.18,
                        0.55,
                        0.0,
                        false,
                        TEX_WINDOWS,
                        [4.0, 1.0],
                        0.75,
                    ),
                    false,
                );
            }

            // Downtown SF Signature Towers: Transamerica Pyramid + Salesforce Tower (-600, -3400)
            batches.push(
                MeshKind::Cone,
                inst_tex(
                    make_transform(Vec3::new(-740.0, 165.0, -3350.0), 0.0, 0.0, 0.0, Vec3::new(56.0, 330.0, 56.0)),
                    [0.92, 0.94, 0.96],
                    1.0,
                    [1.0, 0.92, 0.72],
                    0.22 + night * 0.7,
                    0.28,
                    0.35,
                    0.0,
                    false,
                    TEX_WINDOWS,
                    [3.0, 8.0],
                    0.75,
                ),
                false,
            );
            batches.push(
                MeshKind::ChamferBox,
                inst(
                    make_transform(Vec3::new(-740.0, 185.0, -3350.0), 0.0, 0.0, 0.0, Vec3::new(66.0, 140.0, 18.0)),
                    [0.88, 0.90, 0.93],
                    1.0,
                    [0.0, 0.0, 0.0],
                    0.0,
                    0.35,
                    0.3,
                    0.0,
                    false,
                ),
                false,
            );
            // Salesforce Obelisk & Illuminated LED Crown
            batches.push(
                MeshKind::Cylinder,
                inst_tex(
                    make_transform(Vec3::new(-460.0, 195.0, -3420.0), 0.0, 0.0, 0.0, Vec3::new(62.0, 390.0, 62.0)),
                    [0.34, 0.48, 0.64],
                    1.0,
                    [0.30, 0.76, 1.0],
                    0.28 + night * 0.95,
                    0.12,
                    0.72,
                    0.0,
                    false,
                    TEX_WINDOWS,
                    [6.0, 12.0],
                    0.92,
                ),
                false,
            );
            emissive_box(
                batches,
                Vec3::new(-460.0, 376.0, -3420.0),
                0.0,
                0.0,
                0.0,
                Vec3::new(42.0, 28.0, 42.0),
                [0.35, 0.85, 1.0],
                [0.30, 0.82, 1.0],
                1.8 + night * 2.2,
            );
        }

        // 2. KLAX — Crossed Parabolic Arches of Space-Age Theme Building + 12 Glowing Century Blvd Light Pylons
        "KLAX" => {
            let (tx, tz) = (-40.0_f32, 0.0_f32);
            for &arch_yaw in &[0.0_f32, 90.0_f32] {
                for &side in &[-1.0_f32, 1.0_f32] {
                    let ar = arch_yaw.to_radians();
                    let ax = tx + ar.cos() * (24.0 * side);
                    let az = tz + ar.sin() * (24.0 * side);
                    batches.push(
                        MeshKind::ChamferBox,
                        inst_tex(
                            make_transform(Vec3::new(ax, 21.0, az), arch_yaw, 0.0, 34.0 * side, Vec3::new(7.5, 48.0, 7.5)),
                            [0.96, 0.97, 0.99],
                            1.0,
                            [0.25, 0.75, 1.0],
                            0.25 + night * 0.85,
                            0.24,
                            0.35,
                            0.0,
                            false,
                            TEX_CONCRETE,
                            [1.0, 4.0],
                            0.65,
                        ),
                        false,
                    );
                }
            }
            // Ring of 12 Illuminated LAX Century Blvd Pylons
            for pi in 0..12 {
                let ang = (pi as f32 / 12.0) * std::f32::consts::TAU;
                let px = 420.0 + ang.cos() * 42.0;
                let pz = ang.sin() * 42.0;
                let phase = (time_s * 0.7 + pi as f32 * 0.4).sin() * 0.5 + 0.5;
                let glow = [0.2 + 0.75 * phase, 0.45 + 0.4 * (1.0 - phase), 1.0 - 0.35 * phase];
                batches.push(
                    MeshKind::Cylinder,
                    inst(
                        make_transform(Vec3::new(px, 16.0, pz), 0.0, 0.0, 0.0, Vec3::new(3.4, 32.0, 3.4)),
                        [0.92, 0.95, 1.0],
                        1.0,
                        glow,
                        1.4 + night * 2.2,
                        0.16,
                        0.1,
                        0.0,
                        true,
                    ),
                    false,
                );
            }
        }

        // 3. KDEN — Jeppesen Terminal Dual Row of 14 Illuminated White Peaked Fabric Tents & Mast Spires
        "KDEN" => {
            for r in [-28.0_f32, 28.0_f32] {
                for i in -3..=3 {
                    let px = -40.0 + i as f32 * 36.0;
                    let pz = 520.0 + r;
                    batches.push(
                        MeshKind::Cone,
                        inst_tex(
                            make_transform(Vec3::new(px, 52.0, pz), 0.0, 0.0, 0.0, Vec3::new(38.0, 30.0, 52.0)),
                            [0.98, 0.98, 1.0],
                            1.0,
                            [1.0, 0.90, 0.72],
                            0.35 + night * 1.15,
                            0.40,
                            0.0,
                            0.0,
                            false,
                            TEX_CONCRETE,
                            [2.0, 2.0],
                            0.5,
                        ),
                        false,
                    );
                    batches.push(
                        MeshKind::Cylinder,
                        inst(make_transform(Vec3::new(px, 58.0, pz), 0.0, 0.0, 0.0, Vec3::new(0.8, 36.0, 0.8)), [0.85, 0.87, 0.90], 1.0, [0.0, 0.0, 0.0], 0.0, 0.3, 0.7, 0.0, false),
                        false,
                    );
                }
            }
        }

        // 4. KJFK — Iconic 4-Wing Sculpted TWA Flight Center Canopy & Red Carpet Departure Tubes
        "KJFK" => {
            let (tx, tz) = (120.0_f32, -30.0_f32);
            for &wing_yaw in &[314.0_f32, 44.0, 134.0, 224.0] {
                batches.push(
                    MeshKind::SweptWing,
                    inst_tex(
                        make_transform(Vec3::new(tx, 26.0, tz), wing_yaw, -12.0, 0.0, Vec3::new(92.0, 8.0, 48.0)),
                        [0.97, 0.97, 0.99],
                        1.0,
                        [1.0, 0.92, 0.76],
                        0.22 + night * 0.65,
                        0.28,
                        0.25,
                        0.0,
                        false,
                        TEX_CONCRETE,
                        [3.0, 2.0],
                        0.5,
                    ),
                    false,
                );
            }
            // Iconic TWA Crimson Departure Flight Tube
            batches.push(
                MeshKind::Cylinder,
                inst(make_transform(Vec3::new(tx + 48.0, 8.0, tz - 48.0), 314.0, 90.0, 0.0, Vec3::new(7.5, 96.0, 7.5)), [0.86, 0.14, 0.18], 1.0, [0.95, 0.25, 0.20], 0.3 + night * 0.7, 0.35, 0.2, 0.0, false),
                false,
            );
        }

        // 5. KIAD — Dulles Outward-Canted Saarinen Colonnade Piers + Elevated Mobile Lounge Vehicles
        "KIAD" => {
            for i in -6..=6 {
                let px = 60.0 + i as f32 * 24.0;
                for &(dz, lean) in &[(-34.0_f32, -20.0_f32), (34.0_f32, 20.0_f32)] {
                    batches.push(
                        MeshKind::ChamferBox,
                        inst_tex(
                            make_transform(Vec3::new(px, 16.0, -340.0 + dz), 10.0, lean, 0.0, Vec3::new(3.5, 34.0, 4.5)),
                            [0.93, 0.93, 0.95],
                            1.0,
                            [0.0, 0.0, 0.0],
                            0.0,
                            0.48,
                            0.1,
                            0.0,
                            false,
                            TEX_CONCRETE,
                            [1.0, 3.0],
                            0.75,
                        ),
                        false,
                    );
                }
            }
            // Two Dulles Mobile Lounge People-Movers on apron
            for mi in 0..2 {
                let mx = -40.0 + mi as f32 * 165.0;
                batches.push(
                    MeshKind::VehicleBody,
                    inst(make_transform(Vec3::new(mx, 4.8, -140.0), 10.0, 0.0, 0.0, Vec3::new(5.5, 5.2, 16.5)), [0.90, 0.91, 0.93], 1.0, [0.3, 0.7, 1.0], 0.25 + night * 0.6, 0.35, 0.4, 0.0, false),
                    false,
                );
            }
        }

        // 6. KATL — Translucent Arched North/South Terminal Canopies & Plane Train Skybridge
        "KATL" => {
            for &dz in &[-92.0_f32, 92.0_f32] {
                batches.push(
                    MeshKind::Cylinder,
                    inst(
                        make_transform(Vec3::new(-600.0, 24.0, dz), 0.0, 0.0, 90.0, Vec3::new(36.0, 120.0, 36.0)),
                        [0.94, 0.97, 1.0],
                        0.68,
                        [0.55, 0.85, 1.0],
                        0.32 + night * 0.9,
                        0.15,
                        0.4,
                        0.0,
                        true,
                    ),
                    true,
                );
            }
        }

        // 7. KORD — Neon Concourse Pavilion & Iconic Curved Hilton O'Hare Hotel
        "KORD" => {
            batches.push(
                MeshKind::Cylinder,
                inst_tex(
                    make_transform(Vec3::new(-220.0, 18.0, 0.0), 0.0, 0.0, 0.0, Vec3::new(82.0, 36.0, 48.0)),
                    [0.32, 0.42, 0.56],
                    1.0,
                    [1.0, 0.85, 0.52],
                    0.35 + night * 0.95,
                    0.18,
                    0.65,
                    0.0,
                    false,
                    TEX_WINDOWS,
                    [6.0, 3.0],
                    0.88,
                ),
                false,
            );
            emissive_box(batches, Vec3::new(0.0, 24.0, 0.0), 0.0, 0.0, 0.0, Vec3::new(260.0, 2.2, 12.0), [0.2, 0.85, 1.0], [0.25, 0.88, 1.0], 1.6 + night * 1.8);
        }

        // 8. KDTW — Mile-Long McNamara ExpressTram Guideway + Animated Red Tram Car
        "KDTW" => {
            let rad = 35.0_f32.to_radians();
            let fx = rad.sin();
            let fz = -rad.cos();
            let rx = rad.cos();
            let rz = rad.sin();
            let gx = 80.0 + rx * 38.0;
            let gz = 30.0 + rz * 38.0;
            concrete_pier(batches, Vec3::new(gx, 14.0, gz), 35.0, Vec3::new(4.5, 1.8, 520.0), [0.80, 0.82, 0.86]);
            let t_pos = ((time_s * 0.14).sin()) * 210.0;
            batches.push(
                MeshKind::Fuselage,
                inst(
                    make_transform(Vec3::new(gx + fx * t_pos, 16.5, gz + fz * t_pos), 35.0, 0.0, 0.0, Vec3::new(3.8, 3.5, 42.0)),
                    [0.92, 0.14, 0.16],
                    1.0,
                    [1.0, 0.3, 0.25],
                    0.8 + night * 1.4,
                    0.18,
                    0.5,
                    0.0,
                    false,
                ),
                false,
            );
        }

        // 9. KSEA — Towering 960m Glaciated Mount Rainier Stratovolcano on SE Horizon
        "KSEA" => {
            batches.push(
                MeshKind::Cone,
                inst_tex(
                    make_transform(Vec3::new(3500.0, 440.0, 2600.0), 25.0, 0.0, 0.0, Vec3::new(1950.0, 960.0, 1950.0)),
                    [0.92, 0.95, 0.99],
                    1.0,
                    [0.95, 0.85, 0.78],
                    0.06,
                    0.86,
                    0.0,
                    2.0,
                    false,
                    TEX_TERRAIN,
                    [8.0, 6.0],
                    0.65,
                ),
                false,
            );
            batches.push(
                MeshKind::Cone,
                inst_tex(
                    make_transform(Vec3::new(2950.0, 310.0, 3150.0), 15.0, 0.0, 0.0, Vec3::new(1150.0, 660.0, 1150.0)),
                    [0.86, 0.90, 0.96],
                    1.0,
                    [0.0, 0.0, 0.0],
                    0.0,
                    0.88,
                    0.0,
                    2.0,
                    false,
                    TEX_TERRAIN,
                    [6.0, 5.0],
                    0.7,
                ),
                false,
            );
        }

        // 10. KLAS — Luxor Black Glass Pyramid + Sky-Beam, Paris Eiffel Spire, Stratosphere & MSG Sphere
        "KLAS" => {
            // Luxor Pyramid + Blazing Vertical HDR Sky Beam (-1480, -1180)
            batches.push(
                MeshKind::Cone,
                inst_tex(
                    make_transform(Vec3::new(-1480.0, 58.0, -1180.0), 45.0, 0.0, 0.0, Vec3::new(180.0, 118.0, 180.0)),
                    [0.07, 0.08, 0.12],
                    1.0,
                    [1.0, 0.88, 0.55],
                    0.22 + night * 0.75,
                    0.06,
                    0.82,
                    0.0,
                    false,
                    TEX_WINDOWS,
                    [6.0, 4.0],
                    0.8,
                ),
                false,
            );
            batches.push(
                MeshKind::Cylinder,
                inst(
                    make_transform(Vec3::new(-1480.0, 650.0, -1180.0), 0.0, 0.0, 0.0, Vec3::new(12.0, 1100.0, 12.0)),
                    [0.95, 0.98, 1.0],
                    0.45,
                    [0.92, 0.97, 1.0],
                    3.2 + night * 5.0,
                    0.2,
                    0.0,
                    0.0,
                    true,
                ),
                true,
            );
            // Glowing MSG Sphere cycling vivid neon colors + Stratosphere Spire
            let sp_phase = (time_s * 0.8).sin() * 0.5 + 0.5;
            let sp_col = [1.0 - sp_phase * 0.7, 0.28 + sp_phase * 0.65, 0.35 + sp_phase * 0.65];
            batches.push(
                MeshKind::Dome,
                inst(
                    make_transform(Vec3::new(-1720.0, 48.0, -1420.0), 0.0, 0.0, 0.0, Vec3::new(112.0, 98.0, 112.0)),
                    sp_col,
                    1.0,
                    sp_col,
                    1.8 + night * 2.4,
                    0.18,
                    0.2,
                    0.0,
                    true,
                ),
                false,
            );
            batches.push(
                MeshKind::Cylinder,
                inst(make_transform(Vec3::new(-1590.0, 175.0, -1580.0), 0.0, 0.0, 0.0, Vec3::new(14.0, 350.0, 14.0)), [0.85, 0.87, 0.92], 1.0, [1.0, 0.25, 0.45], 0.8 + night * 1.4, 0.25, 0.65, 0.0, false),
                false,
            );
        }

        // 11. KSAN — Laurel St. Approach Parking Garage directly beneath Runway 27 Short-Final Path
        "KSAN" => {
            let (gx, gz) = (1180.0_f32, -165.0_f32);
            concrete_pier(batches, Vec3::new(gx, 14.0, gz), 275.0, Vec3::new(110.0, 28.0, 56.0), [0.68, 0.70, 0.73]);
            // Parking deck cars & twin flashing red approach obstruction beacons
            for c in -3..=3 {
                emissive_box(batches, Vec3::new(gx + c as f32 * 14.0, 29.2, gz), 275.0, 0.0, 0.0, Vec3::new(2.2, 1.5, 4.4), [0.22, 0.48, 0.82], [0.0, 0.0, 0.0], 0.0);
            }
            let blink = if (time_s * 2.4).fract() < 0.35 { 5.0 } else { 0.5 };
            for &side in &[-42.0_f32, 42.0_f32] {
                batches.push(
                    MeshKind::Dome,
                    inst(make_transform(Vec3::new(gx + side, 31.0, gz), 0.0, 0.0, 0.0, Vec3::new(2.2, 2.2, 2.2)), [1.0, 0.12, 0.10], 1.0, [1.0, 0.14, 0.10], blink, 0.15, 0.0, 0.0, true),
                    false,
                );
            }
        }

        // 12. VHHX — Giant Kowloon Vertical Neon Billboards Jutting from Approach Apartments
        "VHHX" => {
            let colors = [[0.15, 0.92, 1.0], [1.0, 0.22, 0.65], [1.0, 0.78, 0.14], [0.22, 1.0, 0.48]];
            for ix in -2i32..=2 {
                let bx = -1100.0 + ix as f32 * 165.0;
                let bz = -1020.0 + (ix.abs() as f32) * 35.0;
                let col = colors[(ix + 4) as usize % colors.len()];
                emissive_box(
                    batches,
                    Vec3::new(bx + 26.0, 52.0 + ix.abs() as f32 * 8.0, bz),
                    45.0,
                    0.0,
                    0.0,
                    Vec3::new(14.0, 28.0, 2.2),
                    col,
                    col,
                    1.6 + night * 2.4,
                );
            }
        }

        // 13. VHHH — Vaulted Steel Barrel Roofs on Terminal 1 + Iconic Tsing Ma Suspension Bridge
        "VHHH" => {
            for b in -2..=2 {
                batches.push(
                    MeshKind::Cylinder,
                    inst_tex(
                        make_transform(Vec3::new(120.0, 26.0, 20.0 + b as f32 * 45.0), 74.0, 0.0, 90.0, Vec3::new(34.0, 420.0, 34.0)),
                        [0.92, 0.94, 0.97],
                        1.0,
                        [0.85, 0.92, 1.0],
                        0.15 + night * 0.55,
                        0.26,
                        0.55,
                        0.0,
                        false,
                        TEX_ENAMEL,
                        [4.0, 2.0],
                        0.7,
                    ),
                    false,
                );
            }
            // Tsing Ma Suspension Bridge spanning East Lantau Channel
            concrete_pier(batches, Vec3::new(1950.0, 42.0, -1950.0), 18.0, Vec3::new(1400.0, 6.0, 28.0), [0.68, 0.70, 0.74]);
            for &dx in &[-360.0_f32, 360.0_f32] {
                concrete_pier(batches, Vec3::new(1950.0 + dx, 88.0, -1950.0), 18.0, Vec3::new(12.0, 176.0, 24.0), [0.82, 0.84, 0.88]);
            }
        }

        // 14. ZSPD — Glowing Pudong Maglev Station Canopy & Gull-Wing Terminal Arches
        "ZSPD" => {
            emissive_box(batches, Vec3::new(10.0, 22.0, -90.0), 165.0, 0.0, 0.0, Vec3::new(260.0, 8.0, 48.0), [0.85, 0.92, 0.98], [0.25, 0.82, 1.0], 0.75 + night * 1.4);
        }

        // 15. ZBAA — Imperial Crimson & Gold Terraced Dragon Roof Ribs across Terminal 3
        "ZBAA" => {
            for zi in -4..=4 {
                emissive_box(
                    batches,
                    Vec3::new(480.0, 35.0, zi as f32 * 64.0),
                    0.0,
                    0.0,
                    0.0,
                    Vec3::new(155.0, 3.8, 12.0),
                    [0.88, 0.16, 0.14],
                    [1.0, 0.74, 0.18],
                    0.45 + night * 1.15,
                );
            }
        }

        // 16. VIDP — Sculpted Fluted White 102m Delhi Tower Crown & Illuminated Lotus/Solar Canopy
        "VIDP" => {
            batches.push(
                MeshKind::Cylinder,
                inst_tex(make_transform(Vec3::new(0.0, 28.0, 30.0), 107.0, 0.0, 0.0, Vec3::new(120.0, 5.0, 120.0)), [0.95, 0.92, 0.84], 1.0, [1.0, 0.85, 0.45], 0.35 + night * 0.9, 0.30, 0.5, 0.0, false, TEX_ENAMEL, [4.0, 4.0], 0.65),
                false,
            );
            for i in 0..8 {
                let ang = (i as f32 / 8.0) * std::f32::consts::TAU;
                concrete_pier(batches, Vec3::new(40.0 + ang.cos() * 8.5, 48.0, -140.0 + ang.sin() * 8.5), ang.to_degrees(), Vec3::new(1.8, 92.0, 4.2), [0.95, 0.96, 0.98]);
            }
        }

        // 17. VABB — Terminal 2 12-Column Blooming White & Gold Lotus Petals
        "VABB" => {
            for i in 0..12 {
                let ang = (i as f32 / 12.0) * std::f32::consts::TAU;
                let px = 240.0 + ang.cos() * 48.0;
                let pz = -320.0 + ang.sin() * 48.0;
                batches.push(
                    MeshKind::SweptWing,
                    inst(make_transform(Vec3::new(px, 34.0, pz), ang.to_degrees(), -16.0, 0.0, Vec3::new(44.0, 4.0, 28.0)), [0.97, 0.95, 0.90], 1.0, [1.0, 0.84, 0.42], 0.35 + night * 0.9, 0.28, 0.35, 0.0, false),
                    false,
                );
            }
        }

        // 18. EGLL — Heathrow Terminal 5 Wavy Single-Span Canopy & 87m White Steel Arch Accent
        "EGLL" => {
            batches.push(
                MeshKind::SweptWing,
                inst_tex(make_transform(Vec3::new(-380.0, 32.0, 0.0), 0.0, 0.0, 0.0, Vec3::new(145.0, 7.0, 340.0)), [0.94, 0.96, 0.98], 1.0, [0.45, 0.78, 1.0], 0.2 + night * 0.7, 0.24, 0.55, 0.0, false, TEX_ENAMEL, [4.0, 6.0], 0.7),
                false,
            );
            batches.push(
                MeshKind::Cylinder,
                inst(make_transform(Vec3::new(80.0, 40.0, -30.0), 0.0, 0.0, 0.0, Vec3::new(7.5, 76.0, 7.5)), [0.95, 0.96, 0.98], 1.0, [0.0, 0.0, 0.0], 0.0, 0.25, 0.75, 0.0, false),
                false,
            );
        }

        // 19. EGKK — Iconic 197m Elevated North Terminal Pier 6 Skybridge spanning over Active Taxiway!
        "EGKK" => {
            // Elevated glass-walled skybridge high enough (22m clearance) for heavy aircraft tails to taxi underneath
            let (sx, sz) = (-40.0_f32, -195.0_f32);
            for &dx in &[-92.0_f32, 92.0_f32] {
                concrete_pier(batches, Vec3::new(sx + dx, 13.0, sz), 260.0, Vec3::new(8.0, 26.0, 12.0), [0.76, 0.78, 0.82]);
            }
            batches.push(
                MeshKind::ChamferBox,
                inst_tex(make_transform(Vec3::new(sx, 25.0, sz), 260.0, 0.0, 0.0, Vec3::new(197.0, 7.5, 11.0)), [0.48, 0.64, 0.78], 1.0, [1.0, 0.92, 0.72], 0.35 + night * 0.95, 0.14, 0.72, 0.0, false, TEX_WINDOWS, [14.0, 1.0], 0.88),
                false,
            );
        }

        // 20. EGSS — Norman Foster Structural "Tree" Canopy Columns & Glowing Pyramidal Skylights
        "EGSS" => {
            for ix in -2..=2 {
                for iz in -1..=1 {
                    let px = 40.0 + ix as f32 * 52.0;
                    let pz = 280.0 + iz as f32 * 36.0;
                    batches.push(
                        MeshKind::Cone,
                        inst(make_transform(Vec3::new(px, 24.5, pz), 45.0, 0.0, 0.0, Vec3::new(36.0, 10.0, 36.0)), [0.94, 0.96, 0.99], 1.0, [0.7, 0.88, 1.0], 0.35 + night * 0.85, 0.25, 0.4, 0.0, false),
                        false,
                    );
                }
            }
        }

        // 21. EGLC — Canary Wharf One Canada Square Pyramid + Glowing White Cone + Royal Docks Cranes
        "EGLC" => {
            // One Canada Square Signature Tower & Illuminated Pyramid Roof
            batches.push(
                MeshKind::ChamferBox,
                inst_tex(make_transform(Vec3::new(-1850.0, 118.0, -120.0), 0.0, 0.0, 0.0, Vec3::new(56.0, 236.0, 56.0)), [0.74, 0.78, 0.84], 1.0, [1.0, 0.90, 0.65], 0.25 + night * 0.8, 0.24, 0.65, 0.0, false, TEX_WINDOWS, [4.0, 12.0], 0.88),
                false,
            );
            batches.push(
                MeshKind::Cone,
                inst(make_transform(Vec3::new(-1850.0, 252.0, -120.0), 45.0, 0.0, 0.0, Vec3::new(56.0, 34.0, 56.0)), [0.96, 0.98, 1.0], 1.0, [1.0, 0.92, 0.72], 1.6 + night * 2.2, 0.18, 0.5, 0.0, true),
                false,
            );
            // Historic Royal Docks Red Ship-Unloading Cranes along Dock Water Edge
            for ci in -1..=1 {
                let cx = ci as f32 * 260.0;
                concrete_pier(batches, Vec3::new(cx, 12.0, 195.0), 0.0, Vec3::new(5.5, 24.0, 5.5), [0.82, 0.18, 0.14]);
                emissive_box(batches, Vec3::new(cx, 24.0, 212.0), 0.0, 18.0, 0.0, Vec3::new(2.2, 2.2, 38.0), [0.86, 0.20, 0.14], [0.0, 0.0, 0.0], 0.0);
            }
        }

        // 22. ESSA — Iconic Black-and-White Split Cladding around 83m Arlanda Control Tower
        "ESSA" => {
            batches.push(
                MeshKind::Cylinder,
                inst(make_transform(Vec3::new(156.0, 36.0, -20.0), 0.0, 0.0, 0.0, Vec3::new(9.5, 72.0, 9.5)), [0.10, 0.12, 0.16], 1.0, [0.0, 0.0, 0.0], 0.0, 0.35, 0.45, 0.0, false),
                false,
            );
            batches.push(
                MeshKind::Cylinder,
                inst(make_transform(Vec3::new(164.0, 36.0, -20.0), 0.0, 0.0, 0.0, Vec3::new(9.5, 72.0, 9.5)), [0.95, 0.96, 0.98], 1.0, [0.0, 0.0, 0.0], 0.0, 0.30, 0.35, 0.0, false),
                false,
            );
        }

        // 23. ESUP — Cozy Falu-Red Swedish Lapland Timber Lodge Roof, Warm Hearth Glow & Timber Tower Porch
        "ESUP" => {
            // Falu-red Nordic timber lodge siding + steep snow-laden gable roof over Pajala Terminal (-10, -210)
            batches.push(
                MeshKind::ChamferBox,
                inst_tex(make_transform(Vec3::new(-10.0, 6.5, -210.0), 112.0, 0.0, 0.0, Vec3::new(124.0, 11.0, 48.0)), [0.64, 0.16, 0.12], 1.0, [1.0, 0.78, 0.40], 0.25 + night * 0.95, 0.58, 0.05, 0.0, false, TEX_WOOD, [6.0, 2.0], 0.85),
                false,
            );
            batches.push(
                MeshKind::Cone,
                inst(make_transform(Vec3::new(-10.0, 17.5, -210.0), 112.0, 0.0, 0.0, Vec3::new(136.0, 12.0, 56.0)), if snow { [0.94, 0.96, 0.99] } else { [0.22, 0.24, 0.28] }, 1.0, [0.0, 0.0, 0.0], 0.0, 0.72, 0.0, 0.0, false),
                false,
            );
            // Warm glowing Nordic timber cladding around Pajala Tower base (100, -190)
            batches.push(
                MeshKind::ChamferBox,
                inst_tex(make_transform(Vec3::new(100.0, 5.5, -190.0), 112.0, 0.0, 0.0, Vec3::new(22.0, 11.0, 22.0)), [0.58, 0.18, 0.12], 1.0, [1.0, 0.82, 0.44], 0.3 + night * 0.9, 0.62, 0.0, 0.0, false, TEX_WOOD, [3.0, 2.0], 0.88),
                false,
            );
        }

        // 24. LSZH — Zurich Midfield Dock E Solar-Louver Wing Roof
        "LSZH" => {
            emissive_box(batches, Vec3::new(160.0, 21.0, -120.0), 156.0, 0.0, 0.0, Vec3::new(255.0, 2.5, 52.0), [0.14, 0.26, 0.44], [0.2, 0.55, 0.9], 0.15 + night * 0.35);
        }

        // 25. LSGG — Iconic 140m Lake Geneva Jet d'Eau Fountain Plume & Glaciated Mont Blanc Horizon
        "LSGG" => {
            let fountain_h = 138.0 + (time_s * 3.1).sin() * 4.5;
            batches.push(
                MeshKind::Cone,
                inst(
                    make_transform(Vec3::new(1450.0, fountain_h * 0.5, 580.0), 0.0, 0.0, 0.0, Vec3::new(22.0, fountain_h, 22.0)),
                    [0.95, 0.98, 1.0],
                    0.78,
                    [0.88, 0.96, 1.0],
                    0.55 + night * 1.15,
                    0.25,
                    0.0,
                    0.0,
                    true,
                ),
                true,
            );
            batches.push(
                MeshKind::Cone,
                inst_tex(make_transform(Vec3::new(2900.0, 480.0, 2650.0), 0.0, 0.0, 0.0, Vec3::new(2100.0, 980.0, 2100.0)), [0.95, 0.97, 1.0], 1.0, [0.0, 0.0, 0.0], 0.0, 0.85, 0.0, 2.0, false, TEX_TERRAIN, [8.0, 6.0], 0.6),
                false,
            );
        }

        // 26. EDDF — Frankfurt Runway 18 / Taxiway Bridge Overpass Spanning Over A3 Autobahn + A380 Super-Hangar
        "EDDF" => {
            // Elevated Taxiway Overpass spanning Autobahn (0, -780)
            concrete_pier(batches, Vec3::new(-420.0, 8.5, -780.0), 69.0, Vec3::new(42.0, 17.0, 110.0), [0.68, 0.70, 0.74]);
            emissive_box(batches, Vec3::new(-420.0, 17.2, -780.0), 69.0, 0.0, 0.0, Vec3::new(40.0, 0.5, 110.0), [0.22, 0.23, 0.25], [0.95, 0.78, 0.16], 0.35 + night * 0.6);
            // Colossal Lufthansa A380 Hangar
            concrete_pier(batches, Vec3::new(-480.0, 18.0, -340.0), 69.0, Vec3::new(140.0, 36.0, 110.0), [0.84, 0.86, 0.90]);
            emissive_box(batches, Vec3::new(-480.0, 28.0, -284.0), 69.0, 0.0, 0.0, Vec3::new(120.0, 5.0, 2.5), [0.96, 0.74, 0.12], [0.96, 0.74, 0.12], 0.65 + night * 1.1);
        }

        // 27. EDDM — Munich Airport Center (MAC) Luminous White Tension Membrane Canopy between T1 & T2
        "EDDM" => {
            batches.push(
                MeshKind::SweptWing,
                inst_tex(
                    make_transform(Vec3::new(30.0, 29.0, 0.0), 81.0, 0.0, 0.0, Vec3::new(280.0, 6.0, 180.0)),
                    [0.98, 0.98, 1.0],
                    0.92,
                    [0.85, 0.94, 1.0],
                    0.42 + night * 1.1,
                    0.28,
                    0.2,
                    0.0,
                    false,
                    TEX_CONCRETE,
                    [4.0, 4.0],
                    0.4,
                ),
                false,
            );
        }

        // 28. EDDI — Iconic Berlin Tempelhof Monumental Curved Hangar Arc Roof + Park Festival Tents
        "EDDI" => {
            for &dx in &[-180.0_f32, 0.0, 180.0] {
                batches.push(
                    MeshKind::SweptWing,
                    inst(make_transform(Vec3::new(dx, 28.0, -310.0), 0.0, 0.0, 0.0, Vec3::new(175.0, 4.5, 42.0)), [0.74, 0.72, 0.68], 1.0, [0.0, 0.0, 0.0], 0.0, 0.55, 0.25, 0.0, false),
                    false,
                );
            }
            // Tempelhofer Feld colorful pop-up festival tents on the inactive runway park
            let tent_cols = [[0.92, 0.24, 0.22], [0.22, 0.66, 0.92], [0.95, 0.74, 0.16]];
            for ti in 0..6 {
                let tx = -360.0 + ti as f32 * 145.0;
                let tz = 35.0 + (ti % 2) as f32 * 55.0;
                batches.push(
                    MeshKind::Cone,
                    inst(make_transform(Vec3::new(tx, 3.2, tz), 0.0, 0.0, 0.0, Vec3::new(11.0, 6.4, 11.0)), tent_cols[ti % tent_cols.len()], 1.0, [0.0, 0.0, 0.0], 0.0, 0.75, 0.0, 0.0, false),
                    false,
                );
            }
        }

        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::airports::all_airports;

    #[test]
    fn all_28_airports_build_iconic_3d_landmarks() {
        let mut batches = SceneBatches::new();
        for ap in all_airports() {
            batches.clear();
            push_airport_iconic_landmarks(&mut batches, ap, 0.4, false, 12.5);
            let total: usize = batches.opaque.iter().map(|v| v.len()).sum::<usize>()
                + batches.transparent.iter().map(|v| v.len()).sum::<usize>();
            assert!(
                total > 0,
                "Airport {} ({}) emitted 0 iconic 3D landmark instances!",
                ap.icao,
                ap.name
            );
            for bucket in batches.opaque.iter().chain(batches.transparent.iter()) {
                for raw in bucket {
                    for col in raw.model {
                        assert!(col.iter().all(|v| v.is_finite()), "Non-finite matrix in {} iconic landmark", ap.icao);
                    }
                }
            }
        }
    }
}
