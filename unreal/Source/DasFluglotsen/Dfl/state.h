// Game state, player profile, rank/difficulty rules, ATC log, story progression, upgrades and airport transfers.
// Port of src/state/mod.rs (F-STORY-01..05). Save-code import/export lives in Dfl/save.h (same class, declared here).
#pragma once
#include "Dfl/captions.h"
#include "Dfl/chat.h"
#include "Dfl/sim_api.h"     // contract: WeatherType, LogEntry, LogKind, ShiftStats, Profile, Difficulty
#include "Dfl/story.h"
#include "Dfl/upgrades.h"
#include <map>
#include <optional>
#include <set>
#include <string>
#include <vector>

namespace dfl {

enum class GameMode { Landing, Story, Freeform };
const char* game_mode_name(GameMode m);   // "Landing" / "Story" / "Freeform" (also the DFL1 JSON value)

constexpr float DEFAULT_DIFFICULTY = 0.4f;

// ---- difficulty (F-STORY-02, §A4): free functions next to the contract's `Difficulty{level}` ---------------------------
const char* difficulty_name(const Difficulty& d);            // Trainee <0.2, Controller <0.45, Senior Controller <0.7, Supervisor <0.9, Realistic Hell
inline float difficulty_traffic_mult(const Difficulty& d) { return 0.35f + d.level * 1.35f; }   // == Difficulty::traffic()
inline float difficulty_impatience(const Difficulty& d) { return 0.6f + d.level * 1.1f; }       // display only in the Rust game
inline float difficulty_penalty_mult(const Difficulty& d) { return 0.5f + d.level * 1.2f; }     // display only in the Rust game
/** Pilots may read back wrongly (25 % per exchange) from this level on. */
inline bool difficulty_wrong_readbacks(const Difficulty& d) { return d.level >= 0.7f; }

struct PlayerProfile {
    std::string callsign = "FLUGLOTSE-01";
    std::string rank = "Trainee Controller";
    uint32_t xp = 0;
    uint32_t budget = 1500;
    float reputation = 92.0f;         // 0..100
    float alertness = 100.0f;         // 0..100
    std::set<std::string> unlocked_airports;
    std::map<UpgradeId, uint8_t> upgrades;
    uint8_t story_chapter = 1;
    bool story_completed = false;
    uint32_t total_landings = 0, total_takeoffs = 0, total_emergencies_handled = 0, total_bags_rescued = 0;
    bool swearing_enabled = true;

    PlayerProfile();                  // default unlocked airports: ESUP KSAN EGSS EDDI LSGG
    uint8_t upgrade_level(UpgradeId id) const;
    /** xp >= 700 / 1800 / 3500 / 6000 (or story completed) -> Certified Local Controller ... Chief Air Traffic Controller. */
    void update_rank();
    /** The slim contract view the simulation uses (reputation, xp, budget). */
    Profile to_sim_profile() const { Profile p; p.reputation = reputation; p.xp = static_cast<float>(xp); p.budget = static_cast<float>(budget); return p; }
};

/** Rank title for an xp value (and story completion). */
const char* rank_for(uint32_t xp, bool story_completed);

/** What a DFL1 save code carries (save.h). */
struct SaveSnapshot {
    uint32_t version = 1;
    GameMode mode = GameMode::Landing;
    std::string current_airport;
    float time_of_day_hours = 0;
    WeatherType weather = WeatherType::Clear;
    ShiftPeriod shift_period = ShiftPeriod::Afternoon;
    uint32_t shift_movements = 0;
    PlayerProfile profile;
};

struct OpResult { bool ok = true; std::string error; };
struct UpgradeResult { bool ok = false; uint8_t level = 0; std::string error; };

class GameState {
public:
    GameMode mode = GameMode::Landing;
    std::string current_airport = "KSFO";
    size_t current_tower_idx = 0;
    float time_of_day_hours = 17.25f;      // 0..24
    uint32_t day_count = 1;
    float time_scale = 1.0f;
    WeatherType weather = WeatherType::Clear;
    float weather_timer_s = 120.0f;
    float wind_dir_deg = 280.0f, wind_speed_kts = 11.0f, visibility_m = 16000.0f;
    char atis_letter = 'A';
    float altimeter_inhg = 29.98f;
    ShiftPeriod shift_period = ShiftPeriod::Afternoon;
    float shift_elapsed_s = 0.0f, shift_duration_s = 240.0f;
    uint32_t shift_movements = 0;
    bool first_tower_entry_seen = false;
    bool story_ending_triggered = false;
    PlayerProfile profile;
    CaptionQueue captions;
    ChatEngine chat_engine;
    std::vector<LogEntry> log;             // ATC log, capped at 600 (oldest 100 dropped on overflow)
    ShiftStats stats;
    Difficulty difficulty;

    /** All airport ICAOs of the game; unlocked when the story is completed. Fill from Database::airport_index. */
    std::vector<std::string> airport_catalogue;
    void set_airport_catalogue(const std::vector<AirportSummary>& index) {
        airport_catalogue.clear(); for (const AirportSummary& a : index) airport_catalogue.push_back(a.icao);
    }

    void log_event(LogKind kind, const std::string& callsign, const std::string& text);
    float sim_clock_min() const { return time_of_day_hours * 60.0f; }

    /** Immediate/paced captions on the shared queue (clock taken from time_of_day_hours). */
    void push_caption(const std::string& speaker, const std::string& badge, CaptionCategory cat, const std::string& text, float duration_s);
    void push_paced_caption(const std::string& speaker, const std::string& badge, CaptionCategory cat, const std::string& text, float duration_s,
                            bool urgent, bool do_interrupt);

    /** Shift start: clears the ATC log and stats, posts the three Info lines and the "Watch Supervisor" briefing caption. */
    void brief_player(const std::string& icao);
    /** Flips profile + chat engine swearing flag, posts the "ATC Settings" System caption. Returns the new value. */
    bool toggle_swearing();

    /** Next ATIS letter (wraps Z -> A) and the weather-dependent altimeter setting. */
    void advance_atis();

    void start_story_chapter(uint8_t chapter_num);
    void start_freeform(const std::string& icao, std::optional<float> hour = std::nullopt, std::optional<WeatherType> weather = std::nullopt);
    /** One completed arrival/departure: +120 xp, +$220, +0.8 reputation, story chapter progression and promotions. */
    void record_movement(bool is_landing);

    UpgradeResult buy_upgrade(UpgradeId id);
    /** `ap` = the full airport definition of `icao` (nullptr: unknown airport). Locked airports cost unlock_cost in Freeform only. */
    OpResult unlock_or_transfer_airport(const std::string& icao, const AirportDef* ap);

    // --- save code (implemented in save.cpp) ---
    SaveSnapshot snapshot() const;
    /** "DFL1:" + base64(JSON) compatible with the Rust game's `export_save_code`. */
    std::string export_save_code() const;
    /** Rust `import_save_code`: Landing mode loads as Freeform, resets tower idx, marks the tower entry as seen, posts "Save Loaded". */
    OpResult import_save_code(const std::string& code);
};

} // namespace dfl
