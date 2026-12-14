// GameState, story, upgrades, difficulty, rank thresholds, tutorial: Rust unit tests + goldens from the real Rust code (fixtures/story.json).
#include "tests/test_main.h"
#include "tests/test_fixture.h"
#include "Dfl/state.h"
#include "Dfl/story_tutorial.h"
#include "Dfl/types.h"
using namespace dfl;

namespace {
const Database& db() {
    static Database d; static bool loaded = false;
    if (!loaded) { std::string err; if (!d.load_tables(DFL_DATA_DIR, &err)) std::printf("  load_tables: %s\n", err.c_str()); loaded = true; }
    return d;
}
GameState fresh() { GameState st; st.set_airport_catalogue(db().airport_index); return st; }
WeatherType wx(const std::string& s) { WeatherType w = WeatherType::Clear; weather_from_name(s, w); return w; }
bool near(double a, double b, double e = 1e-4) { return std::fabs(a - b) <= e; }
std::string last_active_text(const GameState& st) { return st.captions.active.empty() ? std::string() : st.captions.active.back().text; }
}

DFL_TEST(state_story_progression_to_ending) {
    GameState st = fresh();
    st.start_story_chapter(1);
    for (uint8_t ch = 1; ch <= 7; ++ch) {
        DFL_CHECK(st.profile.story_chapter == ch);
        uint32_t target = get_chapter(ch)->target_movements;
        for (uint32_t i = 0; i < target; ++i) st.record_movement(i % 2 == 0);
    }
    DFL_CHECK(st.profile.story_completed); DFL_CHECK(st.story_ending_triggered); DFL_CHECK(st.profile.unlocked_airports.size() == 28);
}

DFL_TEST(state_story_trace_matches_rust) {
    Json fx; DFL_CHECK(dfltest::load_fixture("story.json", fx)); if (fx.o.empty()) return;
    GameState st = fresh(); st.start_story_chapter(1);
    int bad = 0; size_t n = 0;
    for (const Json& t : fx.arr("trace")) {
        uint32_t i = static_cast<uint32_t>(t.num("after_movement")) - 1;
        st.record_movement(i % 2 == 0); ++n;
        bool ok = st.profile.xp == t.num("xp") && st.profile.budget == t.num("budget") && near(st.profile.reputation, t.num("rep")) && st.profile.rank == t.str("rank") &&
                  st.profile.story_chapter == t.num("story_chapter") && st.profile.story_completed == t.boolean("completed") && st.story_ending_triggered == t.boolean("ending") &&
                  st.current_airport == t.str("airport") && std::string(game_mode_name(st.mode)) == t.str("mode") && near(st.time_of_day_hours, t.num("hour")) &&
                  std::string(weather_name(st.weather)) == t.str("weather") && st.shift_movements == t.num("shift_movements") && st.profile.total_landings == t.num("landings") &&
                  st.profile.total_takeoffs == t.num("takeoffs") && st.profile.unlocked_airports.size() == t.num("unlocked") &&
                  st.captions.pending.size() == t.num("pending_captions") && st.captions.active.size() == t.num("active_captions");
        if (!ok && ++bad < 5) std::printf("  trace mismatch at movement %zu (chapter %g)\n", n, t.num("chapter"));
    }
    DFL_CHECK(n == 4 + 6 + 6 + 8 + 8 + 9 + 10); DFL_CHECK(bad == 0);
}

DFL_TEST(state_chapters_and_upgrades_match_rust_data) {
    Json fx; DFL_CHECK(dfltest::load_fixture("story.json", fx)); if (fx.o.empty()) return;
    const auto& chs = story_chapters(); const auto& want = fx.arr("chapters");
    DFL_CHECK(chs.size() == 7 && want.size() == 7);
    for (size_t i = 0; i < want.size() && i < chs.size(); ++i) {
        const StoryChapter& c = chs[i]; const Json& w = want[i];
        DFL_CHECK(c.chapter_num == w.num("n")); DFL_CHECK(w.str("title") == c.title); DFL_CHECK(w.str("airport") == c.airport_icao);
        DFL_CHECK(w.str("briefing") == c.briefing); DFL_CHECK(c.target_movements == w.num("target")); DFL_CHECK(near(c.start_hour, w.num("start_hour")));
        DFL_CHECK(w.str("weather") == weather_name(c.initial_weather)); DFL_CHECK(c.reward_budget == w.num("reward")); DFL_CHECK(w.str("completion") == c.completion_caption);
        const Json* d = w.get("disaster"); DFL_CHECK((d && d->type == Json::Type::String) == (c.scripted_disaster != nullptr)); if (c.scripted_disaster && d) DFL_CHECK(d->s == c.scripted_disaster);
        const auto& intro = w.arr("intro"); DFL_CHECK(intro.size() == c.intro_captions.size());
        for (size_t k = 0; k < intro.size() && k < c.intro_captions.size(); ++k)
            DFL_CHECK(intro[k].a[0].s == c.intro_captions[k].speaker && intro[k].a[1].s == c.intro_captions[k].badge && intro[k].a[2].s == c.intro_captions[k].text);
    }
    const auto& ups = fx.arr("upgrades"); DFL_CHECK(ups.size() == upgrade_catalogue().size() && ups.size() == 7);
    for (size_t i = 0; i < ups.size(); ++i) {
        const UpgradeDef& u = upgrade_catalogue()[i];
        DFL_CHECK(ups[i].str("id") == upgrade_id_name(u.id)); DFL_CHECK(ups[i].str("name") == u.name); DFL_CHECK(ups[i].str("desc") == u.description);
        DFL_CHECK(ups[i].num("base") == u.base_cost); DFL_CHECK(ups[i].num("max") == u.max_level);
    }
    for (const Json& c : fx.arr("costs")) {
        UpgradeId id; DFL_CHECK(upgrade_id_from_name(c.a[0].s, id));
        auto cost = upgrade_cost(id, static_cast<uint8_t>(c.a[1].n));
        DFL_CHECK(cost.has_value() == (c.a[2].type == Json::Type::Number)); if (cost && c.a[2].type == Json::Type::Number) DFL_CHECK(*cost == c.a[2].n);
    }
}

DFL_TEST(state_rank_thresholds) {
    Json fx; DFL_CHECK(dfltest::load_fixture("story.json", fx)); if (fx.o.empty()) return;
    for (const Json& r : fx.arr("ranks")) {
        if (r.a[0].type == Json::Type::String) DFL_CHECK(std::string(rank_for(0, true)) == r.a[1].s);
        else DFL_CHECK(std::string(rank_for(static_cast<uint32_t>(r.a[0].n), false)) == r.a[1].s);
    }
    DFL_CHECK(std::string(rank_for(699, false)) == "Trainee Controller"); DFL_CHECK(std::string(rank_for(700, false)) == "Certified Local Controller");
    DFL_CHECK(std::string(rank_for(1800, false)) == "Lead Approach Controller"); DFL_CHECK(std::string(rank_for(3500, false)) == "Senior Tower Supervisor");
    DFL_CHECK(std::string(rank_for(6000, false)) == "Chief Air Traffic Controller");
}

DFL_TEST(state_difficulty_gates_match_rust) {
    Json fx; DFL_CHECK(dfltest::load_fixture("story.json", fx)); if (fx.o.empty()) return;
    for (const Json& d : fx.arr("difficulty")) {
        Difficulty df; df.level = dfltest::f32(d.num("level"));
        DFL_CHECK(d.str("name") == difficulty_name(df)); DFL_CHECK(near(difficulty_traffic_mult(df), d.num("traffic")));
        DFL_CHECK(df.auto_taxi() == d.boolean("auto_taxi")); DFL_CHECK(df.crossing_clearance() == d.boolean("crossing")); DFL_CHECK(df.hold_short_required() == d.boolean("hold_short"));
        DFL_CHECK(df.ground_conflicts() == d.boolean("ground_conflicts")); DFL_CHECK(near(difficulty_impatience(df), d.num("impatience"))); DFL_CHECK(near(difficulty_penalty_mult(df), d.num("penalty")));
    }
}

DFL_TEST(state_difficulty_acceptance) {   // F-STORY-02: 0.0 Trainee, 0.44 Controller, 0.45 Senior (auto_taxi false), 0.5 hold-short, traffic(0.4)=0.89
    Difficulty d; d.level = 0.0f; DFL_CHECK(std::string(difficulty_name(d)) == "Trainee");
    d.level = 0.44f; DFL_CHECK(std::string(difficulty_name(d)) == "Controller" && d.auto_taxi());
    d.level = 0.45f; DFL_CHECK(std::string(difficulty_name(d)) == "Senior Controller" && !d.auto_taxi());
    d.level = 0.5f; DFL_CHECK(d.hold_short_required());
    d.level = 0.4f; DFL_CHECK_NEAR(difficulty_traffic_mult(d), 0.89, 1e-5); DFL_CHECK(Difficulty().level == DEFAULT_DIFFICULTY);
    d.level = 0.7f; DFL_CHECK(difficulty_wrong_readbacks(d)); d.level = 0.69f; DFL_CHECK(!difficulty_wrong_readbacks(d));
}

DFL_TEST(state_default_profile_and_sim_view) {
    PlayerProfile p;
    DFL_CHECK(p.callsign == "FLUGLOTSE-01" && p.rank == "Trainee Controller" && p.xp == 0 && p.budget == 1500 && p.reputation == 92.0f && p.alertness == 100.0f && p.swearing_enabled);
    DFL_CHECK(p.unlocked_airports == (std::set<std::string>{"ESUP", "KSAN", "EGSS", "EDDI", "LSGG"}));
    Profile sp = p.to_sim_profile(); DFL_CHECK(sp.reputation == 92.0f && sp.budget == 1500.0f && sp.xp == 0.0f);
    GameState st; DFL_CHECK(st.current_airport == "KSFO" && st.time_of_day_hours == 17.25f && st.shift_duration_s == 240.0f && st.atis_letter == 'A' && st.altimeter_inhg == 29.98f && st.mode == GameMode::Landing);
}

DFL_TEST(state_buy_upgrade_matches_rust) {
    Json fx; DFL_CHECK(dfltest::load_fixture("story.json", fx)); if (fx.o.empty()) return;
    GameState st = fresh(); st.profile.budget = 2000;
    for (const Json& b : fx.arr("buy")) {
        UpgradeId id; DFL_CHECK(upgrade_id_from_name(b.str("id"), id));
        UpgradeResult r = st.buy_upgrade(id);
        const Json* res = b.get("result");
        if (const Json* ok = res->get("ok")) DFL_CHECK(r.ok && r.level == ok->n); else DFL_CHECK(!r.ok && r.error == res->str("err"));
        DFL_CHECK(st.profile.budget == b.num("budget"));
        const Json* cap = b.get("caption"); if (cap && cap->type == Json::Type::String) DFL_CHECK(last_active_text(st) == cap->s);
    }
}

DFL_TEST(state_transfers_match_rust) {
    Json fx; DFL_CHECK(dfltest::load_fixture("story.json", fx)); if (fx.o.empty()) return;
    for (const Json& t : fx.arr("transfers")) {
        GameState st = fresh(); const std::string icao = t.str("icao");
        AirportDef ap; const AirportDef* pap = nullptr; std::string err;
        if (Database::load_airport(DFL_DATA_DIR, icao, ap, &err)) pap = &ap;
        if (!t.get("mode")) { OpResult r = st.unlock_or_transfer_airport(icao, pap); DFL_CHECK(!r.ok && r.error == t.get("result")->str("err")); continue; }
        const std::string m = t.str("mode");
        st.mode = m == "Freeform" ? GameMode::Freeform : m == "Story" ? GameMode::Story : GameMode::Landing;
        st.profile.budget = static_cast<uint32_t>(t.num("budget")); st.shift_movements = 5; st.shift_elapsed_s = 77;
        OpResult r = st.unlock_or_transfer_airport(icao, pap);
        const Json* res = t.get("result");
        if (res->type == Json::Type::String) DFL_CHECK(r.ok); else DFL_CHECK(!r.ok && r.error == res->str("err"));
        DFL_CHECK(st.profile.budget == t.num("after_budget")); DFL_CHECK(st.current_airport == t.str("airport")); DFL_CHECK(st.shift_movements == t.num("shift_movements"));
        DFL_CHECK(st.profile.unlocked_airports.count(icao) == (t.boolean("unlocked") ? 1u : 0u));
        const Json* cap = t.get("caption");
        if (cap && cap->type == Json::Type::Array) { DFL_CHECK(!st.captions.active.empty()); const auto& c = st.captions.active.back(); DFL_CHECK(c.speaker == cap->a[0].s && c.badge == cap->a[1].s && c.text == cap->a[2].s && near(c.total_s, cap->a[3].n)); }
    }
}

DFL_TEST(state_freeform_and_story_start_match_rust) {
    Json fx; DFL_CHECK(dfltest::load_fixture("story.json", fx)); if (fx.o.empty()) return;
    for (const Json& f : fx.arr("freeform")) {
        GameState st = fresh(); std::optional<float> h; std::optional<WeatherType> w;
        if (f.get("hour")->type == Json::Type::Number) h = dfltest::f32(f.num("hour"));
        st.start_freeform(f.str("icao"), h, w);
        const Json* sj = f.get("state");
        DFL_CHECK(near(st.time_of_day_hours, sj->num("time_of_day_hours"))); DFL_CHECK(sj->str("current_airport") == st.current_airport); DFL_CHECK(std::string(game_mode_name(st.mode)) == sj->str("mode"));
        const Json* cap = f.get("caption"); DFL_CHECK(cap && cap->a[2].s == last_active_text(st)); DFL_CHECK(st.captions.active.back().total_s == dfltest::f32(cap->a[3].n));
    }
    for (const Json& s : fx.arr("starts")) {
        GameState st = fresh(); st.start_story_chapter(static_cast<uint8_t>(s.num("asked")));
        const Json* sj = s.get("state");
        DFL_CHECK(sj->str("current_airport") == st.current_airport); DFL_CHECK(near(st.time_of_day_hours, sj->num("time_of_day_hours"))); DFL_CHECK(sj->str("weather") == weather_name(st.weather));
        DFL_CHECK(sj->num("story_chapter_state") == st.profile.story_chapter);
        const Json* c = s.get("captions");
        DFL_CHECK(c->arr("active").size() == st.captions.active.size()); DFL_CHECK(c->arr("pending").size() == st.captions.pending.size());
        for (size_t i = 0; i < st.captions.pending.size() && i < c->arr("pending").size(); ++i) {
            const Json& pj = c->arr("pending")[i]; DFL_CHECK(pj.a[2].s == st.captions.pending[i].text); DFL_CHECK(near(pj.a[3].n, st.captions.pending[i].duration_s));
        }
        if (!st.captions.active.empty()) DFL_CHECK(c->arr("active")[0].a[2].s == st.captions.active[0].text && near(c->arr("active")[0].a[3].n, st.captions.active[0].total_s));
    }
}

DFL_TEST(state_atis_clock_and_log_match_rust) {
    Json fx; DFL_CHECK(dfltest::load_fixture("story.json", fx)); if (fx.o.empty()) return;
    GameState st;
    for (const Json& a : fx.arr("atis")) { st.weather = wx(a.a[0].s); st.advance_atis(); DFL_CHECK(std::string(1, st.atis_letter) == a.a[1].s); DFL_CHECK(st.altimeter_inhg == dfltest::f32(a.a[2].n)); }
    GameState w; w.atis_letter = 'Y'; const auto& wrap = fx.arr("atis_wrap");
    for (const Json& l : wrap) { w.advance_atis(); DFL_CHECK(std::string(1, w.atis_letter) == l.s); }
    for (const Json& l : fx.arr("logs")) { GameState g; g.time_of_day_hours = dfltest::f32(l.a[0].n); g.log_event(LogKind::Info, "UAL1", "x"); DFL_CHECK(g.log[0].clock == l.a[1].s); }
    GameState g; for (int i = 0; i < 650; ++i) g.log_event(LogKind::Score, "", "entry " + std::to_string(i));
    const Json* lc = fx.get("log_cap"); DFL_CHECK(g.log.size() == lc->num("len")); DFL_CHECK(g.log[0].text == lc->str("first"));
}

DFL_TEST(state_swearing_toggle_and_brief) {
    GameState st; DFL_CHECK(st.toggle_swearing() == false); DFL_CHECK(!st.profile.swearing_enabled && !st.chat_engine.swearing_enabled); DFL_CHECK(last_active_text(st).find("OFF") != std::string::npos);
    DFL_CHECK(st.toggle_swearing() == true && st.chat_engine.swearing_enabled);
    st.stats.go_arounds = 4; st.brief_player("KSFO"); DFL_CHECK(st.log.size() == 3 && st.stats.go_arounds == 0 && st.log[0].text.find("Shift started at KSFO") == 0);
}

DFL_TEST(tutorial_steps_and_flow) {
    const auto& s = tutorial_steps(); DFL_CHECK(s.size() == 15); DFL_CHECK(std::string(s[0].title) == "Welcome to the tower" && std::string(s[14].title) == "You have the tower");
    DFL_CHECK(s[4].wait_computer_open && std::string(s[4].title) == "Open the ATC computer");
    int waits = 0; for (const auto& st : s) waits += st.wait_computer_open; DFL_CHECK(waits == 1);
    Tutorial t; t.start(); DFL_CHECK(t.active && t.step == 0);                               // (1) start -> step 1
    for (int i = 0; i < 4; ++i) t.next();
    DFL_CHECK(t.step == 4 && t.waiting_for_computer(false)); t.update(false); DFL_CHECK(t.step == 4);
    t.update(true); DFL_CHECK(t.step == 5);                                                  // (2) opening the computer on step 5 -> step 6
    t.prev(); DFL_CHECK(t.step == 3);                                                        // going back skips the wait step
    t.skip(); DFL_CHECK(!t.active);                                                          // (3) skip
    Tutorial u; u.start(); for (int i = 0; i < 15; ++i) { if (u.step == 4) u.update(true); else u.next(); } DFL_CHECK(!u.active);
}
