//! Live picture for the player's own console monitor in the tower cab: a low-resolution copy of what the ATC computer
//! shows (radar scope with runways, taxiways, aircraft blips and data tags, plus the flight-strip bay and a status bar).
//!
//! Drawn on the CPU into a 256 x 128 "logical pixel" frame (one logical pixel = 1 texel wide x 2 texels tall, because the
//! console screen quad is twice as wide as it is tall and the texture layer is square), upscaled to the texture-array
//! size and uploaded into layer `TEX_LIVE_SCREEN` a couple of times per second (`Renderer::update_live_screen`).

use crate::sim::aircraft::{EmergencyKind, FlightPhase};
use crate::sim::Simulation;

pub const LW: usize = 256;
pub const LH: usize = 128;

type Px = [f32; 4];

const BG: Px = [0.05, 0.07, 0.10, 0.40];
const BAR: Px = [0.80, 0.83, 0.88, 0.45];
const BAR_TXT: Px = [0.05, 0.07, 0.10, 0.60];
const SCOPE: Px = [0.010, 0.045, 0.035, 0.50];
const RING: Px = [0.10, 0.34, 0.22, 0.65];
const RWY: Px = [0.78, 0.80, 0.84, 0.85];
const TWY: Px = [0.20, 0.30, 0.30, 0.60];
const AIR: Px = [0.36, 1.00, 0.55, 1.00];
const GND: Px = [0.40, 0.85, 1.00, 1.00];
const WAIT: Px = [1.00, 0.72, 0.20, 1.00];
const ALERT: Px = [1.00, 0.30, 0.26, 1.00];
const STRIP_BG: Px = [0.86, 0.88, 0.92, 0.42];
const STRIP_TXT: Px = [0.06, 0.08, 0.12, 0.70];
const ARR: Px = [0.18, 0.50, 0.98, 0.90];
const DEP: Px = [0.18, 0.74, 0.36, 0.90];

pub struct Frame {
    px: Vec<Px>,
}

impl Frame {
    fn new() -> Self {
        Self { px: vec![BG; LW * LH] }
    }
    fn set(&mut self, x: i32, y: i32, c: Px) {
        if x >= 0 && y >= 0 && (x as usize) < LW && (y as usize) < LH {
            self.px[y as usize * LW + x as usize] = c;
        }
    }
    fn rect(&mut self, x0: i32, y0: i32, w: i32, h: i32, c: Px) {
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                self.set(x, y, c);
            }
        }
    }
    fn line(&mut self, a: (f32, f32), b: (f32, f32), c: Px, clip: (i32, i32, i32, i32)) {
        let n = ((b.0 - a.0).abs().max((b.1 - a.1).abs()) as i32).clamp(1, 600);
        for i in 0..=n {
            let t = i as f32 / n as f32;
            let (x, y) = ((a.0 + (b.0 - a.0) * t).round() as i32, (a.1 + (b.1 - a.1) * t).round() as i32);
            if x >= clip.0 && x < clip.2 && y >= clip.1 && y < clip.3 {
                self.set(x, y, c);
            }
        }
    }
    fn text(&mut self, x: i32, y: i32, s: &str, c: Px) -> i32 {
        let mut cx = x;
        for ch in s.chars() {
            let g = glyph(ch.to_ascii_uppercase());
            for (row, bits) in g.iter().enumerate() {
                for col in 0..3 {
                    if bits & (4 >> col) != 0 {
                        self.set(cx + col, y + row as i32, c);
                    }
                }
            }
            cx += 4;
        }
        cx
    }
}

/// 3 x 5 pixel font (bit 2 = left column).
fn glyph(c: char) -> [u8; 5] {
    match c {
        'A' => [2, 5, 7, 5, 5],
        'B' => [6, 5, 6, 5, 6],
        'C' => [3, 4, 4, 4, 3],
        'D' => [6, 5, 5, 5, 6],
        'E' => [7, 4, 6, 4, 7],
        'F' => [7, 4, 6, 4, 4],
        'G' => [3, 4, 5, 5, 3],
        'H' => [5, 5, 7, 5, 5],
        'I' => [7, 2, 2, 2, 7],
        'J' => [1, 1, 1, 5, 2],
        'K' => [5, 5, 6, 5, 5],
        'L' => [4, 4, 4, 4, 7],
        'M' => [5, 7, 7, 5, 5],
        'N' => [6, 5, 5, 5, 5],
        'O' => [2, 5, 5, 5, 2],
        'P' => [6, 5, 6, 4, 4],
        'Q' => [2, 5, 5, 6, 3],
        'R' => [6, 5, 6, 5, 5],
        'S' => [3, 4, 2, 1, 6],
        'T' => [7, 2, 2, 2, 2],
        'U' => [5, 5, 5, 5, 7],
        'V' => [5, 5, 5, 5, 2],
        'W' => [5, 5, 7, 7, 5],
        'X' => [5, 5, 2, 5, 5],
        'Y' => [5, 5, 2, 2, 2],
        'Z' => [7, 1, 2, 4, 7],
        '0' => [7, 5, 5, 5, 7],
        '1' => [2, 6, 2, 2, 7],
        '2' => [6, 1, 2, 4, 7],
        '3' => [6, 1, 2, 1, 6],
        '4' => [5, 5, 7, 1, 1],
        '5' => [7, 4, 6, 1, 6],
        '6' => [3, 4, 7, 5, 7],
        '7' => [7, 1, 1, 2, 2],
        '8' => [7, 5, 7, 5, 7],
        '9' => [7, 5, 7, 1, 6],
        ':' => [0, 2, 0, 2, 0],
        '-' => [0, 0, 7, 0, 0],
        '/' => [1, 1, 2, 4, 4],
        '.' => [0, 0, 0, 0, 2],
        _ => [0, 0, 0, 0, 0],
    }
}

fn is_arrival(p: FlightPhase) -> bool {
    matches!(p, FlightPhase::InboundApproach | FlightPhase::FinalApproach | FlightPhase::LandingRollout | FlightPhase::TaxiToGate | FlightPhase::GoAround)
}

/// Draw the console picture for the current simulation state. `t` (seconds) animates the sweep and the cursor blink.
pub fn draw(sim: &Simulation, t: f32) -> Frame {
    let mut f = Frame::new();
    let ap = sim.current_airport();

    // ---- status bar: position, clock, ATIS, wind, weather
    f.rect(0, 0, LW as i32, 8, BAR);
    let h = sim.state.time_of_day_hours;
    let clock = format!("{:02}:{:02}", h as u32 % 24, (h.fract() * 60.0) as u32);
    let mut x = f.text(2, 1, &format!("{} TWR", &ap.icao[1..]), BAR_TXT);
    x = f.text(x + 6, 1, "RADAR", [0.10, 0.35, 0.75, 0.8]);
    f.text(x + 6, 1, "STRIPS", BAR_TXT);
    let right = format!("ATIS {}  {:03}/{:02}  {}", sim.state.atis_letter, sim.state.wind_dir_deg as i32, sim.state.wind_speed_kts as i32, clock);
    f.text(LW as i32 - 2 - right.len() as i32 * 4, 1, &right, BAR_TXT);

    // ---- radar scope (left 170 logical pixels)
    let (sx0, sy0, sx1, sy1) = (1, 10, 170, LH as i32 - 1);
    f.rect(sx0, sy0, sx1 - sx0, sy1 - sy0, SCOPE);
    // fit the runways (with margin) into the scope; logical pixels are square
    let (mut mnx, mut mnz, mut mxx, mut mxz) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for r in ap.runways {
        let hd = r.heading_deg.to_radians();
        let (dx, dz) = (hd.sin() * r.length_m * 0.5, -hd.cos() * r.length_m * 0.5);
        for (px, pz) in [(r.center[0] + dx, r.center[1] + dz), (r.center[0] - dx, r.center[1] - dz)] {
            mnx = mnx.min(px);
            mxx = mxx.max(px);
            mnz = mnz.min(pz);
            mxz = mxz.max(pz);
        }
    }
    if mnx > mxx {
        (mnx, mnz, mxx, mxz) = (-2000.0, -2000.0, 2000.0, 2000.0);
    }
    let (cx, cz) = ((mnx + mxx) * 0.5, (mnz + mxz) * 0.5);
    let span = ((mxx - mnx) / (sx1 - sx0) as f32).max((mxz - mnz) / (sy1 - sy0) as f32) * 1.25;
    let (scx, scy) = ((sx0 + sx1) as f32 * 0.5, (sy0 + sy1) as f32 * 0.5);
    let to_s = |x: f32, z: f32| -> (f32, f32) { (scx + (x - cx) / span, scy + (z - cz) / span) };
    let clip = (sx0, sy0, sx1, sy1);
    // range rings every 2 km round the field centre and the sweep afterglow
    for k in 1..=5 {
        let rr = k as f32 * 2000.0 / span;
        let n = (rr * 6.0) as i32 + 12;
        for i in 0..n {
            if i % 2 == 0 {
                let a = i as f32 / n as f32 * std::f32::consts::TAU;
                let (x, y) = ((scx + a.cos() * rr) as i32, (scy + a.sin() * rr) as i32);
                if x > sx0 && x < sx1 && y > sy0 && y < sy1 {
                    f.set(x, y, RING);
                }
            }
        }
    }
    let sweep = t * 1.25;
    for i in 0..90 {
        let rr = i as f32 * 1.2;
        let (x, y) = ((scx + sweep.cos() * rr) as i32, (scy + sweep.sin() * rr) as i32);
        if x > sx0 && x < sx1 && y > sy0 && y < sy1 {
            f.set(x, y, [0.08, 0.30, 0.18, 0.6]);
        }
    }
    // taxiways (dim), runways (bright, 2 px)
    for e in ap.taxi_edges {
        let a = ap.taxi_nodes.iter().find(|n| n.id == e.from);
        let b = ap.taxi_nodes.iter().find(|n| n.id == e.to);
        if let (Some(a), Some(b)) = (a, b) {
            f.line(to_s(a.pos[0], a.pos[1]), to_s(b.pos[0], b.pos[1]), TWY, clip);
        }
    }
    for r in ap.runways {
        let hd = r.heading_deg.to_radians();
        let (dx, dz) = (hd.sin() * r.length_m * 0.5, -hd.cos() * r.length_m * 0.5);
        let (nx, nz) = (hd.cos() * 0.5 * span, hd.sin() * 0.5 * span);
        for o in [-1.0f32, 1.0] {
            f.line(to_s(r.center[0] + dx + nx * o, r.center[1] + dz + nz * o), to_s(r.center[0] - dx + nx * o, r.center[1] - dz + nz * o), RWY, clip);
        }
        let (lx, ly) = to_s(r.center[0] + dx * 1.12, r.center[1] + dz * 1.12);
        f.text(lx as i32 - 3, ly as i32 - 2, r.designator_b, [0.6, 0.62, 0.66, 0.7]);
    }
    // aircraft: blip, short history dots, leader line and a two-line data tag (callsign / altitude-or-status)
    let blink = (t * 2.0).fract() < 0.6;
    for a in &sim.aircraft {
        if a.phase == FlightPhase::Departed {
            continue;
        }
        let (bx, by) = to_s(a.pos[0], a.pos[2]);
        if bx < (sx0 + 1) as f32 || bx > (sx1 - 2) as f32 || by < (sy0 + 1) as f32 || by > (sy1 - 2) as f32 {
            continue;
        }
        let st = crate::desktop_ui::ops::status_of(a);
        let airborne = a.pos[1] > 3.0;
        let col = if a.emergency != EmergencyKind::None { ALERT } else if st.waiting { WAIT } else if airborne { AIR } else { GND };
        // trail behind (heading 0 = north = -z)
        let hd = a.heading_deg.to_radians();
        for k in 1..4 {
            let d = k as f32 * (2.0 + a.speed_kts * 0.012);
            let (tx, ty) = (bx - hd.sin() * d, by + hd.cos() * d);
            f.set(tx as i32, ty as i32, [col[0] * 0.45, col[1] * 0.45, col[2] * 0.45, 0.6]);
        }
        if !(st.waiting && !blink && col == ALERT) {
            f.rect(bx as i32 - 1, by as i32 - 1, 2, 2, col);
        }
        let (lx, ly) = (bx + 4.0, by - 7.0);
        f.line((bx + 1.0, by - 1.0), (lx, ly + 3.0), [col[0] * 0.7, col[1] * 0.7, col[2] * 0.7, 0.7], clip);
        if (lx as i32) < sx1 - 8 && (ly as i32) > sy0 {
            let cs: String = a.callsign.chars().take(7).collect();
            f.text(lx as i32 + 1, ly as i32 - 3, &cs, col);
            let l2 = if st.waiting { st.short.chars().take(9).collect::<String>() } else if airborne { format!("{:03} {:03}", (a.pos[1] * 3.281 / 100.0) as i32, a.speed_kts as i32) } else { String::new() };
            if !l2.is_empty() {
                f.text(lx as i32 + 1, ly as i32 + 3, &l2, [col[0] * 0.8, col[1] * 0.8, col[2] * 0.8, 0.8]);
            }
        }
    }

    // ---- strip bay (right)
    let (bx0, bx1) = (172, LW as i32 - 1);
    f.rect(bx0, 10, bx1 - bx0, LH as i32 - 11, [0.08, 0.10, 0.14, 0.45]);
    f.text(bx0 + 2, 12, "FLIGHT STRIPS", [0.70, 0.74, 0.80, 0.7]);
    let mut rows: Vec<&crate::sim::aircraft::Aircraft> = sim.aircraft.iter().filter(|a| a.phase != FlightPhase::Departed).collect();
    rows.sort_by(|a, b| {
        let (sa, sb) = (crate::desktop_ui::ops::status_of(a).waiting, crate::desktop_ui::ops::status_of(b).waiting);
        sb.cmp(&sa).then(b.wait_s.partial_cmp(&a.wait_s).unwrap_or(std::cmp::Ordering::Equal))
    });
    let mut y = 19;
    for a in rows.iter().take(10) {
        let st = crate::desktop_ui::ops::status_of(a);
        f.rect(bx0 + 2, y, bx1 - bx0 - 4, 9, STRIP_BG);
        f.rect(bx0 + 2, y, 2, 9, if is_arrival(a.phase) { ARR } else { DEP });
        let cs: String = a.callsign.chars().take(8).collect();
        f.text(bx0 + 6, y + 2, &cs, STRIP_TXT);
        let s: String = st.short.chars().take(9).collect();
        let sc = if a.emergency != EmergencyKind::None { [0.80, 0.10, 0.08, 0.9] } else if st.waiting { [0.70, 0.38, 0.0, 0.9] } else { [0.30, 0.34, 0.40, 0.7] };
        f.text(bx1 - 3 - s.len() as i32 * 4, y + 2, &s, sc);
        y += 10;
    }
    if rows.is_empty() {
        f.text(bx0 + 2, 22, "NO TRAFFIC", [0.5, 0.55, 0.6, 0.6]);
    }
    // blinking text cursor in the command line under the strips
    f.rect(bx0 + 2, LH as i32 - 9, bx1 - bx0 - 4, 7, [0.02, 0.03, 0.05, 0.5]);
    let cx2 = f.text(bx0 + 4, LH as i32 - 8, ">", [0.4, 0.9, 1.0, 0.9]);
    if (t * 1.6).fract() < 0.5 {
        f.rect(cx2, LH as i32 - 8, 3, 5, [0.4, 0.9, 1.0, 0.9]);
    }
    f
}

/// Expand the logical frame into an RGBA8 square image of `size` x `size` texels (1 logical px = size/LW wide,
/// 2·size/LW tall), with a faint dark gap between logical pixels so it reads as a coarse LCD up close.
pub fn to_rgba(fr: &Frame, size: usize) -> Vec<u8> {
    let mut out = vec![0u8; size * size * 4];
    for ty in 0..size {
        let ly = (ty * LH / size).min(LH - 1);
        for tx in 0..size {
            let lx = (tx * LW / size).min(LW - 1);
            let c = fr.px[ly * LW + lx];
            let i = (ty * size + tx) * 4;
            for k in 0..4 {
                out[i + k] = (c[k].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            }
        }
    }
    out
}
