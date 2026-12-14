// Plain-C++ radar view model: pan/zoom maths and the taxi route builder state machine (port of the logic in
// src/desktop_ui/radar.rs). No Unreal types; the Slate widget SDfRadarScope only draws and forwards mouse events.
#pragma once
#include "Dfl/sim_api.h"
#include "UI/Logic/UiOps.h"
#include <string>
#include <vector>

namespace dfl_ui {

struct Pt { float x = 0, y = 0; };

/** World (metres, x east, z south) <-> widget-local pixels (origin top-left, y down). */
struct RadarView {
    dfl::Vec2 centre;
    float zoom = 0.1f;          // pixels per metre
    float fit_zoom = 0.1f;
    bool need_fit = true;       // fit on first paint / when the airport changes
    float width_px = 800, height_px = 600;

    Pt world_to_screen(const dfl::Vec2& w) const;
    dfl::Vec2 screen_to_world(const Pt& p) const;
    float min_zoom() const;     // max(0.08 * fit_zoom, 0.004)
    static float max_zoom() { return 6.0f; }
    /** Mouse wheel zoom about the cursor: f = exp(notches * 0.11); the world point under the cursor stays fixed. */
    void zoom_about(const Pt& cursor_px, float wheel_notches);
    void zoom_factor(float f);                                   // toolbar buttons (x1.5 / /1.5) about the centre
    void pan_pixels(float dx, float dy);                         // drag: centre -= delta / zoom
    void fit_to(const dfl::Vec2& mn, const dfl::Vec2& mx, float margin = 0.88f);
    void centre_on(const dfl::Vec2& w) { centre = w; }
};

/** Bounding box of the airport (runways + taxi nodes). Returns false if there is nothing. */
bool airport_bounds(const dfl::AirportDef& ap, dfl::Vec2& mn, dfl::Vec2& mx);
/** Bounding box of all aircraft positions. */
bool aircraft_bounds(const std::vector<dfl::Aircraft>& ac, dfl::Vec2& mn, dfl::Vec2& mx);

/** Runway end points in world metres: a = designator_a end, b = designator_b end. */
void runway_ends(const dfl::RunwayDef& r, dfl::Vec2& a, dfl::Vec2& b);

/** Closest aircraft within `radius_px` of the click, or 0 (aircraft ids start at 1; id 0 = none). */
uint32_t pick_aircraft(const RadarView& v, const std::vector<dfl::Aircraft>& ac, const Pt& p, float radius_px);
/** Closest taxi node (from `ap.taxi_nodes`) within `radius_px`, or "". */
std::string pick_node(const RadarView& v, const dfl::AirportDef& ap, const Pt& p, float radius_px);

/** Shortest path (by metres) from `from` to `to`; empty when unreachable. Includes both end nodes. */
std::vector<std::string> shortest_path(const TaxiGraph& g, const std::string& from, const std::string& to);

/** The route being built for one aircraft (RouteDraft in radar.rs). */
struct RouteDraft {
    bool active = false;
    uint32_t ac_id = 0;
    std::vector<std::string> nodes;
    std::string hold_short;            // optional hold-short node (must be one of `nodes`)
    bool placing_hold = false;         // next click on a route node sets the hold-short point
    std::vector<std::string> preview;  // shortest path from route end to the hovered far node (includes the route end)
    std::string preview_target;

    void begin(uint32_t aircraft_id, const std::string& start_node);
    void cancel();
    const std::string& end_node() const { static const std::string e; return nodes.empty() ? e : nodes.back(); }
    /** Recompute `preview` for the hovered node ("" clears). Adjacent nodes and route nodes give no preview. */
    void hover(const TaxiGraph& g, const std::string& node);
    /** Handle a click on a taxi node. Returns true if the route changed.
        adjacent -> append; node already in route -> truncate back to it; far node -> append the shortest path. */
    bool click_node(const TaxiGraph& g, const std::string& node);
    bool undo();                       // right-click / Backspace
    void clear_keep_start();
    bool can_issue() const { return active && nodes.size() >= 2; }
    bool can_place_hold(const dfl::Difficulty& d) const { return active && d.hold_short_required() && nodes.size() >= 2; }
    dfl::Command build_command() const;   // CmdKind::TaxiRoute
};

} // namespace dfl_ui
