#include "Dfl/save.h"
#include "Dfl/json.h"
#include <cmath>
#include <cstdio>
#include <cstdlib>

namespace dfl {

// ============================================================================================================================
// base64
// ============================================================================================================================
namespace {
const char B64_ALPHABET[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
int b64_value(unsigned char c) {
    if (c >= 'A' && c <= 'Z') return c - 'A';
    if (c >= 'a' && c <= 'z') return c - 'a' + 26;
    if (c >= '0' && c <= '9') return c - '0' + 52;
    if (c == '+') return 62;
    if (c == '/') return 63;
    return -1;
}
}

std::string base64_encode(const std::string& in) {
    std::string out;
    out.reserve((in.size() + 2) / 3 * 4);
    size_t i = 0;
    while (i + 3 <= in.size()) {
        uint32_t v = (static_cast<unsigned char>(in[i]) << 16) | (static_cast<unsigned char>(in[i + 1]) << 8) | static_cast<unsigned char>(in[i + 2]);
        out += B64_ALPHABET[(v >> 18) & 63]; out += B64_ALPHABET[(v >> 12) & 63]; out += B64_ALPHABET[(v >> 6) & 63]; out += B64_ALPHABET[v & 63];
        i += 3;
    }
    if (i + 1 == in.size()) {
        uint32_t v = static_cast<unsigned char>(in[i]) << 16;
        out += B64_ALPHABET[(v >> 18) & 63]; out += B64_ALPHABET[(v >> 12) & 63]; out += "==";
    } else if (i + 2 == in.size()) {
        uint32_t v = (static_cast<unsigned char>(in[i]) << 16) | (static_cast<unsigned char>(in[i + 1]) << 8);
        out += B64_ALPHABET[(v >> 18) & 63]; out += B64_ALPHABET[(v >> 12) & 63]; out += B64_ALPHABET[(v >> 6) & 63]; out += '=';
    }
    return out;
}

bool base64_decode(const std::string& text, std::string& out, std::string* error) {
    auto fail = [&](const std::string& m) { if (error) *error = m; return false; };
    out.clear();
    size_t n = text.size();
    size_t pad = 0;
    while (n > 0 && text[n - 1] == '=') { --n; ++pad; }
    // symbols
    for (size_t i = 0; i < n; ++i) {
        if (b64_value(static_cast<unsigned char>(text[i])) < 0) return fail("Invalid symbol " + std::to_string(static_cast<unsigned char>(text[i])) + ", offset " + std::to_string(i) + ".");
    }
    if (pad > 2) return fail("Invalid padding");
    if (n % 4 == 1) return fail("Invalid input length: " + std::to_string(n));
    const size_t rem = n % 4;
    if ((rem == 0 && pad != 0) || (rem == 2 && pad != 2) || (rem == 3 && pad != 1)) return fail("Invalid padding");
    out.reserve(n / 4 * 3 + 3);
    size_t i = 0;
    for (; i + 4 <= n; i += 4) {
        uint32_t v = 0;
        for (int k = 0; k < 4; ++k) v = (v << 6) | static_cast<uint32_t>(b64_value(static_cast<unsigned char>(text[i + static_cast<size_t>(k)])));
        out += static_cast<char>((v >> 16) & 255); out += static_cast<char>((v >> 8) & 255); out += static_cast<char>(v & 255);
    }
    if (rem == 2) {
        uint32_t a = static_cast<uint32_t>(b64_value(static_cast<unsigned char>(text[i]))), b = static_cast<uint32_t>(b64_value(static_cast<unsigned char>(text[i + 1])));
        if (b & 0xF) return fail("Invalid last symbol " + std::to_string(static_cast<unsigned char>(text[i + 1])) + ", offset " + std::to_string(i + 1) + ".");
        out += static_cast<char>((a << 2) | (b >> 4));
    } else if (rem == 3) {
        uint32_t a = static_cast<uint32_t>(b64_value(static_cast<unsigned char>(text[i]))), b = static_cast<uint32_t>(b64_value(static_cast<unsigned char>(text[i + 1])));
        uint32_t c = static_cast<uint32_t>(b64_value(static_cast<unsigned char>(text[i + 2])));
        if (c & 0x3) return fail("Invalid last symbol " + std::to_string(static_cast<unsigned char>(text[i + 2])) + ", offset " + std::to_string(i + 2) + ".");
        out += static_cast<char>((a << 2) | (b >> 4)); out += static_cast<char>(((b & 0xF) << 4) | (c >> 2));
    }
    return true;
}

// ============================================================================================================================
// JSON writing (serde_json compatible)
// ============================================================================================================================
std::string json_f32(float v) {
    if (!std::isfinite(v)) return "null";
    if (v == 0.0f) return std::signbit(v) ? "-0.0" : "0.0";
    // shortest digits that round-trip through f32
    char buf[64]; int prec = 0;
    for (; prec <= 9; ++prec) {
        std::snprintf(buf, sizeof buf, "%.*e", prec, static_cast<double>(v));
        if (std::strtof(buf, nullptr) == v) break;
    }
    std::string s = buf;     // [-]d[.ddd]e[+-]XX
    bool neg = false; size_t p = 0;
    if (s[0] == '-') { neg = true; p = 1; }
    size_t epos = s.find('e');
    std::string mant = s.substr(p, epos - p), digits;
    for (char c : mant) if (c != '.') digits += c;
    int exp10 = std::atoi(s.c_str() + epos + 1);
    while (digits.size() > 1 && digits.back() == '0') digits.pop_back();
    const int length = static_cast<int>(digits.size());
    const int kk = exp10 + 1;           // value = 0.DIGITS * 10^kk
    std::string out;
    if (kk > 0 && kk <= 16 && length <= kk) {                 // integer valued: 1234e7 -> 12340000000.0
        out = digits + std::string(static_cast<size_t>(kk - length), '0') + ".0";
    } else if (kk > 0 && kk <= 16) {                          // 1234e-2 -> 12.34
        out = digits.substr(0, static_cast<size_t>(kk)) + "." + digits.substr(static_cast<size_t>(kk));
    } else if (kk > -5 && kk <= 0) {                          // 1234e-6 -> 0.001234
        out = "0." + std::string(static_cast<size_t>(-kk), '0') + digits;
    } else {                                                  // scientific: 1.234e30, 1e-7
        out = digits.substr(0, 1);
        if (length > 1) out += "." + digits.substr(1);
        out += "e" + std::to_string(exp10);
    }
    return neg ? "-" + out : out;
}

namespace {

std::string json_str(const std::string& s) {
    std::string o = "\"";
    for (unsigned char c : s) {
        switch (c) {
            case '"': o += "\\\""; break;
            case '\\': o += "\\\\"; break;
            case '\n': o += "\\n"; break;
            case '\r': o += "\\r"; break;
            case '\t': o += "\\t"; break;
            case '\b': o += "\\b"; break;
            case '\f': o += "\\f"; break;
            default:
                if (c < 0x20) { char b[8]; std::snprintf(b, sizeof b, "\\u%04x", c); o += b; }
                else o += static_cast<char>(c);
        }
    }
    return o + "\"";
}

} // namespace

std::string snapshot_to_json(const SaveSnapshot& s) {
    const PlayerProfile& p = s.profile;
    std::string j = "{";
    j += "\"version\":" + std::to_string(s.version);
    j += ",\"mode\":" + json_str(game_mode_name(s.mode));
    j += ",\"current_airport\":" + json_str(s.current_airport);
    j += ",\"time_of_day_hours\":" + json_f32(s.time_of_day_hours);
    j += ",\"weather\":" + json_str(weather_name(s.weather));
    j += ",\"shift_period\":" + json_str(shift_name(s.shift_period));
    j += ",\"shift_movements\":" + std::to_string(s.shift_movements);
    j += ",\"profile\":{";
    j += "\"callsign\":" + json_str(p.callsign);
    j += ",\"rank\":" + json_str(p.rank);
    j += ",\"xp\":" + std::to_string(p.xp);
    j += ",\"budget\":" + std::to_string(p.budget);
    j += ",\"reputation\":" + json_f32(p.reputation);
    j += ",\"alertness\":" + json_f32(p.alertness);
    j += ",\"unlocked_airports\":[";
    bool first = true;
    for (const std::string& a : p.unlocked_airports) { if (!first) j += ","; first = false; j += json_str(a); }
    j += "],\"upgrades\":{";
    first = true;
    for (const auto& kv : p.upgrades) { if (!first) j += ","; first = false; j += json_str(upgrade_id_name(kv.first)) + ":" + std::to_string(static_cast<unsigned>(kv.second)); }
    j += "}";
    j += ",\"story_chapter\":" + std::to_string(static_cast<unsigned>(p.story_chapter));
    j += std::string(",\"story_completed\":") + (p.story_completed ? "true" : "false");
    j += ",\"total_landings\":" + std::to_string(p.total_landings);
    j += ",\"total_takeoffs\":" + std::to_string(p.total_takeoffs);
    j += ",\"total_emergencies_handled\":" + std::to_string(p.total_emergencies_handled);
    j += ",\"total_bags_rescued\":" + std::to_string(p.total_bags_rescued);
    j += std::string(",\"swearing_enabled\":") + (p.swearing_enabled ? "true" : "false");
    j += "}}";
    return j;
}

// ============================================================================================================================
// JSON reading with serde-like validation
// ============================================================================================================================
namespace {

struct Reader {
    std::string err;
    bool fail(const std::string& m) { if (err.empty()) err = m; return false; }

    const Json* field(const Json& o, const char* name) {
        const Json* f = o.get(name);
        if (!f) fail(std::string("missing field `") + name + "`");
        return f;
    }
    bool u32(const Json& o, const char* name, uint32_t& out, uint64_t maxv = 0xFFFFFFFFull) {
        const Json* f = field(o, name); if (!f) return false;
        if (f->type != Json::Type::Number) return fail(std::string("invalid type for field `") + name + "`, expected unsigned integer");
        double d = f->n;
        if (d < 0 || d != std::floor(d)) return fail(std::string("invalid value for field `") + name + "`, expected unsigned integer");
        if (d > static_cast<double>(maxv)) return fail(std::string("invalid value: integer `") + std::to_string(static_cast<unsigned long long>(d)) + "` out of range for field `" + name + "`");
        out = static_cast<uint32_t>(d); return true;
    }
    bool f32(const Json& o, const char* name, float& out) {
        const Json* f = field(o, name); if (!f) return false;
        if (f->type != Json::Type::Number) return fail(std::string("invalid type for field `") + name + "`, expected f32");
        out = static_cast<float>(f->n); return true;
    }
    bool str(const Json& o, const char* name, std::string& out) {
        const Json* f = field(o, name); if (!f) return false;
        if (f->type != Json::Type::String) return fail(std::string("invalid type for field `") + name + "`, expected a string");
        out = f->s; return true;
    }
    bool boolean(const Json& o, const char* name, bool& out, bool optional_default, bool dflt) {
        const Json* f = o.get(name);
        if (!f) { if (optional_default) { out = dflt; return true; } return fail(std::string("missing field `") + name + "`"); }
        if (f->type != Json::Type::Bool) return fail(std::string("invalid type for field `") + name + "`, expected a boolean");
        out = f->b; return true;
    }
};

} // namespace

bool snapshot_from_json(const std::string& json, SaveSnapshot& out, std::string* error) {
    Json root;
    auto fail = [&](const std::string& m) { if (error) *error = m; return false; };
    if (!JsonParser::parse(json, root)) return fail("expected value at line 1 column 1");
    if (root.type != Json::Type::Object) return fail("invalid type, expected struct SaveSnapshot");
    Reader r;
    SaveSnapshot s;
    std::string tmp;
    if (!r.u32(root, "version", s.version)) return fail(r.err);
    if (!r.str(root, "mode", tmp)) return fail(r.err);
    if (tmp == "Landing") s.mode = GameMode::Landing; else if (tmp == "Story") s.mode = GameMode::Story; else if (tmp == "Freeform") s.mode = GameMode::Freeform;
    else return fail("unknown variant `" + tmp + "`, expected one of `Landing`, `Story`, `Freeform`");
    if (!r.str(root, "current_airport", s.current_airport)) return fail(r.err);
    if (!r.f32(root, "time_of_day_hours", s.time_of_day_hours)) return fail(r.err);
    if (!r.str(root, "weather", tmp)) return fail(r.err);
    if (!weather_from_name(tmp, s.weather)) return fail("unknown variant `" + tmp + "`, expected one of `Clear`, `Cloudy`, `Rain`, `Fog`, `Snow`, `Thunderstorm`, `WindShear`");
    if (!r.str(root, "shift_period", tmp)) return fail(r.err);
    if (!shift_from_name(tmp, s.shift_period)) return fail("unknown variant `" + tmp + "`, expected one of `Morning`, `Afternoon`, `Night`");
    if (!r.u32(root, "shift_movements", s.shift_movements)) return fail(r.err);
    const Json* pj = r.field(root, "profile");
    if (!pj) return fail(r.err);
    if (pj->type != Json::Type::Object) return fail("invalid type for field `profile`, expected struct PlayerProfile");
    PlayerProfile& p = s.profile;
    p.unlocked_airports.clear();
    uint32_t chapter = 0;
    if (!r.str(*pj, "callsign", p.callsign) || !r.str(*pj, "rank", p.rank) || !r.u32(*pj, "xp", p.xp) || !r.u32(*pj, "budget", p.budget) ||
        !r.f32(*pj, "reputation", p.reputation) || !r.f32(*pj, "alertness", p.alertness)) return fail(r.err);
    const Json* ua = r.field(*pj, "unlocked_airports");
    if (!ua) return fail(r.err);
    if (ua->type != Json::Type::Array) return fail("invalid type for field `unlocked_airports`, expected a sequence");
    for (const Json& a : ua->a) {
        if (a.type != Json::Type::String) return fail("invalid type in `unlocked_airports`, expected a string");
        p.unlocked_airports.insert(a.s);
    }
    const Json* up = r.field(*pj, "upgrades");
    if (!up) return fail(r.err);
    if (up->type != Json::Type::Object) return fail("invalid type for field `upgrades`, expected a map");
    for (const auto& kv : up->o) {
        UpgradeId id;
        if (!upgrade_id_from_name(kv.first, id)) return fail("unknown variant `" + kv.first + "`, expected one of `AdvancedRadar`, `CatIiiIls`, `ExpressDeIce`, `ExtraGroundCrew`, `EspressoBar`, `HighSpeedShuttle`, `ArffRapidResponse`");
        if (kv.second.type != Json::Type::Number || kv.second.n < 0 || kv.second.n > 255 || kv.second.n != std::floor(kv.second.n)) return fail("invalid value in `upgrades`, expected u8");
        p.upgrades[id] = static_cast<uint8_t>(kv.second.n);
    }
    if (!r.u32(*pj, "story_chapter", chapter, 255)) return fail(r.err);
    p.story_chapter = static_cast<uint8_t>(chapter);
    if (!r.boolean(*pj, "story_completed", p.story_completed, false, false) ||
        !r.u32(*pj, "total_landings", p.total_landings) || !r.u32(*pj, "total_takeoffs", p.total_takeoffs) ||
        !r.u32(*pj, "total_emergencies_handled", p.total_emergencies_handled) || !r.u32(*pj, "total_bags_rescued", p.total_bags_rescued) ||
        !r.boolean(*pj, "swearing_enabled", p.swearing_enabled, true, true)) return fail(r.err);
    out = std::move(s);
    return true;
}

std::string encode_save_code(const SaveSnapshot& s) { return std::string(SAVE_CODE_PREFIX) + base64_encode(snapshot_to_json(s)); }

bool decode_save_code(const std::string& code, SaveSnapshot& out, std::string* error) {
    // Rust: code.trim() (Unicode whitespace; ASCII subset here)
    size_t b = 0, e = code.size();
    auto ws = [](char c) { return c == ' ' || c == '\t' || c == '\n' || c == '\r' || c == '\f' || c == '\v'; };
    while (b < e && ws(code[b])) ++b;
    while (e > b && ws(code[e - 1])) --e;
    const std::string trimmed = code.substr(b, e - b);
    const std::string prefix = SAVE_CODE_PREFIX;
    if (trimmed.compare(0, prefix.size(), prefix) != 0) { if (error) *error = "Invalid save code prefix (expected DFL1:)"; return false; }
    std::string bytes, err;
    if (!base64_decode(trimmed.substr(prefix.size()), bytes, &err)) { if (error) *error = "Save code decode failed: " + err; return false; }
    if (!snapshot_from_json(bytes, out, &err)) { if (error) *error = "Corrupt save data: " + err; return false; }
    return true;
}

// ---- GameState glue --------------------------------------------------------------------------------------------------------
SaveSnapshot GameState::snapshot() const {
    SaveSnapshot s;
    s.version = 1; s.mode = mode; s.current_airport = current_airport; s.time_of_day_hours = time_of_day_hours; s.weather = weather;
    s.shift_period = shift_period; s.shift_movements = shift_movements; s.profile = profile;
    return s;
}

std::string GameState::export_save_code() const { return encode_save_code(snapshot()); }

OpResult GameState::import_save_code(const std::string& code) {
    OpResult r;
    SaveSnapshot snap;
    if (!decode_save_code(code, snap, &r.error)) { r.ok = false; return r; }
    mode = snap.mode == GameMode::Landing ? GameMode::Freeform : snap.mode;
    current_airport = snap.current_airport;
    current_tower_idx = 0;
    time_of_day_hours = snap.time_of_day_hours;
    weather = snap.weather;
    shift_period = snap.shift_period;
    shift_movements = snap.shift_movements;
    profile = snap.profile;
    chat_engine.swearing_enabled = profile.swearing_enabled;
    first_tower_entry_seen = true;
    const std::string airport = current_airport;
    push_caption("Save Loaded", airport, CaptionCategory::System,
                 "Welcome back, " + profile.callsign + " (" + profile.rank + ")! Resumed at " + current_airport + ".", 6.0f);
    return r;
}

// ============================================================================================================================
// settings.cfg + paths
// ============================================================================================================================
std::string settings_to_text(const GameSettings& s) {
    char b[96];
    std::snprintf(b, sizeof b, "difficulty=%.3f\nui_scale=%.3f\n", static_cast<double>(s.difficulty), static_cast<double>(s.ui_scale));
    return b;
}

GameSettings settings_parse(const std::string& text, GameSettings s) {
    size_t pos = 0;
    while (pos <= text.size()) {
        size_t nl = text.find('\n', pos);
        std::string line = text.substr(pos, nl == std::string::npos ? std::string::npos : nl - pos);
        pos = nl == std::string::npos ? text.size() + 1 : nl + 1;
        if (!line.empty() && line.back() == '\r') line.pop_back();
        size_t eq = line.find('=');
        if (eq == std::string::npos) continue;
        auto trim = [](std::string v) {
            size_t b = 0, e = v.size();
            while (b < e && (v[b] == ' ' || v[b] == '\t')) ++b;
            while (e > b && (v[e - 1] == ' ' || v[e - 1] == '\t')) --e;
            return v.substr(b, e - b);
        };
        std::string key = trim(line.substr(0, eq)), val = trim(line.substr(eq + 1));
        if (val.empty()) continue;
        char* end = nullptr;
        float f = std::strtof(val.c_str(), &end);
        if (end == val.c_str() || *end != '\0' || !std::isfinite(f)) continue;
        if (key == "difficulty") s.difficulty = std::fmin(std::fmax(f, 0.0f), 1.0f);
        else if (key == "ui_scale") s.ui_scale = f <= 0.01f ? 0.0f : std::fmin(std::fmax(f, 0.6f), 3.0f);
    }
    return s;
}

SavePaths save_paths_for_base(const std::string& base_dir) {
    SavePaths p;
    p.dir = base_dir + "/dasFluglotsen";
    p.save_file = p.dir + "/save.dfl";
    p.settings_file = p.dir + "/settings.cfg";
    return p;
}

std::string default_save_base_dir(bool windows, const std::string& appdata_env, const std::string& home_env) {
    if (windows) return appdata_env.empty() ? std::string(".") : appdata_env;
    return home_env.empty() ? std::string(".") : home_env + "/.local/share";
}

} // namespace dfl
