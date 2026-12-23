use crate::data::airlines::RegionTag;
use crate::data::airports::all_airports;
use crate::render::globe::{dir_of, latlon_of, GlobeView, FOV_TAN};
use crate::sim::tower::{CutsceneKind, InteractableId};
use crate::sim::{AtcCommand, Simulation, UiSnapshot};
use crate::state::story::WeatherType;
use crate::state::GameMode;
use egui::{Align, Color32, CornerRadius, FontId, Layout, Pos2, RichText, Stroke, Vec2};

pub mod cctv;
mod computer;
pub(crate) mod game;
mod hud;
mod world;
pub(crate) mod ops;
pub mod perf;
pub mod keymap;
pub mod gamepad;
pub mod radar;
pub mod theme;

pub use theme::apply_theme;
use theme::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LandingTab {
    NewGame,
    Story,
    Freeform,
    Load,
    Settings,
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

/// Deferred side effects requested by widgets that only hold `&Simulation` while drawing.
pub enum UiReq {
    StopTracking,
    Track(u32),
    Interact(InteractableId),
    ToggleDrone,
    ReplayIntro,
    OpenGlobe,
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
    /// zoomable radar, route builder and view settings
    pub radar: radar::RadarState,
    pub pause_open: bool,
    /// 0 = automatic (scales for 1080p / 4K), otherwise an explicit egui zoom factor
    pub ui_scale: f32,
    /// mouse-look sensitivity multiplier (1 = default) and inverted vertical look
    pub mouse_sens: f32,
    pub invert_y: bool,
    /// set by the window loop: the mouse is locked to first-person look (cursor hidden, the crosshair clicks)
    pub look_locked: bool,
    /// graphics adapters the window can use, the one running now, the saved choice ("" = automatic) and a request to
    /// restart the game on the chosen one (filled / acted on by the window loop)
    pub gpu_list: Vec<String>,
    pub gpu_active: String,
    pub gpu_pref: String,
    pub gpu_restart: bool,
    /// graphics preset chosen (0 Low, 1 Medium, 2 High) and the one the renderer was built with
    pub gfx_quality: u8,
    pub gfx_active: u8,
    /// 3-D scene resolution as a fraction of the window (0.5..1, applied live)
    pub render_scale: f32,
    /// borderless fullscreen (remembered between launches)
    pub fullscreen: bool,
    /// a gamepad is connected: prompts show pad buttons instead of keys
    pub pad_connected: bool,
    /// open the pause menu when the window loses focus during a shift
    pub pause_on_focus_loss: bool,
    /// subtitle text size multiplier (0.85 / 1.0 / 1.25 / 1.5)
    pub caption_scale: f32,
    /// set while drawing: a modal card that needs the pointer is on screen (story ending)
    pub wants_cursor: bool,
    /// toast: (text, ok, expires at egui time)
    pub feedback: Option<(String, bool, f64)>,
    pub cmd_queue: Vec<AtcCommand>,
    pub requests: Vec<UiReq>,
    pub want_computer: bool,
    pub hud_actions_open: bool,
    /// player chose "Exit to desktop" (the window loop saves and quits)
    pub quit_requested: bool,
    /// two-step confirmation for wiping the career
    pub confirm_new_game: bool,
    /// security-camera viewer (selected channel / layout)
    pub cctv: cctv::CctvUi,
    /// volume settings edited in the settings panel; the desktop app copies them into the audio engine every frame
    pub audio: crate::audio::spatial::AudioSettings,
    /// developer tools: time / weather / disaster controls in the ATIS tab (off in normal play; settings.cfg `dev_mode`)
    pub dev_mode: bool,
    /// frame-time overlay (F3), vsync and benchmark progress; filled by the desktop app every frame
    pub perf: perf::PerfInfo,
    /// rebindable keyboard controls (pause menu Controls section, `key_*` lines in settings.cfg)
    pub keymap: keymap::Keymap,
}

impl DesktopUiState {
    /// What to press for an action, as shown in prompts: the gamepad button when a pad is connected, else the bound key.
    pub fn key_hint(&self, a: keymap::Action) -> String {
        use keymap::Action as A;
        if self.pad_connected {
            let b = match a {
                A::Interact => Some("A"),
                A::Computer => Some("Y"),
                A::Cover => Some("X"),
                A::StopTracking => Some("RB"),
                A::Drone => Some("View"),
                A::Sprint => Some("LB"),
                A::Up => Some("RT"),
                A::Down => Some("LT"),
                _ => None,
            };
            if let Some(b) = b {
                return b.to_string();
            }
        }
        self.keymap.label(a)
    }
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
            radar: radar::RadarState::default(),
            pause_open: false,
            ui_scale: 0.0,
            mouse_sens: 1.0,
            invert_y: false,
            look_locked: false,
            gpu_list: Vec::new(),
            gpu_active: String::new(),
            gpu_pref: String::new(),
            gpu_restart: false,
            gfx_quality: 2,
            gfx_active: 2,
            render_scale: 1.0,
            fullscreen: false,
            pad_connected: false,
            pause_on_focus_loss: true,
            caption_scale: 1.0,
            wants_cursor: false,
            feedback: None,
            cmd_queue: Vec::new(),
            requests: Vec::new(),
            want_computer: false,
            hud_actions_open: false,
            quit_requested: false,
            confirm_new_game: false,
            cctv: cctv::CctvUi::default(),
            audio: crate::audio::spatial::AudioSettings::default(),
            dev_mode: false,
            perf: perf::PerfInfo::default(),
            keymap: keymap::Keymap::default(),
        }
    }
}

/// Route an action chosen in a strip / HUD button: commands are queued, routing opens the radar route builder.
pub(crate) fn run_act(st: &mut DesktopUiState, act: ops::Act) {
    match act {
        ops::Act::Cmd(c) => st.cmd_queue.push(c),
        ops::Act::Route(id) => {
            st.selected_ac_id = Some(id);
            st.atc_app = AtcAppTab::Radar;
            st.radar.route.request = Some(id);
            st.want_computer = true;
        }
    }
}

/// Resolve auto / explicit UI scale so the layout reads the same at 1080p and 4K.
fn apply_ui_scale(ctx: &egui::Context, st: &DesktopUiState) {
    let target = if st.ui_scale > 0.01 {
        st.ui_scale.clamp(0.6, 3.0)
    } else {
        let native = ctx.native_pixels_per_point().unwrap_or(1.0);
        let phys_w = ctx.content_rect().width() * ctx.pixels_per_point();
        if native >= 1.45 { 1.0 } else { ((phys_w / 1920.0).clamp(1.0, 2.0) * 4.0).round() / 4.0 }
    };
    if (ctx.zoom_factor() - target).abs() > 0.01 {
        ctx.set_zoom_factor(target);
    }
}

fn drain_requests(sim: &mut Simulation, st: &mut DesktopUiState, ctx: &egui::Context) {
    for r in std::mem::take(&mut st.requests) {
        match r {
            UiReq::StopTracking => sim.stop_tracking(),
            UiReq::Track(id) => sim.look_at_aircraft(id),
            UiReq::Interact(id) => sim.interact_with(id),
            UiReq::ToggleDrone => sim.toggle_drone(),
            UiReq::ReplayIntro => sim.tower.start_tower_entry_cutscene(),
            UiReq::OpenGlobe => {
                st.globe_open = true;
                st.globe_launch = None;
                st.globe.fly = None;
                if let Some((la, lo)) = latlon_of(&sim.state.current_airport) {
                    st.globe.lat = la;
                    st.globe.lon = lo;
                    st.globe.dist = 2.6;
                    st.globe.selected = all_airports().iter().position(|a| a.icao == sim.state.current_airport);
                }
                sim.tower.computer_open = false;
            }
        }
    }
    let now = ctx.input(|i| i.time);
    for c in std::mem::take(&mut st.cmd_queue) {
        let r = sim.issue_command(c);
        st.feedback = Some(match r {
            Ok(m) => (m, true, now + 3.5),
            Err(e) => (e, false, now + 5.5),
        });
    }
    if st.want_computer {
        st.want_computer = false;
        if sim.state.mode != GameMode::Landing {
            sim.tower.cutscene = CutsceneKind::None;
            if !sim.tower.computer_open {
                sim.try_open_computer();
            }
        }
    }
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
    apply_ui_scale(&ctx, ui_state);
    ui_state.radar_sweep = (ui_state.radar_sweep + dt * 1.4) % std::f32::consts::TAU;
    let rect = ctx.content_rect();
    let aspect = (rect.width() / rect.height().max(1.0)).clamp(0.4, 4.0);
    let snap = sim.ui_snapshot_with_aspect(aspect);

    // 1. Top bar
    if !sim.tower.cctv_open {
        hud::menubar(root_ui, sim, ui_state, &snap, fps);
    }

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
        hud::toast(&ctx, ui_state);
        drain_requests(sim, ui_state, &ctx);
        return;
    }

    // 3. Anamorphic 2.39:1 cinema cutscene overlay
    if snap.cutscene != CutsceneKind::None {
        draw_cutscene(root_ui, &ctx, sim, &snap);
    } else if !snap.computer_open && !sim.tower.cctv_open {
        // 4. First-person tower HUD
        if !sim.player.is_away() {
            hud::draw_tower_hud(&ctx, sim, ui_state, &snap);
            if snap.mode != GameMode::Landing {
                game::draw_hud(&ctx, sim);
            }
        }
        world::draw(&ctx, sim, &snap);
        let sig = tutorial_signals(sim, ui_state);
        crate::tutorial::draw(&ctx, &mut ui_state.tutorial, &sig);
    }

    // 5. Interactive ATC computer
    if snap.computer_open && snap.cutscene == CutsceneKind::None {
        computer::draw_atc_computer(&ctx, sim, ui_state, &snap, save_disk_fn, load_disk_fn);
        let sig = crate::tutorial::Signals { computer_open: true, ..tutorial_signals(sim, ui_state) };
        crate::tutorial::draw(&ctx, &mut ui_state.tutorial, &sig);
    }

    // 5b. Security camera (CCTV) viewer
    cctv::draw(&ctx, sim, ui_state, &snap);

    // 6. Story ending modal
    ui_state.wants_cursor = snap.story_ending_triggered && !ui_state.ending_dismissed;
    // 6b. stairwell door menu (no destinations yet: the stairs lead nowhere for now)
    if sim.tower.stair_menu_open && snap.cutscene == CutsceneKind::None && !ui_state.pause_open {
        ui_state.wants_cursor = true;
        let mut close = false;
        egui::Area::new(egui::Id::unique("stair_menu")).anchor(egui::Align2::CENTER_CENTER, Vec2::new(0.0, -30.0)).order(egui::Order::Foreground).show(&ctx, |ui| {
            glass_frame().inner_margin(egui::Margin::same(18)).show(ui, |ui| {
                ui.set_width(340.0);
                ui.label(RichText::new(tracked("STAIRWELL")).color(AMBER).strong().size(12.0));
                ui.label(RichText::new("Stair 1").color(Color32::WHITE).strong().size(20.0));
                rule(ui);
                ui.add_space(30.0);
                ui.add_space(30.0);
                rule(ui);
                ui.horizontal(|ui| {
                    if btn(ui, "Close  [Esc]", Kind::Ghost).clicked() {
                        close = true;
                    }
                });
            });
        });
        if close {
            sim.tower.stair_menu_open = false;
        }
    }
    // 6a. shift score feedback + end-of-shift report (F-GAME-01)
    if snap.cutscene == CutsceneKind::None && snap.mode != GameMode::Landing && !ui_state.pause_open {
        game::draw_feedback(&ctx, sim);
        if !ui_state.wants_cursor && !ui_state.pause_open && game::draw_report(&ctx, sim) {
            ui_state.wants_cursor = true;
        }
    }
    if snap.story_ending_triggered && !ui_state.ending_dismissed {
        egui::Area::new(egui::Id::unique("ending_modal")).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).order(egui::Order::Foreground).show(&ctx, |ui| {
            glass_frame().inner_margin(egui::Margin::same(24)).show(ui, |ui| {
                ui.set_width(520.0);
                ui.label(RichText::new(tracked("CAREER COMPLETE")).color(AMBER).strong().size(12.0));
                ui.label(RichText::new("Chief Air Traffic Controller").color(Color32::WHITE).strong().size(26.0));
                ui.add_space(6.0);
                ui.label(RichText::new("All 7 story chapters completed. All 28 airports are unlocked.").color(TEXT_DIM));
                rule(ui);
                ui.horizontal_wrapped(|ui| {
                    chip(ui, &format!("LANDINGS {}", snap.total_landings), CYAN);
                    chip(ui, &format!("TAKEOFFS {}", snap.total_takeoffs), CYAN);
                    chip(ui, &format!("EMERGENCIES {}", snap.total_emergencies_handled), AMBER);
                    chip(ui, &format!("BAGS RESCUED {}", snap.total_bags_rescued), GREEN);
                    chip(ui, &format!("REPUTATION {:.0}%", snap.reputation), GREEN);
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if btn(ui, "Replay ending flyover", Kind::Ghost).clicked() {
                        sim.tower.start_story_ending_cutscene();
                        ui_state.ending_dismissed = true;
                    }
                    if btn(ui, "Continue in free shift", Kind::Primary).clicked() {
                        ui_state.ending_dismissed = true;
                    }
                });
            });
        });
    }

    // 7. captions, toast, pause
    if !ui_state.pause_open && !sim.tower.cctv_open {
        hud::captions(&ctx, &snap, ui_state.caption_scale);
    }
    hud::toast(&ctx, ui_state);
    if ui_state.pause_open && snap.cutscene == CutsceneKind::None {
        hud::pause_panel(&ctx, sim, ui_state, &snap, save_disk_fn, toggle_fullscreen_req);
    }
    perf::draw(&ctx, &ui_state.perf, &ui_state.gpu_active, sim.aircraft.len());
    drain_requests(sim, ui_state, &ctx);
}

fn draw_cutscene(root_ui: &mut egui::Ui, ctx: &egui::Context, sim: &mut Simulation, snap: &UiSnapshot) {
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
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::unique("cutscene_fade_veil")));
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
                .fill(Color32::from_rgba_unmultiplied(3, 5, 9, 252))
                .inner_margin(egui::Margin::symmetric(24, 8))
                .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 18))),
        )
        .show(root_ui, |ui| {
            if bar_h < 36.0 {
                return;
            }
            ui.horizontal_centered(|ui| {
                let rec_on = (now * 1.6).fract() < 0.65;
                let (r, _) = ui.allocate_exact_size(Vec2::new(12.0, 12.0), egui::Sense::hover());
                ui.painter().circle_filled(r.center(), 4.5, if rec_on { Color32::from_rgb(239, 68, 68) } else { Color32::from_rgb(110, 40, 40) });
                ui.label(RichText::new("REC").color(Color32::from_rgb(239, 90, 90)).monospace().strong().size(11.0));
                chip(ui, &format!("CAM {:02}/{:02}  {}", shot_n, shot_total_n, snap.cutscene_shot_tag), AMBER);
                ui.add_space(6.0);
                ui.label(RichText::new(&snap.cutscene_title).color(Color32::WHITE).strong().size(14.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn(ui, "Skip  [Space]", Kind::Ghost).clicked() {
                        do_skip = true;
                    }
                    let frames = (el * 24.0) as u32;
                    ui.label(RichText::new(format!("TC {:02}:{:02}:{:02}", frames / 1440, (frames / 24) % 60, frames % 24)).color(TEXT_MUTE).monospace().size(11.0));
                });
            });
        });

    egui::Panel::bottom("cutscene_bottom")
        .exact_size(bar_h)
        .frame(
            egui::Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(3, 5, 9, 252))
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
                let fill_rect = egui::Rect::from_min_size(rect.min, Vec2::new(rect.width() * snap.cutscene_progress.clamp(0.0, 1.0), rect.height()));
                ui.painter().rect_filled(fill_rect, 2.0, AMBER);
                for &c in &snap.cutscene_cuts {
                    let x = rect.left() + rect.width() * c;
                    ui.painter().rect_filled(egui::Rect::from_min_size(Pos2::new(x - 1.0, rect.top() - 2.0), Vec2::new(2.0, 8.0)), 0.0, Color32::from_rgba_unmultiplied(4, 6, 10, 230));
                }
                ui.add_space(7.0);
                ui.label(RichText::new(&snap.cutscene_subtitle).color(Color32::from_rgb(241, 245, 249)).size(14.5));
            });
        });

    draw_cutscene_fx(ctx, snap, screen, bar_h, now);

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
}

fn menu_item(ui: &mut egui::Ui, title: &str, sub: &str, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(330.0, 62.0), egui::Sense::click());
    let t = ui.ctx().animate_bool_with_time(resp.id, resp.hovered() || selected, 0.12);
    let p = ui.painter();
    if t > 0.0 {
        let a = (t * 34.0) as u8;
        p.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(255, 255, 255, a));
        p.rect_filled(egui::Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())), 0.0, AMBER.gamma_multiply(t.max(if selected { 1.0 } else { 0.0 })));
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
    // cinematic vignette: dark on the left where the menu sits, soft top/bottom bars
    {
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::unique("menu_vignette")));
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
    egui::Area::new(egui::Id::unique("menu_column"))
        .anchor(egui::Align2::LEFT_CENTER, Vec2::new(56.0, -30.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.set_width(340.0);
            ui.label(RichText::new(tracked("ATC CAREER SIMULATOR")).color(AMBER).size(11.0).strong());
            ui.add_space(4.0);
            ui.label(RichText::new("DAS").color(Color32::WHITE).size(30.0).strong());
            ui.add(egui::Label::new(RichText::new("FLUGLOTSEN").color(Color32::WHITE).size(44.0).strong()).extend());
            let (r, _) = ui.allocate_exact_size(Vec2::new(330.0, 3.0), egui::Sense::hover());
            ui.painter().rect_filled(egui::Rect::from_min_size(r.min, Vec2::new(96.0, 3.0)), 0.0, AMBER);
            ui.add_space(22.0);
            let has_progress = sim.state.profile.story_chapter > 1 || sim.state.profile.story_completed || sim.state.profile.xp > 0;
            for (tab, title, sub) in [
                (LandingTab::NewGame, "New Game", "Start a fresh career from chapter 1"),
                (LandingTab::Story, if has_progress { "Continue Career" } else { "Career Story" }, "Seven chapters, Lapland to Atlanta"),
                (LandingTab::Freeform, "Free Shift", "Pick any airport on the globe"),
                (LandingTab::Load, "Load Game", "Resume a save or import a code"),
            ] {
                if tab == LandingTab::Load && menu_item(ui, "Tutorial", "Guided first shift at San Francisco", false).clicked() {
                    sim.state.difficulty.level = 0.3;
                    sim.start_freeform("KSFO", Some(14.0), Some(WeatherType::Clear));
                    ui_state.tutorial = Some(0);
                }
                if menu_item(ui, title, sub, ui_state.landing_tab == tab).clicked() {
                    ui_state.landing_tab = tab;
                    ui_state.confirm_new_game = false;
                }
            }
            if menu_item(ui, "Settings", "Graphics, audio, controls", ui_state.landing_tab == LandingTab::Settings).clicked() {
                ui_state.landing_tab = LandingTab::Settings;
                ui_state.confirm_new_game = false;
            }
            if menu_item(ui, "Exit to Desktop", "Save and quit", false).clicked() {
                ui_state.quit_requested = true;
            }
        });

    // difficulty column (story + free shift)
    if matches!(ui_state.landing_tab, LandingTab::NewGame | LandingTab::Story | LandingTab::Freeform) {
        egui::Area::new(egui::Id::unique("menu_difficulty"))
            .anchor(egui::Align2::LEFT_CENTER, Vec2::new(940.0, -30.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(8, 12, 20, 205))
                    .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 28)))
                    .inner_margin(egui::Margin::same(18))
                    .corner_radius(CornerRadius::same(3))
                    .show(ui, |ui| {
                        ui.set_width(292.0);
                        ui.label(RichText::new(tracked("DIFFICULTY")).color(AMBER).size(13.0).strong());
                        ui.add_space(6.0);
                        difficulty_panel(ui, &mut sim.state.difficulty, true);
                    });
            });
    }

    // detail panel
    egui::Area::new(egui::Id::unique("menu_detail"))
        .anchor(egui::Align2::LEFT_CENTER, Vec2::new(430.0, -30.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(8, 12, 20, 205))
                .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 28)))
                .inner_margin(egui::Margin::same(20))
                .corner_radius(CornerRadius::same(3))
                .show(ui, |ui| {
                    ui.set_width(450.0);
                    ui.set_min_height(430.0);
                    let heading = match ui_state.landing_tab {
                        LandingTab::NewGame => "NEW GAME",
                        LandingTab::Story => "CAREER STORY",
                        LandingTab::Freeform => "FREE SHIFT",
                        LandingTab::Load => "LOAD GAME",
                        LandingTab::Settings => "SETTINGS",
                    };
                    ui.label(RichText::new(tracked(heading)).color(AMBER).size(13.0).strong());
                    ui.add_space(8.0);
                    match ui_state.landing_tab {
                        LandingTab::NewGame => {
                            ui.label(RichText::new("A new career").color(Color32::WHITE).strong().size(17.0));
                            ui.add_space(4.0);
                            ui.label(RichText::new("You start as a trainee at your first tower. Pick a difficulty on the right, then begin. A short guided intro plays, and the first aircraft will call you within seconds. Press Tab to open the ATC computer and answer them.").color(TEXT_MUTE).size(13.0));
                            ui.add_space(10.0);
                            let progress = sim.state.profile.story_chapter > 1 || sim.state.profile.story_completed || sim.state.profile.xp > 0;
                            if progress && !ui_state.confirm_new_game {
                                ui.label(RichText::new("You have an existing career. Starting a new game erases that progress (the file is overwritten at the next autosave).").color(AMBER_SOFT).size(12.5));
                                ui.add_space(8.0);
                            }
                            ui.add_space(8.0);
                            let label = if progress && !ui_state.confirm_new_game { "Start new game..." } else if progress { "Yes, erase and start over" } else { "Start new game" };
                            ui.horizontal(|ui| {
                                if ui.add_sized([260.0, 44.0], cta(label)).clicked() {
                                    if progress && !ui_state.confirm_new_game {
                                        ui_state.confirm_new_game = true;
                                    } else {
                                        ui_state.confirm_new_game = false;
                                        sim.new_game();
                                        ui_state.tutorial = Some(0);
                                    }
                                }
                                if ui_state.confirm_new_game && btn(ui, "Cancel", Kind::Ghost).clicked() {
                                    ui_state.confirm_new_game = false;
                                }
                            });
                        }
                        LandingTab::Story => {
                            ui.label(RichText::new("Seven chapters, one career").color(Color32::WHITE).strong().size(17.0));
                            ui.add_space(4.0);
                            ui.label(RichText::new("Begin in Arctic Lapland (ESUP Pajala) beneath the Aurora Borealis, advance through San Diego, Geneva, San Francisco's simultaneous landings, Kai Tak's Kowloon approach, London Heathrow, and finish in Atlanta.").color(TEXT_DIM));
                            ui.add_space(10.0);
                            ui.label(RichText::new("On the ground you pick the taxiways yourself on the radar: click the highlighted taxiway nodes, check the readout, and issue the route. Raise the difficulty to take away the automatic help.").color(TEXT_MUTE).size(13.0));
                            ui.add_space(16.0);
                            let ch = sim.state.profile.story_chapter;
                            let label = if ch > 1 { format!("Continue: chapter {ch}") } else { "Start story".to_string() };
                            if ui.add_sized([260.0, 44.0], cta(&label)).clicked() {
                                sim.start_story();
                            }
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
                                ui.label(RichText::new("Hour").color(TEXT_DIM));
                                ui.add(egui::Slider::new(&mut ui_state.freeform_hour, 0.0..=23.5).step_by(0.5));
                                egui::ComboBox::from_id_salt("freeform_w_combo").selected_text(format!("{:?}", ui_state.freeform_weather)).show_ui(ui, |ui| {
                                    for w in [WeatherType::Clear, WeatherType::Cloudy, WeatherType::Rain, WeatherType::Fog, WeatherType::Snow, WeatherType::Thunderstorm] {
                                        ui.selectable_value(&mut ui_state.freeform_weather, w, format!("{w:?}"));
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            if let Some(i) = ui_state.globe.selected.or(ui_state.globe.hovered) {
                                let aps = all_airports();
                                let ap = aps[i];
                                card_frame().show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    airport_card(ui, ap);
                                    ui.add_space(4.0);
                                    if ui.add_enabled(ui_state.globe.fly.is_none(), cta(&format!("Fly to {}", ap.icao))).clicked() {
                                        ui_state.globe_launch = Some((ap.icao.to_string(), true));
                                        ui_state.selected_freeform_icao = ap.icao.to_string();
                                        ui_state.globe.start_fly(ap.icao);
                                    }
                                });
                            } else {
                                muted(ui, "Pick an airport on the globe, or from the list below.");
                            }
                            ui.add_space(4.0);
                            egui::ScrollArea::vertical().max_height(250.0).show(ui, |ui| {
                                for (ap_idx, ap) in all_airports().into_iter().enumerate() {
                                    if let Some(tag) = ui_state.region_filter {
                                        if ap.region != tag {
                                            continue;
                                        }
                                    }
                                    let selected = ui_state.selected_freeform_icao == ap.icao;
                                    let label = format!("{} ({})  {}, {}   {} RWY", ap.icao, ap.iata, ap.city, ap.country, ap.runways.len());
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
                                if ui.add(cta("Resume local save")).clicked() {
                                    match load_disk_fn(sim) {
                                        Ok(()) => ui_state.status_msg = "Loaded local desktop save.".to_string(),
                                        Err(e) => ui_state.status_msg = e,
                                    }
                                }
                                if btn(ui, "Import DFL1 code", Kind::Info).clicked() {
                                    let code = ui_state.save_code_buf.trim().to_string();
                                    match sim.state.import_save_code(&code) {
                                        Ok(()) => {
                                            sim.rebuild_for_current_airport();
                                            ui_state.status_msg = "Imported save code.".to_string();
                                        }
                                        Err(e) => ui_state.status_msg = e,
                                    }
                                }
                            });
                            ui.add_space(6.0);
                            ui.add(egui::TextEdit::multiline(&mut ui_state.save_code_buf).desired_rows(4).desired_width(f32::INFINITY).hint_text("Paste a DFL1:... save code here"));
                            if !ui_state.status_msg.is_empty() {
                                ui.label(RichText::new(&ui_state.status_msg).color(GREEN));
                            }
                        }
                        LandingTab::Settings => {
                            let h = (ctx.content_rect().height() - 220.0).clamp(300.0, 900.0);
                            egui::ScrollArea::vertical().id_salt("menu_settings").max_height(h).auto_shrink([false, true]).show(ui, |ui| {
                                ui.set_width(436.0);
                                hud::settings_sections(ctx, ui, ui_state);
                            });
                        }
                    }
                });
        });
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
    egui::Area::new(egui::Id::unique("globe_area"))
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
                painter.rect_filled(bg, CornerRadius::same(2), Color32::from_rgba_unmultiplied(6, 10, 17, if sel || hov { 230 } else { 160 }));
                painter.rect_stroke(bg, CornerRadius::same(2), Stroke::new(1.0, col.gamma_multiply(0.9)), egui::StrokeKind::Inside);
                painter.galley(lp, galley, Color32::WHITE);
            }
            // subtle hint
            if !flying {
                painter.text(
                    Pos2::new(rect.center().x, rect.max.y - 16.0),
                    egui::Align2::CENTER_BOTTOM,
                    "Drag to spin   |   Scroll to zoom   |   Click an airport",
                    FontId::proportional(12.0),
                    Color32::from_rgba_unmultiplied(220, 230, 255, 150),
                );
            }
        });
    let _ = (sel_before, FOV_TAN);
}

fn airport_card(ui: &mut egui::Ui, ap: &crate::data::airports::AirportDef) {
    ui.label(RichText::new(format!("{}  {}", ap.icao, ap.name)).color(Color32::WHITE).strong().size(16.0));
    ui.label(RichText::new(format!("{}, {}  ({})", ap.city, ap.country, ap.iata)).color(TEXT_DIM));
    ui.horizontal(|ui| {
        pips(ui, ap.difficulty.clamp(1, 5), AMBER);
        ui.label(RichText::new(format!("{} runway(s)   {} gates/stands   {} ft", ap.runways.len(), ap.gate_nodes().count(), ap.elevation_ft)).color(TEXT_MUTE).size(12.0));
    });
    ui.label(RichText::new(ap.famous_for).italics().size(12.5).color(AMBER_SOFT));
    ui.add_space(2.0);
    ui.label(RichText::new(ap.description).size(12.5).color(TEXT_DIM));
    if crate::data::real::has_geo(ap.icao) {
        ui.label(RichText::new("Real-world surveyed layout (OpenStreetMap)").size(11.5).color(GREEN));
    }
}

/// In-game globe: transfer / unlock panel.
fn draw_globe_panel(ctx: &egui::Context, sim: &mut Simulation, ui_state: &mut DesktopUiState, snap: &UiSnapshot) {
    let _ = sim;
    let airports = all_airports();
    egui::Area::new(egui::Id::unique("globe_panel"))
        .anchor(egui::Align2::RIGHT_CENTER, Vec2::new(-18.0, 10.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            glass_frame().show(ui, |ui| {
                ui.set_width(360.0);
                ui.horizontal(|ui| {
                    section_label(ui, "Global airport network");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(format!("${}", snap.budget)).color(GREEN).monospace().strong());
                    });
                });
                rule(ui);
                let idx = ui_state.globe.selected.or(ui_state.globe.hovered);
                match idx {
                    Some(i) => {
                        let ap = airports[i];
                        airport_card(ui, ap);
                        rule(ui);
                        let unlocked = snap.unlocked_airports.iter().any(|x| x == ap.icao);
                        let current = snap.airport_icao == ap.icao;
                        let txt = if current {
                            "You are here".to_string()
                        } else if unlocked {
                            format!("Transfer to {}", ap.icao)
                        } else {
                            format!("Unlock and fly  ${}", ap.unlock_cost)
                        };
                        let can = !current && (unlocked || snap.budget >= ap.unlock_cost) && ui_state.globe.fly.is_none();
                        if ui.add_enabled(can, cta(&txt)).clicked() {
                            ui_state.globe_launch = Some((ap.icao.to_string(), false));
                            ui_state.globe.start_fly(ap.icao);
                        }
                        if !unlocked && snap.budget < ap.unlock_cost {
                            ui.label(RichText::new("Not enough budget to unlock this tower yet.").color(RED).size(12.0));
                        }
                    }
                    None => {
                        muted(ui, "Select an airport pin on the globe.");
                    }
                }
                rule(ui);
                if btn(ui, "Close globe", Kind::Ghost).clicked() {
                    ui_state.globe_open = false;
                    ui_state.globe.fly = None;
                    ui_state.globe_launch = None;
                }
            });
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
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("cutscene_fx")));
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
        let accent = Color32::from_rgba_unmultiplied(255, 176, 32, a);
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
            Color32::from_rgba_unmultiplied(255, 176, 32, a),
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
        painter.rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 176, 32, (160.0 * a_all) as u8)), egui::StrokeKind::Inside);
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Every non-ASCII character used by the UI sources must exist in the bundled fonts (no tofu boxes).
    #[test]
    fn ui_text_has_no_missing_glyphs() {
        let sources = [
            include_str!("desktop_ui.rs"),
            include_str!("desktop_ui/theme.rs"),
            include_str!("desktop_ui/ops.rs"),
            include_str!("desktop_ui/radar.rs"),
            include_str!("desktop_ui/computer.rs"),
            include_str!("desktop_ui/hud.rs"),
            include_str!("tutorial.rs"),
        ];
        let mut chars = std::collections::BTreeSet::new();
        for src in sources {
            for c in src.chars() {
                if !c.is_ascii() {
                    chars.insert(c);
                }
            }
            let mut rest = src;
            while let Some(i) = rest.find("\\u{") {
                rest = &rest[i + 3..];
                if let Some(j) = rest.find('}') {
                    if let Some(c) = u32::from_str_radix(&rest[..j], 16).ok().and_then(char::from_u32) {
                        chars.insert(c);
                    }
                }
            }
        }
        // the test file itself mentions the escape pattern; drop the replacement artifacts
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear();
        let mut missing = Vec::new();
        ctx.fonts_mut(|f| {
            for &c in &chars {
                for fam in [egui::FontId::proportional(14.0), egui::FontId::monospace(14.0)] {
                    // zero-advance spacing characters (hair space used for tracking) are laid out without a glyph
                    if !c.is_whitespace() && !f.has_glyph(&fam, c) {
                        missing.push((c, format!("U+{:04X}", c as u32), fam.family.to_string()));
                    }
                }
            }
        });
        // the prompt text from the tower and the airport texts are ASCII + these few punctuation marks
        assert!(missing.is_empty(), "glyphs missing from the default fonts: {:?}", missing);
    }

    #[test]
    fn radar_map_and_routing_work_on_ksfo() {
        let sim = crate::sim::Simulation::new();
        let ap = crate::data::airports::find_airport("KSFO").unwrap();
        let net = crate::sim::taxinet::TaxiNet::build(ap);
        let map = radar::RadarMap::build(ap, &net, 0);
        assert!(map.nodes.len() > 500 && !map.edges.is_empty() && !map.runways.is_empty());
        assert!(!map.labels.is_empty(), "taxiway labels");
        assert!(!map.hold_bars.is_empty(), "hold-short bars");
        let gate = net.gates.first().unwrap().clone();
        let rw = ap.runways[0].node_a.to_string();
        let path = radar::shortest_path(&map, &net, &gate, &rw, None);
        assert!(path.len() > 3, "path gate -> runway");
        assert!(net.validate_route(&path).is_ok(), "shortest path is a valid taxi route");
        let text = ops::readout(&net, &path, None, "", "");
        assert!(text.starts_with("Taxi via"), "{text}");
        assert_eq!(ops::phonetic("B4"), "Bravo Four");
        let _ = sim;
    }
}

/// What the tutorial coach can see of the game (its hands-on goals).
fn tutorial_signals(sim: &Simulation, st: &DesktopUiState) -> crate::tutorial::Signals {
    use crate::sim::aircraft::FlightPhase;
    crate::tutorial::Signals {
        computer_open: sim.tower.computer_open,
        drone_active: sim.tower.drone.active,
        relief_active: sim.relief.active,
        aircraft_selected: st.selected_ac_id.is_some(),
        landing_cleared: sim.aircraft.iter().filter(|a| a.cleared_to_land && matches!(a.phase, FlightPhase::InboundApproach | FlightPhase::FinalApproach)).count() as u32,
        route_started: sim.aircraft.iter().filter(|a| a.player_route && a.taxi_cleared).count() as u32 + st.radar.route.active as u32,
        departure_cleared: sim.aircraft.iter().filter(|a| a.cleared_line_up || a.cleared_for_takeoff).count() as u32,
    }
}
