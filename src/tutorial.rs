//! Interactive first-shift tutorial: a coach card walks the player through the cab (balcony and drone), the zoomable
//! radar, landing clearances, building taxi routes on the radar, runway crossings and hold-short, departures,
//! strips, difficulty and emergencies.

use crate::desktop_ui::theme::{self, *};
use egui::{vec2, Align2, Color32, CornerRadius, RichText, Stroke};

pub struct Step {
    pub title: &'static str,
    pub body: &'static str,
    /// Short hint of the control to use.
    pub hint: &'static str,
    /// Advances automatically when the ATC computer is opened (and cannot be skipped with Next).
    pub wait_computer_open: bool,
    /// Something to try: when the game sees it done, the card ticks it off and moves on by itself.
    pub goal: Goal,
}

/// A tutorial step's hands-on goal, checked against the live game (`Signals`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goal {
    None,
    Drone,
    Handover,
    SelectAircraft,
    ClearLanding,
    BuildRoute,
    Departure,
}

impl Goal {
    pub fn text(self) -> &'static str {
        match self {
            Goal::None => "",
            Goal::Drone => "Launch the camera drone",
            Goal::Handover => "Ask a colleague to cover the console",
            Goal::SelectAircraft => "Select an aircraft",
            Goal::ClearLanding => "Clear an arrival to land",
            Goal::BuildRoute => "Start a taxi route on the radar",
            Goal::Departure => "Line up or clear a departure",
        }
    }
}

/// What the tutorial can see of the game this frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct Signals {
    pub computer_open: bool,
    pub drone_active: bool,
    pub relief_active: bool,
    pub aircraft_selected: bool,
    /// counts of aircraft cleared to land / on a player route / lined up or cleared for takeoff: these goals need
    /// one more than when the step began, so traffic that was already cleared does not tick them off
    pub landing_cleared: u32,
    pub route_started: u32,
    pub departure_cleared: u32,
}

impl Signals {
    /// The goal's progress measure now (state goals are 0/1).
    pub fn value(&self, g: Goal) -> u32 {
        match g {
            Goal::None => 0,
            Goal::Drone => self.drone_active as u32,
            Goal::Handover => self.relief_active as u32,
            Goal::SelectAircraft => self.aircraft_selected as u32,
            Goal::ClearLanding => self.landing_cleared,
            Goal::BuildRoute => self.route_started,
            Goal::Departure => self.departure_cleared,
        }
    }
    /// Met when the measure is above the value it had when the step started (state goals: simply on).
    pub fn met(&self, g: Goal, base: u32) -> bool {
        match g {
            Goal::None => false,
            Goal::Drone | Goal::Handover | Goal::SelectAircraft => self.value(g) > 0,
            _ => self.value(g) > base,
        }
    }
}

pub const STEPS: &[Step] = &[
    Step {
        title: "Welcome to the tower",
        body: "You are the local controller. Everything outside the glass is live traffic. The mouse looks around (no button needed) and W A S D walks the cab; hold Shift to walk briskly. Click, or press E, to use whatever the crosshair is on. Hold Alt for a free cursor to click the panels at the screen edges; the cursor comes back by itself whenever the computer or a menu is open. A door on the east side of the cab leads out onto the balcony: step outside for an open view of the airfield.",
        hint: "Mouse look  |  W A S D  |  click / E use  |  hold Alt: cursor  |  Enter: next",
        wait_computer_open: false,
        goal: Goal::None,
    },
    Step {
        title: "Launch the camera drone",
        body: "Press B to launch the camera drone from the balcony. It flies like a real one: W and S tilt it forward and back, A and D roll it sideways, the mouse turns it and tilts the camera, Space climbs, Ctrl or C descends, Shift is sport mode. It has momentum, drifts in the wind, runs on a battery and stays inside the airport. Aircraft stop for a drone in their way, and if you hit one the drone is destroyed (and may set an engine on fire). Press B again to recall it.",
        hint: "B launch / recall  |  Space up  |  Ctrl down  |  Shift boost",
        wait_computer_open: false,
        goal: Goal::Drone,
    },
    Step {
        title: "Hand over the position",
        body: "Want a coffee, a look from the balcony or a drone flight? Ask a colleague to cover the console [H]. They work your traffic, but not perfectly - if they get buried they call you back. Walk away without cover and aircraft keep waiting: whatever goes wrong is on you. The Watch Commander at the double-L desk on the back wall keeps an eye on everyone.",
        hint: "H ask cover  |  E interact",
        wait_computer_open: false,
        goal: Goal::Handover,
    },
    Step {
        title: "Find your traffic",
        body: "Floating tags sit over each aircraft. A tag with a coloured outline and a short status (WAIT TAXI, HOLD XING, REQ LAND...) is waiting on you; the 'waiting on you' card on the left lists them too. Put the crosshair on a tag and click to select that aircraft; the clearance bar at the bottom shows what you can do with it.",
        hint: "Crosshair + click a tag  |  clearance bar",
        wait_computer_open: false,
        goal: Goal::SelectAircraft,
    },
    Step {
        title: "Open the ATC computer",
        body: "Your radar, flight strips and ATIS live on the console. Open it now.",
        hint: "Press Tab",
        wait_computer_open: true,
        goal: Goal::None,
    },
    Step {
        title: "The radar: zoom and pan",
        body: "Scroll the mouse wheel to zoom around the cursor, drag to pan. The toolbar has zoom buttons, fit-airfield, centre on tower, centre on selected and a wide view. Runways show their numbers, taxiways their letters, gates their names, and yellow double bars mark the hold-short points before each runway. Labels appear as you zoom in.",
        hint: "Wheel zoom  |  drag pan  |  toolbar",
        wait_computer_open: false,
        goal: Goal::None,
    },
    Step {
        title: "Arrivals",
        body: "An arrival on final shows REQ LAND. Select it and press 'Clear to land'. If the runway is not clear, press 'Go around'. Two arrivals too close together for the same runway show SPACING: slow the second one with 'Reduce speed' (about 10 s) or, before final, give it a '360 for spacing' (about a minute). Land it without a go-around for a sequencing bonus. If the wind puts a runway outside a crew's limits, they ask for another one.",
        hint: "Clear to land  |  Reduce speed  |  360  |  Go around",
        wait_computer_open: false,
        goal: Goal::ClearLanding,
    },
    Step {
        title: "Build a taxi route",
        body: "After landing, the aircraft vacates and stops: WAIT TAXI. Select it and press 'Route taxi'. The radar zooms to it, its gate is marked DEST, and the nodes you can go to next are highlighted with the taxiway name. Click them one after another, or click a far node to add the shortest connection. The readout shows what you will say: 'Taxi via Alpha, Bravo, to gate G10'. Undo with right-click or Backspace, then press 'Issue taxi route'.",
        hint: "Route taxi  |  click nodes  |  Issue taxi route",
        wait_computer_open: false,
        goal: Goal::BuildRoute,
    },
    Step {
        title: "Runway crossings and hold short",
        body: "Routes that cross a runway make the aircraft stop at the hold-short bars and call HOLD XING. Check the runway is clear, then press 'Cross runway'. From Senior Controller difficulty upwards you can also place your own hold-short marker on a route and release the aircraft with 'Continue taxi'. If your route ends early, the pilot stops and asks for further instructions.",
        hint: "Cross runway  |  Continue taxi  |  Add hold-short",
        wait_computer_open: false,
        goal: Goal::None,
    },
    Step {
        title: "Departures",
        body: "A turned-around aircraft at the gate shows READY PUSH. Route it to the runway threshold the same way. At the runway it holds short: press 'Line up and wait', then 'Cleared for takeoff' once the runway is empty. After a Heavy departs, lighter aircraft on that runway must wait for its wake to settle: the takeoff button turns red and counts down. Some departures have a slot (SLOT on the strip): get them airborne between 30 s before and 60 s after the slot time for a bonus; early costs reputation and a missed slot means a new one. Use 'De-ice' in winter weather.",
        hint: "Route taxi  |  Line up and wait  |  Cleared for takeoff",
        wait_computer_open: false,
        goal: Goal::Departure,
    },
    Step {
        title: "Strips and ATIS",
        body: "The Flight Strips tab lists arrivals, ground traffic and departures, with what each aircraft is waiting for and the right buttons for its phase: Clear to land, Route taxi, Cross runway, Line up, Take off, Go around. The ATIS tab shows the current weather, wind, visibility and altimeter, and any active emergency.",
        hint: "Strips  |  ATIS",
        wait_computer_open: false,
        goal: Goal::None,
    },
    Step {
        title: "Difficulty",
        body: "Press Esc for the menu and drag the Difficulty slider. Trainee and Controller allow one-click auto taxi; from Controller upwards aircraft wait for your runway-crossing clearance; Senior Controller honours hold-short points; higher tiers add traffic, pilots chase you sooner, reputation penalties grow and taxi gridlock you leave standing costs reputation. This tutorial runs at Controller.",
        hint: "Esc  |  Difficulty slider",
        wait_computer_open: false,
        goal: Goal::None,
    },
    Step {
        title: "Emergencies",
        body: "Aircraft with an emergency show red. Grant priority, clear their runway and keep everything else away. Fire trucks and ambulances respond on their own. An arrival showing MIN FUEL with a countdown has to be cleared to land first: if it goes around or the countdown runs out it diverts, and that counts as an incident.",
        hint: "Emergency priority  |  MIN FUEL first",
        wait_computer_open: false,
        goal: Goal::None,
    },
    Step {
        title: "Score the shift",
        body: "Every movement scores points; handling them without an incident builds a streak that multiplies the score (x1.5 at 3, up to x3 at 15). An incident or a go-around resets it. The strip at the top shows score, streak, a live grade and the time left in the shift; the card on the right lists three shift objectives. A few minutes in, a rush hour starts: a wave of arrivals or departures with a movement target and a timer, worth a big bonus (more if nothing goes wrong). At the end of the shift you get a graded report, and your career record and achievements are in the Esc menu.",
        hint: "Score  |  Streak  |  Objectives  |  Shift report",
        wait_computer_open: false,
        goal: Goal::None,
    },
    Step {
        title: "Make the cab yours",
        body: "Aim at objects in the cab and press E: coffee, light gun, binoculars, blinds, the security desk and more. Tab closes the computer, F11 toggles fullscreen and the menu saves your game.",
        hint: "E  |  Tab  |  F11  |  Esc",
        wait_computer_open: false,
        goal: Goal::None,
    },
    Step {
        title: "You have the tower",
        body: "Keep aircraft separated, keep the runways flowing, and keep everyone safe. Good luck, Controller.",
        hint: "",
        wait_computer_open: false,
        goal: Goal::None,
    },
];

/// Draw the coach card. `step` is advanced/closed in place. While the ATC computer is open the card docks to the right.
pub fn draw(ctx: &egui::Context, step: &mut Option<usize>, sig: &Signals) {
    let computer_open = sig.computer_open;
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
    // a goal that is done shows a tick for a moment, then the card moves on by itself
    let done_id = egui::Id::unique(("tutorial_done_at", i));
    let base_id = egui::Id::unique(("tutorial_base", i, *step));
    let base: u32 = match ctx.data(|d| d.get_temp::<u32>(base_id)) {
        Some(b) => b,
        None => {
            let b = sig.value(s.goal);
            ctx.data_mut(|d| d.insert_temp(base_id, b));
            b
        }
    };
    let now = ctx.input(|inp| inp.time);
    let goal_met = sig.met(s.goal, base);
    let done_at: Option<f64> = ctx.data(|d| d.get_temp(done_id));
    let done_at = match (goal_met, done_at) {
        (true, None) => {
            ctx.data_mut(|d| d.insert_temp(done_id, now));
            Some(now)
        }
        (_, t) => t,
    };
    if let Some(t) = done_at {
        if now - t > 1.6 {
            ctx.data_mut(|d| {
                d.remove_temp::<f64>(done_id);
                d.remove_temp::<u32>(base_id);
            });
            *step = Some(i + 1);
            return;
        }
        ctx.request_repaint();
    }
    let mut next = false;
    let mut prev = false;
    let mut close = false;
    let (anchor, off, width) = if computer_open {
        (Align2::RIGHT_CENTER, vec2(-14.0, 16.0), 360.0)
    } else {
        // sit under the shift score strip when it is on screen
        let top = crate::desktop_ui::game::shown_area_rect(ctx, egui::Order::Middle, "game_strip")
            .map(|r| (r.bottom() + 8.0).max(52.0))
            .unwrap_or(52.0);
        (Align2::CENTER_TOP, vec2(0.0, top), 500.0)
    };
    egui::Area::new(egui::Id::unique("tutorial_card")).anchor(anchor, off).order(egui::Order::Foreground).show(ctx, |ui| {
        egui::Frame::NONE
            .fill(Color32::from_rgba_unmultiplied(6, 10, 17, 238))
            .stroke(Stroke::new(1.0, AMBER))
            .corner_radius(CornerRadius::same(3))
            .shadow(egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(140) })
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tracked(&format!("TUTORIAL  {}/{}", i + 1, STEPS.len()))).color(AMBER).strong().size(11.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new("Skip tutorial").size(12.0).color(TEXT_DIM)).frame(false)).clicked() {
                            close = true;
                        }
                    });
                });
                // progress ticks
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), egui::Sense::hover());
                ui.painter().rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(255, 255, 255, 24));
                ui.painter().rect_filled(egui::Rect::from_min_size(r.min, vec2(r.width() * (i + 1) as f32 / STEPS.len() as f32, 3.0)), 0.0, AMBER);
                ui.add_space(6.0);
                ui.label(RichText::new(s.title).color(Color32::WHITE).strong().size(20.0));
                ui.add_space(4.0);
                ui.label(RichText::new(s.body).color(Color32::from_rgb(210, 218, 230)).size(13.5));
                if !s.hint.is_empty() {
                    ui.add_space(6.0);
                    ui.label(RichText::new(s.hint).color(AMBER).monospace().size(12.0));
                }
                if s.goal != Goal::None {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), egui::Sense::hover());
                        let (c, p) = (r.center(), ui.painter());
                        if done_at.is_some() {
                            p.circle_filled(c, 6.0, GREEN);
                            p.line_segment([c + vec2(-3.0, 0.2), c + vec2(-0.8, 2.6)], Stroke::new(1.8, INK));
                            p.line_segment([c + vec2(-0.8, 2.6), c + vec2(3.2, -2.4)], Stroke::new(1.8, INK));
                            ui.label(RichText::new(format!("{}: done", s.goal.text())).color(GREEN).strong().size(12.5));
                        } else {
                            p.circle_stroke(c, 5.5, Stroke::new(1.4, AMBER));
                            ui.label(RichText::new(format!("Try it: {}", s.goal.text())).color(Color32::WHITE).size(12.5));
                        }
                    });
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let last = i + 1 == STEPS.len();
                    if i > 0 && theme::btn(ui, "Back", Kind::Ghost).clicked() {
                        prev = true;
                    }
                    if !s.wait_computer_open || computer_open {
                        let label = if last { "Finish  [Enter]" } else { "Next  [Enter]" };
                        if theme::btn(ui, label, Kind::Primary).clicked() {
                            next = true;
                        }
                    } else {
                        ui.label(RichText::new("Waiting for you to open the computer...").italics().size(12.0).color(TEXT_DIM));
                    }
                });
            });
    });
    // Enter advances the card, so the tutorial works with the mouse locked to first-person look
    let s_now = &STEPS[i];
    if !next && (!s_now.wait_computer_open || computer_open) && ctx.input(|inp| inp.key_pressed(egui::Key::Enter)) && !ctx.egui_wants_keyboard_input() {
        next = true;
    }
    if close || next || prev {
        // a step revisited later measures its goal afresh
        ctx.data_mut(|d| {
            d.remove_temp::<u32>(base_id);
            d.remove_temp::<f64>(done_id);
        });
    }
    if close {
        *step = None;
    } else if next {
        *step = Some(i + 1);
    } else if prev {
        let mut t = i.saturating_sub(1);
        if STEPS[t].wait_computer_open && t > 0 {
            t -= 1;
        }
        *step = Some(t);
    }
}
