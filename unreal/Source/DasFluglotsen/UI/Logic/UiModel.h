// Plain-C++ (no Unreal) view-model helpers: text formatting, difficulty tiers, caption queue, selection / waiting
// lists, menu filters, tutorial state machine and hotkey routing. Everything is a pure function of its inputs so it
// is unit-tested in unreal/Tools/coretests/tests/test_ui_logic.cpp.
#pragma once
#include "Dfl/sim_api.h"
#include "UI/Logic/UiOps.h"
#include <string>
#include <vector>

namespace dfl_ui {

// ------------------------------------------------------------------ text formatting
const char* weather_name(dfl::WeatherType w);               // "Clear", "Cloudy", "Rain", "Fog", "Snow", "Thunderstorm", "Wind shear"
float visibility_m(dfl::WeatherType w);                     // environment.rs::visibility_for_weather
std::string time_str(float hours);                          // 14.25 -> "14:15"
std::string atis_letter(int index);                         // 0 -> "A" (wraps at 26)
std::string heading3(float deg);                            // "090"
std::string wind_str(float dir_deg, float speed_kts);       // "280/12 kt"
std::string atis_text(const std::string& icao, int letter_index, dfl::WeatherType w, float wind_dir, float wind_kts, float altimeter_inhg);
std::string altitude_ft_str(float metres);                  // "1200" (rounded to 10 ft)
std::string region_name(dfl::RegionTag r);
std::string clock_reputation_chip(float rep);               // "REP 92%"
/** 0 = RED (bad) .. returns colour class for reputation: 2 green (>70), 1 amber (>40), 0 red. */
int reputation_class(float rep);

// ------------------------------------------------------------------ difficulty
const char* difficulty_name(float level);                   // Trainee <0.2, Controller <0.45, Senior Controller <0.7, Supervisor <0.9, Realistic Hell
/** GREEN->AMBER at 0.5 -> RED at 1.0 as rgb 0..1 (theme.rs::tier_color). */
dfl::Rgb tier_color(float level);
float traffic_mult(float level);                            // 0.35 + level * 1.35 (state/mod.rs)
std::vector<std::string> difficulty_summary(float level);   // plain-language lines (the corrected text, see F-STORY-02)

// ------------------------------------------------------------------ captions
enum class CaptionChannel { Radio, Local };
struct Caption {
    CaptionChannel channel = CaptionChannel::Radio;
    std::string badge, speaker, text;
    float ttl = 4, total = 4;
    bool emergency = false;
    std::string clock;
};
class CaptionLog {
public:
    void push(CaptionChannel ch, const std::string& badge, const std::string& speaker, const std::string& text, bool emergency = false, float duration_s = 0);
    void push_radio(const dfl::RadioEvent& e);          // tower transmissions show "TWR" as speaker
    void tick(float dt);                                // expires captions
    const std::vector<Caption>& active() const { return active_; }
    const std::vector<Caption>& history() const { return history_; }   // newest last, <= 80
    unsigned version() const { return version_; }       // bumps whenever `active()` changes
    void set_clock(const std::string& c) { clock_ = c; }
    void clear();
    static float estimate_duration(const std::string& text);
    static const size_t kMaxActive = 4, kMaxHistory = 80;
private:
    std::vector<Caption> active_, history_; unsigned version_ = 0; std::string clock_;
};

struct Toast { std::string text; bool ok = true; float ttl = 0; void show(const std::string& t, bool good, float seconds = 3.0f) { text = t; ok = good; ttl = seconds; } };

// ------------------------------------------------------------------ selection / waiting lists
/** Keep `current` if it still exists and is on the field; otherwise the longest waiting, else the first needing action, else the first. */
uint32_t choose_selected(const std::vector<dfl::Aircraft>& ac, uint32_t current);
uint32_t cycle_selected(const std::vector<dfl::Aircraft>& ac, uint32_t current, int dir);
struct WaitingRow { uint32_t id = 0; std::string callsign, short_text; float wait_s = 0; Sev sev = Sev::Wait; bool emergency = false; };
/** Aircraft with waiting && (wait_s > 3 || Alert), sorted by wait_s desc, max `max_rows`. */
std::vector<WaitingRow> waiting_rows(const std::vector<dfl::Aircraft>& ac, size_t max_rows = 5);
/** 2 = red (worst wait > 120 s), 1 = amber (> 45 s), 0 = cyan. */
int waiting_urgency(const std::vector<WaitingRow>& rows);
int count_waiting(const std::vector<dfl::Aircraft>& ac);
/** Strip lanes: aircraft ids in `lane`, waiting first then by severity, then by callsign. */
std::vector<uint32_t> lane_ids(const std::vector<dfl::Aircraft>& ac, Lane lane);
/** One-line data string for the clearance bar ("RWY 28R SQK 1234 1200 ft 160 kt" or "Waiting: ..."). */
std::string clearance_data_line(const dfl::AirportDef& ap, const dfl::Aircraft& a);
/** Radar data-block lines: callsign / status short / "alt spd". */
std::string tag_line_alt_spd(const dfl::Aircraft& a);
/** Splits "[E] text" into key "E" and text "text". Returns false if there is no bracketed key. */
bool parse_prompt(const std::string& prompt, std::string& key, std::string& text);

// ------------------------------------------------------------------ menu
struct AirportRow { size_t index = 0; std::string label; };
/** region_filter: -1 = all, else RegionTag value. Sorted by ICAO. label = "ICAO (IATA)  City, Country   N RWY". */
std::vector<AirportRow> filter_airports(const std::vector<dfl::AirportSummary>& idx, int region_filter);
bool looks_like_save_code(const std::string& s);            // trimmed text starts with "DFL1:"
std::string trim(const std::string& s);

// ------------------------------------------------------------------ tutorial
struct TutorialStep { const char* title; const char* body; const char* hint; bool wait_computer_open; };
struct Tutorial {
    int step = -1;                                           // -1 = inactive
    bool active() const { return step >= 0; }
    static int step_count();
    static const TutorialStep& step_at(int i);
    void start() { step = 0; }
    void skip() { step = -1; }
    void next();                                             // Finish on the last step
    void prev();                                             // skips back over a wait_computer_open step
    void on_computer_state(bool computer_open);              // auto-advances the "open the ATC computer" step
    const TutorialStep* current() const { return active() ? &step_at(step) : nullptr; }
    bool waiting_for_computer(bool computer_open) const;
};

// ------------------------------------------------------------------ hotkeys
enum class UiKey { None, Tab, Escape, Num1, Num2, Num3, Num4, Backspace, Left, Right, Up, Down, Comma, Period, Other };
enum class UiAct {
    None, ToggleComputer, CloseComputer, TogglePause, ClosePause, CancelRouteHold, CloseRouteBuilder, HudAction1, HudAction2, HudAction3,
    HudAction4, RouteUndo, SelectPrev, SelectNext, CloseMenuOverlay
};
struct UiFlags {
    bool in_game = false;           // false = main menu showing
    bool computer_open = false;
    bool pause_open = false;
    bool route_active = false;      // route builder open on the radar tab
    bool route_placing_hold = false;
    bool radar_tab = false;
    bool text_focused = false;      // a text box has keyboard focus: only Escape is routed
    bool tutorial_blocks = false;
};
/** Which UI action a key press maps to (Esc layering: hold placement -> route builder -> computer -> pause). */
UiAct route_key(UiKey k, const UiFlags& f);

} // namespace dfl_ui
