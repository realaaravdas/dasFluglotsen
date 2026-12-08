use super::*;
use crate::data::airlines::RegionTag::{Germany, Sweden, Switzerland, UK};
use crate::{lmark, rw, tedge, term, tnode, tower};
use LandmarkKind::*;
use SpecialFeature::*;
use TaxiNodeKind::*;
use TerminalStyle::*;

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

    // 22. EDDI — Berlin Tempelhof (Abandoned Historical Joke Airport!)
    AirportDef {
        icao: "EDDI", iata: "THF",
        name: "Berlin Tempelhof (Tempelhofer Feld)", city: "Berlin", country: "Germany",
        region: Germany, difficulty: 2, unlock_cost: 500, latitude_deg: 52.4730, elevation_ft: 163,
        description: "The famously closed, monumental curved-arc 1930s airfield — now a public park where joggers, cyclists, and kite-flyers wander across the runways while rogue vintage props still try to land!",
        famous_for: "Abandoned joke airport: curved Tempelhof arc + joggers & kites on the runway!",
        special_feature: AbandonedParkRunway,
        runways: &[
            rw!("27R/09L", "27R", "09L", 272.0, 0.0, -80.0, 2094.0, 43.0, false, None, 3.0, false, "RW27R_A", "RW27R_B"),
            rw!("27L/09R", "27L", "09R", 272.0, 0.0, 120.0, 1840.0, 43.0, false, None, 3.0, false, "RW27L_A", "RW27L_B"),
        ],
        taxi_nodes: &[
            tnode!("G_ARC1", -140.0, -270.0, RemoteStand, 182.0, false),
            tnode!("G_ARC2", 140.0, -270.0, RemoteStand, 182.0, false),
            tnode!("TW_APRON", 0.0, -200.0, Taxi, 0.0, false),
            tnode!("RW27R_A", 1046.0, -117.0, RunwayEnd, 272.0, false),
            tnode!("RW27R_B", -1046.0, -43.0, RunwayEnd, 92.0, false),
            tnode!("RW27L_A", 919.0, 88.0, RunwayEnd, 272.0, false),
            tnode!("RW27L_B", -919.0, 152.0, RunwayEnd, 92.0, false),
        ],
        taxi_edges: &[
            tedge!("G_ARC1", "TW_APRON", "A"), tedge!("G_ARC2", "TW_APRON", "A"),
            tedge!("TW_APRON", "RW27R_A", "A"), tedge!("TW_APRON", "RW27R_B", "A"),
            tedge!("RW27R_A", "RW27L_A", "E"), tedge!("RW27R_B", "RW27L_B", "W"),
            tedge!("RW27R_A", "RW27R_B", "27R"), tedge!("RW27L_A", "RW27L_B", "27L"),
        ],
        terminals: &[
            term!("Tempelhof Monumental Arc", 0.0, -340.0, 560.0, 26.0, 95.0, 0.0, TempelhofArc, [0.76, 0.74, 0.69]),
        ],
        towers: &[tower!("THF_MAIN", "Tempelhof Heritage Tower", -220.0, -310.0, 42.0, 9.5, true)],
        landmarks: &[
            lmark!(TempelhofPark, 0.0, 20.0, 2100.0, 1.0, 900.0, 0.0),
            lmark!(ResidentialHouses, 0.0, 1300.0, 2200.0, 12.0, 800.0, 0.0),
            lmark!(CitySkyline, 0.0, -1550.0, 2800.0, 110.0, 1200.0, 0.0),
        ],
    },
];
