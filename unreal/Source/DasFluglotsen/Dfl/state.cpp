#include "Dfl/state.h"
#include <cmath>
#include <cstdio>

#define DFL_EM "\xE2\x80\x94"   // em dash

namespace dfl {

const char* game_mode_name(GameMode m) {
    switch (m) { case GameMode::Landing: return "Landing"; case GameMode::Story: return "Story"; case GameMode::Freeform: return "Freeform"; }
    return "Landing";
}

const char* difficulty_name(const Difficulty& d) {
    const float l = d.level;
    if (l < 0.2f) return "Trainee";
    if (l < 0.45f) return "Controller";
    if (l < 0.7f) return "Senior Controller";
    if (l < 0.9f) return "Supervisor";
    return "Realistic Hell";
}

PlayerProfile::PlayerProfile() {
    for (const char* icao : {"ESUP", "KSAN", "EGSS", "EDDI", "LSGG"}) unlocked_airports.insert(icao);
}

uint8_t PlayerProfile::upgrade_level(UpgradeId id) const {
    auto it = upgrades.find(id);
    return it == upgrades.end() ? 0 : it->second;
}

const char* rank_for(uint32_t xp, bool story_completed) {
    if (story_completed || xp >= 6000) return "Chief Air Traffic Controller";
    if (xp >= 3500) return "Senior Tower Supervisor";
    if (xp >= 1800) return "Lead Approach Controller";
    if (xp >= 700) return "Certified Local Controller";
    return "Trainee Controller";
}

void PlayerProfile::update_rank() { rank = rank_for(xp, story_completed); }

namespace {
uint32_t f2u32(float f) { if (!(f > 0)) return 0; if (f >= 4294967040.0f) return 0xFFFFFFFFu; return static_cast<uint32_t>(f); }
}

void GameState::log_event(LogKind kind, const std::string& callsign, const std::string& text) {
    const uint32_t h = f2u32(time_of_day_hours) % 24u;
    const float fract = time_of_day_hours - std::trunc(time_of_day_hours);
    const uint32_t m = f2u32(fract * 60.0f);
    const uint32_t sec = f2u32(time_of_day_hours * 3600.0f) % 60u;
    char buf[32]; std::snprintf(buf, sizeof buf, "%02u:%02u:%02uZ", h, m, sec);
    LogEntry e; e.clock = buf; e.kind = kind; e.callsign = callsign; e.text = text;
    log.push_back(std::move(e));
    if (log.size() > 600) log.erase(log.begin(), log.begin() + 100);
}

void GameState::push_caption(const std::string& speaker, const std::string& badge, CaptionCategory cat, const std::string& text, float duration_s) {
    captions.push(speaker, badge, cat, text, duration_s, sim_clock_min());
}

void GameState::push_paced_caption(const std::string& speaker, const std::string& badge, CaptionCategory cat, const std::string& text, float duration_s,
                                   bool urgent, bool do_interrupt) {
    captions.push_paced(speaker, badge, cat, text, duration_s, sim_clock_min(), urgent, do_interrupt);
}

void GameState::brief_player(const std::string& icao) {
    log.clear();
    stats = ShiftStats();
    log_event(LogKind::Info, "", "Shift started at " + icao + " " DFL_EM " you are the tower.");
    log_event(LogKind::Info, "", "Nothing moves without you: clear arrivals to land, approve taxi & pushback, line up and clear departures.");
    log_event(LogKind::Info, "", "Open the ATC computer [Tab] \xE2\x86\x92 STARS Radar / Flight Strips to answer pilots. Ignored aircraft cost reputation.");
    push_paced_caption("Watch Supervisor", "BRIEFING", CaptionCategory::System,
                       "Your shift: answer every pilot call. Press [Tab] for the ATC computer " DFL_EM " clear landings, taxi, pushback and takeoffs. Aircraft will not move on their own.", 9.0f, false, false);
}

bool GameState::toggle_swearing() {
    const bool next = !profile.swearing_enabled;
    profile.swearing_enabled = next;
    chat_engine.swearing_enabled = next;
    push_caption("ATC Settings", next ? "SWEAR ON" : "CLEAN", CaptionCategory::System,
                 next ? "Swearing: ON " DFL_EM " pilots, ramp crew & cab staff will swear when things go bad."
                      : "Swearing: OFF " DFL_EM " strict clean ICAO radio phraseology enabled.", 3.5f);
    return next;
}

void GameState::advance_atis() {
    int idx = static_cast<int>(static_cast<unsigned char>(atis_letter)) - 'A';
    if (idx < 0) idx = 0;                     // saturating_sub
    atis_letter = static_cast<char>('A' + (idx + 1) % 26);
    switch (weather) {
        case WeatherType::Thunderstorm: altimeter_inhg = 29.64f; break;
        case WeatherType::Rain: case WeatherType::WindShear: altimeter_inhg = 29.82f; break;
        case WeatherType::Snow: altimeter_inhg = 29.89f; break;
        case WeatherType::Fog: altimeter_inhg = 30.04f; break;
        case WeatherType::Cloudy: altimeter_inhg = 30.01f; break;
        case WeatherType::Clear: altimeter_inhg = 30.14f; break;
    }
}

void GameState::start_story_chapter(uint8_t chapter_num) {
    const StoryChapter* chp = get_chapter(chapter_num);
    if (!chp) chp = &story_chapters()[0];
    const StoryChapter& ch = *chp;
    mode = GameMode::Story;
    profile.story_chapter = ch.chapter_num;
    profile.unlocked_airports.insert(ch.airport_icao);
    current_airport = ch.airport_icao;
    current_tower_idx = 0;
    time_of_day_hours = ch.start_hour;
    weather = ch.initial_weather;
    shift_movements = 0;
    shift_elapsed_s = 0.0f;
    story_ending_triggered = false;
    captions.active.clear();
    push_caption(ch.title, "STORY", CaptionCategory::System, ch.briefing, 8.0f);
    for (const IntroCaption& ic : ch.intro_captions) push_caption(ic.speaker, ic.badge, CaptionCategory::Colleague, ic.text, 6.5f);
}

void GameState::start_freeform(const std::string& icao, std::optional<float> hour, std::optional<WeatherType> w) {
    mode = GameMode::Freeform;
    profile.unlocked_airports.insert(icao);
    current_airport = icao;
    current_tower_idx = 0;
    if (hour) {
        float r = std::fmod(*hour, 24.0f);     // Rust rem_euclid
        if (r < 0.0f) r += 24.0f;
        time_of_day_hours = r;
    }
    if (w) weather = *w;
    shift_movements = 0;
    shift_elapsed_s = 0.0f;
    push_caption("ATC Tower", icao, CaptionCategory::System,
                 "Freeform shift initialized at " + icao + ". Press [E] on the computer or [Tab] for Radar.", 6.0f);
}

void GameState::record_movement(bool is_landing) {
    ++shift_movements;
    if (is_landing) ++profile.total_landings; else ++profile.total_takeoffs;
    profile.xp += 120;
    profile.budget += 220;
    profile.reputation = std::fmin(profile.reputation + 0.8f, 100.0f);
    profile.update_rank();

    if (mode == GameMode::Story && !story_ending_triggered) {
        if (const StoryChapter* ch = get_chapter(profile.story_chapter)) {
            if (shift_movements >= ch->target_movements) {
                profile.budget += ch->reward_budget;
                profile.xp += 350;
                profile.update_rank();
                push_caption("Career Update", "PROMOTION", CaptionCategory::System, ch->completion_caption, 9.0f);
                if (ch->chapter_num >= STORY_FINAL_CHAPTER) {
                    profile.story_completed = true;
                    story_ending_triggered = true;
                    profile.update_rank();
                    for (const std::string& icao : airport_catalogue) profile.unlocked_airports.insert(icao);   // unlock all on completion
                } else {
                    start_story_chapter(static_cast<uint8_t>(ch->chapter_num + 1));
                }
            }
        }
    }
}

UpgradeResult GameState::buy_upgrade(UpgradeId id) {
    UpgradeResult r;
    const uint8_t lvl = profile.upgrade_level(id);
    std::optional<uint32_t> cost = upgrade_cost(id, lvl);
    if (!cost) { r.error = "Upgrade already at max level"; return r; }
    if (profile.budget < *cost) { r.error = "Need $" + std::to_string(*cost) + " (have $" + std::to_string(profile.budget) + ")"; return r; }
    profile.budget -= *cost;
    const uint8_t new_lvl = static_cast<uint8_t>(lvl + 1);
    profile.upgrades[id] = new_lvl;
    push_caption("Procurement", "UPGRADE", CaptionCategory::System, std::string("Installed ") + upgrade_id_name(id) + " Level " + std::to_string(new_lvl) + "!", 5.0f);
    r.ok = true; r.level = new_lvl;
    return r;
}

OpResult GameState::unlock_or_transfer_airport(const std::string& icao, const AirportDef* ap) {
    OpResult r;
    if (!ap) { r.ok = false; r.error = "Unknown airport " + icao; return r; }
    if (profile.unlocked_airports.find(ap->icao) == profile.unlocked_airports.end()) {
        const uint32_t cost = static_cast<uint32_t>(ap->unlock_cost);
        if (mode == GameMode::Freeform && profile.budget >= cost) {
            profile.budget -= cost;
            profile.unlocked_airports.insert(ap->icao);
        } else if (mode == GameMode::Freeform) {
            r.ok = false; r.error = "Need $" + std::to_string(cost) + " to unlock " + ap->icao + " (or enable sandbox transfer)"; return r;
        } else {
            r.ok = false; r.error = "Complete Story chapters to unlock this airport!"; return r;
        }
    }
    current_airport = ap->icao;
    current_tower_idx = 0;
    shift_movements = 0;
    shift_elapsed_s = 0.0f;
    push_caption("Transfer Complete", ap->icao, CaptionCategory::System,
                 "Transferred to " + ap->name + " (" + ap->city + ") " DFL_EM " " + ap->famous_for, 7.0f);
    return r;
}

} // namespace dfl
