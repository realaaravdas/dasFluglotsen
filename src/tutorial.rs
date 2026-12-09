//! Interactive first-shift tutorial: a coach card walks the player through looking around the cab,
//! opening the ATC computer, clearing arrivals and departures, the ATIS/strips tabs, and safety calls.

use egui::{Color32, CornerRadius, RichText, Stroke, Vec2};

pub struct Step {
    pub title: &'static str,
    pub body: &'static str,
    /// Short hint of the control to use.
    pub hint: &'static str,
    /// Advances automatically when the ATC computer is opened.
    pub wait_computer_open: bool,
}

pub const STEPS: &[Step] = &[
    Step { title: "Welcome to the tower", body: "You are the local controller. Everything you see outside the glass is live traffic. Look around with the mouse (drag) and walk the cab with W A S D.", hint: "Mouse drag • W A S D", wait_computer_open: false },
    Step { title: "Find your traffic", body: "Floating callsign badges sit over each aircraft. Badges that pulse need an instruction from you. Click one to select it.", hint: "Click a callsign badge", wait_computer_open: false },
    Step { title: "Open the ATC computer", body: "Your radar, strips and ATIS live on the console. Open it now.", hint: "Press Tab", wait_computer_open: true },
    Step { title: "Radar and commands", body: "The Radar tab lists every aircraft. Pick one, then use the command buttons: Clear Land, Clear Takeoff, Line Up & Wait, Hold Short, Taxi Runway, Taxi Gate, De-Ice and Go Around.", hint: "Radar tab", wait_computer_open: false },
    Step { title: "Arrivals", body: "When an arrival is on final, choose the runway and press Clear Land. If the runway is not clear, send it around with Go Around. Never clear two aircraft onto the same runway.", hint: "Clear Land • Go Around", wait_computer_open: false },
    Step { title: "Departures", body: "After the turnaround, aircraft ask to leave the gate: Taxi Out, Hold Short, Line Up & Wait, then Clear Takeoff once the runway is empty. Watch the tug pushback finish before they move.", hint: "Taxi Out → Hold Short → Line Up → Takeoff", wait_computer_open: false },
    Step { title: "Strips and ATIS", body: "The Strips tab shows each aircraft's stage. The ATIS tab sets the active runways: pick the runway that points into the wind. Weather and time of day change what is safe.", hint: "Strips • ATIS tabs", wait_computer_open: false },
    Step { title: "Emergencies", body: "Aircraft with an emergency show a red badge. Grant Priority, clear their runway and keep everything else away. Fire trucks and ambulances will respond on their own.", hint: "Priority button", wait_computer_open: false },
    Step { title: "Make the cab yours", body: "Aim at objects in the cab and press E to interact: coffee, light gun, binoculars, blinds, the elevator and more. Tab closes the computer, F11 toggles fullscreen, and Main Menu saves your game.", hint: "E • Tab • F11", wait_computer_open: false },
    Step { title: "You have the tower", body: "Keep aircraft separated, keep the runways flowing, and keep everyone safe. Good luck, Controller.", hint: "", wait_computer_open: false },
];

/// Draw the coach card. `step` is advanced/closed in place.
pub fn draw(ctx: &egui::Context, step: &mut Option<usize>, computer_open: bool) {
    let Some(i) = *step else { return };
    if i >= STEPS.len() {
        *step = None;
        return;
    }
    let s = &STEPS[i];
    if s.wait_computer_open && computer_open {
        *step = Some(i + 1);
        return;
    }
    let amber = Color32::from_rgb(255, 176, 32);
    let mut next = false;
    let mut close = false;
    egui::Area::new(egui::Id::new("tutorial_card"))
        .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, 74.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(8, 12, 20, 228))
                .stroke(Stroke::new(1.0, amber))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(egui::Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(460.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("TUTORIAL  {}/{}", i + 1, STEPS.len())).color(amber).strong().size(11.0));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Skip tutorial").clicked() {
                                close = true;
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.label(RichText::new(s.title).color(Color32::WHITE).strong().size(20.0));
                    ui.add_space(4.0);
                    ui.label(RichText::new(s.body).color(Color32::from_rgb(210, 218, 230)).size(13.5));
                    if !s.hint.is_empty() {
                        ui.add_space(6.0);
                        ui.label(RichText::new(format!("▸ {}", s.hint)).color(amber).monospace().size(12.0));
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let last = i + 1 == STEPS.len();
                        if !s.wait_computer_open || computer_open {
                            let label = if last { "Finish" } else { "Next" };
                            if ui.add(egui::Button::new(RichText::new(label).strong().color(Color32::from_rgb(14, 16, 22))).fill(amber)).clicked() {
                                next = true;
                            }
                        } else {
                            ui.label(RichText::new("Waiting for you to open the computer…").italics().size(12.0));
                        }
                    });
                });
        });
    if close {
        *step = None;
    } else if next {
        *step = Some(i + 1);
    }
}
