// Story chapters, shift periods, weather names. Port of src/state/story.rs (F-STORY-01).
#pragma once
#include "Dfl/sim_api.h"      // WeatherType (shared contract)
#include <cstdint>
#include <string>
#include <vector>

namespace dfl {

enum class ShiftPeriod {
    Morning,     // 06:00 - 14:00
    Afternoon,   // 14:00 - 22:00
    Night        // 22:00 - 06:00
};

/** Shift period for a time of day in hours (mirrors sim/environment.rs::shift_from_hour). */
ShiftPeriod shift_period_for_hour(float hour);

/** Rust `{:?}` names: "Clear", "Cloudy", "Rain", "Fog", "Snow", "Thunderstorm", "WindShear". */
const char* weather_name(WeatherType w);
bool weather_from_name(const std::string& s, WeatherType& out);
/** "Morning" / "Afternoon" / "Night". */
const char* shift_name(ShiftPeriod s);
bool shift_from_name(const std::string& s, ShiftPeriod& out);

struct IntroCaption { const char* speaker; const char* badge; const char* text; };

struct StoryChapter {
    uint8_t chapter_num = 0;
    const char* title = "";
    const char* airport_icao = "";
    const char* briefing = "";
    uint32_t target_movements = 0;
    float start_hour = 0;
    WeatherType initial_weather = WeatherType::Clear;
    const char* scripted_disaster = nullptr;     // "DroppedBagRunway", "MedicalEmergency", "Microburst", "RadioBlackout", "EngineFire" or null
    uint32_t reward_budget = 0;
    std::vector<IntroCaption> intro_captions;
    const char* completion_caption = "";
};

/** The seven chapters in order (chapter 7 = finale at KATL). */
const std::vector<StoryChapter>& story_chapters();
/** nullptr when num is not 1..7. */
const StoryChapter* get_chapter(uint8_t num);
constexpr uint8_t STORY_FINAL_CHAPTER = 7;

} // namespace dfl
