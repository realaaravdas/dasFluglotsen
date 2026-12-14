// Text normaliser + speech-duration estimate: Rust unit tests (src/audio/normalise.rs) and goldens from the real Rust code.
#include "tests/test_main.h"
#include "tests/test_fixture.h"
#include "Dfl/captions.h"
#include "Dfl/comms_normalise.h"
using namespace dfl;

#define W(in, want) do { std::string got_ = speech_words(in); if (got_ != (want)) { ++dfltest::failures(); std::printf("  FAIL %s:%d  \"%s\" -> \"%s\" want \"%s\"\n", __FILE__, __LINE__, in, got_.c_str(), want); } } while (0)

DFL_TEST(normalise_runway_designators) {
    W("runway 28L", "runway two eight left"); W("Runway 10R, cleared to land", "runway one zero right cleared to land");
    W("runway 4C", "runway fower center"); W("28R", "two eight right");
}
DFL_TEST(normalise_frequencies_and_altimeter) {
    W("121.9", "one two one point niner"); W("contact tower 118.10", "contact tower one one eight point one");
    W("altimeter 29.98", "altimeter two niner niner eight"); W("QNH 30.12", "qnh tree zero one two"); W("3.2 miles", "tree point two miles");
}
DFL_TEST(normalise_flight_levels_squawk_times) {
    W("climb FL240", "climb flight level two fower zero"); W("squawk 7700", "squawk seven seven zero zero");
    W("at 17:25Z", "at one seven two fife zulu"); W("1720Z", "one seven two zero zulu");
}
DFL_TEST(normalise_callsigns) {
    W("United 456 Heavy", "united fower fife six heavy"); W("SPEEDBIRD 2156, cleared", "speedbird two one fife six cleared");
    W("N123AB", "november one two tree alpha bravo");
}
DFL_TEST(normalise_taxiways_and_gates) {
    W("taxi via A, B, hold short", "taxi via alpha bravo hold short"); W("T12", "tango one two"); W("Gate 14B", "gate one fower bravo");
    W("taxiway T", "taxiway tango"); W("G_5", "gate fife"); W("A rogue suitcase", "a rogue suitcase"); W("taxi via A to the ramp", "taxi via alpha to the ramp");
}
DFL_TEST(normalise_altitudes_and_misc) {
    W("climbing 3,000 feet", "climbing tree thousand feet"); W("passing 2,500 feet", "passing two thousand fife hundred feet"); W("500 feet", "fife hundred feet");
    W("+/-15 kt", "plus or minus one fife knots"); W("#2 engine", "number two engine"); W("PAN-PAN", "pan pan"); W("X-ray", "xray");
    W("wind 270 at 11", "wind two seven zero at one one");
}
DFL_TEST(normalise_breaks_and_prefixes) {
    auto v = speech_normalise("Cleared to land, runway 28L. Wind calm!");
    bool comma = false, sentence = false;
    for (const auto& it : v) { comma |= it.kind == SpeechItem::Kind::Comma; sentence |= it.kind == SpeechItem::Kind::Sentence; }
    DFL_CHECK(comma && sentence); DFL_CHECK(v.back().kind == SpeechItem::Kind::Word);
    W("Ramp Crew: Rogue bag recovered", "rogue bag recovered");
    DFL_CHECK(speech_words("FOD ALERT on Runway 28R: suitcase").rfind("fod alert on runway", 0) == 0);
    W("Tower \xE2\x80\x94 request", "tower request");
}
DFL_TEST(normalise_acronyms_flagged_upper) {
    auto v = speech_normalise("ILS runway");
    DFL_CHECK(v.size() == 2 && v[0].tok == "ils" && v[0].upper && v[1].tok == "runway" && !v[1].upper);
}

DFL_TEST(speech_matches_rust_golden) {
    Json fx; DFL_CHECK(dfltest::load_fixture("speech.json", fx)); if (fx.o.empty()) return;
    int bad = 0, n = 0;
    for (const Json& r : fx.arr("rows")) {
        const std::string text = r.str("text");
        ++n;
        const std::string spoken = speech_spoken_string(text);
        if (spoken != r.str("spoken")) { if (++bad < 8) std::printf("  spoken differs for \"%s\"\n    got  \"%s\"\n    want \"%s\"\n", text.c_str(), spoken.c_str(), r.str("spoken").c_str()); }
        if (speech_strip_speaker_prefix(text) != r.str("stripped")) { if (++bad < 8) std::printf("  stripped differs for \"%s\"\n", text.c_str()); }
        const float c = estimate_speech_s(text, SpeakerKind::Controller), p = estimate_speech_s(text, SpeakerKind::Pilot), o = estimate_speech_s(text, SpeakerKind::Ground);
        if (std::fabs(c - dfltest::f32(r.num("est_controller"))) > 1e-4 || std::fabs(p - dfltest::f32(r.num("est_pilot"))) > 1e-4 || std::fabs(o - dfltest::f32(r.num("est_other"))) > 1e-4) {
            if (++bad < 8) std::printf("  estimate differs for \"%s\": %g/%g/%g vs %g/%g/%g\n", text.c_str(), c, p, o, r.num("est_controller"), r.num("est_pilot"), r.num("est_other"));
        }
    }
    DFL_CHECK(n > 300);
    DFL_CHECK(bad == 0);
}

DFL_TEST(speaker_kind_and_voice_key_match_rust) {
    Json fx; DFL_CHECK(dfltest::load_fixture("speech.json", fx)); if (fx.o.empty()) return;
    auto cat_of = [](const std::string& s) {
        if (s == "Radio") return CaptionCategory::Radio; if (s == "Colleague") return CaptionCategory::Colleague; if (s == "GroundCrew") return CaptionCategory::GroundCrew;
        if (s == "System") return CaptionCategory::System; if (s == "Emergency") return CaptionCategory::Emergency; return CaptionCategory::Environment; };
    auto kind_of = [](const std::string& s) {
        if (s == "Controller") return SpeakerKind::Controller; if (s == "Pilot") return SpeakerKind::Pilot; if (s == "Ground") return SpeakerKind::Ground;
        if (s == "Colleague") return SpeakerKind::Colleague; return SpeakerKind::Other; };
    auto kind_name = [](SpeakerKind k) { switch (k) { case SpeakerKind::Controller: return "Controller"; case SpeakerKind::Pilot: return "Pilot"; case SpeakerKind::Ground: return "Ground";
        case SpeakerKind::Colleague: return "Colleague"; default: return "Other"; } };
    int bad = 0, n = 0;
    for (const Json& r : fx.arr("kinds")) {
        ++n;
        if (r.get("forced_kind")) {
            if (voice_key_for(r.str("speaker"), kind_of(r.str("forced_kind"))) != r.str("voice")) { ++bad; std::printf("  voice key differs for %s\n", r.str("speaker").c_str()); }
        } else {
            SpeakerKind k = infer_speaker_kind(r.str("speaker"), cat_of(r.str("cat")));
            if (std::string(kind_name(k)) != r.str("kind") || voice_key_for(r.str("speaker"), k) != r.str("voice")) { ++bad; std::printf("  kind differs for %s\n", r.str("speaker").c_str()); }
        }
    }
    DFL_CHECK(n > 50); DFL_CHECK(bad == 0);
}
