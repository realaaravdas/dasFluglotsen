#include "Dfl/captions.h"
#include "Dfl/comms_normalise.h"
#include <algorithm>
#include <cstdio>

namespace dfl {
namespace {

bool is_radio_category(CaptionCategory c) { return c == CaptionCategory::Radio || c == CaptionCategory::GroundCrew || c == CaptionCategory::Emergency; }

uint64_t hash_str(const std::string& s) {
    uint64_t h = 0xcbf29ce484222325ULL;
    for (unsigned char b : s) { h ^= b; h *= 0x100000001b3ULL; }
    return h;
}

std::string lower(std::string s) { for (char& c : s) if (c >= 'A' && c <= 'Z') c = static_cast<char>(c + 32); return s; }
std::string trim(const std::string& s) {
    size_t b = 0, e = s.size();
    while (b < e && (s[b] == ' ' || s[b] == '\t' || s[b] == '\n' || s[b] == '\r')) ++b;
    while (e > b && (s[e - 1] == ' ' || s[e - 1] == '\t' || s[e - 1] == '\n' || s[e - 1] == '\r')) --e;
    return s.substr(b, e - b);
}
bool starts_with(const std::string& s, const char* p) { size_t n = 0; while (p[n]) ++n; return s.size() >= n && s.compare(0, n, p) == 0; }

// Rust `f32 as u32` (saturating, NaN -> 0)
uint32_t f2u32(float f) { if (!(f > 0)) return 0; if (f >= 4294967040.0f) return 0xFFFFFFFFu; return static_cast<uint32_t>(f); }

void channel_and_sfx(CaptionCategory category, std::string& channel, std::string& sfx) {
    channel = is_radio_category(category) ? "RADIO" : "LOCAL";
    switch (category) {
        case CaptionCategory::Emergency: sfx = "emergency"; break;
        case CaptionCategory::Radio: case CaptionCategory::GroundCrew: sfx = "radio"; break;
        default: sfx = "local"; break;
    }
}

} // namespace

SpeakerKind infer_speaker_kind(const std::string& speaker, CaptionCategory category) {
    switch (category) {
        case CaptionCategory::Colleague: return SpeakerKind::Colleague;
        case CaptionCategory::GroundCrew: return SpeakerKind::Ground;
        case CaptionCategory::Environment: case CaptionCategory::System: return SpeakerKind::Other;
        case CaptionCategory::Radio: case CaptionCategory::Emergency: {
            std::string s = lower(trim(speaker));
            static const char* const CONTROLLERS[] = {"tower", "ground", "atis", "controller", "approach", "departure", "clearance", "you", "atc"};
            bool ctrl = false;
            for (const char* c : CONTROLLERS) if (s == c) ctrl = true;
            if (ctrl || starts_with(s, "tower ") || starts_with(s, "ground ")) return SpeakerKind::Controller;
            if (starts_with(s, "ops ") || starts_with(s, "ramp") || starts_with(s, "tug") || starts_with(s, "arff") || starts_with(s, "fire")) return SpeakerKind::Ground;
            return SpeakerKind::Pilot;
        }
    }
    return SpeakerKind::Pilot;
}

std::string voice_key_for(const std::string& speaker, SpeakerKind kind) {
    std::string s = lower(trim(speaker));
    switch (kind) {
        case SpeakerKind::Controller: return "controller";
        case SpeakerKind::Pilot: {
            std::vector<std::string> parts; std::string cur;
            for (char c : s) {
                if (c == ' ' || c == '\t' || c == '\n' || c == '\r') { if (!cur.empty()) { parts.push_back(cur); cur.clear(); } }
                else cur += c;
            }
            if (!cur.empty()) parts.push_back(cur);
            while (!parts.empty() && (parts.back() == "heavy" || parts.back() == "super")) parts.pop_back();
            std::string j;
            for (size_t i = 0; i < parts.size(); ++i) { if (i) j += ' '; j += parts[i]; }
            return "pilot:" + j;
        }
        case SpeakerKind::Ground: return "ground:" + s;
        case SpeakerKind::Colleague: return "colleague:" + s;
        case SpeakerKind::Other: return "other:" + s;
    }
    return "other:" + s;
}

float estimate_speech_s(const std::string& text, SpeakerKind kind) {
    float word_s, digit_s;
    switch (kind) {
        case SpeakerKind::Controller: word_s = 0.345f; digit_s = 0.40f; break;
        case SpeakerKind::Pilot: word_s = 0.31f; digit_s = 0.36f; break;
        default: word_s = 0.33f; digit_s = 0.38f; break;
    }
    float t = 0.0f;
    for (const SpeechItem& it : speech_normalise(text)) {
        switch (it.kind) {
            case SpeechItem::Kind::Word: t += speech_is_digit_word(it.tok) ? digit_s : word_s; break;
            case SpeechItem::Kind::Comma: t += 0.14f; break;
            case SpeechItem::Kind::Sentence: t += 0.32f; break;
        }
    }
    return std::max(t, 0.4f);
}

float CaptionQueue::rand01() {
    if (rng_state_ == 0) rng_state_ = 0x9E3779B97F4A7C15ULL;
    uint64_t x = rng_state_;
    x ^= x >> 12; x ^= x << 25; x ^= x >> 27;
    rng_state_ = x;
    return static_cast<float>((x * 0x2545F4914F6CDD1DULL) >> 40) / static_cast<float>(1ULL << 24);
}

void CaptionQueue::push(const std::string& speaker, const std::string& badge, CaptionCategory cat, const std::string& text, float duration_s, float sim_clock_min) {
    TxPriority prio = cat == CaptionCategory::Emergency ? TxPriority::Emergency : cat == CaptionCategory::Radio ? TxPriority::Routine : TxPriority::Chatter;
    TxRequest r(speaker, badge, cat, text);
    r.with_min_duration(duration_s).with_clock(sim_clock_min).with_priority(prio);
    submit(std::move(r));
}

void CaptionQueue::push_paced(const std::string& speaker, const std::string& badge, CaptionCategory cat, const std::string& text, float duration_s,
                              float sim_clock_min, bool urgent, bool /*do_interrupt*/) {
    TxPriority prio;
    if (cat == CaptionCategory::Emergency) prio = TxPriority::Emergency;
    else if (cat == CaptionCategory::Radio) prio = urgent ? TxPriority::Instruction : TxPriority::Routine;
    else prio = urgent ? TxPriority::Routine : TxPriority::Chatter;
    TxRequest r(speaker, badge, cat, text);
    r.with_min_duration(duration_s).with_clock(sim_clock_min).with_priority(prio);
    submit(std::move(r));
}

void CaptionQueue::push_exchange(const std::string& cs, const std::string& cb, const std::string& call, const std::string& ps, const std::string& pb,
                                 const std::string& readback, float sim_clock_min) {
    push_exchange_with(TxPriority::Instruction, 60.0f, cs, cb, call, ps, pb, readback, sim_clock_min);
}

void CaptionQueue::push_exchange_with(TxPriority prio, float ttl_s, const std::string& cs, const std::string& cb, const std::string& call,
                                      const std::string& ps, const std::string& pb, const std::string& readback, float sim_clock_min) {
    uint64_t chain = new_chain();
    TxRequest a(cs, cb, CaptionCategory::Radio, call);
    a.with_kind(SpeakerKind::Controller).with_priority(prio).with_clock(sim_clock_min).with_ttl(ttl_s).with_gap(0.4f).with_signal(0.97f).with_chain(chain, std::nullopt);
    submit(std::move(a));
    TxRequest b(ps, pb, CaptionCategory::Radio, readback);
    b.with_kind(SpeakerKind::Pilot).with_priority(prio).with_clock(sim_clock_min).with_ttl(ttl_s).with_chain(0, chain);
    submit(std::move(b));
}

void CaptionQueue::submit(TxRequest req) {
    const SpeakerKind kind = req.kind ? *req.kind : infer_speaker_kind(req.speaker, req.category);
    const bool spoken = req.category != CaptionCategory::System && !req.silent;
    if (req.category == CaptionCategory::System) {
        // UI feedback: shown at once, never voiced, not part of any channel
        PendingCaption p;
        p.speaker = std::move(req.speaker); p.badge = std::move(req.badge); p.category = req.category; p.text = std::move(req.text);
        p.duration_s = std::max(req.min_duration_s, 1.5f);
        p.sim_clock_min = req.sim_clock_min; p.urgent = true; p.kind = kind; p.priority = TxPriority::Urgent; p.spoken = false;
        p.gap_s = 0; p.enqueued_s = clock_s_; p.ttl_s = 0; p.seq = 0;
        emit(std::move(p));
        return;
    }
    const bool radio = is_radio_category(req.category);
    const TxPriority priority = req.priority ? *req.priority
        : req.category == CaptionCategory::Emergency ? TxPriority::Emergency
        : req.category == CaptionCategory::Radio ? TxPriority::Routine : TxPriority::Chatter;
    const float est = spoken ? estimate_speech_s(req.text, kind) : 1.5f;
    float duration_s;
    if (spoken) duration_s = std::max(std::max(est + 0.4f, std::min(req.min_duration_s, 3.0f)), 1.2f);
    else duration_s = std::max(req.min_duration_s, est + 0.4f);
    float ttl_s;
    if (req.ttl_s) ttl_s = *req.ttl_s;
    else switch (priority) {
        case TxPriority::Emergency: ttl_s = 40.0f; break;
        case TxPriority::Urgent: ttl_s = 30.0f; break;
        case TxPriority::Instruction: ttl_s = 45.0f; break;
        case TxPriority::Routine: ttl_s = 20.0f; break;
        default: ttl_s = 14.0f; break;
    }
    float gap_s;
    if (req.gap_s) gap_s = *req.gap_s;
    else if (!radio) gap_s = rand_range(0.6f, 1.4f);
    else if (priority == TxPriority::Emergency) gap_s = rand_range(0.3f, 0.5f);
    else if (kind == SpeakerKind::Controller) gap_s = rand_range(0.4f, 0.7f);
    else if (kind == SpeakerKind::Pilot && req.chain_follow) gap_s = rand_range(0.7f, 1.2f);   // readback delay
    else if (kind == SpeakerKind::Pilot) gap_s = rand_range(0.5f, 1.1f);
    else gap_s = rand_range(0.6f, 1.2f);

    // identical text recently spoken by the same speaker: pilots do not repeat themselves word for word
    const uint64_t text_hash = hash_str(req.speaker + "|" + req.text);
    if (priority >= TxPriority::Routine && !req.chain_follow) {
        const float now = clock_s_;
        recent_.erase(std::remove_if(recent_.begin(), recent_.end(), [now](const std::pair<uint64_t, float>& r) { return !(now - r.second < 12.0f); }), recent_.end());
        for (const auto& r : recent_) if (r.first == text_hash) return;
    }
    std::optional<std::string> dedupe = req.dedupe;
    if (!dedupe && priority >= TxPriority::Routine) dedupe = req.speaker + "|" + req.badge;
    std::string voice_key = req.voice_key ? *req.voice_key : voice_key_for(req.speaker, kind);
    ++seq_;
    PendingCaption p;
    p.speaker = std::move(req.speaker); p.badge = std::move(req.badge); p.category = req.category; p.text = std::move(req.text);
    p.duration_s = duration_s; p.sim_clock_min = req.sim_clock_min; p.urgent = priority <= TxPriority::Instruction; p.kind = kind;
    p.voice_key = std::move(voice_key); p.priority = priority; p.spoken = spoken; p.signal = req.signal; p.gap_s = gap_s;
    p.enqueued_s = clock_s_; p.ttl_s = ttl_s; p.dedupe = dedupe;
    if (req.chain_lead && *req.chain_lead != 0) p.chain_lead = req.chain_lead;
    p.chain_follow = req.chain_follow; p.seq = seq_;

    // same speaker already waiting with the same kind of message: the newer text replaces the older one
    if (p.dedupe) {
        for (PendingCaption& q : pending) {
            if (q.dedupe && *q.dedupe == *p.dedupe && is_radio_category(q.category) == radio) {
                q.text = std::move(p.text); q.duration_s = p.duration_s; q.enqueued_s = clock_s_;
                return;
            }
        }
    }
    // cap the queue: drop the oldest non-urgent message first
    const size_t cap = radio ? MAX_RADIO_PENDING : MAX_LOCAL_PENDING;
    for (;;) {
        size_t count = 0;
        for (const PendingCaption& q : pending) if (is_radio_category(q.category) == radio) ++count;
        if (count < cap) break;
        int victim = -1;
        for (size_t i = 0; i < pending.size(); ++i) {
            const PendingCaption& q = pending[i];
            if (is_radio_category(q.category) != radio) continue;
            if (victim < 0) { victim = static_cast<int>(i); continue; }
            const PendingCaption& cur = pending[static_cast<size_t>(victim)];
            // Rust max_by(priority, then reversed seq): last maximal element wins; keys are unique so ties cannot happen
            bool greater = q.priority > cur.priority || (q.priority == cur.priority && q.seq < cur.seq);
            if (greater) victim = static_cast<int>(i);
        }
        if (victim >= 0) {
            TxPriority vp = pending[static_cast<size_t>(victim)].priority;
            if (vp >= TxPriority::Routine || p.priority < vp) { pending.erase(pending.begin() + victim); continue; }
        }
        return;   // everything queued is more important than the newcomer
    }
    pending.push_back(std::move(p));
}

void CaptionQueue::emit(PendingCaption p) {
    ++next_id;
    uint32_t mins = f2u32(p.sim_clock_min) % 1440u;
    uint32_t hh = mins / 60, mm = mins % 60;
    std::string channel, sfx;
    channel_and_sfx(p.category, channel, sfx);
    if (p.category != CaptionCategory::System) {
        if (channel == "RADIO") radio_idle_s = 0.0f; else local_idle_s = 0.0f;
    }
    chain_expect_ = p.chain_lead;
    if (p.spoken) {
        recent_.emplace_back(hash_str(p.speaker + "|" + p.text), clock_s_);
        while (recent_.size() > 24) recent_.pop_front();
    }
    CaptionEntry e;
    e.id = next_id; e.speaker = p.speaker; e.badge = p.badge; e.channel = channel; e.sfx_kind = sfx; e.interrupted = false;
    e.category = p.category; e.text = p.text; e.remaining_s = p.duration_s; e.total_s = p.duration_s;
    char buf[16]; std::snprintf(buf, sizeof buf, "%02u:%02uZ", hh, mm); e.timestamp_str = buf;
    e.speaker_kind = p.kind; e.voice_key = p.voice_key; e.priority = p.priority; e.spoken = p.spoken;
    if (p.spoken) {
        StartedTx s;
        s.id = e.id; s.speaker = p.speaker; s.badge = p.badge; s.text = p.text; s.category = p.category; s.channel = channel;
        s.speaker_kind = p.kind; s.voice_key = p.voice_key; s.priority = p.priority; s.signal = p.signal; s.est_duration_s = p.duration_s;
        started.push_back(std::move(s));
        if (started.size() > MAX_STARTED) started.erase(started.begin(), started.begin() + static_cast<long>(started.size() - MAX_STARTED));
    }
    while (active.size() >= MAX_ACTIVE) {
        // never evict a speaking caption while a silent one can go instead
        size_t idx = 0;
        for (size_t i = 0; i < active.size(); ++i) if (!active[i].spoken) { idx = i; break; }
        active.erase(active.begin() + static_cast<long>(idx));
    }
    active.push_back(e);
    history.push_front(std::move(e));
    while (history.size() > 80) history.pop_back();
}

std::vector<StartedTx> CaptionQueue::take_started() {
    std::vector<StartedTx> v;
    v.swap(started);
    return v;
}

void CaptionQueue::set_spoken_duration(uint64_t id, float speech_s) {
    float total = std::max(speech_s + SPEECH_TAIL_S, 0.5f);
    for (CaptionEntry& c : active) {
        if (c.id == id) {
            float elapsed = std::max(c.total_s - c.remaining_s, 0.0f);
            c.total_s = total;
            c.remaining_s = std::max(total - elapsed, 0.05f);
            break;
        }
    }
    for (CaptionEntry& h : history) if (h.id == id) { h.total_s = total; break; }
}

bool CaptionQueue::radio_busy() const {
    for (const CaptionEntry& c : active) if (c.channel == "RADIO" && c.remaining_s > 0.0f) return true;
    return false;
}

int CaptionQueue::pick_next(bool radio) const {
    int best = -1;
    for (size_t i = 0; i < pending.size(); ++i) {
        const PendingCaption& p = pending[i];
        if (is_radio_category(p.category) != radio) continue;
        if (best < 0) { best = static_cast<int>(i); continue; }
        const PendingCaption& b = pending[static_cast<size_t>(best)];
        if (p.priority < b.priority || (p.priority == b.priority && p.seq < b.seq)) best = static_cast<int>(i);
    }
    if (best < 0) return -1;
    if (chain_expect_ && pending[static_cast<size_t>(best)].priority != TxPriority::Emergency) {
        for (size_t i = 0; i < pending.size(); ++i)
            if (pending[i].chain_follow && *pending[i].chain_follow == *chain_expect_ && is_radio_category(pending[i].category) == radio) return static_cast<int>(i);
    }
    return best;
}

void CaptionQueue::try_launch(bool radio) {
    for (const CaptionEntry& c : active) if ((c.channel == "RADIO") == radio && c.category != CaptionCategory::System) return;   // busy
    float idle = radio ? radio_idle_s : local_idle_s;
    int i = pick_next(radio);
    if (i >= 0 && idle >= pending[static_cast<size_t>(i)].gap_s) {
        PendingCaption p = std::move(pending[static_cast<size_t>(i)]);
        pending.erase(pending.begin() + i);
        emit(std::move(p));
    }
}

void CaptionQueue::tick(float dt) {
    if (!idle_primed_) {
        // channels start quiet: the first caller does not have to wait for a gap
        idle_primed_ = true; radio_idle_s = 10.0f; local_idle_s = 10.0f;
    }
    clock_s_ += dt;
    for (CaptionEntry& c : active) c.remaining_s -= dt;
    active.erase(std::remove_if(active.begin(), active.end(), [](const CaptionEntry& c) { return !(c.remaining_s > 0.0f); }), active.end());

    bool radio_busy_now = false, local_busy = false;
    for (const CaptionEntry& c : active) {
        if (c.category == CaptionCategory::System) continue;
        if (c.channel == "RADIO") radio_busy_now = true; else if (c.channel == "LOCAL") local_busy = true;
    }
    if (radio_busy_now) radio_idle_s = 0.0f; else radio_idle_s += dt;
    if (local_busy) local_idle_s = 0.0f; else local_idle_s += dt;

    // stale messages are given up on (the pilot would have repeated or the moment has passed)
    const float now = clock_s_;
    pending.erase(std::remove_if(pending.begin(), pending.end(), [now](const PendingCaption& p) { return !(now - p.enqueued_s <= p.ttl_s); }), pending.end());
    if (chain_expect_) {
        bool has = false;
        for (const PendingCaption& p : pending) if (p.chain_follow && *p.chain_follow == *chain_expect_) { has = true; break; }
        if (!has) chain_expect_.reset();
    }
    try_launch(true);
    try_launch(false);
}

} // namespace dfl
