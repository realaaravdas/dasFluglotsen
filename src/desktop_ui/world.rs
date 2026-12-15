//! HUD for the world player: dot reticle and prompts, stamina / flashlight / buggy readouts, the elevator destination menu,
//! the handheld radio quick menu, the flight-information board, the relief ("who is covering for me") indicator and the
//! low-stamina vignette.  Drawn on top of the cab HUD (relief + elevator menu) and instead of it while away from the tower.
use super::ops;
use super::theme::*;
use crate::sim::player::{ItemKind, Level, PlayerLocation, RidePhase};
use crate::sim::{Simulation, UiSnapshot};
use egui::{pos2, vec2, Align2, Color32, CornerRadius, FontFamily, FontId, RichText, Stroke};

fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

fn fmt_mmss(s: f32) -> String {
    let s = s.max(0.0) as u32;
    format!("{:02}:{:02}", s / 60, s % 60)
}

pub fn draw(ctx: &egui::Context, sim: &mut Simulation, snap: &UiSnapshot) {
    let away = sim.player.is_away();
    let screen = ctx.content_rect();
    let center = screen.center();
    let time = ctx.input(|i| i.time) as f32;

    if away {
        draw_vignette(ctx, sim);
        draw_reticle(ctx, sim, center);
        if let Some(prompt) = snap.focused_prompt.clone() {
            draw_prompt(ctx, &prompt, center);
        }
        draw_status(ctx, sim, snap, time);
        draw_cheat_sheet(ctx, sim);
    }
    draw_relief(ctx, sim, time);
    if sim.player.ride.is_some() {
        draw_elevator(ctx, sim, time);
    }
    if away && sim.player.radio_open {
        draw_radio(ctx, sim);
    }
    if sim.player.fids_open.is_some() {
        draw_fids(ctx, sim);
    }
    if sim.player.fade > 0.003 {
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("world_fade")));
        p.rect_filled(screen, CornerRadius::ZERO, Color32::from_black_alpha((sim.player.fade.clamp(0.0, 1.0) * 255.0) as u8));
    }
}

// -----------------------------------------------------------------------------------------------------------------
fn draw_reticle(ctx: &egui::Context, sim: &Simulation, c: egui::Pos2) {
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("world_reticle")));
    let hot = sim.player.prompt.is_some();
    let col = if hot { Color32::from_rgba_unmultiplied(255, 214, 120, 235) } else { Color32::from_rgba_unmultiplied(255, 255, 255, 150) };
    p.circle_filled(c, if hot { 2.6 } else { 1.7 }, col);
    if hot {
        p.circle_stroke(c, 7.0, Stroke::new(1.1, alpha(col, 0.55)));
    }
}

fn draw_prompt(ctx: &egui::Context, prompt: &str, center: egui::Pos2) {
    let (key, rest) = match prompt.strip_prefix("[E]") {
        Some(r) => ("E", r.trim().to_string()),
        None => ("", prompt.to_string()),
    };
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("world_prompt")));
    let g = p.layout_no_wrap(rest, FontId::new(16.0, FontFamily::Proportional), Color32::WHITE);
    let kw = if key.is_empty() { 0.0 } else { 34.0 };
    let w = g.size().x + kw + 28.0;
    let r = egui::Rect::from_center_size(pos2(center.x, center.y + 52.0), vec2(w, 38.0));
    p.rect_filled(r, CornerRadius::same(3), Color32::from_rgba_unmultiplied(6, 10, 17, 214));
    p.rect_stroke(r, CornerRadius::same(3), Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 50)), egui::StrokeKind::Inside);
    let mut x = r.left() + 14.0;
    if !key.is_empty() {
        let kwid = keycap(&p, pos2(x + 12.0, r.center().y), key);
        x += kwid + 10.0;
    }
    p.galley(pos2(x, r.center().y - g.size().y * 0.5), g, Color32::WHITE);
}

fn draw_vignette(ctx: &egui::Context, sim: &Simulation) {
    let pw = &sim.player;
    let tired = (1.0 - pw.stamina).clamp(0.0, 1.0);
    let k = (0.10 + tired.powf(1.4) * 0.80 + if pw.exhausted { 0.15 } else { 0.0 } + (pw.blast * 0.3).min(0.3)).clamp(0.0, 1.0);
    let screen = ctx.content_rect();
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("world_vignette")));
    // desaturating grey wash + dark rim made of an outer rectangle ring
    if tired > 0.25 {
        p.rect_filled(screen, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(70, 76, 84, ((tired - 0.25) * 70.0) as u8));
    }
    let depth = 0.30 + 0.20 * k;
    let (w, h) = (screen.width(), screen.height());
    let inner = egui::Rect::from_min_max(pos2(screen.left() + w * depth, screen.top() + h * depth * 0.9), pos2(screen.right() - w * depth, screen.bottom() - h * depth * 0.9));
    let dark = Color32::from_rgba_unmultiplied(0, 0, 0, (k * 215.0) as u8);
    let clear = Color32::from_rgba_unmultiplied(0, 0, 0, 0);
    let mut mesh = egui::Mesh::default();
    let corners_o = [screen.left_top(), screen.right_top(), screen.right_bottom(), screen.left_bottom()];
    let corners_i = [inner.left_top(), inner.right_top(), inner.right_bottom(), inner.left_bottom()];
    for q in corners_o {
        mesh.colored_vertex(q, dark);
    }
    for q in corners_i {
        mesh.colored_vertex(q, clear);
    }
    for i in 0..4u32 {
        let j = (i + 1) % 4;
        mesh.add_triangle(i, j, 4 + i);
        mesh.add_triangle(j, 4 + j, 4 + i);
    }
    p.add(egui::Shape::mesh(mesh));
}

fn level_name(sim: &Simulation) -> &'static str {
    let pw = &sim.player;
    match pw.location {
        PlayerLocation::InBuggy => "Airside - electric buggy",
        PlayerLocation::Elevator => "Tower elevator",
        _ if pw.seated.is_some() => "Seated",
        _ if pw.indoors && pw.pos[1] > 2.0 => "Terminal concourse",
        _ if pw.indoors => "Terminal landside",
        _ => "Apron / airside",
    }
}

fn draw_status(ctx: &egui::Context, sim: &Simulation, snap: &UiSnapshot, time: f32) {
    let pw = &sim.player;
    let screen = ctx.content_rect();
    // location label under the menubar
    egui::Area::new(egui::Id::new("world_loc"))
        .anchor(Align2::LEFT_TOP, vec2(16.0, 48.0))
        .order(egui::Order::Middle)
        .interactable(false)
        .show(ctx, |ui| {
            glass_frame().inner_margin(egui::Margin::symmetric(12, 7)).show(ui, |ui| {
                ui.label(RichText::new(tracked(pw.location.label())).color(AMBER).strong().size(11.0));
                ui.label(RichText::new(level_name(sim)).color(Color32::WHITE).size(13.5));
                let waiting = sim.aircraft.iter().filter(|a| ops::status_of(a).waiting).count();
                if waiting > 0 {
                    ui.label(RichText::new(format!("{waiting} aircraft waiting for the tower")).color(if sim.relief.active { TEXT_DIM } else { AMBER_SOFT }).size(11.5));
                }
            });
        });
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("world_bars")));
    // stamina bar (only when it matters)
    if pw.location == PlayerLocation::OnFoot && (pw.stamina < 0.985 || pw.sprinting) {
        let w = 190.0;
        let r = egui::Rect::from_center_size(pos2(screen.center().x, screen.bottom() - 34.0), vec2(w, 7.0));
        p.rect_filled(r.expand(2.0), CornerRadius::same(4), Color32::from_black_alpha(150));
        let col = if pw.exhausted { RED } else if pw.stamina < 0.3 { AMBER } else { Color32::from_rgb(210, 220, 235) };
        let fill = egui::Rect::from_min_size(r.min, vec2(w * pw.stamina.clamp(0.0, 1.0), r.height()));
        p.rect_filled(fill, CornerRadius::same(3), alpha(col, 0.9));
        p.text(pos2(r.center().x, r.top() - 9.0), Align2::CENTER_CENTER, if pw.exhausted { "OUT OF BREATH" } else { "STAMINA" }, FontId::new(10.0, FontFamily::Proportional), alpha(col, 0.8));
    }
    // buggy speed
    if pw.location == PlayerLocation::InBuggy {
        let kmh = pw.last_speed_kmh;
        let r = egui::Rect::from_center_size(pos2(screen.center().x, screen.bottom() - 58.0), vec2(170.0, 54.0));
        p.rect_filled(r, CornerRadius::same(6), Color32::from_rgba_unmultiplied(6, 10, 17, 205));
        p.rect_stroke(r, CornerRadius::same(6), Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 40)), egui::StrokeKind::Inside);
        p.text(pos2(r.center().x - 12.0, r.center().y - 2.0), Align2::CENTER_CENTER, format!("{:.0}", kmh.abs()), FontId::new(30.0, FontFamily::Monospace), Color32::WHITE);
        p.text(pos2(r.right() - 26.0, r.center().y + 6.0), Align2::CENTER_CENTER, "km/h", FontId::new(11.0, FontFamily::Proportional), TEXT_DIM);
        let on_road = kmh.abs() > 26.0;
        p.text(
            pos2(r.center().x, r.top() - 11.0),
            Align2::CENTER_CENTER,
            if on_road { "service road" } else { "taxiway limit 25 km/h" },
            FontId::new(10.5, FontFamily::Proportional),
            if on_road { CYAN } else { TEXT_MUTE },
        );
    }
    // gear: flashlight and radio
    let mut y = screen.bottom() - 30.0;
    let x = screen.right() - 18.0;
    if pw.has(ItemKind::Radio) {
        let txt = if pw.radio_open { "RADIO  [R] close" } else { "RADIO  [R]" };
        p.text(pos2(x, y), Align2::RIGHT_CENTER, txt, FontId::new(12.5, FontFamily::Proportional), if pw.radio_open { AMBER } else { TEXT_DIM });
        y -= 20.0;
    }
    if pw.has(ItemKind::Flashlight) {
        let on = pw.flash_on && pw.battery > 0.0;
        let bat = (pw.battery * 100.0).round();
        let col = if on { AMBER_SOFT } else { TEXT_DIM };
        let low = pw.battery < 0.2 && on && (time * 3.0).sin() > 0.0;
        p.text(
            pos2(x, y),
            Align2::RIGHT_CENTER,
            format!("FLASHLIGHT [F] {}  {bat:.0}%", if on { "ON" } else { "off" }),
            FontId::new(12.5, FontFamily::Proportional),
            if low { RED } else { col },
        );
    }
    let _ = snap;
}

fn draw_cheat_sheet(ctx: &egui::Context, sim: &Simulation) {
    let pw = &sim.player;
    let lines: &[&str] = match pw.location {
        PlayerLocation::InBuggy => &["W / S  throttle, reverse", "A / D  steer", "Space  brake", "E  get out", "F  flashlight", "R  handheld radio"],
        PlayerLocation::Elevator if pw.ride.map(|r| r.phase == crate::sim::player::RidePhase::Moving).unwrap_or(false) => &[],
        PlayerLocation::Elevator => &["1 / 2 / 3  choose a level", "Esc  step out"],
        _ => &["Mouse  look   Alt  free cursor", "WASD  walk (1.6 m/s)", "Shift  sprint (stamina)", "C / Ctrl  crouch", "E / click  interact / pick up", "F  flashlight   G  drop item", "R  handheld radio", "Elevator at the tower base takes you home"],
    };
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("world_cheat")));
    let screen = ctx.content_rect();
    let mut y = screen.bottom() - 18.0 - 15.0 * (lines.len() as f32 - 1.0);
    for l in lines {
        p.text(pos2(screen.left() + 18.0, y), Align2::LEFT_CENTER, *l, FontId::new(11.5, FontFamily::Proportional), Color32::from_rgba_unmultiplied(205, 215, 230, 140));
        y += 15.0;
    }
}

// -----------------------------------------------------------------------------------------------------------------
fn draw_relief(ctx: &egui::Context, sim: &Simulation, time: f32) {
    let r = &sim.relief;
    let pw = &sim.player;
    let away = pw.is_away();
    if !r.active && !(away && pw.unattended_s > 8.0) {
        return;
    }
    let name = sim.tower.colleagues.get(r.colleague).map(|c| c.name).unwrap_or("Colleague");
    egui::Area::new(egui::Id::new("world_relief"))
        .anchor(Align2::RIGHT_TOP, vec2(-16.0, 48.0))
        .order(egui::Order::Middle)
        .interactable(false)
        .show(ctx, |ui| {
            glass_frame().inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
                ui.set_min_width(210.0);
                if r.active {
                    ui.label(RichText::new(tracked("POSITION COVERED")).color(CYAN).strong().size(11.0));
                    ui.label(RichText::new(format!("{name} has the console")).color(Color32::WHITE).size(13.5));
                    ui.label(RichText::new(format!("on duty {}   handled {}", fmt_mmss(r.on_duty_s), r.handled)).color(TEXT_DIM).size(11.5));
                    if let Some(c) = r.crisis_s {
                        let k = if r.crisis_total_s > 0.0 { (c / r.crisis_total_s).clamp(0.0, 1.0) } else { 0.0 };
                        let pulse = 0.6 + 0.4 * (time * 6.0).sin().abs();
                        ui.label(RichText::new(format!("TROUBLE - get back in {} s", c.max(0.0) as u32)).color(alpha(RED, pulse)).strong().size(13.0));
                        let (rr, _) = ui.allocate_exact_size(vec2(200.0, 6.0), egui::Sense::hover());
                        ui.painter().rect_filled(rr, CornerRadius::same(3), Color32::from_black_alpha(140));
                        ui.painter().rect_filled(egui::Rect::from_min_size(rr.min, vec2(rr.width() * k, rr.height())), CornerRadius::same(3), RED);
                    } else {
                        ui.label(RichText::new("Whatever goes wrong while you are away is on you.").color(TEXT_MUTE).size(11.0));
                    }
                } else {
                    let pulse = 0.65 + 0.35 * (time * 3.0).sin().abs();
                    ui.label(RichText::new(tracked("UNATTENDED")).color(alpha(RED, pulse)).strong().size(11.0));
                    ui.label(RichText::new(format!("no one is on the console   {}", fmt_mmss(pw.unattended_s))).color(Color32::WHITE).size(13.0));
                    ui.label(RichText::new("Ask a colleague to cover in the tower cab [H].").color(TEXT_MUTE).size(11.0));
                }
            });
        });
}

fn draw_elevator(ctx: &egui::Context, sim: &mut Simulation, time: f32) {
    let Some(ride) = sim.player.ride else { return };
    match ride.phase {
        RidePhase::Menu => {
            let mut pick: Option<Level> = None;
            egui::Area::new(egui::Id::new("world_elevator_menu"))
                .anchor(Align2::CENTER_CENTER, vec2(0.0, -40.0))
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    glass_frame().inner_margin(egui::Margin::same(16)).show(ui, |ui| {
                        ui.set_min_width(300.0);
                        ui.label(RichText::new(tracked("TOWER ELEVATOR")).color(AMBER).strong().size(12.0));
                        ui.add_space(6.0);
                        let items = [(1, Level::Terminal, "Terminal concourse"), (2, Level::Ground, "Ground level / apron"), (3, Level::Cab, "Back up to tower cab")];
                        for (n, lvl, label) in items {
                            let here = lvl == ride.from;
                            let txt = format!("[{n}]  {label}{}", if here { "   (you are here)" } else { "" });
                            if ui.add_enabled(!here, button(txt, Kind::Ghost)).clicked() {
                                pick = Some(lvl);
                            }
                        }
                        ui.add_space(6.0);
                        ui.label(RichText::new("Esc  step out of the elevator").color(TEXT_MUTE).size(11.0));
                        if ride.from == Level::Cab && !sim.relief.active {
                            ui.add_space(4.0);
                            ui.label(RichText::new("Nobody is covering the console - ask a colleague first.").color(AMBER_SOFT).size(11.5));
                        }
                    });
                });
            if let Some(l) = pick {
                if let Err(e) = sim.elevator_choose(l) {
                    sim.state.push_caption("Tower Elevator", "LIFT", crate::state::captions::CaptionCategory::System, e, 3.0);
                }
            }
        }
        RidePhase::Moving => {
            let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("world_elevator_hud")));
            let c = ctx.content_rect().center();
            let to = match ride.to {
                Level::Cab => "TOWER CAB",
                Level::Terminal => "TERMINAL",
                Level::Ground => "GROUND",
            };
            // floor indicator like the one above the car doors: direction, floor number, destination
            let floor = (ride.y / 3.6).round() as i32;
            let fl = if floor <= 0 { " G".to_string() } else { format!("{floor:>2}") };
            let dir = if ride.v > 0.05 { "UP" } else if ride.v < -0.05 { "DN" } else { "  " };
            let _ = time;
            p.text(pos2(c.x, ctx.content_rect().top() + 90.0), Align2::CENTER_CENTER, format!("{dir} {fl}   {to}"), FontId::new(22.0, FontFamily::Monospace), Color32::from_rgb(255, 176, 32));
        }
    }
}

fn draw_radio(ctx: &egui::Context, sim: &mut Simulation) {
    let opts = sim.radio_options();
    let mut chosen: Option<usize> = None;
    egui::Area::new(egui::Id::new("world_radio"))
        .anchor(Align2::LEFT_CENTER, vec2(24.0, 0.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            glass_frame().inner_margin(egui::Margin::same(14)).show(ui, |ui| {
                ui.set_min_width(330.0);
                ui.label(RichText::new(tracked("HANDHELD RADIO")).color(AMBER).strong().size(12.0));
                ui.label(RichText::new("Longest waiting first. Press 1-5 or click.").color(TEXT_MUTE).size(11.0));
                ui.add_space(6.0);
                if opts.is_empty() {
                    ui.label(RichText::new("Nobody is waiting for a clearance.").color(TEXT_DIM).size(13.0));
                }
                for (i, (_, text, wait, _)) in opts.iter().take(5).enumerate() {
                    let label = format!("[{}]  {}   ({:.0} s)", i + 1, text, wait);
                    if ui.add(button(label, Kind::Ghost)).clicked() {
                        chosen = Some(i);
                    }
                }
            });
        });
    if let Some(i) = chosen {
        sim.radio_issue(i);
    }
}

fn draw_fids(ctx: &egui::Context, sim: &mut Simulation) {
    let rows = sim.departures_board();
    let mut close = false;
    egui::Area::new(egui::Id::new("world_fids"))
        .anchor(Align2::CENTER_CENTER, vec2(0.0, -20.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(Color32::from_rgb(4, 10, 24))
                .stroke(Stroke::new(2.0, Color32::from_rgb(50, 80, 140)))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(egui::Margin::same(18))
                .show(ui, |ui| {
                    ui.set_min_width(640.0);
                    ui.label(RichText::new("DEPARTURES").color(Color32::from_rgb(255, 214, 90)).monospace().strong().size(22.0));
                    ui.add_space(6.0);
                    egui::Grid::new("fids_grid").num_columns(5).spacing([22.0, 6.0]).show(ui, |ui| {
                        for h in ["FLIGHT", "TO", "GATE", "RWY", "STATUS"] {
                            ui.label(RichText::new(h).color(Color32::from_rgb(120, 150, 210)).monospace().size(13.0));
                        }
                        ui.end_row();
                        for (f, d, g, r, s) in rows.iter().take(10) {
                            ui.label(RichText::new(f).color(Color32::WHITE).monospace().size(15.0));
                            ui.label(RichText::new(d).color(Color32::from_rgb(255, 214, 90)).monospace().size(15.0));
                            ui.label(RichText::new(g).color(Color32::WHITE).monospace().size(15.0));
                            ui.label(RichText::new(r).color(Color32::WHITE).monospace().size(15.0));
                            let col = if s.contains("DELAY") || s.contains("CLOSED") { Color32::from_rgb(255, 110, 90) } else { Color32::from_rgb(110, 230, 150) };
                            ui.label(RichText::new(s).color(col).monospace().size(15.0));
                            ui.end_row();
                        }
                    });
                    if rows.is_empty() {
                        ui.label(RichText::new("no scheduled departures").color(TEXT_DIM).monospace());
                    }
                    ui.add_space(8.0);
                    if btn(ui, "Close  [E / Esc]", Kind::Ghost).clicked() {
                        close = true;
                    }
                });
        });
    if close {
        sim.player.fids_open = None;
    }
}
