use super::*;

pub static EUROPE_AIRPORTS: &[AirportDef] = &[
    // 12. EGLL — London Heathrow Airport
    // EGLL — generated from real survey data (tools/bake_airport.py)
    crate::data::real::egll::EGLL,

    // 13. EGKK — London Gatwick Airport
    // EGKK — generated from real survey data (tools/bake_airport.py)
    crate::data::real::egkk::EGKK,

    // 14. EGSS — London Stansted Airport
    // EGSS — generated from real survey data (tools/bake_airport.py)
    crate::data::real::egss::EGSS,

    // 15. EGLC — London City Airport
    // EGLC — generated from real survey data (tools/bake_airport.py)
    crate::data::real::eglc::EGLC,

    // 16. ESSA — Stockholm Arlanda Airport
    // ESSA — generated from real survey data (tools/bake_airport.py)
    crate::data::real::essa::ESSA,

    // 17. ESUP — Pajala Airport (Swedish Lapland — Story Mode Start!)
    // ESUP — generated from real survey data (tools/bake_airport.py)
    crate::data::real::esup::ESUP,

    // 18. LSZH — Zurich Airport (Kloten)
    // LSZH — generated from real survey data (tools/bake_airport.py)
    crate::data::real::lszh::LSZH,

    // 19. LSGG — Geneva Airport (Cointrin)
    // LSGG — generated from real survey data (tools/bake_airport.py)
    crate::data::real::lsgg::LSGG,

    // 20. EDDF — Frankfurt Airport
    // EDDF — generated from real survey data (tools/bake_airport.py)
    crate::data::real::eddf::EDDF,

    // 21. EDDM — Munich Airport (Franz Josef Strauss)
    // EDDM — generated from real survey data (tools/bake_airport.py)
    crate::data::real::eddm::EDDM,

    // 22. EDDI — Berlin Tempelhof (closed 2008): real surroundings + an airfield laid out in tools/meta/closed_airfields.py
    crate::data::real::eddi::EDDI,
];
