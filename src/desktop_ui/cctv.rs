//! Security-camera (CCTV) viewer opened from the tower's SECURITY desk: a found-footage style full-screen feed with a
//! channel list. The 3D feed itself is rendered by the main renderer from `Simulation::tower.cctv_pose` (set here every
//! frame from `sim::cctv::pose`) and filtered by the CCTV post pass; this module draws the on-screen display on top
//! (channel name, blinking REC, timestamp, weather strip, channel list / thumbnail wall, NO SIGNAL notice) and handles
//! the number / arrow / F keys.

use crate::sim::aircraft::Aircraft;
use crate::sim::cctv::{self, CamKind, CctvCam};
use crate::sim::{Simulation, UiSnapshot};
use crate::state::story::WeatherType;
use egui::{pos2, vec2, Align2, Color32, CornerRadius, FontFamily, FontId, Id, LayerId, Order, Rect, Sense, Stroke, StrokeKind};

#[derive(Default)]
pub struct CctvUi {
    pub cams: Vec<CctvCam>,
    pub airport: String,
    /// selected channel
    pub sel: usize,
    /// 0 = channel list, 1 = thumbnail wall, 2 = clean full screen
    pub layout: u8,
    switch_t: f32,
    last_sel: usize,
    was_open: bool,
    /// egui ids of the renderer's live thumbnail textures (registered once at start-up by the desktop binary)
    pub thumb_ids: Vec<egui::TextureId>,
    /// which thumbnails have been rendered at least once (an unrendered texture is blank)
    pub thumb_ready: [bool; 16],
    thumb_cursor: usize,
    thumb_tick: u32,
}

/// Decide whether this frame should also render one camera into its thumbnail texture (thumbnail-wall layout only,
/// round-robin over the cameras that currently have a signal). Returns `(channel, pose, seed, indoor)` for the renderer.
pub fn next_thumb(st: &mut CctvUi, aircraft: &[Aircraft], t: f32) -> Option<(usize, ([f32; 3], [f32; 3], f32), f32, bool)> {
    let n = st.cams.len();
    if n == 0 || st.layout != 1 || st.thumb_ids.is_empty() {
        return None;
    }
    st.thumb_tick = st.thumb_tick.wrapping_add(1);
    let every: u32 = std::env::var("DFL_THUMB_EVERY").ok().and_then(|v| v.parse().ok()).unwrap_or(3).max(1);
    if st.thumb_tick % every != 0 {
        return None;
    }
    for _ in 0..n {
        let j = st.thumb_cursor % n;
        st.thumb_cursor = st.thumb_cursor.wrapping_add(1);
        if j < st.thumb_ids.len() {
            if let Some(p) = cctv::pose(&st.cams[j], aircraft, t) {
                st.thumb_ready[j] = true;
                return Some((j, p, hash2(j as u32, 7), st.cams[j].kind == CamKind::Interior));
            }
        }
    }
    None
}

fn kind_color(k: CamKind) -> Color32 {
    match k {
        CamKind::Entrance => Color32::from_rgb(255, 190, 64),
        CamKind::Interior => Color32::from_rgb(96, 214, 230),
        CamKind::Runway => Color32::from_rgb(110, 232, 130),
        CamKind::Apron => Color32::from_rgb(186, 150, 255),
        CamKind::Road => Color32::from_rgb(255, 140, 90),
        CamKind::Aircraft => Color32::from_rgb(255, 96, 96),
    }
}

fn hash2(a: u32, b: u32) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x & 0xffff) as f32 / 65535.0
}

fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

fn shadow_text(p: &egui::Painter, pos: egui::Pos2, anchor: Align2, text: &str, font: FontId, col: Color32) {
    p.text(pos + vec2(1.5, 1.5), anchor, text, font.clone(), Color32::from_black_alpha(190));
    p.text(pos, anchor, text, font, col);
}

fn weather_label(w: WeatherType) -> &'static str {
    match w {
        WeatherType::Clear => "CLEAR",
        WeatherType::Cloudy => "OVERCAST",
        WeatherType::Rain => "RAIN",
        WeatherType::Fog => "FOG",
        WeatherType::Snow => "SNOW",
        WeatherType::Thunderstorm => "THUNDERSTORM",
        WeatherType::WindShear => "WIND SHEAR",
    }
}

fn subject_line(cam: &CctvCam, aircraft: &[Aircraft]) -> Option<String> {
    cctv::subject(cam, aircraft).map(|a| format!("SUBJECT {}  {}  [{:?}]", a.callsign, a.aircraft_type.label(), a.phase))
}

/// Open the viewer on camera `idx` (debug / screenshots).
pub fn open_on(st: &mut CctvUi, idx: usize) {
    st.sel = idx;
}

pub fn draw(ctx: &egui::Context, sim: &mut Simulation, st: &mut super::DesktopUiState, snap: &UiSnapshot) {
    let ui = &mut st.cctv;
    if !sim.tower.cctv_open {
        sim.tower.cctv_pose = None;
        ui.was_open = false;
        return;
    }
    let ap = sim.current_airport();
    if ui.cams.is_empty() || ui.airport != ap.icao {
        ui.cams = cctv::build_cameras(ap);
        if std::env::var("DFL_DBG").is_ok() {
            for (i, c) in ui.cams.iter().enumerate() {
                eprintln!("cctv {:02} {} {} {:?}", i, c.id, c.name, c.mount);
            }
        }
        ui.airport = ap.icao.to_string();
        ui.sel = ui.sel.min(ui.cams.len().saturating_sub(1));
        ui.last_sel = ui.sel;
    }
    if ui.cams.is_empty() {
        sim.tower.cctv_open = false;
        return;
    }
    if !ui.was_open {
        ui.was_open = true;
        // screenshots (DFL_CCTV) skip the channel-change burst
        ui.switch_t = if std::env::var("DFL_CCTV").is_ok() { 0.0 } else { 0.35 };
        if let Some(l) = std::env::var("DFL_CCTV_LAYOUT").ok().and_then(|v| v.parse::<u8>().ok()) {
            ui.layout = l % 3;
        }
    }
    let n = ui.cams.len();
    let t = ctx.input(|i| i.time) as f32;
    let dt = ctx.input(|i| i.stable_dt).clamp(0.0, 0.1);

    // ---- keys
    let (keys, wants_text) = ctx.input(|i| {
        let mut pick: Option<usize> = None;
        for (k, idx) in [
            (egui::Key::Num1, 0usize),
            (egui::Key::Num2, 1),
            (egui::Key::Num3, 2),
            (egui::Key::Num4, 3),
            (egui::Key::Num5, 4),
            (egui::Key::Num6, 5),
            (egui::Key::Num7, 6),
            (egui::Key::Num8, 7),
            (egui::Key::Num9, 8),
            (egui::Key::Num0, 9),
        ] {
            if i.key_pressed(k) {
                pick = Some(idx);
            }
        }
        let next = i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::PageDown);
        let prev = i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::ArrowUp) || i.key_pressed(egui::Key::PageUp);
        let layout = i.key_pressed(egui::Key::F);
        ((pick, next, prev, layout), false)
    });
    let _ = wants_text;
    let (pick, next, prev, layout) = keys;
    if let Some(p) = pick {
        if p < n {
            ui.sel = p;
        }
    }
    if next {
        ui.sel = (ui.sel + 1) % n;
    }
    if prev {
        ui.sel = (ui.sel + n - 1) % n;
    }
    if layout {
        ui.layout = (ui.layout + 1) % 3;
    }

    // ---- channel list / thumbnail wall (also gives mouse selection)
    let screen = ctx.content_rect();
    let mut clicked: Option<usize> = None;
    if ui.layout < 2 {
        let tiles = ui.layout == 1;
        let width = if tiles { 330.0 } else { 330.0 };
        let top = 86.0;
        let area_h = (screen.height() - top - 70.0).max(200.0);
        egui::Area::new(Id::unique("cctv_channels"))
            .order(Order::Foreground)
            .fixed_pos(pos2(screen.right() - width - 22.0, screen.top() + top))
            .show(ctx, |u| {
                u.set_width(width);
                u.set_max_height(area_h);
                egui::Frame::NONE.fill(Color32::from_rgba_unmultiplied(2, 10, 8, 150)).stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(120, 255, 190, 70))).inner_margin(egui::Margin::same(8)).show(u, |u| {
                    u.set_width(width - 16.0);
                    egui::ScrollArea::vertical().max_height(area_h - 16.0).auto_shrink([false, true]).show(u, |u| {
                        if tiles {
                            let tw = (width - 16.0 - 8.0) / 2.0;
                            let th = tw * 0.58;
                            let mut i = 0;
                            while i < n {
                                u.horizontal(|u| {
                                    u.spacing_mut().item_spacing = vec2(8.0, 8.0);
                                    for j in i..(i + 2).min(n) {
                                        let (r, resp) = u.allocate_exact_size(vec2(tw, th), Sense::click());
                                        let cam = &ui.cams[j];
                                        let live = cctv::pose(cam, &sim.aircraft, t).is_some();
                                        let thumb = if live && ui.thumb_ready.get(j).copied().unwrap_or(false) { ui.thumb_ids.get(j).copied() } else { None };
                                        paint_tile(u.painter(), r, cam, j, live, j == ui.sel, t, resp.hovered(), thumb);
                                        if resp.clicked() {
                                            clicked = Some(j);
                                        }
                                    }
                                });
                                i += 2;
                            }
                        } else {
                            for j in 0..n {
                                let cam = &ui.cams[j];
                                let (r, resp) = u.allocate_exact_size(vec2(width - 32.0, 25.0), Sense::click());
                                let sel = j == ui.sel;
                                let p = u.painter();
                                if sel {
                                    p.rect_filled(r, CornerRadius::same(2), Color32::from_rgba_unmultiplied(80, 255, 160, 54));
                                    p.rect_filled(Rect::from_min_size(r.min, vec2(3.0, r.height())), CornerRadius::ZERO, Color32::from_rgb(120, 255, 180));
                                } else if resp.hovered() {
                                    p.rect_filled(r, CornerRadius::same(2), Color32::from_rgba_unmultiplied(255, 255, 255, 22));
                                }
                                let live = cctv::pose(cam, &sim.aircraft, t).is_some();
                                let col = if sel { Color32::from_rgb(200, 255, 220) } else { Color32::from_rgb(150, 200, 175) };
                                p.circle_filled(pos2(r.left() + 13.0, r.center().y), 4.0, if live { kind_color(cam.kind) } else { Color32::from_rgb(90, 90, 90) });
                                p.text(pos2(r.left() + 24.0, r.center().y), Align2::LEFT_CENTER, format!("{:02}", j + 1), mono(13.0), col);
                                let mut name = cam.name.clone();
                                if name.chars().count() > 31 {
                                    name = format!("{}...", name.chars().take(30).collect::<String>());
                                }
                                p.text(pos2(r.left() + 50.0, r.center().y), Align2::LEFT_CENTER, name, mono(12.0), col);
                                if !live {
                                    p.text(pos2(r.right() - 6.0, r.center().y), Align2::RIGHT_CENTER, "NO SIG", mono(10.0), Color32::from_rgb(240, 90, 80));
                                }
                                if resp.clicked() {
                                    clicked = Some(j);
                                }
                            }
                        }
                    });
                });
            });
    }
    if let Some(c) = clicked {
        ui.sel = c;
    }
    if ui.sel != ui.last_sel {
        ui.last_sel = ui.sel;
        ui.switch_t = 0.32;
    }
    ui.switch_t = (ui.switch_t - dt).max(0.0);

    // ---- pose of the selected feed -> renderer
    let cam = ui.cams[ui.sel].clone();
    let pose = cctv::pose(&cam, &sim.aircraft, t);
    sim.tower.cctv_pose = pose;
    sim.tower.cctv_seed = hash2(ui.sel as u32, 7);
    sim.tower.cctv_indoor = cam.kind == CamKind::Interior;
    let subject = subject_line(&cam, &sim.aircraft);

    // ---- on-screen display
    let p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::unique("cctv_osd")));
    let white = Color32::from_rgb(236, 255, 244);
    let m = 24.0;
    let r = screen.shrink(m);
    let br = Stroke::new(2.2, Color32::from_rgba_unmultiplied(235, 255, 240, 210));
    let l = 46.0;
    for (c, dx, dy) in [(r.left_top(), 1.0, 1.0), (r.right_top(), -1.0, 1.0), (r.left_bottom(), 1.0, -1.0), (r.right_bottom(), -1.0, -1.0)] {
        p.line_segment([c, c + vec2(dx * l, 0.0)], br);
        p.line_segment([c, c + vec2(0.0, dy * l)], br);
    }
    // crosshair ticks at the centre
    let cc = screen.center();
    let tk = Stroke::new(1.4, Color32::from_rgba_unmultiplied(235, 255, 240, 120));
    p.line_segment([cc + vec2(-14.0, 0.0), cc + vec2(-5.0, 0.0)], tk);
    p.line_segment([cc + vec2(5.0, 0.0), cc + vec2(14.0, 0.0)], tk);
    p.line_segment([cc + vec2(0.0, -14.0), cc + vec2(0.0, -5.0)], tk);
    p.line_segment([cc + vec2(0.0, 5.0), cc + vec2(0.0, 14.0)], tk);

    shadow_text(&p, pos2(r.left() + 14.0, r.top() + 12.0), Align2::LEFT_TOP, &format!("CAM {:02}", ui.sel + 1), mono(30.0), white);
    shadow_text(&p, pos2(r.left() + 16.0, r.top() + 48.0), Align2::LEFT_TOP, &cam.name, mono(15.0), Color32::from_rgb(190, 255, 215));
    let blink = (t * 1.6).fract() < 0.62;
    let rx = r.right() - 16.0;
    // the list panel sits under the REC line, so keep the timestamp above it
    shadow_text(&p, pos2(rx, r.top() + 12.0), Align2::RIGHT_TOP, "REC", mono(24.0), white);
    if blink {
        p.circle_filled(pos2(rx - 62.0, r.top() + 25.0), 8.0, Color32::from_rgb(235, 40, 36));
    }
    let hrs = snap.time_of_day_hours.rem_euclid(24.0);
    let (hh, mm) = (hrs.floor() as u32, ((hrs.fract()) * 60.0).floor() as u32);
    let ss = ((t * 1.0) as u32) % 60;
    shadow_text(&p, pos2(rx, r.top() + 44.0), Align2::RIGHT_TOP, &format!("{}  {:02}:{:02}:{:02}", snap.airport_icao, hh, mm, ss), mono(15.0), Color32::from_rgb(190, 255, 215));

    let wl = format!(
        "{} SECURITY NET   WX {}  WIND {:03}/{:02}KT  VIS {}M",
        snap.airport_icao,
        weather_label(snap.weather),
        snap.wind_dir_deg.rem_euclid(360),
        snap.wind_speed_kts,
        snap.visibility_m
    );
    shadow_text(&p, pos2(r.left() + 16.0, r.bottom() - 14.0), Align2::LEFT_BOTTOM, &wl, mono(13.0), Color32::from_rgb(190, 255, 215));
    if let Some(s) = &subject {
        shadow_text(&p, pos2(r.left() + 16.0, r.bottom() - 34.0), Align2::LEFT_BOTTOM, s, mono(14.0), Color32::from_rgb(255, 214, 140));
    }
    let hint = "[1-9] [<-/->] SELECT    [F] LAYOUT    [TAB/ESC] EXIT";
    shadow_text(&p, pos2(r.right() - 16.0, r.bottom() - 14.0), Align2::RIGHT_BOTTOM, hint, mono(13.0), Color32::from_rgb(190, 255, 215));

    if pose.is_none() {
        let a = if (t * 1.4).fract() < 0.7 { 255 } else { 90 };
        p.rect_filled(Rect::from_center_size(cc, vec2(420.0, 108.0)), CornerRadius::same(2), Color32::from_black_alpha(150));
        p.text(cc + vec2(0.0, -14.0), Align2::CENTER_CENTER, "NO SIGNAL", mono(52.0), Color32::from_rgba_unmultiplied(235, 255, 240, a));
        let why = match &cam.mount {
            cctv::CamMount::OnAircraft { want: cctv::AcPick::RunwayTraffic, .. } => "WAITING FOR RUNWAY TRAFFIC",
            cctv::CamMount::OnAircraft { .. } => "WAITING FOR AIRCRAFT TRAFFIC",
            _ => "CAMERA OFFLINE",
        };
        p.text(cc + vec2(0.0, 30.0), Align2::CENTER_CENTER, why, mono(16.0), Color32::from_rgb(190, 255, 215));
    }

    // channel-change static burst
    if ui.switch_t > 0.0 {
        let k = (ui.switch_t / 0.32).clamp(0.0, 1.0);
        let frame = (t * 30.0) as u32;
        p.rect_filled(screen, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(0, 8, 6, (150.0 * k) as u8));
        let rows = 38u32;
        for i in 0..rows {
            let y = screen.top() + screen.height() * (i as f32 / rows as f32);
            let hgt = screen.height() / rows as f32;
            let a = hash2(i, frame);
            if a > 0.45 {
                let w = screen.width() * (0.2 + 0.8 * hash2(i + 77, frame));
                let x0 = screen.left() + (screen.width() - w) * hash2(i + 5, frame + 3);
                let g = (120.0 + 130.0 * hash2(i, frame + 9)) as u8;
                p.rect_filled(Rect::from_min_size(pos2(x0, y), vec2(w, hgt * 0.8)), CornerRadius::ZERO, Color32::from_rgba_unmultiplied(g, 255, g, (110.0 * k) as u8));
            }
        }
        shadow_text(&p, cc, Align2::CENTER_CENTER, &format!("CH {:02}", ui.sel + 1), mono(46.0), Color32::from_rgba_unmultiplied(235, 255, 240, (255.0 * k) as u8));
    }
}

fn paint_tile(p: &egui::Painter, r: Rect, cam: &CctvCam, idx: usize, live: bool, sel: bool, t: f32, hover: bool, thumb: Option<egui::TextureId>) {
    let kc = kind_color(cam.kind);
    let base = if live { Color32::from_rgba_unmultiplied(kc.r() / 6, kc.g() / 6, kc.b() / 6, 235) } else { Color32::from_rgb(14, 14, 16) };
    p.rect_filled(r, CornerRadius::same(2), base);
    if let Some(id) = thumb {
        // live (round-robin refreshed) rendering of the camera, already through the CCTV post filter
        p.image(id, r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        let chip = |rr: Rect| p.rect_filled(rr, CornerRadius::same(2), Color32::from_black_alpha(140));
        chip(Rect::from_min_size(r.left_top() + vec2(3.0, 3.0), vec2(24.0, 18.0)));
        chip(Rect::from_min_max(pos2(r.left() + 3.0, r.bottom() - 30.0), pos2(r.right() - 3.0, r.bottom() - 3.0)));
    }
    // animated "feed" bars (placeholder until the first live frame arrives)
    let frame = (t * 10.0) as u32;
    let rows = if thumb.is_some() { 0 } else { 9 };
    for i in 0..rows {
        let y = r.top() + r.height() * (i as f32 / rows as f32);
        let a = hash2(idx as u32 * 31 + i, if live { frame / 3 } else { frame });
        let w = r.width() * (0.15 + 0.7 * a);
        let x0 = r.left() + (r.width() - w) * hash2(i + idx as u32, 11);
        let alpha = if live { 38.0 } else { 70.0 };
        let c = if live { kc } else { Color32::from_rgb(160, 160, 160) };
        p.rect_filled(Rect::from_min_size(pos2(x0, y + 2.0), vec2(w, r.height() / rows as f32 - 4.0)), CornerRadius::ZERO, Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha as u8));
    }
    let bc = if sel { Color32::from_rgb(130, 255, 190) } else if hover { Color32::from_rgb(200, 220, 210) } else { Color32::from_rgba_unmultiplied(120, 160, 140, 120) };
    p.rect_stroke(r, CornerRadius::same(2), Stroke::new(if sel { 2.0 } else { 1.0 }, bc), StrokeKind::Inside);
    p.text(r.left_top() + vec2(6.0, 4.0), Align2::LEFT_TOP, format!("{:02}", idx + 1), mono(15.0), Color32::from_rgb(235, 255, 240));
    p.text(r.left_bottom() + vec2(6.0, -4.0), Align2::LEFT_BOTTOM, cam.kind.label(), mono(10.0), kc);
    let mut name = cam.name.clone();
    if name.chars().count() > 22 {
        name = format!("{}..", name.chars().take(21).collect::<String>());
    }
    p.text(r.center_bottom() + vec2(0.0, -17.0), Align2::CENTER_BOTTOM, name, mono(9.5), Color32::from_rgb(200, 230, 214));
    if live {
        if (t * 1.2 + idx as f32 * 0.3).fract() < 0.6 {
            p.circle_filled(r.right_top() + vec2(-9.0, 9.0), 3.5, Color32::from_rgb(235, 50, 44));
        }
    } else {
        p.text(r.right_top() + vec2(-5.0, 4.0), Align2::RIGHT_TOP, "NO SIG", mono(9.0), Color32::from_rgb(240, 90, 80));
    }
}
