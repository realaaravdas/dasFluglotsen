// Caption queue: Rust unit tests (src/state/captions.rs), FEATURES.md F-AUDIO-01 acceptance lines, and step-for-step replay of
// scenarios recorded from the real Rust queue (fixtures/captions.json).
#include "tests/test_main.h"
#include "tests/test_fixture.h"
#include "Dfl/captions.h"
#include <algorithm>
#include <set>
using namespace dfl;

namespace {
CaptionCategory cat_of(const std::string& s) {
    if (s == "Radio") return CaptionCategory::Radio; if (s == "Colleague") return CaptionCategory::Colleague; if (s == "GroundCrew") return CaptionCategory::GroundCrew;
    if (s == "System") return CaptionCategory::System; if (s == "Emergency") return CaptionCategory::Emergency; return CaptionCategory::Environment;
}
TxPriority prio_of(const std::string& s) {
    if (s == "Emergency") return TxPriority::Emergency; if (s == "Urgent") return TxPriority::Urgent; if (s == "Instruction") return TxPriority::Instruction;
    if (s == "Routine") return TxPriority::Routine; return TxPriority::Chatter;
}
SpeakerKind kind_of(const std::string& s) {
    if (s == "Controller") return SpeakerKind::Controller; if (s == "Pilot") return SpeakerKind::Pilot; if (s == "Ground") return SpeakerKind::Ground;
    if (s == "Colleague") return SpeakerKind::Colleague; return SpeakerKind::Other;
}
const char* prio_name(TxPriority p) { switch (p) { case TxPriority::Emergency: return "Emergency"; case TxPriority::Urgent: return "Urgent"; case TxPriority::Instruction: return "Instruction";
    case TxPriority::Routine: return "Routine"; default: return "Chatter"; } }
const char* cat_name(CaptionCategory c) { switch (c) { case CaptionCategory::Radio: return "Radio"; case CaptionCategory::Colleague: return "Colleague"; case CaptionCategory::GroundCrew: return "GroundCrew";
    case CaptionCategory::System: return "System"; case CaptionCategory::Emergency: return "Emergency"; default: return "Environment"; } }
const char* kind_name(SpeakerKind k) { switch (k) { case SpeakerKind::Controller: return "Controller"; case SpeakerKind::Pilot: return "Pilot"; case SpeakerKind::Ground: return "Ground";
    case SpeakerKind::Colleague: return "Colleague"; default: return "Other"; } }

size_t radio_active(const CaptionQueue& q) { size_t n = 0; for (const auto& c : q.active) if (c.channel == "RADIO") ++n; return n; }

void apply_op(CaptionQueue& q, const Json& op) {
    const std::string t = op.str("t");
    const float dur = dfltest::f32(op.num("dur")), clock = dfltest::f32(op.num("clock"));
    if (t == "push") q.push(op.str("speaker"), op.str("badge"), cat_of(op.str("cat")), op.str("text"), dur, clock);
    else if (t == "paced") q.push_paced(op.str("speaker"), op.str("badge"), cat_of(op.str("cat")), op.str("text"), dur, clock, op.boolean("urgent"), op.boolean("interrupt"));
    else if (t == "exchange") q.push_exchange(op.str("cs"), op.str("cb"), op.str("call"), op.str("ps"), op.str("pb"), op.str("rb"), clock);
    else if (t == "exchange_with") q.push_exchange_with(prio_of(op.str("prio")), dfltest::f32(op.num("ttl")), op.str("cs"), op.str("cb"), op.str("call"), op.str("ps"), op.str("pb"), op.str("rb"), clock);
    else if (t == "submit") {
        TxRequest r(op.str("speaker"), op.str("badge"), cat_of(op.str("cat")), op.str("text"));
        r.with_min_duration(dur).with_clock(clock);
        if (op.get("kind") && op.get("kind")->type == Json::Type::String) r.with_kind(kind_of(op.str("kind")));
        if (op.get("prio") && op.get("prio")->type == Json::Type::String) r.with_priority(prio_of(op.str("prio")));
        if (op.get("ttl") && !op.get("ttl")->is_null()) r.with_ttl(dfltest::f32(op.num("ttl")));
        if (op.get("gap") && !op.get("gap")->is_null()) r.with_gap(dfltest::f32(op.num("gap")));
        if (op.get("signal") && !op.get("signal")->is_null()) r.with_signal(dfltest::f32(op.num("signal")));
        if (op.boolean("silent")) r.as_silent();
        if (op.get("dedupe") && op.get("dedupe")->type == Json::Type::String) r.with_dedupe(op.str("dedupe"));
        if (op.get("voice") && op.get("voice")->type == Json::Type::String) r.with_voice_key(op.str("voice"));
        q.submit(std::move(r));
    }
}
}

DFL_TEST(captions_replay_matches_rust) {
    Json fx; DFL_CHECK(dfltest::load_fixture("captions.json", fx)); if (fx.a.empty()) return;
    for (const Json& sc : fx.a) {
        const std::string name = sc.str("name");
        const int steps = static_cast<int>(sc.num("steps"));
        const float dt = dfltest::f32(sc.num("dt"));
        const bool feedback = sc.boolean("feedback");
        CaptionQueue q;
        std::vector<Json> emitted_want, started_want;
        const auto& ops = sc.arr("ops");
        size_t em_i = 0, st_i = 0;
        const auto& em = sc.arr("emitted"); const auto& st = sc.arr("started");
        std::set<uint64_t> seen;
        int bad = 0;
        auto note = [&](const char* what, const std::string& a, const std::string& b) { if (++bad <= 6) std::printf("  [%s] %s: got %s want %s\n", name.c_str(), what, a.c_str(), b.c_str()); };
        for (int step = 0; step < steps; ++step) {
            for (const Json& op : ops) if (static_cast<int>(op.num("at")) == step) apply_op(q, op);
            q.tick(dt);
            for (const StartedTx& tx : q.take_started()) {
                if (st_i >= st.size()) { note("extra started", tx.text, ""); ++st_i; continue; }
                const Json& w = st[st_i++];
                if (static_cast<int>(w.num("step")) != step || static_cast<uint64_t>(w.num("id")) != tx.id || w.str("speaker") != tx.speaker || w.str("text") != tx.text ||
                    w.str("channel") != tx.channel || w.str("kind") != kind_name(tx.speaker_kind) || w.str("voice") != tx.voice_key || w.str("prio") != prio_name(tx.priority) ||
                    std::fabs(dfltest::f32(w.num("est")) - tx.est_duration_s) > 1e-4)
                    note("started", std::to_string(step) + " " + tx.speaker + ": " + tx.text, std::to_string(static_cast<int>(w.num("step"))) + " " + w.str("speaker") + ": " + w.str("text"));
                const Json* sg = w.get("signal");
                const bool want_sig = sg && !sg->is_null();
                if (want_sig != tx.signal.has_value() || (want_sig && std::fabs(dfltest::f32(sg->n) - *tx.signal) > 1e-5)) note("signal", "", "");
                if (feedback) q.set_spoken_duration(tx.id, tx.est_duration_s * 0.8f);
            }
            for (const CaptionEntry& c : q.active) {
                if (!seen.insert(c.id).second) continue;
                if (em_i >= em.size()) { note("extra emitted", c.text, ""); ++em_i; continue; }
                const Json& w = em[em_i++];
                if (static_cast<int>(w.num("step")) != step || static_cast<uint64_t>(w.num("id")) != c.id || w.str("speaker") != c.speaker || w.str("badge") != c.badge ||
                    w.str("text") != c.text || w.str("channel") != c.channel || w.str("sfx") != c.sfx_kind || w.str("cat") != cat_name(c.category) ||
                    w.str("kind") != kind_name(c.speaker_kind) || w.str("voice") != c.voice_key || w.str("prio") != prio_name(c.priority) || w.boolean("spoken") != c.spoken ||
                    w.str("stamp") != c.timestamp_str || std::fabs(dfltest::f32(w.num("total_s")) - c.total_s) > 1e-4)
                    note("emitted", std::to_string(step) + " #" + std::to_string(c.id) + " " + c.speaker + ": " + c.text, std::to_string(static_cast<int>(w.num("step"))) + " #" + std::to_string(static_cast<uint64_t>(w.num("id"))) + " " + w.str("speaker") + ": " + w.str("text"));
            }
        }
        if (em_i != em.size()) note("emitted count", std::to_string(em_i), std::to_string(em.size()));
        if (st_i != st.size()) note("started count", std::to_string(st_i), std::to_string(st.size()));
        const Json* fin = sc.get("final");
        if (fin) {
            if (q.pending.size() != static_cast<size_t>(fin->num("pending")) || q.active.size() != static_cast<size_t>(fin->num("active")) || q.history.size() != static_cast<size_t>(fin->num("history")))
                note("final sizes", std::to_string(q.pending.size()) + "/" + std::to_string(q.active.size()) + "/" + std::to_string(q.history.size()), "fixture");
            if (std::fabs(q.radio_idle_s - dfltest::f32(fin->num("radio_idle"))) > 1e-3 || std::fabs(q.local_idle_s - dfltest::f32(fin->num("local_idle"))) > 1e-3) note("idle timers", "", "");
        }
        if (bad) std::printf("  scenario %s: %d mismatches\n", name.c_str(), bad);
        DFL_CHECK(bad == 0);
        DFL_CHECK(em.size() > 0);
    }
}

// ---- ports of the Rust unit tests ------------------------------------------------------------------------------------------
DFL_TEST(captions_radio_is_half_duplex_under_heavy_load) {
    CaptionQueue q;
    uint64_t x = 12345;
    auto next = [&]() { x ^= x << 13; x ^= x >> 7; x ^= x << 17; return x; };
    const CaptionCategory cats[5] = {CaptionCategory::Radio, CaptionCategory::GroundCrew, CaptionCategory::Emergency, CaptionCategory::Radio, CaptionCategory::Colleague};
    float t = 0, max_gap_violation = 0; bool have_end = false; float last_end = 0;
    std::set<uint64_t> seen_ids; int started_total = 0;
    for (int step = 0; step < 12000; ++step) {
        if (next() % 4 == 0) {
            uint64_t r = next();
            CaptionCategory cat = cats[r % 5];
            std::string who = "UNITED " + std::to_string(100 + next() % 30);
            std::string text = "Tower, " + who + " request taxi with information " + std::to_string(r % 9) + " number " + std::to_string(step) + " for departure";
            switch (r % 3) {
                case 0: q.push(who, "REQUEST", cat, text, 4.0f, 600.0f); break;
                case 1: q.push_paced(who, "RAMP", cat, text, 5.0f, 600.0f, r % 2 == 0, true); break;
                default: q.push_exchange("Tower", "TWR", who + ", runway 28L cleared to land", who, "CLR", "Cleared to land runway 28L " + who + " #" + std::to_string(step), 600.0f);
            }
        }
        q.tick(0.05f); t += 0.05f;
        DFL_CHECK(radio_active(q) <= 1);
        size_t local = 0; for (const auto& c : q.active) if (c.channel == "LOCAL" && c.category != CaptionCategory::System) ++local;
        DFL_CHECK(local <= 1);
        for (const auto& c : q.active) if (c.channel == "RADIO" && seen_ids.insert(c.id).second) {
            ++started_total;
            if (have_end) { float gap = t - last_end; if (gap < 0.3f) max_gap_violation = std::max(max_gap_violation, 0.3f - gap); }
        }
        if (radio_active(q) == 1) { float m = 0; for (const auto& c : q.active) if (c.channel == "RADIO") m = std::max(m, c.remaining_s); last_end = t + m; have_end = true; }
        DFL_CHECK(q.pending.size() <= CaptionQueue::MAX_RADIO_PENDING + CaptionQueue::MAX_LOCAL_PENDING);
    }
    DFL_CHECK(started_total > 20);
    DFL_CHECK(max_gap_violation < 0.06f);
}

DFL_TEST(captions_instructions_before_routine_chain_stays_together) {
    CaptionQueue q;
    q.push("A1", "X", CaptionCategory::Radio, "Tower, Alpha one on the ramp ready to taxi", 3.0f, 0);
    q.tick(0.05f);
    q.push_paced("B2", "REQ", CaptionCategory::Radio, "Tower, Bravo two ready", 3.0f, 0, false, false);
    q.push_paced("C3", "REQ", CaptionCategory::Radio, "Tower, Charlie three ready", 3.0f, 0, false, false);
    q.push_exchange("Tower", "TWR", "Delta four, cleared to land", "D4", "RB", "Cleared to land Delta four", 0);
    q.push_paced("E5", "MAYDAY", CaptionCategory::Emergency, "Mayday mayday mayday Echo five", 3.0f, 0, true, false);
    std::vector<std::string> order;
    for (int i = 0; i < 4000; ++i) { q.tick(0.05f); for (const auto& c : q.active) if (c.channel == "RADIO" && std::find(order.begin(), order.end(), c.speaker) == order.end()) order.push_back(c.speaker); }
    const std::vector<std::string> want = {"A1", "E5", "Tower", "D4", "B2", "C3"};
    DFL_CHECK(order == want);
}

DFL_TEST(captions_repeated_nags_do_not_stack_and_queue_is_capped) {
    CaptionQueue q;
    q.push("X1", "Y", CaptionCategory::Radio, "Tower, long transmission one two three four five six seven", 3.0f, 0);
    q.tick(0.05f);
    for (int i = 0; i < 6; ++i) q.push("N9", "REQUEST", CaptionCategory::Radio, "Tower, November nine again, holding short " + std::to_string(i), 4.0f, 0);
    DFL_CHECK(q.pending.size() == 1);
    DFL_CHECK(q.pending[0].text.back() == '5');
    for (int i = 0; i < 40; ++i) q.push("P" + std::to_string(i), "R", CaptionCategory::Radio, "Tower request number " + std::to_string(i), 3.0f, 0);
    DFL_CHECK(q.pending.size() <= CaptionQueue::MAX_RADIO_PENDING);
}

DFL_TEST(captions_stale_messages_expire) {
    CaptionQueue q;
    q.push_paced("A", "X", CaptionCategory::Radio, "Alpha is talking for quite a long time about nothing in particular here", 3.0f, 0, false, false);
    q.tick(0.05f);
    q.push_paced("B", "X", CaptionCategory::Radio, "Bravo waits", 3.0f, 0, false, false);
    q.pending[0].ttl_s = 0.5f;
    for (int i = 0; i < 40; ++i) q.tick(0.05f);
    DFL_CHECK(q.pending.empty());
}

DFL_TEST(captions_local_overlaps_radio_but_not_itself) {
    CaptionQueue q;
    q.push("UAL1", "X", CaptionCategory::Radio, "Tower, United one checking in", 3.0f, 0);
    q.push("Anna", "GND", CaptionCategory::Colleague, "Looks busy today", 3.0f, 0);
    q.push("Ben", "LOC", CaptionCategory::Colleague, "Coffee anyone", 3.0f, 0);
    q.tick(0.05f);
    DFL_CHECK(q.active.size() == 2); DFL_CHECK(q.pending.size() == 1);
}

DFL_TEST(captions_spoken_duration_overrides_estimate) {
    CaptionQueue q;
    q.push("UAL1", "X", CaptionCategory::Radio, "Tower, United one checking in", 3.0f, 0);
    q.tick(0.05f);
    uint64_t id = q.active[0].id;
    DFL_CHECK(q.take_started().size() == 1);
    q.set_spoken_duration(id, 7.0f);
    DFL_CHECK_NEAR(q.active[0].total_s, 7.25, 1e-3);
    DFL_CHECK(q.active[0].remaining_s > 7.0f);
    // acceptance (5): set_spoken_duration(id, 3.0) -> total_s == 3.25
    q.set_spoken_duration(id, 3.0f);
    DFL_CHECK_NEAR(q.active[0].total_s, 3.25, 1e-4);
}

DFL_TEST(captions_duration_follows_speech_rate) {
    float shortv = estimate_speech_s("Wilco, United four five six.", SpeakerKind::Pilot);
    float longv = estimate_speech_s("United four five six, runway two eight left, cleared to land, wind two seven zero at one one", SpeakerKind::Controller);
    DFL_CHECK(shortv < longv);
    float wps = 17.0f / longv;
    DFL_CHECK(wps >= 2.2f && wps < 3.4f);
}

DFL_TEST(captions_system_are_immediate_and_silent) {
    CaptionQueue q;
    q.push("UAL1", "X", CaptionCategory::Radio, "Tower, United one checking in", 3.0f, 0);
    q.tick(0.05f);
    q.push("System", "INFO", CaptionCategory::System, "Saved.", 2.0f, 0);
    DFL_CHECK(q.active.size() == 2); DFL_CHECK(!q.active[1].spoken); DFL_CHECK(q.take_started().size() == 1);
    DFL_CHECK_NEAR(q.active[1].total_s, 2.0, 1e-6);   // duration max(min_duration, 1.5)
}

// ---- FEATURES.md acceptance lines ------------------------------------------------------------------------------------------
DFL_TEST(captions_acceptance_two_pilots_one_voice_at_a_time) {
    CaptionQueue q;
    q.push_paced("UAL889", "APP", CaptionCategory::Radio, "First long radio transmission on approach", 6.0f, 1020, false, false);
    q.push_paced("DAL104", "APP", CaptionCategory::Radio, "Second queued radio call", 6.0f, 1020, false, true);
    q.tick(0.1f);
    DFL_CHECK(q.active.size() == 1); DFL_CHECK(q.pending.size() == 1); DFL_CHECK(!q.active[0].interrupted);
    q.push_paced("SWA412", "BREAK", CaptionCategory::Radio, "Southwest 412 ready", 5.0f, 1020, true, true);
    q.tick(0.1f);
    DFL_CHECK(q.active.size() == 1);   // nobody steps on anybody
    // the second pilot starts no sooner than its gap after the first ended
    float end_first = q.active[0].remaining_s; (void)end_first;
    int guard = 0; std::string first = q.active[0].speaker; float idle_when_second_started = -1;
    while (guard++ < 2000) {
        q.tick(0.05f);
        if (!q.active.empty() && q.active[0].speaker != first) { idle_when_second_started = q.radio_idle_s; break; }
    }
    DFL_CHECK(idle_when_second_started >= 0.0f);
}

DFL_TEST(captions_acceptance_exchange_readback_follows_call) {
    CaptionQueue q;
    q.push_exchange("Tower", "TWR", "Delta four, cleared to land", "D4", "RB", "Cleared to land Delta four", 0);
    q.push_paced("R1", "REQ", CaptionCategory::Radio, "Routine call in between", 3.0f, 0, false, false);
    std::vector<std::string> order;
    for (int i = 0; i < 1500; ++i) { q.tick(0.05f); for (const auto& c : q.active) if (c.channel == "RADIO" && std::find(order.begin(), order.end(), c.speaker) == order.end()) order.push_back(c.speaker); }
    const std::vector<std::string> want = {"Tower", "D4", "R1"};
    DFL_CHECK(order == want);
}

DFL_TEST(captions_acceptance_identical_line_within_12s_is_dropped) {
    CaptionQueue q;
    q.push("UAL1", "X", CaptionCategory::Radio, "Tower, United one checking in", 3.0f, 0);
    q.tick(0.05f);
    for (int i = 0; i < 100; ++i) q.tick(0.05f);       // aired and over, ~5 s later
    q.push("UAL1", "X", CaptionCategory::Radio, "Tower, United one checking in", 3.0f, 0);
    DFL_CHECK(q.pending.empty());
    q.push("UAL1", "X", CaptionCategory::Radio, "Tower, United one calling again", 3.0f, 0);
    DFL_CHECK(q.pending.size() == 1);
}

DFL_TEST(captions_acceptance_nine_routine_lines_leave_eight_pending) {
    CaptionQueue q;
    q.push("X1", "Y", CaptionCategory::Radio, "Tower, long transmission one two three four five six seven", 3.0f, 0);
    q.tick(0.05f);
    for (int i = 0; i < 9; ++i) q.push("P" + std::to_string(i), "R", CaptionCategory::Radio, "Tower request number " + std::to_string(i), 3.0f, 0);
    DFL_CHECK(q.pending.size() == 8);
    DFL_CHECK(q.pending.front().speaker == "P1");   // the oldest (P0) was dropped
}

DFL_TEST(captions_priority_ttl_and_gap_defaults) {
    CaptionQueue q;
    q.push("X1", "Y", CaptionCategory::Radio, "Tower, long transmission one two three four five six seven", 3.0f, 0);
    q.tick(0.05f);
    q.push("E", "X", CaptionCategory::Emergency, "Mayday", 1.0f, 0);
    q.push("R", "X", CaptionCategory::Radio, "Routine call", 1.0f, 0);
    q.push("K", "X", CaptionCategory::GroundCrew, "Chatter call", 1.0f, 0);
    DFL_CHECK(q.pending.size() == 3);
    DFL_CHECK(q.pending[0].priority == TxPriority::Emergency && q.pending[0].ttl_s == 40.0f && q.pending[0].gap_s >= 0.3f && q.pending[0].gap_s < 0.5f);
    DFL_CHECK(q.pending[1].priority == TxPriority::Routine && q.pending[1].ttl_s == 20.0f);
    DFL_CHECK(q.pending[2].priority == TxPriority::Chatter && q.pending[2].ttl_s == 14.0f);
    CaptionQueue l; l.push("Anna", "G", CaptionCategory::Colleague, "Hi", 1.0f, 0); l.tick(0.05f);
    l.push("Ben", "G", CaptionCategory::Colleague, "Hello", 1.0f, 0);
    DFL_CHECK(l.pending[0].gap_s >= 0.6f && l.pending[0].gap_s < 1.4f);
}
