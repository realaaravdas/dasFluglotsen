// DFL1 save codes: decode codes written by the real Rust game, re-encode with identical JSON semantics, error handling,
// settings.cfg and disk paths (F-STORY-04, §A3).
#include "tests/test_main.h"
#include "tests/test_fixture.h"
#include "Dfl/save.h"
using namespace dfl;

namespace {
bool near(double a, double b, double e = 1e-4) { return std::fabs(a - b) <= e; }

// Order-insensitive structural comparison (sets/maps are unordered in Rust's output)
bool json_equal(const Json& a, const Json& b, bool sort_arrays) {
    if (a.type != b.type) return false;
    switch (a.type) {
        case Json::Type::Null: return true;
        case Json::Type::Bool: return a.b == b.b;
        case Json::Type::Number: return a.n == b.n;
        case Json::Type::String: return a.s == b.s;
        case Json::Type::Array: {
            if (a.a.size() != b.a.size()) return false;
            if (sort_arrays) {   // arrays of strings only (unlocked_airports)
                std::vector<std::string> x, y; for (auto& e : a.a) x.push_back(e.s); for (auto& e : b.a) y.push_back(e.s);
                std::sort(x.begin(), x.end()); std::sort(y.begin(), y.end()); return x == y;
            }
            for (size_t i = 0; i < a.a.size(); ++i) if (!json_equal(a.a[i], b.a[i], sort_arrays)) return false;
            return true;
        }
        case Json::Type::Object: {
            if (a.o.size() != b.o.size()) return false;
            for (const auto& kv : a.o) { const Json* o = b.get(kv.first); if (!o || !json_equal(kv.second, *o, sort_arrays)) return false; }
            return true;
        }
    }
    return false;
}
}

DFL_TEST(save_base64_roundtrip_and_errors) {
    for (const char* s : {"", "f", "fo", "foo", "foob", "fooba", "foobar"}) { std::string enc = base64_encode(s), dec; DFL_CHECK(base64_decode(enc, dec) && dec == s); }
    DFL_CHECK(base64_encode("foobar") == "Zm9vYmFy"); DFL_CHECK(base64_encode("fo") == "Zm8="); DFL_CHECK(base64_encode("f") == "Zg==");
    std::string all; for (int i = 0; i < 256; ++i) all += static_cast<char>(i);
    std::string dec; DFL_CHECK(base64_decode(base64_encode(all), dec) && dec == all);
    std::string err; DFL_CHECK(!base64_decode("!!!notbase64***", dec, &err) && err == "Invalid symbol 33, offset 0.");
    DFL_CHECK(!base64_decode("Zm9", dec)); DFL_CHECK(!base64_decode("Zm9vY", dec)); DFL_CHECK(!base64_decode("Zh==", dec));
}

DFL_TEST(save_json_f32_matches_serde_formatting) {
    DFL_CHECK(json_f32(92.0f) == "92.0"); DFL_CHECK(json_f32(17.25f) == "17.25"); DFL_CHECK(json_f32(0.1f) == "0.1"); DFL_CHECK(json_f32(0.0f) == "0.0");
    DFL_CHECK(json_f32(87.3333f) == "87.3333"); DFL_CHECK(json_f32(16.123457f) == "16.123457"); DFL_CHECK(json_f32(100.0f) == "100.0"); DFL_CHECK(json_f32(23.99f) == "23.99");
    DFL_CHECK(json_f32(1e-7f) == "1e-7"); DFL_CHECK(json_f32(0.00001f) == "0.00001"); DFL_CHECK(json_f32(1.5e20f) == "1.5e20"); DFL_CHECK(json_f32(-3.5f) == "-3.5");
    DFL_CHECK(json_f32(12340000.0f) == "12340000.0");
}

DFL_TEST(save_fixture_codes_decode_to_rust_state) {
    Json fx; DFL_CHECK(dfltest::load_fixture("save_codes.json", fx)); if (fx.o.empty()) return;
    DFL_CHECK(fx.arr("cases").size() >= 9);
    for (const Json& c : fx.arr("cases")) {
        const std::string name = c.str("name");
        GameState st; st.set_airport_catalogue({});
        OpResult r = st.import_save_code(c.str("code"));
        if (!r.ok) { std::printf("  [%s] import failed: %s\n", name.c_str(), r.error.c_str()); DFL_CHECK(r.ok); continue; }
        const Json* im = c.get("imported"); const Json* pj = im->get("profile");
        DFL_CHECK(std::string(game_mode_name(st.mode)) == im->str("mode")); DFL_CHECK(st.current_airport == im->str("current_airport"));
        DFL_CHECK(st.time_of_day_hours == dfltest::f32(im->num("time_of_day_hours"))); DFL_CHECK(std::string(weather_name(st.weather)) == im->str("weather"));
        DFL_CHECK(std::string(shift_name(st.shift_period)) == im->str("shift_period")); DFL_CHECK(st.shift_movements == im->num("shift_movements"));
        DFL_CHECK(st.first_tower_entry_seen == im->boolean("first_tower_entry_seen")); DFL_CHECK(st.chat_engine.swearing_enabled == im->boolean("swearing_engine"));
        const PlayerProfile& p = st.profile;
        DFL_CHECK(p.callsign == pj->str("callsign")); DFL_CHECK(p.rank == pj->str("rank")); DFL_CHECK(p.xp == pj->num("xp")); DFL_CHECK(p.budget == pj->num("budget"));
        DFL_CHECK(p.reputation == dfltest::f32(pj->num("reputation"))); DFL_CHECK(p.alertness == dfltest::f32(pj->num("alertness")));
        DFL_CHECK(p.story_chapter == pj->num("story_chapter")); DFL_CHECK(p.story_completed == pj->boolean("story_completed"));
        DFL_CHECK(p.total_landings == pj->num("total_landings") && p.total_takeoffs == pj->num("total_takeoffs") && p.total_emergencies_handled == pj->num("total_emergencies_handled") && p.total_bags_rescued == pj->num("total_bags_rescued"));
        DFL_CHECK(p.swearing_enabled == pj->boolean("swearing_enabled"));
        std::set<std::string> want_un; for (const Json& u : pj->arr("unlocked")) want_un.insert(u.s); DFL_CHECK(p.unlocked_airports == want_un);
        DFL_CHECK(p.upgrades.size() == pj->arr("upgrades").size());
        for (const Json& u : pj->arr("upgrades")) { UpgradeId id; DFL_CHECK(upgrade_id_from_name(u.a[0].s, id)); DFL_CHECK(p.upgrade_level(id) == u.a[1].n); }
        // welcome caption
        const Json* w = c.get("welcome"); DFL_CHECK(w && !st.captions.active.empty());
        if (w && !st.captions.active.empty()) { const auto& cap = st.captions.active.back(); DFL_CHECK(cap.speaker == w->str("speaker") && cap.badge == w->str("badge") && cap.text == w->str("text") && near(cap.total_s, w->num("total_s"))); }
    }
}

DFL_TEST(save_reencode_has_identical_json_semantics) {
    Json fx; DFL_CHECK(dfltest::load_fixture("save_codes.json", fx)); if (fx.o.empty()) return;
    int checked = 0;
    for (const Json& c : fx.arr("cases")) {
        const std::string rust_json = c.str("json");
        if (rust_json.empty() || c.boolean("legacy")) continue;      // legacy codes lack swearing_enabled: re-encode adds it
        SaveSnapshot snap; std::string err;
        DFL_CHECK(decode_save_code(c.str("code"), snap, &err));
        const std::string mine = snapshot_to_json(snap);
        Json a, b; DFL_CHECK(JsonParser::parse(rust_json, a)); DFL_CHECK(JsonParser::parse(mine, b));
        bool same = json_equal(a, b, false);
        if (!same) {   // allow only set/map ordering differences
            const Json* pa = a.get("profile"); const Json* pb = b.get("profile");
            Json a2 = a, b2 = b;
            auto fix = [](Json& root) { for (auto& kv : root.o) if (kv.first == "profile") for (auto& pk : kv.second.o) if (pk.first == "unlocked_airports") { std::vector<std::string> v; for (auto& e : pk.second.a) v.push_back(e.s); std::sort(v.begin(), v.end()); for (size_t i = 0; i < v.size(); ++i) pk.second.a[i].s = v[i]; } };
            (void)pa; (void)pb; fix(a2); fix(b2);
            // object key order for "upgrades" is irrelevant to json_equal (lookup by key)
            same = json_equal(a2, b2, false);
        }
        if (!same) std::printf("  [%s]\n    rust %s\n    mine %s\n", c.str("name").c_str(), rust_json.c_str(), mine.c_str());
        DFL_CHECK(same);
        // our own output round-trips bit for bit
        SaveSnapshot again; DFL_CHECK(decode_save_code(encode_save_code(snap), again, &err)); DFL_CHECK(snapshot_to_json(again) == mine);
        ++checked;
    }
    DFL_CHECK(checked >= 6);
}

DFL_TEST(save_byte_identical_when_sets_have_one_element) {
    // the Rust serializer writes HashSet/HashMap in hash order; with one element there is no ordering, so bytes must match exactly
    Json fx; DFL_CHECK(dfltest::load_fixture("save_codes.json", fx)); if (fx.o.empty()) return;
    for (const Json& c : fx.arr("cases")) {
        if (c.str("name") != "legacy_no_swearing_field") continue;
        SaveSnapshot snap; DFL_CHECK(decode_save_code(c.str("code"), snap));
        std::string want = c.str("json");
        const std::string cut = ",\"total_bags_rescued\":0}}";
        DFL_CHECK(want.size() > cut.size() && want.compare(want.size() - cut.size(), cut.size(), cut) == 0);
        want.insert(want.size() - 2, ",\"swearing_enabled\":true");      // Rust adds the defaulted field on re-export
        DFL_CHECK(snapshot_to_json(snap) == want);
    }
}

DFL_TEST(save_rust_unit_test_roundtrip) {   // src/state/mod.rs::save_code_roundtrip
    GameState st; st.start_freeform("VHHX", 20.25f, WeatherType::Rain); st.profile.budget = 4321; st.profile.xp = 999;
    std::string code = st.export_save_code(); DFL_CHECK(code.rfind("DFL1:", 0) == 0);
    GameState loaded; DFL_CHECK(loaded.import_save_code(code).ok);
    DFL_CHECK(loaded.current_airport == "VHHX" && loaded.profile.budget == 4321 && loaded.profile.xp == 999 && loaded.weather == WeatherType::Rain && loaded.mode == GameMode::Freeform);
    DFL_CHECK(loaded.first_tower_entry_seen);
}

DFL_TEST(save_bad_codes_fail_like_rust_and_leave_state_untouched) {
    Json fx; DFL_CHECK(dfltest::load_fixture("save_codes.json", fx)); if (fx.o.empty()) return;
    for (const Json& b : fx.arr("bad")) {
        GameState st; OpResult r = st.import_save_code(b.str("code"));
        DFL_CHECK(!r.ok);
        const std::string want = b.str("error");
        // prefix/base64 errors match byte for byte; serde parse errors only up to the "Corrupt save data: " category + first words
        if (want.rfind("Corrupt save data", 0) == 0) { DFL_CHECK(r.error.rfind("Corrupt save data: ", 0) == 0); }
        else DFL_CHECK(r.error == want);
        if (b.str("name") == "missing_fields" || b.str("name") == "bad_enum") DFL_CHECK(r.error.find(b.str("name") == "bad_enum" ? "unknown variant `Nope`" : "missing field") != std::string::npos);
        DFL_CHECK(st.current_airport == "KSFO" && st.mode == GameMode::Landing && !st.first_tower_entry_seen && st.captions.active.empty());
    }
}

DFL_TEST(save_landing_mode_loads_as_freeform_and_resets_tower) {
    GameState a; a.current_tower_idx = 3; std::string code = a.export_save_code();    // default state is Landing mode
    GameState b; b.current_tower_idx = 2; DFL_CHECK(b.import_save_code(code).ok); DFL_CHECK(b.mode == GameMode::Freeform && b.current_tower_idx == 0);
}

DFL_TEST(save_settings_cfg) {
    GameSettings s; s.difficulty = 0.4f; s.ui_scale = 0.0f; DFL_CHECK(settings_to_text(s) == "difficulty=0.400\nui_scale=0.000\n");
    GameSettings p = settings_parse("difficulty=0.75\nui_scale=1.5\n"); DFL_CHECK(near(p.difficulty, 0.75) && near(p.ui_scale, 1.5));
    p = settings_parse("difficulty = 2\nui_scale=0.005\n"); DFL_CHECK(p.difficulty == 1.0f && p.ui_scale == 0.0f);
    p = settings_parse("ui_scale=9\ndifficulty=-1\n"); DFL_CHECK(p.ui_scale == 3.0f && p.difficulty == 0.0f);
    p = settings_parse("ui_scale=0.1\n"); DFL_CHECK(p.ui_scale == 0.6f);
    p = settings_parse("junk\ndifficulty=abc\nfoo=1\nui_scale=\r\n"); DFL_CHECK(p.difficulty == DEFAULT_DIFFICULTY && p.ui_scale == 0.0f);
    p = settings_parse(settings_to_text(s)); DFL_CHECK(near(p.difficulty, 0.4));
}

DFL_TEST(save_paths) {
    DFL_CHECK(default_save_base_dir(true, "C:/Users/x/AppData/Roaming", "") == "C:/Users/x/AppData/Roaming");
    DFL_CHECK(default_save_base_dir(true, "", "/home/x") == "."); DFL_CHECK(default_save_base_dir(false, "", "/home/x") == "/home/x/.local/share"); DFL_CHECK(default_save_base_dir(false, "", "") == ".");
    SavePaths p = save_paths_for_base("/home/x/.local/share"); DFL_CHECK(p.save_file == "/home/x/.local/share/dasFluglotsen/save.dfl" && p.settings_file == "/home/x/.local/share/dasFluglotsen/settings.cfg" && p.dir == "/home/x/.local/share/dasFluglotsen");
}

DFL_TEST(save_autosave_every_10s_only_in_shift) {
    AutosaveTimer t; int fired = 0;
    for (int i = 0; i < 101; ++i) fired += t.tick(0.1f, GameMode::Freeform);   // 10.1 s -> one autosave (acceptance: after 10.1 s of play)
    DFL_CHECK(fired == 1);
    AutosaveTimer m; for (int i = 0; i < 1000; ++i) DFL_CHECK(!m.tick(0.1f, GameMode::Landing));
}
