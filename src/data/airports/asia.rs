use super::*;
use crate::data::airlines::RegionTag::{ChinaHK, India};
use crate::{lmark, rw, tedge, term, tnode, tower};
use LandmarkKind::*;
use SpecialFeature::*;
use TaxiNodeKind::*;
use TerminalStyle::*;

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

    // 26. VHHX — Hong Kong Kai Tak Airport (Legendary Active Buildings Approach!)
    AirportDef {
        icao: "VHHX", iata: "HKG*",
        name: "Hong Kong Kai Tak International", city: "Kowloon, Hong Kong", country: "China / Hong Kong",
        region: ChinaHK, difficulty: 5, unlock_cost: 1500, latitude_deg: 22.3169, elevation_ft: 15,
        description: "The legendary Kowloon Bay airport: aircraft skim past glowing, active Kowloon apartment high-rises, spot Checkerboard Hill, and bank hard 47° right onto Runway 13!",
        famous_for: "Flying between active Kowloon buildings + Checkerboard Hill 47° turn!",
        special_feature: KowloonBuildingApproach,
        runways: &[
            rw!("13/31", "13", "31", 136.0, 220.0, 260.0, 3390.0, 60.0, false, None, 3.1, true, "RW13_A", "RW13_B"),
        ],
        taxi_nodes: &[
            tnode!("G_1", -340.0, -340.0, Gate, 136.0, false),
            tnode!("G_5", -140.0, -380.0, Gate, 136.0, false),
            tnode!("R_CARGO", -520.0, -260.0, RemoteStand, 136.0, true),
            tnode!("TW_A", -220.0, -220.0, Taxi, 0.0, false),
            tnode!("TW_B", 180.0, 160.0, Taxi, 0.0, false),
            tnode!("RW13_A", -957.0, -960.0, RunwayEnd, 136.0, false),
            tnode!("RW13_B", 1397.0, 1480.0, RunwayEnd, 316.0, false),
        ],
        taxi_edges: &[
            tedge!("G_1", "TW_A", "A"), tedge!("G_5", "TW_A", "A"), tedge!("R_CARGO", "TW_A", "K"),
            tedge!("TW_A", "TW_B", "A"),
            tedge!("TW_A", "RW13_A", "A"), tedge!("TW_B", "RW13_B", "B"),
            tedge!("RW13_A", "RW13_B", "13"),
        ],
        terminals: &[
            term!("Kai Tak Passenger Terminal", -260.0, -450.0, 320.0, 20.0, 95.0, 136.0, Concourse, [0.86, 0.85, 0.82]),
        ],
        towers: &[tower!("KTX_MAIN", "Kai Tak Control Tower", -60.0, -360.0, 48.0, 10.5, true)],
        landmarks: &[
            lmark!(WaterBay, 400.0, 950.0, 5400.0, 1.0, 4200.0, 0.0),
            lmark!(KowloonActiveApartments, -1100.0, -1080.0, 1200.0, 125.0, 950.0, 45.0),
            lmark!(CitySkyline, 600.0, 2500.0, 1600.0, 290.0, 950.0, 0.0),
            lmark!(CheckerboardHill, -1550.0, -680.0, 260.0, 98.0, 240.0, 47.0),
            lmark!(HarborShips, -600.0, 950.0, 420.0, 22.0, 420.0, 0.0),
        ],
    },

    // 27. ZSPD — Shanghai Pudong International Airport
    // ZSPD — generated from real survey data (tools/bake_airport.py)
    crate::data::real::zspd::ZSPD,

    // 28. ZBAA — Beijing Capital International Airport
    // ZBAA — generated from real survey data (tools/bake_airport.py)
    crate::data::real::zbaa::ZBAA,
];
