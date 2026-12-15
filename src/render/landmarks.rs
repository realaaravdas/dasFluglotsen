//! Authored SFO architecture (tools/sfo_landmarks.py) tiled onto the baked KSFO terminal footprints.
//!
//! The extruded footprints from `geomesh` stay as the structural core; everything here is dressed *around / above* them
//! (curtain wall 0.8 m proud of the footprint, roofs sitting on the box top, canopies and fins out in front) so nothing is
//! coplanar with the base mesh. Placements are computed once from `assets/real/KSFO.geo` and replayed every frame.
//!
//!  * International Terminal main hall: arched white-truss roof swept along the (curved) hall, glazed gables, curtain wall,
//!    departures canopy on columns, white brise-soleil fins and the block lettering "SAN FRANCISCO INTERNATIONAL".
//!  * International Boarding Areas A / G: lighter barrel vault with a skylight ridge.
//!  * Terminals 1 / 2 / C: glazed skylight ridges inset along the roof edges; Terminal 3: stepped clerestory roof.
//!  * Control tower: the silver ACM "torch" shaft with its landside glass ribbon and base building (see `push_ksfo_tower_shaft`).
use crate::data::airports::AirportDef;
use crate::data::real::geo::{self, P_TERMINAL};
use crate::render::mesh::InstanceRaw;
use crate::render::models::{self, ModelDef};
use crate::render::scene::SceneBatches;
use glam::{Mat4, Vec2, Vec3};
use std::sync::OnceLock;

const WALL_TILE: f32 = 12.0;
const WALL_OFF: f32 = 0.8;
const IT_ROOF_W: f32 = 70.0;
const VAULT_W: f32 = 44.0;
/// Edge-to-edge spacing of fins / canopy tiles (matches the 6 m models).
const FIN_TILE: f32 = 6.0;

struct Placed {
    def: &'static ModelDef,
    xf: Mat4,
}

static PLACED: OnceLock<Vec<Placed>> = OnceLock::new();

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Role {
    Hall,
    Vault,
    Ridge,
    Step,
}

fn mat(pos: Vec3, xd: Vec3, sx: f32, sy: f32, sz: f32) -> Mat4 {
    let y = Vec3::Y;
    let z = xd.cross(y);
    Mat4::from_cols((xd * sx).extend(0.0), (y * sy).extend(0.0), (z * sz).extend(0.0), pos.extend(1.0))
}

fn v3(p: Vec2, y: f32) -> Vec3 {
    Vec3::new(p.x, y, p.y)
}

fn perp(v: Vec2) -> Vec2 {
    Vec2::new(-v.y, v.x)
}

fn pip(poly: &[Vec2], p: Vec2) -> bool {
    let mut inside = false;
    let n = poly.len();
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn area(poly: &[Vec2]) -> f32 {
    let n = poly.len();
    (0..n).map(|i| poly[i].x * poly[(i + 1) % n].y - poly[(i + 1) % n].x * poly[i].y).sum::<f32>() * 0.5
}

fn centroid(poly: &[Vec2]) -> Vec2 {
    poly.iter().copied().sum::<Vec2>() / poly.len() as f32
}

fn seg_dist(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
    (p - (a + ab * t)).length()
}

fn boundary_dist(poly: &[Vec2], p: Vec2) -> f32 {
    let n = poly.len();
    (0..n).map(|i| seg_dist(p, poly[i], poly[(i + 1) % n])).fold(f32::MAX, f32::min)
}

/// Outward unit normal of edge a->b (probes the polygon so winding does not matter).
fn out_normal(poly: &[Vec2], a: Vec2, b: Vec2) -> Vec2 {
    let d = (b - a).normalize_or_zero();
    let n = Vec2::new(d.y, -d.x);
    let mid = (a + b) * 0.5;
    if pip(poly, mid + n * 0.5) {
        -n
    } else {
        n
    }
}

fn load(name: &str) -> Option<&'static ModelDef> {
    models::get(name)
}

fn push(out: &mut Vec<Placed>, name: &str, xf: Mat4) {
    if let Some(def) = load(name) {
        out.push(Placed { def, xf });
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// curtain wall around the footprint
// ---------------------------------------------------------------------------------------------------------------------
fn wall_tiles(out: &mut Vec<Placed>, poly: &[Vec2], height: f32) {
    let hs = [20.0f32, 22.0, 25.0, 40.0];
    let h = hs.iter().copied().min_by(|a, b| (a - height).abs().partial_cmp(&(b - height).abs()).unwrap()).unwrap();
    let name = format!("sfo_cw_{}", h as i32);
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let len = (b - a).length();
        if len < 3.0 {
            continue;
        }
        let d = (b - a) / len;
        let no = out_normal(poly, a, b);
        let tiles = (len / WALL_TILE).round().max(1.0);
        let sc = len / (tiles * WALL_TILE);
        let xd = Vec3::Y.cross(v3(no, 0.0));
        for k in 0..tiles as i32 {
            let c = a + d * ((k as f32 + 0.5) * len / tiles) + no * WALL_OFF;
            push(out, &name, mat(v3(c, 0.0), xd, sc * 1.003, 1.0, 1.0));
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// arched roof swept along a footprint (PCA axis); handles curved halls via the smoothed section mid-line
// ---------------------------------------------------------------------------------------------------------------------
fn sweep_roof(out: &mut Vec<Placed>, poly: &[Vec2], top: f32, centre: Vec2, roof: &str, gable: &str, w_nom: f32, step: f32) {
    let m = centroid(poly);
    let (mut sxx, mut szz, mut sxz) = (0.0f32, 0.0f32, 0.0f32);
    for p in poly {
        let d = *p - m;
        sxx += d.x * d.x;
        szz += d.y * d.y;
        sxz += d.x * d.y;
    }
    let th = 0.5 * (2.0 * sxz).atan2(sxx - szz);
    let u = Vec2::new(th.cos(), th.sin());
    let v = perp(u);
    let (mut umin, mut umax) = (f32::MAX, f32::MIN);
    for p in poly {
        umin = umin.min(p.dot(u));
        umax = umax.max(p.dot(u));
    }
    let n = (((umax - umin) / step).round() as i32).max(1);
    let ds = (umax - umin) / n as f32;
    // (station coordinate, mid v, width along v)
    let mut st: Vec<(f32, f32, f32)> = Vec::new();
    for k in 0..n {
        let s = umin + (k as f32 + 0.5) * ds;
        let mut vs: Vec<f32> = Vec::new();
        let np = poly.len();
        for i in 0..np {
            let (a, b) = (poly[i], poly[(i + 1) % np]);
            let (ua, ub) = (a.dot(u), b.dot(u));
            if (ua - s) * (ub - s) < 0.0 {
                let t = (s - ua) / (ub - ua);
                vs.push((a + (b - a) * t).dot(v));
            }
        }
        vs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let mut best: Option<(f32, f32)> = None;
        for pr in vs.chunks_exact(2) {
            let w = pr[1] - pr[0];
            if best.map_or(true, |b| w > b.1) {
                best = Some(((pr[0] + pr[1]) * 0.5, w));
            }
        }
        if let Some((mv, w)) = best {
            if w > 8.0 {
                st.push((s, mv, w));
            }
        }
    }
    if st.len() < 2 {
        return;
    }
    // drop ragged end stations (junctions with arms, notches) and clamp widths so the roof reads as one continuous vault
    let mut ws: Vec<f32> = st.iter().map(|s| s.2).collect();
    ws.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let med = ws[ws.len() / 2];
    st.retain(|s| s.2 >= med * 0.78 && s.2 <= med * 1.3);
    if st.len() < 2 {
        return;
    }
    for s in st.iter_mut() {
        s.2 = s.2.clamp(med * 0.85, med * 1.15);
    }
    for _ in 0..3 {
        let prev = st.clone();
        for i in 1..st.len() - 1 {
            st[i].1 = (prev[i - 1].1 + prev[i].1 + prev[i + 1].1) / 3.0;
        }
    }
    let cs: Vec<Vec2> = st.iter().map(|&(s, mv, _)| u * s + v * mv).collect();
    let ns = st.len();
    for i in 0..ns {
        let t = (cs[(i + 1).min(ns - 1)] - cs[i.saturating_sub(1)]).normalize_or_zero();
        let mut w = perp(t);
        if w.dot(centre - cs[i]) < 0.0 {
            w = -w;
        }
        let span = st[i].2 * w.dot(v).abs() + 1.6;
        let xd = v3(w, 0.0);
        let sx = span / w_nom;
        push(out, roof, mat(v3(cs[i], top), xd, sx, 1.0, 1.0));
        if i == 0 || i == ns - 1 {
            let sgn = if i == 0 { -1.0 } else { 1.0 };
            // gable sits at the section end; the tangent may point either way so use the end direction explicitly
            let end = if i == 0 { (cs[0] - cs[1]).normalize_or_zero() } else { (cs[ns - 1] - cs[ns - 2]).normalize_or_zero() };
            let _ = sgn;
            push(out, gable, mat(v3(cs[i] + end * 6.6, top), xd, sx, 1.0, 1.0));
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// landside frontage chain (edges that face the loop road in the middle of the terminal complex)
// ---------------------------------------------------------------------------------------------------------------------
struct Chain {
    pts: Vec<Vec2>,
    cum: Vec<f32>,
}

impl Chain {
    fn total(&self) -> f32 {
        *self.cum.last().unwrap()
    }
    fn at(&self, s: f32) -> Vec2 {
        let s = s.clamp(0.0, self.total());
        let i = match self.cum.binary_search_by(|c| c.partial_cmp(&s).unwrap()) {
            Ok(i) => i.min(self.pts.len() - 2),
            Err(i) => i.saturating_sub(1).min(self.pts.len() - 2),
        };
        let l = (self.cum[i + 1] - self.cum[i]).max(1e-4);
        self.pts[i] + (self.pts[i + 1] - self.pts[i]) * ((s - self.cum[i]) / l).clamp(0.0, 1.0)
    }
    /// smoothed position: averages the polyline around `s` to iron out notches in the footprint
    fn pos(&self, s: f32) -> Vec2 {
        [-9.0f32, -4.5, 0.0, 4.5, 9.0].iter().map(|d| self.at(s + d)).sum::<Vec2>() / 5.0
    }
    fn tangent(&self, s: f32) -> Vec2 {
        (self.pos(s + 5.0) - self.pos(s - 5.0)).normalize_or_zero()
    }
}

fn landside_chain(poly: &[Vec2], centre: Vec2) -> Option<Chain> {
    let n = poly.len();
    let mut ok = vec![false; n];
    let mut lens = vec![0.0f32; n];
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        lens[i] = (b - a).length();
        if lens[i] < 1.0 {
            continue;
        }
        let no = out_normal(poly, a, b);
        ok[i] = no.dot((centre - (a + b) * 0.5).normalize_or_zero()) > 0.5;
    }
    // bridge short notches
    for i in 0..n {
        if ok[i] {
            continue;
        }
        let (mut j, mut tot) = (i, 0.0);
        while !ok[j % n] && tot < 14.0 && j < i + n {
            tot += lens[j % n];
            j += 1;
        }
        if tot < 14.0 && ok[j % n] && ok[(i + n - 1) % n] {
            for k in i..j {
                ok[k % n] = true;
            }
        }
    }
    if ok.iter().all(|&o| !o) {
        return None;
    }
    let start0 = (0..n).find(|&i| ok[i] && !ok[(i + n - 1) % n]).unwrap_or(0);
    let mut best: (f32, Vec<usize>) = (0.0, vec![]);
    let mut i = 0;
    while i < n {
        let s = (start0 + i) % n;
        if ok[s] {
            let mut run = vec![];
            let mut tot = 0.0;
            let mut j = i;
            while j < n && ok[(start0 + j) % n] {
                run.push((start0 + j) % n);
                tot += lens[(start0 + j) % n];
                j += 1;
            }
            if tot > best.0 {
                best = (tot, run);
            }
            i = j;
        } else {
            i += 1;
        }
    }
    if best.0 < 20.0 {
        return None;
    }
    let mut pts: Vec<Vec2> = best.1.iter().map(|&e| poly[e]).collect();
    let last = *best.1.last().unwrap();
    pts.push(poly[(last + 1) % n]);
    let mut cum = vec![0.0f32];
    for w in pts.windows(2) {
        cum.push(cum.last().unwrap() + (w[1] - w[0]).length());
    }
    Some(Chain { pts, cum })
}

fn frontage(out: &mut Vec<Placed>, poly: &[Vec2], centre: Vec2, fins_and_text: bool) {
    let Some(mut ch) = landside_chain(poly, centre) else { return };
    let normal_at = |ch: &Chain, s: f32| -> Vec2 {
        let t = ch.tangent(s);
        let n = perp(t);
        if n.dot(centre - ch.pos(s)) < 0.0 {
            -n
        } else {
            n
        }
    };
    // make the chain run left-to-right as seen from the road, so text reads correctly
    {
        let s = ch.total() * 0.5;
        let n = v3(normal_at(&ch, s), 0.0);
        let t_text = (-n).cross(Vec3::Y);
        if v3(ch.tangent(s), 0.0).dot(t_text) < 0.0 {
            ch.pts.reverse();
            let mut cum = vec![0.0f32];
            for w in ch.pts.windows(2) {
                cum.push(cum.last().unwrap() + (w[1] - w[0]).length());
            }
            ch.cum = cum;
        }
    }
    let total = ch.total();
    let tiles = (total / FIN_TILE).round().max(1.0) as i32;
    let tl = total / tiles as f32;
    for k in 0..tiles {
        let s = (k as f32 + 0.5) * tl;
        let n2 = normal_at(&ch, s);
        let n3 = v3(n2, 0.0);
        let xd = Vec3::Y.cross(n3);
        let sc = tl / FIN_TILE * 1.004;
        let base = ch.pos(s) + n2 * WALL_OFF;
        // departures canopy over the curbside road + a row of columns along its front edge
        push(out, "sfo_canopy", mat(v3(base, 13.0), xd, sc, 1.0, 1.0));
        if k % 2 == 0 {
            let cpos = ch.pos(s - tl * 0.5 + 0.0) + normal_at(&ch, (s - tl * 0.5).max(0.0)) * (WALL_OFF + 6.6);
            push(out, "sfo_column", mat(v3(cpos, 0.0), Vec3::X, 1.0, 1.0, 1.0));
        }
        if fins_and_text {
            let fpos = base + n2 * 1.9;
            push(out, "sfo_fins", mat(v3(fpos, 15.0), xd, sc, 1.0, 1.0));
        }
    }
    if fins_and_text {
        let text = "SAN FRANCISCO INTERNATIONAL";
        let pitch = 6.0 * 0.95;
        let len = text.chars().count() as f32 * pitch;
        let s0 = ((total - len) * 0.5).max(0.0);
        for (i, c) in text.chars().enumerate() {
            if c == ' ' {
                continue;
            }
            let s = s0 + (i as f32 + 0.5) * pitch;
            let n2 = normal_at(&ch, s);
            let n3 = v3(n2, 0.0);
            let t_text = (-n3).cross(Vec3::Y);
            let p = ch.pos(s) + n2 * (WALL_OFF + 2.2);
            push(out, &format!("sfo_ltr_{c}"), mat(v3(p, 32.0), t_text, 1.0, 1.0, 1.0));
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// inset roof tiles (skylight ridges / stepped terraces) parallel to long footprint edges
// ---------------------------------------------------------------------------------------------------------------------
fn inset_tiles(out: &mut Vec<Placed>, poly: &[Vec2], top: f32, model: &str, inset: f32, min_edge: f32) {
    const TILE: f32 = 6.0;
    let n = poly.len();
    let mut placed: Vec<Vec2> = Vec::new();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let len = (b - a).length();
        if len < min_edge {
            continue;
        }
        let d = (b - a) / len;
        let inward = -out_normal(poly, a, b);
        let mut s = TILE * 0.5;
        while s <= len - TILE * 0.5 {
            let p = a + d * s + inward * inset;
            if pip(poly, p) && boundary_dist(poly, p) > inset - 1.2 && !placed.iter().any(|q| (*q - p).length() < TILE * 0.7) {
                placed.push(p);
                push(out, model, mat(v3(p, top + 0.02), v3(d, 0.0), 1.0, 1.0, 1.0));
            }
            s += TILE;
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
fn build(ap: &AirportDef) -> Vec<Placed> {
    let mut out = Vec::new();
    let Some(g) = geo::load_geo(ap.icao) else { return out };
    let polys: Vec<(Vec<Vec2>, f32)> = g
        .polys
        .iter()
        .filter(|p| p.kind == P_TERMINAL && p.pts.len() >= 3)
        .map(|p| (p.pts.iter().map(|q| Vec2::new(q[0], q[1])).collect::<Vec<_>>(), p.height))
        .filter(|(pts, _)| area(pts).abs() > 3000.0)
        .collect();
    if polys.is_empty() {
        return out;
    }
    let centre = polys.iter().map(|(p, _)| centroid(p)).sum::<Vec2>() / polys.len() as f32;
    // assign roles from the hand-authored terminal table (name -> centre -> footprint)
    let mut roles: Vec<Option<Role>> = vec![None; polys.len()];
    for t in ap.terminals {
        let role = match t.name {
            "International Terminal Main Hall" => Role::Hall,
            "International Boarding Area G" | "International Boarding Area A" => Role::Vault,
            "Terminal 3" => Role::Step,
            "Harvey Milk Terminal 1" | "Terminal 2" | "Boarding Area C" => Role::Ridge,
            _ => continue,
        };
        let c = Vec2::new(t.center[0], t.center[1]);
        let idx = polys.iter().position(|(p, _)| pip(p, c)).or_else(|| {
            polys
                .iter()
                .enumerate()
                .map(|(i, (p, _))| (i, (centroid(p) - c).length()))
                .filter(|(_, d)| *d < 220.0)
                .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
                .map(|(i, _)| i)
        });
        if let Some(i) = idx {
            if roles[i].is_none() || role == Role::Hall {
                roles[i] = Some(role);
            }
        }
    }
    for (i, (poly, h)) in polys.iter().enumerate() {
        let Some(role) = roles[i] else { continue };
        wall_tiles(&mut out, poly, *h);
        match role {
            Role::Hall => {
                sweep_roof(&mut out, poly, *h, centre, "sfo_it_roof", "sfo_it_gable", IT_ROOF_W, 12.0);
                frontage(&mut out, poly, centre, true);
            }
            Role::Vault => {
                sweep_roof(&mut out, poly, *h, centre, "sfo_vault", "sfo_vault_gable", VAULT_W, 12.0);
            }
            Role::Ridge => {
                inset_tiles(&mut out, poly, *h, "sfo_ridge", 9.0, 16.0);
                frontage(&mut out, poly, centre, false);
            }
            Role::Step => {
                inset_tiles(&mut out, poly, *h, "sfo_step", 12.0, 20.0);
                frontage(&mut out, poly, centre, false);
            }
        }
    }
    if std::env::var("DFL_DBG").is_ok() {
        eprintln!("landmarks: {} placements for {}", out.len(), ap.icao);
    }
    out
}

fn emit(batches: &mut SceneBatches, def: &ModelDef, xf: Mat4, night: f32) {
    emit_ex(batches, def, xf, night, false);
}

/// `cast_concrete`: draw the `sfo_concrete` parts with the procedural cast-in-place concrete (pmode 69: pour lifts,
/// form joints, tie holes, streaking) - for revolved shafts whose model origin is on the axis.
fn emit_ex(batches: &mut SceneBatches, def: &ModelDef, xf: Mat4, night: f32, cast_concrete: bool) {
    for part in &def.parts {
        let (mut estr, mut rough, mut metal) = (0.0f32, part.rough, part.metal);
        let mut pmode = 0.0f32;
        if cast_concrete && part.slot == "sfo_concrete" {
            pmode = 69.0;
        }
        if cast_concrete && part.slot == "sfo_acm" {
            pmode = 70.0;
        }
        match part.slot.as_str() {
            "sfo_glass" => {
                estr = 0.05 + night * 0.45;
                rough = 0.04;
                metal = 0.5;
            }
            "sfo_skylight" => estr = 0.08 + night * 0.9,
            "sfo_base_glass" => {
                estr = 0.04 + night * 0.55;
                rough = 0.04;
                metal = 0.55;
            }
            "sfo_ribbon" => {
                // backlit glass ribbon: the LED colour cycle is in the shader (pmode 71)
                estr = night * 2.2;
                rough = 0.05;
                pmode = 71.0;
            }
            "sfo_letter" => estr = 0.15 + night * 1.8,
            "sfo_soffit" => estr = 0.5 + night * 2.4,
            _ => {}
        }
        let item = InstanceRaw {
            model: xf.to_cols_array_2d(),
            base_color_alpha: [part.base[0], part.base[1], part.base[2], 1.0],
            emissive_rgb_str: [part.emissive[0], part.emissive[1], part.emissive[2], estr],
            material_params: [rough, metal, pmode, 0.0],
            tex_params: [0.0, 1.0, 1.0, 0.0],
        };
        batches.push_idx(part.kind, item, false);
    }
}

/// Hook called from `build_scene` (outside the real-airport suppression window). KSFO only.
pub fn push_ksfo_landmarks(batches: &mut SceneBatches, ap: &AirportDef, night: f32) {
    if ap.icao != "KSFO" || batches.suppress {
        return;
    }
    let placed = PLACED.get_or_init(|| build(ap));
    for p in placed {
        emit(batches, p.def, p.xf, night);
    }
}

/// The KSFO ATCT "torch": SFO Silver ACM shaft that tapers then flares under the cab, leaning towards the airfield, with
/// the backlit glass ribbon on its landside face, plus the three-storey base building round it (replaces the generic
/// cylinder core and podium). Returns false when the shaft model is missing so the caller can keep the generic tower.
pub fn push_ksfo_tower_shaft(batches: &mut SceneBatches, pos: [f32; 3], night: f32) -> bool {
    let Some(def) = models::get("sfo_tower_shaft") else { return false };
    let xf = Mat4::from_translation(Vec3::new(pos[0], 0.0, pos[2]));
    emit_ex(batches, def, xf, night, true);
    if let Some(base) = models::get("sfo_tower_base") {
        emit_ex(batches, base, xf, night, true);
    }
    true
}

#[cfg(test)]
mod tests {
    #[test]
    fn sfo_models_load() {
        for n in ["sfo_it_roof", "sfo_it_gable", "sfo_vault", "sfo_cw_40", "sfo_fins", "sfo_canopy", "sfo_column", "sfo_ltr_S", "sfo_ridge", "sfo_step", "sfo_tower_shaft", "sfo_tower_base"] {
            assert!(crate::render::models::get(n).is_some(), "missing {n}");
        }
    }
}
