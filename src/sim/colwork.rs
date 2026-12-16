//! Watch-team behaviour: the three colleagues in the tower cab sit at their consoles, and every now and then get up,
//! walk (grid A* around the furniture, through the balcony door when needed) to a task spot - coffee, printer,
//! equipment rack, a window with binoculars, the balcony rail, a round behind a controller's chair - do the matching
//! animation for a while and walk back.  Purely cosmetic (no effect on traffic); deterministic per-colleague LCG so
//! the main sim RNG stream is untouched.  Positions are cab-local metres, yaw is a heading in degrees (0 = -Z).
use super::tower::{balcony_outer_r, balcony_walkable, cab_blocked, Colleague, TowerSim, BALCONY_DOOR_DEG};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::BinaryHeap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColTask {
    /// Sitting at the own console (controllers) / the double-L desk (watch commander).
    Console,
    Coffee,
    Printer,
    Rack,
    Window,
    Balcony,
    /// Supervisor only: stand behind a controller and watch the scope.
    Rounds,
    /// Two colleagues meet on the open floor in front of the commander's desk and talk (hand-over, traffic gossip).
    Chat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColPose {
    Stand,
    Walk,
    Type,
    Read,
    Sip,
    Rack,
    Binoc,
    Rail,
    Clip,
    Gesture,
}

/// A place to do something: stand position, heading, animation and whether the person sits.
#[derive(Debug, Clone, Copy)]
pub struct Spot {
    pub pos: [f32; 2],
    pub yaw: f32,
    pub pose: ColPose,
    pub seated: bool,
}

const GRID: f32 = 0.25;
const WALK_SPEED: f32 = 1.15;

fn lcg(s: &mut u32) -> f32 {
    *s = s.wrapping_mul(1664525).wrapping_add(1013904223);
    ((*s >> 8) & 0xffff) as f32 / 65535.0
}

fn dir(deg: f32) -> [f32; 2] {
    let a = deg.to_radians();
    [a.sin(), -a.cos()]
}

fn rot_local(yaw_deg: f32, lx: f32, lz: f32) -> [f32; 2] {
    let (s, c) = yaw_deg.to_radians().sin_cos();
    [lx * c - lz * s, lx * s + lz * c]
}

/// Console bay angle of controller `who` (0 = ground, 1 = local).
fn bay_deg(who: usize) -> f32 {
    if who == 0 {
        -29.0
    } else {
        29.0
    }
}

/// Where task `task` happens for colleague `who` (variant picks one of several equivalent spots).
pub fn spot(task: ColTask, who: usize, variant: u32, r: f32) -> Spot {
    let s = r / 9.0;
    let edge_r = (r * 0.84).max(4.4);
    match task {
        ColTask::Console => {
            if who < 2 {
                let th = bay_deg(who);
                let pr = edge_r - 0.92;
                let d = dir(th);
                Spot { pos: [d[0] * pr, d[1] * pr], yaw: th, pose: ColPose::Type, seated: true }
            } else {
                // watch commander: the chair inside the double-L desk on the back wall, overlooking every position
                Spot { pos: [0.0, super::tower::cmd_desk_z(r) + 0.95], yaw: 0.0, pose: ColPose::Read, seated: true }
            }
        }
        ColTask::Coffee => Spot { pos: [-r * 0.42, r * 0.34 - 1.2], yaw: 180.0, pose: ColPose::Sip, seated: false },
        ColTask::Printer => {
            let d = dir(196.0);
            let br = r * 0.8 - 1.0;
            Spot { pos: [d[0] * br, d[1] * br], yaw: 196.0, pose: ColPose::Clip, seated: false }
        }
        ColTask::Rack => {
            // south-west racks, and the one at 152 deg behind the commander's desk
            let a = [218.0, 242.0, 152.0][(variant % 3) as usize];
            let d = dir(a);
            let rr = r * 0.86 - 0.98;
            Spot { pos: [d[0] * rr, d[1] * rr], yaw: a, pose: ColPose::Rack, seated: false }
        }
        ColTask::Window => {
            let a = if variant % 2 == 0 { 128.0 } else { 82.0 };
            let d = dir(a);
            let rr = (r - 1.4).max(3.5) - 0.1;
            Spot { pos: [d[0] * rr, d[1] * rr], yaw: a, pose: ColPose::Binoc, seated: false }
        }
        ColTask::Balcony => {
            let a = if variant % 2 == 0 { BALCONY_DOOR_DEG + 34.0 } else { BALCONY_DOOR_DEG - 34.0 };
            let d = dir(a);
            let rr = balcony_outer_r(r) - 0.75;
            Spot { pos: [d[0] * rr, d[1] * rr], yaw: a, pose: ColPose::Rail, seated: false }
        }
        ColTask::Chat => {
            // two stations facing each other across a ~1.5 m gap on the open floor between consoles and core
            let side = if who % 2 == 0 { -1.0 } else { 1.0 };
            let z = 2.1 * s.max(0.8);
            Spot { pos: [side * 0.75, z], yaw: if side < 0.0 { 90.0 } else { 270.0 }, pose: ColPose::Gesture, seated: false }
        }
        ColTask::Rounds => {
            let th = bay_deg(variant as usize % 2);
            let d = dir(th);
            let pr = edge_r - 2.1;
            Spot { pos: [d[0] * pr, d[1] * pr], yaw: th, pose: if variant % 3 == 0 { ColPose::Gesture } else { ColPose::Read }, seated: false }
        }
    }
}

fn cell_ok(r: f32, x: f32, z: f32) -> bool {
    if !balcony_walkable(r, x, z) {
        return false;
    }
    // beyond the room radius only the corridor / catwalk rules apply (same as `TowerSim::move_player`)
    (x * x + z * z).sqrt() > (r - 1.4).max(3.5) || !cab_blocked(r, x, z, &[])
}

/// Nearest walkable point to `p` (spiral search, up to ~3 m).
fn nearest_ok(r: f32, p: [f32; 2]) -> [f32; 2] {
    if cell_ok(r, p[0], p[1]) {
        return p;
    }
    let mut best = p;
    let mut bd = f32::MAX;
    for ix in -12..=12 {
        for iz in -12..=12 {
            let q = [p[0] + ix as f32 * GRID, p[1] + iz as f32 * GRID];
            let d = (q[0] - p[0]).hypot(q[1] - p[1]);
            if d < bd && cell_ok(r, q[0], q[1]) {
                bd = d;
                best = q;
            }
        }
    }
    best
}

#[derive(PartialEq)]
struct Node {
    f: f32,
    i: usize,
}
impl Eq for Node {}
impl Ord for Node {
    fn cmp(&self, o: &Self) -> Ordering {
        o.f.partial_cmp(&self.f).unwrap_or(Ordering::Equal)
    }
}
impl PartialOrd for Node {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// Grid A* between two walkable points; returns waypoints (excluding the start, including the goal), smoothed.
pub fn plan(r: f32, from: [f32; 2], to: [f32; 2]) -> Vec<[f32; 2]> {
    let half = balcony_outer_r(r) + 1.0;
    let n = ((2.0 * half) / GRID) as i32 + 1;
    let to_cell = |p: [f32; 2]| -> (i32, i32) { (((p[0] + half) / GRID).round() as i32, ((p[1] + half) / GRID).round() as i32) };
    let from_cell = |c: (i32, i32)| -> [f32; 2] { [c.0 as f32 * GRID - half, c.1 as f32 * GRID - half] };
    let (sc, gc) = (to_cell(from), to_cell(to));
    let idx = |c: (i32, i32)| (c.1 * n + c.0) as usize;
    let inb = |c: (i32, i32)| c.0 >= 0 && c.1 >= 0 && c.0 < n && c.1 < n;
    let mut g = vec![f32::MAX; (n * n) as usize];
    let mut prev = vec![usize::MAX; (n * n) as usize];
    let mut heap = BinaryHeap::new();
    g[idx(sc)] = 0.0;
    heap.push(Node { f: 0.0, i: idx(sc) });
    let h = |c: (i32, i32)| (((c.0 - gc.0) as f32).hypot((c.1 - gc.1) as f32)) * GRID;
    let mut found = false;
    let mut guard = 0;
    let mut closed = vec![false; (n * n) as usize];
    while let Some(Node { i, .. }) = heap.pop() {
        if closed[i] {
            continue;
        }
        closed[i] = true;
        guard += 1;
        if guard > 200_000 {
            break;
        }
        let c = ((i as i32) % n, (i as i32) / n);
        if c == gc {
            found = true;
            break;
        }
        for dz in -1..=1 {
            for dx in -1..=1 {
                if dx == 0 && dz == 0 {
                    continue;
                }
                let nc = (c.0 + dx, c.1 + dz);
                if !inb(nc) {
                    continue;
                }
                let p = from_cell(nc);
                if !cell_ok(r, p[0], p[1]) && nc != gc {
                    continue;
                }
                // no corner cutting through blocked cells
                if dx != 0 && dz != 0 {
                    let a = from_cell((c.0 + dx, c.1));
                    let b = from_cell((c.0, c.1 + dz));
                    if !cell_ok(r, a[0], a[1]) || !cell_ok(r, b[0], b[1]) {
                        continue;
                    }
                }
                let step = if dx != 0 && dz != 0 { 1.4142 } else { 1.0 } * GRID;
                let ng = g[i] + step;
                if ng < g[idx(nc)] {
                    g[idx(nc)] = ng;
                    prev[idx(nc)] = i;
                    heap.push(Node { f: ng + h(nc), i: idx(nc) });
                }
            }
        }
    }
    if !found {
        return vec![to];
    }
    let mut cells = vec![];
    let mut cur = idx(gc);
    while cur != usize::MAX && cur != idx(sc) {
        cells.push(from_cell(((cur as i32) % n, (cur as i32) / n)));
        cur = prev[cur];
    }
    cells.reverse();
    // string-pulling: drop waypoints while the straight segment stays walkable
    let mut out: Vec<[f32; 2]> = vec![];
    let mut anchor = from;
    let mut i = 0;
    while i < cells.len() {
        let mut j = cells.len() - 1;
        while j > i {
            if segment_ok(r, anchor, cells[j]) {
                break;
            }
            j -= 1;
        }
        out.push(cells[j]);
        anchor = cells[j];
        i = j + 1;
    }
    out
}

fn segment_ok(r: f32, a: [f32; 2], b: [f32; 2]) -> bool {
    let d = (b[0] - a[0]).hypot(b[1] - a[1]);
    let n = (d / 0.12).ceil().max(1.0) as i32;
    (1..=n).all(|k| {
        let t = k as f32 / n as f32;
        cell_ok(r, a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t)
    })
}

fn turn_toward(cur: f32, target: f32, max: f32) -> f32 {
    let d = (target - cur + 540.0).rem_euclid(360.0) - 180.0;
    cur + d.clamp(-max, max)
}

fn heading_of(dx: f32, dz: f32) -> f32 {
    dx.atan2(-dz).to_degrees()
}

/// Signed smallest difference a - b in degrees (-180..180).
fn ang_diff(a: f32, b: f32) -> f32 {
    (a - b + 540.0).rem_euclid(360.0) - 180.0
}

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The point `dist` metres further along the route from `pos` (through waypoints `path[i..]`).
fn lookahead(path: &[[f32; 2]], i: usize, pos: [f32; 2], dist: f32) -> [f32; 2] {
    let mut left = dist;
    let mut a = pos;
    for &b in &path[i..] {
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        if l >= left {
            let t = left / l.max(1e-6);
            return [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        }
        left -= l;
        a = b;
    }
    a
}

/// Remaining route length from `pos` through `path[i..]`.
fn route_left(path: &[[f32; 2]], i: usize, pos: [f32; 2]) -> f32 {
    let mut a = pos;
    let mut sum = 0.0;
    for &b in &path[i..] {
        sum += (b[0] - a[0]).hypot(b[1] - a[1]);
        a = b;
    }
    sum
}

/// Pick the next excursion for colleague `i` (never the one it is already on).
fn pick_task(i: usize, c: &mut Colleague) -> ColTask {
    let u = lcg(&mut c.rng);
    let table: &[(ColTask, f32)] = match i {
        0 => &[(ColTask::Printer, 0.22), (ColTask::Coffee, 0.20), (ColTask::Window, 0.16), (ColTask::Chat, 0.20), (ColTask::Rack, 0.12), (ColTask::Balcony, 0.10)],
        1 => &[(ColTask::Coffee, 0.24), (ColTask::Window, 0.20), (ColTask::Balcony, 0.20), (ColTask::Chat, 0.20), (ColTask::Printer, 0.16)],
        _ => &[(ColTask::Rounds, 0.30), (ColTask::Chat, 0.22), (ColTask::Rack, 0.16), (ColTask::Balcony, 0.12), (ColTask::Coffee, 0.12), (ColTask::Printer, 0.08)],
    };
    let mut acc = 0.0;
    for (t, w) in table {
        acc += w;
        if u <= acc {
            return *t;
        }
    }
    table[0].0
}

fn dwell_for(task: ColTask, c: &mut Colleague) -> f32 {
    let u = lcg(&mut c.rng);
    match task {
        ColTask::Console => 9.0 + 14.0 * u,
        ColTask::Chat => 14.0 + 10.0 * u,
        ColTask::Coffee => 14.0 + 6.0 * u,
        ColTask::Printer => 9.0 + 5.0 * u,
        ColTask::Rack => 11.0 + 6.0 * u,
        ColTask::Window => 12.0 + 8.0 * u,
        ColTask::Balcony => 16.0 + 10.0 * u,
        ColTask::Rounds => 10.0 + 6.0 * u,
    }
}

/// Start walking to `task`: plans the route and stores the spot.
fn begin_task(c: &mut Colleague, i: usize, task: ColTask, r: f32) {
    let variant = (lcg(&mut c.rng) * 7.0) as u32 + if task == ColTask::Rounds { i as u32 } else { 0 };
    let sp = spot(task, i, variant, r);
    let goal = nearest_ok(r, sp.pos);
    let start = nearest_ok(r, [c.local_pos[0], c.local_pos[2]]);
    let mut path = Vec::new();
    if (start[0] - c.local_pos[0]).hypot(start[1] - c.local_pos[2]) > 0.02 {
        path.push(start);
    }
    path.extend(plan(r, start, goal));
    if (goal[0] - sp.pos[0]).hypot(goal[1] - sp.pos[1]) > 0.02 {
        path.push(sp.pos);
    }
    c.task = task;
    c.path = path;
    c.path_i = 0;
    c.spot_pos = sp.pos;
    c.spot_yaw = sp.yaw;
    c.spot_pose = sp.pose;
    c.spot_seated = sp.seated;
    c.arrived = false;
    c.pose = ColPose::Walk;
    c.task_left_s = dwell_for(task, c);
}

/// Like `begin_task(Chat)` but with an explicit station parity (the partner takes the opposite side).
fn begin_chat(c: &mut Colleague, who: usize, r: f32) {
    begin_task(c, who, ColTask::Chat, r);
}

pub fn init_colleague(c: &mut Colleague, i: usize, r: f32) {
    let sp = spot(ColTask::Console, i, 0, r);
    c.local_pos = [sp.pos[0], 0.0, sp.pos[1]];
    c.base_pos = c.local_pos;
    c.yaw_deg = sp.yaw;
    c.task = ColTask::Console;
    c.arrived = true;
    c.spot_pos = sp.pos;
    c.spot_yaw = sp.yaw;
    c.spot_pose = sp.pose;
    c.spot_seated = true;
    c.pose = sp.pose;
    c.sit_k = 1.0;
    c.path.clear();
    c.rng = 0x9e37_79b9u32.wrapping_mul(i as u32 + 3);
    c.task_left_s = 3.0 + 6.0 * lcg(&mut c.rng) + 5.0 * i as f32;
}

/// Advance all colleagues by `dt` seconds.
pub fn update(tw: &mut TowerSim, dt: f32) {
    let r = tw.cab_r;
    let player = [tw.player_local_pos[0], tw.player_local_pos[2]];
    let others: Vec<[f32; 2]> = tw.colleagues.iter().map(|c| [c.local_pos[0], c.local_pos[2]]).collect();
    let mut chat_req: Option<(usize, f32)> = None;
    for i in 0..tw.colleagues.len() {
        if let Some((from, dwell)) = chat_req.take() {
            pull_partner(tw, from, dwell, r);
        }
        let c = &mut tw.colleagues[i];
        c.anim_phase += dt;
        c.pose_t += dt;
        let target_sit = if c.arrived && c.spot_seated { 1.0 } else { 0.0 };
        c.sit_k += (target_sit - c.sit_k).clamp(-dt * 1.8, dt * 1.8);
        if !c.arrived {
            // ---- walking along the planned route ----
            // People accelerate from a standstill, turn on the spot before setting off if they face away, steer in
            // arcs toward a point a little further along the route (rounded corners), slow for sharp turns and brake
            // into their spot; stride length grows with speed. Head glances toward the next turn or someone close.
            if c.path_i >= c.path.len() {
                c.arrived = true;
                c.speed = 0.0;
                c.pose = c.spot_pose;
                c.pose_t = 0.0;
                continue;
            }
            // leave the chair first: only start moving once mostly standing
            if c.sit_k > 0.35 {
                continue;
            }
            let pos = [c.local_pos[0], c.local_pos[2]];
            // the rounded line must stay clear of furniture and the glass (tight through the balcony door)
            let mut carrot = lookahead(&c.path, c.path_i, pos, 0.55);
            if !segment_ok(r, pos, carrot) {
                carrot = lookahead(&c.path, c.path_i, pos, 0.25);
                if !segment_ok(r, pos, carrot) {
                    carrot = c.path[c.path_i];
                }
            }
            let (dx, dz) = (carrot[0] - pos[0], carrot[1] - pos[1]);
            let d = dx.hypot(dz);
            let remain = route_left(&c.path, c.path_i, pos);
            let want = if d > 1e-3 { heading_of(dx, dz) } else { c.yaw_deg };
            let err = ang_diff(want, c.yaw_deg).abs();
            let pace = WALK_SPEED * [1.0, 1.08, 0.92][i % 3];
            let mut v_t = if c.speed < 0.25 && err > 75.0 { 0.0 } else { pace * (1.0 - 0.55 * smooth(25.0, 100.0, err)) };
            // brake into the spot: v² = 2·a·s with a ≈ 1.3 m/s²
            v_t = v_t.min((2.0 * 1.3 * remain).sqrt().max(0.15));
            // yield to people in the way (the player included): slow and veer, never walk through them
            let mut slow: f32 = 1.0;
            let mut veer = [0.0f32, 0.0];
            if d > 1e-3 {
                let (ux, uz) = (dx / d, dz / d);
                for (j, o) in others.iter().enumerate().map(|(j, o)| (j, *o)).chain(std::iter::once((usize::MAX, player))) {
                    if j == i {
                        continue;
                    }
                    let (ox, oz) = (o[0] - pos[0], o[1] - pos[1]);
                    let ahead = ox * ux + oz * uz;
                    let side = ox * uz - oz * ux;
                    if ahead > 0.0 && ahead < 1.2 && side.abs() < 0.6 {
                        slow = slow.min(((ahead - 0.45) / 0.6).clamp(0.0, 1.0));
                        // step aside, away from the other person (or a fixed side when dead ahead) so nobody deadlocks
                        let s_dir = if side.abs() > 0.05 { -side.signum() } else if j > i { 1.0 } else { -1.0 };
                        veer = [veer[0] - uz * 0.35 * s_dir, veer[1] + ux * 0.35 * s_dir];
                    }
                }
            }
            v_t *= slow;
            let acc = if v_t > c.speed { 1.5 } else { 2.6 };
            c.speed += (v_t - c.speed).clamp(-acc * dt, acc * dt);
            c.yaw_deg = turn_toward(c.yaw_deg, want, if c.speed < 0.3 { 260.0 } else { 190.0 } * dt);
            let mv = (c.speed * dt).min(d);
            if d > 1e-3 {
                let nx = pos[0] + dx / d * mv + veer[0] * dt;
                let nz = pos[1] + dz / d * mv + veer[1] * dt;
                // the veer must not push anyone into furniture
                if cell_ok(r, nx, nz) || !cell_ok(r, pos[0], pos[1]) {
                    c.local_pos[0] = nx;
                    c.local_pos[2] = nz;
                } else {
                    c.local_pos[0] += dx / d * mv;
                    c.local_pos[2] += dz / d * mv;
                }
            }
            // stride: one gait cycle (two steps) is 0.95 m at a shuffle, ~1.45 m at full pace
            c.walk_phase += mv * std::f32::consts::TAU / (0.95 + 0.42 * c.speed);
            if c.speed < 0.12 && err > 6.0 {
                // turning on the spot: small shuffling steps
                c.walk_phase += dt * 3.2;
            }
            // head: look into the coming turn
            let next_turn = c.path.get(c.path_i + 1).map(|n| heading_of(n[0] - pos[0], n[1] - pos[1])).unwrap_or(want);
            let g_t = (ang_diff(next_turn, c.yaw_deg).to_radians() * 0.5).clamp(-0.6, 0.6);
            c.glance += (g_t - c.glance) * (dt * 4.0).min(1.0);
            // advance through waypoints (the last one must actually be reached)
            let last = c.path_i + 1 >= c.path.len();
            let wp = c.path[c.path_i];
            let dw = (wp[0] - c.local_pos[0]).hypot(wp[1] - c.local_pos[2]);
            let early = !last && dw < 0.35 && segment_ok(r, [c.local_pos[0], c.local_pos[2]], c.path[c.path_i + 1]);
            if early || dw < 0.06 {
                c.path_i += 1;
                if c.path_i >= c.path.len() {
                    c.arrived = true;
                    c.speed = 0.0;
                    c.pose = c.spot_pose;
                    c.pose_t = 0.0;
                }
            }
            if slow < 0.05 {
                c.wait_s += dt;
                if c.wait_s > 4.0 {
                    // stuck: re-plan from here
                    c.wait_s = 0.0;
                    let t = c.task;
                    let left = c.task_left_s;
                    begin_task(c, i, t, r);
                    c.task_left_s = left;
                }
            } else {
                c.wait_s = 0.0;
            }
            continue;
        }
        // ---- arrived: face the work and count down ----
        c.speed = 0.0;
        c.yaw_deg = turn_toward(c.yaw_deg, c.spot_yaw, 220.0 * dt);
        // glance at the player walking past (people notice someone within a couple of metres)
        let (qx, qz) = (player[0] - c.local_pos[0], player[1] - c.local_pos[2]);
        let qd = qx.hypot(qz);
        let rel = ang_diff(heading_of(qx, qz), c.yaw_deg);
        let g_t = if qd < 2.2 && qd > 0.3 && rel.abs() < 110.0 { (rel.to_radians() * 0.7).clamp(-0.75, 0.75) } else { 0.0 };
        c.glance += (g_t - c.glance) * (dt * 3.0).min(1.0);
        let at_sp = [c.spot_pos[0], c.spot_pos[1]];
        // settle exactly on the spot (seat / station)
        let (ex, ez) = (at_sp[0] - c.local_pos[0], at_sp[1] - c.local_pos[2]);
        let k = (dt * 4.0).min(1.0);
        c.local_pos[0] += ex * k;
        c.local_pos[2] += ez * k;
        c.task_left_s -= dt;
        if c.task_left_s <= 0.0 {
            if c.task == ColTask::Console {
                let t = pick_task(i, c);
                begin_task(c, i, t, r);
                if t == ColTask::Chat {
                    chat_req = Some((i, c.task_left_s));
                }
            } else {
                begin_task(c, i, ColTask::Console, r);
                c.task_left_s = dwell_for(ColTask::Console, c);
            }
        }
    }
    if let Some((from, dwell)) = chat_req.take() {
        pull_partner(tw, from, dwell, r);
    }
}

/// Pull a seated colleague over to talk to the one (`from`) who just got up for a chat.
fn pull_partner(tw: &mut TowerSim, from: usize, dwell: f32, r: f32) {
    let n = tw.colleagues.len();
    let pj = (0..n).filter(|&j| j != from && tw.colleagues[j].task == ColTask::Console && tw.colleagues[j].arrived).min_by_key(|&j| (j + n - from) % n);
    if let Some(j) = pj {
        // opposite station parity so the two face each other
        begin_chat(&mut tw.colleagues[j], if from % 2 == 0 { 1 } else { 0 }, r);
        tw.colleagues[j].task_left_s = dwell;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colleagues_move_between_tasks_without_clipping() {
        let mut tw = TowerSim::default();
        tw.sync_to_cab_radius(9.0);
        let r = 9.0;
        let mut seen: Vec<std::collections::HashSet<String>> = vec![Default::default(); tw.colleagues.len()];
        let mut walked = vec![0.0f32; tw.colleagues.len()];
        let mut last: Vec<[f32; 3]> = tw.colleagues.iter().map(|c| c.local_pos).collect();
        for _ in 0..(900.0 / 0.05) as usize {
            update(&mut tw, 0.05);
            for (i, c) in tw.colleagues.iter().enumerate() {
                seen[i].insert(format!("{:?}", c.task));
                walked[i] += (c.local_pos[0] - last[i][0]).hypot(c.local_pos[2] - last[i][2]);
                last[i] = c.local_pos;
                if c.pose == ColPose::Walk {
                    let (x, z) = (c.local_pos[0], c.local_pos[2]);
                    let slack = [(0.0, 0.0), (0.15, 0.0), (-0.15, 0.0), (0.0, 0.15), (0.0, -0.15)];
                    assert!(slack.iter().any(|(a, b)| balcony_walkable(r, x + a, z + b)), "colleague {i} walked through glass at {x},{z} task {:?} path {:?} idx {} spot {:?}", c.task, c.path, c.path_i, c.spot_pos);
                }
            }
        }
        for i in 0..tw.colleagues.len() {
            assert!(seen[i].len() >= 3, "colleague {i} only did {:?}", seen[i]);
            assert!(walked[i] > 30.0, "colleague {i} barely moved ({} m)", walked[i]);
        }
    }

    #[test]
    fn task_spots_are_standable() {
        for r in [9.0_f32, 11.0] {
            for t in [ColTask::Coffee, ColTask::Printer, ColTask::Rack, ColTask::Window, ColTask::Balcony, ColTask::Rounds, ColTask::Chat] {
                for who in 0..3 {
                    for v in 0..6 {
                        let sp = spot(t, who, v, r);
                        let g = nearest_ok(r, sp.pos);
                        assert!((g[0] - sp.pos[0]).hypot(g[1] - sp.pos[1]) < 0.6, "{t:?} who {who} v {v} r {r}: spot {:?} is {:?} from free floor", sp.pos, g);
                    }
                }
            }
        }
    }

    #[test]
    fn route_to_balcony_goes_through_the_door() {
        let r = 9.0;
        let sp = spot(ColTask::Balcony, 1, 0, r);
        let start = nearest_ok(r, spot(ColTask::Console, 1, 0, r).pos);
        let goal = nearest_ok(r, sp.pos);
        let path = plan(r, start, goal);
        assert!(!path.is_empty());
        let end = path.last().unwrap();
        assert!((end[0] - goal[0]).hypot(end[1] - goal[1]) < 0.3, "route did not reach the balcony");
    }
}
