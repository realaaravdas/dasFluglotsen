pub mod audio;
pub mod data;
#[cfg(not(target_arch = "wasm32"))]
pub mod desktop_ui;
pub mod render;
pub mod sim;
pub mod state;
pub mod tutorial;

#[cfg(target_arch = "wasm32")]
mod wasm_api {
    use crate::data::airports::all_airports;
    use crate::render::Renderer;
    use crate::sim::disasters::DisasterKind;
    use crate::sim::tower::{CutsceneKind, InteractableId};
    use crate::sim::{AtcCommand, Simulation};
    use crate::state;
    use crate::state::story::WeatherType;
    use crate::state::upgrades::{upgrade_cost, UpgradeId, UPGRADES};
    use serde::Serialize;
    use wasm_bindgen::prelude::*;
    use wasm_bindgen::JsCast;

    #[derive(Serialize)]
    struct AirportCatalogEntry {
        icao: &'static str,
        iata: &'static str,
        name: &'static str,
        city: &'static str,
        country: &'static str,
        region: crate::data::airlines::RegionTag,
        difficulty: u8,
        unlock_cost: u32,
        description: &'static str,
        famous_for: &'static str,
        runway_count: usize,
        tower_count: usize,
    }

    #[derive(Serialize)]
    struct UpgradeCatalogEntry {
        id: UpgradeId,
        name: &'static str,
        description: &'static str,
        base_cost: u32,
        max_level: u8,
        current_level: u8,
        next_cost: Option<u32>,
    }

    #[wasm_bindgen]
    pub struct DasFluglotsenEngine {
        sim: Simulation,
        renderer: Renderer,
        elapsed_s: f32,
        viewport_aspect: f32,
    }

    #[wasm_bindgen]
    impl DasFluglotsenEngine {
        pub async fn create(canvas_id: &str) -> Result<DasFluglotsenEngine, JsValue> {
            console_error_panic_hook::set_once();

            let window = web_sys::window().ok_or_else(|| JsValue::from_str("No browser window"))?;
            let doc = window.document().ok_or_else(|| JsValue::from_str("No document"))?;
            let el = doc
                .get_element_by_id(canvas_id)
                .ok_or_else(|| JsValue::from_str("Canvas element not found"))?;
            let canvas: web_sys::HtmlCanvasElement = el
                .dyn_into::<web_sys::HtmlCanvasElement>()
                .map_err(|_| JsValue::from_str("Element is not a canvas"))?;

            let aspect = (canvas.width().max(1) as f32 / canvas.height().max(1) as f32).clamp(0.4, 4.0);
            let renderer = Renderer::new(canvas)
                .await
                .map_err(|e| JsValue::from_str(&e))?;

            let mut sim = Simulation::new();
            sim.backend_name = renderer.backend_name.clone();

            Ok(DasFluglotsenEngine {
                sim,
                renderer,
                elapsed_s: 0.0,
                viewport_aspect: aspect,
            })
        }

        pub fn resize(&mut self, width: u32, height: u32) {
            self.viewport_aspect = (width.max(1) as f32 / height.max(1) as f32).clamp(0.4, 4.0);
            self.renderer.resize(width, height);
        }

        pub fn tick(&mut self, dt: f32) {
            let clamped = dt.clamp(0.0, 0.1);
            self.elapsed_s += clamped;
            self.sim.tick(clamped);
        }

        pub fn render(&mut self) {
            self.renderer.render(&self.sim, self.elapsed_s);
        }

        pub fn move_input(&mut self, fwd: f32, right: f32, yaw_delta: f32, pitch_delta: f32, dt: f32) {
            let ap = self.sim.current_airport();
            let tw = &ap.towers[self.sim.state.current_tower_idx % ap.towers.len()];
            self.sim
                .tower
                .move_player(fwd, right, yaw_delta, pitch_delta, tw.cab_radius_m, dt);
        }

        pub fn interact(&mut self) {
            self.sim.interact_focused();
        }

        pub fn interact_by_id(&mut self, id_str: &str) {
            if let Some(id) = InteractableId::from_str(id_str) {
                self.sim.interact_with(id);
            }
        }

        pub fn close_computer(&mut self) {
            self.sim.tower.computer_open = false;
        }

        pub fn open_computer(&mut self) {
            self.sim.tower.computer_open = true;
        }

        pub fn toggle_swearing(&mut self) -> bool {
            self.sim.toggle_swearing()
        }

        pub fn start_story(&mut self) {
            self.sim.start_story();
        }

        pub fn start_freeform(&mut self, icao: &str, hour: Option<f32>, weather_str: Option<String>) {
            let w = weather_str.as_deref().and_then(parse_weather);
            self.sim.start_freeform(icao, hour, w);
        }

        pub fn return_to_landing(&mut self) {
            self.sim.state.mode = state::GameMode::Landing;
            self.sim.tower.computer_open = false;
            self.sim.tower.cutscene = CutsceneKind::None;
        }

        pub fn skip_cutscene(&mut self) {
            if self.sim.tower.cutscene == CutsceneKind::TowerShuttle {
                let ap = self.sim.current_airport();
                let target = self.sim.tower.shuttle_target_tower % ap.towers.len();
                self.sim.state.current_tower_idx = target;
                self.sim.tower.sync_to_cab_radius(ap.towers[target].cab_radius_m);
            }
            self.sim.tower.elevator_door_open = 0.0;
            self.sim.tower.cutscene = CutsceneKind::None;
        }

        pub fn call_shuttle(&mut self) {
            self.sim.call_shuttle();
        }

        pub fn trigger_tower_entry_cutscene(&mut self) {
            self.sim.tower.start_tower_entry_cutscene();
        }

        pub fn look_at_aircraft(&mut self, ac_id: u32) {
            self.sim.look_at_aircraft(ac_id);
        }

        pub fn trigger_story_ending_cutscene(&mut self) {
            self.sim.tower.start_story_ending_cutscene();
        }

        pub fn issue_command_json(&mut self, json_str: &str) -> Result<String, JsValue> {
            let cmd: AtcCommand = serde_json::from_str(json_str)
                .map_err(|e| JsValue::from_str(&format!("Invalid command JSON: {}", e)))?;
            self.sim
                .issue_command(cmd)
                .map_err(|e| JsValue::from_str(&e))
        }

        pub fn buy_upgrade(&mut self, id_str: &str) -> Result<u8, JsValue> {
            let id: UpgradeId = serde_json::from_str(&format!("\"{}\"", id_str))
                .map_err(|_| JsValue::from_str("Unknown upgrade"))?;
            self.sim.state.buy_upgrade(id).map_err(|e| JsValue::from_str(&e))
        }

        pub fn transfer_airport(&mut self, icao: &str) -> Result<(), JsValue> {
            self.sim
                .state
                .unlock_or_transfer_airport(icao)
                .map_err(|e| JsValue::from_str(&e))?;
            self.sim.rebuild_for_current_airport();
            self.sim.tower.start_tower_entry_cutscene();
            Ok(())
        }

        pub fn trigger_disaster(&mut self, name: &str) -> Result<(), JsValue> {
            let kind = DisasterKind::from_name(name)
                .ok_or_else(|| JsValue::from_str("Unknown disaster kind"))?;
            self.sim.trigger_disaster(kind);
            Ok(())
        }

        pub fn set_weather(&mut self, name: &str) {
            if let Some(w) = parse_weather(name) {
                self.sim.state.weather = w;
            }
        }

        pub fn set_time_hour(&mut self, hour: f32) {
            self.sim.state.time_of_day_hours = hour.rem_euclid(24.0);
        }

        pub fn export_save_code(&self) -> String {
            self.sim.state.export_save_code()
        }

        pub fn import_save_code(&mut self, code: &str) -> Result<(), JsValue> {
            self.sim
                .state
                .import_save_code(code)
                .map_err(|e| JsValue::from_str(&e))?;
            self.sim.rebuild_for_current_airport();
            Ok(())
        }

        pub fn get_snapshot_json(&self) -> String {
            serde_json::to_string(&self.sim.ui_snapshot_with_aspect(self.viewport_aspect)).unwrap_or_else(|_| "{}".to_string())
        }

        pub fn get_airports_catalog_json(&self) -> String {
            let list: Vec<AirportCatalogEntry> = all_airports()
                .into_iter()
                .map(|a| AirportCatalogEntry {
                    icao: a.icao,
                    iata: a.iata,
                    name: a.name,
                    city: a.city,
                    country: a.country,
                    region: a.region,
                    difficulty: a.difficulty,
                    unlock_cost: a.unlock_cost,
                    description: a.description,
                    famous_for: a.famous_for,
                    runway_count: a.runways.len(),
                    tower_count: a.towers.len(),
                })
                .collect();
            serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_string())
        }

        pub fn get_upgrades_catalog_json(&self) -> String {
            let list: Vec<UpgradeCatalogEntry> = UPGRADES
                .iter()
                .map(|u| {
                    let lvl = self.sim.state.profile.upgrade_level(u.id);
                    UpgradeCatalogEntry {
                        id: u.id,
                        name: u.name,
                        description: u.description,
                        base_cost: u.base_cost,
                        max_level: u.max_level,
                        current_level: lvl,
                        next_cost: upgrade_cost(u.id, lvl),
                    }
                })
                .collect();
            serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_string())
        }
    }

    fn parse_weather(s: &str) -> Option<WeatherType> {
        match s {
            "Clear" => Some(WeatherType::Clear),
            "Cloudy" => Some(WeatherType::Cloudy),
            "Rain" => Some(WeatherType::Rain),
            "Fog" => Some(WeatherType::Fog),
            "Snow" => Some(WeatherType::Snow),
            "Thunderstorm" => Some(WeatherType::Thunderstorm),
            "WindShear" => Some(WeatherType::WindShear),
            _ => None,
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub use wasm_api::DasFluglotsenEngine;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}
