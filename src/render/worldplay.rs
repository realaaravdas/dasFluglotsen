//! Things the walking / driving player adds to the scene: electric airside buggies (with their drivers, roof beacons and
//! headlights), loose gear (flashlight, handheld radio), the elevator cabin shell while riding, and the flashlight
//! and steering wheel in first person.  All of it is a pure function of `sim.player`.
use crate::render::mesh::{inst, make_transform, MeshKind};
use crate::render::scene::{airlights, push_model, Pose, SceneBatches};
use crate::sim::player::{Buggy, ItemKind, PlayerLocation, RidePhase};
use crate::sim::Simulation;
use glam::{Mat4, Vec3};

fn slab(b: &mut SceneBatches, c: Vec3, size: Vec3, rgb: [f32; 3], emi: f32, rough: f32, metal: f32, unlit: bool) {
    b.push(
        MeshKind::Box,
        inst(make_transform(c, 0.0, 0.0, 0.0, size), rgb, 1.0, rgb, emi, rough, metal, 0.0, unlit),
        false,
    );
}

fn lamp_box(b: &mut SceneBatches, c: Vec3, size: Vec3, rgb: [f32; 3], emi: f32) {
    b.push(MeshKind::Box, inst(make_transform(c, 0.0, 0.0, 0.0, size), rgb, 1.0, rgb, emi, 0.5, 0.0, 0.0, true), false);
}

/// Everything the world player adds.  Call after `crew::sim_crew`.
pub fn push_world_play(b: &mut SceneBatches, sim: &Simulation, time_s: f32, night: f32) {
    let pw = &sim.player;
    let cam = crate::render::crew::cam_pos();
    for (i, bg) in pw.buggies.iter().enumerate() {
        let d = ((bg.pos[0] - cam.x).powi(2) + (bg.pos[1] - cam.z).powi(2)).sqrt();
        if d > 650.0 {
            continue;
        }
        let mine = pw.location == PlayerLocation::InBuggy && pw.buggy == Some(i);
        push_buggy(b, bg, mine, cam, time_s, night);
    }
    push_items(b, sim, time_s, night);
    if let Some(r) = pw.ride {
        if r.phase == RidePhase::Moving {
            push_elevator_shell(b, sim, night, time_s);
        }
    }
    if pw.is_away() && pw.location != PlayerLocation::Elevator {
        push_held(b, sim, time_s);
    }
}

fn push_buggy(b: &mut SceneBatches, bg: &Buggy, _mine: bool, cam: Vec3, time_s: f32, night: f32) {
    let pos = Vec3::new(bg.pos[0], 0.0, bg.pos[1]);
    let xf = make_transform(pos, bg.heading_deg, 0.0, 0.0, Vec3::ONE);
    // body: the shared crew buggy model, tinted by the paint of this unit through its livery stand-in (plain model)
    crate::render::crew::set_glass_clear(true);
    push_model(b, "crew_buggy", xf, None, &Pose::STATIC, night);
    crate::render::crew::set_glass_clear(false);
    // painted nose / door stripe so each unit reads differently
    let pcol = bg.paint;
    let at = |fl: f32, rl: f32, y: f32| xf.transform_point3(Vec3::new(rl, y, -fl));
    for sg in [-1.0f32, 1.0] {
        b.push(
            MeshKind::Box,
            inst(make_transform(at(0.0, sg * 0.86, 0.62), bg.heading_deg, 0.0, 0.0, Vec3::new(0.03, 0.10, 1.9)), pcol, 1.0, [0.0; 3], 0.0, 0.5, 0.0, 0.0, false),
            false,
        );
    }
    // light bar and amber beacon on a short roof frame
    let roof_y = 1.92;
    for (sx, sz) in [(-0.74f32, -0.5f32), (0.74, -0.5), (-0.74, 0.9), (0.74, 0.9)] {
        b.push(
            MeshKind::Box,
            inst(make_transform(at(sz, sx, roof_y * 0.5), bg.heading_deg, 0.0, 0.0, Vec3::new(0.05, roof_y, 0.05)), [0.14, 0.15, 0.16], 1.0, [0.0; 3], 0.0, 0.5, 0.4, 0.0, false),
            false,
        );
    }
    b.push(
        MeshKind::Box,
        inst(make_transform(at(0.2, 0.0, roof_y + 0.03), bg.heading_deg, 0.0, 0.0, Vec3::new(1.62, 0.06, 1.75)), [0.93, 0.94, 0.95], 1.0, [0.0; 3], 0.0, 0.45, 0.1, 0.0, false),
        false,
    );
    let amber = airlights::SODIUM;
    let blink = (time_s * 2.4 + bg.id as f32 * 0.37).fract() < 0.42 || bg.speed_mps.abs() > 0.5;
    let bar_e = if blink { 1.8 } else { 0.25 };
    lamp_box(b, at(0.2, 0.0, roof_y + 0.1), Vec3::new(0.5, 0.05, 0.09), amber, bar_e * 0.6);
    airlights::vehicle_lights(b, pos, bg.heading_deg, 0.82, 1.55, roof_y - 0.1, bg.speed_mps.abs() > 0.2 || bg.occupied, false, true, bg.id, false);
    // driver (left hand seat); in first person only a steering wheel is drawn
    if bg.occupied {
        let eye = bg.eye();
        let first_person = (Vec3::new(eye[0], eye[1], eye[2]) - cam).length() < 0.9;
        if !first_person {
            let look = crate::render::crew::RAMP;
            crate::render::crew::driver(b, "crew_buggy", pos, bg.heading_deg, 0.0, &look, bg.steer, false, time_s, bg.id as f32 * 2.1, night);
        } else {
            let wheel_c = at(0.55, -0.30, 1.06);
            let tilt = make_transform(wheel_c, bg.heading_deg, -52.0, bg.steer * 70.0, Vec3::new(0.32, 0.03, 0.32));
            b.push(MeshKind::Cylinder, inst(tilt, [0.07, 0.07, 0.08], 1.0, [0.0; 3], 0.0, 0.6, 0.0, 0.0, false), false);
            let hub = make_transform(wheel_c, bg.heading_deg, -52.0, bg.steer * 70.0, Vec3::new(0.09, 0.05, 0.09));
            b.push(MeshKind::Cylinder, inst(hub, [0.3, 0.3, 0.32], 1.0, [0.0; 3], 0.0, 0.4, 0.5, 0.0, false), false);
        }
    }
}

fn push_items(b: &mut SceneBatches, sim: &Simulation, time_s: f32, night: f32) {
    let ap = sim.current_airport();
    let tw = &ap.towers[sim.state.current_tower_idx % ap.towers.len()];
    // little rubber tray under the gear in the cab
    let s = tw.cab_radius_m / 9.0;
    let (gx, gz) = (tw.pos[0], tw.pos[2] + 3.0 * s);
    if sim.player.items.iter().any(|i| !i.held && i.pos[1] > tw.cab_height_m - 1.0 && i.pos[1] < tw.cab_height_m + 1.0 && (i.pos[2] - gz).abs() < 1.5) {
        slab(b, Vec3::new(gx, tw.cab_height_m + 0.03, gz), Vec3::new(1.3, 0.04, 0.5), [0.10, 0.11, 0.12], 0.0, 0.8, 0.0, false);
    }
    for it in &sim.player.items {
        if it.held {
            continue;
        }
        let p = Vec3::new(it.pos[0], it.pos[1], it.pos[2]);
        match it.kind {
            ItemKind::Flashlight => {
                let xf = make_transform(p + Vec3::new(0.0, 0.035, 0.0), it.yaw_deg, 0.0, 90.0, Vec3::new(0.05, 0.19, 0.05));
                b.push(MeshKind::Cylinder, inst(xf, [0.08, 0.08, 0.09], 1.0, [0.0; 3], 0.0, 0.35, 0.7, 0.0, false), false);
                let lens = make_transform(p + Vec3::new(0.0, 0.035, 0.0) + Vec3::new(it.yaw_deg.to_radians().sin(), 0.0, -it.yaw_deg.to_radians().cos()) * 0.1, it.yaw_deg, 0.0, 90.0, Vec3::new(0.062, 0.02, 0.062));
                b.push(MeshKind::Cylinder, inst(lens, [1.0, 0.95, 0.8], 1.0, [1.0, 0.9, 0.6], 0.5, 0.2, 0.0, 0.0, false), false);
            }
            ItemKind::Radio => {
                let xf = make_transform(p + Vec3::new(0.0, 0.045, 0.0), it.yaw_deg, 0.0, 0.0, Vec3::new(0.07, 0.09, 0.035));
                b.push(MeshKind::Box, inst(xf, [0.06, 0.07, 0.08], 1.0, [0.0; 3], 0.0, 0.45, 0.2, 0.0, false), false);
                let ant = make_transform(p + Vec3::new(0.02, 0.12, 0.0), it.yaw_deg, 0.0, 0.0, Vec3::new(0.008, 0.10, 0.008));
                b.push(MeshKind::Cylinder, inst(ant, [0.04, 0.04, 0.04], 1.0, [0.0; 3], 0.0, 0.5, 0.2, 0.0, false), false);
                let scr = make_transform(p + Vec3::new(0.0, 0.065, -0.019), it.yaw_deg, 0.0, 0.0, Vec3::new(0.04, 0.02, 0.004));
                b.push(MeshKind::Box, inst(scr, [0.2, 0.9, 0.5], 1.0, [0.2, 0.9, 0.5], 1.2, 0.3, 0.0, 0.0, true), false);
            }
        }
        // soft pulse so a lone item is easy to spot
        let pulse = 0.5 + 0.5 * (time_s * 2.2).sin();
        let _ = night;
        lamp_box(b, p + Vec3::new(0.0, 0.2 + 0.02 * pulse, 0.0), Vec3::new(0.02, 0.02, 0.02), [1.0, 0.85, 0.45], 0.6 + 0.8 * pulse);
    }
}

fn push_elevator_shell(b: &mut SceneBatches, sim: &Simulation, night: f32, time_s: f32) {
    let _ = night;
    let Some(r) = sim.player.ride else { return };
    let (w, d, h) = (1.9f32, 1.7f32, 2.55f32);
    let o = Vec3::from(r.car);
    let yaw = r.car_yaw;
    let (sn, cs) = yaw.to_radians().sin_cos();
    // car-local (x right, y up, z toward the back wall; the doors are at -z) to world
    let at = |x: f32, y: f32, z: f32| o + Vec3::new(x * cs - z * sn, y, x * sn + z * cs);
    let bx = |b: &mut SceneBatches, c: Vec3, size: Vec3, rgb: [f32; 3], emi: f32, rough: f32, metal: f32, unlit: bool| {
        b.push(MeshKind::Box, inst(make_transform(c, yaw, 0.0, 0.0, size), rgb, 1.0, rgb, emi, rough, metal, 0.0, unlit), false);
    };
    let steel = [0.50, 0.52, 0.55];
    let t = 0.08;
    // the ceiling panel lights the car: no sun or sky reaches inside a closed steel box, so the surfaces carry the
    // lamp's bounce as a faint self-illumination (stronger nearer the lamp: ceiling, then walls, then floor)
    let lit = 0.16 + 0.10 * (1.0 - r.door);
    bx(b, at(0.0, -t * 0.5, 0.0), Vec3::new(w + 0.3, t, d + 0.3), [0.16, 0.17, 0.18], lit * 0.6, 0.4, 0.1, false);
    bx(b, at(0.0, h + t * 0.5, 0.0), Vec3::new(w + 0.3, t, d + 0.3), [0.7, 0.7, 0.72], lit * 1.4, 0.5, 0.1, false);
    lamp_box(b, at(0.0, h - 0.005, 0.0), Vec3::new(w * 0.7, 0.01, d * 0.6), [1.0, 0.95, 0.85], 1.8);
    // side and back walls
    bx(b, at(-w * 0.5 - t * 0.5, h * 0.5, 0.0), Vec3::new(t, h, d + 0.2), steel, lit, 0.3, 0.8, false);
    bx(b, at(w * 0.5 + t * 0.5, h * 0.5, 0.0), Vec3::new(t, h, d + 0.2), steel, lit, 0.3, 0.8, false);
    bx(b, at(0.0, h * 0.5, d * 0.5 + t * 0.5), Vec3::new(w + 0.2, h, t), steel, lit, 0.3, 0.8, false);
    // front: jambs and a header around the door opening, then the two sliding panels (at the cab level the cab's own
    // lift doors are the ones you see, animated from the same value)
    let open_w = w - 0.5;
    for sg in [-1.0f32, 1.0] {
        bx(b, at(sg * (open_w * 0.5 + 0.13), h * 0.5, -d * 0.5 - t * 0.5), Vec3::new(0.26, h, t), steel, lit, 0.3, 0.8, false);
    }
    bx(b, at(0.0, h - 0.15, -d * 0.5 - t * 0.5), Vec3::new(w, 0.3, t), steel, 0.0, 0.3, 0.8, false);
    let tw_cab_y = {
        let ap = sim.current_airport();
        ap.towers[sim.state.current_tower_idx % ap.towers.len()].cab_height_m
    };
    let at_cab = (r.y - tw_cab_y).abs() < 0.5;
    if !at_cab {
        for sg in [-1.0f32, 1.0] {
            // each panel slides into its side pocket
            let x = sg * (open_w * 0.25 + r.door * open_w * 0.5);
            bx(b, at(x, (h - 0.3) * 0.5, -d * 0.5 - t * 0.5 + 0.02), Vec3::new(open_w * 0.5 + 0.01, h - 0.3, 0.035), [0.36, 0.37, 0.38], lit, 0.42, 0.55, false);
            // rubber meeting edge on the leading side of each leaf
            bx(b, at(x - sg * open_w * 0.25, (h - 0.3) * 0.5, -d * 0.5 - t * 0.5 + 0.022), Vec3::new(0.016, h - 0.3, 0.046), [0.03, 0.03, 0.03], 0.0, 0.8, 0.0, false);
        }
        // floor sill (the leaves run in its groove)
        bx(b, at(0.0, 0.006, -d * 0.5 - t * 0.5), Vec3::new(open_w + 0.1, 0.012, 0.12), [0.55, 0.56, 0.57], 0.0, 0.35, 0.9, false);
    }
    // handrails and a mirror-dark band on the back wall
    for sg in [-1.0f32, 1.0] {
        bx(b, at(sg * (w * 0.5 - 0.05), 0.95, 0.0), Vec3::new(0.04, 0.04, d - 0.3), [0.75, 0.75, 0.78], 0.0, 0.2, 0.9, false);
    }
    bx(b, at(0.0, 1.2, d * 0.5 - 0.005), Vec3::new(w - 0.1, 0.9, 0.012), [0.06, 0.07, 0.08], 0.0, 0.1, 0.9, false);
    // car operating panel beside the doors, the lit button of the destination, and a direction arrow above the doors
    bx(b, at(w * 0.5 - 0.03, 1.25, -0.5), Vec3::new(0.02, 0.5, 0.2), [0.1, 0.1, 0.11], 0.0, 0.4, 0.5, false);
    let pulse = 0.75 + 0.25 * (time_s * 3.0).sin();
    lamp_box(b, at(w * 0.5 - 0.045, 1.4, -0.5), Vec3::new(0.01, 0.05, 0.05), [1.0, 0.55, 0.12], 1.6 * pulse);
    let moving = r.v.abs() > 0.05;
    let arrow_y = if r.v > 0.0 { 0.04 } else { -0.04 };
    lamp_box(b, at(0.0, h - 0.40, -d * 0.5 + 0.02), Vec3::new(0.34, 0.12, 0.01), [0.05, 0.05, 0.05], 0.0);
    if moving {
        lamp_box(b, at(-0.10, h - 0.40 + arrow_y * 0.5, -d * 0.5 + 0.015), Vec3::new(0.05, 0.05, 0.01), [1.0, 0.6, 0.15], 2.2);
    }
}

/// Hand-held gear in first person: flashlight (with a lit lens) when it is on or held, otherwise nothing.
fn push_held(b: &mut SceneBatches, sim: &Simulation, time_s: f32) {
    let pw = &sim.player;
    if pw.location != PlayerLocation::OnFoot || pw.seated.is_some() {
        return;
    }
    let held_flash = pw.items.iter().any(|i| i.held && i.kind == ItemKind::Flashlight);
    if !held_flash {
        return;
    }
    let p = Vec3::from(pw.cam.pos);
    let l = (Vec3::from(pw.cam.look) - p).normalize_or_zero();
    if l.length_squared() < 0.5 {
        return;
    }
    let r = Vec3::new(-l.z, 0.0, l.x).normalize_or_zero();
    let up = r.cross(l).normalize_or_zero();
    let base = p + l * 0.50 + r * 0.24 - up * 0.26;
    // orientation: cylinder axis (local Y) along the view direction
    let basis = Mat4::from_cols(r.extend(0.0), l.extend(0.0), (-up).extend(0.0), base.extend(1.0));
    let body = basis * Mat4::from_scale(Vec3::new(0.04, 0.17, 0.04));
    b.push(MeshKind::Cylinder, inst(body, [0.07, 0.07, 0.08], 1.0, [0.0; 3], 0.0, 0.35, 0.7, 0.0, false), false);
    let head = Mat4::from_cols(r.extend(0.0), l.extend(0.0), (-up).extend(0.0), (base + l * 0.095).extend(1.0)) * Mat4::from_scale(Vec3::new(0.055, 0.045, 0.055));
    let on = pw.flash_on && pw.battery > 0.0;
    let glow = if on { 2.2 } else { 0.0 };
    b.push(MeshKind::Cylinder, inst(head, [0.85, 0.85, 0.82], 1.0, [1.0, 0.92, 0.7], glow, 0.3, 0.5, 0.0, false), false);
    let _ = time_s;
}
