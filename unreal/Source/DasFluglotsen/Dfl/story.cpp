#include "Dfl/story.h"

#define DFL_EM "\xE2\x80\x94"     // em dash (explicit bytes: independent of the compiler's source charset)
#define DFL_DEG "\xC2\xB0"        // degree sign

namespace dfl {

ShiftPeriod shift_period_for_hour(float hour) {
    if (hour >= 6.0f && hour < 14.0f) return ShiftPeriod::Morning;
    if (hour >= 14.0f && hour < 22.0f) return ShiftPeriod::Afternoon;
    return ShiftPeriod::Night;
}

const char* weather_name(WeatherType w) {
    switch (w) {
        case WeatherType::Clear: return "Clear";
        case WeatherType::Cloudy: return "Cloudy";
        case WeatherType::Rain: return "Rain";
        case WeatherType::Fog: return "Fog";
        case WeatherType::Snow: return "Snow";
        case WeatherType::Thunderstorm: return "Thunderstorm";
        case WeatherType::WindShear: return "WindShear";
    }
    return "Clear";
}

bool weather_from_name(const std::string& s, WeatherType& out) {
    static const WeatherType all[] = {WeatherType::Clear, WeatherType::Cloudy, WeatherType::Rain, WeatherType::Fog, WeatherType::Snow, WeatherType::Thunderstorm, WeatherType::WindShear};
    for (WeatherType w : all) if (s == weather_name(w)) { out = w; return true; }
    return false;
}

const char* shift_name(ShiftPeriod s) {
    switch (s) {
        case ShiftPeriod::Morning: return "Morning";
        case ShiftPeriod::Afternoon: return "Afternoon";
        case ShiftPeriod::Night: return "Night";
    }
    return "Morning";
}

bool shift_from_name(const std::string& s, ShiftPeriod& out) {
    for (ShiftPeriod p : {ShiftPeriod::Morning, ShiftPeriod::Afternoon, ShiftPeriod::Night}) if (s == shift_name(p)) { out = p; return true; }
    return false;
}

const std::vector<StoryChapter>& story_chapters() {
    static const std::vector<StoryChapter> chapters = [] {
        std::vector<StoryChapter> v;
        {
            StoryChapter c; c.chapter_num = 1; c.title = "Chapter 1: Arctic Dawn"; c.airport_icao = "ESUP";
            c.briefing = "Welcome to Pajala in Swedish Lapland. Ride the elevator up to the timber tower cab, brew coffee, open your ATC Computer, and guide 4 movements beneath the Northern Lights.";
            c.target_movements = 4; c.start_hour = 5.4f; c.initial_weather = WeatherType::Clear; c.scripted_disaster = nullptr; c.reward_budget = 650;
            c.intro_captions = {
                {"Lukas Lindqvist", "SUPERVISOR", "Morning, rookie! Grab the elevator up to the cab " DFL_EM " coffee's still hot on the counter."},
                {"Astrid Berg", "GROUND", "We've got Nordic commuters inbound beneath the Aurora. Open your Yosemite ATC Console when ready."}};
            c.completion_caption = "Pajala shift complete! Eurocontrol noticed your calm spacing " DFL_EM " next stop: Southern California.";
            v.push_back(c);
        }
        {
            StoryChapter c; c.chapter_num = 2; c.title = "Chapter 2: Bayfront Squeeze"; c.airport_icao = "KSAN";
            c.briefing = "San Diego's single runway handles nonstop traffic over downtown rooftops. Sequence 6 arrivals & departures without a single go-around collision.";
            c.target_movements = 6; c.start_hour = 10.5f; c.initial_weather = WeatherType::Cloudy; c.scripted_disaster = "DroppedBagRunway"; c.reward_budget = 900;
            c.intro_captions = {
                {"Marcus Vance", "LOCAL", "Welcome to Lindbergh Field! One runway, zero margin for hesitation."},
                {"Ramp Ops", "GROUND", "Heads up: baggage cart #4 looks overloaded near the crosswind taxiway today."}};
            c.completion_caption = "San Diego cleared cleanly! You're cleared for Alpine winter operations in Switzerland.";
            v.push_back(c);
        }
        {
            StoryChapter c; c.chapter_num = 3; c.title = "Chapter 3: Alpine Crosswinds"; c.airport_icao = "LSGG";
            c.briefing = "Winter snowstorm over Lake Geneva! Route departing ski charters through the De-Icing Pad before takeoff and handle 6 movements safely.";
            c.target_movements = 6; c.start_hour = 15.8f; c.initial_weather = WeatherType::Snow; c.scripted_disaster = nullptr; c.reward_budget = 1200;
            c.intro_captions = {
                {"Elena Meier", "GROUND", "Heavy Alpine snow moving over Mont Blanc. Departures need glycol de-icing before lining up on Runway 22."},
                {"Swiss 2814", "PILOT", "Geneva Tower, Swiss 2814 ready for pushback and de-icing."}};
            c.completion_caption = "Magnifique! Your winter ops earned a transfer to San Francisco Bay.";
            v.push_back(c);
        }
        {
            StoryChapter c; c.chapter_num = 4; c.title = "Chapter 4: Dual Approaches"; c.airport_icao = "KSFO";
            c.briefing = "Manage SFO's famous simultaneous parallel landings on 28L and 28R as Pacific marine fog rolls across the Bay. Complete 8 movements.";
            c.target_movements = 8; c.start_hour = 17.5f; c.initial_weather = WeatherType::Fog; c.scripted_disaster = "MedicalEmergency"; c.reward_budget = 1500;
            c.intro_captions = {
                {"Hannah Cho", "LOCAL", "Marine layer is hugging the Golden Gate. Pair heavies onto 28R and narrowbodies onto 28L!"},
                {"United 889", "PILOT", "San Francisco Tower, United 889 Heavy established on 28R, parallel traffic in sight."}};
            c.completion_caption = "SFO mastery achieved! Pack your binoculars " DFL_EM " you've been requested in Kowloon, Hong Kong.";
            v.push_back(c);
        }
        {
            StoryChapter c; c.chapter_num = 5; c.title = "Chapter 5: Checkerboard Heartbeat"; c.airport_icao = "VHHX";
            c.briefing = "Legendary Kai Tak Airport! Guide widebodies skimming past active Kowloon apartment buildings, banking 47" DFL_DEG " off Checkerboard Hill onto Runway 13 during squalls.";
            c.target_movements = 8; c.start_hour = 19.2f; c.initial_weather = WeatherType::Rain; c.scripted_disaster = "Microburst"; c.reward_budget = 1850;
            c.intro_captions = {
                {"Kenji Leung", "SUPERVISOR", "Welcome to Kai Tak! Watch the Kowloon high-rises light up " DFL_EM " keep spacing tight before the Checkerboard turn."},
                {"Cathay 251", "PILOT", "Kai Tak Tower, Cathay 251 Heavy visual on the Checkerboard, banking hard right for 13!"}};
            c.completion_caption = "Unbelievable airmanship at Kai Tak! London Heathrow wants you on the Visual Control Room console.";
            v.push_back(c);
        }
        {
            StoryChapter c; c.chapter_num = 6; c.title = "Chapter 6: Imperial Rush"; c.airport_icao = "EGLL";
            c.briefing = "Peak transatlantic arrival bank at London Heathrow! Manage dual runways 27L/R and use your tower Light Gun if an aircraft loses radio.";
            c.target_movements = 9; c.start_hour = 7.5f; c.initial_weather = WeatherType::Cloudy; c.scripted_disaster = "RadioBlackout"; c.reward_budget = 2300;
            c.intro_captions = {
                {"Oliver Bennett", "LOCAL", "Cheers, controller! Speedbird heavies inbound on 27R " DFL_EM " grab the Light Gun if anyone goes NORDO!"},
                {"Speedbird 117", "PILOT", "Heathrow Tower, Speedbird 117 Super requesting pushback from Terminal 5."}};
            c.completion_caption = "Heathrow perfected! One final shift awaits at the world's busiest hub: Atlanta.";
            v.push_back(c);
        }
        {
            StoryChapter c; c.chapter_num = 7; c.title = "Chapter 7: The Golden Shift (Finale)"; c.airport_icao = "KATL";
            c.briefing = "The Grand Finale at Atlanta! Coordinate five parallel runways, take the airside shuttle to the South Tower, and bring an engine-fire heavy safely home through a thunderstorm.";
            c.target_movements = 10; c.start_hour = 18.0f; c.initial_weather = WeatherType::Thunderstorm; c.scripted_disaster = "EngineFire"; c.reward_budget = 5000;
            c.intro_captions = {
                {"Chief Davis", "SUPERVISOR", "This is your graduation shift, Fluglotse. Handle ATL's five runways " DFL_EM " and try the shuttle to South Tower!"},
                {"Delta 104", "PILOT", "Atlanta Tower, Delta 104 Heavy inbound 09L, lightning visible south of the field."}};
            c.completion_caption = "CONGRATULATIONS! You are promoted to Chief Air Traffic Controller! All 28 airports (and Berlin Tempelhof!) are now unlocked!";
            v.push_back(c);
        }
        return v;
    }();
    return chapters;
}

const StoryChapter* get_chapter(uint8_t num) {
    for (const StoryChapter& c : story_chapters()) if (c.chapter_num == num) return &c;
    return nullptr;
}

} // namespace dfl
