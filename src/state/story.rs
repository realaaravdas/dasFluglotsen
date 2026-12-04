use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WeatherType {
    Clear,
    Cloudy,
    Rain,
    Fog,
    Snow,
    Thunderstorm,
    WindShear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShiftPeriod {
    Morning,   // 06:00 - 14:00
    Afternoon, // 14:00 - 22:00
    Night,     // 22:00 - 06:00
}

#[derive(Debug, Clone)]
pub struct StoryChapter {
    pub chapter_num: u8,
    pub title: &'static str,
    pub airport_icao: &'static str,
    pub briefing: &'static str,
    pub target_movements: u32,
    pub start_hour: f32,
    pub initial_weather: WeatherType,
    pub scripted_disaster: Option<&'static str>,
    pub reward_budget: u32,
    pub intro_captions: &'static [(&'static str, &'static str, &'static str)],
    pub completion_caption: &'static str,
}

pub static STORY_CHAPTERS: &[StoryChapter] = &[
    StoryChapter {
        chapter_num: 1,
        title: "Chapter 1: Arctic Dawn",
        airport_icao: "ESUP",
        briefing: "Welcome to Pajala in Swedish Lapland. Ride the elevator up to the timber tower cab, brew coffee, open your ATC Computer, and guide 4 movements beneath the Northern Lights.",
        target_movements: 4,
        start_hour: 5.4,
        initial_weather: WeatherType::Clear,
        scripted_disaster: None,
        reward_budget: 650,
        intro_captions: &[
            ("Lukas Lindqvist", "SUPERVISOR", "Morning, rookie! Grab the elevator up to the cab — coffee's still hot on the counter."),
            ("Astrid Berg", "GROUND", "We've got Nordic commuters inbound beneath the Aurora. Open your Yosemite ATC Console when ready."),
        ],
        completion_caption: "Pajala shift complete! Eurocontrol noticed your calm spacing — next stop: Southern California.",
    },
    StoryChapter {
        chapter_num: 2,
        title: "Chapter 2: Bayfront Squeeze",
        airport_icao: "KSAN",
        briefing: "San Diego's single runway handles nonstop traffic over downtown rooftops. Sequence 6 arrivals & departures without a single go-around collision.",
        target_movements: 6,
        start_hour: 10.5,
        initial_weather: WeatherType::Cloudy,
        scripted_disaster: Some("DroppedBagRunway"),
        reward_budget: 900,
        intro_captions: &[
            ("Marcus Vance", "LOCAL", "Welcome to Lindbergh Field! One runway, zero margin for hesitation."),
            ("Ramp Ops", "GROUND", "Heads up: baggage cart #4 looks overloaded near the crosswind taxiway today."),
        ],
        completion_caption: "San Diego cleared cleanly! You're cleared for Alpine winter operations in Switzerland.",
    },
    StoryChapter {
        chapter_num: 3,
        title: "Chapter 3: Alpine Crosswinds",
        airport_icao: "LSGG",
        briefing: "Winter snowstorm over Lake Geneva! Route departing ski charters through the De-Icing Pad before takeoff and handle 6 movements safely.",
        target_movements: 6,
        start_hour: 15.8,
        initial_weather: WeatherType::Snow,
        scripted_disaster: None,
        reward_budget: 1200,
        intro_captions: &[
            ("Elena Meier", "GROUND", "Heavy Alpine snow moving over Mont Blanc. Departures need glycol de-icing before lining up on Runway 22."),
            ("Swiss 2814", "PILOT", "Geneva Tower, Swiss 2814 ready for pushback and de-icing."),
        ],
        completion_caption: "Magnifique! Your winter ops earned a transfer to San Francisco Bay.",
    },
    StoryChapter {
        chapter_num: 4,
        title: "Chapter 4: Dual Approaches",
        airport_icao: "KSFO",
        briefing: "Manage SFO's famous simultaneous parallel landings on 28L and 28R as Pacific marine fog rolls across the Bay. Complete 8 movements.",
        target_movements: 8,
        start_hour: 17.5,
        initial_weather: WeatherType::Fog,
        scripted_disaster: Some("MedicalEmergency"),
        reward_budget: 1500,
        intro_captions: &[
            ("Hannah Cho", "LOCAL", "Marine layer is hugging the Golden Gate. Pair heavies onto 28R and narrowbodies onto 28L!"),
            ("United 889", "PILOT", "San Francisco Tower, United 889 Heavy established on 28R, parallel traffic in sight."),
        ],
        completion_caption: "SFO mastery achieved! Pack your binoculars — you've been requested in Kowloon, Hong Kong.",
    },
    StoryChapter {
        chapter_num: 5,
        title: "Chapter 5: Checkerboard Heartbeat",
        airport_icao: "VHHX",
        briefing: "Legendary Kai Tak Airport! Guide widebodies skimming past active Kowloon apartment buildings, banking 47° off Checkerboard Hill onto Runway 13 during squalls.",
        target_movements: 8,
        start_hour: 19.2,
        initial_weather: WeatherType::Rain,
        scripted_disaster: Some("Microburst"),
        reward_budget: 1850,
        intro_captions: &[
            ("Kenji Leung", "SUPERVISOR", "Welcome to Kai Tak! Watch the Kowloon high-rises light up — keep spacing tight before the Checkerboard turn."),
            ("Cathay 251", "PILOT", "Kai Tak Tower, Cathay 251 Heavy visual on the Checkerboard, banking hard right for 13!"),
        ],
        completion_caption: "Unbelievable airmanship at Kai Tak! London Heathrow wants you on the Visual Control Room console.",
    },
    StoryChapter {
        chapter_num: 6,
        title: "Chapter 6: Imperial Rush",
        airport_icao: "EGLL",
        briefing: "Peak transatlantic arrival bank at London Heathrow! Manage dual runways 27L/R and use your tower Light Gun if an aircraft loses radio.",
        target_movements: 9,
        start_hour: 7.5,
        initial_weather: WeatherType::Cloudy,
        scripted_disaster: Some("RadioBlackout"),
        reward_budget: 2300,
        intro_captions: &[
            ("Oliver Bennett", "LOCAL", "Cheers, controller! Speedbird heavies inbound on 27R — grab the Light Gun if anyone goes NORDO!"),
            ("Speedbird 117", "PILOT", "Heathrow Tower, Speedbird 117 Super requesting pushback from Terminal 5."),
        ],
        completion_caption: "Heathrow perfected! One final shift awaits at the world's busiest hub: Atlanta.",
    },
    StoryChapter {
        chapter_num: 7,
        title: "Chapter 7: The Golden Shift (Finale)",
        airport_icao: "KATL",
        briefing: "The Grand Finale at Atlanta! Coordinate five parallel runways, take the airside shuttle to the South Tower, and bring an engine-fire heavy safely home through a thunderstorm.",
        target_movements: 10,
        start_hour: 18.0,
        initial_weather: WeatherType::Thunderstorm,
        scripted_disaster: Some("EngineFire"),
        reward_budget: 5000,
        intro_captions: &[
            ("Chief Davis", "SUPERVISOR", "This is your graduation shift, Fluglotse. Handle ATL's five runways — and try the shuttle to South Tower!"),
            ("Delta 104", "PILOT", "Atlanta Tower, Delta 104 Heavy inbound 09L, lightning visible south of the field."),
        ],
        completion_caption: "CONGRATULATIONS! You are promoted to Chief Air Traffic Controller! All 28 airports (and Berlin Tempelhof!) are now unlocked!",
    },
];

pub fn get_chapter(num: u8) -> Option<&'static StoryChapter> {
    STORY_CHAPTERS.iter().find(|c| c.chapter_num == num)
}
