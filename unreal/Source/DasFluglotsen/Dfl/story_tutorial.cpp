#include "Dfl/story_tutorial.h"

namespace dfl {

const std::vector<TutorialStep>& tutorial_steps() {
    static const std::vector<TutorialStep> steps = {
        {"Welcome to the tower",
         "You are the local controller. Everything outside the glass is live traffic. Look around by dragging the mouse and walk the cab with W A S D. A door on the east side of the cab leads out onto the balcony: step outside for an open view of the airfield.",
         "Mouse drag  |  W A S D  |  east door = balcony", false},
        {"Launch the camera drone",
         "Press B to launch a camera drone from the tower and fly it over the field: W A S D to fly, Space to climb, Ctrl or C to descend, Shift to boost. Press B again to recall it. Aircraft stop for a drone parked in their way, so do not hover over a runway.",
         "B launch / recall  |  Space up  |  Ctrl down  |  Shift boost", false},
        {"Leave the tower",
         "The elevator in the cab takes you down to the terminal concourse or the apron, where you can walk (Shift to sprint, C to crouch, F for the flashlight) and drive the electric buggies (E to get in). Before you go, ask a colleague to cover the console [H]. The handheld radio [R] clears the longest-waiting aircraft. Leave without cover and aircraft keep waiting - whatever goes wrong is on you.",
         "Elevator  |  H ask cover  |  R radio  |  E interact", false},
        {"Find your traffic",
         "Floating tags sit over each aircraft. A tag with a coloured outline and a short status (WAIT TAXI, HOLD XING, REQ LAND...) is waiting on you; the 'waiting on you' card on the left lists them too. Click a tag to select that aircraft; the clearance bar at the bottom shows what you can do with it.",
         "Click a tag  |  clearance bar", false},
        {"Open the ATC computer",
         "Your radar, flight strips and ATIS live on the console. Open it now.",
         "Press Tab", true},
        {"The radar: zoom and pan",
         "Scroll the mouse wheel to zoom around the cursor, drag to pan. The toolbar has zoom buttons, fit-airfield, centre on tower, centre on selected and a wide view. Runways show their numbers, taxiways their letters, gates their names, and yellow double bars mark the hold-short points before each runway. Labels appear as you zoom in.",
         "Wheel zoom  |  drag pan  |  toolbar", false},
        {"Arrivals",
         "An arrival on final shows REQ LAND. Select it and press 'Clear to land'. If the runway is not clear, press 'Go around'. Never clear two aircraft onto the same runway.",
         "Clear to land  |  Go around", false},
        {"Build a taxi route",
         "After landing, the aircraft vacates and stops: WAIT TAXI. Select it and press 'Route taxi'. The radar zooms to it, its gate is marked DEST, and the nodes you can go to next are highlighted with the taxiway name. Click them one after another, or click a far node to add the shortest connection. The readout shows what you will say: 'Taxi via Alpha, Bravo, to gate G10'. Undo with right-click or Backspace, then press 'Issue taxi route'.",
         "Route taxi  |  click nodes  |  Issue taxi route", false},
        {"Runway crossings and hold short",
         "Routes that cross a runway make the aircraft stop at the hold-short bars and call HOLD XING. Check the runway is clear, then press 'Cross runway'. From Senior Controller difficulty upwards you can also place your own hold-short marker on a route and release the aircraft with 'Continue taxi'. If your route ends early, the pilot stops and asks for further instructions.",
         "Cross runway  |  Continue taxi  |  Add hold-short", false},
        {"Departures",
         "A turned-around aircraft at the gate shows READY PUSH. Route it to the runway threshold the same way. At the runway it holds short: press 'Line up and wait', then 'Cleared for takeoff' once the runway is empty. Use 'De-ice' in winter weather.",
         "Route taxi  |  Line up and wait  |  Cleared for takeoff", false},
        {"Strips and ATIS",
         "The Flight Strips tab lists arrivals, ground traffic and departures, with what each aircraft is waiting for and the right buttons for its phase: Clear to land, Route taxi, Cross runway, Line up, Take off, Go around. The ATIS tab sets weather and time of day.",
         "Strips  |  ATIS", false},
        {"Difficulty",
         "Press Esc for the menu and drag the Difficulty slider. Trainee and Controller allow one-click auto taxi; from Controller upwards aircraft wait for your runway-crossing clearance; Senior Controller honours hold-short points; higher tiers add traffic and taxi conflicts cost reputation. This tutorial runs at Controller.",
         "Esc  |  Difficulty slider", false},
        {"Emergencies",
         "Aircraft with an emergency show red. Grant priority, clear their runway and keep everything else away. Fire trucks and ambulances respond on their own.",
         "Emergency priority", false},
        {"Make the cab yours",
         "Aim at objects in the cab and press E: coffee, light gun, binoculars, blinds, the elevator and more. Tab closes the computer, F11 toggles fullscreen and the menu saves your game.",
         "E  |  Tab  |  F11  |  Esc", false},
        {"You have the tower",
         "Keep aircraft separated, keep the runways flowing, and keep everyone safe. Good luck, Controller.",
         "", false},
    };
    return steps;
}

const TutorialStep* Tutorial::current() const {
    const auto& s = tutorial_steps();
    return (active && step < s.size()) ? &s[step] : nullptr;
}

void Tutorial::update(bool computer_open) {
    if (!active) return;
    const auto& s = tutorial_steps();
    if (step >= s.size()) { active = false; return; }
    if (s[step].wait_computer_open && computer_open) {
        ++step;
        if (step >= s.size()) active = false;
    }
}

void Tutorial::next() {
    if (!active) return;
    ++step;
    if (step >= tutorial_steps().size()) active = false;
}

void Tutorial::prev() {
    if (!active) return;
    size_t t = step > 0 ? step - 1 : 0;
    if (tutorial_steps()[t].wait_computer_open && t > 0) --t;
    step = t;
}

bool Tutorial::waiting_for_computer(bool computer_open) const {
    const TutorialStep* s = current();
    return s && s->wait_computer_open && !computer_open;
}

float Tutorial::progress() const {
    return active ? static_cast<float>(step + 1) / static_cast<float>(tutorial_steps().size()) : 0.0f;
}

} // namespace dfl
