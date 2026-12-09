use crate::data::airlines::RegionTag;
use crate::data::airports::all_airports;
use crate::sim::disasters::DisasterKind;
use crate::sim::tower::{CutsceneKind, InteractableId};
use crate::sim::{AircraftSnapshot, AtcCommand, Simulation, UiSnapshot};
use crate::state::story::WeatherType;
use crate::state::upgrades::{upgrade_cost, UPGRADES};
use crate::state::GameMode;
use crate::render::globe::{dir_of, latlon_of, GlobeView, FOV_TAN};
use egui::{Align, Color32, CornerRadius, FontId, Layout, Pos2, RichText, Stroke, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LandingTab {
    Story,
    Freeform,
    Load,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtcAppTab {
    Radar,
    Strips,
    Atis,
    Upgrades,
    Comms,
    Log,
    Save,
}

pub struct DesktopUiState {
    pub landing_tab: LandingTab,
    pub region_filter: Option<RegionTag>,
    pub selected_freeform_icao: String,
    pub freeform_hour: f32,
    pub freeform_weather: WeatherType,
    pub atc_app: AtcAppTab,
    pub selected_ac_id: Option<u32>,
    pub selected_rwy_idx: usize,
    pub save_code_buf: String,
    pub status_msg: String,
    pub radar_sweep: f32,
    pub ending_dismissed: bool,
    pub globe: GlobeView,
    pub globe_open: bool,
    /// current tutorial step (None = tutorial not running)
    pub tutorial: Option<usize>,
    /// airport the globe is currently flying towards (+ whether it starts a fresh freeform shift)
    pub globe_launch: Option<(String, bool)>,
    pub globe_glide: Option<(f32, f32)>,
}

impl Default for DesktopUiState {
    fn default() -> Self {
        Self {
            landing_tab: LandingTab::Story,
            region_filter: None,
            selected_freeform_icao: "KSFO".to_string(),
            freeform_hour: 17.25,
            freeform_weather: WeatherType::Clear,
            atc_app: AtcAppTab::Radar,
            selected_ac_id: None,
            selected_rwy_idx: 0,
            save_code_buf: String::new(),
            status_msg: String::new(),
            radar_sweep: 0.0,
            ending_dismissed: false,
            globe: GlobeView::default(),
            globe_open: false,
            tutorial: None,
            globe_launch: None,
            globe_glide: None,
        }
    }
}

pub fn apply_yosemite_theme(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Light);
    let mut style = (*ctx.style_of(egui::Theme::Light)).clone();
    let mut visuals = egui::Visuals::light();
    visuals.window_fill = Color32::from_rgba_unmultiplied(245, 249, 255, 212);
    visuals.panel_fill = Color32::from_rgba_unmultiplied(242, 246, 253, 200);
    visuals.window_corner_radius = CornerRadius::same(11);
    visuals.window_stroke = Stroke::new(1.0, Color32::from_rgba_unmultiplied(20, 30, 48, 70));
    visuals.selection.bg_fill = Color32::from_rgb(26, 122, 255);
    visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.inactive.bg_fill = Color32::from_rgba_unmultiplied(248, 251, 255, 215);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgba_unmultiplied(238, 243, 252, 205);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
    visuals.widgets.hovered.bg_fill = Color32::from_rgba_unmultiplied(218, 236, 255, 240);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgba_unmultiplied(210, 232, 255, 240);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    visuals.widgets.active.bg_fill = Color32::from_rgb(22, 108, 235);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);
    style.visuals = visuals;
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.scroll = egui::style::ScrollStyle {
        floating: true,
        bar_width: 9.0,
        floating_width: 5.0,
        floating_allocated_width: 4.0,
        handle_min_length: 28.0,
        bar_inner_margin: 4.0,
        bar_outer_margin: 3.0,
        ..egui::style::ScrollStyle::floating()
    };
    ctx.set_style_of(egui::Theme::Light, style);
}

fn aqua_primary_button(text: impl Into<String>) -> egui::Button<'static> {
    let s: String = text.into();
    egui::Button::new(RichText::new(s).color(Color32::WHITE).strong())
        .fill(Color32::from_rgb(22, 118, 248))
        .stroke(Stroke::new(1.0, Color32::from_rgb(10, 75, 178)))
        .corner_radius(CornerRadius::same(7))
}

fn aqua_green_button(text: impl Into<String>) -> egui::Button<'static> {
    let s: String = text.into();
    egui::Button::new(RichText::new(s).color(Color32::WHITE).strong())
        .fill(Color32::from_rgb(28, 165, 58))
        .stroke(Stroke::new(1.0, Color32::from_rgb(15, 105, 34)))
        .corner_radius(CornerRadius::same(7))
}

fn aqua_danger_button(text: impl Into<String>) -> egui::Button<'static> {
    let s: String = text.into();
    egui::Button::new(RichText::new(s).color(Color32::WHITE).strong())
        .fill(Color32::from_rgb(218, 42, 36))
        .stroke(Stroke::new(1.0, Color32::from_rgb(145, 22, 18)))
        .corner_radius(CornerRadius::same(7))
}

#[allow(clippy::too_many_arguments)]
pub fn draw_desktop_ui(
    root_ui: &mut egui::Ui,
    sim: &mut Simulation,
    ui_state: &mut DesktopUiState,
    fps: f32,
    save_disk_fn: &mut dyn FnMut(&Simulation) -> Result<String, String>,
    load_disk_fn: &mut dyn FnMut(&mut Simulation) -> Result<(), String>,
    toggle_fullscreen_req: &mut bool,
    dt: f32,
) {
    let ctx = root_ui.ctx().clone();
    ui_state.radar_sweep = (ui_state.radar_sweep + dt * 1.4) % std::f32::consts::TAU;
    let rect = ctx.content_rect();
    let aspect = (rect.width() / rect.height().max(1.0)).clamp(0.4, 4.0);
    let snap = sim.ui_snapshot_with_aspect(aspect);

    // 1. Top OS X Yosemite Frosted Menu Bar
    let menubar_h = if snap.mode == GameMode::Landing { 0.0 } else { 28.0 };
    egui::Panel::top("yosemite_menubar")
        .exact_size(menubar_h)
        .frame(
            egui::Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(248, 251, 255, 205))
                .inner_margin(egui::Margin::symmetric(12, 4))
                .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(15, 23, 42, 42))),
        )
        .show(root_ui, |ui| {
            if menubar_h == 0.0 {
                return;
            }
            ui.horizontal_centered(|ui| {
                ui.label(RichText::new("✈ dasFluglotsen").strong().size(13.0));
                ui.label(
                    RichText::new("Desktop Ultra")
                        .color(Color32::from_rgb(12, 74, 168))
                        .background_color(Color32::from_rgba_unmultiplied(26, 122, 255, 36))
                        .size(11.0)
                        .strong(),
                );
                ui.separator();
                ui.label(format!("Tower: {}", snap.airport_icao));
                if snap.mode != GameMode::Landing {
                    if ui.button("ATC Computer [Tab]").clicked() {
                        sim.tower.computer_open = !sim.tower.computer_open;
                    }
                    if ui.button("Main Menu").clicked() {
                        let _ = save_disk_fn(sim);
                        sim.state.mode = GameMode::Landing;
                        sim.tower.computer_open = false;
                        sim.tower.cutscene = CutsceneKind::None;
                    }
                }
                if snap.mode != GameMode::Landing {
                    let lbl = if ui_state.globe_open { "🌍 Close Globe" } else { "🌍 Globe" };
                    if ui.button(lbl).clicked() {
                        ui_state.globe_open = !ui_state.globe_open;
                        ui_state.globe_launch = None;
                        ui_state.globe.fly = None;
                        if ui_state.globe_open {
                            if let Some((la, lo)) = latlon_of(&snap.airport_icao) {
                                ui_state.globe.lat = la;
                                ui_state.globe.lon = lo;
                                ui_state.globe.dist = 2.6;
                                ui_state.globe.selected = all_airports().iter().position(|a| a.icao == snap.airport_icao);
                            }
                            sim.tower.computer_open = false;
                        }
                    }
                }
                if ui.button("Fullscreen [F11]").clicked() {
                    *toggle_fullscreen_req = true;
                }
                let swear_lbl = if snap.swearing_enabled { "🤬 Swearing: ON" } else { "😇 Swearing: OFF" };
                if ui.button(swear_lbl).clicked() {
                    sim.toggle_swearing();
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(format!("{:.0} FPS", fps)).monospace().size(11.5));
                    ui.separator();
                    ui.label(RichText::new(&snap.time_str).strong().size(12.0));
                    ui.separator();
                    ui.label(format!("{:?} • {}kt", snap.weather, snap.wind_speed_kts));
                    ui.separator();
                    ui.label(format!("ATIS {} • {:.2}\"", snap.atis_letter, snap.altimeter_inhg));
                    ui.separator();
                    ui.label(
                        RichText::new(&snap.backend_name)
                            .color(Color32::from_rgb(8, 86, 36))
                            .strong()
                            .size(11.0),
                    );
                });
            });
        });

    // 2. Globe (startup + in-game airport picker)
    if snap.mode == GameMode::Landing || ui_state.globe_open {
        let landing = snap.mode == GameMode::Landing;
        let done = ui_state.globe.update(dt, landing && ui_state.globe_launch.is_none() && ui_state.globe.selected.is_none());
        if let Some((tla, tlo)) = ui_state.globe_glide {
            let g = &mut ui_state.globe;
            let mut dl = tlo - g.lon;
            while dl > 180.0 { dl -= 360.0; }
            while dl < -180.0 { dl += 360.0; }
            let k = (dt * 3.5).min(1.0);
            g.lon += dl * k;
            g.lat += (tla - g.lat) * k;
            if dl.abs() < 0.2 && (tla - g.lat).abs() < 0.2 {
                ui_state.globe_glide = None;
            }
        }
        if let Some(icao) = done {
            let fresh = ui_state.globe_launch.take().map(|(_, f)| f).unwrap_or(false);
            ui_state.globe_open = false;
            if fresh {
                sim.start_freeform(&icao, Some(ui_state.freeform_hour), Some(ui_state.freeform_weather));
            } else if sim.state.unlock_or_transfer_airport(&icao).is_ok() {
                sim.rebuild_for_current_airport();
                sim.tower.start_tower_entry_cutscene();
                sim.tower.computer_open = false;
            }
            ui_state.globe.fade = 0.0;
        }
        draw_globe_layer(&ctx, ui_state, &snap, landing);
        if landing {
            draw_landing_window(&ctx, sim, ui_state, load_disk_fn);
        } else {
            draw_globe_panel(&ctx, sim, ui_state, &snap);
        }
        return;
    }

    // 3. Anamorphic 2.39:1 Cinema Cutscene Overlay
    if snap.cutscene != CutsceneKind::None {
        let screen = ctx.input(|i| i.content_rect());
        let now = ctx.input(|i| i.time) as f32;
        let el = snap.cutscene_elapsed_s;
        let total = snap.cutscene_total_s.max(0.1);
        // Letterbox bars slide in over the first ~0.9s and retract over the last ~0.5s.
        let bar_full = ((screen.height() - screen.width() / 2.39) * 0.5).clamp(52.0, screen.height() * 0.2);
        let bars_in = cine_ease(el / 0.9);
        let bars_out = cine_ease((total - el) / 0.5);
        let bar_h = (bar_full * bars_in.min(bars_out)).max(0.0);

        // Fullscreen dip-to-black veil drawn on Background layer so it fades the 3D world under the letterbox bars
        if snap.cutscene_fade > 0.01 {
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Background,
                egui::Id::unique("cutscene_fade_veil"),
            ));
            let alpha = (snap.cutscene_fade.clamp(0.0, 1.0) * 255.0) as u8;
            painter.rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(4, 6, 10, alpha));
        }

        let skip_requested = ctx.input(|i| i.key_pressed(egui::Key::Space));
        let shot_n = snap.cutscene_shot_idx as usize;
        let shot_total_n = snap.cutscene_shot_count as usize;
        let mut do_skip = skip_requested;

        egui::Panel::top("cutscene_top")
            .exact_size(bar_h)
            .frame(
                egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(4, 6, 10, 250))
                    .inner_margin(egui::Margin::symmetric(24, 8))
                    .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 18))),
            )
            .show(root_ui, |ui| {
                if bar_h < 36.0 {
                    return;
                }
                ui.horizontal_centered(|ui| {
                    let rec_on = (now * 1.6).fract() < 0.65;
                    ui.label(
                        RichText::new("\u{25cf} REC")
                            .color(if rec_on { Color32::from_rgb(239, 68, 68) } else { Color32::from_rgb(110, 40, 40) })
                            .monospace()
                            .strong()
                            .size(11.0),
                    );
                    egui::Frame::NONE
                        .fill(Color32::from_rgba_unmultiplied(30, 41, 59, 230))
                        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(148, 163, 184, 75)))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(egui::Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("CAM {:02}/{:02} \u{2022} {}", shot_n, shot_total_n, snap.cutscene_shot_tag))
                                    .color(Color32::from_rgb(186, 230, 253))
                                    .monospace()
                                    .strong()
                                    .size(11.0),
                            );
                        });
                    ui.add_space(6.0);
                    ui.label(RichText::new(&snap.cutscene_title).color(Color32::WHITE).strong().size(13.5));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Skip Cutscene [Space] >>").clicked() {
                            do_skip = true;
                        }
                        let frames = (el * 24.0) as u32;
                        ui.label(
                            RichText::new(format!("TC {:02}:{:02}:{:02}", frames / 1440, (frames / 24) % 60, frames % 24))
                                .color(Color32::from_rgb(148, 163, 184))
                                .monospace()
                                .size(11.0),
                        );
                    });
                });
            });

        egui::Panel::bottom("cutscene_bottom")
            .exact_size(bar_h)
            .frame(
                egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(4, 6, 10, 250))
                    .inner_margin(egui::Margin::symmetric(24, 8))
                    .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 18))),
            )
            .show(root_ui, |ui| {
                if bar_h < 36.0 {
                    return;
                }
                ui.vertical_centered(|ui| {
                    let bar_w = (ui.available_width() * 0.56).clamp(240.0, 620.0);
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 4.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, 2.0, Color32::from_rgba_unmultiplied(255, 255, 255, 34));
                    let fill_rect = egui::Rect::from_min_size(
                        rect.min,
                        Vec2::new(rect.width() * snap.cutscene_progress.clamp(0.0, 1.0), rect.height()),
                    );
                    ui.painter().rect_filled(fill_rect, 2.0, Color32::from_rgb(56, 189, 248));
                    // shot boundary ticks
                    for &c in &snap.cutscene_cuts {
                        let x = rect.left() + rect.width() * c;
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(Pos2::new(x - 1.0, rect.top() - 2.0), Vec2::new(2.0, 8.0)),
                            0.0,
                            Color32::from_rgba_unmultiplied(4, 6, 10, 230),
                        );
                    }
                    ui.add_space(7.0);
                    ui.label(
                        RichText::new(&snap.cutscene_subtitle)
                            .color(Color32::from_rgb(241, 245, 249))
                            .size(14.5),
                    );
                });
            });

        draw_cutscene_fx(&ctx, &snap, screen, bar_h, now);

        if do_skip {
            if sim.tower.cutscene == CutsceneKind::TowerShuttle {
                let count = sim.current_airport().towers.len();
                let target = sim.tower.shuttle_target_tower % count;
                sim.state.current_tower_idx = target;
                let cr = sim.current_airport().towers[target].cab_radius_m;
                sim.tower.sync_to_cab_radius(cr);
            }
            sim.tower.elevator_door_open = 0.0;
            sim.tower.cutscene = CutsceneKind::None;
        }
    } else if !snap.computer_open {
        // 4. First-Person Tower HUD + 3D World Aircraft Spatial Tags & Direct Clearance Bar
        draw_tower_hud(&ctx, sim, ui_state, &snap);
        crate::tutorial::draw(&ctx, &mut ui_state.tutorial, sim.tower.computer_open);
    }

    // 5. Interactive ATC Computer Window
    if snap.computer_open {
        draw_atc_computer(&ctx, sim, ui_state, &snap, save_disk_fn, load_disk_fn);
    }

    // 6. Story Ending Celebration Modal
    if snap.story_ending_triggered && !ui_state.ending_dismissed {
        egui::Window::new("Career Finale Complete!")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(&ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.heading("Chief Air Traffic Controller");
                    ui.label("All 7 Story Chapters completed — all 28 global airports unlocked!");
                    ui.separator();
                    ui.label(format!(
                        "Landings: {} | Takeoffs: {} | Emergencies: {} | Bags Rescued: {}",
                        snap.total_landings,
                        snap.total_takeoffs,
                        snap.total_emergencies_handled,
                        snap.total_bags_rescued
                    ));
                    ui.label(format!("Final Reputation: {:.0}%", snap.reputation));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Replay Ending Flyover").clicked() {
                            sim.tower.start_story_ending_cutscene();
                            ui_state.ending_dismissed = true;
                        }
                        if ui.add(aqua_primary_button("Continue in Freeform")).clicked() {
                            ui_state.ending_dismissed = true;
                        }
                    });
                });
            });
    }

    // 7. Bottom Smoked-Glass Captions Overlay
    if !snap.active_captions.is_empty() {
        let cap_y = if snap.cutscene != CutsceneKind::None { -84.0 } else { -14.0 };
        egui::Area::new(egui::Id::unique("captions_overlay"))
            .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, cap_y))
            .interactable(false)
            .show(&ctx, |ui| {
                ui.set_max_width(780.0);
                for cap in &snap.active_captions {
                    let bg = if cap.interrupted {
                        Color32::from_rgba_unmultiplied(58, 30, 12, 215)
                    } else if matches!(cap.category, crate::state::captions::CaptionCategory::Emergency) {
                        Color32::from_rgba_unmultiplied(72, 14, 20, 220)
                    } else {
                        Color32::from_rgba_unmultiplied(16, 22, 34, 205)
                    };
                    egui::Frame::NONE
                        .fill(bg)
                        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 58)))
                        .corner_radius(CornerRadius::same(9))
                        .inner_margin(egui::Margin::symmetric(12, 7))
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                let ch_col = if cap.channel == "RADIO" {
                                    Color32::from_rgb(110, 231, 183)
                                } else {
                                    Color32::from_rgb(253, 230, 138)
                                };
                                ui.label(RichText::new(&cap.channel).color(ch_col).monospace().strong().size(11.0));
                                ui.label(
                                    RichText::new(format!("[{}]", cap.badge))
                                        .color(Color32::from_rgb(215, 225, 240))
                                        .monospace()
                                        .size(11.0),
                                );
                                ui.label(
                                    RichText::new(format!("{}:", cap.speaker))
                                        .color(Color32::from_rgb(147, 197, 253))
                                        .strong(),
                                );
                                ui.label(RichText::new(&cap.text).color(Color32::WHITE));
                            });
                        });
                }
            });
    }
}

fn tracked(s: &str) -> String {
    s.chars().map(|c| c.to_string()).collect::<Vec<_>>().join("\u{200A}")
}

fn dark_visuals() -> egui::Visuals {
    let mut v = egui::Visuals::dark();
    let amber = Color32::from_rgb(255, 176, 32);
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = Color32::from_rgba_unmultiplied(10, 14, 22, 215);
    v.selection.bg_fill = Color32::from_rgba_unmultiplied(255, 176, 32, 60);
    v.selection.stroke = Stroke::new(1.0, amber);
    v.widgets.inactive.weak_bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 14);
    v.widgets.inactive.bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 18);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgba_unmultiplied(255, 176, 32, 40);
    v.widgets.hovered.bg_fill = Color32::from_rgba_unmultiplied(255, 176, 32, 50);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, amber);
    v.widgets.active.bg_fill = amber;
    v.widgets.active.weak_bg_fill = amber;
    v.widgets.inactive.corner_radius = CornerRadius::same(2);
    v.widgets.hovered.corner_radius = CornerRadius::same(2);
    v.widgets.active.corner_radius = CornerRadius::same(2);
    v
}

fn cta_button(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(tracked(&text.to_uppercase())).color(Color32::from_rgb(14, 16, 22)).strong().size(14.0))
        .fill(Color32::from_rgb(255, 176, 32))
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(2))
}

fn menu_item(ui: &mut egui::Ui, title: &str, sub: &str, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(330.0, 62.0), egui::Sense::click());
    let t = ui.ctx().animate_bool_with_time(resp.id, resp.hovered() || selected, 0.12);
    let amber = Color32::from_rgb(255, 176, 32);
    let p = ui.painter();
    if t > 0.0 {
        let a = (t * 34.0) as u8;
        p.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(255, 255, 255, a));
        p.rect_filled(egui::Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())), 0.0, amber.gamma_multiply(t.max(if selected { 1.0 } else { 0.0 })));
    }
    let x = rect.min.x + 18.0 + t * 6.0;
    let col = if selected || resp.hovered() { Color32::WHITE } else { Color32::from_rgb(190, 198, 212) };
    p.text(egui::pos2(x, rect.min.y + 22.0), egui::Align2::LEFT_CENTER, tracked(&title.to_uppercase()), egui::FontId::proportional(20.0), col);
    p.text(egui::pos2(x, rect.min.y + 45.0), egui::Align2::LEFT_CENTER, sub, egui::FontId::proportional(12.0), Color32::from_rgb(130, 140, 158));
    resp
}

fn draw_landing_window(
    ctx: &egui::Context,
    sim: &mut Simulation,
    ui_state: &mut DesktopUiState,
    load_disk_fn: &mut dyn FnMut(&mut Simulation) -> Result<(), String>,
) {
    let screen = ctx.content_rect();
    let amber = Color32::from_rgb(255, 176, 32);
    // cinematic vignette: dark on the left where the menu sits, soft top/bottom bars
    {
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("menu_vignette")));
        let mut mesh = egui::Mesh::default();
        let (l, r, t, b) = (screen.min.x, screen.min.x + screen.width() * 0.62, screen.min.y, screen.max.y);
        let c0 = Color32::from_rgba_unmultiplied(4, 7, 12, 235);
        let c1 = Color32::from_rgba_unmultiplied(4, 7, 12, 0);
        for (x, y, c) in [(l, t, c0), (r, t, c1), (r, b, c1), (l, b, c0)] {
            mesh.colored_vertex(egui::pos2(x, y), c);
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(mesh);
        let h = 90.0;
        for (y0, y1, a0, a1) in [(t, t + h, 200u8, 0u8), (b - h, b, 0u8, 210u8)] {
            let mut m = egui::Mesh::default();
            for (y, a) in [(y0, a0), (y0, a0), (y1, a1), (y1, a1)] {
                let _ = (y, a);
            }
            m.colored_vertex(egui::pos2(l, y0), Color32::from_rgba_unmultiplied(3, 5, 9, a0));
            m.colored_vertex(egui::pos2(screen.max.x, y0), Color32::from_rgba_unmultiplied(3, 5, 9, a0));
            m.colored_vertex(egui::pos2(screen.max.x, y1), Color32::from_rgba_unmultiplied(3, 5, 9, a1));
            m.colored_vertex(egui::pos2(l, y1), Color32::from_rgba_unmultiplied(3, 5, 9, a1));
            m.add_triangle(0, 1, 2);
            m.add_triangle(0, 2, 3);
            painter.add(m);
        }
        painter.text(
            egui::pos2(screen.min.x + 40.0, screen.max.y - 26.0),
            egui::Align2::LEFT_CENTER,
            "ALPHA 0.1.0  \u{2022}  28 REAL AIRPORTS  \u{2022}  MAP DATA \u{00A9} OPENSTREETMAP CONTRIBUTORS",
            egui::FontId::proportional(11.0),
            Color32::from_rgb(120, 130, 148),
        );
    }

    // wordmark + menu column
    egui::Area::new(egui::Id::new("menu_column"))
        .anchor(egui::Align2::LEFT_CENTER, Vec2::new(56.0, -30.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            *ui.visuals_mut() = dark_visuals();
            ui.set_width(340.0);
            ui.label(RichText::new(tracked("ATC CAREER SIMULATOR")).color(amber).size(11.0).strong());
            ui.add_space(4.0);
            ui.label(RichText::new("DAS").color(Color32::WHITE).size(30.0).strong());
            ui.add(egui::Label::new(RichText::new("FLUGLOTSEN").color(Color32::WHITE).size(44.0).strong()).extend());
            let (r, _) = ui.allocate_exact_size(Vec2::new(330.0, 3.0), egui::Sense::hover());
            ui.painter().rect_filled(egui::Rect::from_min_size(r.min, Vec2::new(96.0, 3.0)), 0.0, amber);
            ui.add_space(22.0);
            for (tab, title, sub) in [
                (LandingTab::Story, "Career Story", "Seven chapters, Lapland to Atlanta"),
                (LandingTab::Freeform, "Free Shift", "Pick any airport on the globe"),
                (LandingTab::Load, "Load Game", "Resume a save or import a code"),
            ] {
                if tab == LandingTab::Load {
                    if menu_item(ui, "Tutorial", "Guided first shift at San Francisco", false).clicked() {
                        sim.start_freeform("KSFO", Some(14.0), Some(WeatherType::Clear));
                        ui_state.tutorial = Some(0);
                    }
                }
                if menu_item(ui, title, sub, ui_state.landing_tab == tab).clicked() {
                    ui_state.landing_tab = tab;
                }
            }
        });

    // detail panel
    egui::Area::new(egui::Id::new("menu_detail"))
        .anchor(egui::Align2::LEFT_CENTER, Vec2::new(430.0, -30.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            *ui.visuals_mut() = dark_visuals();
            egui::Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(8, 12, 20, 205))
                .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 28)))
                .inner_margin(egui::Margin::same(20))
                .corner_radius(CornerRadius::same(3))
                .show(ui, |ui| {
                    ui.set_width(450.0);
                    ui.set_min_height(430.0);
                    let heading = match ui_state.landing_tab {
                        LandingTab::Story => "CAREER STORY",
                        LandingTab::Freeform => "FREE SHIFT",
                        LandingTab::Load => "LOAD GAME",
                    };
                    ui.label(RichText::new(tracked(heading)).color(amber).size(13.0).strong());
                    ui.add_space(8.0);
            match ui_state.landing_tab {
                LandingTab::Story => {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.set_max_width(260.0);
                                ui.label(RichText::new("Career Story Campaign (7 Chapters -> Grand Finale)").strong().size(15.0));
                                ui.label(
                                    "Begin in Arctic Lapland (ESUP Pajala) beneath the Aurora Borealis, advance through San Diego, Geneva, San Francisco's simultaneous landings, Kai Tak's Kowloon approach, London Heathrow, and finish in Atlanta!",
                                );
                            });
                            if ui.add_sized([180.0, 44.0], cta_button("Start Story")).clicked() {
                                sim.start_story();
                            }
                        });
                    });
                }
                LandingTab::Freeform => {
                    ui.horizontal_wrapped(|ui| {
                        for (label, tag) in [
                            ("All (28)", None),
                            ("US", Some(RegionTag::US)),
                            ("UK", Some(RegionTag::UK)),
                            ("Sweden", Some(RegionTag::Sweden)),
                            ("Swiss", Some(RegionTag::Switzerland)),
                            ("Germany", Some(RegionTag::Germany)),
                            ("India", Some(RegionTag::India)),
                            ("China/HK", Some(RegionTag::ChinaHK)),
                        ] {
                            if ui.selectable_label(ui_state.region_filter == tag, label).clicked() {
                                ui_state.region_filter = tag;
                            }
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label("Hour:");
                        ui.add(egui::Slider::new(&mut ui_state.freeform_hour, 0.0..=23.5).step_by(0.5));
                        egui::ComboBox::from_id_salt("freeform_w_combo")
                            .selected_text(format!("{:?}", ui_state.freeform_weather))
                            .show_ui(ui, |ui| {
                                for w in [
                                    WeatherType::Clear,
                                    WeatherType::Cloudy,
                                    WeatherType::Rain,
                                    WeatherType::Fog,
                                    WeatherType::Snow,
                                    WeatherType::Thunderstorm,
                                ] {
                                    ui.selectable_value(&mut ui_state.freeform_weather, w, format!("{w:?}"));
                                }
                            });
                    });
                    if let Some(i) = ui_state.globe.selected.or(ui_state.globe.hovered) {
                        let aps = all_airports();
                        let ap = aps[i];
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                            ui.set_width(430.0);
                            airport_card(ui, ap);
                            ui.add_space(4.0);
                            if ui.add_enabled(ui_state.globe.fly.is_none(), cta_button(&format!("Fly to {}", ap.icao))).clicked() {
                                ui_state.globe_launch = Some((ap.icao.to_string(), true));
                                ui_state.selected_freeform_icao = ap.icao.to_string();
                                ui_state.globe.start_fly(ap.icao);
                            }
                        });
                    } else {
                        ui.label(RichText::new("Pick an airport on the globe, or from the list below.").size(12.0));
                    }

                    ui.separator();
                    egui::ScrollArea::vertical().max_height(250.0).show(ui, |ui| {
                        for (ap_idx, ap) in all_airports().into_iter().enumerate() {
                            if let Some(tag) = ui_state.region_filter {
                                if ap.region != tag {
                                    continue;
                                }
                            }
                            let selected = ui_state.selected_freeform_icao == ap.icao;
                            let label = format!(
                                "{} ({}) — {}, {}  •  {} RWY",
                                ap.icao,
                                ap.iata,
                                ap.city,
                                ap.country,
                                ap.runways.len()
                            );
                            if ui.selectable_label(selected, label).clicked() {
                                ui_state.selected_freeform_icao = ap.icao.to_string();
                                ui_state.globe.selected = Some(ap_idx);
                                ui_state.globe_glide = latlon_of(ap.icao);
                                ui_state.globe.dist = ui_state.globe.dist.min(2.4);
                            }
                        }
                    });
                }
                LandingTab::Load => {
                    ui.horizontal(|ui| {
                        if ui.add(cta_button("Resume Local Disk Save")).clicked() {
                            match load_disk_fn(sim) {
                                Ok(()) => ui_state.status_msg = "Loaded local desktop save!".to_string(),
                                Err(e) => ui_state.status_msg = e,
                            }
                        }
                        if ui.add(aqua_green_button("Import DFL1 Save Code")).clicked() {
                            let code = ui_state.save_code_buf.trim().to_string();
                            match sim.state.import_save_code(&code) {
                                Ok(()) => {
                                    sim.rebuild_for_current_airport();
                                    ui_state.status_msg = "Imported save code cleanly!".to_string();
                                }
                                Err(e) => ui_state.status_msg = e,
                            }
                        }
                    });
                    ui.add(
                        egui::TextEdit::multiline(&mut ui_state.save_code_buf)
                            .desired_rows(4)
                            .desired_width(f32::INFINITY)
                            .hint_text("Paste a DFL1:... save code here"),
                    );
                    if !ui_state.status_msg.is_empty() {
                        ui.label(RichText::new(&ui_state.status_msg).color(Color32::from_rgb(16, 110, 48)));
                    }
                }
            }
                });
        });
}

fn draw_tower_hud(
    ctx: &egui::Context,
    sim: &mut Simulation,
    ui_state: &mut DesktopUiState,
    snap: &UiSnapshot,
) {
    // Center reticle + interact prompt
    let screen = ctx.content_rect();
    let center = screen.center();
    let painter = ctx.layer_painter(egui::LayerId::background());
    painter.circle_stroke(center, 5.0, Stroke::new(1.5, Color32::from_rgba_unmultiplied(255, 255, 255, 215)));

    // Sync / default world aircraft selection
    let valid_sel = ui_state
        .selected_ac_id
        .map(|id| snap.aircraft.iter().any(|a| a.id == id))
        .unwrap_or(false);
    if !valid_sel {
        ui_state.selected_ac_id = snap
            .aircraft
            .iter()
            .find(|a| a.needs_action)
            .or_else(|| snap.aircraft.first())
            .map(|a| a.id);
    }

    // Floating clickable 3D Spatial Aircraft Callsign Badges locked over the real aircraft outside the cab
    for ac in &snap.aircraft {
        let Some([sx, sy]) = ac.screen_pos else {
            continue;
        };
        if !(0.04..=0.96).contains(&sx) || !(0.09..=0.84).contains(&sy) {
            continue;
        }
        let is_sel = ui_state.selected_ac_id == Some(ac.id);
        let is_emg = ac.emergency != crate::sim::aircraft::EmergencyKind::None;
        let fill = if is_emg {
            Color32::from_rgba_unmultiplied(128, 18, 24, 218)
        } else if is_sel {
            Color32::from_rgba_unmultiplied(14, 52, 102, 224)
        } else {
            Color32::from_rgba_unmultiplied(12, 18, 30, 195)
        };
        let stroke_col = if is_emg {
            Color32::from_rgb(239, 68, 68)
        } else if is_sel {
            Color32::from_rgb(56, 189, 248)
        } else if ac.needs_action {
            Color32::from_rgb(245, 158, 11)
        } else {
            Color32::from_rgb(52, 211, 153)
        };
        let px = Pos2::new(screen.left() + sx * screen.width(), screen.top() + sy * screen.height());
        egui::Area::new(egui::Id::new(("world_ac_tag", ac.id)))
            .fixed_pos(Pos2::new(px.x - 54.0, px.y - 38.0))
            .show(ctx, |ui| {
                let resp = egui::Frame::NONE
                    .fill(fill)
                    .stroke(Stroke::new(1.2, stroke_col))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(egui::Margin::symmetric(7, 3))
                    .show(ui, |ui| {
                        ui.label(RichText::new(&ac.callsign).color(Color32::WHITE).strong().size(11.0));
                        ui.label(
                            RichText::new(format!("{:?} · {}ft", ac.phase, ac.y_ft))
                                .color(Color32::from_rgb(203, 213, 225))
                                .size(9.5),
                        );
                    })
                    .response
                    .interact(egui::Sense::click());
                if resp.clicked() {
                    ui_state.selected_ac_id = Some(ac.id);
                }
            });
    }

    // Direct Out-the-Window Clearance Bar for the Selected 3D Aircraft
    if let Some(sel) = ui_state.selected_ac_id.and_then(|id| snap.aircraft.iter().find(|a| a.id == id)).cloned() {
        egui::Area::new(egui::Id::unique("world_direct_atc_bar"))
            .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -118.0))
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(12, 19, 32, 222))
                    .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(148, 163, 184, 110)))
                    .corner_radius(CornerRadius::same(11))
                    .inner_margin(egui::Margin::symmetric(14, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(format!("{} ({})", sel.radio_callsign, sel.aircraft_type)).color(Color32::from_rgb(125, 211, 252)).strong());
                                ui.label(RichText::new(format!("{:?} · RWY {} · SQK {} · {}ft", sel.phase, sel.runway_name, sel.squawk, sel.y_ft)).color(Color32::from_rgb(203, 213, 225)).size(11.0));
                            });
                            ui.separator();
                            use crate::sim::aircraft::{EmergencyKind, FlightPhase};
                            if matches!(sel.phase, FlightPhase::InboundApproach | FlightPhase::FinalApproach | FlightPhase::GoAround) {
                                if !sel.cleared_to_land && ui.add(aqua_green_button(format!("Clear Land {}", sel.runway_name))).clicked() {
                                    let _ = sim.issue_command(AtcCommand::ClearLand { aircraft_id: sel.id, runway_idx: None });
                                }
                                if ui.add(aqua_danger_button("Go Around")).clicked() {
                                    let _ = sim.issue_command(AtcCommand::GoAround { aircraft_id: sel.id });
                                }
                            }
                            if sel.phase == FlightPhase::HoldShort {
                                if !sel.cleared_line_up && ui.button("Line Up & Wait").clicked() {
                                    let _ = sim.issue_command(AtcCommand::LineUpAndWait { aircraft_id: sel.id });
                                }
                                if !sel.cleared_for_takeoff && ui.add(aqua_green_button("Clear Takeoff")).clicked() {
                                    let _ = sim.issue_command(AtcCommand::ClearTakeoff { aircraft_id: sel.id });
                                }
                            }
                            if sel.phase == FlightPhase::LineUpAndWait && !sel.cleared_for_takeoff && ui.add(aqua_green_button(format!("Clear Takeoff {}", sel.runway_name))).clicked() {
                                let _ = sim.issue_command(AtcCommand::ClearTakeoff { aircraft_id: sel.id });
                            }
                            if sel.phase == FlightPhase::AtGateTurnaround && ui.add(aqua_primary_button("Taxi Out")).clicked() {
                                let _ = sim.issue_command(AtcCommand::TaxiToRunway { aircraft_id: sel.id, runway_idx: 0 });
                            }
                            if sel.emergency != EmergencyKind::None && ui.add(aqua_danger_button("Emergency Priority")).clicked() {
                                let _ = sim.issue_command(AtcCommand::GrantEmergencyPriority { aircraft_id: sel.id });
                            }
                            if sim.tower.tracking_ac == Some(sel.id) {
                                if ui.button("Stop tracking").clicked() {
                                    sim.stop_tracking();
                                }
                            } else if ui.button("Track in 3D").clicked() {
                                sim.look_at_aircraft(sel.id);
                            }
                        });
                    });
            });
    }

    if sim.tower.drone.active {
        egui::Area::new(egui::Id::unique("drone_hud"))
            .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -64.0))
            .show(ctx, |ui| {
                let d = &sim.tower.drone;
                egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(10, 14, 22, 215))
                    .stroke(Stroke::new(1.5, Color32::from_rgb(120, 230, 150)))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.label(RichText::new(format!("DRONE CAM  ·  ALT {:.0} m  ·  HDG {:03.0}", d.pos[1], d.yaw_deg)).monospace().strong().color(Color32::from_rgb(120, 230, 150)));
                        ui.label(RichText::new("WASD fly · Space up · Ctrl/C down · Shift boost · B recall").size(11.0).color(Color32::from_gray(190)));
                    });
            });
    }

    // "Stop tracking" control while the camera follows an aircraft
    if sim.tower.tracking_ac.is_some() {
        egui::Area::new(egui::Id::unique("stop_tracking"))
            .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, 44.0))
            .show(ctx, |ui| {
                let b = egui::Button::new(RichText::new("Stop tracking  [X]").strong().color(Color32::WHITE))
                    .fill(Color32::from_rgba_unmultiplied(20, 26, 40, 220))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(255, 176, 32)))
                    .corner_radius(CornerRadius::same(4));
                if ui.add(b).clicked() {
                    sim.stop_tracking();
                }
            });
    }

    // "Needs your attention": aircraft waiting on the tower (the game only moves if you work)
    if sim.state.mode != GameMode::Landing && !sim.tower.computer_open {
        let waiting: Vec<(&str, f32)> = sim
            .aircraft
            .iter()
            .filter(|a| a.wait_s > 3.0)
            .map(|a| (a.radio_callsign.as_str(), a.wait_s))
            .collect();
        if !waiting.is_empty() {
            let worst = waiting.iter().map(|w| w.1).fold(0.0_f32, f32::max);
            let col = if worst > 120.0 { Color32::from_rgb(255, 90, 90) } else if worst > 45.0 { Color32::from_rgb(255, 176, 32) } else { Color32::from_rgb(120, 210, 255) };
            egui::Area::new(egui::Id::unique("hud_attention"))
                .anchor(egui::Align2::LEFT_TOP, Vec2::new(14.0, 200.0))
                .show(ctx, |ui| {
                    egui::Frame::NONE
                        .fill(Color32::from_rgba_unmultiplied(14, 18, 30, 215))
                        .stroke(Stroke::new(1.5, col))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::same(8))
                        .show(ui, |ui| {
                            ui.label(RichText::new(format!("{} AIRCRAFT WAITING ON YOU", waiting.len())).strong().size(13.0).color(col));
                            for (cs, w) in waiting.iter().take(5) {
                                ui.label(RichText::new(format!("{}  ·  {:.0}s", cs, w)).monospace().size(12.0).color(Color32::WHITE));
                            }
                            ui.label(RichText::new("Open the ATC computer [Tab] to answer").size(11.0).color(Color32::from_gray(170)));
                        });
                });
        }
    }

    // Crosshair prompt: plain outlined text (no box) sized to the words
    if let Some(ref prompt) = snap.focused_prompt {
        let font = egui::FontId::proportional(17.0);
        let pos = egui::pos2(center.x, center.y + 40.0);
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("interact_prompt_text")));
        for (dx, dy) in [(-1.5, 0.0), (1.5, 0.0), (0.0, -1.5), (0.0, 1.5), (-1.1, -1.1), (1.1, 1.1), (-1.1, 1.1), (1.1, -1.1)] {
            p.text(pos + Vec2::new(dx, dy), egui::Align2::CENTER_TOP, prompt, font.clone(), Color32::from_rgba_unmultiplied(0, 0, 0, 220));
        }
        p.text(pos, egui::Align2::CENTER_TOP, prompt, font, Color32::WHITE);
    }

    // Top-left status card
    egui::Area::new(egui::Id::unique("hud_top_left"))
        .anchor(egui::Align2::LEFT_TOP, Vec2::new(14.0, 38.0))
        .show(ctx, |ui| {
            egui::Frame::window(ui.style()).show(ui, |ui| {
                ui.set_max_width(325.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{} — {}", snap.airport_icao, snap.airport_city)).strong());
                    ui.label(RichText::new(format!("{:?} Shift", snap.shift_period)).size(11.0));
                });
                ui.label(format!("{} ({})", snap.current_tower_name, snap.rank));
                if snap.mode == GameMode::Story {
                    if let Some(ref title) = snap.story_title {
                        ui.label(
                            RichText::new(format!(
                                "{} — {}/{}",
                                title,
                                snap.shift_movements,
                                snap.shift_target.unwrap_or(0)
                            ))
                            .color(Color32::from_rgb(20, 72, 184))
                            .strong(),
                        );
                    }
                } else {
                    ui.label(
                        RichText::new(format!("Freeform Ops — Movements: {}", snap.shift_movements))
                            .color(Color32::from_rgb(20, 72, 184))
                            .strong(),
                    );
                }
                ui.label(format!("XP: {}  |  Budget: ${}  |  Rep: {:.0}%", snap.xp, snap.budget, snap.reputation));
                ui.add(
                    egui::ProgressBar::new((snap.alertness / 100.0).clamp(0.0, 1.0))
                        .text(format!("Alertness {:.0}%", snap.alertness)),
                );
                if let Some(ref dis) = snap.active_disaster {
                    ui.add_space(4.0);
                    egui::Frame::NONE
                        .fill(Color32::from_rgb(195, 28, 28))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::symmetric(8, 4))
                        .show(ui, |ui| {
                            ui.label(RichText::new(format!("EMERGENCY: {dis}")).color(Color32::WHITE).strong());
                        });
                }
            });
        });

    // Top-right quick actions card
    egui::Area::new(egui::Id::unique("hud_top_right"))
        .anchor(egui::Align2::RIGHT_TOP, Vec2::new(-14.0, 38.0))
        .show(ctx, |ui| {
            egui::Frame::window(ui.style()).show(ui, |ui| {
                ui.label(RichText::new("WASD Move • Drag Look • [E] Interact • [Tab] ATC PC • [B] Drone • Balcony door: east side").size(11.0));
                egui::Grid::new("quick_actions_grid").num_columns(2).spacing([6.0, 5.0]).show(ui, |ui| {
                    if ui.add(aqua_primary_button("ATC Computer")).clicked() {
                        sim.interact_with(InteractableId::AtcComputer);
                    }
                    if ui.button("Coffee").clicked() {
                        sim.interact_with(InteractableId::CoffeeMachine);
                    }
                    ui.end_row();
                    if ui.button("Spin Chair").clicked() {
                        sim.interact_with(InteractableId::OfficeChair);
                    }
                    if ui.button("Binoculars").clicked() {
                        sim.interact_with(InteractableId::Binoculars);
                    }
                    ui.end_row();
                    if ui.button("Light Gun").clicked() {
                        sim.interact_with(InteractableId::LightGun);
                    }
                    if ui.button("Elevator").clicked() {
                        sim.interact_with(InteractableId::Elevator);
                    }
                    ui.end_row();
                    if ui.button("Blinds").clicked() {
                        sim.interact_with(InteractableId::WindowBlinds);
                    }
                    if ui.button("ARFF Alarm").clicked() {
                        sim.interact_with(InteractableId::EmergencyAlarm);
                    }
                    ui.end_row();
                    if ui.button("Paper Plane").clicked() {
                        sim.interact_with(InteractableId::PaperAirplane);
                    }
                    if ui.button("Donuts").clicked() {
                        sim.interact_with(InteractableId::DonutBox);
                    }
                    ui.end_row();
                    if ui.button("Replay Intro").clicked() {
                        sim.tower.start_tower_entry_cutscene();
                    }
                    if snap.has_shuttle && ui.button("Tower Shuttle").clicked() {
                        sim.interact_with(InteractableId::ShuttleCall);
                    }
                    if snap.airport_icao == "EDDI" && ui.add(aqua_danger_button("Shoo Park")).clicked() {
                        let _ = sim.issue_command(AtcCommand::ShooRunwayPark {});
                    }
                });
            });
        });
}

fn draw_atc_computer(
    ctx: &egui::Context,
    sim: &mut Simulation,
    ui_state: &mut DesktopUiState,
    snap: &UiSnapshot,
    save_disk_fn: &mut dyn FnMut(&Simulation) -> Result<String, String>,
    load_disk_fn: &mut dyn FnMut(&mut Simulation) -> Result<(), String>,
) {
    let mut open = true;
    egui::Window::new(format!(
        "STARS+ ATC Workstation — {} ({}) • {}",
        snap.airport_icao, snap.airport_name, snap.current_tower_name
    ))
    .open(&mut open)
    .collapsible(false)
    .resizable(true)
    .default_size(Vec2::new(1040.0, 620.0))
    .anchor(egui::Align2::CENTER_CENTER, Vec2::new(0.0, 6.0))
    .show(ctx, |ui| {
        // Dock / tab switcher bar
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut ui_state.atc_app, AtcAppTab::Radar, "📡 STARS Radar");
            ui.selectable_value(&mut ui_state.atc_app, AtcAppTab::Strips, "🎫 Flight Strips");
            ui.selectable_value(&mut ui_state.atc_app, AtcAppTab::Atis, "🌦 ATIS & Disasters");
            ui.selectable_value(&mut ui_state.atc_app, AtcAppTab::Upgrades, "🌍 Upgrades & Airports");
            ui.selectable_value(&mut ui_state.atc_app, AtcAppTab::Log, "📋 ATC Log");
            ui.selectable_value(&mut ui_state.atc_app, AtcAppTab::Comms, "💬 Captions Log");
            ui.selectable_value(&mut ui_state.atc_app, AtcAppTab::Save, "💾 Save & Disk");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Return to Tower View [Tab]").clicked() {
                    sim.tower.computer_open = false;
                }
            });
        });
        ui.separator();

        match ui_state.atc_app {
            AtcAppTab::Radar => draw_radar_tab(ui, sim, ui_state, snap),
            AtcAppTab::Strips => draw_strips_tab(ui, ui_state, snap),
            AtcAppTab::Atis => draw_atis_tab(ui, sim, snap),
            AtcAppTab::Upgrades => draw_upgrades_tab(ui, sim, ui_state, snap),
            AtcAppTab::Log => draw_log_tab(ui, sim),
            AtcAppTab::Comms => {
                egui::ScrollArea::vertical().max_height(500.0).show(ui, |ui| {
                    for cap in &snap.caption_history {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(&cap.timestamp_str).monospace().size(11.0));
                            ui.label(RichText::new(&cap.channel).strong().size(11.0));
                            ui.label(RichText::new(format!("[{}]", cap.badge)).monospace().size(11.0));
                            ui.label(RichText::new(format!("{}:", cap.speaker)).strong());
                            ui.label(&cap.text);
                        });
                    }
                });
            }
            AtcAppTab::Save => {
                ui.horizontal(|ui| {
                    if ui.add(aqua_primary_button("Save to Local Disk")).clicked() {
                        match save_disk_fn(sim) {
                            Ok(path) => ui_state.status_msg = format!("Saved to {path}"),
                            Err(e) => ui_state.status_msg = e,
                        }
                    }
                    if ui.button("Load Local Save").clicked() {
                        match load_disk_fn(sim) {
                            Ok(()) => ui_state.status_msg = "Loaded save from disk!".to_string(),
                            Err(e) => ui_state.status_msg = e,
                        }
                    }
                    if ui.button("Generate DFL1 Save Code").clicked() {
                        ui_state.save_code_buf = sim.state.export_save_code();
                        ui_state.status_msg = "Generated portable DFL1 save code.".to_string();
                    }
                    if ui.add(aqua_green_button("Import Code")).clicked() {
                        let code = ui_state.save_code_buf.trim().to_string();
                        match sim.state.import_save_code(&code) {
                            Ok(()) => {
                                sim.rebuild_for_current_airport();
                                ui_state.status_msg = "Save code imported!".to_string();
                            }
                            Err(e) => ui_state.status_msg = e,
                        }
                    }
                });
                ui.add(
                    egui::TextEdit::multiline(&mut ui_state.save_code_buf)
                        .desired_rows(5)
                        .desired_width(f32::INFINITY),
                );
                if !ui_state.status_msg.is_empty() {
                    ui.label(&ui_state.status_msg);
                }
            }
        }
    });

    if !open {
        sim.tower.computer_open = false;
    }
}

fn draw_radar_tab(
    ui: &mut egui::Ui,
    sim: &mut Simulation,
    ui_state: &mut DesktopUiState,
    snap: &UiSnapshot,
) {
    if ui_state.selected_ac_id.is_none() || !snap.aircraft.iter().any(|a| Some(a.id) == ui_state.selected_ac_id) {
        ui_state.selected_ac_id = snap.aircraft.first().map(|a| a.id);
    }

    ui.columns(2, |cols| {
        // Left: Dark-green STARS+ radar scope
        let avail = cols[0].available_size();
        let side = avail.x.min(avail.y).max(320.0);
        let (rect, resp) = cols[0].allocate_exact_size(Vec2::new(avail.x, side), egui::Sense::click());
        let p = cols[0].painter_at(rect);
        p.rect_filled(rect, CornerRadius::same(8), Color32::from_rgb(4, 20, 11));
        p.rect_stroke(rect, CornerRadius::same(8), Stroke::new(2.0, Color32::from_rgb(43, 50, 61)), egui::StrokeKind::Inside);

        let center = rect.center();
        let scale = rect.width().min(rect.height()) / 7600.0;
        for meters in [1000.0_f32, 2000.0, 3200.0] {
            p.circle_stroke(center, meters * scale, Stroke::new(1.0, Color32::from_rgba_unmultiplied(45, 195, 105, 58)));
        }

        // Sweep beam
        let beam_end = Pos2::new(
            center.x + ui_state.radar_sweep.cos() * rect.width() * 0.48,
            center.y + ui_state.radar_sweep.sin() * rect.height() * 0.48,
        );
        p.line_segment([center, beam_end], Stroke::new(1.5, Color32::from_rgba_unmultiplied(80, 255, 155, 140)));

        // Runways
        for (_, name, hdg_deg, rw_c, len_m) in &snap.runways {
            let rad = hdg_deg.to_radians();
            let dx = rad.sin() * (*len_m * 0.5);
            let dz = -rad.cos() * (*len_m * 0.5);
            let a = Pos2::new(center.x + (rw_c[0] - dx) * scale, center.y + (rw_c[1] - dz) * scale);
            let b = Pos2::new(center.x + (rw_c[0] + dx) * scale, center.y + (rw_c[1] + dz) * scale);
            p.line_segment([a, b], Stroke::new(3.0, Color32::from_rgb(94, 234, 212)));
            p.text(
                Pos2::new(a.x + 4.0, a.y - 4.0),
                egui::Align2::LEFT_BOTTOM,
                name,
                FontId::monospace(10.0),
                Color32::from_rgb(153, 246, 228),
            );
        }

        // Aircraft blips + click hit-testing
        let click_pos = if resp.clicked() { resp.interact_pointer_pos() } else { None };
        let mut best_click: Option<(u32, f32)> = None;
        for ac in &snap.aircraft {
            let pos = Pos2::new(center.x + ac.x * scale, center.y + ac.z * scale);
            if let Some(cp) = click_pos {
                let d = cp.distance(pos);
                if d < 28.0 && best_click.map_or(true, |(_, bd)| d < bd) {
                    best_click = Some((ac.id, d));
                }
            }
            let is_sel = Some(ac.id) == ui_state.selected_ac_id;
            let is_emg = !matches!(ac.emergency, crate::sim::aircraft::EmergencyKind::None);
            let col = if is_emg {
                Color32::from_rgb(255, 69, 58)
            } else if is_sel {
                Color32::from_rgb(96, 165, 250)
            } else if ac.is_cargo {
                Color32::from_rgb(192, 132, 252)
            } else {
                Color32::from_rgb(74, 222, 128)
            };
            p.circle_filled(pos, if is_sel { 6.0 } else { 4.2 }, col);
            if is_sel {
                p.circle_stroke(pos, 10.0, Stroke::new(1.5, Color32::WHITE));
            }
            let h_rad = (ac.heading_deg as f32).to_radians();
            p.line_segment(
                [pos, Pos2::new(pos.x + h_rad.sin() * 14.0, pos.y - h_rad.cos() * 14.0)],
                Stroke::new(1.2, col),
            );
            p.text(
                Pos2::new(pos.x + 8.0, pos.y - 4.0),
                egui::Align2::LEFT_BOTTOM,
                format!("{} {}", ac.callsign, ac.aircraft_type),
                FontId::monospace(10.0),
                if is_emg { Color32::from_rgb(252, 165, 165) } else { Color32::from_rgb(187, 247, 208) },
            );
            p.text(
                Pos2::new(pos.x + 8.0, pos.y + 8.0),
                egui::Align2::LEFT_BOTTOM,
                format!("{}ft {}kt SQK {:04}", ac.y_ft, ac.speed_kts, ac.squawk),
                FontId::monospace(10.0),
                Color32::from_rgb(167, 243, 208),
            );
        }
        if let Some((id, _)) = best_click {
            ui_state.selected_ac_id = Some(id);
        }

        // Right: Selected aircraft commands & strip list
        let right = &mut cols[1];
        if let Some(sel) = snap.aircraft.iter().find(|a| Some(a.id) == ui_state.selected_ac_id) {
            egui::Frame::group(right.style()).show(right, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{} ({})", sel.radio_callsign, sel.aircraft_type)).strong());
                    ui.label(format!("{:?}", sel.phase));
                });
                ui.label(
                    RichText::new(format!(
                        "{} • SQK {:04} • Gate {} • TWY {} • {}ft / {}kt",
                        sel.airline_name, sel.squawk, sel.gate_id, sel.current_taxiway, sel.y_ft, sel.speed_kts
                    ))
                    .size(11.5),
                );
                ui.horizontal(|ui| {
                    let rw_label = snap
                        .runways
                        .get(ui_state.selected_rwy_idx)
                        .map(|(_, n, ..)| n.as_str())
                        .unwrap_or("RWY 1");
                    egui::ComboBox::from_id_salt("rwy_cmd_combo")
                        .selected_text(format!("RWY {rw_label}"))
                        .show_ui(ui, |ui| {
                            for (idx, name, ..) in &snap.runways {
                                ui.selectable_value(&mut ui_state.selected_rwy_idx, *idx, format!("RWY {name}"));
                            }
                        });
                    if ui.add(aqua_primary_button("✓ Clear Land")).clicked() {
                        let _ = sim.issue_command(AtcCommand::ClearLand {
                            aircraft_id: sel.id,
                            runway_idx: Some(ui_state.selected_rwy_idx),
                        });
                    }
                    if ui.add(aqua_green_button("Clear Takeoff")).clicked() {
                        let _ = sim.issue_command(AtcCommand::ClearTakeoff { aircraft_id: sel.id });
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Line Up & Wait").clicked() {
                        let _ = sim.issue_command(AtcCommand::LineUpAndWait { aircraft_id: sel.id });
                    }
                    if ui.button("Hold Short").clicked() {
                        let _ = sim.issue_command(AtcCommand::HoldShort { aircraft_id: sel.id });
                    }
                    if ui.button("Taxi Runway").clicked() {
                        let _ = sim.issue_command(AtcCommand::TaxiToRunway {
                            aircraft_id: sel.id,
                            runway_idx: ui_state.selected_rwy_idx,
                        });
                    }
                    if ui.button("Taxi Gate").clicked() {
                        let _ = sim.issue_command(AtcCommand::TaxiToGate { aircraft_id: sel.id });
                    }
                    if ui.button("De-Ice").clicked() {
                        let _ = sim.issue_command(AtcCommand::SendToDeIce { aircraft_id: sel.id });
                    }
                    if ui.button("Go Around").clicked() {
                        let _ = sim.issue_command(AtcCommand::GoAround { aircraft_id: sel.id });
                    }
                    if ui.add(aqua_danger_button("Priority")).clicked() {
                        let _ = sim.issue_command(AtcCommand::GrantEmergencyPriority { aircraft_id: sel.id });
                    }
                    if snap.airport_icao == "EDDI" && ui.add(aqua_danger_button("Shoo Park")).clicked() {
                        let _ = sim.issue_command(AtcCommand::ShooRunwayPark {});
                    }
                });
            });
        }

        right.add_space(6.0);
        egui::ScrollArea::vertical().max_height(330.0).show(right, |ui| {
            for ac in &snap.aircraft {
                let selected = Some(ac.id) == ui_state.selected_ac_id;
                let line = format!(
                    "{} ({}) | {:?} | RWY {} • SQK {:04} • Gate {} • {}ft",
                    ac.callsign, ac.aircraft_type, ac.phase, ac.runway_name, ac.squawk, ac.gate_id, ac.y_ft
                );
                if ui.selectable_label(selected, line).clicked() {
                    ui_state.selected_ac_id = Some(ac.id);
                }
            }
        });
    });
}

fn draw_strips_tab(ui: &mut egui::Ui, ui_state: &mut DesktopUiState, snap: &UiSnapshot) {
    let is_arr = |a: &AircraftSnapshot| {
        format!("{:?}", a.phase).contains("Approach") || format!("{:?}", a.phase) == "LandingRollout" || format!("{:?}", a.phase) == "GoAround"
    };
    let is_gnd = |a: &AircraftSnapshot| {
        let s = format!("{:?}", a.phase);
        s.contains("Taxi") || s == "AtGateTurnaround" || s == "Pushback" || s == "DeIcing"
    };
    ui.columns(3, |cols| {
        for (idx, (title, list)) in [
            ("Arrivals", snap.aircraft.iter().filter(|a| is_arr(a)).collect::<Vec<_>>()),
            ("Apron & Taxiways", snap.aircraft.iter().filter(|a| is_gnd(a)).collect::<Vec<_>>()),
            ("Departures", snap.aircraft.iter().filter(|a| !is_arr(a) && !is_gnd(a)).collect::<Vec<_>>()),
        ]
        .into_iter()
        .enumerate()
        {
            cols[idx].heading(format!("{title} ({})", list.len()));
            egui::ScrollArea::vertical().id_salt(title).max_height(460.0).show(&mut cols[idx], |ui| {
                for ac in list {
                    let lbl = format!(
                        "{} — {:?}\nRWY {} | SQK {:04} | {}ft | {}kt",
                        ac.radio_callsign, ac.phase, ac.runway_name, ac.squawk, ac.y_ft, ac.speed_kts
                    );
                    if ui.selectable_label(Some(ac.id) == ui_state.selected_ac_id, lbl).clicked() {
                        ui_state.selected_ac_id = Some(ac.id);
                        ui_state.atc_app = AtcAppTab::Radar;
                    }
                }
            });
        }
    });
}

fn draw_atis_tab(ui: &mut egui::Ui, sim: &mut Simulation, snap: &UiSnapshot) {
    ui.columns(2, |cols| {
        cols[0].heading("Weather & Daylight Control");
        cols[0].label(format!(
            "{} ATIS Information {}: Weather {:?}, Wind {:03}° @ {}kt, Vis {}m, Altimeter {:.2}\" Hg",
            snap.airport_icao,
            snap.atis_letter,
            snap.weather,
            snap.wind_dir_deg,
            snap.wind_speed_kts,
            snap.visibility_m,
            snap.altimeter_inhg
        ));
        let mut h = snap.time_of_day_hours;
        if cols[0]
            .add(egui::Slider::new(&mut h, 0.0..=23.9).text("Local Hour"))
            .changed()
        {
            sim.state.time_of_day_hours = h;
        }
        cols[0].horizontal_wrapped(|ui| {
            for (label, w) in [
                ("Clear", WeatherType::Clear),
                ("Cloudy", WeatherType::Cloudy),
                ("Rain", WeatherType::Rain),
                ("Fog", WeatherType::Fog),
                ("Snow", WeatherType::Snow),
                ("Storm", WeatherType::Thunderstorm),
            ] {
                if ui.button(label).clicked() {
                    sim.state.weather = w;
                    sim.state.advance_atis();
                }
            }
        });

        cols[1].heading("Emergency & Disaster Simulator");
        cols[1].horizontal_wrapped(|ui| {
            for (label, kind) in [
                ("Engine Fire", DisasterKind::EngineFire),
                ("Gear Fault", DisasterKind::GearMalfunction),
                ("Medical", DisasterKind::MedicalEmergency),
                ("NORDO Blackout", DisasterKind::RadioBlackout),
                ("Dropped Bag FOD", DisasterKind::DroppedBagRunway),
                ("Power Outage", DisasterKind::TowerPowerOutage),
                ("Microburst", DisasterKind::Microburst),
            ] {
                if ui.add(aqua_danger_button(label)).clicked() {
                    sim.trigger_disaster(kind);
                }
            }
        });
    });
}

fn draw_upgrades_tab(
    ui: &mut egui::Ui,
    sim: &mut Simulation,
    ui_state: &mut DesktopUiState,
    snap: &UiSnapshot,
) {
    ui.label(RichText::new(format!("Available Budget: ${}", snap.budget)).strong());
    ui.separator();
    egui::ScrollArea::vertical().max_height(210.0).show(ui, |ui| {
        for def in UPGRADES {
            let lvl = snap.upgrades.iter().find(|(id, _)| *id == def.id).map(|(_, l)| *l).unwrap_or(0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{} (Lv {}/{})", def.name, lvl, def.max_level)).strong());
                ui.label(def.description);
                if let Some(cost) = upgrade_cost(def.id, lvl) {
                    if ui.add(aqua_primary_button(&format!("Buy ${cost}"))).clicked() {
                        if let Err(e) = sim.state.buy_upgrade(def.id) {
                            ui_state.status_msg = e;
                        }
                    }
                } else {
                    ui.label(RichText::new("MAXED").color(Color32::from_rgb(16, 128, 48)).strong());
                }
            });
        }
    });
    ui.separator();
    ui.label(RichText::new("Transfer to Another Global Airport (28 Airports)").strong());
    egui::ScrollArea::vertical().max_height(210.0).show(ui, |ui| {
        for ap in all_airports() {
            let unlocked = snap.unlocked_airports.iter().any(|x| x == ap.icao);
            let current = snap.airport_icao == ap.icao;
            ui.horizontal(|ui| {
                ui.label(format!("{} — {}, {} ({} RWY)", ap.icao, ap.city, ap.country, ap.runways.len()));
                let btn_txt = if current {
                    "Active".to_string()
                } else if unlocked {
                    "Transfer".to_string()
                } else {
                    format!("Unlock & Go ${}", ap.unlock_cost)
                };
                if ui.add_enabled(!current, egui::Button::new(btn_txt)).clicked() {
                    if sim.state.unlock_or_transfer_airport(ap.icao).is_ok() {
                        sim.rebuild_for_current_airport();
                        sim.tower.start_tower_entry_cutscene();
                        sim.tower.computer_open = false;
                    }
                }
            });
        }
    });
}


fn difficulty_stars(d: u8) -> String {
    let n = d.clamp(1, 5) as usize;
    format!("{}{}", "★".repeat(n), "☆".repeat(5 - n))
}

/// Draws the interactive Earth's pin labels and handles drag / zoom / hover / click.
fn draw_globe_layer(ctx: &egui::Context, ui_state: &mut DesktopUiState, snap: &UiSnapshot, landing: bool) {
    let rect = ctx.content_rect();
    let aspect = rect.width() / rect.height().max(1.0);
    let airports = all_airports();
    if ui_state.globe.unlocked.len() != airports.len() {
        ui_state.globe.unlocked = vec![false; airports.len()];
    }
    for (i, ap) in airports.iter().enumerate() {
        ui_state.globe.unlocked[i] = snap.unlocked_airports.iter().any(|x| x == ap.icao);
    }
    let flying = ui_state.globe.fly.is_some();
    let sel_before = ui_state.globe.selected;
    egui::Area::new(egui::Id::new("globe_area"))
        .order(egui::Order::Background)
        .fixed_pos(rect.min)
        .show(ctx, |ui| {
            let (resp, painter) = ui.allocate_painter(rect.size(), egui::Sense::click_and_drag());
            if !flying {
                if resp.dragged() {
                    let d = resp.drag_delta();
                    let k = 0.085 * (ui_state.globe.dist - 0.9).max(0.12);
                    ui_state.globe.lon -= d.x * k * 2.2;
                    ui_state.globe.lat = (ui_state.globe.lat + d.y * k * 2.2).clamp(-82.0, 82.0);
                    ui_state.globe.vel = (-d.x * k * 2.2 * 8.0, d.y * k * 2.2 * 8.0);
                    ui_state.globe_glide = None;
                }
                let scroll = ctx.input(|i| i.smooth_scroll_delta.y);
                if scroll != 0.0 && resp.hovered() {
                    let z = ui_state.globe.dist - 1.0;
                    ui_state.globe.dist = (1.0 + z * (1.0 - scroll * 0.0016)).clamp(1.16, 6.0);
                }
            }
            let to_screen = |sp: [f32; 2]| Pos2::new(rect.min.x + sp[0] * rect.width(), rect.min.y + sp[1] * rect.height());
            let ptr = resp.hover_pos().or_else(|| ctx.pointer_hover_pos());
            let mut hover: Option<(usize, f32)> = None;
            let mut screen: Vec<Option<Pos2>> = Vec::with_capacity(airports.len());
            for ap in airports.iter() {
                let sp = latlon_of(ap.icao).and_then(|(la, lo)| ui_state.globe.project(dir_of(la, lo), aspect)).map(to_screen);
                screen.push(sp);
            }
            if let (Some(p), false) = (ptr, flying) {
                for (i, sp) in screen.iter().enumerate() {
                    if let Some(sp) = sp {
                        let d = sp.distance(p);
                        if d < 18.0 && hover.map(|(_, bd)| d < bd).unwrap_or(true) {
                            hover = Some((i, d));
                        }
                    }
                }
            }
            ui_state.globe.hovered = hover.map(|(i, _)| i);
            if hover.is_some() && resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() && !flying {
                if let Some((i, _)) = hover {
                    ui_state.globe.selected = Some(i);
                    ui_state.selected_freeform_icao = airports[i].icao.to_string();
                    if let Some((la, lo)) = latlon_of(airports[i].icao) {
                        ui_state.globe_glide = Some((la, lo));
                    }
                } else if !resp.dragged() {
                    ui_state.globe.selected = None;
                }
            }
            let visible_all = ui_state.globe.dist < 3.1;
            for (i, ap) in airports.iter().enumerate() {
                let Some(sp) = screen[i] else { continue };
                let sel = ui_state.globe.selected == Some(i);
                let hov = ui_state.globe.hovered == Some(i);
                if !(visible_all || sel || hov) {
                    continue;
                }
                let owned = ui_state.globe.unlocked.get(i).copied().unwrap_or(false);
                let col = if sel {
                    Color32::from_rgb(255, 120, 96)
                } else if owned && !landing {
                    Color32::from_rgb(120, 255, 170)
                } else {
                    Color32::from_rgb(255, 214, 120)
                };
                let text = if sel || hov { format!("{} • {}", ap.icao, ap.city) } else { ap.icao.to_string() };
                let galley = painter.layout_no_wrap(text, FontId::proportional(if sel || hov { 13.0 } else { 10.5 }), Color32::WHITE);
                let w = galley.size().x;
                let lp = Pos2::new(sp.x + 12.0, sp.y - 9.0);
                let bg = egui::Rect::from_min_size(lp - Vec2::new(5.0, 1.0), Vec2::new(w + 10.0, galley.size().y + 2.0));
                painter.line_segment([sp, Pos2::new(lp.x - 5.0, bg.center().y)], Stroke::new(1.0, col.gamma_multiply(0.8)));
                painter.rect_filled(bg, CornerRadius::same(8), Color32::from_rgba_unmultiplied(8, 14, 28, if sel || hov { 220 } else { 150 }));
                painter.rect_stroke(bg, CornerRadius::same(8), Stroke::new(1.0, col.gamma_multiply(0.9)), egui::StrokeKind::Inside);
                painter.galley(lp, galley, Color32::WHITE);
            }
            // subtle hint
            if !flying {
                painter.text(
                    Pos2::new(rect.center().x, rect.max.y - 16.0),
                    egui::Align2::CENTER_BOTTOM,
                    "Drag to spin • Scroll to zoom • Click an airport",
                    FontId::proportional(12.0),
                    Color32::from_rgba_unmultiplied(220, 230, 255, 150),
                );
            }
        });
    let _ = (sel_before, FOV_TAN);
}

fn airport_card(ui: &mut egui::Ui, ap: &crate::data::airports::AirportDef) {
    ui.label(RichText::new(format!("{} — {}", ap.icao, ap.name)).strong().size(15.0));
    ui.label(format!("{} • {}  ({})", ap.city, ap.country, ap.iata));
    ui.horizontal(|ui| {
        ui.label(RichText::new(difficulty_stars(ap.difficulty)).color(Color32::from_rgb(214, 140, 20)));
        ui.label(format!("{} runway(s) • {} gates/stands • {} ft", ap.runways.len(), ap.gate_nodes().count(), ap.elevation_ft));
    });
    ui.label(RichText::new(ap.famous_for).italics().size(12.0));
    ui.add_space(2.0);
    ui.label(RichText::new(ap.description).size(12.0).color(Color32::from_rgb(60, 68, 84)));
    if crate::data::real::has_geo(ap.icao) {
        ui.label(RichText::new("● Real-world surveyed layout (OpenStreetMap)").size(11.0).color(Color32::from_rgb(16, 110, 48)));
    }
}

/// In-game globe: transfer / unlock panel.
fn draw_globe_panel(ctx: &egui::Context, sim: &mut Simulation, ui_state: &mut DesktopUiState, snap: &UiSnapshot) {
    let airports = all_airports();
    egui::Window::new("🌍 Global Airport Network")
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(360.0, 0.0))
        .anchor(egui::Align2::RIGHT_CENTER, Vec2::new(-18.0, 10.0))
        .show(ctx, |ui| {
            ui.label(RichText::new(format!("Budget: ${}", snap.budget)).strong());
            ui.separator();
            let idx = ui_state.globe.selected.or(ui_state.globe.hovered);
            match idx {
                Some(i) => {
                    let ap = airports[i];
                    airport_card(ui, ap);
                    ui.separator();
                    let unlocked = snap.unlocked_airports.iter().any(|x| x == ap.icao);
                    let current = snap.airport_icao == ap.icao;
                    let txt = if current {
                        "You are here".to_string()
                    } else if unlocked {
                        format!("✈ Transfer to {}", ap.icao)
                    } else {
                        format!("🔓 Unlock & Fly (${})", ap.unlock_cost)
                    };
                    let can = !current && (unlocked || snap.budget >= ap.unlock_cost) && ui_state.globe.fly.is_none();
                    if ui.add_enabled(can, aqua_primary_button(txt)).clicked() {
                        ui_state.globe_launch = Some((ap.icao.to_string(), false));
                        ui_state.globe.start_fly(ap.icao);
                    }
                    if !unlocked && snap.budget < ap.unlock_cost {
                        ui.label(RichText::new("Not enough budget to unlock this tower yet.").color(Color32::from_rgb(170, 40, 30)).size(12.0));
                    }
                }
                None => {
                    ui.label("Select an airport pin on the globe.");
                }
            }
            ui.separator();
            if ui.button("Close Globe").clicked() {
                ui_state.globe_open = false;
                ui_state.globe.fly = None;
                ui_state.globe_launch = None;
            }
        });
}


#[inline]
fn cine_ease(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * x * (x * (x * 6.0 - 15.0) + 10.0)
}

fn cine_hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}

/// Letter-spaced text that settles from wide tracking to tight tracking. Returns the drawn width.
fn tracked_text(
    painter: &egui::Painter,
    centre: Pos2,
    text: &str,
    size: f32,
    spacing: f32,
    color: Color32,
    max_w: f32,
) {
    // shrink the face if the settled (tight) line would not fit
    let est = text.chars().count() as f32 * size * 0.62;
    let size = if est > max_w { size * max_w / est } else { size };
    let font = FontId::proportional(size);
    let galleys: Vec<_> = text
        .chars()
        .map(|c| painter.layout_no_wrap(c.to_string(), font.clone(), color))
        .collect();
    let n = galleys.len().max(1) as f32;
    let base: f32 = galleys.iter().map(|g| g.size().x).sum();
    let mut sp = spacing;
    if base + sp * (n - 1.0) > max_w {
        sp = ((max_w - base) / (n - 1.0).max(1.0)).max(0.0);
    }
    let total = base + sp * (n - 1.0);
    let mut x = centre.x - total * 0.5;
    for g in galleys {
        let w = g.size().x;
        painter.galley(Pos2::new(x, centre.y - g.size().y * 0.5), g, color);
        x += w + sp;
    }
}

/// Film look + per-shot graphics: vignette, grain, heat haze, title card, lower third, end card, skip hint.
fn draw_cutscene_fx(ctx: &egui::Context, snap: &crate::sim::UiSnapshot, screen: egui::Rect, bar_h: f32, now: f32) {
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("cutscene_fx")));
    let view = egui::Rect::from_min_max(
        Pos2::new(screen.left(), screen.top() + bar_h),
        Pos2::new(screen.right(), screen.bottom() - bar_h),
    );
    if view.height() < 8.0 {
        return;
    }
    let t = snap.cutscene_shot_time_s;
    let dur = snap.cutscene_shot_dur_s.max(0.1);
    let fade_in = cine_ease((t - 0.35) / 0.6);
    let fade_out = cine_ease((dur - t) / 0.55);
    let vis = fade_in.min(fade_out);

    // vignette (gradient ring, transparent in the middle)
    {
        let mut m = egui::Mesh::default();
        let inset = Vec2::new(view.width() * 0.26, view.height() * 0.30);
        let inner = view.shrink2(inset);
        let outer_c = [view.left_top(), view.right_top(), view.right_bottom(), view.left_bottom()];
        let inner_c = [inner.left_top(), inner.right_top(), inner.right_bottom(), inner.left_bottom()];
        let breathe = 1.0 + 0.04 * (now * 0.7).sin();
        let c0 = Color32::from_rgba_unmultiplied(0, 0, 0, (150.0 * breathe) as u8);
        for i in 0..4 {
            let j = (i + 1) % 4;
            let a = m.vertices.len() as u32;
            m.colored_vertex(outer_c[i], c0);
            m.colored_vertex(outer_c[j], c0);
            m.colored_vertex(inner_c[j], Color32::TRANSPARENT);
            m.colored_vertex(inner_c[i], Color32::TRANSPARENT);
            m.add_triangle(a, a + 1, a + 2);
            m.add_triangle(a, a + 2, a + 3);
        }
        painter.add(egui::Shape::mesh(m));
    }

    // film grain, re-rolled at 24 fps
    {
        let frame = (now * 24.0) as u32;
        for i in 0..260u32 {
            let h = cine_hash(frame.wrapping_mul(2654435761).wrapping_add(i * 977));
            let x = view.left() + (h & 0xffff) as f32 / 65535.0 * view.width();
            let y = view.top() + (h >> 16) as f32 / 65535.0 * view.height();
            let a = 5 + (h % 14) as u8;
            let col = if h & 0x100 != 0 {
                Color32::from_rgba_unmultiplied(255, 255, 255, a)
            } else {
                Color32::from_rgba_unmultiplied(0, 0, 0, a + 6)
            };
            painter.rect_filled(egui::Rect::from_min_size(Pos2::new(x, y), Vec2::splat(1.6)), 0.0, col);
        }
    }

    // heat haze: faint shimmering bands low in the frame
    if snap.cutscene_shimmer > 0.01 {
        let s = snap.cutscene_shimmer.clamp(0.0, 1.0);
        let bands = 9;
        for b in 0..bands {
            let fy = 0.52 + 0.40 * (b as f32 / bands as f32);
            let y0 = view.top() + view.height() * fy;
            let amp = 2.0 + 5.0 * (b as f32 / bands as f32);
            let mut pts = Vec::with_capacity(48);
            for i in 0..=47 {
                let fx = i as f32 / 47.0;
                let x = view.left() + view.width() * fx;
                let w = (fx * 23.0 + now * (2.2 + b as f32 * 0.35) + b as f32 * 1.7).sin()
                    + 0.5 * (fx * 57.0 - now * 3.1 + b as f32).sin();
                pts.push(Pos2::new(x, y0 + w * amp));
            }
            let a = (9.0 * s) as u8 + 2;
            painter.add(egui::Shape::line(pts, Stroke::new(3.0 + b as f32 * 0.6, Color32::from_rgba_unmultiplied(255, 244, 220, a))));
        }
    }

    // animated title card
    if snap.cutscene_title_card {
        let e = cine_ease((t - 0.2) / 1.4);
        let a = (255.0 * vis.max(if t < dur - 0.55 { cine_ease((t - 0.2) / 0.5) } else { 0.0 }).min(fade_out)) as u8;
        let cy = view.top() + view.height() * 0.40;
        let cx = view.center().x;
        let line_w = view.width() * 0.46 * e;
        let accent = Color32::from_rgba_unmultiplied(56, 189, 248, a);
        painter.line_segment([Pos2::new(cx - line_w * 0.5, cy - 38.0), Pos2::new(cx + line_w * 0.5, cy - 38.0)], Stroke::new(2.0, accent));
        painter.line_segment([Pos2::new(cx - line_w * 0.5, cy + 40.0), Pos2::new(cx + line_w * 0.5, cy + 40.0)], Stroke::new(2.0, accent));
        let size = (view.height() * 0.085).clamp(22.0, 46.0);
        tracked_text(&painter, Pos2::new(cx, cy), &snap.cutscene_title, size, lerp_f(size * 0.9, size * 0.12, e), Color32::from_rgba_unmultiplied(248, 250, 252, a), view.width() * 0.92);
        let sa = (a as f32 * cine_ease((t - 0.9) / 0.6)) as u8;
        painter.text(
            Pos2::new(cx, cy + 62.0),
            egui::Align2::CENTER_CENTER,
            &snap.cutscene_subtitle,
            FontId::proportional(14.0),
            Color32::from_rgba_unmultiplied(186, 230, 253, sa),
        );
    }

    // per-shot lower third with airport-specific data
    if !snap.cutscene_lower_third.is_empty() && !snap.cutscene_end_card {
        let slide = cine_ease((t - 0.45) / 0.55);
        let a_all = vis;
        let x0 = view.left() + 52.0 - (1.0 - slide) * 46.0;
        let lines = &snap.cutscene_lower_third;
        let head = !snap.cutscene_title_card;
        let line_h = 19.0;
        let h = lines.len() as f32 * line_h + if head { 30.0 } else { 0.0 } + 8.0;
        let y1 = view.bottom() - 28.0;
        let y0 = y1 - h;
        let a = (255.0 * a_all) as u8;
        painter.rect_filled(
            egui::Rect::from_min_max(Pos2::new(x0 - 14.0, y0), Pos2::new(x0 + 560.0, y1)),
            CornerRadius::same(2),
            Color32::from_rgba_unmultiplied(6, 10, 18, (150.0 * a_all) as u8),
        );
        painter.rect_filled(
            egui::Rect::from_min_max(Pos2::new(x0 - 14.0, y0), Pos2::new(x0 - 10.0, y1)),
            0.0,
            Color32::from_rgba_unmultiplied(56, 189, 248, a),
        );
        let mut y = y0 + 6.0;
        if head {
            let chars = ((t - 0.55) * 60.0).max(0.0) as usize;
            let txt: String = snap.cutscene_title.chars().take(chars).collect();
            painter.text(Pos2::new(x0, y), egui::Align2::LEFT_TOP, txt, FontId::proportional(17.0), Color32::from_rgba_unmultiplied(248, 250, 252, a));
            y += 26.0;
        }
        for (i, l) in lines.iter().enumerate() {
            let chars = ((t - 0.75 - i as f32 * 0.25) * 55.0).max(0.0) as usize;
            let txt: String = l.chars().take(chars).collect();
            painter.text(Pos2::new(x0, y), egui::Align2::LEFT_TOP, txt, FontId::monospace(11.5), Color32::from_rgba_unmultiplied(186, 230, 253, a));
            y += line_h;
        }
    }

    // closing stats end card
    if snap.cutscene_end_card {
        let a_all = cine_ease((t - 0.8) / 0.8);
        let w = (view.width() * 0.34).clamp(300.0, 480.0);
        let rows: [(&str, f32, bool); 6] = [
            ("LANDINGS", snap.total_landings as f32, false),
            ("TAKEOFFS", snap.total_takeoffs as f32, false),
            ("EMERGENCIES HANDLED", snap.total_emergencies_handled as f32, false),
            ("BAGS RESCUED", snap.total_bags_rescued as f32, false),
            ("FINAL REPUTATION", snap.reputation, true),
            ("AIRPORTS UNLOCKED", snap.unlocked_airports.len() as f32, false),
        ];
        let h = 74.0 + rows.len() as f32 * 26.0;
        let rect = egui::Rect::from_center_size(Pos2::new(view.right() - w * 0.5 - 60.0, view.center().y), Vec2::new(w, h));
        painter.rect_filled(rect, CornerRadius::same(6), Color32::from_rgba_unmultiplied(6, 10, 18, (190.0 * a_all) as u8));
        painter.rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0, Color32::from_rgba_unmultiplied(56, 189, 248, (160.0 * a_all) as u8)), egui::StrokeKind::Inside);
        let aa = (255.0 * a_all) as u8;
        painter.text(rect.left_top() + Vec2::new(20.0, 16.0), egui::Align2::LEFT_TOP, "CAREER COMPLETE", FontId::proportional(20.0), Color32::from_rgba_unmultiplied(248, 250, 252, aa));
        painter.text(rect.left_top() + Vec2::new(20.0, 42.0), egui::Align2::LEFT_TOP, "Chief Air Traffic Controller", FontId::proportional(12.5), Color32::from_rgba_unmultiplied(186, 230, 253, aa));
        for (i, (label, val, pct)) in rows.iter().enumerate() {
            let k = cine_ease((t - 1.3 - i as f32 * 0.45) / 0.8);
            let y = rect.top() + 74.0 + i as f32 * 26.0;
            let a = (255.0 * k) as u8;
            painter.text(Pos2::new(rect.left() + 20.0, y), egui::Align2::LEFT_CENTER, *label, FontId::monospace(12.0), Color32::from_rgba_unmultiplied(148, 163, 184, a));
            let txt = if *pct { format!("{:.0}%", val * k) } else { format!("{:.0}", val * k) };
            painter.text(Pos2::new(rect.right() - 20.0, y), egui::Align2::RIGHT_CENTER, txt, FontId::monospace(15.0), Color32::from_rgba_unmultiplied(248, 250, 252, a));
        }
    }

    // skip hint
    if snap.cutscene_elapsed_s > 1.2 {
        let pulse = 0.55 + 0.35 * (now * 2.4).sin();
        painter.text(
            Pos2::new(view.right() - 24.0, view.bottom() - 14.0),
            egui::Align2::RIGHT_BOTTOM,
            "SPACE  \u{2014}  SKIP",
            FontId::monospace(11.0),
            Color32::from_rgba_unmultiplied(226, 232, 240, (200.0 * pulse) as u8),
        );
    }
}

#[inline]
fn lerp_f(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}


fn draw_log_tab(ui: &mut egui::Ui, sim: &Simulation) {
    use crate::state::LogKind;
    let st = &sim.state.stats;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(format!("Reputation {:.0}", sim.state.profile.reputation)).strong());
        ui.separator();
        ui.label(format!("Instructions issued: {}", st.clearances));
        ui.separator();
        ui.colored_label(Color32::from_rgb(255, 190, 90), format!("Go-arounds: {}", st.go_arounds));
        ui.separator();
        ui.colored_label(Color32::from_rgb(255, 110, 110), format!("Incidents: {}", st.incidents));
        ui.separator();
        ui.label(format!("Passenger delay: {:.0} min", st.delays_s / 60.0));
    });
    ui.separator();
    if sim.state.log.is_empty() {
        ui.label("Nothing logged yet. Aircraft will call you — answer them with clearances from the radar or flight strips.");
    }
    egui::ScrollArea::vertical().max_height(480.0).stick_to_bottom(true).show(ui, |ui| {
        for e in &sim.state.log {
            let (tag, col) = match e.kind {
                LogKind::Info => ("INFO", Color32::from_rgb(150, 170, 190)),
                LogKind::Instruction => ("TWR ", Color32::from_rgb(120, 210, 255)),
                LogKind::Request => ("REQ ", Color32::from_rgb(240, 220, 120)),
                LogKind::Warning => ("WARN", Color32::from_rgb(255, 170, 70)),
                LogKind::Incident => ("INCD", Color32::from_rgb(255, 90, 90)),
                LogKind::Score => ("DONE", Color32::from_rgb(120, 230, 150)),
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&e.clock).monospace().size(11.0).color(Color32::from_gray(150)));
                ui.label(RichText::new(tag).monospace().size(11.0).strong().color(col));
                if !e.callsign.is_empty() {
                    ui.label(RichText::new(&e.callsign).strong().size(12.0));
                }
                ui.label(RichText::new(&e.text).size(12.0).color(col));
            });
        }
    });
}
