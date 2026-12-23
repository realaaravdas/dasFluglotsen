use super::*;

pub static ASIA_AIRPORTS: &[AirportDef] = &[
    // 23. VIDP — Indira Gandhi International Airport (Delhi)
    // VIDP — generated from real survey data (tools/bake_airport.py)
    crate::data::real::vidp::VIDP,

    // 24. VABB — Chhatrapati Shivaji Maharaj International Airport (Mumbai)
    // VABB — generated from real survey data (tools/bake_airport.py)
    crate::data::real::vabb::VABB,

    // 25. VHHH — Hong Kong International Airport (Chek Lap Kok)
    // VHHH — generated from real survey data (tools/bake_airport.py)
    crate::data::real::vhhh::VHHH,

    // 26. VHHX — Hong Kong Kai Tak (closed 1998): real surroundings + an airfield laid out in tools/meta/closed_airfields.py
    crate::data::real::vhhx::VHHX,

    // 27. ZSPD — Shanghai Pudong International Airport
    // ZSPD — generated from real survey data (tools/bake_airport.py)
    crate::data::real::zspd::ZSPD,

    // 28. ZBAA — Beijing Capital International Airport
    // ZBAA — generated from real survey data (tools/bake_airport.py)
    crate::data::real::zbaa::ZBAA,
];
