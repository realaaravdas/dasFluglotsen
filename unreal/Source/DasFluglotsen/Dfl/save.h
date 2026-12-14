// DFL1 save codes (byte-compatible with the Rust game), settings.cfg and disk-save path logic as pure functions (F-STORY-04, §A3).
//   code = "DFL1:" + base64_standard(JSON(SaveSnapshot))    (serde_json field order, f32 shortest-roundtrip floats)
// Sets/maps are written in sorted order (Rust writes them in random hash order; both load the same).
#pragma once
#include "Dfl/state.h"
#include <string>

namespace dfl {

// ---- base64 (RFC 4648 standard alphabet, canonical padding) ---------------------------------------------------------------
std::string base64_encode(const std::string& bytes);
/** false + `error` (rust base64 0.22 wording) when invalid. */
bool base64_decode(const std::string& text, std::string& out, std::string* error = nullptr);

// ---- save snapshot <-> JSON text / DFL1 code ----------------------------------------------------------------------------------
constexpr const char* SAVE_CODE_PREFIX = "DFL1:";
std::string snapshot_to_json(const SaveSnapshot& s);
/** Parses the JSON text like serde does (missing field / unknown variant / wrong type -> error). `swearing_enabled` defaults to true. */
bool snapshot_from_json(const std::string& json, SaveSnapshot& out, std::string* error = nullptr);
std::string encode_save_code(const SaveSnapshot& s);
/** Error strings follow the Rust game: "Invalid save code prefix (expected DFL1:)", "Save code decode failed: ...", "Corrupt save data: ...". */
bool decode_save_code(const std::string& code, SaveSnapshot& out, std::string* error = nullptr);

/** Shortest f32 text that round-trips, formatted like serde_json/ryu ("92.0", "0.1", "1e-7"). Exposed for tests. */
std::string json_f32(float v);

// ---- settings.cfg (difficulty + UI scale, stored next to the save file, NOT inside the DFL1 code) ------------------------
struct GameSettings {
    float difficulty = DEFAULT_DIFFICULTY;   // 0..1
    float ui_scale = 0.0f;                   // 0 = automatic, else 0.6..3.0
};
/** "difficulty=0.400\nui_scale=0.000\n" */
std::string settings_to_text(const GameSettings& s);
/** Parses lines "key=value" (unknown keys / bad numbers ignored); difficulty clamped 0..1; ui_scale <= 0.01 -> 0 else clamped 0.6..3.0. */
GameSettings settings_parse(const std::string& text, GameSettings defaults = GameSettings());

// ---- disk paths ------------------------------------------------------------------------------------------------------------
struct SavePaths { std::string dir, save_file, settings_file; };
/** <base>/dasFluglotsen/save.dfl and settings.cfg beside it. */
SavePaths save_paths_for_base(const std::string& base_dir);
/** Rust game: %APPDATA% on Windows else $HOME/.local/share; "." when unset. (Unreal glue can pass FPaths::ProjectSavedDir() to save_paths_for_base instead.) */
std::string default_save_base_dir(bool windows, const std::string& appdata_env, const std::string& home_env);

/** Autosave every 10 s of real time while in a shift (mode != Landing); the caller writes save.dfl + settings.cfg when it returns true. */
class AutosaveTimer {
public:
    static constexpr float PERIOD_S = 10.0f;
    bool tick(float real_dt, GameMode mode) {
        if (mode == GameMode::Landing) return false;
        accum_ += real_dt;
        if (accum_ >= PERIOD_S) { accum_ = 0.0f; return true; }
        return false;
    }
    void reset() { accum_ = 0.0f; }
private:
    float accum_ = 0.0f;
};

} // namespace dfl
