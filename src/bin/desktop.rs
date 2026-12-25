// release builds on Windows run without a console window; crashes go to crash.log instead
#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]
#[cfg(not(target_arch = "wasm32"))]
mod desktop_app {
use das_fluglotsen::desktop_ui::{apply_theme, draw_desktop_ui, AtcAppTab, DesktopUiState};
use das_fluglotsen::render::{QualityProfile, Renderer};
use das_fluglotsen::sim::tower::CutsceneKind;
use das_fluglotsen::sim::Simulation;
use das_fluglotsen::state::GameMode;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use das_fluglotsen::desktop_ui::keymap::Action;
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowAttributes, WindowId};

fn desktop_save_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    #[cfg(not(target_os = "windows"))]
    let base = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join(".local/share"))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("dasFluglotsen").join("save.dfl")
}

fn settings_path(save: &PathBuf) -> PathBuf {
    save.with_file_name("settings.cfg")
}

/// Difficulty and UI scale live next to the save file so they apply to every game.
fn save_settings(sim: &Simulation, ui: &DesktopUiState, save: &PathBuf) {
    let p = settings_path(save);
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = write_atomic(
        &p,
        &(format!(
            "difficulty={:.3}\nui_scale={:.3}\nmouse_sens={:.3}\ninvert_y={}\ngpu={}\nvol_master={:.3}\nvol_voice={:.3}\nvol_ambience={:.3}\nmuted={}\ndev_mode={}\nvsync={}\nperf_overlay={}\n",
            sim.state.difficulty.level,
            ui.ui_scale,
            ui.mouse_sens,
            if ui.invert_y { 1 } else { 0 },
            ui.gpu_pref.replace('\n', " "),
            ui.audio.master,
            ui.audio.voice,
            ui.audio.ambience,
            if ui.audio.muted { 1 } else { 0 },
            if ui.dev_mode { 1 } else { 0 },
            if ui.perf.vsync { 1 } else { 0 },
            if ui.perf.overlay { 1 } else { 0 }
        ) + &format!(
            "gfx_quality={}\nrender_scale={:.2}\nfullscreen={}\ncaption_scale={:.2}\nfocus_pause={}\n",
            ui.gfx_quality,
            ui.render_scale,
            if ui.fullscreen { 1 } else { 0 },
            ui.caption_scale,
            if ui.pause_on_focus_loss { 1 } else { 0 }
        ) + &ui.keymap.to_cfg()),
        false,
    );
}

/// Write `data` to `path` without ever leaving a half-written file: write `<path>.tmp`, flush it to disk, keep the
/// previous file as `<path>.bak` when `backup` is set, then rename the new file into place.
fn write_atomic(path: &PathBuf, data: &str, backup: bool) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = path.with_extension("tmp");
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(data.as_bytes())?;
        f.sync_all()?;
    }
    if backup && path.exists() {
        let _ = std::fs::copy(path, path.with_extension("bak"));
    }
    std::fs::rename(&tmp, path)
}

fn load_settings(sim: &mut Simulation, ui: &mut DesktopUiState, save: &PathBuf) {
    let Ok(raw) = std::fs::read_to_string(settings_path(save)) else { return };
    for line in raw.lines() {
        if let Some((k, v)) = line.split_once('=') {
            if k.trim() == "gpu" {
                ui.gpu_pref = v.trim().to_string();
                continue;
            }
            if ui.keymap.read_cfg(k.trim(), v.trim()) {
                continue;
            }
            match (k.trim(), v.trim().parse::<f32>()) {
                ("difficulty", Ok(d)) => sim.state.difficulty.level = d.clamp(0.0, 1.0),
                ("ui_scale", Ok(u)) => ui.ui_scale = if u <= 0.01 { 0.0 } else { u.clamp(0.6, 3.0) },
                ("mouse_sens", Ok(m)) => ui.mouse_sens = m.clamp(0.2, 3.0),
                ("invert_y", Ok(i)) => ui.invert_y = i > 0.5,
                ("vol_master", Ok(v)) => ui.audio.master = v.clamp(0.0, 1.0),
                ("vol_voice", Ok(v)) => ui.audio.voice = v.clamp(0.0, 1.0),
                ("vol_ambience", Ok(v)) => ui.audio.ambience = v.clamp(0.0, 1.0),
                ("muted", Ok(v)) => ui.audio.muted = v > 0.5,
                ("dev_mode", Ok(v)) => ui.dev_mode = v > 0.5,
                ("vsync", Ok(v)) => ui.perf.vsync = v > 0.5,
                ("perf_overlay", Ok(v)) => ui.perf.overlay = v > 0.5,
                ("gfx_quality", Ok(v)) => ui.gfx_quality = (v.round() as i32).clamp(0, 2) as u8,
                ("render_scale", Ok(v)) => ui.render_scale = v.clamp(0.5, 1.0),
                ("fullscreen", Ok(v)) => ui.fullscreen = v > 0.5,
                ("caption_scale", Ok(v)) => ui.caption_scale = v.clamp(0.7, 2.0),
                ("focus_pause", Ok(v)) => ui.pause_on_focus_loss = v > 0.5,
                _ => {}
            }
        }
    }
}

pub(crate) fn save_to_disk(sim: &Simulation, path: &PathBuf) -> Result<String, String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Failed creating save dir: {e}"))?;
    }
    let code = sim.state.export_save_code();
    write_atomic(path, &code, true).map_err(|e| format!("Failed writing save file: {e}"))?;
    Ok(path.display().to_string())
}

pub(crate) fn load_from_disk(sim: &mut Simulation, path: &PathBuf) -> Result<(), String> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("No local save found ({e})"))?;
    if let Err(e) = sim.state.import_save_code(raw.trim()) {
        // a damaged save: fall back to the copy kept from the autosave before it
        let bak = std::fs::read_to_string(path.with_extension("bak")).map_err(|_| e.clone())?;
        sim.state.import_save_code(bak.trim()).map_err(|_| e)?;
        eprintln!("save.dfl was damaged; loaded save.bak instead");
    }
    sim.rebuild_for_current_airport();
    Ok(())
}

fn fixed_dt() -> Option<f32> {
    static F: std::sync::OnceLock<Option<f32>> = std::sync::OnceLock::new();
    *F.get_or_init(|| std::env::var("DFL_FIXED_DT").ok().and_then(|v| v.parse::<f32>().ok()).filter(|v| *v > 0.0))
}

/// `--benchmark [seconds]`: a fixed KSFO scene (17:15, live traffic, slow 360-degree pan from the cab) with vsync
/// off; frame times after a 3 s warm-up go to `benchmark.txt` next to the save, then the game exits.
struct Bench {
    secs: f32,
    /// warm-up: frames and seconds rendered before measuring (the first frames compile pipelines and upload assets)
    warm_frames: u32,
    warm_t: f32,
    /// seconds measured so far
    t: f32,
    samples: Vec<f32>,
}

impl Bench {
    fn warming(&self) -> bool {
        self.warm_frames < 30 || self.warm_t < BENCH_WARMUP_S
    }
    fn done(&self) -> bool {
        !self.warming() && self.t >= self.secs
    }
}

const BENCH_WARMUP_S: f32 = 3.0;

/// An input command shared by the keyboard and the gamepad.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Cmd {
    Escape,
    Menu(u8),
    Act(Action),
}

struct DesktopApp {
    smoke_test: bool,
    bench: Option<Bench>,
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    gilrs: Option<gilrs::Gilrs>,
    /// gamepad buttons held last frame (edge detection), sprint/up/down held this frame
    pad_prev: u32,
    pad_held: (bool, bool, bool),
    /// on-screen pointer driven by the right stick while the mouse cursor is free (menus, computer)
    pad_cursor: Option<egui::Pos2>,
    /// A was pressed: click at this point in the next egui pass
    pad_click: Option<egui::Pos2>,
    /// fullscreen state last applied to the window (the setting is applied once per change)
    fs_applied: Option<bool>,
    shoot_frames: Option<u32>,
    save_path: PathBuf,
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    egui_ctx: egui::Context,
    egui_state: Option<egui_winit::State>,
    egui_renderer: Option<egui_wgpu::Renderer>,
    sim: Simulation,
    ui_state: DesktopUiState,
    keys: HashSet<KeyCode>,
    /// first-person mouse look: the OS cursor is grabbed + hidden and raw mouse motion turns the head (no dragging).
    /// Released whenever a screen that needs the pointer is up (computer, CCTV, menus, globe) or Alt is held.
    look_grabbed: bool,
    focused: bool,
    pending_yaw: f32,
    pending_pitch: f32,
    start_time: Instant,
    last_frame: Instant,
    prev_frame_raw: Instant,
    autosave_accum: f32,
    fps_smooth: f32,
    smoke_frames: u32,
    was_paused: bool,
    audio: das_fluglotsen::audio::AudioEngine,
}

impl DesktopApp {
    fn new(smoke_test: bool) -> Self {
        let bench = std::env::args().position(|a| a == "--benchmark").map(|i| Bench {
            secs: std::env::args().nth(i + 1).and_then(|v| v.parse::<f32>().ok()).unwrap_or(60.0).clamp(5.0, 600.0),
            warm_frames: 0,
            warm_t: 0.0,
            t: 0.0,
            samples: Vec::new(),
        });
        let save_path = if smoke_test {
            std::env::temp_dir().join("dasFluglotsen_smoke.dfl")
        } else {
            desktop_save_path()
        };
        let mut sim = Simulation::new();
        if smoke_test || bench.is_some() || (std::env::args().any(|a| a == "--shoot") && std::env::var("DFL_LANDING").is_err()) {
            let hour = std::env::var("DFL_HOUR").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(17.25);
            let icao = std::env::var("DFL_ICAO").unwrap_or_else(|_| "KSFO".to_string());
            let parse_wx = |w: String| {
                use das_fluglotsen::state::story::WeatherType as W;
                match w.as_str() { "clear" => Some(W::Clear), "cloudy" => Some(W::Cloudy), "rain" => Some(W::Rain), "fog" => Some(W::Fog), "snow" => Some(W::Snow), "storm" => Some(W::Thunderstorm), "shear" => Some(W::WindShear), _ => None }
            };
            let weather = std::env::var("DFL_WEATHER").ok().and_then(parse_wx);
            sim.start_freeform(&icao, Some(hour), weather);
            // DFL_WX_TO=<weather>: switch right after the start so the blended transition can be inspected (with DFL_FF)
            if let Some(w) = std::env::var("DFL_WX_TO").ok().and_then(parse_wx) {
                sim.state.weather = w;
            }
            // DFL_WIND=dir,speed: set the wind (runway wind limits)
            if let Ok(v) = std::env::var("DFL_WIND") {
                let v: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                if v.len() >= 2 {
                    sim.state.wind_dir_deg = v[0];
                    sim.state.wind_speed_kts = v[1];
                }
            }
            // DFL_DRONE=x,y,z,yaw,gimbal: start flying the camera drone there (screenshots of the drone view)
            if let Ok(v) = std::env::var("DFL_DRONE") {
                let v: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                if v.len() >= 5 {
                    sim.tower.cutscene = das_fluglotsen::sim::tower::CutsceneKind::None;
                    sim.tower.drone.launch([v[0], v[1], v[2]], v[3], v[4]);
                }
            }
        }
        let mut ui_state = DesktopUiState::default();
        if let Ok(g) = std::env::var("DFL_GLOBE") {
            let v: Vec<f32> = g.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            if v.len() >= 3 {
                ui_state.globe.lat = v[0];
                ui_state.globe.lon = v[1];
                ui_state.globe.dist = v[2];
            }
            if let Ok(i) = std::env::var("DFL_SELECT") {
                ui_state.globe.selected = i.parse().ok();
                ui_state.landing_tab = das_fluglotsen::desktop_ui::LandingTab::Freeform;
            }
        }
        if !smoke_test {
            load_settings(&mut sim, &mut ui_state, &save_path);
            // relaunched after switching graphics card mid-shift: carry straight on from the save
            if std::env::args().any(|a| a == "--resume") {
                let _ = load_from_disk(&mut sim, &save_path);
            }
        }
        if let Some(v) = std::env::var("DFL_VOLUME").ok().and_then(|v| v.parse::<f32>().ok()) {
            ui_state.audio.master = v.clamp(0.0, 1.0);
        }
        if std::env::var("DFL_DEV").is_ok() {
            ui_state.dev_mode = true;
        }
        if std::env::var("DFL_PERF").is_ok() {
            ui_state.perf.overlay = true;
        }
        if let Some(b) = &bench {
            // skip the entry cutscene and let traffic build up for 90 s so the scene is busy
            sim.tower.cutscene = CutsceneKind::None;
            let mut t = 0.0;
            while t < 90.0 {
                sim.tick(0.25);
                t += 0.25;
            }
            ui_state.perf.benchmark = Some((0.0, b.secs));
            ui_state.perf.vsync = false;
        }
        // debug / screenshot knobs
        if let Some(d) = std::env::var("DFL_DIFF").ok().and_then(|v| v.parse::<f32>().ok()) {
            sim.state.difficulty.level = d.clamp(0.0, 1.0);
        }
        if let Some(u) = std::env::var("DFL_UISCALE").ok().and_then(|v| v.parse::<f32>().ok()) {
            ui_state.ui_scale = u;
        }
        if let Ok(t) = std::env::var("DFL_MENUTAB") {
            use das_fluglotsen::desktop_ui::LandingTab;
            ui_state.landing_tab = match t.as_str() { "free" => LandingTab::Freeform, "load" => LandingTab::Load, "settings" => LandingTab::Settings, _ => LandingTab::Story };
        }
        // DFL_CCTV=<camera index> starts with the security-camera viewer open on that channel
        if let Some(i) = std::env::var("DFL_CCTV").ok().and_then(|v| v.parse::<usize>().ok()) {
            sim.tower.cctv_open = true;
            ui_state.cctv.sel = i;
        }
        if std::env::var("DFL_PAUSE").is_ok() {
            ui_state.pause_open = true;
        }
        if let Some(n) = std::env::var("DFL_TUTORIAL").ok().and_then(|v| v.parse::<usize>().ok()) {
            ui_state.tutorial = Some(n);
        }
        // DFL_SPACING=1: two arrivals far too close together on runway 0, the trailing one selected (spacing UI)
        if std::env::var("DFL_SPACING").is_ok() {
            ui_state.selected_ac_id = Some(sim.dev_spacing_demo());
        }
        // DFL_SLOT=1: two departures holding short with slot times, the one inside its window selected (slot UI)
        if std::env::var("DFL_SLOT").is_ok() {
            ui_state.selected_ac_id = Some(sim.dev_slot_demo());
        }
        if let Ok(tab) = std::env::var("DFL_OPENPC") {
            ui_state.atc_app = match tab.as_str() {
                "strips" => AtcAppTab::Strips,
                "atis" => AtcAppTab::Atis,
                "upgrades" => AtcAppTab::Upgrades,
                "log" => AtcAppTab::Log,
                "comms" => AtcAppTab::Comms,
                "save" => AtcAppTab::Save,
                _ => AtcAppTab::Radar,
            };
        }
        let now = Instant::now();
        Self {
            smoke_test,
            bench,
            #[cfg(any(target_os = "windows", target_os = "macos"))]
            gilrs: gilrs::Gilrs::new().ok(),
            pad_prev: 0,
            pad_held: (false, false, false),
            pad_cursor: None,
            pad_click: None,
            fs_applied: None,
            shoot_frames: std::env::args().position(|a| a == "--shoot").and_then(|i| std::env::args().nth(i + 1)).and_then(|v| v.parse().ok()),
            save_path,
            window: None,
            renderer: None,
            egui_ctx: egui::Context::default(),
            egui_state: None,
            egui_renderer: None,
            sim,
            ui_state,
            keys: HashSet::new(),
            look_grabbed: false,
            focused: true,
            pending_yaw: 0.0,
            pending_pitch: 0.0,
            start_time: now,
            last_frame: now,
            prev_frame_raw: now,
            autosave_accum: 0.0,
            fps_smooth: 60.0,
            smoke_frames: 0,
            was_paused: false,
            // voices: off in smoke/--shoot runs unless DFL_AUDIO=1; never fatal without banks / sound card
            audio: if (smoke_test || std::env::args().any(|a| a == "--shoot" || a == "--benchmark")) && std::env::var("DFL_AUDIO").is_err() {
                das_fluglotsen::audio::AudioEngine::disabled()
            } else {
                das_fluglotsen::audio::AudioEngine::new()
            },
        }
    }

    /// First connected gamepad, or a disconnected state (always on Linux, where gilrs is not built in).
    fn read_pad(&mut self) -> das_fluglotsen::desktop_ui::gamepad::PadState {
        #[allow(unused_mut)]
        let mut st = das_fluglotsen::desktop_ui::gamepad::PadState::default();
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        if let Some(g) = self.gilrs.as_mut() {
            use das_fluglotsen::desktop_ui::gamepad::btn;
            use gilrs::{Axis, Button};
            while g.next_event().is_some() {}
            if let Some((_, gp)) = g.gamepads().find(|(_, gp)| gp.is_connected()) {
                st.connected = true;
                st.lx = gp.value(Axis::LeftStickX);
                st.ly = gp.value(Axis::LeftStickY);
                st.rx = gp.value(Axis::RightStickX);
                st.ry = gp.value(Axis::RightStickY);
                st.lt = gp.button_data(Button::LeftTrigger2).map(|d| d.value()).unwrap_or(0.0);
                st.rt = gp.button_data(Button::RightTrigger2).map(|d| d.value()).unwrap_or(0.0);
                for (b, bit) in [
                    (Button::South, btn::A),
                    (Button::East, btn::B),
                    (Button::West, btn::X),
                    (Button::North, btn::Y),
                    (Button::LeftTrigger, btn::LB),
                    (Button::RightTrigger, btn::RB),
                    (Button::Start, btn::START),
                    (Button::Select, btn::SELECT),
                    (Button::LeftThumb, btn::LSTICK),
                    (Button::RightThumb, btn::RSTICK),
                    (Button::DPadUp, btn::UP),
                    (Button::DPadDown, btn::DOWN),
                    (Button::DPadLeft, btn::LEFT),
                    (Button::DPadRight, btn::RIGHT),
                ] {
                    if gp.is_pressed(b) {
                        st.buttons |= bit;
                    }
                }
            }
        }
        st
    }

    /// Apply this frame's gamepad: look, pointer, held buttons and commands. Returns (forward, right).
    fn apply_pad(&mut self, window: &Window, dt: f32) -> (f32, f32) {
        use das_fluglotsen::desktop_ui::gamepad::{map, PadCmd};
        let pad = self.read_pad();
        self.ui_state.pad_connected = pad.connected;
        let out = map(&pad, self.pad_prev, dt, self.ui_state.mouse_sens, self.ui_state.invert_y);
        self.pad_prev = pad.buttons;
        self.pad_held = (out.sprint, out.up, out.down);
        if !pad.connected {
            self.pad_cursor = None;
            return (0.0, 0.0);
        }
        let size = window.inner_size();
        let ppp = self.egui_ctx.pixels_per_point().max(0.1);
        let screen = egui::vec2(size.width as f32 / ppp, size.height as f32 / ppp);
        if self.look_grabbed {
            self.pending_yaw += out.yaw;
            self.pending_pitch += out.pitch;
            self.pad_cursor = None;
        } else if out.cursor != [0.0, 0.0] || self.pad_cursor.is_some() {
            let c = self.pad_cursor.get_or_insert(egui::pos2(screen.x * 0.5, screen.y * 0.5));
            c.x = (c.x + out.cursor[0]).clamp(0.0, screen.x);
            c.y = (c.y + out.cursor[1]).clamp(0.0, screen.y);
        }
        for c in out.cmds {
            match c {
                PadCmd::Click => {
                    if self.look_grabbed {
                        // like a left click with the mouse locked: panels / tags under the crosshair, else use the object
                        if !self.egui_ctx.is_pointer_over_egui() {
                            if self.sim.player.fids_open.is_some() {
                                self.sim.player.fids_open = None;
                            } else {
                                self.sim.interact_focused();
                            }
                        }
                        self.pad_click = Some(egui::pos2(screen.x * 0.5, screen.y * 0.5));
                    } else {
                        self.pad_click = Some(*self.pad_cursor.get_or_insert(egui::pos2(screen.x * 0.5, screen.y * 0.5)));
                    }
                }
                PadCmd::Back => self.command(Cmd::Escape, window),
                PadCmd::Pause => {
                    if self.ui_state.pause_open {
                        self.ui_state.pause_open = false;
                    } else if self.sim.state.mode != GameMode::Landing && self.sim.tower.cutscene == CutsceneKind::None {
                        self.ui_state.pause_open = true;
                    }
                }
                PadCmd::Computer => self.command(Cmd::Act(Action::Computer), window),
                PadCmd::Cover => self.command(Cmd::Act(Action::Cover), window),
                PadCmd::StopTracking => self.command(Cmd::Act(Action::StopTracking), window),
                PadCmd::Drone => self.command(Cmd::Act(Action::Drone), window),
                PadCmd::Menu(n) => self.command(Cmd::Menu(n), window),
            }
        }
        (out.fwd, out.right)
    }

    /// One input command from the keyboard or the gamepad.
    fn command(&mut self, cmd: Cmd, _window: &Window) {
            use das_fluglotsen::desktop_ui::keymap::Action as A;
            let (code, act, digit) = match cmd {
                Cmd::Escape => (Some(KeyCode::Escape), None, None),
                Cmd::Menu(n) => (None, None, Some(n)),
                Cmd::Act(a) => (None, Some(a), None),
            };
            if self.sim.tower.cctv_open && (code == Some(KeyCode::Escape) || act == Some(A::Computer)) {
                // the security-camera viewer owns the computer key / Esc while it is open
                self.sim.tower.cctv_open = false;
                self.sim.tower.cctv_pose = None;
            } else if self.sim.tower.stair_menu_open && (code == Some(KeyCode::Escape) || act == Some(A::Interact)) {
                // the stairwell menu closes with Esc or the interact key (which opened it)
                self.sim.tower.stair_menu_open = false;
            } else if code == Some(KeyCode::Escape) {
                if self.sim.state.mode == GameMode::Landing {
                } else if self.ui_state.pause_open {
                    self.ui_state.pause_open = false;
                } else if self.sim.player.fids_open.is_some() {
                    self.sim.player.fids_open = None;
                } else if self.sim.player.radio_open {
                    self.sim.player.radio_open = false;
                } else if self.sim.player.ride.map(|r| r.phase == das_fluglotsen::sim::player::RidePhase::Menu).unwrap_or(false) {
                    self.sim.elevator_cancel();
                } else if self.sim.tower.computer_open {
                    self.sim.tower.computer_open = false;
                } else if self.ui_state.globe_open {
                    self.ui_state.globe_open = false;
                    self.ui_state.globe.fly = None;
                    self.ui_state.globe_launch = None;
                } else if self.sim.tower.tracking_ac.is_some() {
                    self.sim.stop_tracking();
                } else if self.sim.tower.cutscene == CutsceneKind::None {
                    self.ui_state.pause_open = true;
                }
            } else if let Some(n) = digit {
                self.sim.player_menu_key(n as usize);
            } else {
                match act {
                    Some(A::Interact) => {
                        if self.sim.player.fids_open.is_some() {
                            self.sim.player.fids_open = None;
                        } else {
                            self.sim.interact_focused();
                        }
                    }
                    Some(A::Flashlight) => self.sim.toggle_flashlight(),
                    Some(A::DropItem) => self.sim.drop_held_item(),
                    Some(A::Radio) => self.sim.toggle_radio_menu(),
                    Some(A::Cover) => self.sim.relief_hotkey(),
                    Some(A::StopTracking) => self.sim.stop_tracking(),
                    Some(A::Drone) if !self.sim.player.is_away() => self.sim.toggle_drone(),
                    Some(A::Mute) => {
                        self.ui_state.audio.muted = !self.ui_state.audio.muted;
                        let key = self.ui_state.keymap.label(A::Mute);
                        let txt = if self.ui_state.audio.muted { format!("All audio muted ({key})") } else { format!("Audio on ({key})") };
                        self.sim.state.push_caption("Audio", "AUDIO", das_fluglotsen::state::captions::CaptionCategory::System, txt, 2.0);
                    }
                    Some(A::Computer) => {
                        if self.sim.state.mode != GameMode::Landing {
                            self.sim.try_open_computer();
                        }
                    }
                    Some(A::PerfOverlay) => self.ui_state.perf.overlay = !self.ui_state.perf.overlay,
                    Some(A::Fullscreen) => self.ui_state.fullscreen = !self.ui_state.fullscreen,
                    _ => {}
                }
            }
    }

    /// Scripted runs (smoke test, benchmark) never write the player's save or settings.
    fn persists(&self) -> bool {
        !self.smoke_test && self.bench.is_none()
    }

    /// Should the mouse drive the camera right now (Phasmophobia-style) rather than a free cursor?
    fn wants_mouse_look(&self) -> bool {
        use das_fluglotsen::sim::player::RidePhase;
        let alt = self.keys.contains(&KeyCode::AltLeft) || self.keys.contains(&KeyCode::AltRight);
        self.focused
            && !self.smoke_test
            && self.bench.is_none()
            && self.shoot_frames.is_none()
            && !alt
            && self.sim.state.mode != GameMode::Landing
            && !self.ui_state.pause_open
            && !self.ui_state.globe_open
            && !self.ui_state.wants_cursor
            && !self.sim.tower.computer_open
            && !self.sim.tower.cctv_open
            && self.sim.tower.computer_zoom < 0.02
            && self.sim.tower.cutscene == CutsceneKind::None
            && self.sim.player.fids_open.is_none()
            && !self.sim.player.ride.map(|r| r.phase == RidePhase::Menu).unwrap_or(false)
    }

    fn update_mouse_grab(&mut self, window: &Window) {
        let want = self.wants_mouse_look();
        if want != self.look_grabbed {
            if want {
                // Locked where the platform has it (macOS, Wayland), confined + re-centred elsewhere (Windows, X11)
                if window.set_cursor_grab(CursorGrabMode::Locked).is_err() {
                    let _ = window.set_cursor_grab(CursorGrabMode::Confined);
                }
                window.set_cursor_visible(false);
            } else {
                let _ = window.set_cursor_grab(CursorGrabMode::None);
                window.set_cursor_visible(true);
            }
            self.look_grabbed = want;
            self.ui_state.look_locked = want;
        }
        if self.look_grabbed {
            // keep the hidden cursor parked under the crosshair: it never hits the window edge, and when the cursor is
            // freed (Tab, Esc, Alt) it appears in the middle of the screen
            let sz = window.inner_size();
            let _ = window.set_cursor_position(winit::dpi::PhysicalPosition::new(sz.width as f64 * 0.5, sz.height as f64 * 0.5));
        }
    }

    fn render_frame(&mut self, event_loop: &ActiveEventLoop) {
        let Some(window) = self.window.as_ref().cloned() else {
            return;
        };
        self.update_mouse_grab(&window);
        let persists = self.persists();
        let now = Instant::now();
        let mut dt = (now - self.last_frame).as_secs_f32().clamp(0.0005, 0.1);
        // DFL_FIXED_DT=<s> (scripted shots): every frame advances the sim and the render clock by exactly this,
        // so two runs produce the same frames (A/B image comparisons)
        if let Some(f) = fixed_dt() {
            dt = f;
        }
        self.last_frame = now;
        let inst_fps = 1.0 / dt.max(0.001);
        self.fps_smooth = self.fps_smooth * 0.9 + inst_fps * 0.1;
        // measured, unclamped frame time for the performance overlay / benchmark
        let frame_ms = (now - self.prev_frame_raw).as_secs_f32() * 1000.0;
        self.prev_frame_raw = now;
        self.ui_state.perf.push_frame(frame_ms);
        if let Some(b) = &mut self.bench {
            if b.warming() {
                b.warm_frames += 1;
                b.warm_t += frame_ms / 1000.0;
            } else {
                b.t += frame_ms / 1000.0;
                b.samples.push(frame_ms);
            }
            self.ui_state.perf.benchmark = Some((b.t, b.secs));
            // one slow turn round the cab over the measured time
            self.pending_yaw += 360.0 / b.secs * frame_ms / 1000.0;
        }
        let smooth = |old: f32, new: f32| if old <= 0.0 { new } else { old * 0.92 + new * 0.08 };

        let (mut fwd, mut right) = self.apply_pad(&window, dt);
        if !self.egui_ctx.egui_wants_keyboard_input() {
            let km = &self.ui_state.keymap;
            if km.held(Action::Forward, &self.keys) {
                fwd += 1.0;
            }
            if km.held(Action::Back, &self.keys) {
                fwd -= 1.0;
            }
            if km.held(Action::Right, &self.keys) {
                right += 1.0;
            }
            if km.held(Action::Left, &self.keys) {
                right -= 1.0;
            }
        }

        self.sim.tower.drone.up = 0.0;
        fwd = fwd.clamp(-1.0, 1.0);
        right = right.clamp(-1.0, 1.0);
        let (pad_sprint, pad_up, pad_down) = self.pad_held;
        self.sim.tower.drone.boost = pad_sprint || self.ui_state.keymap.held(Action::Sprint, &self.keys);
        if !self.egui_ctx.egui_wants_keyboard_input() {
            if pad_up || self.ui_state.keymap.held(Action::Up, &self.keys) {
                self.sim.tower.drone.up += 1.0;
            }
            if pad_down || self.ui_state.keymap.held(Action::Down, &self.keys) {
                self.sim.tower.drone.up -= 1.0;
            }
        }
        let cab_radius = {
            let ap = self.sim.current_airport();
            ap.towers[self.sim.state.current_tower_idx % ap.towers.len()].cab_radius_m
        };
        if self.sim.player.cab_camera_active() {
            self.sim.tower.sprint = !self.egui_ctx.egui_wants_keyboard_input()
                && (pad_sprint || self.ui_state.keymap.held(Action::Sprint, &self.keys));
            self.sim.tower.move_player(
                fwd,
                right,
                self.pending_yaw,
                self.pending_pitch,
                cab_radius,
                dt,
            );
        } else {
            // walking / driving / riding the elevator: the world player consumes the input in `Simulation::tick`
            let typing = self.egui_ctx.egui_wants_keyboard_input();
            let held = |a: Action| !typing && self.ui_state.keymap.held(a, &self.keys);
            self.sim.player.input = das_fluglotsen::sim::player::PlayerInput {
                fwd,
                right,
                sprint: pad_sprint || held(Action::Sprint),
                crouch: pad_down || held(Action::Down),
                brake: pad_up || held(Action::Up),
                yaw_delta: self.pending_yaw,
                pitch_delta: self.pending_pitch,
            };
        }
        self.pending_yaw = 0.0;
        self.pending_pitch = 0.0;

        // the settings menu pauses the world
        let paused = self.ui_state.pause_open && self.sim.state.mode != GameMode::Landing;
        if !paused {
            let t0 = Instant::now();
            self.sim.tick(dt);
            self.ui_state.perf.sim_ms = smooth(self.ui_state.perf.sim_ms, t0.elapsed().as_secs_f32() * 1000.0);
        }
        self.audio.settings = self.ui_state.audio;
        self.audio.pump(&mut self.sim, dt);

        if self.persists() && self.sim.state.mode != GameMode::Landing {
            self.autosave_accum += dt;
            if self.autosave_accum >= 10.0 {
                self.autosave_accum = 0.0;
                let _ = save_to_disk(&self.sim, &self.save_path);
                save_settings(&self.sim, &self.ui_state, &self.save_path);
            }
        }
        if self.sim.state.mode == GameMode::Landing {
            self.ui_state.pause_open = false;
        }

        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        let Some(egui_state) = self.egui_state.as_mut() else {
            return;
        };
        let Some(egui_renderer) = self.egui_renderer.as_mut() else {
            return;
        };

        let mut raw_input = egui_state.take_egui_input(&window);
        if self.look_grabbed {
            // the crosshair is the pointer: egui sees the mouse at the screen centre, so clicking an aircraft tag (or any
            // panel) under the crosshair works exactly like clicking it with the cursor
            if let Some(c) = raw_input.screen_rect.map(|r| r.center()) {
                raw_input.events.retain(|e| !matches!(e, egui::Event::PointerGone));
                for e in raw_input.events.iter_mut() {
                    match e {
                        egui::Event::PointerMoved(p) => *p = c,
                        egui::Event::PointerButton { pos, .. } => *pos = c,
                        _ => {}
                    }
                }
                raw_input.events.insert(0, egui::Event::PointerMoved(c));
            }
        } else if let Some(c) = self.pad_cursor {
            raw_input.events.push(egui::Event::PointerMoved(c));
        }
        if let Some(c) = self.pad_click.take() {
            let modifiers = egui::Modifiers::default();
            raw_input.events.push(egui::Event::PointerMoved(c));
            for pressed in [true, false] {
                raw_input.events.push(egui::Event::PointerButton { pos: c, button: egui::PointerButton::Primary, pressed, modifiers });
            }
        }
        let pad_cursor = if self.look_grabbed { None } else { self.pad_cursor };
        let mut toggle_fs = false;
        let sim_ptr = &mut self.sim;
        let ui_state = &mut self.ui_state;
        let save_path = &self.save_path;
        let fps = self.fps_smooth;

        let t_ui = Instant::now();
        let mut full_output = self.egui_ctx.run_ui(raw_input, |ui| {
            let mut save_cb = |s: &Simulation| save_to_disk(s, save_path);
            let mut load_cb = |s: &mut Simulation| load_from_disk(s, save_path);
            if std::env::var("DFL_NOUI").is_err() { draw_desktop_ui(
                ui,
                sim_ptr,
                ui_state,
                fps,
                &mut save_cb,
                &mut load_cb,
                &mut toggle_fs,
                dt,
            ); }
            // the gamepad pointer (right stick while a menu or the computer is open)
            if let Some(c) = pad_cursor {
                let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("pad_cursor")));
                p.circle_filled(c, 4.0, egui::Color32::from_rgb(255, 176, 32));
                p.circle_stroke(c, 9.0, egui::Stroke::new(1.5, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 200)));
            }
        });

        if self.was_paused && !self.ui_state.pause_open && persists {
            save_settings(&self.sim, &self.ui_state, &self.save_path);
        }
        self.was_paused = self.ui_state.pause_open;
        if self.ui_state.quit_requested {
            if persists {
                if self.sim.state.mode != GameMode::Landing {
                    let _ = save_to_disk(&self.sim, &self.save_path);
                }
                save_settings(&self.sim, &self.ui_state, &self.save_path);
            }
            event_loop.exit();
            return;
        }
        if self.ui_state.gpu_restart {
            // the renderer is built once per process: save everything and start a fresh copy on the chosen card
            self.ui_state.gpu_restart = false;
            if self.sim.state.mode != GameMode::Landing {
                let _ = save_to_disk(&self.sim, &self.save_path);
            }
            save_settings(&self.sim, &self.ui_state, &self.save_path);
            if let Ok(exe) = std::env::current_exe() {
                let mut args: Vec<String> = std::env::args().skip(1).filter(|a| a != "--resume").collect();
                if self.sim.state.mode != GameMode::Landing {
                    args.push("--resume".to_string());
                }
                if std::process::Command::new(exe).args(args).env_remove("DFL_GPU").spawn().is_ok() {
                    event_loop.exit();
                    return;
                }
            }
            self.sim.state.push_caption("Graphics", "GPU", das_fluglotsen::state::captions::CaptionCategory::System, "Could not restart automatically - the new graphics card is used next time you start the game", 5.0);
        }
        if toggle_fs {
            self.ui_state.fullscreen = !self.ui_state.fullscreen;
        }
        // the setting drives the window (pause menu checkbox, F11, saved between launches); smoke tests stay windowed
        if !self.smoke_test && self.fs_applied != Some(self.ui_state.fullscreen) {
            self.fs_applied = Some(self.ui_state.fullscreen);
            if self.ui_state.fullscreen != window.fullscreen().is_some() {
                window.set_fullscreen(if self.ui_state.fullscreen { Some(Fullscreen::Borderless(None)) } else { None });
            }
        }

        if self.look_grabbed {
            // egui-winit shows the cursor again for any other icon
            full_output.platform_output.cursor_icon = egui::CursorIcon::None;
        }
        self.ui_state.perf.ui_ms = smooth(self.ui_state.perf.ui_ms, t_ui.elapsed().as_secs_f32() * 1000.0);
        egui_state.handle_platform_output(&window, full_output.platform_output);
        let tris = self
            .egui_ctx
            .tessellate(full_output.shapes, full_output.pixels_per_point);
        let textures_delta = full_output.textures_delta;
        let elapsed = match fixed_dt() {
            Some(f) => f * self.smoke_frames.max(1) as f32,
            None => (now - self.start_time).as_secs_f32(),
        };

        // upload egui texture deltas up-front: if the swapchain is momentarily unavailable the render call returns
        // early and the (one-shot) font atlas upload would otherwise be lost, leaving every glyph a solid box
        for (id, deltas) in &textures_delta.set {
            for delta in deltas {
                egui_renderer.update_texture(renderer.device(), renderer.queue(), *id, delta);
            }
        }
        let t_render = Instant::now();
        let use_globe = self.sim.state.mode == GameMode::Landing || self.ui_state.globe_open;
        let overlay = |device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, target_view: &wgpu::TextureView, _format: wgpu::TextureFormat, width: u32, height: u32| {
                let screen_desc = egui_wgpu::ScreenDescriptor {
                    size_in_pixels: [width.max(1), height.max(1)],
                    pixels_per_point: full_output.pixels_per_point,
                };
                let user_cmds = egui_renderer.update_buffers(
                    device,
                    queue,
                    encoder,
                    &tris,
                    &screen_desc,
                );
                if !user_cmds.is_empty() {
                    queue.submit(user_cmds);
                }
                {
                    let rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("egui_desktop_pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: target_view,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Load,
                                store: wgpu::StoreOp::Store,
                            },
                            depth_slice: None,
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    let mut rpass_static = rpass.forget_lifetime();
                    egui_renderer.render(&mut rpass_static, &tris, &screen_desc);
                }
                for id in &textures_delta.free {
                    egui_renderer.free_texture(id);
                }
        };
        if use_globe {
            let pins: Vec<([f32; 3], bool)> = das_fluglotsen::data::airports::all_airports()
                .iter()
                .map(|a| {
                    let (la, lo) = das_fluglotsen::render::globe::latlon_of(a.icao).unwrap_or((0.0, 0.0));
                    let d = das_fluglotsen::render::globe::dir_of(la, lo);
                    ([d.x, d.y, d.z], self.sim.state.profile.unlocked_airports.contains(a.icao) && self.sim.state.mode != GameMode::Landing)
                })
                .collect();
            renderer.render_globe(&self.ui_state.globe, &pins, elapsed, overlay);
        } else {
            if self.sim.tower.cctv_open {
                if let Some((j, pose, seed, indoor)) = das_fluglotsen::desktop_ui::cctv::next_thumb(&mut self.ui_state.cctv, &self.sim.aircraft, elapsed) {
                    let saved = (self.sim.tower.cctv_pose, self.sim.tower.cctv_seed, self.sim.tower.cctv_indoor);
                    self.sim.tower.cctv_pose = Some(pose);
                    self.sim.tower.cctv_seed = seed;
                    self.sim.tower.cctv_indoor = indoor;
                    renderer.render_thumbnail(&self.sim, elapsed, j);
                    (self.sim.tower.cctv_pose, self.sim.tower.cctv_seed, self.sim.tower.cctv_indoor) = saved;
                }
            }
            renderer.render_with_overlay(&self.sim, elapsed, overlay);
        }
        self.ui_state.perf.render_ms = smooth(self.ui_state.perf.render_ms, t_render.elapsed().as_secs_f32() * 1000.0);
        self.ui_state.perf.size = renderer.scene_size();
        renderer.set_render_scale(self.ui_state.render_scale);
        if self.bench.is_none() && renderer.vsync() != self.ui_state.perf.vsync {
            renderer.set_vsync(self.ui_state.perf.vsync);
        }
        if self.bench.as_ref().map(|b| b.done()).unwrap_or(false) {
            let b = self.bench.take().unwrap();
            let q = das_fluglotsen::render::QualityProfile::PRESET_NAMES[self.ui_state.gfx_active.min(2) as usize];
            let report = bench_report(&b, &self.sim.backend_name, renderer.surface_size(), renderer.scene_size(), q, self.sim.aircraft.len());
            let path = desktop_save_path().with_file_name("benchmark.txt");
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&path, &report);
            println!("{report}\nwritten to {}", path.display());
            event_loop.exit();
            return;
        }

        if let Some(n) = self.shoot_frames {
            self.smoke_frames += 1;
            if self.smoke_frames == 1 && std::env::var("DFL_CUTSCENE").is_err() {
                self.sim.tower.cutscene = CutsceneKind::None;
                if let Some(ff) = std::env::var("DFL_FF").ok().and_then(|v| v.parse::<f32>().ok()) {
                    let mut t = 0.0;
                    while t < ff { self.sim.tick(0.25); t += 0.25; }
                }
                // DFL_GAMEDEMO=1|report: play a few scored movements so the shift HUD has something to show
                // (`report` also ends the shift to show the shift report card)
                if let Ok(v) = std::env::var("DFL_GAMEDEMO") {
                    let st = &mut self.sim.state;
                    st.tick_gamify(0.1);
                    for (i, cs) in ["UAL1542", "DLH455", "SWA2231", "ASA318", "JBU901", "AAL77", "UAL88"].iter().enumerate() {
                        st.record_movement(i % 2 == 0);
                        st.game_movement(cs, i % 2 == 0, i == 4);
                    }
                    st.game_feat(das_fluglotsen::state::gamify::Feat::Coffee);
                    st.tick_gamify(0.5);
                    if v == "report" {
                        st.end_scored_shift();
                    }
                }
                // DFL_RUSH=1: start a rush-hour bank now and make the nearest arrival declare minimum fuel
                if std::env::var("DFL_RUSH").is_ok() {
                    self.sim.state.tick_gamify(0.1);
                    self.sim.state.gamify.bank_in_s = 0.0;
                    self.sim.state.tick_gamify(0.1);
                    if let Some(a) = self.sim.aircraft.iter_mut().find(|a| matches!(a.phase, das_fluglotsen::sim::aircraft::FlightPhase::InboundApproach | das_fluglotsen::sim::aircraft::FlightPhase::FinalApproach)) {
                        a.fuel_s = Some(105.0);
                        a.cleared_to_land = false;
                    }
                }
                // DFL_CCTV_AUTO=takeoff|land: clear traffic automatically until an aircraft is rolling / on final, so the
                // aircraft-mounted security cameras have a subject to show
                if let Ok(mode) = std::env::var("DFL_CCTV_AUTO") {
                    use das_fluglotsen::sim::aircraft::FlightPhase as P;
                    use das_fluglotsen::sim::AtcCommand as C;
                    let mut t = 0.0;
                    while t < 4000.0 {
                        let cmds: Vec<C> = self.sim.aircraft.iter().filter_map(|a| match a.phase {
                            P::InboundApproach | P::FinalApproach if !a.cleared_to_land => Some(C::ClearLand { aircraft_id: a.id, runway_idx: Some(self.sim.wind_runway(a)) }),
                            P::LineUpAndWait | P::HoldShort if !a.cleared_for_takeoff => Some(C::ClearTakeoff { aircraft_id: a.id }),
                            P::TaxiToGate if !a.taxi_cleared => Some(C::TaxiToGate { aircraft_id: a.id }),
                            P::TaxiToRunway if !a.taxi_cleared => Some(C::TaxiToRunway { aircraft_id: a.id, runway_idx: a.assigned_runway }),
                            _ => None,
                        }).collect();
                        for c in cmds { let _ = self.sim.issue_command(c); }
                        self.sim.tick(0.25);
                        t += 0.25;
                        let hit = self.sim.aircraft.iter().any(|a| if mode == "land" { a.phase == P::LandingRollout || a.phase == P::FinalApproach } else { a.phase == P::TakeoffRoll && a.speed_kts > 60.0 });
                        if hit { break; }
                    }
                    println!("CCTV_AUTO {} after {:.0}s, {} aircraft", mode, t, self.sim.aircraft.len());
                }
                // DFL_LOC=apron|buggy|buggy_out|elevator|cab puts the world player there (flashlight + radio in hand)
                if let Ok(loc) = std::env::var("DFL_LOC") { self.sim.debug_place_player(&loc); println!("PLAYER {:?} yaw {}", self.sim.player.pos, self.sim.player.yaw_deg); for b in &self.sim.player.buggies { println!("BUGGY {} pos {:?} hdg {}", b.id, b.pos, b.heading_deg); } if std::env::var("DFL_FLASH").map(|v| v == "0").unwrap_or(false) { self.sim.player.flash_on = false; } }
                // DFL_CABPOS="x,z" places the player at cab-local metres (screenshot/debug aid)
                if let Ok(v) = std::env::var("DFL_CABPOS") { let p: Vec<f32> = v.split(',').filter_map(|t| t.trim().parse().ok()).collect(); if p.len() == 2 { self.sim.tower.player_local_pos[0] = p[0]; self.sim.tower.player_local_pos[2] = p[1]; } }
                if let Ok(v) = std::env::var("DFL_YAW") { if let Ok(y) = v.parse::<f32>() { self.sim.tower.yaw_deg = y; self.sim.player.yaw_deg = y; } }
                if let Ok(v) = std::env::var("DFL_PITCH") { if let Ok(y) = v.parse::<f32>() { self.sim.tower.pitch_deg = y; self.sim.player.pitch_deg = y; } }
                // DFL_STAIRS=1 opens the stairwell menu with the door already swung open
                if std::env::var("DFL_STAIRS").is_ok() { self.sim.tower.stair_menu_open = true; self.sim.tower.stair_door_open = 1.0; }
            }
            // UI debug: DFL_OPENPC=radar|strips|atis|upgrades|log|comms|save opens the ATC computer on a tab.
            // DFL_ROUTEDEMO=1 fast-forwards until an aircraft needs taxi instructions, selects it and opens the route
            // builder; =2 also pre-builds part of the route; =3 additionally places a hold-short marker.
            // DFL_RADAR="zoomMult,x,z" sets the radar view (zoom relative to the fitted view, world centre).
            if self.smoke_frames == 1 {
                let demo = std::env::var("DFL_ROUTEDEMO").ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
                if demo > 0 {
                    let needs = |a: &das_fluglotsen::sim::aircraft::Aircraft| {
                        use das_fluglotsen::sim::aircraft::FlightPhase as P;
                        match a.phase {
                            P::TaxiToGate | P::TaxiToRunway => !a.taxi_cleared,
                            P::AtGateTurnaround => a.turnaround_timer_s <= 0.0 && !a.pushback_cleared,
                            _ => false,
                        }
                    };
                    let mut t = 0.0;
                    while !self.sim.aircraft.iter().any(|a| needs(a)) && t < 1800.0 {
                        self.sim.tick(0.25);
                        t += 0.25;
                    }
                    if let Some(id) = self.sim.aircraft.iter().find(|a| needs(a)).map(|a| a.id) {
                        println!("ROUTEDEMO aircraft {} after {:.0}s", id, t);
                        self.ui_state.selected_ac_id = Some(id);
                        self.ui_state.atc_app = AtcAppTab::Radar;
                        self.ui_state.radar.route.request = Some(id);
                        self.sim.tower.computer_open = true;
                    } else {
                        println!("ROUTEDEMO: no aircraft needed taxi");
                    }
                }
                if std::env::var("DFL_OPENPC").is_ok() {
                    self.sim.tower.computer_open = true;
                }
            }
            if self.smoke_frames == 3 {
                let demo = std::env::var("DFL_ROUTEDEMO").ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
                if demo >= 2 && self.ui_state.radar.route.active {
                    if let (Some(map), Some(id)) = (self.ui_state.radar.map.as_ref(), self.ui_state.radar.route.ac_id) {
                        if let Some(a) = self.sim.aircraft.iter().find(|a| a.id == id) {
                            if let (Some(start), Some((dest, _))) = (self.ui_state.radar.route.nodes.first().cloned(), das_fluglotsen::desktop_ui::radar::route_destination(&self.sim, a)) {
                                let path = das_fluglotsen::desktop_ui::radar::shortest_path(map, &self.sim.taxinet, &start, &dest, None);
                                let keep = (path.len() as f32 * 0.6) as usize;
                                if keep >= 2 {
                                    self.ui_state.radar.route.nodes = path[..keep].to_vec();
                                    if demo >= 3 && keep >= 4 {
                                        self.ui_state.radar.route.hold_short = Some(path[keep - 2].clone());
                                    }
                                }
                            }
                        }
                    }
                }
                if let Some(v) = std::env::var("DFL_RADAR").ok() {
                    let p: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                    if p.len() >= 3 {
                        let rs = &mut self.ui_state.radar;
                        rs.zoom = rs.fit_zoom * p[0];
                        rs.centre = [p[1], p[2]];
                    }
                }
            }
            // Debug: DFL_CUTSCENE=entry|shuttle|ending, DFL_CUTSCENE_T=<nominal seconds> freezes a cutscene mid-way.
            if let Ok(kind) = std::env::var("DFL_CUTSCENE") {
                let want = match kind.as_str() {
                    "entry" => CutsceneKind::TowerEntry,
                    "shuttle" => CutsceneKind::TowerShuttle,
                    _ => CutsceneKind::StoryEnding,
                };
                if self.sim.tower.cutscene != want {
                    match want {
                        CutsceneKind::TowerEntry => self.sim.tower.start_tower_entry_cutscene(),
                        CutsceneKind::TowerShuttle => {
                            let ap = self.sim.current_airport();
                            self.sim.tower.start_shuttle_cutscene(ap, 0, 1 % ap.towers.len());
                        }
                        _ => self.sim.tower.start_story_ending_cutscene(),
                    }
                }
                let t = std::env::var("DFL_CUTSCENE_T").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
                // nominal seconds -> real seconds (nominal == real unless sped up)
                self.sim.tower.cutscene_t = t.min(self.sim.tower.cutscene_duration - 0.05);
            }
            if self.smoke_frames >= n {
                println!("shoot done {} frames", self.smoke_frames);
                event_loop.exit();
            }
        }
        if self.smoke_test {
            self.smoke_frames += 1;
            if self.smoke_frames == 1 {
                self.sim.tower.cutscene = CutsceneKind::None;
                self.sim.tower.computer_open = true;
                let saved =
                    save_to_disk(&self.sim, &self.save_path).expect("Smoke test disk save failed");
                load_from_disk(&mut self.sim, &self.save_path)
                    .expect("Smoke test disk load failed");
                let _ = std::fs::remove_file(&saved);
                println!("Smoke test disk save/load round-trip OK ({saved})");
            }
            if self.smoke_frames >= 5 {
                println!(
                    "Desktop smoke test PASSED: {} frames rendered cleanly on {}",
                    self.smoke_frames, self.sim.backend_name
                );
                event_loop.exit();
            }
        }
    }
}

impl ApplicationHandler for DesktopApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = WindowAttributes::default()
            .with_title("dasFluglotsen — Alpha 0.1.0")
            .with_inner_size(if self.smoke_test || self.shoot_frames.is_some() {
                let wh = std::env::var("DFL_WIN").ok().and_then(|v| {
                    let (w, h) = v.split_once('x')?;
                    Some((w.parse::<f64>().ok()?, h.parse::<f64>().ok()?))
                });
                let (w, h) = wh.unwrap_or((1280.0, 720.0));
                LogicalSize::new(w, h)
            } else {
                LogicalSize::new(1440.0, 900.0)
            })
            .with_visible(!self.smoke_test);

        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("Failed creating desktop window"),
        );

        // DFL_GPU=<name> overrides the saved choice (testing); a saved card that has gone away falls back to automatic
        let gpu_pref = std::env::var("DFL_GPU").ok().unwrap_or_else(|| self.ui_state.gpu_pref.clone());
        // DFL_QUALITY=0|1|2 overrides the saved preset (testing)
        if let Some(q) = std::env::var("DFL_QUALITY").ok().and_then(|v| v.parse::<u8>().ok()) {
            self.ui_state.gfx_quality = q.min(2);
        }
        self.ui_state.gfx_active = self.ui_state.gfx_quality;
        if let Some(s) = std::env::var("DFL_RSCALE").ok().and_then(|v| v.parse::<f32>().ok()) {
            self.ui_state.render_scale = s.clamp(0.5, 1.0);
        }
        let renderer = pollster::block_on(Renderer::new_native(
            window.clone(),
            QualityProfile::preset(self.ui_state.gfx_active),
            Some(gpu_pref.as_str()),
        ))
        .expect("Failed initializing native GPU renderer");
        self.ui_state.gpu_list = renderer.gpu_list.clone();
        self.ui_state.gpu_active = renderer.gpu_name.clone();
        if let Ok(extra) = std::env::var("DFL_FAKE_GPUS") {
            // screenshot knob: pretend more cards are installed so the pickers can be checked on a one-GPU machine
            self.ui_state.gpu_list.extend(extra.split(',').map(|g| g.trim().to_string()).filter(|g| !g.is_empty()));
        }
        if std::env::var("DFL_DBG").is_ok() {
            eprintln!("GPUs: {:?}  active: {}", renderer.gpu_list, renderer.gpu_name);
        }

        self.sim.backend_name = renderer.backend_name.clone();
        println!("Native GPU Initialized: {}", self.sim.backend_name);

        let max_side = renderer.device().limits().max_texture_dimension_2d as usize;
        let egui_state = egui_winit::State::new(
            self.egui_ctx.clone(),
            egui::ViewportId::ROOT,
            window.as_ref(),
            Some(window.scale_factor() as f32),
            None,
            Some(max_side),
        );
        let egui_renderer = egui_wgpu::Renderer::new(
            renderer.device(),
            renderer.surface_format(),
            egui_wgpu::RendererOptions {
                msaa_samples: 1,
                ..Default::default()
            },
        );
        let mut egui_renderer = egui_renderer;
        // live CCTV thumbnails: the renderer owns the textures, egui just samples them
        self.ui_state.cctv.thumb_ids = renderer
            .thumb_views()
            .iter()
            .map(|v| egui_renderer.register_native_texture(renderer.device(), v, wgpu::FilterMode::Linear))
            .collect();
        apply_theme(&self.egui_ctx);

        self.window = Some(window);
        self.renderer = Some(renderer);
        self.egui_state = Some(egui_state);
        self.egui_renderer = Some(egui_renderer);

        if self.smoke_test {
            for _ in 0..5 {
                self.render_frame(event_loop);
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(window) = self.window.as_ref().cloned() else {
            return;
        };

        if let Some(egui_state) = &mut self.egui_state {
            let resp = egui_state.on_window_event(&window, &event);
            if resp.repaint {
                window.request_redraw();
            }
        }

        match event {
            WindowEvent::CloseRequested => {
                if self.persists() {
                    if self.sim.state.mode != GameMode::Landing {
                        let _ = save_to_disk(&self.sim, &self.save_path);
                    }
                    save_settings(&self.sim, &self.ui_state, &self.save_path);
                }
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.resize(size.width, size.height);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    let pressed = event.state == ElementState::Pressed;
                    if pressed {
                        self.keys.insert(code);
                    } else {
                        self.keys.remove(&code);
                    }

                    use das_fluglotsen::desktop_ui::keymap::bindable;
                    if pressed && !event.repeat && self.ui_state.keymap.listening.is_some() {
                        // the Controls menu is waiting for a key: Esc cancels, Backspace / Delete clears the slot
                        if let Some((i, slot)) = self.ui_state.keymap.listening {
                            match code {
                                KeyCode::Escape => self.ui_state.keymap.listening = None,
                                KeyCode::Backspace | KeyCode::Delete => {
                                    self.ui_state.keymap.clear(i, slot);
                                    self.ui_state.keymap.listening = None;
                                }
                                c if bindable(c) => {
                                    self.ui_state.keymap.bind(i, slot, c);
                                    self.ui_state.keymap.listening = None;
                                }
                                _ => {}
                            }
                            return;
                        }
                    }
                    if pressed && !event.repeat && !self.egui_ctx.egui_wants_keyboard_input() {
                        let cmd = match code {
                            KeyCode::Escape => Some(Cmd::Escape),
                            KeyCode::Digit1 => Some(Cmd::Menu(1)),
                            KeyCode::Digit2 => Some(Cmd::Menu(2)),
                            KeyCode::Digit3 => Some(Cmd::Menu(3)),
                            KeyCode::Digit4 => Some(Cmd::Menu(4)),
                            KeyCode::Digit5 => Some(Cmd::Menu(5)),
                            c => self.ui_state.keymap.action_for(c).map(Cmd::Act),
                        };
                        if let Some(cmd) = cmd {
                            self.command(cmd, &window);
                        }
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                // crosshair click: when nothing of the UI sits under the crosshair, a left click uses what you look at
                // (same as E). Clicks on aircraft tags / panels under the crosshair already went to egui above.
                if self.look_grabbed
                    && button == MouseButton::Left
                    && state == ElementState::Pressed
                    && !self.egui_ctx.egui_wants_pointer_input()
                    && !self.egui_ctx.is_pointer_over_egui()
                {
                    if self.sim.player.fids_open.is_some() {
                        self.sim.player.fids_open = None;
                    } else {
                        self.sim.interact_focused();
                    }
                }
            }
            WindowEvent::Focused(f) => {
                self.focused = f;
                if !f {
                    // alt-tab: let go of the mouse and of every held key (their key-up never arrives)
                    self.keys.clear();
                    // and stop the clock, so nobody crashes while you are in another window
                    if self.ui_state.pause_on_focus_loss
                        && self.persists()
                        && self.shoot_frames.is_none()
                        && self.sim.state.mode != GameMode::Landing
                        && self.sim.tower.cutscene == CutsceneKind::None
                    {
                        self.ui_state.pause_open = true;
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                self.render_frame(event_loop);
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _event_loop: &ActiveEventLoop, _device_id: DeviceId, event: DeviceEvent) {
        // raw mouse counts (no acceleration, unaffected by the cursor being parked at the centre)
        if let DeviceEvent::MouseMotion { delta: (dx, dy) } = event {
            if self.look_grabbed {
                let k = 0.11 * self.ui_state.mouse_sens.clamp(0.2, 3.0);
                let inv = if self.ui_state.invert_y { -1.0 } else { 1.0 };
                self.pending_yaw += dx as f32 * k;
                self.pending_pitch -= dy as f32 * k * inv;
            }
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}

fn bench_report(b: &Bench, gpu: &str, size: (u32, u32), scene: (u32, u32), quality: &str, aircraft: usize) -> String {
    let s = das_fluglotsen::desktop_ui::perf::FrameStats::of(b.samples.iter().copied());
    format!(
        "dasFluglotsen {} benchmark\nGPU: {gpu}\nresolution: {}x{} (3-D view {}x{})  quality {quality}  vsync off\nscene: KSFO cab 17:15, {aircraft} aircraft, 360-degree pan over {:.0} s\nframes: {}\naverage: {:.1} fps ({:.2} ms)\n1% low: {:.1} fps\nframe time p50 {:.2} ms  p95 {:.2} ms  p99 {:.2} ms  max {:.2} ms\n",
        env!("CARGO_PKG_VERSION"),
        size.0,
        size.1,
        scene.0,
        scene.1,
        b.secs,
        s.frames,
        s.avg_fps(),
        s.avg_ms,
        s.low1_fps(),
        s.p50_ms,
        s.p95_ms,
        s.p99_ms,
        s.max_ms
    )
}

/// Any panic (GPU init failure, missing assets, a bug) is written to `crash.log` next to the save file, with the
/// game version, platform and a backtrace. The autosave runs every 10 s, so at most that much play is lost.
/// On Windows release builds (no console) the log is opened in Notepad so the player sees what happened.
fn install_crash_hook() {
    let log = desktop_save_path().with_file_name("crash.log");
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            s.to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "unknown panic".to_string()
        };
        let loc = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let report = format!(
            "dasFluglotsen {} crashed\nunix time: {}\nplatform: {} {}\nwhere: {}\nwhat: {}\n\nYour career was autosaved at most 10 seconds before this.\n\nbacktrace:\n{}\n",
            env!("CARGO_PKG_VERSION"),
            secs,
            std::env::consts::OS,
            std::env::consts::ARCH,
            loc,
            msg,
            std::backtrace::Backtrace::force_capture()
        );
        if let Some(parent) = log.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&log, &report);
        eprintln!("{report}\ncrash log written to {}", log.display());
        #[cfg(all(target_os = "windows", not(debug_assertions)))]
        {
            let _ = std::process::Command::new("notepad.exe").arg(&log).spawn();
        }
        default_hook(info);
    }));
}

pub fn run() {
    install_crash_hook();
    let smoke_test = std::env::args().any(|a| a == "--smoke-test");
    let event_loop = EventLoop::new().expect("Failed creating event loop");
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = DesktopApp::new(smoke_test);
    event_loop.run_app(&mut app).expect("Desktop event loop error");
}
}

fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    desktop_app::run();
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod save_file_tests {
    use super::desktop_app::*;
    use das_fluglotsen::sim::Simulation;

    #[test]
    fn atomic_writes_keep_a_backup_and_a_damaged_save_falls_back_to_it() {
        let dir = std::env::temp_dir().join(format!("dfl_save_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("save.dfl");
        let mut sim = Simulation::new();
        sim.state.profile.xp = 1234;
        save_to_disk(&sim, &path).unwrap();
        sim.state.profile.xp = 5678;
        save_to_disk(&sim, &path).unwrap();
        assert!(path.with_extension("bak").exists(), "previous save kept");
        assert!(!path.with_extension("tmp").exists(), "no temp file left behind");
        // damage the save: the backup (xp 1234) is loaded instead
        std::fs::write(&path, "DFL1:garbage").unwrap();
        let mut fresh = Simulation::new();
        load_from_disk(&mut fresh, &path).unwrap();
        assert_eq!(fresh.state.profile.xp, 1234);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
