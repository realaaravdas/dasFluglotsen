// Caption / radio-traffic queue. Port of src/state/captions.rs (F-AUDIO-01, §A5).
//
// The RADIO channel is strictly half-duplex like real VHF: at most one transmission is on the air at any time.
// Everything that wants to talk on the radio (pilots, the player's controller calls, ground crews, emergencies)
// is queued, ordered by priority (emergency > urgent > controller instruction > routine request > chatter) and
// released with a realistic gap (0.3-1.2 s) after the previous transmission ended. Stale / duplicate queued
// messages are dropped and the queue is capped. LOCAL (cab) conversations may overlap radio traffic but never
// each other. The on-air time of a transmission follows the spoken duration (estimated from the words, or the
// true audio length once the audio engine reports it via CaptionQueue::set_spoken_duration).
#pragma once
#include <cstdint>
#include <deque>
#include <optional>
#include <string>
#include <vector>

namespace dfl {

enum class CaptionCategory { Radio, Colleague, GroundCrew, System, Emergency, Environment };

/** Who is talking (drives voice selection in the audio engine). */
enum class SpeakerKind {
    Controller,   // the player's own controller voice (Tower / Ground calls)
    Pilot,
    Ground,       // ground crews, ops patrol, ARFF
    Colleague,    // colleagues in the tower cab
    Other         // PA announcements and everything else
};

/** Transmission priority; lower value = more important. */
enum class TxPriority { Emergency = 0, Urgent = 1, Instruction = 2, Routine = 3, Chatter = 4 };

struct CaptionEntry {
    uint64_t id = 0;
    std::string speaker, badge;
    std::string channel;        // "RADIO" or "LOCAL"
    std::string sfx_kind;       // "radio", "local", "emergency"
    bool interrupted = false;   // legacy, always false
    CaptionCategory category = CaptionCategory::Radio;
    std::string text;
    float remaining_s = 0, total_s = 0;
    std::string timestamp_str;  // "HH:MMZ"
    SpeakerKind speaker_kind = SpeakerKind::Pilot;
    std::string voice_key;
    TxPriority priority = TxPriority::Routine;
    bool spoken = false;        // true when meant to be heard (everything except System captions / silent narration)
};

/** A transmission that just went on the air; drained by the audio layer. */
struct StartedTx {
    uint64_t id = 0;
    std::string speaker, badge, text;
    CaptionCategory category = CaptionCategory::Radio;
    std::string channel;
    SpeakerKind speaker_kind = SpeakerKind::Pilot;
    std::string voice_key;
    TxPriority priority = TxPriority::Routine;
    std::optional<float> signal;   // 0..1 (1 = strong/clean); nullopt lets the audio layer derive it from the voice key
    float est_duration_s = 0;      // estimate used until the audio layer reports the true one
};

struct PendingCaption {
    std::string speaker, badge;
    CaptionCategory category = CaptionCategory::Radio;
    std::string text;
    float duration_s = 0;          // on-air / on-screen time once released
    float sim_clock_min = 0;
    bool urgent = false;
    SpeakerKind kind = SpeakerKind::Pilot;
    std::string voice_key;
    TxPriority priority = TxPriority::Routine;
    bool spoken = false;
    std::optional<float> signal;
    float gap_s = 0;               // minimum channel idle time before this one may start
    float enqueued_s = 0, ttl_s = 0;
    std::optional<std::string> dedupe;
    std::optional<uint64_t> chain_lead, chain_follow;
    uint64_t seq = 0;
};

/** Builder-style request for CaptionQueue::submit. Everything but the four basic fields is optional. */
struct TxRequest {
    std::string speaker, badge;
    CaptionCategory category = CaptionCategory::Radio;
    std::string text;
    float min_duration_s = 0;      // minimum on-screen time (the spoken duration wins if longer; values above 3 s are capped)
    float sim_clock_min = 0;
    std::optional<SpeakerKind> kind;
    std::optional<TxPriority> priority;
    std::optional<std::string> voice_key;
    std::optional<float> gap_s, ttl_s;
    std::optional<std::string> dedupe;
    std::optional<uint64_t> chain_lead, chain_follow;
    std::optional<float> signal;
    bool silent = false;

    TxRequest() = default;
    TxRequest(std::string speaker_, std::string badge_, CaptionCategory cat, std::string text_)
        : speaker(std::move(speaker_)), badge(std::move(badge_)), category(cat), text(std::move(text_)) {}
    TxRequest& with_clock(float m) { sim_clock_min = m; return *this; }
    TxRequest& with_min_duration(float s) { min_duration_s = s; return *this; }
    TxRequest& with_kind(SpeakerKind k) { kind = k; return *this; }
    TxRequest& with_priority(TxPriority p) { priority = p; return *this; }
    TxRequest& with_voice_key(std::string k) { voice_key = std::move(k); return *this; }
    TxRequest& with_gap(float s) { gap_s = s; return *this; }
    TxRequest& with_ttl(float s) { ttl_s = s; return *this; }
    TxRequest& with_dedupe(std::string k) { dedupe = std::move(k); return *this; }
    TxRequest& with_signal(float q) { signal = q; return *this; }
    TxRequest& as_silent() { silent = true; return *this; }   // caption only, never voiced (narration)
    /** Link a controller call (lead = chain id) with its readback (follow = same id). lead 0 = none. */
    TxRequest& with_chain(uint64_t lead, std::optional<uint64_t> follow) {
        chain_lead = lead; chain_follow = follow; return *this;
    }
};

/** Guess who is speaking from the legacy (speaker, category) pair. */
SpeakerKind infer_speaker_kind(const std::string& speaker, CaptionCategory category);
/** Stable voice key: the same pilot/flight (or colleague, crew) always maps to the same key. */
std::string voice_key_for(const std::string& speaker, SpeakerKind kind);
/** Estimated time (s) it takes to say `text`: controllers ~2.9 words/s, pilots a bit faster; digits are slower. */
float estimate_speech_s(const std::string& text, SpeakerKind kind);

class CaptionQueue {
public:
    static constexpr size_t MAX_RADIO_PENDING = 8;
    static constexpr size_t MAX_LOCAL_PENDING = 6;
    static constexpr size_t MAX_ACTIVE = 6;
    static constexpr size_t MAX_STARTED = 32;
    static constexpr float SPEECH_TAIL_S = 0.25f;   // squelch tail + read time kept on screen after the speech ends

    uint64_t next_id = 0;
    std::vector<CaptionEntry> active;             // on screen right now (<= MAX_ACTIVE)
    std::deque<CaptionEntry> history;             // newest first, <= 80
    std::deque<PendingCaption> pending;           // waiting for the channel
    float radio_idle_s = 0, local_idle_s = 0;     // seconds each channel has been free
    std::vector<StartedTx> started;               // on the air, waiting for the audio layer (use take_started())

    /** Reserve an id for chaining a controller call with its readback (TxRequest::with_chain). */
    uint64_t new_chain() { return ++next_chain_; }

    /** Legacy "immediate" push; radio-type messages are queued behind the transmission in progress. */
    void push(const std::string& speaker, const std::string& badge, CaptionCategory cat, const std::string& text, float duration_s, float sim_clock_min);
    /** `urgent` raises a Radio caption to Instruction tier (other categories: Routine). `do_interrupt` is ignored. */
    void push_paced(const std::string& speaker, const std::string& badge, CaptionCategory cat, const std::string& text, float duration_s,
                    float sim_clock_min, bool urgent, bool do_interrupt);
    /** Controller call followed (after the pilot's readback delay) by the pilot's readback, back to back. */
    void push_exchange(const std::string& controller_speaker, const std::string& controller_badge, const std::string& call,
                       const std::string& pilot_speaker, const std::string& pilot_badge, const std::string& readback, float sim_clock_min);
    /** Like push_exchange with explicit priority / time-to-live (ambient traffic uses Routine). */
    void push_exchange_with(TxPriority prio, float ttl_s, const std::string& controller_speaker, const std::string& controller_badge,
                            const std::string& call, const std::string& pilot_speaker, const std::string& pilot_badge,
                            const std::string& readback, float sim_clock_min);
    /** Submit a transmission. See the module docs for the queueing rules. */
    void submit(TxRequest req);

    /** Advance time; releases the next transmission per channel when it is free and the gap has elapsed. */
    void tick(float dt);

    /** Transmissions that went on the air since the last call (hand these to the audio layer). */
    std::vector<StartedTx> take_started();
    /** The audio layer knows how long the speech really is: hold the caption (and the channel) for exactly that long. */
    void set_spoken_duration(uint64_t id, float speech_s);
    /** True while somebody is transmitting on the radio channel. */
    bool radio_busy() const;

private:
    float clock_s_ = 0;
    uint64_t seq_ = 0;
    uint64_t rng_state_ = 0;
    std::optional<uint64_t> chain_expect_;
    uint64_t next_chain_ = 0;
    std::deque<std::pair<uint64_t, float>> recent_;
    bool idle_primed_ = false;

    float rand01();
    float rand_range(float lo, float hi) { return lo + (hi - lo) * rand01(); }
    void emit(PendingCaption p);
    int pick_next(bool radio) const;
    void try_launch(bool radio);
};

} // namespace dfl
