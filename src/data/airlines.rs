use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AircraftType {
    A320,
    B737,
    B777,
    B787,
    A350,
    A380,
    B747F,
    MD11F,
    E190,
    C172,
}

impl AircraftType {
    pub fn label(self) -> &'static str {
        match self {
            Self::A320 => "A320",
            Self::B737 => "B738",
            Self::B777 => "B77W",
            Self::B787 => "B789",
            Self::A350 => "A359",
            Self::A380 => "A388",
            Self::B747F => "B74F",
            Self::MD11F => "MD11",
            Self::E190 => "E190",
            Self::C172 => "C172",
        }
    }

    /// Name of the authored `.glb` model in assets/models.
    pub fn model_name(self) -> &'static str {
        match self {
            Self::A320 => "A320",
            Self::B737 => "B737",
            Self::B777 => "B777",
            Self::B787 => "B787",
            Self::A350 => "A350",
            Self::A380 => "A380",
            Self::B747F => "B747F",
            Self::MD11F => "MD11F",
            Self::E190 => "E190",
            Self::C172 => "C172",
        }
    }

    pub fn is_heavy(self) -> bool {
        matches!(self, Self::B777 | Self::B787 | Self::A350 | Self::A380 | Self::B747F | Self::MD11F)
    }

    pub fn is_super(self) -> bool {
        matches!(self, Self::A380)
    }

    pub fn approach_speed_kts(self) -> f32 {
        match self {
            Self::C172 => 68.0,
            Self::E190 => 126.0,
            Self::A320 | Self::B737 => 136.0,
            Self::B787 | Self::A350 => 142.0,
            Self::B777 | Self::A380 => 146.0,
            Self::B747F | Self::MD11F => 154.0,
        }
    }

    pub fn wingspan_m(self) -> f32 {
        match self {
            Self::C172 => 11.0,
            Self::E190 => 28.7,
            Self::A320 | Self::B737 => 35.8,
            Self::B787 => 60.1,
            Self::B777 | Self::A350 => 64.8,
            Self::B747F => 68.4,
            Self::MD11F => 51.7,
            Self::A380 => 79.8,
        }
    }

    pub fn length_m(self) -> f32 {
        match self {
            Self::C172 => 8.3,
            Self::E190 => 36.2,
            Self::A320 | Self::B737 => 38.5,
            Self::B787 => 62.8,
            Self::A350 => 66.8,
            Self::B777 => 73.9,
            Self::B747F => 76.3,
            Self::MD11F => 61.2,
            Self::A380 => 72.7,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RegionTag {
    US,
    UK,
    Sweden,
    Switzerland,
    Germany,
    India,
    ChinaHK,
    Global,
}

#[derive(Debug, Clone)]
pub struct AirlineDef {
    pub icao: &'static str,
    pub name: &'static str,
    pub callsign: &'static str,
    pub primary_rgb: [f32; 3],
    pub secondary_rgb: [f32; 3],
    pub tail_rgb: [f32; 3],
    pub is_cargo: bool,
    pub fleet: &'static [AircraftType],
    pub regions: &'static [RegionTag],
}

use AircraftType::*;
use RegionTag::*;

pub static AIRLINES: &[AirlineDef] = &[
    // --- United States Passenger ---
    AirlineDef {
        icao: "UAL", name: "United Airlines", callsign: "UNITED",
        primary_rgb: [0.95, 0.96, 0.98], secondary_rgb: [0.08, 0.25, 0.56], tail_rgb: [0.05, 0.28, 0.68],
        is_cargo: false, fleet: &[B737, A320, B777, B787], regions: &[US, Global],
    },
    AirlineDef {
        icao: "DAL", name: "Delta Air Lines", callsign: "DELTA",
        primary_rgb: [0.96, 0.96, 0.97], secondary_rgb: [0.07, 0.14, 0.34], tail_rgb: [0.76, 0.10, 0.20],
        is_cargo: false, fleet: &[A320, B737, A350, B777, E190], regions: &[US, Global],
    },
    AirlineDef {
        icao: "AAL", name: "American Airlines", callsign: "AMERICAN",
        primary_rgb: [0.82, 0.84, 0.87], secondary_rgb: [0.10, 0.24, 0.52], tail_rgb: [0.78, 0.14, 0.18],
        is_cargo: false, fleet: &[B737, A320, B777, B787, E190], regions: &[US, Global],
    },
    AirlineDef {
        icao: "SWA", name: "Southwest Airlines", callsign: "SOUTHWEST",
        primary_rgb: [0.12, 0.32, 0.72], secondary_rgb: [0.85, 0.18, 0.18], tail_rgb: [0.95, 0.72, 0.12],
        is_cargo: false, fleet: &[B737], regions: &[US],
    },
    AirlineDef {
        icao: "JBU", name: "JetBlue Airways", callsign: "JETBLUE",
        primary_rgb: [0.95, 0.96, 0.98], secondary_rgb: [0.05, 0.18, 0.45], tail_rgb: [0.09, 0.42, 0.78],
        is_cargo: false, fleet: &[A320, E190], regions: &[US, UK],
    },
    AirlineDef {
        icao: "ASA", name: "Alaska Airlines", callsign: "ALASKA",
        primary_rgb: [0.96, 0.97, 0.98], secondary_rgb: [0.05, 0.28, 0.44], tail_rgb: [0.08, 0.48, 0.55],
        is_cargo: false, fleet: &[B737, E190], regions: &[US],
    },
    AirlineDef {
        icao: "NKS", name: "Spirit Airlines", callsign: "SPIRIT WINGS",
        primary_rgb: [0.98, 0.84, 0.08], secondary_rgb: [0.10, 0.10, 0.12], tail_rgb: [0.98, 0.84, 0.08],
        is_cargo: false, fleet: &[A320], regions: &[US],
    },
    AirlineDef {
        icao: "FFT", name: "Frontier Airlines", callsign: "FRONTIER FLIGHT",
        primary_rgb: [0.95, 0.97, 0.95], secondary_rgb: [0.08, 0.48, 0.26], tail_rgb: [0.10, 0.54, 0.30],
        is_cargo: false, fleet: &[A320], regions: &[US],
    },
    AirlineDef {
        icao: "HAL", name: "Hawaiian Airlines", callsign: "HAWAIIAN",
        primary_rgb: [0.96, 0.95, 0.98], secondary_rgb: [0.45, 0.12, 0.48], tail_rgb: [0.58, 0.14, 0.56],
        is_cargo: false, fleet: &[A320, B787], regions: &[US],
    },
    AirlineDef {
        icao: "SKW", name: "SkyWest Airlines", callsign: "SKYWEST",
        primary_rgb: [0.95, 0.96, 0.98], secondary_rgb: [0.10, 0.26, 0.54], tail_rgb: [0.14, 0.36, 0.68],
        is_cargo: false, fleet: &[E190], regions: &[US],
    },
    AirlineDef {
        icao: "ACN", name: "Air Canada", callsign: "AIR CANADA",
        primary_rgb: [0.96, 0.96, 0.96], secondary_rgb: [0.08, 0.09, 0.11], tail_rgb: [0.80, 0.10, 0.15],
        is_cargo: false, fleet: &[A320, B737, B777, B787], regions: &[US, UK, Germany, ChinaHK],
    },
    // --- UK & Ireland ---
    AirlineDef {
        icao: "BAW", name: "British Airways", callsign: "SPEEDBIRD",
        primary_rgb: [0.96, 0.96, 0.98], secondary_rgb: [0.07, 0.16, 0.38], tail_rgb: [0.78, 0.11, 0.20],
        is_cargo: false, fleet: &[A320, B777, B787, A350, A380, E190], regions: &[UK, US, Global],
    },
    AirlineDef {
        icao: "VIR", name: "Virgin Atlantic", callsign: "VIRGIN",
        primary_rgb: [0.96, 0.95, 0.96], secondary_rgb: [0.76, 0.08, 0.22], tail_rgb: [0.82, 0.10, 0.24],
        is_cargo: false, fleet: &[B787, A350], regions: &[UK, US, India],
    },
    AirlineDef {
        icao: "EZY", name: "easyJet", callsign: "EASY",
        primary_rgb: [0.96, 0.96, 0.96], secondary_rgb: [0.96, 0.42, 0.05], tail_rgb: [0.96, 0.42, 0.05],
        is_cargo: false, fleet: &[A320], regions: &[UK, Switzerland, Germany, Sweden],
    },
    AirlineDef {
        icao: "RYR", name: "Ryanair", callsign: "RYANAIR",
        primary_rgb: [0.95, 0.96, 0.98], secondary_rgb: [0.06, 0.20, 0.54], tail_rgb: [0.95, 0.78, 0.10],
        is_cargo: false, fleet: &[B737], regions: &[UK, Germany, Sweden],
    },
    AirlineDef {
        icao: "EIN", name: "Aer Lingus", callsign: "SHAMROCK",
        primary_rgb: [0.95, 0.97, 0.96], secondary_rgb: [0.04, 0.42, 0.28], tail_rgb: [0.05, 0.50, 0.34],
        is_cargo: false, fleet: &[A320, A350], regions: &[UK, US],
    },
    AirlineDef {
        icao: "EXS", name: "Jet2", callsign: "CHANNEX",
        primary_rgb: [0.82, 0.84, 0.86], secondary_rgb: [0.82, 0.12, 0.14], tail_rgb: [0.85, 0.12, 0.14],
        is_cargo: false, fleet: &[B737, A320], regions: &[UK],
    },
    // --- Sweden & Nordics ---
    AirlineDef {
        icao: "SAS", name: "Scandinavian Airlines", callsign: "SCANDINAVIAN",
        primary_rgb: [0.95, 0.95, 0.96], secondary_rgb: [0.06, 0.15, 0.42], tail_rgb: [0.06, 0.18, 0.52],
        is_cargo: false, fleet: &[A320, A350, E190], regions: &[Sweden, UK, Germany, US],
    },
    AirlineDef {
        icao: "NSZ", name: "Norwegian Air", callsign: "NORSHUTTLE",
        primary_rgb: [0.96, 0.96, 0.96], secondary_rgb: [0.80, 0.10, 0.16], tail_rgb: [0.84, 0.10, 0.16],
        is_cargo: false, fleet: &[B737], regions: &[Sweden, UK, Germany],
    },
    AirlineDef {
        icao: "FIN", name: "Finnair", callsign: "FINNAIR",
        primary_rgb: [0.97, 0.97, 0.98], secondary_rgb: [0.06, 0.15, 0.44], tail_rgb: [0.07, 0.18, 0.50],
        is_cargo: false, fleet: &[A320, A350, E190], regions: &[Sweden, UK, ChinaHK, India],
    },
    AirlineDef {
        icao: "BRX", name: "Braathens Regional", callsign: "BRAATHENS",
        primary_rgb: [0.95, 0.96, 0.96], secondary_rgb: [0.10, 0.48, 0.28], tail_rgb: [0.12, 0.56, 0.34],
        is_cargo: false, fleet: &[E190, C172], regions: &[Sweden],
    },
    // --- Switzerland ---
    AirlineDef {
        icao: "SWR", name: "Swiss International Air Lines", callsign: "SWISS",
        primary_rgb: [0.96, 0.96, 0.97], secondary_rgb: [0.82, 0.08, 0.12], tail_rgb: [0.84, 0.08, 0.12],
        is_cargo: false, fleet: &[A320, B777, A350, E190], regions: &[Switzerland, Global],
    },
    AirlineDef {
        icao: "EDW", name: "Edelweiss Air", callsign: "EDELWEISS",
        primary_rgb: [0.96, 0.96, 0.97], secondary_rgb: [0.80, 0.10, 0.16], tail_rgb: [0.85, 0.10, 0.16],
        is_cargo: false, fleet: &[A320, A350], regions: &[Switzerland],
    },
    AirlineDef {
        icao: "EZS", name: "easyJet Switzerland", callsign: "TOPSWISS",
        primary_rgb: [0.96, 0.96, 0.96], secondary_rgb: [0.95, 0.44, 0.06], tail_rgb: [0.95, 0.44, 0.06],
        is_cargo: false, fleet: &[A320], regions: &[Switzerland],
    },
    // --- Germany & Central Europe ---
    AirlineDef {
        icao: "DLH", name: "Lufthansa", callsign: "LUFTHANSA",
        primary_rgb: [0.96, 0.96, 0.97], secondary_rgb: [0.05, 0.12, 0.32], tail_rgb: [0.05, 0.12, 0.32],
        is_cargo: false, fleet: &[A320, B787, A350, A380, E190], regions: &[Germany, Global],
    },
    AirlineDef {
        icao: "CFG", name: "Condor", callsign: "CONDOR",
        primary_rgb: [0.96, 0.96, 0.95], secondary_rgb: [0.92, 0.68, 0.08], tail_rgb: [0.14, 0.45, 0.72],
        is_cargo: false, fleet: &[A320, B737, A350], regions: &[Germany],
    },
    AirlineDef {
        icao: "EWG", name: "Eurowings", callsign: "EUROWINGS",
        primary_rgb: [0.96, 0.96, 0.97], secondary_rgb: [0.56, 0.08, 0.28], tail_rgb: [0.56, 0.08, 0.28],
        is_cargo: false, fleet: &[A320], regions: &[Germany, UK, Switzerland, Sweden],
    },
    AirlineDef {
        icao: "TUI", name: "TUIfly", callsign: "TUIJET",
        primary_rgb: [0.42, 0.75, 0.92], secondary_rgb: [0.85, 0.12, 0.16], tail_rgb: [0.32, 0.66, 0.88],
        is_cargo: false, fleet: &[B737], regions: &[Germany, UK],
    },
    AirlineDef {
        icao: "AFR", name: "Air France", callsign: "AIRFRANS",
        primary_rgb: [0.97, 0.97, 0.98], secondary_rgb: [0.05, 0.16, 0.46], tail_rgb: [0.06, 0.18, 0.50],
        is_cargo: false, fleet: &[A320, B777, B787, A350, E190], regions: &[UK, Germany, Switzerland, Global],
    },
    AirlineDef {
        icao: "KLM", name: "KLM Royal Dutch", callsign: "KLM",
        primary_rgb: [0.18, 0.66, 0.88], secondary_rgb: [0.96, 0.97, 0.98], tail_rgb: [0.14, 0.62, 0.86],
        is_cargo: false, fleet: &[B737, B777, B787, E190], regions: &[UK, Germany, Switzerland, Global],
    },
    AirlineDef {
        icao: "IBE", name: "Iberia", callsign: "IBERIA",
        primary_rgb: [0.96, 0.96, 0.97], secondary_rgb: [0.80, 0.10, 0.16], tail_rgb: [0.86, 0.12, 0.16],
        is_cargo: false, fleet: &[A320, A350], regions: &[UK, Germany, Switzerland],
    },
    AirlineDef {
        icao: "AUA", name: "Austrian Airlines", callsign: "AUSTRIAN",
        primary_rgb: [0.96, 0.96, 0.97], secondary_rgb: [0.84, 0.10, 0.14], tail_rgb: [0.86, 0.10, 0.14],
        is_cargo: false, fleet: &[A320, B777, B787, E190], regions: &[Germany, Switzerland],
    },
    AirlineDef {
        icao: "THY", name: "Turkish Airlines", callsign: "TURKISH",
        primary_rgb: [0.96, 0.96, 0.97], secondary_rgb: [0.78, 0.08, 0.14], tail_rgb: [0.80, 0.08, 0.14],
        is_cargo: false, fleet: &[A320, B737, B777, B787, A350], regions: &[Germany, UK, India, Global],
    },
    // --- India ---
    AirlineDef {
        icao: "AIC", name: "Air India", callsign: "AIRINDIA",
        primary_rgb: [0.96, 0.95, 0.94], secondary_rgb: [0.72, 0.10, 0.24], tail_rgb: [0.82, 0.14, 0.22],
        is_cargo: false, fleet: &[A320, B777, B787, A350], regions: &[India, UK, US, Germany, ChinaHK],
    },
    AirlineDef {
        icao: "IGO", name: "IndiGo", callsign: "IFLY",
        primary_rgb: [0.95, 0.96, 0.98], secondary_rgb: [0.06, 0.16, 0.56], tail_rgb: [0.06, 0.18, 0.62],
        is_cargo: false, fleet: &[A320, A350], regions: &[India, UK, ChinaHK],
    },
    AirlineDef {
        icao: "SEJ", name: "SpiceJet", callsign: "SPICEJET",
        primary_rgb: [0.86, 0.12, 0.14], secondary_rgb: [0.96, 0.96, 0.96], tail_rgb: [0.88, 0.12, 0.14],
        is_cargo: false, fleet: &[B737], regions: &[India],
    },
    AirlineDef {
        icao: "AKJ", name: "Akasa Air", callsign: "AKASA AIR",
        primary_rgb: [0.96, 0.96, 0.97], secondary_rgb: [0.94, 0.36, 0.08], tail_rgb: [0.40, 0.16, 0.56],
        is_cargo: false, fleet: &[B737], regions: &[India],
    },
    // --- China / Hong Kong & Asia-Pacific ---
    AirlineDef {
        icao: "CPA", name: "Cathay Pacific", callsign: "CATHAY",
        primary_rgb: [0.95, 0.96, 0.96], secondary_rgb: [0.04, 0.38, 0.34], tail_rgb: [0.05, 0.42, 0.38],
        is_cargo: false, fleet: &[A320, B777, A350], regions: &[ChinaHK, UK, US, India, Global],
    },
    AirlineDef {
        icao: "CCA", name: "Air China", callsign: "AIR CHINA",
        primary_rgb: [0.96, 0.96, 0.97], secondary_rgb: [0.80, 0.10, 0.14], tail_rgb: [0.84, 0.10, 0.14],
        is_cargo: false, fleet: &[A320, B737, B777, B787, A350], regions: &[ChinaHK, Germany, UK, US],
    },
    AirlineDef {
        icao: "CES", name: "China Eastern", callsign: "CHINA EASTERN",
        primary_rgb: [0.96, 0.96, 0.97], secondary_rgb: [0.80, 0.10, 0.18], tail_rgb: [0.10, 0.24, 0.56],
        is_cargo: false, fleet: &[A320, B737, B777, B787, A350], regions: &[ChinaHK, US, UK, Germany],
    },
    AirlineDef {
        icao: "CSN", name: "China Southern", callsign: "CHINA SOUTHERN",
        primary_rgb: [0.96, 0.96, 0.98], secondary_rgb: [0.08, 0.34, 0.68], tail_rgb: [0.08, 0.38, 0.74],
        is_cargo: false, fleet: &[A320, B737, B777, B787, A350, A380], regions: &[ChinaHK, US, UK],
    },
    AirlineDef {
        icao: "CHH", name: "Hainan Airlines", callsign: "HAINAN",
        primary_rgb: [0.96, 0.95, 0.94], secondary_rgb: [0.82, 0.14, 0.14], tail_rgb: [0.86, 0.62, 0.14],
        is_cargo: false, fleet: &[B737, B787, A350], regions: &[ChinaHK, US, UK],
    },
    AirlineDef {
        icao: "HKE", name: "HK Express", callsign: "HONGKONG SHUTTLE",
        primary_rgb: [0.96, 0.96, 0.98], secondary_rgb: [0.42, 0.14, 0.56], tail_rgb: [0.46, 0.16, 0.62],
        is_cargo: false, fleet: &[A320], regions: &[ChinaHK],
    },
    AirlineDef {
        icao: "CRK", name: "Hong Kong Airlines", callsign: "BAUHINIA",
        primary_rgb: [0.96, 0.96, 0.97], secondary_rgb: [0.76, 0.10, 0.22], tail_rgb: [0.82, 0.12, 0.24],
        is_cargo: false, fleet: &[A320, A350], regions: &[ChinaHK],
    },
    AirlineDef {
        icao: "SIA", name: "Singapore Airlines", callsign: "SINGAPORE",
        primary_rgb: [0.96, 0.96, 0.96], secondary_rgb: [0.08, 0.18, 0.42], tail_rgb: [0.86, 0.64, 0.14],
        is_cargo: false, fleet: &[B777, B787, A350, A380], regions: &[Global, ChinaHK, India, UK, US],
    },
    AirlineDef {
        icao: "ANA", name: "All Nippon Airways", callsign: "ALL NIPPON",
        primary_rgb: [0.96, 0.97, 0.98], secondary_rgb: [0.06, 0.22, 0.58], tail_rgb: [0.08, 0.28, 0.68],
        is_cargo: false, fleet: &[B777, B787, A380], regions: &[Global, US, ChinaHK, UK],
    },
    AirlineDef {
        icao: "JAL", name: "Japan Airlines", callsign: "JAPANAIR",
        primary_rgb: [0.97, 0.97, 0.97], secondary_rgb: [0.82, 0.10, 0.14], tail_rgb: [0.84, 0.10, 0.14],
        is_cargo: false, fleet: &[B777, B787, A350], regions: &[Global, US, ChinaHK, UK],
    },
    AirlineDef {
        icao: "KAL", name: "Korean Air", callsign: "KOREANAIR",
        primary_rgb: [0.46, 0.76, 0.92], secondary_rgb: [0.96, 0.97, 0.98], tail_rgb: [0.38, 0.70, 0.88],
        is_cargo: false, fleet: &[B777, B787, A350, A380], regions: &[Global, US, ChinaHK],
    },
    AirlineDef {
        icao: "UAE", name: "Emirates", callsign: "EMIRATES",
        primary_rgb: [0.96, 0.96, 0.95], secondary_rgb: [0.80, 0.12, 0.16], tail_rgb: [0.84, 0.14, 0.18],
        is_cargo: false, fleet: &[B777, A350, A380], regions: &[Global, India, UK, Germany, ChinaHK, US],
    },
    AirlineDef {
        icao: "QTR", name: "Qatar Airways", callsign: "QATARI",
        primary_rgb: [0.96, 0.95, 0.96], secondary_rgb: [0.46, 0.08, 0.24], tail_rgb: [0.50, 0.08, 0.26],
        is_cargo: false, fleet: &[B777, B787, A350, A380], regions: &[Global, India, UK, Germany, US],
    },
    AirlineDef {
        icao: "QFA", name: "Qantas", callsign: "QANTAS",
        primary_rgb: [0.96, 0.96, 0.96], secondary_rgb: [0.84, 0.08, 0.12], tail_rgb: [0.86, 0.08, 0.12],
        is_cargo: false, fleet: &[B787, A380], regions: &[US, UK, ChinaHK],
    },
    // --- Cargo Airlines ---
    AirlineDef {
        icao: "FDX", name: "FedEx Express", callsign: "FEDEX",
        primary_rgb: [0.96, 0.96, 0.97], secondary_rgb: [0.30, 0.08, 0.54], tail_rgb: [0.30, 0.08, 0.54],
        is_cargo: true, fleet: &[B777, MD11F, B747F], regions: &[US, Global],
    },
    AirlineDef {
        icao: "UPS", name: "UPS Airlines", callsign: "UPS",
        primary_rgb: [0.95, 0.94, 0.92], secondary_rgb: [0.24, 0.14, 0.06], tail_rgb: [0.26, 0.15, 0.07],
        is_cargo: true, fleet: &[B747F, MD11F, B737], regions: &[US, Germany, ChinaHK, Global],
    },
    AirlineDef {
        icao: "DHK", name: "DHL Air", callsign: "WORLD EXPRESS",
        primary_rgb: [0.96, 0.80, 0.06], secondary_rgb: [0.82, 0.08, 0.12], tail_rgb: [0.96, 0.80, 0.06],
        is_cargo: true, fleet: &[B777, B747F, B737], regions: &[UK, Germany, US, ChinaHK, India, Global],
    },
    AirlineDef {
        icao: "GTI", name: "Atlas Air", callsign: "GIANT",
        primary_rgb: [0.95, 0.96, 0.97], secondary_rgb: [0.08, 0.22, 0.52], tail_rgb: [0.84, 0.62, 0.12],
        is_cargo: true, fleet: &[B747F, B777], regions: &[US, ChinaHK, Germany, Global],
    },
    AirlineDef {
        icao: "PAC", name: "Polar Air Cargo", callsign: "POLAR",
        primary_rgb: [0.95, 0.96, 0.98], secondary_rgb: [0.10, 0.36, 0.68], tail_rgb: [0.12, 0.42, 0.78],
        is_cargo: true, fleet: &[B747F, B777], regions: &[US, ChinaHK, Germany],
    },
    AirlineDef {
        icao: "CKS", name: "Kalitta Air", callsign: "CONNIE",
        primary_rgb: [0.95, 0.95, 0.95], secondary_rgb: [0.76, 0.12, 0.14], tail_rgb: [0.82, 0.58, 0.10],
        is_cargo: true, fleet: &[B747F, B777], regions: &[US, ChinaHK, Germany],
    },
    AirlineDef {
        icao: "CLX", name: "Cargolux", callsign: "CARGOLUX",
        primary_rgb: [0.96, 0.96, 0.97], secondary_rgb: [0.80, 0.12, 0.14], tail_rgb: [0.10, 0.28, 0.58],
        is_cargo: true, fleet: &[B747F], regions: &[Germany, Switzerland, UK, ChinaHK, US],
    },
    AirlineDef {
        icao: "GEC", name: "Lufthansa Cargo", callsign: "LUFTHANSA CARGO",
        primary_rgb: [0.96, 0.96, 0.97], secondary_rgb: [0.05, 0.12, 0.32], tail_rgb: [0.94, 0.72, 0.08],
        is_cargo: true, fleet: &[B777, MD11F], regions: &[Germany, India, ChinaHK, US],
    },
    AirlineDef {
        icao: "NCA", name: "Nippon Cargo Airlines", callsign: "NIPPON CARGO",
        primary_rgb: [0.96, 0.97, 0.98], secondary_rgb: [0.08, 0.34, 0.68], tail_rgb: [0.08, 0.34, 0.68],
        is_cargo: true, fleet: &[B747F], regions: &[ChinaHK, US, Germany],
    },
    AirlineDef {
        icao: "CSS", name: "SF Airlines", callsign: "SHUN FENG",
        primary_rgb: [0.14, 0.15, 0.18], secondary_rgb: [0.84, 0.12, 0.16], tail_rgb: [0.14, 0.15, 0.18],
        is_cargo: true, fleet: &[B747F, B737], regions: &[ChinaHK, Germany, India],
    },
    AirlineDef {
        icao: "ATN", name: "Amazon Air", callsign: "AMAZON",
        primary_rgb: [0.95, 0.96, 0.97], secondary_rgb: [0.08, 0.42, 0.62], tail_rgb: [0.14, 0.20, 0.28],
        is_cargo: true, fleet: &[B737, A320], regions: &[US, UK, Germany],
    },
    AirlineDef {
        icao: "BDG", name: "Blue Dart Aviation", callsign: "BLUE DART",
        primary_rgb: [0.08, 0.28, 0.66], secondary_rgb: [0.10, 0.62, 0.36], tail_rgb: [0.08, 0.28, 0.66],
        is_cargo: true, fleet: &[B737], regions: &[India],
    },
    // --- General Aviation / Regional ---
    AirlineDef {
        icao: "NGA", name: "AeroClub GA", callsign: "NOVEMBRE",
        primary_rgb: [0.96, 0.96, 0.95], secondary_rgb: [0.14, 0.46, 0.72], tail_rgb: [0.80, 0.18, 0.16],
        is_cargo: false, fleet: &[C172], regions: &[US, UK, Sweden, Switzerland, Germany],
    },
];

pub fn airlines_for_region(region: RegionTag) -> Vec<&'static AirlineDef> {
    let mut out: Vec<&'static AirlineDef> = AIRLINES
        .iter()
        .filter(|a| a.regions.contains(&region) || a.regions.contains(&RegionTag::Global))
        .collect();
    if out.is_empty() {
        out = AIRLINES.iter().collect();
    }
    out
}

pub fn find_airline(icao: &str) -> Option<&'static AirlineDef> {
    AIRLINES.iter().find(|a| a.icao == icao)
}
