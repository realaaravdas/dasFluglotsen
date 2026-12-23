//! Zoomable STARS-style airfield radar with the taxi-route builder.
//!
//! World space is metres (x east, z south = screen y down); the view is `centre` (world) + `zoom` (pixels per metre).

use super::ops::{self, Act, Sev};
use super::theme::{self, *};
use super::DesktopUiState;
use crate::data::airports::{AirportDef, TaxiNodeKind};
use crate::sim::aircraft::{Aircraft, EmergencyKind, FlightPhase};
use crate::sim::taxinet::TaxiNet;
use crate::sim::{AtcCommand, Simulation, UiSnapshot};
use egui::{pos2, vec2, Align2, Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui};
use std::collections::HashMap;

// ------------------------------------------------------------------ static map
pub struct MapNode {
    pub id: String,
    pub pos: [f32; 2],
    pub kind: TaxiNodeKind,
    pub has_taxi_edge: bool,
}

pub struct MapEdge {
    pub a: usize,
    pub b: usize,
    pub label: String,
    pub runway: bool,
}

pub struct MapLabel {
    pub pos: [f32; 2],
    pub text: String,
    /// 0 = always, 1/2 = progressively denser when zoomed in
    pub level: u8,
}

pub struct MapRunway {
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub width: f32,
    pub des_a: String,
    pub des_b: String,
    pub hdg_rad: f32,
}

pub struct HoldBar {
    pub pos: [f32; 2],
    /// unit vector from the hold point toward the runway
    pub dir: [f32; 2],
    pub runway: String,
}

pub struct RadarMap {
    pub icao: String,
    pub nodes: Vec<MapNode>,
    pub idx: HashMap<String, usize>,
    pub edges: Vec<MapEdge>,
    pub labels: Vec<MapLabel>,
    pub runways: Vec<MapRunway>,
    pub terminals: Vec<[[f32; 2]; 4]>,
    pub hold_bars: Vec<HoldBar>,
    pub tower: [f32; 2],
    pub min: [f32; 2],
    pub max: [f32; 2],
}

fn d2(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

impl RadarMap {
    pub fn build(ap: &AirportDef, net: &TaxiNet, tower_idx: usize) -> Self {
        let mut nodes: Vec<MapNode> = ap
            .taxi_nodes
            .iter()
            .map(|n| MapNode { id: n.id.to_string(), pos: n.pos, kind: n.kind, has_taxi_edge: false })
            .collect();
        let idx: HashMap<String, usize> = nodes.iter().enumerate().map(|(i, n)| (n.id.clone(), i)).collect();
        let mut edges = Vec::new();
        for e in ap.taxi_edges {
            if let (Some(&a), Some(&b)) = (idx.get(e.from), idx.get(e.to)) {
                let runway = net.runway_labels.contains(e.taxiway);
                if !runway {
                    nodes[a].has_taxi_edge = true;
                    nodes[b].has_taxi_edge = true;
                }
                edges.push(MapEdge { a, b, label: e.taxiway.to_string(), runway });
            }
        }
        // taxiway label candidates: longest edges first, thinned by distance so zooming in reveals more
        let mut by_label: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, e) in edges.iter().enumerate() {
            if !e.runway && !e.label.is_empty() {
                by_label.entry(e.label.as_str()).or_default().push(i);
            }
        }
        let mut labels = Vec::new();
        for (lab, mut list) in by_label {
            let elen = |i: usize| d2(nodes[edges[i].a].pos, nodes[edges[i].b].pos);
            list.sort_by(|&x, &y| elen(y).partial_cmp(&elen(x)).unwrap_or(std::cmp::Ordering::Equal));
            let mut placed: Vec<[f32; 2]> = Vec::new();
            for i in list {
                let (pa, pb) = (nodes[edges[i].a].pos, nodes[edges[i].b].pos);
                let mid = [(pa[0] + pb[0]) * 0.5, (pa[1] + pb[1]) * 0.5];
                let nearest = placed.iter().map(|p| d2(*p, mid)).fold(f32::MAX, f32::min);
                let level = if nearest > 900.0 {
                    0
                } else if nearest > 380.0 {
                    1
                } else if nearest > 160.0 {
                    2
                } else {
                    continue;
                };
                placed.push(mid);
                labels.push(MapLabel { pos: mid, text: lab.to_string(), level });
            }
        }
        let mut runways = Vec::new();
        let (mut mn, mut mx) = ([f32::MAX; 2], [f32::MIN; 2]);
        for r in ap.runways.iter() {
            let (a, b) = ap.runway_endpoints(r);
            runways.push(MapRunway {
                a,
                b,
                width: r.width_m,
                des_a: r.designator_a.to_string(),
                des_b: r.designator_b.to_string(),
                hdg_rad: r.heading_deg.to_radians(),
            });
            for p in [a, b] {
                for k in 0..2 {
                    mn[k] = mn[k].min(p[k]);
                    mx[k] = mx[k].max(p[k]);
                }
            }
        }
        for n in &nodes {
            for k in 0..2 {
                mn[k] = mn[k].min(n.pos[k]);
                mx[k] = mx[k].max(n.pos[k]);
            }
        }
        if mn[0] > mx[0] {
            mn = [-1500.0, -1500.0];
            mx = [1500.0, 1500.0];
        }
        let terminals = ap
            .terminals
            .iter()
            .map(|t| {
                let r = t.yaw_deg.to_radians();
                let (u, n) = ([r.cos(), r.sin()], [-r.sin(), r.cos()]);
                let (hw, hd) = (t.size[0] * 0.5, t.size[2] * 0.5);
                let c = t.center;
                let corner = |sx: f32, sd: f32| [c[0] + u[0] * hw * sx + n[0] * hd * sd, c[1] + u[1] * hw * sx + n[1] * hd * sd];
                [corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)]
            })
            .collect();
        let mut hold_bars = Vec::new();
        for (nid, rwy) in net.hold_short.iter() {
            let Some(&ni) = idx.get(nid) else { continue };
            let p = nodes[ni].pos;
            let toward = net.neighbors(nid).iter().find(|(m, _)| net.is_runway_node(m)).and_then(|(m, _)| net.pos.get(m).copied());
            if let Some(q) = toward {
                let l = d2(p, q).max(0.001);
                hold_bars.push(HoldBar { pos: p, dir: [(q[0] - p[0]) / l, (q[1] - p[1]) / l], runway: rwy.clone() });
            }
        }
        let t = &ap.towers[tower_idx % ap.towers.len()];
        RadarMap {
            icao: ap.icao.to_string(),
            nodes,
            idx,
            edges,
            labels,
            runways,
            terminals,
            hold_bars,
            tower: [t.pos[0], t.pos[2]],
            min: mn,
            max: mx,
        }
    }
}

/// Shortest path over the taxi graph (runway edges and gate nodes are expensive so routes prefer taxiways).
pub fn shortest_path(map: &RadarMap, net: &TaxiNet, from: &str, to: &str, avoid_first: Option<&str>) -> Vec<String> {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    let (Some(&s), Some(&t)) = (map.idx.get(from), map.idx.get(to)) else { return Vec::new() };
    if s == t {
        return vec![from.to_string()];
    }
    let n = map.nodes.len();
    let mut best = vec![f32::MAX; n];
    let mut prev = vec![usize::MAX; n];
    let mut heap = BinaryHeap::new();
    best[s] = 0.0;
    heap.push((Reverse(0u32), s));
    while let Some((Reverse(c), u)) = heap.pop() {
        if u == t {
            break;
        }
        if (c as f32) > best[u] * 1000.0 + 1.0 {
            continue;
        }
        for (v, lab) in net.neighbors(&map.nodes[u].id) {
            if u == s && avoid_first == Some(v.as_str()) {
                continue;
            }
            let Some(&vi) = map.idx.get(v) else { continue };
            let mut w = d2(map.nodes[u].pos, map.nodes[vi].pos);
            if net.runway_labels.contains(lab) {
                w *= 3.0;
            }
            if matches!(map.nodes[vi].kind, TaxiNodeKind::Gate | TaxiNodeKind::RemoteStand) && vi != t {
                w += 400.0;
            }
            let nc = best[u] + w;
            if nc < best[vi] {
                best[vi] = nc;
                prev[vi] = u;
                heap.push((Reverse((nc * 1000.0) as u32), vi));
            }
        }
    }
    if prev[t] == usize::MAX {
        return Vec::new();
    }
    let mut path = vec![t];
    let mut cur = t;
    while cur != s {
        cur = prev[cur];
        path.push(cur);
    }
    path.reverse();
    path.into_iter().map(|i| map.nodes[i].id.clone()).collect()
}

// ------------------------------------------------------------------ state
#[derive(Default)]
pub struct RouteDraft {
    pub active: bool,
    pub ac_id: Option<u32>,
    pub nodes: Vec<String>,
    pub hold_short: Option<String>,
    pub placing_hold: bool,
    /// route builder requested from elsewhere (strips/HUD): processed at the next radar draw
    pub request: Option<u32>,
}

pub struct RadarState {
    pub map: Option<RadarMap>,
    pub centre: [f32; 2],
    pub zoom: f32,
    pub fit_zoom: f32,
    pub need_fit: bool,
    pub show_twy: bool,
    pub show_gates: bool,
    pub show_rings: bool,
    pub show_blocks: bool,
    pub route: RouteDraft,
    pub preview: Option<(String, String, Vec<String>)>,
    pub scope: Rect,
    pub focus_request: Option<FocusKind>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FocusKind {
    Fit,
    Tower,
    Selected,
    AllTraffic,
}

impl Default for RadarState {
    fn default() -> Self {
        Self {
            map: None,
            centre: [0.0, 0.0],
            zoom: 0.2,
            fit_zoom: 0.2,
            need_fit: true,
            show_twy: true,
            show_gates: true,
            show_rings: true,
            show_blocks: true,
            route: RouteDraft::default(),
            preview: None,
            scope: Rect::NOTHING,
            focus_request: None,
        }
    }
}

#[derive(Clone, Copy)]
struct Xf {
    c: Pos2,
    vc: [f32; 2],
    z: f32,
}

impl Xf {
    fn w2s(&self, p: [f32; 2]) -> Pos2 {
        pos2(self.c.x + (p[0] - self.vc[0]) * self.z, self.c.y + (p[1] - self.vc[1]) * self.z)
    }
    fn s2w(&self, p: Pos2) -> [f32; 2] {
        [self.vc[0] + (p.x - self.c.x) / self.z, self.vc[1] + (p.y - self.c.y) / self.z]
    }
}

impl RadarState {
    fn fit_to(&mut self, rect: Rect, min: [f32; 2], max: [f32; 2], pad: f32) {
        let w = (max[0] - min[0]).max(300.0);
        let h = (max[1] - min[1]).max(300.0);
        let z = (rect.width() / w).min(rect.height() / h) * pad;
        self.zoom = z.clamp(0.01, 8.0);
        self.centre = [(min[0] + max[0]) * 0.5, (min[1] + max[1]) * 0.5];
    }
}

// ------------------------------------------------------------------ declutter
struct Placed(Vec<Rect>);
impl Placed {
    fn free(&self, r: Rect) -> bool {
        !self.0.iter().any(|q| q.intersects(r))
    }
    fn take(&mut self, r: Rect) -> bool {
        if self.free(r) {
            self.0.push(r);
            true
        } else {
            false
        }
    }
}

fn pill(p: &Painter, placed: &mut Placed, at: Pos2, text: &str, size: f32, fg: Color32, bg: Color32, border: Color32, force: bool) -> bool {
    let g = p.layout_no_wrap(text.to_string(), FontId::new(size, FontFamily::Monospace), fg);
    let r = Rect::from_center_size(at, g.size() + vec2(8.0, 3.0));
    if force {
        placed.0.push(r);
    } else if !placed.take(r.expand(1.0)) {
        return false;
    }
    p.rect_filled(r, CornerRadius::same(2), bg);
    p.rect_stroke(r, CornerRadius::same(2), Stroke::new(1.0, border), StrokeKind::Inside);
    p.galley(r.center() - g.size() * 0.5, g, fg);
    true
}

fn plane_poly(c: Pos2, hdg_rad: f32, half_len: f32) -> Vec<Pos2> {
    const P: [(f32, f32); 16] = [
        (0.0, -1.0),
        (0.14, -0.35),
        (0.95, 0.2),
        (0.95, 0.42),
        (0.14, 0.18),
        (0.1, 0.72),
        (0.4, 0.92),
        (0.4, 1.0),
        (0.0, 0.9),
        (-0.4, 1.0),
        (-0.4, 0.92),
        (-0.1, 0.72),
        (-0.14, 0.18),
        (-0.95, 0.42),
        (-0.95, 0.2),
        (-0.14, -0.35),
    ];
    let (s, co) = hdg_rad.sin_cos();
    P.iter()
        .map(|&(x, y)| {
            let (x, y) = (x * half_len * 0.9, y * half_len);
            pos2(c.x + x * co - y * s, c.y + x * s + y * co)
        })
        .collect()
}

fn nice_length(target_m: f32) -> f32 {
    let mut best = 10.0;
    for exp in [1.0_f32, 10.0, 100.0, 1000.0, 10000.0] {
        for m in [1.0_f32, 2.0, 5.0] {
            let v = m * exp;
            if v <= target_m {
                best = v;
            }
        }
    }
    best
}

fn fmt_dist(m: f32) -> String {
    if m >= 1852.0 * 0.95 {
        let nm = m / 1852.0;
        if (nm - nm.round()).abs() < 0.05 { format!("{:.0} NM", nm) } else { format!("{:.1} NM", nm) }
    } else if m >= 1000.0 {
        format!("{:.1} km", m / 1000.0)
    } else {
        format!("{:.0} m", m)
    }
}

// ------------------------------------------------------------------ the tab
pub fn draw_radar_tab(ui: &mut Ui, sim: &Simulation, st: &mut DesktopUiState, snap: &UiSnapshot) {
    let rebuild = st.radar.map.as_ref().map(|m| m.icao != snap.airport_icao).unwrap_or(true);
    if rebuild {
        st.radar.map = Some(RadarMap::build(sim.current_airport(), &sim.taxinet, sim.state.current_tower_idx));
        st.radar.need_fit = true;
        let pending = st.radar.route.request.take();
        st.radar.route = RouteDraft { request: pending, ..RouteDraft::default() };
        st.radar.preview = None;
    }
    if st.selected_ac_id.map(|id| !snap.aircraft.iter().any(|a| a.id == id)).unwrap_or(true) {
        st.selected_ac_id = snap
            .aircraft
            .iter()
            .find(|a| sim.aircraft.iter().find(|x| x.id == a.id).map(ops::needs_taxi).unwrap_or(false))
            .or_else(|| snap.aircraft.iter().find(|a| a.needs_action))
            .or_else(|| snap.aircraft.first())
            .map(|a| a.id);
    }
    // route builder requested from the strips / HUD
    if let Some(id) = st.radar.route.request.take() {
        st.selected_ac_id = Some(id);
        begin_route(st, sim, id);
    }
    // the route builder only lives while its aircraft can still be routed
    if st.radar.route.active {
        let ok = st.radar.route.ac_id.and_then(|id| ops::find_ac(sim, id)).map(ops::can_route).unwrap_or(false);
        if !ok {
            st.radar.route = RouteDraft::default();
        } else if st.radar.route.ac_id != st.selected_ac_id {
            // selection moved to another aircraft: follow it if it can be routed, else close the builder
            match st.selected_ac_id {
                Some(id) if ops::find_ac(sim, id).map(ops::can_route).unwrap_or(false) => begin_route(st, sim, id),
                _ => st.radar.route = RouteDraft::default(),
            }
        }
    }

    let avail = ui.available_size();
    let side_w = (avail.x * 0.30).clamp(330.0, 420.0);
    let gap = 12.0;
    let scope_w = (avail.x - side_w - gap).max(300.0);
    let (full, _) = ui.allocate_exact_size(avail, Sense::hover());
    let scope_rect = Rect::from_min_size(full.min, vec2(scope_w, avail.y));
    let side_rect = Rect::from_min_size(pos2(scope_rect.right() + gap, full.top()), vec2(side_w.min(full.right() - scope_rect.right() - gap).max(200.0), avail.y));
    let resp = ui.interact(scope_rect, ui.scope_id().with("radar_scope"), Sense::click_and_drag());
    draw_scope(ui, scope_rect, resp, sim, st, snap);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(side_rect).layout(egui::Layout::top_down(egui::Align::Min)));
    child.set_clip_rect(side_rect.expand2(vec2(0.0, 2.0)));
    side_panel(&mut child, sim, st, snap);
}

fn begin_route(st: &mut DesktopUiState, sim: &Simulation, id: u32) {
    let Some(a) = ops::find_ac(sim, id) else { return };
    let start = sim.taxinet.nearest([a.pos[0], a.pos[2]], false);
    st.radar.route = RouteDraft {
        active: true,
        ac_id: Some(id),
        nodes: start.into_iter().collect(),
        hold_short: None,
        placing_hold: false,
        request: None,
    };
    st.radar.preview = None;
    st.radar.focus_request = Some(FocusKind::Selected);
}

/// (node id, human label) of where a taxi route for this aircraft should end.
pub fn route_destination(sim: &Simulation, a: &Aircraft) -> Option<(String, String)> {
    let ap = sim.current_airport();
    if matches!(a.phase, FlightPhase::TaxiToGate | FlightPhase::LandingRollout) {
        if a.assigned_gate_id.is_empty() {
            return None;
        }
        Some((a.assigned_gate_id.clone(), format!("Gate {}", TaxiNet::gate_name(&a.assigned_gate_id))))
    } else {
        let rw = &ap.runways[a.assigned_runway % ap.runways.len()];
        Some((rw.node_a.to_string(), format!("Runway {} threshold", rw.designator_a)))
    }
}

// ------------------------------------------------------------------ scope
fn draw_scope(ui: &mut Ui, rect: Rect, resp: egui::Response, sim: &Simulation, st: &mut DesktopUiState, snap: &UiSnapshot) {
    let map = st.radar.map.take().expect("radar map");
    let net = &sim.taxinet;
    let time = ui.input(|i| i.time) as f32;

    // ---- view handling
    if st.radar.need_fit {
        st.radar.fit_to(rect, map.min, map.max, 0.9);
        st.radar.fit_zoom = st.radar.zoom;
        st.radar.need_fit = false;
    }
    st.radar.scope = rect;
    let sel_ac = st.selected_ac_id.and_then(|id| ops::find_ac(sim, id));
    if let Some(req) = st.radar.focus_request.take() {
        match req {
            FocusKind::Fit => {
                st.radar.fit_to(rect, map.min, map.max, 0.9);
                st.radar.fit_zoom = st.radar.zoom;
            }
            FocusKind::Tower => {
                st.radar.centre = map.tower;
                st.radar.zoom = st.radar.zoom.max(st.radar.fit_zoom * 1.6);
            }
            FocusKind::Selected => {
                if let Some(a) = sel_ac {
                    st.radar.centre = [a.pos[0], a.pos[2]];
                    st.radar.zoom = st.radar.zoom.max(st.radar.fit_zoom * 3.2).min(3.0);
                }
            }
            FocusKind::AllTraffic => {
                let (mut mn, mut mx) = (map.min, map.max);
                for a in &sim.aircraft {
                    mn = [mn[0].min(a.pos[0]), mn[1].min(a.pos[2])];
                    mx = [mx[0].max(a.pos[0]), mx[1].max(a.pos[2])];
                }
                st.radar.fit_to(rect, mn, mx, 0.88);
            }
        }
    }
    let min_z = (st.radar.fit_zoom * 0.08).max(0.004);
    let max_z = 6.0;
    let hover = resp.hover_pos();
    if resp.hovered() {
        let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
        let f = (scroll * 0.0022).exp() * pinch;
        if (f - 1.0).abs() > 1e-4 {
            let xf = Xf { c: rect.center(), vc: st.radar.centre, z: st.radar.zoom };
            let cur = hover.unwrap_or(rect.center());
            let before = xf.s2w(cur);
            st.radar.zoom = (st.radar.zoom * f).clamp(min_z, max_z);
            let xf2 = Xf { c: rect.center(), vc: st.radar.centre, z: st.radar.zoom };
            let after = xf2.s2w(cur);
            st.radar.centre[0] += before[0] - after[0];
            st.radar.centre[1] += before[1] - after[1];
        }
    }
    if resp.dragged_by(egui::PointerButton::Primary) || resp.dragged_by(egui::PointerButton::Middle) {
        let d = resp.drag_delta();
        st.radar.centre[0] -= d.x / st.radar.zoom;
        st.radar.centre[1] -= d.y / st.radar.zoom;
    }
    let xf = Xf { c: rect.center(), vc: st.radar.centre, z: st.radar.zoom };
    let z = xf.z;
    let p = ui.painter_at(rect);
    let vis = rect.expand(80.0);

    // ---- backdrop
    p.rect_filled(rect, CornerRadius::same(4), Color32::from_rgb(5, 9, 15));
    // subtle radial wash around the tower
    {
        let tc = xf.w2s(map.tower);
        for (r, a) in [(rect.width().max(rect.height()) * 0.9, 10u8), (rect.width().max(rect.height()) * 0.55, 10), (rect.width().max(rect.height()) * 0.28, 12)] {
            p.circle_filled(tc, r, Color32::from_rgba_unmultiplied(40, 70, 110, a));
        }
    }

    // ---- terminals
    for t in &map.terminals {
        let pts: Vec<Pos2> = t.iter().map(|q| xf.w2s(*q)).collect();
        p.add(Shape::convex_polygon(pts, Color32::from_rgba_unmultiplied(70, 88, 112, 92), Stroke::new(1.0, Color32::from_rgba_unmultiplied(130, 150, 180, 110))));
    }

    // ---- range rings + sweep
    let tc = xf.w2s(map.tower);
    if st.radar.show_rings {
        let steps = [25.0_f32, 50.0, 100.0, 200.0, 500.0, 926.0, 1852.0, 3704.0, 9260.0, 18520.0, 37040.0, 92600.0];
        let step = steps.iter().copied().find(|s| s * z >= 95.0).unwrap_or(92600.0);
        let maxr = (rect.width().max(rect.height()) * 1.5) / z;
        let mut r = step;
        let mut n = 0;
        while r < maxr && n < 40 {
            let major = n % 5 == 4;
            p.circle_stroke(tc, r * z, Stroke::new(1.0, Color32::from_rgba_unmultiplied(80, 150, 200, if major { 54 } else { 30 })));
            let lp = pos2(tc.x, tc.y - r * z);
            if rect.contains(lp) {
                p.text(lp + vec2(4.0, 2.0), Align2::LEFT_TOP, fmt_dist(r), FontId::new(10.5, FontFamily::Monospace), Color32::from_rgba_unmultiplied(120, 175, 215, 140));
            }
            r += step;
            n += 1;
        }
        // sweep beam
        let a = st.radar_sweep;
        let reach = rect.width().max(rect.height());
        for k in 0..14 {
            let aa = a - k as f32 * 0.018;
            p.line_segment(
                [tc, tc + vec2(aa.cos(), aa.sin()) * reach],
                Stroke::new(1.5, Color32::from_rgba_unmultiplied(90, 190, 255, (22.0 - k as f32 * 1.5).max(0.0) as u8)),
            );
        }
    }

    // ---- taxiways
    let twy_w = (23.0 * z).clamp(1.6, 24.0);
    let twy_col = Color32::from_rgb(46, 62, 84);
    let apron_col = Color32::from_rgb(40, 54, 74);
    for e in &map.edges {
        if e.runway {
            continue;
        }
        let (a, b) = (xf.w2s(map.nodes[e.a].pos), xf.w2s(map.nodes[e.b].pos));
        if !(vis.contains(a) || vis.contains(b)) && !vis.intersects(Rect::from_two_pos(a, b)) {
            continue;
        }
        let gate_edge = matches!(map.nodes[e.a].kind, TaxiNodeKind::Gate | TaxiNodeKind::RemoteStand) || matches!(map.nodes[e.b].kind, TaxiNodeKind::Gate | TaxiNodeKind::RemoteStand);
        p.line_segment([a, b], Stroke::new(if gate_edge { twy_w * 0.8 } else { twy_w }, if gate_edge { apron_col } else { twy_col }));
    }
    if twy_w >= 4.0 {
        for n in &map.nodes {
            if !n.has_taxi_edge {
                continue;
            }
            let c = xf.w2s(n.pos);
            if vis.contains(c) {
                p.circle_filled(c, twy_w * 0.5, twy_col);
            }
        }
    }
    if twy_w >= 9.0 {
        for e in &map.edges {
            if e.runway {
                continue;
            }
            let (a, b) = (xf.w2s(map.nodes[e.a].pos), xf.w2s(map.nodes[e.b].pos));
            if vis.contains(a) || vis.contains(b) {
                p.line_segment([a, b], Stroke::new(1.0, Color32::from_rgba_unmultiplied(220, 180, 60, 120)));
            }
        }
    }

    // ---- runways
    let mut placed = Placed(Vec::new());
    for r in &map.runways {
        let (a, b) = (xf.w2s(r.a), xf.w2s(r.b));
        let w = (r.width * z).clamp(5.0, 200.0);
        let dir = (b - a).normalized();
        let nrm = vec2(-dir.y, dir.x);
        let pts = vec![a + nrm * (w * 0.5), b + nrm * (w * 0.5), b - nrm * (w * 0.5), a - nrm * (w * 0.5)];
        p.add(Shape::convex_polygon(pts, Color32::from_rgb(78, 90, 108), Stroke::new(1.0, Color32::from_rgb(150, 166, 188))));
        // centre line
        if w >= 6.0 {
            let path = [a + dir * (w * 0.9), b - dir * (w * 0.9)];
            p.extend(Shape::dashed_line(&path, Stroke::new((w * 0.04).clamp(1.0, 4.0), Color32::from_rgba_unmultiplied(235, 235, 235, 190)), (w * 0.9).max(8.0), (w * 0.8).max(7.0)));
        }
        if w >= 16.0 {
            // threshold bars
            for (end, sgn) in [(a, 1.0_f32), (b, -1.0)] {
                for k in -3..=3 {
                    let o = nrm * (k as f32 * w * 0.11);
                    let s0 = end + o + dir * (sgn * w * 0.18);
                    p.line_segment([s0, s0 + dir * (sgn * w * 0.5)], Stroke::new((w * 0.04).max(1.0), Color32::from_rgba_unmultiplied(235, 235, 235, 190)));
                }
            }
            // painted designators, readable from the approach end
            for (end, sgn, text, rot) in [(a, 1.0_f32, &r.des_a, r.hdg_rad), (b, -1.0, &r.des_b, r.hdg_rad + std::f32::consts::PI)] {
                let g = p.layout_no_wrap(text.clone(), FontId::new((w * 0.5).clamp(12.0, 60.0), FontFamily::Proportional), Color32::from_rgba_unmultiplied(240, 240, 240, 235));
                let at = end + dir * (sgn * w * 1.5);
                let ts = egui::epaint::TextShape::new(at, g.clone(), Color32::from_rgba_unmultiplied(240, 240, 240, 235)).with_angle_and_anchor(rot, Align2::CENTER_CENTER);
                p.add(ts);
            }
        } else {
            // zoomed out: designator pills just past each threshold
            for (end, sgn, text) in [(a, -1.0_f32, &r.des_a), (b, 1.0, &r.des_b)] {
                let at = end + dir * (sgn * 22.0);
                if rect.contains(at) {
                    pill(&p, &mut placed, at, text, 11.0, Color32::from_rgb(190, 220, 255), Color32::from_rgba_unmultiplied(8, 16, 28, 235), Color32::from_rgba_unmultiplied(120, 170, 220, 160), true);
                }
            }
        }
    }

    // ---- hold-short bars
    if z >= 0.07 {
        let half = (20.0 * z).clamp(5.0, 26.0);
        let off = (3.2 * z).clamp(1.8, 6.0);
        for hb in &map.hold_bars {
            let c = xf.w2s(hb.pos);
            if !vis.contains(c) {
                continue;
            }
            let d = vec2(hb.dir[0], hb.dir[1]);
            let n = vec2(-d.y, d.x);
            let col = Color32::from_rgb(255, 214, 40);
            for k in [-1.0_f32, 1.0] {
                let o = c + d * (k * off * 0.6);
                p.line_segment([o - n * half, o + n * half], Stroke::new((off * 0.55).max(1.4), col));
            }
        }
    }

    // ---- gates
    let show_gates = st.radar.show_gates && z >= 0.1;
    if show_gates {
        let sz = (16.0 * z).clamp(3.0, 12.0);
        for n in &map.nodes {
            if !matches!(n.kind, TaxiNodeKind::Gate | TaxiNodeKind::RemoteStand) {
                continue;
            }
            let c = xf.w2s(n.pos);
            if !vis.contains(c) {
                continue;
            }
            let remote = n.kind == TaxiNodeKind::RemoteStand;
            let r = Rect::from_center_size(c, vec2(sz, sz));
            p.rect_filled(r, CornerRadius::same(1), Color32::from_rgba_unmultiplied(120, 190, 255, 60));
            p.rect_stroke(r, CornerRadius::same(1), Stroke::new(1.0, if remote { Color32::from_rgb(150, 160, 190) } else { Color32::from_rgb(110, 175, 235) }), StrokeKind::Inside);
        }
    }
    if st.radar.show_gates {
        for n in &map.nodes {
            if !matches!(n.kind, TaxiNodeKind::Gate | TaxiNodeKind::RemoteStand) {
                continue;
            }
            let c = xf.w2s(n.pos);
            if z >= 0.42 && rect.contains(c) {
                let name = TaxiNet::gate_name(&n.id);
                pill(&p, &mut placed, c + vec2(0.0, -(10.0 + 14.0 * z.min(1.0))), name, 10.5, Color32::from_rgb(170, 215, 255), Color32::from_rgba_unmultiplied(8, 16, 28, 215), Color32::from_rgba_unmultiplied(110, 175, 235, 100), false);
            }
        }
    }

    // ---- taxiway names (airport-sign pills)
    if st.radar.show_twy {
        let lvl_z = [0.05_f32, 0.2, 0.45];
        let mut labs: Vec<&MapLabel> = map.labels.iter().filter(|l| z >= lvl_z[l.level as usize]).collect();
        labs.sort_by_key(|l| l.level);
        for l in labs {
            let c = xf.w2s(l.pos);
            if rect.contains(c) {
                pill(&p, &mut placed, c, &l.text, 11.5, Color32::from_rgb(255, 214, 60), Color32::from_rgba_unmultiplied(10, 12, 8, 230), Color32::from_rgba_unmultiplied(255, 200, 40, 150), false);
            }
        }
    }

    // ---- tower marker
    if rect.contains(tc) {
        paint_icon(&p, tc, 7.0, Icon::Tower, Color32::from_rgb(150, 210, 255));
    }

    // ---- aircraft lookup + route builder state
    let route_on = st.radar.route.active && st.radar.route.ac_id.is_some();
    let route_ac = st.radar.route.ac_id.and_then(|id| ops::find_ac(sim, id));
    let mut hover_node: Option<usize> = None;
    let mut adj: Vec<(usize, bool)> = Vec::new(); // (node index, via runway edge)
    if route_on {
        let rt = &st.radar.route;
        if let Some(tip) = rt.nodes.last() {
            let prev = if rt.nodes.len() >= 2 { Some(rt.nodes[rt.nodes.len() - 2].as_str()) } else { None };
            for (m, lab) in net.neighbors(tip) {
                if Some(m.as_str()) == prev {
                    continue;
                }
                if let Some(&mi) = map.idx.get(m) {
                    adj.push((mi, net.runway_labels.contains(lab)));
                }
            }
        }
        // hover pick: adjacent nodes get a generous radius, any other node a tight one
        if let Some(h) = hover {
            if rect.contains(h) {
                let mut best: Option<(f32, usize)> = None;
                for (i, n) in map.nodes.iter().enumerate() {
                    let d = xf.w2s(n.pos).distance(h);
                    let is_adj = adj.iter().any(|(a, _)| *a == i);
                    let lim = if is_adj { 22.0 } else { 11.0 };
                    if d < lim && best.map(|b| d < b.0).unwrap_or(true) {
                        best = Some((d, i));
                    }
                }
                hover_node = best.map(|b| b.1);
            }
        }
    }

    // ---- existing (issued) route of the selected aircraft
    if let Some(a) = sel_ac {
        if a.taxi_route.len() >= 2 && a.taxi_step < a.taxi_route.len() {
            let mut pts: Vec<Pos2> = vec![xf.w2s([a.pos[0], a.pos[2]])];
            for id in &a.taxi_route[a.taxi_step.min(a.taxi_route.len() - 1)..] {
                if let Some(q) = net.pos.get(id) {
                    pts.push(xf.w2s(*q));
                }
            }
            if pts.len() >= 2 {
                p.add(Shape::line(pts.clone(), Stroke::new((twy_w * 0.55).clamp(2.0, 10.0), Color32::from_rgba_unmultiplied(86, 200, 250, 40))));
                p.extend(Shape::dashed_line(&pts, Stroke::new(2.0, Color32::from_rgba_unmultiplied(120, 215, 255, 220)), 9.0, 6.0));
            }
        }
    }

    // ---- route draft layer
    let mut preview_path: Vec<String> = Vec::new();
    if route_on {
        let rt_nodes = st.radar.route.nodes.clone();
        // preview for far hover
        if let (Some(hn), Some(tip)) = (hover_node, rt_nodes.last()) {
            let hid = &map.nodes[hn].id;
            let is_adj = adj.iter().any(|(a, _)| *a == hn);
            if hid != tip && !is_adj {
                let cached = st.radar.preview.as_ref().map(|(t, h, _)| t == tip && h == hid).unwrap_or(false);
                if !cached {
                    let prev = if rt_nodes.len() >= 2 { Some(rt_nodes[rt_nodes.len() - 2].as_str()) } else { None };
                    let path = shortest_path(&map, net, tip, hid, prev);
                    st.radar.preview = Some((tip.clone(), hid.clone(), path));
                }
                if let Some((_, _, path)) = &st.radar.preview {
                    preview_path = path.clone();
                }
            }
        }
        // destination marker
        if let Some(a) = route_ac {
            if let Some((dn, dlabel)) = route_destination(sim, a) {
                if let Some(&di) = map.idx.get(&dn) {
                    let c = xf.w2s(map.nodes[di].pos);
                    let pulse = 0.5 + 0.5 * (time * 3.0).sin();
                    let col = Color32::from_rgb(90, 235, 150);
                    p.circle_stroke(c, 12.0 + 4.0 * pulse, Stroke::new(2.0, rgba(col, (200.0 - 100.0 * pulse) as u8)));
                    p.circle_filled(c, 5.0, col);
                    if rect.expand(30.0).contains(c) {
                        pill(&p, &mut placed, c + vec2(0.0, -26.0), &format!("DEST {}", dlabel.to_uppercase()), 11.5, INK, col, col, true);
                    }
                }
            }
        }
        // draft polyline
        let pts: Vec<Pos2> = rt_nodes.iter().filter_map(|id| net.pos.get(id)).map(|q| xf.w2s(*q)).collect();
        if pts.len() >= 2 {
            let wpx = (twy_w * 0.7).clamp(3.0, 14.0);
            p.add(Shape::line(pts.clone(), Stroke::new(wpx + 6.0, Color32::from_rgba_unmultiplied(255, 176, 32, 46))));
            p.add(Shape::line(pts.clone(), Stroke::new(wpx * 0.55 + 1.0, AMBER)));
            // direction chevrons along the route
            let mut acc = 0.0;
            for w in pts.windows(2) {
                let seg = w[1] - w[0];
                let l = seg.length();
                acc += l;
                if acc > 70.0 && l > 14.0 {
                    acc = 0.0;
                    let m = w[0] + seg * 0.5;
                    let d = seg / l;
                    let n = vec2(-d.y, d.x);
                    p.add(Shape::line(vec![m - d * 5.0 + n * 5.0, m + d * 4.0, m - d * 5.0 - n * 5.0], Stroke::new(2.0, INK)));
                }
            }
        }
        for (i, id) in rt_nodes.iter().enumerate() {
            if let Some(q) = net.pos.get(id) {
                let c = xf.w2s(*q);
                if i == 0 {
                    p.circle_filled(c, 6.0, AMBER);
                    p.circle_stroke(c, 9.0, Stroke::new(1.5, AMBER));
                } else if i + 1 == rt_nodes.len() {
                    p.circle_filled(c, 5.5, Color32::WHITE);
                    p.circle_stroke(c, 8.5, Stroke::new(2.0, AMBER));
                } else {
                    p.circle_filled(c, 3.0, INK);
                    p.circle_stroke(c, 3.0, Stroke::new(1.5, AMBER));
                }
            }
        }
        // hold-short marker on the draft
        if let Some(h) = &st.radar.route.hold_short {
            if let Some(q) = net.pos.get(h) {
                let c = xf.w2s(*q);
                for k in [-1.0_f32, 1.0] {
                    p.line_segment([c + vec2(-13.0, k * 3.5), c + vec2(13.0, k * 3.5)], Stroke::new(2.5, Color32::from_rgb(255, 214, 40)));
                }
                pill(&p, &mut placed, c + vec2(0.0, 22.0), "HOLD SHORT", 10.5, INK, Color32::from_rgb(255, 214, 40), Color32::from_rgb(255, 214, 40), true);
            }
        }
        // preview polyline
        if preview_path.len() >= 2 {
            let pts: Vec<Pos2> = preview_path.iter().filter_map(|id| net.pos.get(id)).map(|q| xf.w2s(*q)).collect();
            p.extend(Shape::dashed_line(&pts, Stroke::new(3.0, Color32::from_rgba_unmultiplied(255, 205, 110, 230)), 10.0, 6.0));
            if let Some(last) = pts.last() {
                p.circle_stroke(*last, 8.0, Stroke::new(2.0, AMBER_SOFT));
            }
        }
        // selectable next nodes
        let pulse = 0.5 + 0.5 * (time * 4.0).sin();
        for (mi, via_rwy) in &adj {
            let c = xf.w2s(map.nodes[*mi].pos);
            if !vis.contains(c) {
                continue;
            }
            let col = if *via_rwy { Color32::from_rgb(255, 110, 100) } else { Color32::from_rgb(120, 220, 255) };
            let hov = hover_node == Some(*mi);
            p.circle_filled(c, if hov { 12.0 } else { 8.0 }, rgba(col, if hov { 110 } else { 50 }));
            p.circle_stroke(c, if hov { 13.0 } else { 9.0 + 2.0 * pulse }, Stroke::new(2.0, col));
            if let Some(tip) = st.radar.route.nodes.last() {
                if let Some(lab) = net.label(tip, &map.nodes[*mi].id) {
                    let text = if *via_rwy { format!("RWY {}", lab) } else { lab.to_string() };
                    pill(&p, &mut placed, c + vec2(0.0, -20.0), &text, 11.5, INK, col, col, true);
                }
            }
        }
        if let Some(hn) = hover_node {
            if !adj.iter().any(|(a, _)| *a == hn) {
                let c = xf.w2s(map.nodes[hn].pos);
                p.circle_stroke(c, 10.0, Stroke::new(1.5, Color32::from_rgba_unmultiplied(255, 255, 255, 180)));
            }
        }
        // hold-short placing: highlight route nodes
        if st.radar.route.placing_hold {
            for id in rt_nodes.iter().skip(1) {
                if let Some(q) = net.pos.get(id) {
                    p.circle_stroke(xf.w2s(*q), 11.0, Stroke::new(2.0, Color32::from_rgb(255, 214, 40)));
                }
            }
        }
    }

    // ---- aircraft
    let sel_id = st.selected_ac_id;
    let mut order: Vec<&crate::sim::AircraftSnapshot> = snap.aircraft.iter().collect();
    order.sort_by_key(|a| Some(a.id) == sel_id);
    let mut click_hits: Vec<(f32, u32)> = Vec::new();
    let click_pos = if resp.clicked() { resp.interact_pointer_pos() } else { None };
    let mut blocks: Vec<(Pos2, &crate::sim::AircraftSnapshot, &Aircraft)> = Vec::new();
    for sa in &order {
        let Some(a) = ops::find_ac(sim, sa.id) else { continue };
        let c = xf.w2s([a.pos[0], a.pos[2]]);
        if !rect.expand(40.0).contains(c) {
            continue;
        }
        let airborne = ops::is_airborne(a.phase);
        let status = ops::status_of(a);
        let emg = a.emergency != EmergencyKind::None;
        let is_sel = Some(a.id) == sel_id;
        let base = if emg {
            Color32::from_rgb(255, 90, 80)
        } else if is_sel {
            Color32::WHITE
        } else if a.is_cargo {
            PURPLE
        } else if airborne {
            Color32::from_rgb(130, 220, 255)
        } else {
            Color32::from_rgb(120, 235, 160)
        };
        let len_m = a.aircraft_type.length_m();
        let half = (len_m * z * 0.5).clamp(6.5, 90.0);
        // velocity vector
        let hr = a.heading_deg.to_radians();
        let dirv = vec2(hr.sin(), -hr.cos());
        let speed_mps = a.speed_kts * 0.5144;
        let look = if airborne { 45.0 } else { 25.0 };
        if speed_mps > 2.0 {
            p.line_segment([c + dirv * half, c + dirv * (half + speed_mps * look * z).max(0.0).min(260.0)], Stroke::new(1.2, rgba(base, 160)));
        }
        // alert halo
        if status.waiting {
            let pulse = 0.5 + 0.5 * (time * 4.0 + a.id as f32).sin();
            p.circle_stroke(c, half + 7.0 + 2.0 * pulse, Stroke::new(2.0, rgba(status.sev.color(), (170.0 + 70.0 * pulse) as u8)));
        }
        if is_sel {
            p.circle_stroke(c, half + 12.0, Stroke::new(1.2, Color32::from_rgba_unmultiplied(255, 255, 255, 150)));
            let r = half + 12.0;
            for k in 0..4 {
                let ang = k as f32 * std::f32::consts::FRAC_PI_2;
                let d = vec2(ang.cos(), ang.sin());
                p.line_segment([c + d * (r - 4.0), c + d * (r + 5.0)], Stroke::new(1.5, Color32::WHITE));
            }
        }
        // body: simple chevron far out, silhouette when large enough
        p.add(Shape::convex_polygon(plane_poly(c, hr, half), base, Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 0, 0, 200))));
        if let Some(cp) = click_pos {
            click_hits.push((cp.distance(c), a.id));
        }
        blocks.push((c, sa, a));
    }
    // reserve data-block space for selected + waiting aircraft first
    blocks.sort_by_key(|(_, sa, a)| {
        let s = ops::status_of(a);
        (Some(sa.id) != sel_id, !s.waiting)
    });
    let mut drawn_blocks = 0;
    for (c, sa, a) in &blocks {
        let is_sel = Some(a.id) == sel_id;
        let status = ops::status_of(a);
        let airborne = ops::is_airborne(a.phase);
        let important = is_sel || status.waiting || a.emergency != EmergencyKind::None;
        if !st.radar.show_blocks && !important {
            continue;
        }
        if z < st.radar.fit_zoom * 0.5 && !important {
            continue;
        }
        let col = if a.emergency != EmergencyKind::None { Color32::from_rgb(255, 150, 140) } else { Color32::from_rgb(210, 240, 225) };
        let l1 = format!("{}  {}", a.callsign, sa.aircraft_type);
        let l2 = if airborne {
            format!("{:03} {:>3}kt", (sa.y_ft / 100).max(0), sa.speed_kts)
        } else if status.waiting || status.sev == Sev::Info {
            status.short.clone()
        } else {
            format!("{} {:>2}kt", status.short, sa.speed_kts)
        };
        let g1 = p.layout_no_wrap(l1, FontId::new(11.5, FontFamily::Monospace), col);
        let l2col = if status.waiting { status.sev.color() } else { Color32::from_rgb(160, 205, 190) };
        let g2 = p.layout_no_wrap(l2, FontId::new(11.0, FontFamily::Monospace), l2col);
        let size = vec2(g1.size().x.max(g2.size().x) + 10.0, g1.size().y + g2.size().y + 6.0);
        let half = (a.aircraft_type.length_m() * z * 0.5).clamp(6.5, 90.0);
        let off = half + 10.0;
        let cands = [vec2(off, -off - size.y), vec2(off, off), vec2(-off - size.x, -off - size.y), vec2(-off - size.x, off)];
        let mut chosen: Option<Rect> = None;
        for o in cands {
            let r = Rect::from_min_size(*c + o, size);
            if placed.take(r.expand(1.0)) {
                chosen = Some(r);
                break;
            }
        }
        if chosen.is_none() && important {
            let r = Rect::from_min_size(*c + cands[0], size);
            placed.0.push(r);
            chosen = Some(r);
        }
        let Some(r) = chosen else { continue };
        let edge = if is_sel { Color32::WHITE } else if status.waiting { status.sev.color() } else { Color32::from_rgba_unmultiplied(120, 170, 160, 120) };
        // leader
        let anchor = Pos2::new(if r.center().x > c.x { r.left() } else { r.right() }, if r.center().y > c.y { r.top() } else { r.bottom() });
        p.line_segment([*c, anchor], Stroke::new(1.0, rgba(edge, 140)));
        p.rect_filled(r, CornerRadius::same(2), Color32::from_rgba_unmultiplied(6, 12, 20, 225));
        p.rect_stroke(r, CornerRadius::same(2), Stroke::new(if is_sel || status.waiting { 1.3 } else { 1.0 }, edge), StrokeKind::Inside);
        p.galley(r.min + vec2(5.0, 2.5), g1.clone(), col);
        p.galley(r.min + vec2(5.0, 2.5 + g1.size().y), g2, l2col);
        drawn_blocks += 1;
    }
    let _ = drawn_blocks;

    // ---- click handling (after drawing so hit-lists are filled)
    let mut want_commit: Option<Vec<String>> = None;
    let mut sel_change: Option<u32> = None;
    if route_on {
        if resp.clicked() {
            if let Some(hn) = hover_node {
                let hid = map.nodes[hn].id.clone();
                if st.radar.route.placing_hold {
                    if st.radar.route.nodes.iter().skip(1).any(|n| *n == hid) {
                        st.radar.route.hold_short = Some(hid);
                        st.radar.route.placing_hold = false;
                    }
                } else if adj.iter().any(|(a, _)| *a == hn) {
                    want_commit = Some(vec![hid]);
                } else if preview_path.len() >= 2 {
                    want_commit = Some(preview_path[1..].to_vec());
                }
            } else if let Some((_, id)) = click_hits.iter().filter(|(d, _)| *d < 22.0).min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal)) {
                sel_change = Some(*id);
            }
        }
        if resp.secondary_clicked() {
            undo_route(&mut st.radar.route);
        }
        if ui.input(|i| i.key_pressed(egui::Key::Backspace)) && !ui.ctx().egui_wants_keyboard_input() {
            undo_route(&mut st.radar.route);
        }
    } else if let Some((_, id)) = click_hits.iter().filter(|(d, _)| *d < 24.0).min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal)) {
        sel_change = Some(*id);
    }
    if let Some(nodes) = want_commit {
        let rt = &mut st.radar.route;
        for n in nodes {
            // never revisit the node we just came from (no U-turns) and never loop through the same node twice
            if rt.nodes.contains(&n) {
                if let Some(pos) = rt.nodes.iter().position(|x| *x == n) {
                    rt.nodes.truncate(pos + 1);
                }
            } else {
                rt.nodes.push(n);
            }
        }
        st.radar.preview = None;
    }
    if let Some(id) = sel_change {
        st.selected_ac_id = Some(id);
    }
    if route_on && hover_node.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    } else if resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    } else if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    }

    // hover tooltip for nodes in route mode
    if route_on {
        if let Some(hn) = hover_node {
            let n = &map.nodes[hn];
            let labs: Vec<String> = {
                let mut v: Vec<String> = net.neighbors(&n.id).iter().map(|(_, l)| l.clone()).collect();
                v.sort();
                v.dedup();
                v
            };
            let mut txt = format!("{}  ({})", n.id, labs.join(", "));
            if let Some(r) = net.hold_short.get(&n.id) {
                txt.push_str(&format!("  hold-short for runway {}", r));
            }
            if let Some(h) = hover {
                let g = p.layout_no_wrap(txt, FontId::new(12.0, FontFamily::Monospace), TEXT);
                let r = Rect::from_min_size(h + vec2(16.0, 16.0), g.size() + vec2(12.0, 6.0));
                p.rect_filled(r, CornerRadius::same(2), Color32::from_rgba_unmultiplied(6, 10, 17, 240));
                p.rect_stroke(r, CornerRadius::same(2), Stroke::new(1.0, AMBER), StrokeKind::Inside);
                p.galley(r.min + vec2(6.0, 3.0), g, TEXT);
            }
        }
    }

    // ---- overlay widgets
    overlay(ui, rect, &p, st, sim, &xf, route_on, hover_node.is_some());
    st.radar.map = Some(map);
}

fn undo_route(rt: &mut RouteDraft) {
    if rt.nodes.len() > 1 {
        let removed = rt.nodes.pop();
        if rt.hold_short.is_some() && rt.hold_short == removed {
            rt.hold_short = None;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn overlay(ui: &mut Ui, rect: Rect, p: &Painter, st: &mut DesktopUiState, sim: &Simulation, xf: &Xf, route_on: bool, _hovering_node: bool) {
    // border
    p.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 40)), StrokeKind::Inside);

    // toolbar (top-left)
    let tb = Rect::from_min_size(rect.min + vec2(10.0, 10.0), vec2(330.0, 66.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(tb), |ui| {
        ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
        ui.horizontal(|ui| {
            if icon_button(ui, Icon::Plus, "Zoom in  (mouse wheel)", false).clicked() {
                zoom_about_centre(&mut st.radar, 1.5);
            }
            if icon_button(ui, Icon::Minus, "Zoom out  (mouse wheel)", false).clicked() {
                zoom_about_centre(&mut st.radar, 1.0 / 1.5);
            }
            ui.add_space(4.0);
            if icon_button(ui, Icon::Fit, "Fit the airfield", false).clicked() {
                st.radar.focus_request = Some(FocusKind::Fit);
            }
            if icon_button(ui, Icon::Tower, "Centre on the tower", false).clicked() {
                st.radar.focus_request = Some(FocusKind::Tower);
            }
            if icon_button(ui, Icon::Locate, "Centre on the selected aircraft", false).clicked() {
                st.radar.focus_request = Some(FocusKind::Selected);
            }
            if icon_button(ui, Icon::Plane, "Show all traffic (wide)", false).clicked() {
                st.radar.focus_request = Some(FocusKind::AllTraffic);
            }
        });
        ui.horizontal(|ui| {
            for (flag, label, tip) in [
                (&mut st.radar.show_twy, "TWY", "Taxiway names"),
                (&mut st.radar.show_gates, "GATES", "Gates and stands"),
                (&mut st.radar.show_rings, "RINGS", "Range rings and sweep"),
                (&mut st.radar.show_blocks, "TAGS", "Data blocks"),
            ] {
                let on = *flag;
                let r = ui.add(egui::Button::new(RichText::new(label).size(11.0).strong().color(if on { INK } else { TEXT_DIM })).fill(if on { AMBER } else { Color32::from_rgba_unmultiplied(255, 255, 255, 14) }).min_size(vec2(0.0, 22.0))).on_hover_text(tip);
                if r.clicked() {
                    *flag = !*flag;
                }
            }
        });
    });

    // north arrow + zoom readout (top-right)
    {
        let c = pos2(rect.right() - 28.0, rect.top() + 30.0);
        p.circle_stroke(c, 16.0, Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 70)));
        p.add(Shape::convex_polygon(vec![c + vec2(0.0, -13.0), c + vec2(4.5, 3.0), c + vec2(-4.5, 3.0)], AMBER, Stroke::NONE));
        p.text(c + vec2(0.0, 9.0), Align2::CENTER_CENTER, "N", FontId::new(10.0, FontFamily::Monospace), TEXT_DIM);
        let zr = st.radar.zoom / st.radar.fit_zoom.max(1e-6);
        p.text(pos2(rect.right() - 54.0, rect.top() + 30.0), Align2::RIGHT_CENTER, format!("x{:.1}", zr), FontId::new(13.0, FontFamily::Monospace), TEXT);
    }

    // scale bar (bottom-left)
    {
        let target = 130.0 / xf.z;
        let len_m = nice_length(target);
        let px = len_m * xf.z;
        let y = rect.bottom() - 28.0;
        let x0 = rect.left() + 16.0;
        let col = Color32::from_rgba_unmultiplied(230, 238, 250, 220);
        p.line_segment([pos2(x0, y), pos2(x0 + px, y)], Stroke::new(2.0, col));
        p.line_segment([pos2(x0, y - 5.0), pos2(x0, y + 5.0)], Stroke::new(2.0, col));
        p.line_segment([pos2(x0 + px, y - 5.0), pos2(x0 + px, y + 5.0)], Stroke::new(2.0, col));
        p.line_segment([pos2(x0 + px * 0.5, y - 3.0), pos2(x0 + px * 0.5, y + 3.0)], Stroke::new(1.0, col));
        p.text(pos2(x0, y - 9.0), Align2::LEFT_BOTTOM, fmt_dist(len_m), FontId::new(12.0, FontFamily::Monospace), col);
    }

    // hint line (bottom-centre)
    {
        let hint = if route_on {
            "Click a highlighted taxiway node to extend the route  |  click any far node for the shortest connection  |  right-click or Backspace: undo  |  wheel: zoom  |  drag: pan"
        } else {
            "Wheel: zoom at cursor   |   Drag: pan   |   Click an aircraft to select it"
        };
        p.text(pos2(rect.center().x, rect.bottom() - 10.0), Align2::CENTER_BOTTOM, hint, FontId::new(11.5, FontFamily::Proportional), Color32::from_rgba_unmultiplied(190, 205, 225, 150));
    }

    // legend (bottom-right)
    {
        let items: [(&str, Color32); 5] = [
            ("ARRIVAL", Color32::from_rgb(130, 220, 255)),
            ("GROUND", Color32::from_rgb(120, 235, 160)),
            ("CARGO", PURPLE),
            ("WAITING", AMBER),
            ("EMERGENCY", Color32::from_rgb(255, 90, 80)),
        ];
        let mut x = rect.right() - 12.0;
        let y = rect.bottom() - 30.0;
        for (label, col) in items.iter().rev() {
            let g = p.layout_no_wrap(label.to_string(), FontId::new(10.5, FontFamily::Monospace), TEXT_DIM);
            x -= g.size().x;
            p.galley(pos2(x, y - g.size().y * 0.5), g, TEXT_DIM);
            x -= 10.0;
            p.circle_filled(pos2(x, y), 3.5, *col);
            x -= 14.0;
        }
    }
    let _ = sim;
}

fn zoom_about_centre(rs: &mut RadarState, f: f32) {
    rs.zoom = (rs.zoom * f).clamp((rs.fit_zoom * 0.08).max(0.004), 6.0);
}

// ------------------------------------------------------------------ side panel
fn side_panel(ui: &mut Ui, sim: &Simulation, st: &mut DesktopUiState, snap: &UiSnapshot) {
    egui::ScrollArea::vertical().id_salt("radar_side").auto_shrink([false, false]).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let sel_id = st.selected_ac_id;
        let a = sel_id.and_then(|id| ops::find_ac(sim, id));
        let sa = sel_id.and_then(|id| snap.aircraft.iter().find(|x| x.id == id));
        if let (Some(a), Some(sa)) = (a, sa) {
            if st.radar.route.active && st.radar.route.ac_id == Some(a.id) {
                // the builder goes first so Issue / Undo stay visible without scrolling
                route_card(ui, sim, st, a);
                ui.add_space(8.0);
            }
            aircraft_card(ui, sim, st, a, sa);
            ui.add_space(8.0);
            more_commands(ui, sim, st, snap, a);
        } else {
            muted(ui, "No aircraft selected. Click one on the scope or in the traffic list.");
        }
        ui.add_space(10.0);
        traffic_list(ui, sim, st, snap);
    });
}

pub fn aircraft_card(ui: &mut Ui, sim: &Simulation, st: &mut DesktopUiState, a: &Aircraft, sa: &crate::sim::AircraftSnapshot) {
    let status = ops::status_of(a);
    let rail = if a.emergency != EmergencyKind::None { RED } else { status.sev.color() };
    let fr = theme::rail_frame(rail, 10).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(&a.radio_callsign).color(Color32::WHITE).strong().size(20.0));
            ui.label(RichText::new(&sa.aircraft_type).color(TEXT_DIM).monospace().size(13.0));
        });
        // the phase chip sits on the airline line so a long callsign never runs under it in a narrow panel
        ui.horizontal(|ui| {
            ui.label(RichText::new(&sa.airline_name).color(TEXT_MUTE).size(12.5));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                chip(ui, &ops::phase_name(a.phase).to_uppercase(), if ops::is_airborne(a.phase) { CYAN } else { GREEN });
            });
        });
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            let ap = sim.current_airport();
            let rwy = &ap.runways[a.assigned_runway % ap.runways.len()];
            chip(ui, &format!("RWY {}", if a.runway_dir_b { rwy.designator_b } else { rwy.designator_a }), CYAN);
            if !a.assigned_gate_id.is_empty() {
                chip(ui, &format!("GATE {}", TaxiNet::gate_name(&a.assigned_gate_id)), GREEN);
            }
            chip(ui, &format!("SQK {:04}", sa.squawk), TEXT_DIM);
            if !a.current_taxiway.is_empty() && !ops::is_airborne(a.phase) {
                chip(ui, &format!("TWY {}", a.current_taxiway), AMBER_SOFT);
            }
            if a.emergency != EmergencyKind::None {
                chip(ui, &format!("{:?}", a.emergency).to_uppercase(), RED);
            }
        });
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            for (k, v) in [("ALT", format!("{} ft", sa.y_ft)), ("SPD", format!("{} kt", sa.speed_kts)), ("HDG", format!("{:03}", sa.heading_deg))] {
                ui.label(RichText::new(k).color(TEXT_MUTE).size(11.0));
                ui.label(RichText::new(v).color(TEXT).monospace().size(13.0));
                ui.add_space(6.0);
            }
        });
        if !status.long.is_empty() {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                paint_icon(ui.painter(), r.center(), 7.0, Icon::Warn, status.sev.color());
                ui.label(RichText::new(format!("{} {}", a.radio_callsign.split(' ').next().unwrap_or(""), status.long)).color(status.sev.color()).size(13.0));
            });
        }
        ui.add_space(6.0);
        let actions = ops::actions_for(sim, a);
        if actions.is_empty() {
            muted(ui, "No clearance needed right now.");
        } else {
            ui.horizontal_wrapped(|ui| {
                for ac in actions {
                    let r = ui.add_enabled(ac.enabled, button(ac.label.clone(), ac.kind)).on_hover_text(&ac.tip);
                    if r.clicked() {
                        super::run_act(st, ac.act);
                    }
                }
            });
        }
        ui.horizontal(|ui| {
            if sim.tower.tracking_ac == Some(a.id) {
                if btn(ui, "Stop tracking", Kind::Ghost).clicked() {
                    st.requests.push(super::UiReq::StopTracking);
                }
            } else if btn(ui, "Track in 3D", Kind::Ghost).clicked() {
                st.requests.push(super::UiReq::Track(a.id));
            }
        });
    });
    theme::paint_rail(ui, fr.response.rect, rail);
}

fn route_card(ui: &mut Ui, sim: &Simulation, st: &mut DesktopUiState, a: &Aircraft) {
    let net = &sim.taxinet;
    let diff = sim.state.difficulty;
    let dest = route_destination(sim, a);
    let arrival = matches!(a.phase, FlightPhase::TaxiToGate | FlightPhase::LandingRollout);
    let rt_nodes = st.radar.route.nodes.clone();
    let hold = st.radar.route.hold_short.clone();
    let reaches = dest.as_ref().map(|(d, _)| rt_nodes.last() == Some(d)).unwrap_or(false);
    let (prefix, suffix) = match (&dest, arrival, reaches) {
        (Some((_, l)), true, true) => (String::new(), format!(", to {}", l.to_lowercase().replace("gate ", "gate "))),
        (Some((_, _)), false, true) => {
            let ap = sim.current_airport();
            let rw = &ap.runways[a.assigned_runway % ap.runways.len()];
            (format!("Runway {}, ", rw.designator_a), String::new())
        }
        _ => (String::new(), String::new()),
    };
    let text = ops::readout(net, &rt_nodes, hold.as_deref(), &prefix, &suffix);
    let len_m = ops::route_length(net, &rt_nodes);

    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            section_label(ui, "Taxi route builder");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button(ui, Icon::Close, "Close the route builder", false).clicked() {
                    st.radar.route = RouteDraft::default();
                }
            });
        });
        if st.radar.route.ac_id != Some(a.id) {
            return;
        }
        if let Some((_, label)) = &dest {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                paint_icon(ui.painter(), r.center(), 6.0, if arrival { Icon::Gate } else { Icon::Runway }, GREEN);
                ui.label(RichText::new(format!("Destination: {}", label)).color(GREEN).strong().size(13.5));
            });
        }
        ui.add_space(4.0);
        // phraseology readout
        egui::Frame::NONE
            .fill(Color32::from_rgba_unmultiplied(0, 0, 0, 120))
            .stroke(Stroke::new(1.0, rgba(AMBER, 90)))
            .corner_radius(CornerRadius::same(2))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(text.clone()).color(AMBER_SOFT).monospace().size(13.5));
            });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            chip(ui, &format!("{} nodes", rt_nodes.len().saturating_sub(1)), TEXT_DIM);
            chip(ui, &fmt_dist(len_m), TEXT_DIM);
            if reaches {
                chip(ui, "REACHES DESTINATION", GREEN);
            } else if rt_nodes.len() >= 2 {
                chip(ui, "STOPS SHORT", AMBER);
            }
        });
        if rt_nodes.len() >= 2 && !reaches {
            muted(ui, "The aircraft will stop at the end of this route and request further taxi instructions.");
        } else if rt_nodes.len() < 2 {
            muted(ui, "Click a highlighted node on the scope next to the aircraft to start.");
        }
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            let can = rt_nodes.len() >= 2;
            if btn_on(ui, can, "Issue taxi route", Kind::Go).on_hover_text("Send this route to the pilot").clicked() {
                st.cmd_queue.push(AtcCommand::TaxiRoute { aircraft_id: a.id, nodes: rt_nodes.clone(), hold_short: hold.clone() });
                st.radar.route = RouteDraft::default();
            }
            if btn_on(ui, rt_nodes.len() > 1, "Undo", Kind::Ghost).on_hover_text("Remove the last node (right-click / Backspace)").clicked() {
                undo_route(&mut st.radar.route);
            }
            if btn_on(ui, rt_nodes.len() > 1, "Clear", Kind::Ghost).clicked() {
                st.radar.route.nodes.truncate(1);
                st.radar.route.hold_short = None;
            }
        });
        ui.horizontal_wrapped(|ui| {
            let hs_on = diff.hold_short_required();
            let placing = st.radar.route.placing_hold;
            let label = if st.radar.route.hold_short.is_some() { "Hold-short: change" } else { "Add hold-short" };
            let r = ui.add_enabled(hs_on && rt_nodes.len() >= 2, button(if placing { "Click a route node..." } else { label }, if placing { Kind::Primary } else { Kind::Info }));
            let r = if hs_on { r.on_hover_text("Pick a node on the route where the aircraft must stop and wait for 'continue taxi'") } else { r.on_disabled_hover_text("Hold-short points are only honoured from Senior Controller difficulty upwards") };
            if r.clicked() {
                st.radar.route.placing_hold = !placing;
            }
            if st.radar.route.hold_short.is_some() && btn(ui, "Remove hold", Kind::Ghost).clicked() {
                st.radar.route.hold_short = None;
            }
            if diff.auto_taxi() {
                let label = if arrival { "Auto route to gate" } else { "Auto route to runway" };
                if btn(ui, label, Kind::Ghost).on_hover_text("Let ground control pick the shortest route (Trainee / Controller difficulty)").clicked() {
                    let cmd = if arrival {
                        AtcCommand::TaxiToGate { aircraft_id: a.id }
                    } else {
                        AtcCommand::TaxiToRunway { aircraft_id: a.id, runway_idx: a.assigned_runway }
                    };
                    st.cmd_queue.push(cmd);
                    st.radar.route = RouteDraft::default();
                }
            }
        });
        if !diff.hold_short_required() {
            muted(ui, "Hold-short points unlock at Senior Controller difficulty.");
        }
    });
}

fn more_commands(ui: &mut Ui, sim: &Simulation, st: &mut DesktopUiState, snap: &UiSnapshot, a: &Aircraft) {
    let _ = sim;
    egui::CollapsingHeader::new(RichText::new("ALL COMMANDS").color(TEXT_DIM).size(11.5).strong()).default_open(false).show(ui, |ui| {
        // the runway picker starts on the selected aircraft's runway (so "Clear to land" there means its own runway)
        let sync = egui::Id::unique("rwy_cmd_sync");
        if ui.ctx().data(|d| d.get_temp::<u32>(sync)) != Some(a.id) {
            ui.ctx().data_mut(|d| d.insert_temp(sync, a.id));
            st.selected_rwy_idx = a.assigned_runway;
        }
        ui.horizontal(|ui| {
            let rw_label = snap.runways.get(st.selected_rwy_idx).map(|(_, n, ..)| n.clone()).unwrap_or_else(|| "RWY".to_string());
            egui::ComboBox::from_id_salt("rwy_cmd_combo").selected_text(format!("RWY {rw_label}")).show_ui(ui, |ui| {
                for (idx, name, ..) in &snap.runways {
                    ui.selectable_value(&mut st.selected_rwy_idx, *idx, format!("RWY {name}"));
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            let id = a.id;
            let ri = st.selected_rwy_idx;
            let mut q = |ui: &mut Ui, label: &str, kind: Kind, c: AtcCommand| {
                if btn(ui, label, kind).clicked() {
                    st.cmd_queue.push(c);
                }
            };
            q(ui, "Clear to land", Kind::Ghost, AtcCommand::ClearLand { aircraft_id: id, runway_idx: Some(ri) });
            q(ui, "Cleared for takeoff", Kind::Ghost, AtcCommand::ClearTakeoff { aircraft_id: id });
            q(ui, "Line up and wait", Kind::Ghost, AtcCommand::LineUpAndWait { aircraft_id: id });
            q(ui, "Hold short", Kind::Ghost, AtcCommand::HoldShort { aircraft_id: id });
            q(ui, "De-ice", Kind::Ghost, AtcCommand::SendToDeIce { aircraft_id: id });
            q(ui, "Go around", Kind::Ghost, AtcCommand::GoAround { aircraft_id: id });
            q(ui, "Reduce speed", Kind::Ghost, AtcCommand::SpeedControl { aircraft_id: id, slow: true });
            q(ui, "Cancel speed", Kind::Ghost, AtcCommand::SpeedControl { aircraft_id: id, slow: false });
            q(ui, "360", Kind::Ghost, AtcCommand::Orbit { aircraft_id: id });
            q(ui, "Priority", Kind::Danger, AtcCommand::GrantEmergencyPriority { aircraft_id: id });
            q(ui, "Fire brigade", Kind::Danger, AtcCommand::DispatchArff { aircraft_id: Some(id) });
            if snap.airport_icao == "EDDI" {
                q(ui, "Shoo park", Kind::Danger, AtcCommand::ShooRunwayPark {});
            }
        });
    });
}

fn traffic_list(ui: &mut Ui, sim: &Simulation, st: &mut DesktopUiState, snap: &UiSnapshot) {
    section_label(ui, "Traffic");
    ui.add_space(2.0);
    let mut rows: Vec<(&crate::sim::AircraftSnapshot, &Aircraft, ops::Status)> = snap
        .aircraft
        .iter()
        .filter_map(|s| ops::find_ac(sim, s.id).map(|a| (s, a, ops::status_of(a))))
        .collect();
    rows.sort_by(|x, y| y.2.waiting.cmp(&x.2.waiting).then(y.2.sev.cmp(&x.2.sev)));
    for (s, a, status) in rows {
        let selected = Some(a.id) == st.selected_ac_id;
        let h = 34.0;
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
        let hov = resp.hovered();
        ui.painter().rect_filled(rect, CornerRadius::same(2), Color32::from_rgba_unmultiplied(255, 255, 255, if selected { 26 } else if hov { 14 } else { 6 }));
        if selected {
            ui.painter().rect_stroke(rect, CornerRadius::same(2), Stroke::new(1.0, AMBER), StrokeKind::Inside);
        }
        let rail = if status.waiting { status.sev.color() } else { Color32::from_rgba_unmultiplied(120, 150, 170, 120) };
        ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(3.0, h)), 0.0, rail);
        ui.painter().text(rect.min + vec2(12.0, 10.0), Align2::LEFT_CENTER, &a.radio_callsign, FontId::new(13.5, FontFamily::Proportional), Color32::WHITE);
        ui.painter().text(rect.min + vec2(12.0, 25.0), Align2::LEFT_CENTER, format!("{}  {}", s.aircraft_type, ops::phase_name(a.phase)), FontId::new(11.5, FontFamily::Proportional), TEXT_MUTE);
        if status.waiting {
            let g = ui.painter().layout_no_wrap(status.short.clone(), FontId::new(11.0, FontFamily::Monospace), status.sev.color());
            let r = Rect::from_min_size(pos2(rect.right() - g.size().x - 16.0, rect.center().y - g.size().y * 0.5 - 2.0), g.size() + vec2(10.0, 4.0));
            ui.painter().rect_filled(r, CornerRadius::same(2), rgba(status.sev.color(), 30));
            ui.painter().rect_stroke(r, CornerRadius::same(2), Stroke::new(1.0, rgba(status.sev.color(), 130)), StrokeKind::Inside);
            ui.painter().galley(r.min + vec2(5.0, 2.0), g, status.sev.color());
        } else {
            ui.painter().text(pos2(rect.right() - 10.0, rect.center().y), Align2::RIGHT_CENTER, format!("{}kt", s.speed_kts), FontId::new(11.5, FontFamily::Monospace), TEXT_MUTE);
        }
        if resp.clicked() {
            st.selected_ac_id = Some(a.id);
        }
        ui.add_space(2.0);
    }
}

#[allow(dead_code)]
fn _unused(_: Act, _: Sev) {}
