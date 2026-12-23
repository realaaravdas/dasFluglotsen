//! In-cab HUD: menu bar, status cards, aircraft tags, clearance bar, captions, prompts, toast and the pause / settings panel.

use super::ops::{self};
use super::theme::*;
use super::{DesktopUiState, UiReq};
use crate::render::globe::latlon_of;
use crate::sim::aircraft::EmergencyKind;
use crate::sim::tower::{CutsceneKind, InteractableId};
use crate::sim::{AtcCommand, Simulation, UiSnapshot};
use crate::state::captions::CaptionCategory;
use crate::state::GameMode;
use egui::{pos2, vec2, Align, Align2, Color32, CornerRadius, FontFamily, FontId, Layout, Pos2, RichText, Stroke, Vec2};

#[allow(clippy::too_many_arguments)]
pub fn menubar(
    root_ui: &mut egui::Ui,
    sim: &mut Simulation,
    st: &mut DesktopUiState,
    snap: &UiSnapshot,
    fps: f32,
) {
    let h = if snap.mode == GameMode::Landing { 0.0 } else { 36.0 };
    egui::Panel::top("main_menubar")
        .exact_size(h)
        .frame(
            egui::Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(5, 8, 13, 232))
                .inner_margin(egui::Margin::symmetric(14, 4))
                .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 26))),
        )
        .show(root_ui, |ui| {
            if h == 0.0 {
                return;
            }
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (r, _) = ui.allocate_exact_size(vec2(18.0, 20.0), egui::Sense::hover());
                paint_icon(ui.painter(), r.center(), 7.0, Icon::Plane, AMBER);
                ui.label(RichText::new(tracked("DAS FLUGLOTSEN")).color(Color32::WHITE).strong().size(13.0));
                ui.add_space(6.0);
                chip(ui, &snap.airport_icao, AMBER);
                ui.add_space(10.0);
                let pc = if snap.computer_open { Kind::Primary } else { Kind::Ghost };
                if btn(ui, "ATC Computer  [Tab]", pc).clicked() {
                    sim.try_open_computer();
                }
                let gl = if st.globe_open { "Close globe" } else { "Globe" };
                if btn(ui, gl, Kind::Ghost).clicked() {
                    st.globe_open = !st.globe_open;
                    st.globe_launch = None;
                    st.globe.fly = None;
                    if st.globe_open {
                        if let Some((la, lo)) = latlon_of(&snap.airport_icao) {
                            st.globe.lat = la;
                            st.globe.lon = lo;
                            st.globe.dist = 2.6;
                            st.globe.selected = crate::data::airports::all_airports().iter().position(|a| a.icao == snap.airport_icao);
                        }
                        sim.tower.computer_open = false;
                    }
                }
                if btn(ui, "Menu  [Esc]", if st.pause_open { Kind::Primary } else { Kind::Ghost }).clicked() {
                    st.pause_open = !st.pause_open;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(RichText::new(format!("{:.0} FPS", fps)).monospace().size(11.0).color(TEXT_MUTE));
                    let d = sim.state.difficulty;
                    if chip(ui, &d.name().to_uppercase(), tier_color(d.level)).on_hover_text("Difficulty (change it in the Menu)").clicked() {
                        st.pause_open = true;
                    }
                    ui.label(RichText::new(&snap.time_str).strong().size(14.0).color(Color32::WHITE));
                    ui.label(RichText::new(format!("ATIS {}  {:.2} inHg", snap.atis_letter, snap.altimeter_inhg)).color(TEXT_DIM).size(12.5));
                    ui.label(RichText::new(format!("{:?}  {:03} / {} kt", snap.weather, snap.wind_dir_deg, snap.wind_speed_kts)).color(TEXT_DIM).size(12.5));
                });
            });
        });
}

pub fn draw_tower_hud(ctx: &egui::Context, sim: &Simulation, st: &mut DesktopUiState, snap: &UiSnapshot) {
    let screen = ctx.content_rect();
    let center = screen.center();
    {
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::unique("crosshair")));
        let c = Color32::from_rgba_unmultiplied(255, 255, 255, 210);
        p.circle_stroke(center, 4.5, Stroke::new(1.3, c));
        p.circle_filled(center, 1.2, c);
    }

    // default selection: whoever needs me most
    let valid = st.selected_ac_id.map(|id| snap.aircraft.iter().any(|a| a.id == id)).unwrap_or(false);
    if !valid {
        st.selected_ac_id = snap
            .aircraft
            .iter()
            .find(|a| sim.aircraft.iter().find(|x| x.id == a.id).map(|x| ops::status_of(x).waiting).unwrap_or(false))
            .or_else(|| snap.aircraft.iter().find(|a| a.needs_action))
            .or_else(|| snap.aircraft.first())
            .map(|a| a.id);
    }

    // 3D-anchored aircraft tags
    for sa in &snap.aircraft {
        let Some([sx, sy]) = sa.screen_pos else { continue };
        if !(0.04..=0.96).contains(&sx) || !(0.09..=0.84).contains(&sy) {
            continue;
        }
        let Some(a) = ops::find_ac(sim, sa.id) else { continue };
        let status = ops::status_of(a);
        let is_sel = st.selected_ac_id == Some(a.id);
        let emg = a.emergency != EmergencyKind::None;
        let edge = if emg { RED } else if status.waiting { status.sev.color() } else if is_sel { CYAN } else { Color32::from_rgba_unmultiplied(150, 180, 200, 140) };
        let px = pos2(screen.left() + sx * screen.width(), screen.top() + sy * screen.height());
        egui::Area::new(egui::Id::unique(("world_ac_tag", a.id)))
            .fixed_pos(pos2(px.x - 46.0, px.y - 38.0))
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                let fr = egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(6, 10, 17, if is_sel { 232 } else { 196 }))
                    .stroke(Stroke::new(if is_sel || status.waiting { 1.4 } else { 1.0 }, edge))
                    .corner_radius(CornerRadius::same(3))
                    .inner_margin(egui::Margin::symmetric(7, 3))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(RichText::new(&a.callsign).color(Color32::WHITE).strong().size(12.0));
                        let line2 = if status.waiting { status.short.clone() } else { format!("{} {}ft", ops::phase_name(a.phase), sa.y_ft) };
                        ui.label(RichText::new(line2).color(if status.waiting { status.sev.color() } else { TEXT_DIM }).size(10.5));
                    });
                if fr.response.interact(egui::Sense::click()).clicked() {
                    st.selected_ac_id = Some(a.id);
                }
            });
    }

    // clearance bar for the selected aircraft
    if let Some(sel) = st.selected_ac_id.and_then(|id| ops::find_ac(sim, id)) {
        let sa = snap.aircraft.iter().find(|x| x.id == sel.id);
        let status = ops::status_of(sel);
        egui::Area::new(egui::Id::unique("world_direct_atc_bar"))
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -26.0))
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                glass_frame().inner_margin(egui::Margin::symmetric(14, 9)).show(ui, |ui| {
                    ui.set_max_width((screen.width() - 80.0).clamp(520.0, 1200.0));
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&sel.radio_callsign).color(Color32::WHITE).strong().size(17.0));
                                if let Some(sa) = sa {
                                    ui.label(RichText::new(&sa.aircraft_type).color(TEXT_DIM).monospace().size(12.0));
                                }
                                chip(ui, &ops::phase_name(sel.phase).to_uppercase(), if ops::is_airborne(sel.phase) { CYAN } else { GREEN });
                            });
                            let line = if status.long.is_empty() {
                                match sa {
                                    Some(sa) => format!("RWY {}   SQK {:04}   {} ft   {} kt", sa.runway_name, sa.squawk, sa.y_ft, sa.speed_kts),
                                    None => String::new(),
                                }
                            } else {
                                format!("Waiting: {}", status.long)
                            };
                            ui.label(RichText::new(line).color(if status.long.is_empty() { TEXT_MUTE } else { status.sev.color() }).size(12.0));
                        });
                        ui.add_space(10.0);
                        for ac in ops::actions_for(sim, sel) {
                            let label = if matches!(ac.act, ops::Act::Route(_)) { "Route taxi (radar)".to_string() } else { ac.label.clone() };
                            if ui.add_enabled(ac.enabled, button(label, ac.kind)).on_hover_text(&ac.tip).clicked() {
                                super::run_act(st, ac.act);
                            }
                        }
                        if sim.tower.tracking_ac == Some(sel.id) {
                            if btn(ui, "Stop tracking", Kind::Ghost).clicked() {
                                st.requests.push(UiReq::StopTracking);
                            }
                        } else if btn(ui, "Track in 3D", Kind::Ghost).clicked() {
                            st.requests.push(UiReq::Track(sel.id));
                        }
                    });
                });
            });
    }

    // drone HUD: telemetry strip like a real drone controller app, warnings, and a recall hint
    if sim.tower.drone.active {
        use crate::sim::drone::{CEILING, WARN_ALT, WARN_BATT, WARN_FENCE, WARN_PROX, WARN_TURB};
        let d = &sim.tower.drone;
        let hs = d.vel[0].hypot(d.vel[2]);
        let dist = (d.pos[0] - d.home[0]).hypot(d.pos[2] - d.home[2]);
        let blink = (sim.state.time_of_day_hours * 3600.0 * 2.5).fract() < 0.6;
        egui::Area::new(egui::Id::unique("drone_hud")).anchor(Align2::LEFT_BOTTOM, vec2(14.0, -14.0)).order(egui::Order::Foreground).show(ctx, |ui| {
            glass_frame().inner_margin(egui::Margin::symmetric(14, 8)).show(ui, |ui| {
                let mode = if d.boost { "SPORT" } else { "NORMAL" };
                let bc = if d.battery < 0.15 { RED } else if d.battery < 0.3 { AMBER } else { GREEN };
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 4.5, if d.landed { AMBER } else { GREEN });
                    ui.label(RichText::new(format!("DRONE  {mode:<6}  H {:>5.1} m  H.S {:>4.1} m/s  V.S {:>+4.1}", d.pos[1], hs, d.vel[1])).monospace().strong().color(GREEN));
                });
                ui.horizontal(|ui| {
                    ui.add_space(18.0);
                    ui.label(RichText::new(format!("D {:>4.0} m  HDG {:03.0}  GIMBAL {:>+3.0}", dist, d.yaw_deg, d.pitch_deg)).monospace().strong().color(GREEN));
                    ui.add_space(8.0);
                    ui.label(RichText::new(format!("BATT {:>3.0}%", d.battery * 100.0)).monospace().strong().color(bc));
                    let (r, _) = ui.allocate_exact_size(vec2(46.0, 8.0), egui::Sense::hover());
                    ui.painter().rect_filled(r, 2.0, Color32::from_rgba_unmultiplied(255, 255, 255, 30));
                    let mut f = r;
                    f.set_width(r.width() * d.battery.clamp(0.0, 1.0));
                    ui.painter().rect_filled(f, 2.0, bc);
                });
                let mut warns: Vec<(&str, Color32)> = Vec::new();
                if d.warn & WARN_PROX != 0 {
                    warns.push(if d.prox_m < 20.0 { ("AIRCRAFT CLOSE — PULL AWAY", RED) } else { ("AIRCRAFT NEARBY", AMBER) });
                }
                if d.warn & WARN_TURB != 0 {
                    warns.push(("TURBULENCE — JET BLAST / WAKE", RED));
                }
                if d.warn & WARN_FENCE != 0 {
                    warns.push(("GEOFENCE — AIRPORT BOUNDARY", AMBER));
                }
                if d.warn & WARN_ALT != 0 {
                    let _ = CEILING;
                    warns.push(("MAX ALTITUDE 120 m", AMBER));
                }
                if d.warn & WARN_BATT != 0 {
                    warns.push((if d.battery < 0.10 { "BATTERY CRITICAL — LANDING" } else { "LOW BATTERY — RECALL SOON" }, if d.battery < 0.10 { RED } else { AMBER }));
                }
                for (w, c) in warns {
                    ui.label(RichText::new(w).monospace().strong().color(if blink || c != RED { c } else { TEXT_DIM }));
                }
                ui.label(RichText::new("W/S pitch  A/D roll  Mouse yaw + gimbal  Space/Ctrl up/down  Shift sport  B recall").size(11.0).color(TEXT_DIM));
            });
        });
    } else if sim.tower.drone.lost_cd > 0.0 && sim.state.mode != GameMode::Landing {
        egui::Area::new(egui::Id::unique("drone_lost")).anchor(Align2::LEFT_BOTTOM, vec2(14.0, -14.0)).order(egui::Order::Middle).show(ctx, |ui| {
            glass_frame().inner_margin(egui::Margin::symmetric(14, 6)).show(ui, |ui| {
                ui.label(RichText::new(format!("DRONE LOST — replacement ready in {:.0} s", sim.tower.drone.lost_cd)).monospace().strong().color(AMBER));
            });
        });
    }

    // tracking chip
    if sim.tower.tracking_ac.is_some() {
        egui::Area::new(egui::Id::unique("stop_tracking")).anchor(Align2::CENTER_TOP, vec2(0.0, 48.0)).order(egui::Order::Middle).show(ctx, |ui| {
            if btn(ui, "Stop tracking  [X]", Kind::Primary).clicked() {
                st.requests.push(UiReq::StopTracking);
            }
        });
    }

    // waiting list
    if sim.state.mode != GameMode::Landing {
        let mut waiting: Vec<(&crate::sim::aircraft::Aircraft, ops::Status)> = sim
            .aircraft
            .iter()
            .map(|a| (a, ops::status_of(a)))
            .filter(|(a, s)| s.waiting && (a.wait_s > 3.0 || s.sev == ops::Sev::Alert))
            .collect();
        waiting.sort_by(|x, y| y.0.wait_s.partial_cmp(&x.0.wait_s).unwrap_or(std::cmp::Ordering::Equal));
        if !waiting.is_empty() {
            let worst = waiting.iter().map(|w| w.0.wait_s).fold(0.0_f32, f32::max);
            let col = if worst > 120.0 { RED } else if worst > 45.0 { AMBER } else { CYAN };
            // stacked under the status card (its height changes with the rank bar / emergency badge)
            let att_y = ctx.memory(|m| m.area_rect(egui::Id::unique("hud_top_left"))).map(|r| r.bottom() + 8.0 - screen.top()).unwrap_or(256.0).max(200.0);
            egui::Area::new(egui::Id::unique("hud_attention")).anchor(Align2::LEFT_TOP, vec2(14.0, att_y)).order(egui::Order::Middle).show(ctx, |ui| {
                let fr = rail_frame(col, 12).show(ui, |ui| {
                    ui.set_width(318.0);
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::hover());
                        paint_icon(ui.painter(), r.center(), 8.0, Icon::Warn, col);
                        ui.label(RichText::new(format!("{} WAITING ON YOU", waiting.len())).strong().size(13.0).color(col));
                    });
                    for (a, s) in waiting.iter().take(5) {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&a.radio_callsign).color(Color32::WHITE).strong().size(13.0));
                            ui.label(RichText::new(&s.short).color(s.sev.color()).monospace().size(11.5));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(RichText::new(format!("{:.0}s", a.wait_s)).color(TEXT_MUTE).monospace().size(11.5));
                            });
                        });
                    }
                    ui.label(RichText::new("Open the ATC computer  [Tab]  to answer").size(11.5).color(TEXT_MUTE));
                });
                paint_rail(ui, fr.response.rect, col);
            });
        }

        // "what do I do now" banner: one plain sentence, always telling the player the single most useful next step
        if st.tutorial.is_none() && sim.tower.tracking_ac.is_none() && snap.cutscene == CutsceneKind::None {
            let (msg, col): (String, Color32) = if let Some(dis) = &snap.active_disaster {
                (format!("EMERGENCY: {dis}. Open the ATC computer and follow the checklist"), RED)
            } else if let Some((a, s)) = waiting.first() {
                let col = if a.wait_s > 120.0 { RED } else if a.wait_s > 45.0 { AMBER } else { CYAN };
                (format!("{} needs you: {}. Open the ATC computer and answer", a.radio_callsign, s.short.to_lowercase()), col)
            } else if sim.aircraft.is_empty() {
                ("Quiet for now. Traffic will call in shortly - look around the tower".to_string(), TEXT_DIM)
            } else {
                ("Nothing needs you right now. Aircraft are following their instructions".to_string(), GREEN)
            };
            egui::Area::new(egui::Id::unique("hud_objective")).anchor(Align2::CENTER_TOP, vec2(0.0, 124.0)).order(egui::Order::Middle).interactable(false).show(ctx, |ui| {
                let fr = rail_frame(col, 12).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if !waiting.is_empty() || snap.active_disaster.is_some() {
                            let (r, _) = ui.allocate_exact_size(vec2(40.0, 20.0), egui::Sense::hover());
                            keycap(ui.painter(), r.center(), &st.key_hint(super::keymap::Action::Computer));
                            ui.add_space(6.0);
                        }
                        ui.label(RichText::new(msg).strong().size(14.0).color(Color32::WHITE));
                    });
                });
                paint_rail(ui, fr.response.rect, col);
            });
        }
    }

    // crosshair prompt
    if let Some(prompt) = snap.focused_prompt.as_ref().filter(|_| !sim.tower.drone.active && sim.state.gamify.report.is_none() && !sim.tower.stair_menu_open) {
        let clean = prompt.clone();
        let use_key = st.key_hint(super::keymap::Action::Interact);
        let (key, rest) = match clean.strip_prefix("[E]") {
            Some(r) => (use_key.as_str(), r.trim().to_string()),
            None => ("", clean.clone()),
        };
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("interact_prompt")));
        let g = p.layout_no_wrap(rest, FontId::new(16.0, FontFamily::Proportional), Color32::WHITE);
        let kw = if key.is_empty() { 0.0 } else { (14.0 + 8.0 * key.chars().count() as f32).max(34.0) };
        let w = g.size().x + kw + 28.0;
        let mut py = center.y + 52.0;
        // the tutorial card can sit over the screen centre: put the prompt under it instead of over its buttons
        if let Some(card) = super::game::shown_area_rect(ctx, egui::Order::Foreground, "tutorial_card") {
            if card.top() < py + 19.0 && card.bottom() > py - 19.0 && (card.left()..card.right()).contains(&center.x) {
                py = card.bottom() + 30.0;
            }
        }
        let r = egui::Rect::from_center_size(pos2(center.x, py), vec2(w, 38.0));
        p.rect_filled(r, CornerRadius::same(3), Color32::from_rgba_unmultiplied(6, 10, 17, 214));
        p.rect_stroke(r, CornerRadius::same(3), Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 50)), egui::StrokeKind::Inside);
        let mut x = r.left() + 14.0;
        if !key.is_empty() {
            let kwid = keycap(&p, pos2(x + 12.0, r.center().y), key);
            x += kwid + 10.0;
        }
        p.galley(pos2(x, r.center().y - g.size().y * 0.5), g, Color32::WHITE);
    }

    // top-left status card
    egui::Area::new(egui::Id::unique("hud_top_left")).anchor(Align2::LEFT_TOP, vec2(14.0, 48.0)).order(egui::Order::Middle).show(ctx, |ui| {
        glass_frame().inner_margin(egui::Margin::same(12)).show(ui, |ui| {
            ui.set_width(318.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(&snap.airport_icao).color(AMBER).strong().size(20.0));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(RichText::new(&snap.airport_city).color(Color32::WHITE).strong().size(14.0));
                    ui.label(RichText::new(format!("{}  -  {:?} shift", snap.current_tower_name, snap.shift_period)).color(TEXT_MUTE).size(11.0));
                });
            });
            ui.add_space(4.0);
            let line = if snap.mode == GameMode::Story {
                snap.story_title.as_ref().map(|t| format!("{}   {}/{}", t, snap.shift_movements, snap.shift_target.unwrap_or(0))).unwrap_or_default()
            } else {
                format!("Free shift   movements {}", snap.shift_movements)
            };
            ui.label(RichText::new(line).color(CYAN).strong().size(13.0));
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{}", snap.rank)).color(TEXT_DIM).size(12.0));
            });
            if snap.mode != GameMode::Landing {
                super::game::rank_bar(ui, sim);
            }
            ui.horizontal(|ui| {
                chip(ui, &format!("XP {}", snap.xp), TEXT_DIM);
                chip(ui, &format!("${}", snap.budget), GREEN);
                chip(ui, &format!("REP {:.0}%", snap.reputation), if snap.reputation > 70.0 { GREEN } else if snap.reputation > 40.0 { AMBER } else { RED });
            });
            ui.add_space(4.0);
            meter(ui, "ALERTNESS", snap.alertness / 100.0, if snap.alertness > 50.0 { CYAN } else { AMBER });
            if let Some(dis) = &snap.active_disaster {
                ui.add_space(5.0);
                egui::Frame::NONE
                    .fill(Color32::from_rgb(168, 28, 30))
                    .corner_radius(CornerRadius::same(2))
                    .inner_margin(egui::Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.label(RichText::new(format!("EMERGENCY  {dis}")).color(Color32::WHITE).strong().size(12.5));
                    });
            }
        });
    });

    // top-right tower actions
    egui::Area::new(egui::Id::unique("hud_top_right")).anchor(Align2::RIGHT_TOP, vec2(-14.0, 48.0)).order(egui::Order::Middle).show(ctx, |ui| {
        glass_frame().inner_margin(egui::Margin::same(10)).show(ui, |ui| {
            ui.set_max_width(300.0);
            ui.horizontal(|ui| {
                section_label(ui, "Controls");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let lbl = if st.hud_actions_open { "Hide extras" } else { "Cab extras" };
                    if ui.add(egui::Button::new(RichText::new(lbl).size(11.5).color(TEXT_DIM)).frame(false)).clicked() {
                        st.hud_actions_open = !st.hud_actions_open;
                    }
                });
            });
            if sim.tower.drone.active {
                // flying: the cab extras are out of reach, only the recall matters
                let km = &st.keymap;
                use super::keymap::Action as A;
                let _ = km;
                ui.label(RichText::new(format!("Flying the drone   {} recall   {} ATC", st.key_hint(A::Drone), st.key_hint(A::Computer))).size(11.0).color(TEXT_MUTE));
                if btn(ui, &format!("Recall drone  [{}]", st.key_hint(A::Drone)), Kind::Primary).clicked() {
                    st.requests.push(UiReq::ToggleDrone);
                }
                return;
            }
            use super::keymap::Action as A;
            let km = &st.keymap;
            let mv = format!("{}{}{}{}", km.label(A::Forward), km.label(A::Left), km.label(A::Back), km.label(A::Right));
            let hint = if st.pad_connected {
                "Left stick move   Right stick look   A use   Y ATC   X cover   View drone   Menu pause".to_string()
            } else if st.look_locked {
                format!("{mv} move   Mouse look   Click / {} use   Hold Alt: cursor   {} ATC   {} drone", km.label(A::Interact), km.label(A::Computer), km.label(A::Drone))
            } else {
                format!("{mv} move   {} ATC   {} drone   Esc menu   Balcony: east door", km.label(A::Computer), km.label(A::Drone))
            };
            ui.add(egui::Label::new(RichText::new(hint).size(11.0).color(TEXT_MUTE)).wrap());
            if !st.hud_actions_open {
                return;
            }
            ui.add_space(4.0);
            ui.set_width(300.0);
            let items: [(&str, InteractableId); 10] = [
                ("Coffee", InteractableId::CoffeeMachine),
                ("Spin chair", InteractableId::OfficeChair),
                ("Binoculars", InteractableId::Binoculars),
                ("Light gun", InteractableId::LightGun),
                ("Blinds", InteractableId::WindowBlinds),
                ("ARFF alarm", InteractableId::EmergencyAlarm),
                ("Donuts", InteractableId::DonutBox),
                ("Clock", InteractableId::WallClock),
                ("Notes", InteractableId::StickyNotes),
                ("Stairwell", InteractableId::Stairwell),
            ];
            ui.horizontal_wrapped(|ui| {
                for (label, id) in items {
                    if btn(ui, label, Kind::Ghost).clicked() {
                        st.requests.push(UiReq::Interact(id));
                    }
                }
                if btn(ui, "Drone  [B]", if sim.tower.drone.active { Kind::Primary } else { Kind::Ghost }).clicked() {
                    st.requests.push(UiReq::ToggleDrone);
                }
                if btn(ui, "Replay intro", Kind::Ghost).clicked() {
                    st.requests.push(UiReq::ReplayIntro);
                }
                if snap.has_shuttle && btn(ui, "Tower shuttle", Kind::Ghost).clicked() {
                    st.requests.push(UiReq::Interact(InteractableId::ShuttleCall));
                }
                if snap.airport_icao == "EDDI" && btn(ui, "Shoo park", Kind::Danger).clicked() {
                    st.cmd_queue.push(AtcCommand::ShooRunwayPark {});
                }
            });
        });
    });
}

fn meter(ui: &mut egui::Ui, label: &str, v: f32, col: Color32) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(TEXT_MUTE).size(10.5));
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), egui::Sense::hover());
        ui.painter().rect_filled(r, CornerRadius::same(1), Color32::from_rgba_unmultiplied(255, 255, 255, 22));
        let f = egui::Rect::from_min_size(r.min, vec2(r.width() * v.clamp(0.0, 1.0), r.height()));
        ui.painter().rect_filled(f, CornerRadius::same(1), col);
    });
}

pub fn captions(ctx: &egui::Context, snap: &UiSnapshot, scale: f32) {
    if snap.active_captions.is_empty() || snap.computer_open {
        return;
    }
    let screen = ctx.content_rect();
    let cap_y = if snap.cutscene != CutsceneKind::None { -84.0 } else if snap.computer_open { -6.0 } else { -92.0 };
    egui::Area::new(egui::Id::unique("captions_overlay"))
        .anchor(Align2::CENTER_BOTTOM, vec2(0.0, cap_y))
        .order(egui::Order::Tooltip)
        .interactable(false)
        .show(ctx, |ui| {
            // stay between the side panels (left info card and right objectives card, ~340 pt each incl. margins)
            let side = if snap.cutscene != CutsceneKind::None { 0.0 } else { 2.0 * 350.0 };
            ui.set_max_width((screen.width() * 0.62).min(screen.width() - side).clamp(420.0, 900.0));
            let skip = if snap.computer_open { snap.active_captions.len().saturating_sub(2) } else { 0 };
            for cap in snap.active_captions.iter().skip(skip) {
                let emergency = matches!(cap.category, CaptionCategory::Emergency);
                let (bg, rail) = if cap.interrupted {
                    (Color32::from_rgba_unmultiplied(52, 28, 12, 226), AMBER)
                } else if emergency {
                    (Color32::from_rgba_unmultiplied(64, 12, 18, 230), RED)
                } else {
                    (Color32::from_rgba_unmultiplied(7, 11, 18, 218), if cap.channel == "RADIO" { GREEN } else { AMBER })
                };
                let fr = egui::Frame::NONE
                    .fill(bg)
                    .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 34)))
                    .corner_radius(CornerRadius::same(3))
                    .inner_margin(egui::Margin { left: 14, right: 12, top: 6, bottom: 6 })
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(&cap.channel).color(rail).monospace().strong().size(11.0 * scale));
                            ui.label(RichText::new(format!("[{}]", cap.badge)).color(TEXT_DIM).monospace().size(11.0 * scale));
                            ui.label(RichText::new(format!("{}:", cap.speaker)).color(Color32::from_rgb(147, 197, 253)).strong().size(14.0 * scale));
                            ui.label(RichText::new(&cap.text).color(Color32::WHITE).size(14.0 * scale));
                        });
                    });
                paint_rail(ui, fr.response.rect, rail);
                ui.add_space(3.0);
            }
        });
}

pub fn toast(ctx: &egui::Context, st: &mut DesktopUiState) {
    let now = ctx.input(|i| i.time);
    if let Some((msg, ok, until)) = &st.feedback {
        if now > *until {
            st.feedback = None;
            return;
        }
        let col = if *ok { GREEN } else { RED };
        let a = ((*until - now).min(0.5) / 0.5).clamp(0.0, 1.0);
        egui::Area::new(egui::Id::unique("toast")).anchor(Align2::CENTER_TOP, vec2(0.0, 48.0)).order(egui::Order::Tooltip).interactable(false).show(ctx, |ui| {
            let fr = egui::Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(6, 10, 17, (232.0 * a as f32) as u8))
                .stroke(Stroke::new(1.0, rgba(col, (180.0 * a as f32) as u8)))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(egui::Margin { left: 16, right: 14, top: 7, bottom: 7 })
                .show(ui, |ui| {
                    ui.label(RichText::new(msg.as_str()).color(rgba(Color32::WHITE, (255.0 * a) as u8)).size(14.0));
                });
            paint_rail(ui, fr.response.rect, rgba(col, (255.0 * a) as u8));
        });
    }
}

// ------------------------------------------------------------------ pause / settings
/// Rebindable keys: click a slot, then press the new key (Esc cancels, Backspace clears).
fn controls_panel(ui: &mut egui::Ui, st: &mut DesktopUiState) {
    use super::keymap::{key_label, ACTIONS};
    ui.horizontal(|ui| {
        section_label(ui, "Controls");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(egui::Button::new(RichText::new("Reset to defaults").size(11.5).color(TEXT_DIM)).frame(false)).clicked() {
                st.keymap = super::keymap::Keymap::default();
            }
        });
    });
    muted(ui, "Click a key, then press the new one. Esc cancels, Backspace clears. Esc, Enter, Alt and 1-5 are fixed.");
    ui.add_space(4.0);
    let listening = st.keymap.listening;
    egui::Grid::new("controls_grid").num_columns(3).spacing([10.0, 4.0]).show(ui, |ui| {
        for (i, (_, _, label, ..)) in ACTIONS.iter().enumerate() {
            ui.label(RichText::new(*label).color(TEXT_DIM).size(12.5));
            for slot in 0..2 {
                let waiting = listening == Some((i, slot));
                let txt = if waiting {
                    "press a key...".to_string()
                } else {
                    st.keymap.slot(i, slot).map(key_label).unwrap_or_else(|| "-".to_string())
                };
                let b = egui::Button::new(RichText::new(txt).monospace().size(12.0).color(if waiting { AMBER } else { TEXT }))
                    .min_size(vec2(96.0, 22.0))
                    .stroke(Stroke::new(1.0, if waiting { AMBER } else { rgba(TEXT_MUTE, 90) }));
                if ui.add(b).clicked() {
                    st.keymap.listening = if waiting { None } else { Some((i, slot)) };
                }
            }
            ui.end_row();
        }
    });
}


/// Interface, graphics, audio and controls: shared by the pause menu and the main menu's Settings item.
pub fn settings_sections(ctx: &egui::Context, ui: &mut egui::Ui, st: &mut DesktopUiState) {
    section_label(ui, "Interface");
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("UI scale").color(TEXT_DIM));
        let mut auto = st.ui_scale <= 0.01;
        if ui.checkbox(&mut auto, "Auto").changed() {
            st.ui_scale = if auto { 0.0 } else { ctx.zoom_factor().max(1.0) };
        }
        if !auto {
            ui.add(egui::Slider::new(&mut st.ui_scale, 0.75..=2.5).fixed_decimals(2));
        } else {
            muted(ui, "scales for 1080p / 4K");
        }
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new("Mouse sensitivity").color(TEXT_DIM));
        ui.add(egui::Slider::new(&mut st.mouse_sens, 0.2..=3.0).fixed_decimals(2));
        ui.checkbox(&mut st.invert_y, "Invert Y");
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new("Subtitle size").color(TEXT_DIM));
        for (v, name) in [(0.85, "Small"), (1.0, "Normal"), (1.25, "Large"), (1.5, "Huge")] {
            let on = (st.caption_scale - v).abs() < 0.01;
            let b = egui::Button::new(RichText::new(name).size(12.0).color(if on { INK } else { TEXT }))
                .fill(if on { AMBER } else { rgba(TEXT_MUTE, 30) })
                .min_size(vec2(62.0, 22.0));
            if ui.add(b).clicked() {
                st.caption_scale = v;
            }
        }
    });
    ui.checkbox(&mut st.pause_on_focus_loss, "Pause when the game window loses focus");
    rule(ui);
    section_label(ui, "Graphics");
    ui.add_space(4.0);
    if !st.gpu_list.is_empty() {
        gpu_picker(ui, st);
    }
    graphics_settings(ui, st);
    ui.horizontal(|ui| {
        ui.checkbox(&mut st.perf.vsync, "VSync");
        ui.checkbox(&mut st.fullscreen, "Fullscreen  [F11]");
        ui.checkbox(&mut st.perf.overlay, "Performance overlay  [F3]");
    });
    rule(ui);
    section_label(ui, "Audio");
    ui.add_space(4.0);
    egui::Grid::new("audio_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        for (label, v) in [
            ("Master", &mut st.audio.master),
            ("Radio and voices", &mut st.audio.voice),
            ("Ambience and effects", &mut st.audio.ambience),
        ] {
            ui.label(RichText::new(label).color(TEXT_DIM));
            let mut pct = (*v * 100.0).round();
            if ui.add(egui::Slider::new(&mut pct, 0.0..=100.0).suffix(" %").fixed_decimals(0)).changed() {
                *v = pct / 100.0;
            }
            ui.end_row();
        }
    });
    ui.checkbox(&mut st.audio.muted, "Mute all audio  [M]");
    rule(ui);
    controls_panel(ui, st);
    rule(ui);
}

#[allow(clippy::too_many_arguments)]
pub fn pause_panel(
    ctx: &egui::Context,
    sim: &mut Simulation,
    st: &mut DesktopUiState,
    snap: &UiSnapshot,
    save_disk_fn: &mut dyn FnMut(&Simulation) -> Result<String, String>,
    _toggle_fullscreen_req: &mut bool,
) {
    let screen = ctx.content_rect();
    // dim the world
    ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::unique("pause_dim"))).rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(2, 4, 8, 150));
    egui::Area::new(egui::Id::unique("pause_panel")).anchor(Align2::CENTER_CENTER, Vec2::ZERO).order(egui::Order::Foreground).show(ctx, |ui| {
        glass_frame().inner_margin(egui::Margin::same(22)).show(ui, |ui| {
            ui.set_width(480.0);
            egui::ScrollArea::vertical().max_height((screen.height() - 80.0).max(240.0)).min_scrolled_height((screen.height() - 80.0).max(240.0)).auto_shrink([false, true]).show(ui, |ui| {
            ui.set_width(468.0);
            ui.label(RichText::new(tracked("PAUSED")).color(AMBER).strong().size(11.5));
            ui.label(RichText::new("Settings").color(Color32::WHITE).strong().size(26.0));
            ui.add_space(2.0);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), egui::Sense::hover());
            ui.painter().rect_filled(egui::Rect::from_min_size(r.min, vec2(80.0, 3.0)), 0.0, AMBER);
            ui.add_space(12.0);
            if ui.add_sized([ui.available_width(), 40.0], cta("Resume shift")).clicked() {
                st.pause_open = false;
            }
            ui.add_space(12.0);
            section_label(ui, "Difficulty");
            ui.add_space(4.0);
            difficulty_panel(ui, &mut sim.state.difficulty, true);
            ui.add_space(8.0);
            muted(ui, "Applies immediately. Raising it adds traffic and removes automatic taxi, runway crossing and hold-short handling.");
            rule(ui);
            settings_sections(ctx, ui, st);
            section_label(ui, "Gameplay");
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let sw = snap.swearing_enabled;
                if btn(ui, if sw { "Pilot language: spicy" } else { "Pilot language: clean" }, Kind::Ghost).clicked() {
                    sim.toggle_swearing();
                }
            });
            ui.checkbox(&mut st.dev_mode, "Developer tools (time, weather and emergency controls in the ATIS tab)");
            rule(ui);
            ui.horizontal_wrapped(|ui| {
                if btn(ui, "Save game", Kind::Ghost).clicked() {
                    st.feedback = Some((
                        match save_disk_fn(sim) {
                            Ok(p) => format!("Saved to {p}"),
                            Err(e) => e,
                        },
                        true,
                        ctx.input(|i| i.time) + 3.5,
                    ));
                }
                if btn(ui, "Globe / transfer", Kind::Ghost).clicked() {
                    st.pause_open = false;
                    st.requests.push(UiReq::OpenGlobe);
                }
                if btn(ui, "Replay tutorial", Kind::Ghost).clicked() {
                    st.tutorial = Some(0);
                    st.pause_open = false;
                }
                if btn(ui, "Exit to desktop", Kind::Danger).clicked() {
                    st.quit_requested = true;
                }
                if btn(ui, "Save and exit to menu", Kind::Danger).clicked() {
                    let _ = save_disk_fn(sim);
                    st.pause_open = false;
                    sim.state.mode = GameMode::Landing;
                    sim.tower.computer_open = false;
                    sim.tower.cutscene = CutsceneKind::None;
                }
            });
            rule(ui);
            super::game::career_panel(ui, sim);
            });
        });
    });
}

#[allow(dead_code)]
fn _p(_: Pos2) {}

/// Graphics-card choice (pause menu, and the start screen when the machine has two or more). The renderer is built
/// once per process, so a different card takes effect after a quick restart that the window loop performs.
/// Quality preset (applied by restarting, like a card change) and the live render-scale slider.
pub fn graphics_settings(ui: &mut egui::Ui, st: &mut DesktopUiState) {
    use crate::render::QualityProfile;
    ui.horizontal(|ui| {
        ui.label(RichText::new("Quality").color(TEXT_DIM));
        for (i, name) in QualityProfile::PRESET_NAMES.iter().enumerate() {
            let on = st.gfx_quality == i as u8;
            let b = egui::Button::new(RichText::new(*name).size(12.0).color(if on { INK } else { TEXT }))
                .fill(if on { AMBER } else { rgba(TEXT_MUTE, 30) })
                .min_size(vec2(70.0, 22.0));
            if ui.add(b).clicked() {
                st.gfx_quality = i as u8;
            }
        }
    });
    let q = QualityProfile::preset(st.gfx_quality);
    muted(ui, &format!("Shadows {} px, {}x MSAA, {}x anisotropic filtering{}", q.shadow_res, q.msaa_samples, q.anisotropy, if q.post_lite { ", light post-processing" } else { "" }));
    if st.gfx_quality != st.gfx_active {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Running on {}", QualityProfile::PRESET_NAMES[st.gfx_active.min(2) as usize])).size(11.0).color(AMBER_SOFT));
            if btn(ui, "Restart to apply", Kind::Primary).clicked() {
                st.gpu_restart = true;
            }
        });
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new("Render scale").color(TEXT_DIM));
        let mut pct = (st.render_scale * 100.0).round();
        if ui.add(egui::Slider::new(&mut pct, 50.0..=100.0).step_by(5.0).fixed_decimals(0).suffix(" %")).changed() {
            st.render_scale = pct / 100.0;
        }
    });
    muted(ui, "Lower render scale draws the 3-D view at fewer pixels and upscales it; menus stay sharp.");
}

pub fn gpu_picker(ui: &mut egui::Ui, st: &mut DesktopUiState) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Graphics card").color(TEXT_DIM));
        let shown = if st.gpu_pref.is_empty() { format!("Automatic ({})", st.gpu_active) } else { st.gpu_pref.clone() };
        egui::ComboBox::from_id_salt("gpu_pick").selected_text(RichText::new(shown).size(12.0)).width(250.0).show_ui(ui, |ui| {
            ui.selectable_value(&mut st.gpu_pref, String::new(), "Automatic (fastest)");
            for g in st.gpu_list.clone() {
                ui.selectable_value(&mut st.gpu_pref, g.clone(), g);
            }
        });
    });
    let target = if st.gpu_pref.is_empty() { None } else { Some(st.gpu_pref.as_str()) };
    if target.map(|t| t != st.gpu_active).unwrap_or(false) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Running on {}", st.gpu_active)).size(11.0).color(AMBER_SOFT));
            if btn(ui, "Restart on this card", Kind::Primary).clicked() {
                st.gpu_restart = true;
            }
        });
    } else {
        ui.label(RichText::new(format!("In use: {}", st.gpu_active)).size(11.0).color(TEXT_MUTE));
    }
}
