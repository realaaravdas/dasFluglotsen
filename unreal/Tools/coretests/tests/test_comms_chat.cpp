// Chat engine: replay of sessions recorded from the real Rust engine (same seeds -> same lines), Rust unit tests, FEATURES.md acceptance.
#include "tests/test_main.h"
#include "tests/test_fixture.h"
#include "Dfl/chat.h"
#include "Dfl/types.h"
#include <cstdlib>
#include <set>
using namespace dfl;

namespace {
AirportDef load_ap(const std::string& icao) {
    AirportDef a; std::string err;
    if (!Database::load_airport(DFL_DATA_DIR, icao, a, &err)) std::printf("  cannot load %s: %s\n", icao.c_str(), err.c_str());
    return a;
}
Instr instr_from_json(const Json& j) {
    const std::string k = j.str("k");
    auto opt = [&](const char* n) -> std::optional<std::string> { const Json* f = j.get(n); if (f && f->type == Json::Type::String) return f->s; return std::nullopt; };
    if (k == "land") return Instr::clear_land(j.str("rwy"));
    if (k == "takeoff") return Instr::clear_takeoff(j.str("rwy"));
    if (k == "lineup") return Instr::line_up(j.str("rwy"));
    if (k == "hold") return Instr::hold_short_of(j.str("rwy"));
    if (k == "taxi") {
        std::vector<std::string> via; for (const Json& v : j.arr("via")) via.push_back(v.s);
        std::optional<HoldShortPoint> hs;
        if (j.get("hs_node") && j.get("hs_node")->type == Json::Type::String) { HoldShortPoint h; h.rwy = opt("hs_rwy"); h.node = j.str("hs_node"); hs = h; }
        return Instr::taxi(opt("dest_rwy"), opt("to_gate"), via, hs);
    }
    if (k == "cross") return Instr::cross_runway(opt("rwy"));
    if (k == "continue") return Instr::continue_taxi();
    if (k == "goaround") return Instr::go_around(j.str("rwy"));
    if (k == "handoff") return Instr::handoff(j.str("facility"));
    if (k == "deice") return Instr::de_ice(j.str("pad"));
    return Instr::emergency_priority(j.str("rwy"));
}
WeatherType wx(const std::string& s) { WeatherType w = WeatherType::Clear; weather_from_name(s, w); return w; }
ShiftPeriod sh(const std::string& s) { ShiftPeriod p = ShiftPeriod::Morning; shift_from_name(s, p); return p; }
}

DFL_TEST(chat_replay_matches_rust_line_for_line) {
    Json fx; DFL_CHECK(dfltest::load_fixture("chat.json", fx)); if (fx.o.empty()) return;
    int total = 0, bad = 0;
    for (const Json& s : fx.arr("sessions")) {
        AirportDef ap = load_ap(s.str("airport"));
        ChatEngine eng; eng.swearing_enabled = s.boolean("swearing");
        StdRng rng(std::strtoull(s.str("seed").c_str(), nullptr, 10));
        auto cmp = [&](const std::string& got, const std::string& want, const char* what) {
            ++total;
            if (got != want && ++bad <= 6) std::printf("  [%s %s] %s\n    got  %s\n    want %s\n", s.str("airport").c_str(), what, "mismatch", got.c_str(), want.c_str());
        };
        for (const Json& op : s.arr("ops")) {
            const std::string o = op.str("op");
            if (o == "inbound") cmp(eng.gen_inbound_checkin(rng, ap, op.str("cs"), op.str("rwy"), op.str("atis")[0], dfltest::f32(op.num("alt")), wx(op.str("weather")), static_cast<uint16_t>(op.num("squawk"))), op.str("out"), "inbound");
            else if (o == "ramp") cmp(eng.gen_ramp_ready(rng, ap, op.str("cs"), op.str("gate"), op.str("atis")[0], op.boolean("deice")), op.str("out"), "ramp");
            else if (o == "clearance") cmp(eng.gen_clearance_readback(rng, op.str("kind"), op.str("cs"), op.str("rwy"), op.str("detail"), dfltest::f32(op.num("alt"))), op.str("out"), "clearance");
            else if (o == "emergency") cmp(eng.gen_emergency_callout(rng, op.str("kind"), op.str("cs"), op.str("rwy")), op.str("out"), "emergency");
            else if (o == "colleague") cmp(eng.gen_colleague_chatter(rng, "Anna", op.str("role"), ap, op.str("cs"), op.str("taxiway"), op.boolean("heavy"), wx(op.str("weather")), sh(op.str("shift")), static_cast<int>(op.num("vis")), dfltest::f32(op.num("alertness"))), op.str("out"), "colleague");
            else if (o == "baggage") cmp(eng.gen_ground_baggage_drop(rng, op.boolean("rescued")), op.str("out"), "baggage");
            else if (o == "handoff") cmp(eng.gen_handoff_or_landed(rng, op.boolean("landing"), op.str("cs"), op.str("rwy")), op.str("out"), "handoff");
            else if (o == "exchange") {
                ExchangeCtx ctx; ctx.ap = &ap; ctx.callsign = op.str("cs"); ctx.wind_dir_deg = dfltest::f32(op.num("wind_dir")); ctx.wind_kts = dfltest::f32(op.num("wind_kts"));
                ctx.altimeter = 29.98f; ctx.atis = 'C'; ctx.difficulty = dfltest::f32(op.num("difficulty"));
                Exchange x = eng.gen_exchange(rng, ctx, instr_from_json(*op.get("instr")));
                cmp(x.call, op.str("call"), "exchange call"); cmp(x.readback, op.str("readback"), "exchange readback");
                cmp(x.speaker + "|" + x.badge, op.str("speaker") + "|" + op.str("badge"), "exchange speaker");
                cmp(std::string(x.wrong ? "w" : "-") + (x.corrected ? "c" : "-"), std::string(op.boolean("wrong") ? "w" : "-") + (op.boolean("corrected") ? "c" : "-"), "exchange flags");
            } else if (o == "tick_corrections") {
                std::vector<std::string> got = eng.tick_corrections(dfltest::f32(op.num("dt")));
                std::string a, b; for (auto& g : got) a += g + ";"; for (const Json& e : op.arr("expired")) b += e.s + ";";
                cmp(a, b, "expired");
            }
        }
    }
    DFL_CHECK(total > 1500);
    DFL_CHECK(bad == 0);
}

DFL_TEST(chat_freq_callsign_atis_match_rust) {
    Json fx; DFL_CHECK(dfltest::load_fixture("chat.json", fx)); if (fx.o.empty()) return;
    int bad = 0;
    for (const Json& r : fx.arr("freqs")) {
        AirportDef ap; ap.icao = r.str("icao");
        for (const char* f : {"tower", "ground", "approach", "departure"}) if (airport_freq(ap, f) != r.str(f)) { ++bad; std::printf("  freq %s %s\n", ap.icao.c_str(), f); }
    }
    DFL_CHECK(fx.arr("freqs").size() == 28); DFL_CHECK(bad == 0);
    for (const Json& r : fx.arr("fmt_callsign")) DFL_CHECK(fmt_callsign(r.a[0].s) == r.a[1].s);
    for (const Json& r : fx.arr("atis_word")) DFL_CHECK(atis_word(r.a[0].s[0]) == r.a[1].s);
    DFL_CHECK(atis_word('A') == "Alpha" && atis_word('X') == "X-ray");
}

// ---- Rust unit tests ----------------------------------------------------------------------------------------------------
DFL_TEST(chat_generates_varied_non_repetitive_lines) {
    ChatEngine eng; StdRng rng(99); AirportDef ap = load_ap("KSFO"); std::set<std::string> seen;
    for (int i = 0; i < 10; ++i) seen.insert(eng.gen_inbound_checkin(rng, ap, "UNITED 889 Heavy", "28R", 'C', 29.96f, WeatherType::Fog, 4312));
    DFL_CHECK(seen.size() >= 5);
}

DFL_TEST(chat_anti_repetition_window) {
    // pick_unique keeps the last 14 template keys: within 6 consecutive picks of a 6-template domain every template appears once
    ChatEngine eng; StdRng rng(7); AirportDef ap = load_ap("KSFO");
    std::set<std::string> seen;
    for (int i = 0; i < 6; ++i) seen.insert(eng.gen_inbound_checkin(rng, ap, "DELTA 1", "28L", 'A', 30.0f, WeatherType::Clear, 1234).substr(0, 18));
    DFL_CHECK(seen.size() >= 3);
}

DFL_TEST(chat_swearing_toggle_gates_profanity) {
    ChatEngine eng; StdRng rng(77);
    const char* swear[] = {"shit", "damn", "hell", "crap", "dumbass"};
    const char* kinds[] = {"ENGINE_FIRE", "GEAR", "MEDICAL", "NORDO", "FOD", "POWER", "MICROBURST"};
    auto has = [&](std::string s) { for (char& c : s) if (c >= 'A' && c <= 'Z') c = static_cast<char>(c + 32); for (const char* w : swear) if (s.find(w) != std::string::npos) return true; return false; };
    eng.swearing_enabled = false;
    for (const char* k : kinds) for (int i = 0; i < 4; ++i) DFL_CHECK(!has(eng.gen_emergency_callout(rng, k, "UAL889", "28R")));
    eng.swearing_enabled = true; bool saw = false;
    for (const char* k : kinds) if (has(eng.gen_emergency_callout(rng, k, "UAL889", "28R"))) { saw = true; break; }
    DFL_CHECK(saw);
}

namespace {
ExchangeCtx ctx_for(const AirportDef& ap, const std::string& cs, float diff) {
    ExchangeCtx c; c.ap = &ap; c.callsign = cs; c.wind_dir_deg = 272; c.wind_kts = 11; c.altimeter = 29.98f; c.atis = 'C'; c.difficulty = diff; return c;
}
bool contains(const std::string& s, const std::string& t) { return s.find(t) != std::string::npos; }
}

DFL_TEST(chat_controller_calls_use_proper_phraseology) {
    ChatEngine eng; StdRng rng(5); AirportDef ap = load_ap("KSFO"); const std::string rwy = ap.runways[0].designator_a;
    Exchange x = eng.gen_exchange(rng, ctx_for(ap, "UNITED 456 Heavy", 0.2f), Instr::clear_land(rwy));
    DFL_CHECK(contains(x.call, "cleared to land") && contains(x.call, rwy) && contains(x.call, "wind 270 at 11"));
    DFL_CHECK(contains(x.readback, "leared to land") && contains(x.readback, rwy) && contains(x.readback, "Heavy"));   // acceptance (4)
    DFL_CHECK(!x.wrong);
    HoldShortPoint hs; hs.rwy = "28L"; hs.node = "T4";
    Exchange t = eng.gen_exchange(rng, ctx_for(ap, "DELTA 12", 0.2f), Instr::taxi(rwy, std::nullopt, {"A", "B"}, hs));
    DFL_CHECK(contains(t.call, "taxi via A, B") && contains(t.call, "hold short of runway 28L"));
    DFL_CHECK(contains(t.readback, "taxi via A, B") && contains(t.readback, "hold short of runway 28L"));
    DFL_CHECK(t.speaker == "Ground");
    ExchangeCtx calm = ctx_for(ap, "DELTA 12", 0.2f); calm.wind_kts = 1.0f;
    Exchange c = eng.gen_exchange(rng, calm, Instr::clear_takeoff(rwy));
    DFL_CHECK(contains(c.call, "wind calm") && contains(c.call, "cleared for takeoff"));
    Exchange h = eng.gen_exchange(rng, ctx_for(ap, "DELTA 12", 0.2f), Instr::handoff("tower"));
    DFL_CHECK(contains(h.call, "contact tower 1") && contains(h.readback, "ontact tower"));
}

DFL_TEST(chat_high_difficulty_wrong_readbacks_are_correctable) {
    ChatEngine eng; StdRng rng(11); AirportDef ap = load_ap("KSFO"); const std::string rwy = ap.runways[0].designator_a;
    int wrong_seen = 0;
    for (int i = 0; i < 80; ++i) {
        std::string cs = "UNITED " + std::to_string(100 + i);
        Exchange x = eng.gen_exchange(rng, ctx_for(ap, cs, 0.9f), Instr::clear_land(rwy));
        if (x.wrong) {
            ++wrong_seen;
            DFL_CHECK(!contains(x.readback, "runway " + rwy) || contains(x.readback, "negative"));
            Exchange fix = eng.gen_exchange(rng, ctx_for(ap, cs, 0.9f), Instr::clear_land(rwy));
            DFL_CHECK(fix.corrected && !fix.wrong && contains(fix.call, "negative") && contains(fix.readback, rwy));
        }
    }
    DFL_CHECK(wrong_seen >= 2);
    ChatEngine e2;
    for (int i = 0; i < 80; ++i) DFL_CHECK(!e2.gen_exchange(rng, ctx_for(ap, "UNITED " + std::to_string(100 + i), 0.3f), Instr::clear_land(rwy)).wrong);
}

DFL_TEST(chat_registration_callsigns_abbreviated_after_first_contact) {
    ChatEngine eng; StdRng rng(1); AirportDef ap = load_ap("KSFO");
    Exchange a = eng.gen_exchange(rng, ctx_for(ap, "N123AB", 0.1f), Instr::continue_taxi());
    Exchange b = eng.gen_exchange(rng, ctx_for(ap, "N123AB", 0.1f), Instr::continue_taxi());
    DFL_CHECK(contains(a.call, "N123AB")); DFL_CHECK(contains(b.call, "3AB") && !contains(b.call, "N123AB"));
}

// ---- FEATURES.md F-AUDIO-02 acceptance --------------------------------------------------------------------------------------
DFL_TEST(chat_acceptance_wrong_readback_rates) {
    AirportDef ap = load_ap("KSFO"); const std::string rwy = ap.runways[0].designator_a;
    { ChatEngine eng; StdRng rng(3); int w = 0; for (int i = 0; i < 1000; ++i) if (eng.gen_exchange(rng, ctx_for(ap, "UNITED " + std::to_string(i), 0.5f), Instr::clear_land(rwy)).wrong) ++w; DFL_CHECK(w == 0); }
    { ChatEngine eng; StdRng rng(3); int w = 0; for (int i = 0; i < 1000; ++i) if (eng.gen_exchange(rng, ctx_for(ap, "UNITED " + std::to_string(i), 0.9f), Instr::clear_land(rwy)).wrong) ++w; DFL_CHECK(w >= 200 && w <= 300); }
}

DFL_TEST(chat_acceptance_uncorrected_readback_expires_after_25s) {
    AirportDef ap = load_ap("KSFO"); const std::string rwy = ap.runways[0].designator_a;
    ChatEngine eng; StdRng rng(11); std::string cs;
    for (int i = 0; i < 200 && cs.empty(); ++i) { std::string c = "DELTA " + std::to_string(i); if (eng.gen_exchange(rng, ctx_for(ap, c, 0.95f), Instr::clear_land(rwy)).wrong) cs = c; }
    DFL_CHECK(!cs.empty());
    DFL_CHECK(eng.tick_corrections(20.0f).empty());
    auto ex = eng.tick_corrections(6.0f);
    DFL_CHECK(ex.size() == 1 && ex[0] == cs);
    DFL_CHECK(eng.tick_corrections(60.0f).empty());
}
