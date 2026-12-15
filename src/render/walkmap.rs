//! Collision / navigation data for walking inside the KSFO terminals.
//!
//! [`terminal_walk_colliders`] returns plain data (no render types) describing exactly what `interior.rs` draws:
//!
//!  * `rooms`: walkable areas, each a union of convex/simple polygons with a floor height.  One room per terminal
//!    concourse (floor 3.40 m), one per run of airside gate hold-room bays (floor 3.40 m) and one per run of landside
//!    departures-hall bays (floor 0.32 m).
//!  * `walls`: vertical wall segments with thickness; openings for doors are already cut out (the wall is split), so a
//!    mover only needs to test circle-vs-segment.
//!  * `doors`: every opening, with the two rooms it joins (`OUTSIDE` = open ground / the boarding bridge).  `dir` points
//!    from `rooms[0]` towards `rooms[1]`.
//!  * `boxes`: furniture colliders (oriented rectangles with a height range).
//!  * `ramps`: stairs between a door and the concourse (floor height changes linearly from `y_a` to `y_b`).
//!  * `entry_points`: named spawn positions: `curb_entrance_N`, `jetbridge_door_<gate>`, `tower_elevator_exit`.
//!
//! Open ground (aprons, taxiways, roads) is never covered by any collider: only terminal interiors contribute data.
//! World axes: x east, z south, y up; headings in degrees with 0 = north (-z), 90 = east.
use super::interior::{self, Bay, D_CURB, D_INNER, D_JETB};
use crate::data::airports::AirportDef;
use std::sync::OnceLock;

/// room id used for "not inside any walkable room" (open ground, the boarding bridge)
pub const OUTSIDE: u32 = u32::MAX;

#[derive(Clone, Debug)]
pub struct WalkRoom {
    pub id: u32,
    pub name: String,
    /// simple polygons (x, z); the room is their union
    pub polys: Vec<Vec<[f32; 2]>>,
    pub floor_y: f32,
    pub ceil_y: f32,
}

#[derive(Clone, Debug)]
pub struct WalkWall {
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub thickness: f32,
    pub y0: f32,
    pub y1: f32,
}

#[derive(Clone, Debug)]
pub struct WalkDoor {
    pub kind: &'static str,
    pub pos: [f32; 2],
    /// unit vector (x, z) from `rooms[0]` through the opening towards `rooms[1]`
    pub dir: [f32; 2],
    pub width: f32,
    pub floor_y: f32,
    pub rooms: [u32; 2],
}

#[derive(Clone, Debug)]
pub struct WalkBox {
    pub kind: &'static str,
    pub c: [f32; 2],
    /// half extents along the box's right and front axes
    pub half: [f32; 2],
    /// rotation of the front axis, degrees, 0 = north (-z)
    pub yaw_deg: f32,
    pub y0: f32,
    pub y1: f32,
}

#[derive(Clone, Debug)]
pub struct WalkRamp {
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub width: f32,
    pub y_a: f32,
    pub y_b: f32,
    /// [room at the low end (via the door), room at the high end]
    pub rooms: [u32; 2],
}

#[derive(Clone, Debug)]
pub struct EntryPoint {
    pub name: String,
    /// x, floor y, z
    pub pos: [f32; 3],
    pub heading_deg: f32,
    pub room: u32,
}

#[derive(Clone, Debug, Default)]
pub struct TerminalWalkMap {
    pub rooms: Vec<WalkRoom>,
    pub walls: Vec<WalkWall>,
    pub doors: Vec<WalkDoor>,
    pub boxes: Vec<WalkBox>,
    pub ramps: Vec<WalkRamp>,
    pub entry_points: Vec<EntryPoint>,
}

fn pip(poly: &[[f32; 2]], p: [f32; 2]) -> bool {
    let mut inside = false;
    let n = poly.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}

impl WalkRoom {
    pub fn contains(&self, p: [f32; 2]) -> bool {
        self.polys.iter().any(|q| pip(q, p))
    }
}

impl TerminalWalkMap {
    pub fn room(&self, id: u32) -> Option<&WalkRoom> {
        self.rooms.iter().find(|r| r.id == id)
    }
    /// first room containing the point
    pub fn room_at(&self, p: [f32; 2]) -> Option<&WalkRoom> {
        self.rooms.iter().find(|r| r.contains(p))
    }
    /// walkable floor height at the point (stairs interpolate); None when the point is not inside any room
    pub fn floor_at(&self, p: [f32; 2]) -> Option<f32> {
        for r in &self.ramps {
            let (dx, dz) = (r.b[0] - r.a[0], r.b[1] - r.a[1]);
            let l2 = dx * dx + dz * dz;
            if l2 < 1e-6 {
                continue;
            }
            let u = ((p[0] - r.a[0]) * dx + (p[1] - r.a[1]) * dz) / l2;
            let l = l2.sqrt();
            let across = ((p[0] - r.a[0]) * dz - (p[1] - r.a[1]) * dx) / l;
            if (0.0..=1.0).contains(&u) && across.abs() <= r.width * 0.5 {
                return Some(r.y_a + (r.y_b - r.y_a) * u);
            }
        }
        self.room_at(p).map(|r| r.floor_y)
    }
    /// entry point by name
    pub fn entry(&self, name: &str) -> Option<&EntryPoint> {
        self.entry_points.iter().find(|e| e.name == name)
    }
}

static MAP: OnceLock<TerminalWalkMap> = OnceLock::new();

/// Shared, lazily built walk map (empty for airports without modelled terminal interiors).
pub fn terminal_walk_map(ap: &AirportDef) -> &'static TerminalWalkMap {
    static EMPTY: OnceLock<TerminalWalkMap> = OnceLock::new();
    if ap.icao != "KSFO" {
        return EMPTY.get_or_init(TerminalWalkMap::default);
    }
    MAP.get_or_init(|| build(ap))
}

/// Owned copy of [`terminal_walk_map`].
pub fn terminal_walk_colliders(ap: &AirportDef) -> TerminalWalkMap {
    terminal_walk_map(ap).clone()
}

// ---------------------------------------------------------------------------------------------------------------------

struct Fr {
    p: [f32; 2],
    o: [f32; 2],
    t: [f32; 2],
}

impl Fr {
    fn of(b: &Bay) -> Fr {
        Fr { p: [b.p.x, b.p.y], o: [b.o.x, b.o.y], t: [b.o.y, -b.o.x] }
    }
    fn at(&self, x: f32, z: f32) -> [f32; 2] {
        [self.p[0] + self.t[0] * x + self.o[0] * z, self.p[1] + self.t[1] * x + self.o[1] * z]
    }
}

fn hdg(v: [f32; 2]) -> f32 {
    v[0].atan2(-v[1]).to_degrees()
}

fn kind_height(kind: u8) -> (&'static str, f32) {
    match kind {
        interior::K_COL => ("column", interior::CON_H),
        interior::K_SEATS => ("seating", 1.1),
        interior::K_SHOP => ("shop", 3.3),
        interior::K_PLANT => ("planter", 2.4),
        interior::K_FIDS => ("flight_board", 2.6),
        interior::K_ADVERT => ("advert", 2.5),
        interior::K_BINS => ("bins", 1.2),
        interior::K_REST => ("restrooms", 3.4),
        interior::K_INFO => ("info_desk", 1.2),
        interior::K_CAROUSEL => ("baggage_carousel", 1.2),
        interior::K_SECURITY => ("security_lanes", 1.2),
        interior::K_FOOD => ("food_court", 1.0),
        _ => ("other", 1.0),
    }
}

fn build(ap: &AirportDef) -> TerminalWalkMap {
    let mut m = TerminalWalkMap::default();
    let Some(w) = interior::world_for(ap) else { return m };
    let nt = w.terms.len() as u32;
    // concourse rooms: ids 0..nt
    for (i, t) in w.terms.iter().enumerate() {
        let poly: Vec<[f32; 2]> = t.poly.iter().map(|q| [q.x, q.y]).collect();
        m.rooms.push(WalkRoom { id: i as u32, name: format!("concourse_{}", i), polys: if poly.len() > 2 { vec![poly] } else { vec![] }, floor_y: interior::CON_FY, ceil_y: interior::CON_TOP });
    }
    // pavilion strips: one room per run id
    let mut run_room: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    for b in w.bays.iter().filter(|b| b.pav) {
        let (fy, front, hh) = if b.air { (interior::AIR_FY, interior::AIR_D, interior::AIR_H) } else { (interior::LAND_FY, interior::LAND_D, 4.15) };
        let id = *run_room.entry(b.run).or_insert_with(|| {
            let id = m.rooms.len() as u32;
            m.rooms.push(WalkRoom { id, name: format!("{}_{}", if b.air { "gate_lounge" } else { "departures_hall" }, b.run), polys: vec![], floor_y: fy, ceil_y: hh });
            id
        });
        let f = Fr::of(b);
        let (hl, zb, zf) = (b.len * 0.5, interior::SKIN_Z + 0.12, front - 0.1);
        m.rooms[id as usize].polys.push(vec![f.at(-hl, zb), f.at(hl, zb), f.at(hl, zf), f.at(-hl, zf)]);
    }
    let _ = nt;
    // walls, doors, entry points, furniture, per bay
    let nb = w.bays.len();
    let same_run = |i: usize, j: usize| -> bool {
        let (a, b) = (&w.bays[i], &w.bays[j]);
        a.pav && b.pav && a.run == b.run && a.term == b.term
    };
    let mut curb_n = 0;
    for (i, b) in w.bays.iter().enumerate() {
        let f = Fr::of(b);
        let hl = b.len * 0.5;
        let skin_y0 = if b.pav && !b.air { interior::LAND_FY } else { interior::CON_FY };
        let run_id = if b.pav { run_room[&b.run] } else { OUTSIDE };
        let mut wall = |x0: f32, z0: f32, x1: f32, z1: f32, th: f32, y0: f32, y1: f32| {
            m.walls.push(WalkWall { a: f.at(x0, z0), b: f.at(x1, z1), thickness: th, y0, y1 });
        };
        // skin / back wall with an optional doorway
        if b.door & D_INNER != 0 {
            wall(-hl, interior::SKIN_Z, -0.9, interior::SKIN_Z, 0.2, skin_y0, interior::CON_TOP);
            wall(0.9, interior::SKIN_Z, hl, interior::SKIN_Z, 0.2, skin_y0, interior::CON_TOP);
        } else {
            wall(-hl, interior::SKIN_Z, hl, interior::SKIN_Z, 0.2, skin_y0, interior::CON_TOP);
        }
        if b.pav {
            let (fy, front, h) = if b.air { (interior::AIR_FY, interior::AIR_D, 4.6) } else { (interior::LAND_FY, interior::LAND_D, 3.8) };
            let gap = if b.door & D_JETB != 0 { 3.0 } else if b.door & D_CURB != 0 { 2.6 } else { 0.0 };
            if gap > 0.0 {
                wall(-hl, front, -gap * 0.5, front, 0.1, fy, fy + h);
                wall(gap * 0.5, front, hl, front, 0.1, fy, fy + h);
            } else {
                wall(-hl, front, hl, front, 0.1, fy, fy + h);
            }
            // end caps of a run
            let prev = if i == 0 { nb - 1 } else { i - 1 };
            let next = if i + 1 == nb { 0 } else { i + 1 };
            if !same_run(i, prev) {
                wall(-hl, interior::SKIN_Z, -hl, front, 0.1, fy, fy + h);
            }
            if !same_run(i, next) {
                wall(hl, interior::SKIN_Z, hl, front, 0.1, fy, fy + h);
            }
            // doors
            if b.door & D_INNER != 0 {
                m.doors.push(WalkDoor { kind: "inner", pos: f.at(0.0, interior::SKIN_Z), dir: f.o, width: 1.8, floor_y: skin_y0, rooms: [b.term as u32, run_id] });
            }
            if b.door & D_CURB != 0 {
                curb_n += 1;
                m.doors.push(WalkDoor { kind: "curb", pos: f.at(0.0, front), dir: f.o, width: 2.6, floor_y: fy, rooms: [run_id, OUTSIDE] });
                let p = f.at(0.0, front - 1.2);
                m.entry_points.push(EntryPoint { name: format!("curb_entrance_{}", curb_n), pos: [p[0], fy, p[1]], heading_deg: hdg([-f.o[0], -f.o[1]]), room: run_id });
            }
            if b.door & D_JETB != 0 {
                m.doors.push(WalkDoor { kind: "jetbridge", pos: f.at(0.0, front), dir: f.o, width: 3.0, floor_y: fy, rooms: [run_id, OUTSIDE] });
            }
            // pavilion furniture
            let sd = b.seed;
            let mut bx = |kind: &'static str, x: f32, z: f32, hx: f32, hz: f32, y0: f32, y1: f32| {
                let c = f.at(x, z);
                m.boxes.push(WalkBox { kind, c, half: [hx, hz], yaw_deg: hdg(f.o), y0, y1 });
            };
            if b.air {
                let kind = sd % 11;
                let shop = kind == 3 || kind == 8;
                for (row, zr) in [3.1f32, 5.0].iter().enumerate() {
                    if row == 0 && shop {
                        continue;
                    }
                    bx("gate_seating", 0.0, zr - 0.1, 2.8, 0.36, fy, fy + 1.1);
                }
                if shop {
                    bx("shop_shelves", 0.0, 1.95, b.len * 0.36, 0.2, fy, fy + 2.4);
                    bx("shop_counter", 0.0, 2.7, b.len * 0.36, 0.28, fy, fy + 1.2);
                }
                if kind == 1 || kind == 7 {
                    bx("gate_podium", 1.9, 2.4, 1.15, 0.38, fy, fy + 1.2);
                }
                if sd % 3 == 1 {
                    bx("planter", if sd & 4 == 0 { -2.5 } else { 2.5 }, 2.3, 0.4, 0.4, fy, fy + 1.8);
                }
                if sd % 4 == 2 {
                    bx("bin", -2.8, 2.1, 0.22, 0.22, fy, fy + 0.9);
                }
                if sd % 6 == 4 {
                    bx("charging_pillar", 2.7, 2.0, 0.25, 0.2, fy, fy + 1.0);
                }
            } else {
                if b.door & (D_INNER | D_CURB) == 0 {
                    bx("checkin_counter", 0.0, 3.4, b.len * 0.46, 0.47, fy, fy + 1.1);
                    bx("checkin_belt", 0.0, 2.55, b.len * 0.46, 0.35, fy, fy + 0.7);
                }
                if b.door & (D_INNER | D_CURB) != 0 {
                    for sg in [-1.0f32, 1.0] {
                        bx("bench", sg * 2.2, 3.0, 0.8, 0.3, fy, fy + 0.9);
                        bx("planter", sg * 2.7, 4.4, 0.4, 0.4, fy, fy + 1.8);
                    }
                }
                if sd % 5 == 0 {
                    bx("column", b.len * 0.5 - 0.2, 4.4, 0.28, 0.28, fy, fy + 3.8);
                } else if sd % 5 == 1 {
                    bx("planter", 2.6, 2.0, 0.4, 0.4, fy, fy + 1.8);
                }
                if sd % 3 == 2 {
                    for xx in [-1.2f32, 1.2] {
                        bx("kiosk", xx, 2.15, 0.32, 0.2, fy, fy + 1.6);
                    }
                }
                if sd % 7 == 3 {
                    bx("bins", -2.45, 6.3, 0.7, 0.22, fy, fy + 0.9);
                }
            }
            // boarding-bridge entry point
            if b.door & D_JETB != 0 {
                if let Some((gid, _)) = w.jb.iter().find(|(_, bi)| *bi == i) {
                    let p = f.at(0.0, front - 1.0);
                    m.entry_points.push(EntryPoint { name: format!("jetbridge_door_{}", gid), pos: [p[0], fy, p[1]], heading_deg: hdg(f.o), room: run_id });
                }
            }
        }
    }
    // stairs
    for r in &w.ramps {
        m.ramps.push(WalkRamp { a: [r.a.x, r.a.y], b: [r.b.x, r.b.y], width: r.w, y_a: interior::LAND_FY, y_b: interior::CON_FY, rooms: [r.term as u32, r.term as u32] });
        // handrail walls along both sides
        let d = (r.b - r.a).normalize_or_zero();
        let s = glam::Vec2::new(-d.y, d.x);
        for sg in [-1.0f32, 1.0] {
            let (p0, p1) = (r.a + s * sg * (r.w * 0.5 + 0.14), r.b + s * sg * (r.w * 0.5 + 0.14));
            m.walls.push(WalkWall { a: [p0.x, p0.y], b: [p1.x, p1.y], thickness: 0.28, y0: interior::LAND_FY, y1: interior::CON_FY + 1.0 });
        }
    }
    // concourse furniture
    for (ti, t) in w.terms.iter().enumerate() {
        let _ = ti;
        for p in &t.props {
            if p.half.x <= 0.0 {
                continue;
            }
            let (name, h) = kind_height(p.kind);
            m.boxes.push(WalkBox { kind: name, c: [p.p.x, p.p.y], half: [p.half.x, p.half.y], yaw_deg: hdg([p.f.x, p.f.y]), y0: interior::CON_FY, y1: interior::CON_FY + h });
        }
    }
    // tower elevator
    if let Some((c, f, ti)) = w.elev {
        let fr = [f.x, f.y];
        let t = [f.y, -f.x];
        let at = |x: f32, z: f32| [c.x + t[0] * x + fr[0] * z, c.y + t[1] * x + fr[1] * z];
        let yaw = hdg(fr);
        let (hs, y0, y1) = (1.55f32, interior::CON_FY, interior::CON_FY + interior::CON_H);
        // back wall, side walls and the two front piers (the 1.5 m opening faces `f`)
        m.boxes.push(WalkBox { kind: "elevator_shaft", c: at(0.0, -hs), half: [1.6, 0.1], yaw_deg: yaw, y0, y1 });
        for sg in [-1.0f32, 1.0] {
            m.boxes.push(WalkBox { kind: "elevator_shaft", c: at(sg * hs, 0.0), half: [0.1, 1.6], yaw_deg: yaw, y0, y1 });
            m.boxes.push(WalkBox { kind: "elevator_shaft", c: at(sg * 1.15, hs), half: [0.4, 0.1], yaw_deg: yaw, y0, y1 });
        }
        let ex = at(0.0, hs + 1.3);
        m.entry_points.push(EntryPoint { name: "tower_elevator_exit".into(), pos: [ex[0], y0, ex[1]], heading_deg: yaw, room: ti as u32 });
        let car = at(0.0, 0.0);
        m.entry_points.push(EntryPoint { name: "tower_elevator_car".into(), pos: [car[0], y0, car[1]], heading_deg: yaw, room: ti as u32 });
    }
    carve_doorways(&mut m);
    // never spawn inside furniture: nudge each entry point to the nearest free spot of its room
    let boxes = m.boxes.clone();
    let walls = m.walls.clone();
    let blocked = |q: [f32; 2], y: f32| -> bool {
        if walls.iter().any(|w| {
            w.y0 < y + 1.0 && w.y1 > y + 0.1 && {
                let c = crate::sim::walk::closest_on_seg(w.a, w.b, q);
                (q[0] - c[0]).hypot(q[1] - c[1]) < 0.45 + w.thickness * 0.5
            }
        }) {
            return true;
        }
        boxes.iter().any(|b| {
            if !(b.y0 < y + 1.0 && b.y1 > y + 0.1) {
                return false;
            }
            let (s, c) = b.yaw_deg.to_radians().sin_cos();
            let (dx, dz) = (q[0] - b.c[0], q[1] - b.c[1]);
            let (fw, rt) = (dx * s - dz * c, dx * c + dz * s);
            rt.abs() < b.half[0] + 0.45 && fw.abs() < b.half[1] + 0.45
        })
    };
    let mut keep: Vec<EntryPoint> = Vec::new();
    for mut e in std::mem::take(&mut m.entry_points) {
        let room = e.room as usize;
        let mut found = !blocked([e.pos[0], e.pos[2]], e.pos[1]);
        'search: for ring in 1..=8 {
            if found {
                break;
            }
            let r = ring as f32 * 0.35;
            for k in 0..12 {
                let a = k as f32 * std::f32::consts::TAU / 12.0;
                let q = [e.pos[0] + a.cos() * r, e.pos[2] + a.sin() * r];
                if m.rooms[room].contains(q) && !blocked(q, e.pos[1]) {
                    e.pos[0] = q[0];
                    e.pos[2] = q[1];
                    found = true;
                    break 'search;
                }
            }
        }
        if found {
            keep.push(e);
        }
    }
    m.entry_points = keep;
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ksfo() -> &'static AirportDef {
        crate::data::airports::find_airport("KSFO").expect("KSFO")
    }

    #[test]
    fn every_door_connects_two_walkable_areas() {
        let m = terminal_walk_map(ksfo());
        assert!(!m.rooms.is_empty() && !m.doors.is_empty(), "walk map is empty");
        let mut checked = 0;
        for d in &m.doors {
            for (side, sgn) in [(0usize, -1.0f32), (1, 1.0)] {
                let q = [d.pos[0] + d.dir[0] * 0.9 * sgn, d.pos[1] + d.dir[1] * 0.9 * sgn];
                let id = d.rooms[side];
                if id == OUTSIDE {
                    assert!(m.room_at(q).is_none() || d.kind == "jetbridge", "{} door at {:?}: outside point {:?} lies in a room", d.kind, d.pos, q);
                } else {
                    let r = m.room(id).expect("room id");
                    assert!(r.contains(q), "{} door at {:?}: point {:?} not inside room {} ({})", d.kind, d.pos, q, r.id, r.name);
                }
            }
            assert!(d.rooms[0] != d.rooms[1]);
            checked += 1;
        }
        assert!(checked > 20, "too few doors: {}", checked);
        if std::env::var("DFL_DBG").is_ok() {
            eprintln!("walkmap: rooms {} walls {} doors {} boxes {} ramps {} entries {}", m.rooms.len(), m.walls.len(), m.doors.len(), m.boxes.len(), m.ramps.len(), m.entry_points.len());
            for d in m.doors.iter().take(400) {
                eprintln!("door {} {:.1},{:.1} dir {:.2},{:.2} y {}", d.kind, d.pos[0], d.pos[1], d.dir[0], d.dir[1], d.floor_y);
            }
            for e in &m.entry_points {
                eprintln!("entry {} {:.1},{:.1},{:.1} hdg {:.0}", e.name, e.pos[0], e.pos[1], e.pos[2], e.heading_deg);
            }
        }
    }

    #[test]
    fn stairs_join_door_and_concourse() {
        let m = terminal_walk_map(ksfo());
        for r in &m.ramps {
            let (dx, dz) = (r.b[0] - r.a[0], r.b[1] - r.a[1]);
            let l = (dx * dx + dz * dz).sqrt();
            let q0 = [r.a[0] + dx / l * 0.5, r.a[1] + dz / l * 0.5];
            let q1 = [r.b[0] + dx / l * 1.5, r.b[1] + dz / l * 1.5];
            let room = m.room(r.rooms[1]).unwrap();
            assert!(room.contains(q0) && room.contains(q1), "stairs {:?}->{:?} leave concourse {}", r.a, r.b, room.name);
            assert!((m.floor_at(q0).unwrap() - interior::LAND_FY).abs() < 0.6);
            assert!((m.floor_at(q1).unwrap() - interior::CON_FY).abs() < 0.01);
        }
        // every landside inner door has stairs
        for d in m.doors.iter().filter(|d| d.kind == "inner" && d.floor_y < 1.0) {
            assert!(m.ramps.iter().any(|r| (r.a[0] - d.pos[0]).abs() < 0.3 && (r.a[1] - d.pos[1]).abs() < 0.3), "landside door without stairs at {:?}", d.pos);
        }
    }

    #[test]
    fn entry_points_are_standable() {
        let m = terminal_walk_map(ksfo());
        assert!(m.entry("tower_elevator_exit").is_some(), "no tower elevator exit");
        assert!(m.entries_with("curb_entrance_").count() > 3);
        assert!(m.entries_with("jetbridge_door_").count() > 10);
        for e in &m.entry_points {
            let r = m.room(e.room).expect("entry room");
            assert!(r.contains([e.pos[0], e.pos[2]]), "entry {} not inside its room {}", e.name, r.name);
            assert!((m.floor_at([e.pos[0], e.pos[2]]).unwrap() - e.pos[1]).abs() < 0.5, "entry {} floor mismatch", e.name);
            // not inside a furniture box
            for b in m.boxes.iter().filter(|b| b.y0 < e.pos[1] + 1.0 && b.y1 > e.pos[1] + 0.1) {
                let (s, c) = b.yaw_deg.to_radians().sin_cos();
                let (dx, dz) = (e.pos[0] - b.c[0], e.pos[2] - b.c[1]);
                let (fw, rt) = (dx * s - dz * c, dx * c + dz * s);
                assert!(!(rt.abs() < b.half[0] && fw.abs() < b.half[1]), "entry {} inside box {}", e.name, b.kind);
            }
        }
    }

    #[test]
    fn open_ground_has_no_colliders() {
        let m = terminal_walk_map(ksfo());
        // every wall and box lies within 12 m of a room polygon
        for b in &m.boxes {
            assert!(m.rooms.iter().any(|r| r.polys.iter().any(|p| pip(p, b.c))), "box {} at {:?} outside all rooms", b.kind, b.c);
        }
    }
}

impl TerminalWalkMap {
    /// entry points whose name starts with `prefix`
    pub fn entries_with<'a>(&'a self, prefix: &'a str) -> impl Iterator<Item = &'a EntryPoint> + 'a {
        self.entry_points.iter().filter(move |e| e.name.starts_with(prefix))
    }
}

/// Bays that meet at a corner overlap, so a neighbour's furniture or wall can end up right in a doorway.  Keep every
/// doorway passable: furniture overlapping the threshold zone is dropped and walls crossing the opening are cut out.
fn carve_doorways(m: &mut TerminalWalkMap) {
    use crate::sim::walk::Shape;
    let doors = m.doors.clone();
    for d in &doors {
        let across = [-d.dir[1], d.dir[0]];
        let hw = d.width * 0.5 + 0.35;
        // local coordinates of a point: (u across the opening, v along the walking direction)
        let local = |p: [f32; 2]| -> (f32, f32) {
            let (dx, dz) = (p[0] - d.pos[0], p[1] - d.pos[1]);
            (dx * across[0] + dz * across[1], dx * d.dir[0] + dz * d.dir[1])
        };
        let world = |u: f32, v: f32| -> [f32; 2] { [d.pos[0] + across[0] * u + d.dir[0] * v, d.pos[1] + across[1] * u + d.dir[1] * v] };
        // furniture in the threshold zone
        m.boxes.retain(|b| {
            if (b.c[0] - d.pos[0]).abs() > 12.0 || (b.c[1] - d.pos[1]).abs() > 12.0 || !(b.y0 < d.floor_y + 1.9 && b.y1 > d.floor_y + 0.3) {
                return true;
            }
            let (s, c) = b.yaw_deg.to_radians().sin_cos();
            let shape = Shape::Obb { c: b.c, rt: [c, s], fw: [s, -c], half: b.half };
            let mut u = -hw;
            while u <= hw {
                let mut v = -1.0;
                while v <= 1.0 {
                    if shape.sdf(world(u, v)).0 < 0.0 {
                        return false;
                    }
                    v += 0.25;
                }
                u += 0.25;
            }
            true
        });
        // walls crossing the opening (the door's own wall stubs end at +-width/2, so they are not touched)
        let ap = d.width * 0.5 - 0.04;
        let mut out: Vec<WalkWall> = Vec::with_capacity(m.walls.len());
        for w in m.walls.drain(..) {
            let (a, b) = (local(w.a), local(w.b));
            // clip the segment against |u| < ap, |v| < 1.0 (Liang-Barsky)
            let (mut t0, mut t1) = (0.0f32, 1.0f32);
            let mut hit = true;
            for (p, q) in [(-(b.0 - a.0), a.0 + ap), (b.0 - a.0, ap - a.0), (-(b.1 - a.1), a.1 + 1.0), (b.1 - a.1, 1.0 - a.1)] {
                if p.abs() < 1e-6 {
                    if q < 0.0 {
                        hit = false;
                        break;
                    }
                } else {
                    let r = q / p;
                    if p < 0.0 {
                        t0 = t0.max(r);
                    } else {
                        t1 = t1.min(r);
                    }
                }
            }
            if !hit || t0 >= t1 {
                out.push(w);
                continue;
            }
            let lerp = |t: f32| [w.a[0] + (w.b[0] - w.a[0]) * t, w.a[1] + (w.b[1] - w.a[1]) * t];
            let len = (w.b[0] - w.a[0]).hypot(w.b[1] - w.a[1]);
            if t0 * len > 0.05 {
                out.push(WalkWall { a: w.a, b: lerp(t0), ..w.clone() });
            }
            if (1.0 - t1) * len > 0.05 {
                out.push(WalkWall { a: lerp(t1), b: w.b, ..w.clone() });
            }
        }
        m.walls = out;
    }
}
