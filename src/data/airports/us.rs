use super::*;
use crate::data::airlines::RegionTag::US;
use crate::{lmark, rw, tedge, term, tnode, tower};
use LandmarkKind::*;
use SpecialFeature::*;
use TaxiNodeKind::*;
use TerminalStyle::*;

pub static US_AIRPORTS: &[AirportDef] = &[
    // 1. KSFO — generated from real survey data (see tools/bake_airport.py)
    crate::data::real::ksfo::KSFO,

    // 2. KLAX — Los Angeles International Airport
    // KLAX — generated from real survey data (tools/bake_airport.py)
    crate::data::real::klax::KLAX,

    // 3. KDEN — Denver International Airport
    // KDEN — generated from real survey data (tools/bake_airport.py)
    crate::data::real::kden::KDEN,

    // 4. KATL — Hartsfield-Jackson Atlanta International Airport (Multi-Tower Shuttle!)
    // KATL — generated from real survey data (tools/bake_airport.py)
    crate::data::real::katl::KATL,

    // 5. KJFK — John F. Kennedy International Airport
    // KJFK — generated from real survey data (tools/bake_airport.py)
    crate::data::real::kjfk::KJFK,

    // 6. KIAD — Washington Dulles International Airport
    // KIAD — generated from real survey data (tools/bake_airport.py)
    crate::data::real::kiad::KIAD,

    // 7. KDTW — Detroit Metropolitan Wayne County Airport
    // KDTW — generated from real survey data (tools/bake_airport.py)
    crate::data::real::kdtw::KDTW,

    // 8. KORD — Chicago O'Hare International Airport (Multi-Tower Shuttle!)
    // KORD — generated from real survey data (tools/bake_airport.py)
    crate::data::real::kord::KORD,

    // 9. KSEA — Seattle-Tacoma International Airport
    // KSEA — generated from real survey data (tools/bake_airport.py)
    crate::data::real::ksea::KSEA,

    // 10. KLAS — Harry Reid International Airport (Las Vegas)
    // KLAS — generated from real survey data (tools/bake_airport.py)
    crate::data::real::klas::KLAS,

    // 11. KSAN — San Diego International Airport
    // KSAN — generated from real survey data (tools/bake_airport.py)
    crate::data::real::ksan::KSAN,
];
