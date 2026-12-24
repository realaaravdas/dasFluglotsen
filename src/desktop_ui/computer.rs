//! The ATC workstation overlay: STARS radar, flight strips, ATIS, upgrades, ATC log, captions and save tabs.

use super::ops::{self, Lane};
use super::theme::{self, *};
use super::{AtcAppTab, DesktopUiState};
use crate::data::airports::all_airports;
use crate::sim::aircraft::Aircraft;
use crate::sim::disasters::DisasterKind;
use crate::sim::{Simulation, UiSnapshot};
use crate::state::story::WeatherType;
use crate::state::upgrades::{upgrade_cost, UPGRADES};
use egui::{pos2, vec2, Align, Color32, Layout, RichText, Sense, Ui};

pub fn draw_atc_computer(
    ctx: &egui::Context,
    sim: &mut Simulation,
    st: &mut DesktopUiState,
    snap: &UiSnapshot,
    save_disk_fn: &mut dyn FnMut(&Simulation) -> Result<String, String>,
    load_disk_fn: &mut dyn FnMut(&mut Simulation) -> Result<(), String>,
) {
    let screen = ctx.content_rect();
    // while the tutorial runs, the workstation leaves room for the coach card on the right
    let docked = st.tutorial.is_some();
    sim.tower.computer_dock = docked;
    let mut close = false;
    // The camera flies up to the player's own STARS monitor; once it is there the workstation is drawn on that
    // monitor's glass (its projected rectangle), framed by the real bezel and desk, instead of floating over the view.
    let monitor = snap.computer_screen.map(|r| {
        egui::Rect::from_min_max(
            pos2(screen.left() + r[0] * screen.width(), screen.top() + r[1] * screen.height()),
            pos2(screen.left() + r[2] * screen.width(), screen.top() + r[3] * screen.height()),
        )
        .intersect(screen.shrink(4.0))
    });
    if let Some(m) = monitor.filter(|m| m.width() >= 560.0 && m.height() >= 330.0) {
        // fade the desktop in over the last part of the zoom (the live low-res picture covers the glass until then)
        let z = snap.computer_zoom;
        let a = ((z - 0.78) / 0.2).clamp(0.0, 1.0);
        let a = a * a * (3.0 - 2.0 * a);
        if a <= 0.01 {
            return;
        }
        egui::Area::new(egui::Id::unique("atc_computer"))
            .order(egui::Order::Foreground)
            .fixed_pos(m.min)
            .show(ctx, |ui| {
                ui.multiply_opacity(a);
                egui::Frame::NONE.fill(Color32::from_rgb(5, 8, 13)).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
                    ui.set_width(m.width() - 16.0);
                    ui.set_height(m.height() - 16.0);
                    ui.set_max_width(m.width() - 16.0);
                    ui.set_max_height(m.height() - 16.0);
                    header(ui, sim, st, snap, &mut close);
                    ui.add_space(4.0);
                    tab_body(ui, sim, st, snap, save_disk_fn, load_disk_fn);
                });
            });
        monitor_glass(ctx, m, a);
    } else {
        let w = (screen.width() - if docked { 410.0 } else { 36.0 }).clamp(640.0, 1680.0);
        let h = (screen.height() - 120.0).clamp(420.0, 940.0);
        egui::Area::new(egui::Id::unique("atc_computer"))
            .order(egui::Order::Foreground)
            .anchor(if docked { egui::Align2::LEFT_CENTER } else { egui::Align2::CENTER_CENTER }, vec2(if docked { 14.0 } else { 0.0 }, -8.0))
            .show(ctx, |ui| {
                glass_frame().inner_margin(egui::Margin::same(12)).show(ui, |ui| {
                    ui.set_width(w - 24.0);
                    ui.set_height(h - 24.0);
                    header(ui, sim, st, snap, &mut close);
                    ui.add_space(6.0);
                    tab_body(ui, sim, st, snap, save_disk_fn, load_disk_fn);
                });
            });
    }
    if close {
        sim.tower.computer_open = false;
    }
}

fn tab_body(
    ui: &mut Ui,
    sim: &mut Simulation,
    st: &mut DesktopUiState,
    snap: &UiSnapshot,
    save_disk_fn: &mut dyn FnMut(&Simulation) -> Result<String, String>,
    load_disk_fn: &mut dyn FnMut(&mut Simulation) -> Result<(), String>,
) {
    match st.atc_app {
        AtcAppTab::Radar => super::radar::draw_radar_tab(ui, sim, st, snap),
        AtcAppTab::Strips => strips_tab(ui, sim, st, snap),
        AtcAppTab::Atis => atis_tab(ui, sim, snap, st.dev_mode),
        AtcAppTab::Upgrades => upgrades_tab(ui, sim, st, snap),
        AtcAppTab::Log => log_tab(ui, sim),
        AtcAppTab::Comms => comms_tab(ui, snap),
        AtcAppTab::Save => save_tab(ui, sim, st, save_disk_fn, load_disk_fn),
    }
}

/// The monitor's glass over the desktop: faint scanlines, a soft reflection of the cab's ceiling lights in the top
/// corner and darkened edges, so the UI reads as a picture on a real screen.
fn monitor_glass(ctx: &egui::Context, m: egui::Rect, a: f32) {
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("pc_glass")));
    let k = |v: f32| (v * a).clamp(0.0, 255.0) as u8;
    let mut y = m.top();
    while y < m.bottom() {
        p.line_segment([pos2(m.left(), y), pos2(m.right(), y)], egui::Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 0, 0, k(16.0))));
        y += 3.0;
    }
    // edge falloff
    for i in 0..10 {
        let f = i as f32 / 10.0;
        let r = m.shrink(f * 14.0);
        p.rect_stroke(r, 0.0, egui::Stroke::new(1.6, Color32::from_rgba_unmultiplied(0, 0, 0, k(40.0 * (1.0 - f)))), egui::StrokeKind::Inside);
    }
    // diagonal ceiling-light reflection, top left
    let n = 18;
    for i in 0..n {
        let f = i as f32 / n as f32;
        let w = m.width() * 0.42 * (1.0 - f);
        let r = egui::Rect::from_min_size(m.min, vec2(w, m.height() * 0.30 * (1.0 - f)));
        p.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(200, 220, 255, k(1.2)));
    }
}

fn header(ui: &mut Ui, sim: &Simulation, st: &mut DesktopUiState, snap: &UiSnapshot, close: &mut bool) {
    let waiting = sim.aircraft.iter().filter(|a| ops::status_of(a).waiting).count();
    // on a small monitor rect (computer docked beside the tutorial, low resolutions) drop the title block and the
    // ATIS chip so the tabs and the close button never overlap
    let compact = ui.available_width() < 900.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let (r, _) = ui.allocate_exact_size(vec2(26.0, 30.0), Sense::hover());
        paint_icon(ui.painter(), r.center(), 9.0, Icon::Plane, AMBER);
        ui.add_space(4.0);
        if !compact {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new(tracked("ATC WORKSTATION")).color(Color32::WHITE).strong().size(14.0));
                ui.label(RichText::new(format!("{}  {}", snap.airport_icao, snap.airport_city)).color(TEXT_MUTE).size(11.5));
            });
            ui.add_space(18.0);
        } else {
            ui.add_space(6.0);
        }
        for (t, label, badge) in [
            (AtcAppTab::Radar, "STARS Radar", None),
            (AtcAppTab::Strips, "Flight Strips", Some((waiting, AMBER))),
            (AtcAppTab::Atis, "ATIS", None),
            (AtcAppTab::Upgrades, "Upgrades", None),
            (AtcAppTab::Log, "ATC Log", None),
            (AtcAppTab::Comms, "Captions", None),
            (AtcAppTab::Save, "Save", None),
        ] {
            if tab(ui, st.atc_app == t, label, badge) {
                st.atc_app = t;
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if icon_button(ui, Icon::Close, "Return to the cab  [Tab]", false).clicked() {
                *close = true;
            }
            if !compact {
                chip(ui, &format!("ATIS {}", snap.atis_letter), CYAN);
            }
        });
    });
    rule(ui);
}

// ------------------------------------------------------------------ strips
fn strips_tab(ui: &mut Ui, sim: &Simulation, st: &mut DesktopUiState, snap: &UiSnapshot) {
    let avail = ui.available_size();
    let gap = 12.0;
    let col_w = ((avail.x - gap * 2.0) / 3.0).max(200.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (lane, title, hint) in [
            (Lane::Arrival, "Arrivals", "inbound and rolling out"),
            (Lane::Ground, "Ground", "gates, taxiways, pushback"),
            (Lane::Departure, "Departures", "holding, lining up, rolling"),
        ] {
            let mut list: Vec<(&crate::sim::AircraftSnapshot, &Aircraft)> = snap
                .aircraft
                .iter()
                .filter_map(|s| ops::find_ac(sim, s.id).map(|a| (s, a)))
                .filter(|(_, a)| ops::lane_of(a.phase) == lane)
                .collect();
            list.sort_by(|x, y| {
                let (sx, sy) = (ops::status_of(x.1), ops::status_of(y.1));
                sy.waiting.cmp(&sx.waiting).then(sy.sev.cmp(&sx.sev))
            });
            ui.allocate_ui_with_layout(vec2(col_w, avail.y), Layout::top_down(Align::Min), |ui| {
                ui.set_width(col_w);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).color(Color32::WHITE).strong().size(17.0));
                    chip(ui, &list.len().to_string(), AMBER);
                    ui.label(RichText::new(hint).color(TEXT_MUTE).size(12.0));
                });
                theme::rule(ui);
                egui::ScrollArea::vertical().id_salt(("strips", title)).auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_width(col_w - 8.0);
                    if list.is_empty() {
                        muted(ui, "No aircraft.");
                    }
                    for (s, a) in list {
                        strip_card(ui, sim, st, s, a);
                        ui.add_space(5.0);
                    }
                });
            });
        }
    });
}

fn strip_card(ui: &mut Ui, sim: &Simulation, st: &mut DesktopUiState, s: &crate::sim::AircraftSnapshot, a: &Aircraft) {
    let status = ops::status_of(a);
    let selected = st.selected_ac_id == Some(a.id);
    let rail = if a.emergency != crate::sim::aircraft::EmergencyKind::None {
        RED
    } else if status.waiting {
        status.sev.color()
    } else {
        Color32::from_rgb(90, 130, 160)
    };
    let fr = rail_frame(rail, if selected { 22 } else { 9 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new(&a.radio_callsign).color(Color32::WHITE).strong().size(16.5));
            ui.label(RichText::new(&s.aircraft_type).color(TEXT_DIM).monospace().size(12.5));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                chip(ui, &ops::phase_name(a.phase).to_uppercase(), if ops::is_airborne(a.phase) { CYAN } else { GREEN });
            });
        });
        if a.ctot_s.is_some() || a.spacing.is_some() {
            ui.horizontal(|ui| {
                if let Some(c) = a.ctot_s {
                    // same countdowns as the waiting list: to the window opening, then to it closing
                    let early = c > crate::sim::SLOT_EARLY_S;
                    let w = if early { (c - crate::sim::SLOT_EARLY_S).ceil() } else { (c + crate::sim::SLOT_LATE_S).max(0.0) } as u32;
                    let txt = format!("{} {}:{:02}", if early { "SLOT IN" } else { "SLOT OPEN" }, w / 60, w % 60);
                    chip(ui, &txt, if early { AMBER } else { RED });
                }
                if let Some((gap, ..)) = &a.spacing {
                    chip(ui, &format!("SPACING {:.0}s", gap.max(0.0)), RED);
                }
            });
        }
        let ap = sim.current_airport();
        let rwy = &ap.runways[a.assigned_runway % ap.runways.len()];
        ui.label(
            RichText::new(format!(
                "RWY {}   GATE {}   SQK {:04}   {} ft   {} kt",
                if a.runway_dir_b { rwy.designator_b } else { rwy.designator_a },
                crate::sim::taxinet::TaxiNet::gate_name(&a.assigned_gate_id),
                s.squawk,
                s.y_ft,
                s.speed_kts
            ))
            .color(TEXT_MUTE)
            .monospace()
            .size(11.5),
        );
        if !status.long.is_empty() {
            ui.horizontal_wrapped(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(15.0, 15.0), Sense::hover());
                paint_icon(ui.painter(), r.center(), 6.5, Icon::Warn, status.sev.color());
                ui.label(RichText::new(format!("Waiting: {}", status.long)).color(status.sev.color()).size(12.5));
            });
        }
        ui.add_space(3.0);
        ui.horizontal_wrapped(|ui| {
            for ac in ops::actions_for(sim, a) {
                if ui.add_enabled(ac.enabled, button(ac.label.clone(), ac.kind)).on_hover_text(&ac.tip).clicked() {
                    super::run_act(st, ac.act);
                }
            }
            if btn(ui, "Show on radar", Kind::Ghost).clicked() {
                st.selected_ac_id = Some(a.id);
                st.atc_app = AtcAppTab::Radar;
                st.radar.focus_request = Some(super::radar::FocusKind::Selected);
            }
        });
    });
    paint_rail(ui, fr.response.rect, rail);
}

// ------------------------------------------------------------------ ATIS
fn atis_tab(ui: &mut Ui, sim: &mut Simulation, snap: &UiSnapshot, dev: bool) {
    let w = (ui.available_width() - 14.0) * 0.5;
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(vec2(w, ui.available_height()), Layout::top_down(Align::Min), |ui| {
            ui.set_width(w);
            card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_label(ui, "Weather and daylight");
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "{} ATIS information {}.  {:?}.  Wind {:03} at {} kt.  Visibility {} m.  Altimeter {:.2} inHg.",
                        snap.airport_icao, snap.atis_letter, snap.weather, snap.wind_dir_deg, snap.wind_speed_kts, snap.visibility_m, snap.altimeter_inhg
                    ))
                    .color(TEXT)
                    .size(14.5),
                );
                ui.add_space(6.0);
                // wind on each runway in the direction it is used, against airliner limits
                {
                    use crate::data::airlines::AircraftType as T;
                    let ap = sim.current_airport();
                    let (xl, tl) = sim.wind_limits(T::A320);
                    let (lxl, _) = sim.wind_limits(T::C172);
                    egui::Grid::new("rwy_wind").num_columns(4).spacing(vec2(14.0, 2.0)).show(ui, |ui| {
                        for h in ["RUNWAY", "HEAD / TAIL", "CROSS", ""] {
                            ui.label(RichText::new(h).color(TEXT_MUTE).size(10.5).strong());
                        }
                        ui.end_row();
                        for (ri, rw) in ap.runways.iter().enumerate() {
                            let (head, cross) = sim.runway_wind(ri);
                            let bad_t = -head > tl;
                            let bad_x = cross > xl;
                            ui.label(RichText::new(rw.designator_a).monospace().color(TEXT).size(12.5));
                            let ht = if head >= 0.0 { format!("head {:.0} kt", head) } else { format!("tail {:.0} kt", -head) };
                            ui.label(RichText::new(ht).monospace().size(12.5).color(if bad_t { RED } else { TEXT_DIM }));
                            ui.label(RichText::new(format!("{:.0} kt", cross)).monospace().size(12.5).color(if bad_x { RED } else if cross > lxl { AMBER } else { TEXT_DIM }));
                            let note = if bad_t || bad_x { "airliners refuse" } else if cross > lxl { "light aircraft refuse" } else { "" };
                            ui.label(RichText::new(note).size(11.0).color(if bad_t || bad_x { RED } else { AMBER }));
                            ui.end_row();
                        }
                    });
                    muted(ui, &format!("Limits now: crosswind {:.0} kt (heavies {:.0}, light {:.0}), tailwind {:.0} kt. A crew only refuses when another runway is inside its limits.", xl, sim.wind_limits(T::B777).0, lxl, tl));
                }
                ui.add_space(8.0);
                if !dev {
                    let h = snap.time_of_day_hours;
                    muted(
                        ui,
                        &format!(
                            "Local time {:02}:{:02}. Weather and daylight change on their own during the shift; the ATIS letter advances when they do.",
                            h.floor() as u32 % 24,
                            ((h.fract()) * 60.0).floor() as u32
                        ),
                    );
                    return;
                }
                let mut hr = snap.time_of_day_hours;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Local hour").color(TEXT_DIM));
                    if ui.add(egui::Slider::new(&mut hr, 0.0..=23.9).fixed_decimals(1)).changed() {
                        sim.state.time_of_day_hours = hr;
                    }
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    for (label, wx) in [
                        ("Clear", WeatherType::Clear),
                        ("Cloudy", WeatherType::Cloudy),
                        ("Rain", WeatherType::Rain),
                        ("Fog", WeatherType::Fog),
                        ("Snow", WeatherType::Snow),
                        ("Storm", WeatherType::Thunderstorm),
                    ] {
                        let on = sim.state.weather == wx;
                        if ui.add(button(label, if on { Kind::Primary } else { Kind::Ghost })).clicked() {
                            sim.state.weather = wx;
                            sim.state.advance_atis();
                        }
                    }
                });
            });
        });
        ui.allocate_ui_with_layout(vec2(w, ui.available_height()), Layout::top_down(Align::Min), |ui| {
            ui.set_width(w);
            card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                if !dev {
                    section_label(ui, "Active emergencies");
                    ui.add_space(4.0);
                    match &snap.active_disaster {
                        None => muted(ui, "None. Emergencies arrive on their own and show red on the radar."),
                        Some(d) => {
                            ui.label(RichText::new(d).color(RED).strong());
                        }
                    }
                    ui.add_space(6.0);
                    muted(ui, "Developer tools (Settings) unlock the time, weather and emergency trigger controls.");
                    return;
                }
                section_label(ui, "Emergency and disaster simulator");
                ui.add_space(4.0);
                muted(ui, "Trigger a scenario to test your handling. Aircraft with emergencies show red on the radar.");
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    for (label, kind) in [
                        ("Engine fire", DisasterKind::EngineFire),
                        ("Gear fault", DisasterKind::GearMalfunction),
                        ("Medical", DisasterKind::MedicalEmergency),
                        ("Radio blackout", DisasterKind::RadioBlackout),
                        ("Dropped bag FOD", DisasterKind::DroppedBagRunway),
                        ("Power outage", DisasterKind::TowerPowerOutage),
                        ("Microburst", DisasterKind::Microburst),
                    ] {
                        if btn(ui, label, Kind::Danger).clicked() {
                            sim.trigger_disaster(kind);
                        }
                    }
                });
            });
        });
    });
}

// ------------------------------------------------------------------ upgrades + airports
fn upgrades_tab(ui: &mut Ui, sim: &mut Simulation, st: &mut DesktopUiState, snap: &UiSnapshot) {
    let w = (ui.available_width() - 14.0) * 0.5;
    let h = ui.available_height();
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(vec2(w, h), Layout::top_down(Align::Min), |ui| {
            ui.set_width(w);
            ui.horizontal(|ui| {
                section_label(ui, "Tower upgrades");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(format!("Budget  ${}", snap.budget)).color(GREEN).monospace().strong().size(14.0));
                });
            });
            if !st.status_msg.is_empty() {
                ui.label(RichText::new(&st.status_msg).color(AMBER_SOFT).size(12.5));
            }
            egui::ScrollArea::vertical().id_salt("upg_scroll").auto_shrink([false, false]).show(ui, |ui| {
                for def in UPGRADES {
                    let lvl = snap.upgrades.iter().find(|(id, _)| *id == def.id).map(|(_, l)| *l).unwrap_or(0);
                    card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(def.name).color(Color32::WHITE).strong().size(15.0));
                            pips(ui, ((lvl as f32 / def.max_level.max(1) as f32) * 5.0).round() as u8, AMBER);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if let Some(cost) = upgrade_cost(def.id, lvl) {
                                    let can = snap.budget >= cost;
                                    if btn_on(ui, can, format!("Buy  ${cost}"), Kind::Primary).clicked() {
                                        st.status_msg = match sim.state.buy_upgrade(def.id) {
                                            Ok(_) => String::new(),
                                            Err(e) => e,
                                        };
                                    }
                                } else {
                                    chip(ui, "MAXED", GREEN);
                                }
                            });
                        });
                        ui.label(RichText::new(format!("Level {}/{}   {}", lvl, def.max_level, def.description)).color(TEXT_MUTE).size(12.5));
                    });
                    ui.add_space(4.0);
                }
            });
        });
        ui.allocate_ui_with_layout(vec2(w, h), Layout::top_down(Align::Min), |ui| {
            ui.set_width(w);
            section_label(ui, "Transfer to another airport");
            egui::ScrollArea::vertical().id_salt("apt_scroll").auto_shrink([false, false]).show(ui, |ui| {
                for ap in all_airports() {
                    let unlocked = snap.unlocked_airports.iter().any(|x| x == ap.icao);
                    let current = snap.airport_icao == ap.icao;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(ap.icao).color(if current { AMBER } else { Color32::WHITE }).monospace().strong().size(13.5));
                        ui.label(RichText::new(format!("{}, {}   {} RWY", ap.city, ap.country, ap.runways.len())).color(TEXT_DIM).size(13.0));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let txt = if current {
                                "Active".to_string()
                            } else if unlocked {
                                "Transfer".to_string()
                            } else {
                                format!("Unlock  ${}", ap.unlock_cost)
                            };
                            if btn_on(ui, !current, txt, if unlocked { Kind::Info } else { Kind::Ghost }).clicked()
                                && sim.state.unlock_or_transfer_airport(ap.icao).is_ok()
                            {
                                sim.rebuild_for_current_airport();
                                sim.tower.start_tower_entry_cutscene();
                                sim.tower.computer_open = false;
                            }
                        });
                    });
                }
            });
        });
    });
}

// ------------------------------------------------------------------ log
fn log_tab(ui: &mut Ui, sim: &Simulation) {
    use crate::state::LogKind;
    let stt = &sim.state.stats;
    ui.horizontal_wrapped(|ui| {
        chip(ui, &format!("REPUTATION {:.0}", sim.state.profile.reputation), GREEN);
        chip(ui, &format!("INSTRUCTIONS {}", stt.clearances), CYAN);
        chip(ui, &format!("GO-AROUNDS {}", stt.go_arounds), AMBER);
        chip(ui, &format!("INCIDENTS {}", stt.incidents), RED);
        chip(ui, &format!("PAX DELAY {:.0} MIN", stt.delays_s / 60.0), TEXT_DIM);
    });
    rule(ui);
    if sim.state.log.is_empty() {
        muted(ui, "Nothing logged yet. Aircraft will call you; answer with clearances from the radar or the flight strips.");
    }
    egui::ScrollArea::vertical().id_salt("log_scroll").stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
        for e in &sim.state.log {
            let (tag, col) = match e.kind {
                LogKind::Info => ("INFO", Color32::from_rgb(150, 170, 190)),
                LogKind::Instruction => ("TWR", CYAN),
                LogKind::Request => ("REQ", Color32::from_rgb(240, 220, 120)),
                LogKind::Warning => ("WARN", Color32::from_rgb(255, 170, 70)),
                LogKind::Incident => ("INCD", RED),
                LogKind::Score => ("DONE", GREEN),
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&e.clock).monospace().size(11.5).color(TEXT_MUTE));
                let (r, _) = ui.allocate_exact_size(vec2(40.0, 16.0), Sense::hover());
                ui.painter().rect_filled(r, 2.0, rgba(col, 28));
                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, tag, egui::FontId::monospace(11.0), col);
                if !e.callsign.is_empty() {
                    ui.label(RichText::new(&e.callsign).strong().size(13.0).color(Color32::WHITE));
                }
                ui.label(RichText::new(&e.text).size(13.0).color(col));
            });
        }
    });
}

fn comms_tab(ui: &mut Ui, snap: &UiSnapshot) {
    egui::ScrollArea::vertical().id_salt("comms_scroll").auto_shrink([false, false]).show(ui, |ui| {
        for cap in &snap.caption_history {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&cap.timestamp_str).monospace().size(11.5).color(TEXT_MUTE));
                chip(ui, &cap.channel, if cap.channel == "RADIO" { GREEN } else { AMBER });
                ui.label(RichText::new(format!("[{}]", cap.badge)).monospace().size(11.5).color(TEXT_DIM));
                ui.label(RichText::new(format!("{}:", cap.speaker)).strong().color(Color32::from_rgb(147, 197, 253)));
                ui.label(RichText::new(&cap.text).color(TEXT));
            });
        }
    });
}

fn save_tab(
    ui: &mut Ui,
    sim: &mut Simulation,
    st: &mut DesktopUiState,
    save_disk_fn: &mut dyn FnMut(&Simulation) -> Result<String, String>,
    load_disk_fn: &mut dyn FnMut(&mut Simulation) -> Result<(), String>,
) {
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width().min(900.0));
        section_label(ui, "Save and load");
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if btn(ui, "Save to disk", Kind::Primary).clicked() {
                st.status_msg = match save_disk_fn(sim) {
                    Ok(path) => format!("Saved to {path}"),
                    Err(e) => e,
                };
            }
            if btn(ui, "Load local save", Kind::Ghost).clicked() {
                st.status_msg = match load_disk_fn(sim) {
                    Ok(()) => "Loaded save from disk.".to_string(),
                    Err(e) => e,
                };
            }
            if btn(ui, "Generate DFL1 code", Kind::Ghost).clicked() {
                st.save_code_buf = sim.state.export_save_code();
                st.status_msg = "Generated portable DFL1 save code.".to_string();
            }
            if btn(ui, "Import code", Kind::Info).clicked() {
                let code = st.save_code_buf.trim().to_string();
                st.status_msg = match sim.state.import_save_code(&code) {
                    Ok(()) => {
                        sim.rebuild_for_current_airport();
                        "Save code imported.".to_string()
                    }
                    Err(e) => e,
                };
            }
        });
        ui.add_space(6.0);
        ui.add(egui::TextEdit::multiline(&mut st.save_code_buf).desired_rows(6).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace));
        if !st.status_msg.is_empty() {
            ui.label(RichText::new(&st.status_msg).color(AMBER_SOFT));
        }
        muted(ui, "The difficulty setting and UI scale are stored separately in settings and apply to every save.");
    });
    let _ = pos2(0.0, 0.0);
}
