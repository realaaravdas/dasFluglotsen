use super::*;
use crate::data::airlines::RegionTag::{Germany, Sweden, Switzerland, UK};
use crate::{lmark, rw, tedge, term, tnode, tower};
use LandmarkKind::*;
use SpecialFeature::*;
use TaxiNodeKind::*;
use TerminalStyle::*;

pub static EUROPE_AIRPORTS: &[AirportDef] = &[
    // 12. EGLL — London Heathrow Airport
    AirportDef {
        icao: "EGLL", iata: "LHR",
        name: "London Heathrow Airport", city: "London", country: "United Kingdom",
        region: UK, difficulty: 5, unlock_cost: 1900, latitude_deg: 51.4700, elevation_ft: 83,
        description: "Europe's busiest dual-runway powerhouse with Terminal 5's undulating wave roof, central Terminals 2 & 3, and continuous heavy widebody waves.",
        famous_for: "Dual parallel runways 27L/R + Terminal 5 & 87m Central Tower",
        special_feature: SimultaneousParallel,
        runways: &[
            rw!("27R/09L", "27R", "09L", 270.0, 0.0, -420.0, 3902.0, 50.0, true, Some("27L/09R"), 3.0, false, "RW27R_A", "RW27R_B"),
            rw!("27L/09R", "27L", "09R", 270.0, 0.0, 420.0, 3660.0, 50.0, true, Some("27R/09L"), 3.0, false, "RW27L_A", "RW27L_B"),
        ],
        taxi_nodes: &[
            tnode!("G_T5A", -420.0, 40.0, Gate, 270.0, false),
            tnode!("G_T5B", -220.0, 0.0, Gate, 270.0, false),
            tnode!("G_T2", 180.0, -40.0, Gate, 0.0, false),
            tnode!("G_T4", 260.0, 620.0, Gate, 180.0, false),
            tnode!("R_CARGO", -420.0, 620.0, RemoteStand, 270.0, true),
            tnode!("DEICE_H", -280.0, 210.0, DeIcePad, 270.0, false),
            tnode!("TW_A", 0.0, -240.0, Taxi, 0.0, false),
            tnode!("TW_B", 0.0, 240.0, Taxi, 0.0, false),
            tnode!("RW27R_A", 1951.0, -420.0, RunwayEnd, 270.0, false),
            tnode!("RW27R_B", -1951.0, -420.0, RunwayEnd, 90.0, false),
            tnode!("RW27L_A", 1830.0, 420.0, RunwayEnd, 270.0, false),
            tnode!("RW27L_B", -1830.0, 420.0, RunwayEnd, 90.0, false),
        ],
        taxi_edges: &[
            tedge!("G_T5A", "TW_B", "A"), tedge!("G_T5B", "TW_A", "A"), tedge!("G_T2", "TW_A", "B"),
            tedge!("G_T4", "TW_B", "S"), tedge!("R_CARGO", "TW_B", "U"), tedge!("DEICE_H", "TW_B", "A"),
            tedge!("TW_A", "TW_B", "L"),
            tedge!("TW_A", "RW27R_A", "A"), tedge!("TW_A", "RW27R_B", "A"),
            tedge!("TW_B", "RW27L_A", "B"), tedge!("TW_B", "RW27L_B", "B"),
            tedge!("RW27R_A", "RW27R_B", "27R"), tedge!("RW27L_A", "RW27L_B", "27L"),
        ],
        terminals: &[
            term!("Terminal 5", -380.0, 0.0, 120.0, 28.0, 320.0, 0.0, Crescent, [0.85, 0.89, 0.94]),
            term!("Terminals 2 & 3", 120.0, 0.0, 320.0, 22.0, 210.0, 0.0, Concourse, [0.84, 0.85, 0.88]),
            term!("Terminal 4", 260.0, 680.0, 220.0, 20.0, 80.0, 0.0, Concourse, [0.84, 0.84, 0.86]),
        ],
        towers: &[tower!("LHR_MAIN", "Heathrow Visual Control Room", 80.0, -30.0, 87.0, 13.0, true)],
        landmarks: &[
            lmark!(Highway, 0.0, -1000.0, 3400.0, 1.0, 34.0, 0.0),
            lmark!(ResidentialHouses, 1200.0, -1250.0, 1800.0, 12.0, 900.0, 0.0),
            lmark!(CitySkyline, 3400.0, 200.0, 1200.0, 260.0, 1400.0, 0.0),
        ],
    },

    // 13. EGKK — London Gatwick Airport
    AirportDef {
        icao: "EGKK", iata: "LGW",
        name: "London Gatwick Airport", city: "London / Crawley", country: "United Kingdom",
        region: UK, difficulty: 3, unlock_cost: 950, latitude_deg: 51.1537, elevation_ft: 202,
        description: "The world's busiest single-use runway operation with North & South terminals linked by an elevated pier bridge.",
        famous_for: "High-intensity single-runway spacing & iconic North Terminal Skybridge",
        special_feature: SteepGlideslope,
        runways: &[
            rw!("26L/08R", "26L", "08R", 260.0, 0.0, 80.0, 3316.0, 45.0, true, None, 3.0, false, "RW26L_A", "RW26L_B"),
        ],
        taxi_nodes: &[
            tnode!("G_N101", -120.0, -240.0, Gate, 260.0, false),
            tnode!("G_S14", 160.0, -200.0, Gate, 170.0, false),
            tnode!("R_CARGO", -380.0, -210.0, RemoteStand, 260.0, true),
            tnode!("TW_J", -100.0, -80.0, Taxi, 0.0, false),
            tnode!("TW_A", 220.0, -80.0, Taxi, 0.0, false),
            tnode!("RW26L_A", 1633.0, -208.0, RunwayEnd, 260.0, false),
            tnode!("RW26L_B", -1633.0, 368.0, RunwayEnd, 80.0, false),
        ],
        taxi_edges: &[
            tedge!("G_N101", "TW_J", "J"), tedge!("G_S14", "TW_A", "A"), tedge!("R_CARGO", "TW_J", "Q"),
            tedge!("TW_J", "TW_A", "J"),
            tedge!("TW_A", "RW26L_A", "A"), tedge!("TW_J", "RW26L_B", "J"),
            tedge!("RW26L_A", "RW26L_B", "26L"),
        ],
        terminals: &[
            term!("North Terminal", -120.0, -320.0, 220.0, 22.0, 110.0, 260.0, Pier, [0.84, 0.87, 0.90]),
            term!("South Terminal", 180.0, -280.0, 240.0, 22.0, 110.0, 260.0, Concourse, [0.85, 0.86, 0.88]),
        ],
        towers: &[tower!("LGW_MAIN", "Gatwick Control Tower", 30.0, -210.0, 62.0, 10.0, true)],
        landmarks: &[
            lmark!(Highway, 800.0, -800.0, 2600.0, 1.0, 28.0, 0.0),
            lmark!(ResidentialHouses, 350.0, 1250.0, 1600.0, 12.0, 900.0, 0.0),
        ],
    },

    // 14. EGSS — London Stansted Airport
    AirportDef {
        icao: "EGSS", iata: "STN",
        name: "London Stansted Airport", city: "London / Essex", country: "United Kingdom",
        region: UK, difficulty: 2, unlock_cost: 650, latitude_deg: 51.8860, elevation_ft: 348,
        description: "Norman Foster's tree-canopy glass terminal serving European low-cost carriers and heavy overnight freighters.",
        famous_for: "Norman Foster glass canopy terminal & major cargo apron",
        special_feature: SuperHub,
        runways: &[
            rw!("22/04", "22", "04", 224.0, 0.0, 0.0, 3049.0, 46.0, true, None, 3.0, false, "RW22_A", "RW22_B"),
        ],
        taxi_nodes: &[
            tnode!("G_12", -120.0, 220.0, Gate, 224.0, false),
            tnode!("G_42", 140.0, 180.0, Gate, 224.0, false),
            tnode!("R_CARGO", -340.0, -220.0, RemoteStand, 44.0, true),
            tnode!("TW_S", 0.0, 110.0, Taxi, 0.0, false),
            tnode!("TW_N", -220.0, -120.0, Taxi, 0.0, false),
            tnode!("RW22_A", 1059.0, -1096.0, RunwayEnd, 224.0, false),
            tnode!("RW22_B", -1059.0, 1096.0, RunwayEnd, 44.0, false),
        ],
        taxi_edges: &[
            tedge!("G_12", "TW_S", "J"), tedge!("G_42", "TW_S", "L"),
            tedge!("R_CARGO", "TW_N", "Z"), tedge!("TW_S", "TW_N", "Q"),
            tedge!("TW_S", "RW22_A", "H"), tedge!("TW_S", "RW22_B", "R"),
            tedge!("RW22_A", "RW22_B", "22"),
        ],
        terminals: &[
            term!("Stansted Foster Terminal", 40.0, 280.0, 320.0, 20.0, 110.0, 224.0, Concourse, [0.87, 0.90, 0.94]),
        ],
        towers: &[tower!("STN_MAIN", "Stansted Tower", -40.0, -180.0, 56.0, 10.0, true)],
        landmarks: &[
            lmark!(Highway, 600.0, 1200.0, 2800.0, 1.0, 26.0, 314.0),
            lmark!(ResidentialHouses, -1550.0, 350.0, 900.0, 12.0, 1400.0, 0.0),
        ],
    },

    // 15. EGLC — London City Airport
    AirportDef {
        icao: "EGLC", iata: "LCY",
        name: "London City Airport", city: "London Docklands", country: "United Kingdom",
        region: UK, difficulty: 4, unlock_cost: 1300, latitude_deg: 51.5048, elevation_ft: 19,
        description: "Tight docklands STOL strip surrounded by Royal Docks water and Canary Wharf skyscrapers requiring a steep 5.5° glideslope.",
        famous_for: "Steep 5.5° glideslope beside Canary Wharf & Royal Docks",
        special_feature: SteepGlideslope,
        runways: &[
            rw!("27/09", "27", "09", 273.0, 0.0, 0.0, 1508.0, 30.0, true, None, 5.5, false, "RW27_A", "RW27_B"),
        ],
        taxi_nodes: &[
            tnode!("G_1", -120.0, -140.0, Gate, 183.0, false),
            tnode!("G_6", 80.0, -140.0, Gate, 183.0, false),
            tnode!("R_VIP", 220.0, -150.0, RemoteStand, 183.0, false),
            tnode!("TW_M", 0.0, -65.0, Taxi, 0.0, false),
            tnode!("RW27_A", 753.0, -39.0, RunwayEnd, 273.0, false),
            tnode!("RW27_B", -753.0, 39.0, RunwayEnd, 93.0, false),
        ],
        taxi_edges: &[
            tedge!("G_1", "TW_M", "M"), tedge!("G_6", "TW_M", "M"), tedge!("R_VIP", "TW_M", "E"),
            tedge!("TW_M", "RW27_A", "A"), tedge!("TW_M", "RW27_B", "B"),
            tedge!("RW27_A", "RW27_B", "27"),
        ],
        terminals: &[
            term!("Docklands Terminal", -20.0, -210.0, 240.0, 16.0, 65.0, 273.0, Concourse, [0.85, 0.87, 0.90]),
        ],
        towers: &[tower!("LCY_MAIN", "London City Digital Tower", 140.0, -200.0, 44.0, 9.0, true)],
        landmarks: &[
            lmark!(WaterBay, 0.0, 620.0, 3400.0, 1.0, 1050.0, 0.0),
            lmark!(ResidentialHouses, 400.0, -1050.0, 1800.0, 12.0, 800.0, 0.0),
            lmark!(CanaryWharf, -1850.0, -120.0, 750.0, 245.0, 750.0, 0.0),
            lmark!(HarborShips, 400.0, 380.0, 260.0, 16.0, 260.0, 0.0),
        ],
    },

    // 16. ESSA — Stockholm Arlanda Airport
    AirportDef {
        icao: "ESSA", iata: "ARN",
        name: "Stockholm Arlanda Airport", city: "Stockholm", country: "Sweden",
        region: Sweden, difficulty: 3, unlock_cost: 850, latitude_deg: 59.6498, elevation_ft: 137,
        description: "Sweden's premier Nordic gateway featuring three runways, SkyCity arch, and intense winter de-icing operations.",
        famous_for: "Nordic de-icing ops & 83m sculpted Arlanda Control Tower",
        special_feature: SuperHub,
        runways: &[
            rw!("01L/19R", "01L", "19R", 12.0, -240.0, 0.0, 3301.0, 45.0, true, Some("01R/19L"), 3.0, false, "RW01L_A", "RW01L_B"),
            rw!("01R/19L", "01R", "19L", 12.0, 420.0, 180.0, 2500.0, 45.0, true, Some("01L/19R"), 3.0, false, "RW01R_A", "RW01R_B"),
            rw!("08/26", "08", "26", 78.0, 120.0, -560.0, 2500.0, 45.0, true, None, 3.0, false, "RW08_A", "RW08_B"),
        ],
        taxi_nodes: &[
            tnode!("G_F28", 60.0, -40.0, Gate, 12.0, false),
            tnode!("G_T2", 40.0, 180.0, Gate, 102.0, false),
            tnode!("R_CARGO", -440.0, 280.0, RemoteStand, 12.0, true),
            tnode!("DEICE_A", -80.0, -260.0, DeIcePad, 12.0, false),
            tnode!("TW_Y", -80.0, 40.0, Taxi, 0.0, false),
            tnode!("TW_Z", 240.0, 80.0, Taxi, 0.0, false),
            tnode!("RW01L_A", -583.0, 1614.0, RunwayEnd, 12.0, false),
            tnode!("RW01L_B", 103.0, -1614.0, RunwayEnd, 192.0, false),
            tnode!("RW01R_A", 160.0, 1403.0, RunwayEnd, 12.0, false),
            tnode!("RW01R_B", 680.0, -1043.0, RunwayEnd, 192.0, false),
            tnode!("RW08_A", -1103.0, -300.0, RunwayEnd, 78.0, false),
            tnode!("RW08_B", 1343.0, -820.0, RunwayEnd, 258.0, false),
        ],
        taxi_edges: &[
            tedge!("G_F28", "TW_Y", "Y"), tedge!("G_T2", "TW_Y", "S"), tedge!("R_CARGO", "TW_Y", "W"),
            tedge!("DEICE_A", "TW_Y", "Y"), tedge!("TW_Y", "TW_Z", "U"),
            tedge!("TW_Y", "RW01L_A", "Y"), tedge!("TW_Y", "RW01L_B", "Y"),
            tedge!("TW_Z", "RW01R_A", "Z"), tedge!("TW_Z", "RW01R_B", "Z"),
            tedge!("DEICE_A", "RW08_A", "N"), tedge!("TW_Z", "RW08_B", "N"),
            tedge!("RW01L_A", "RW01L_B", "01L"), tedge!("RW01R_A", "RW01R_B", "01R"),
            tedge!("RW08_A", "RW08_B", "08"),
        ],
        terminals: &[
            term!("Terminal 5 & SkyCity", 50.0, 60.0, 130.0, 22.0, 280.0, 12.0, Pier, [0.85, 0.87, 0.90]),
        ],
        towers: &[tower!("ARN_MAIN", "Arlanda Sculpted Tower", 160.0, -20.0, 83.0, 11.0, true)],
        landmarks: &[
            lmark!(WaterBay, -2400.0, -1400.0, 2200.0, 1.0, 2800.0, 0.0),
            lmark!(ResidentialHouses, -1500.0, -400.0, 900.0, 12.0, 1400.0, 0.0),
        ],
    },

    // 17. ESUP — Pajala Airport (Swedish Lapland — Story Mode Start!)
    AirportDef {
        icao: "ESUP", iata: "PJA",
        name: "Pajala Airport", city: "Pajala, Lapland", country: "Sweden",
        region: Sweden, difficulty: 1, unlock_cost: 0, latitude_deg: 67.2456, elevation_ft: 542,
        description: "Quiet Arctic Circle airfield surrounded by birch forests and snowfields beneath the Aurora Borealis. Perfect for mastering fundamentals.",
        famous_for: "Arctic Circle Aurora Borealis sky & cozy Lapland timber tower",
        special_feature: ArcticAurora,
        runways: &[
            rw!("11/29", "11", "29", 112.0, 0.0, 0.0, 2302.0, 45.0, true, None, 3.0, false, "RW11_A", "RW11_B"),
        ],
        taxi_nodes: &[
            tnode!("G_1", -80.0, -140.0, RemoteStand, 112.0, false),
            tnode!("G_2", 60.0, -145.0, RemoteStand, 112.0, false),
            tnode!("DEICE_P", -160.0, -120.0, DeIcePad, 112.0, false),
            tnode!("TW_A", 0.0, -80.0, Taxi, 0.0, false),
            tnode!("RW11_A", -1067.0, -431.0, RunwayEnd, 112.0, false),
            tnode!("RW11_B", 1067.0, 431.0, RunwayEnd, 292.0, false),
        ],
        taxi_edges: &[
            tedge!("G_1", "TW_A", "A"), tedge!("G_2", "TW_A", "A"), tedge!("DEICE_P", "TW_A", "A"),
            tedge!("TW_A", "RW11_A", "A"), tedge!("TW_A", "RW11_B", "A"),
            tedge!("RW11_A", "RW11_B", "11"),
        ],
        terminals: &[
            term!("Pajala Arctic Terminal", -10.0, -210.0, 120.0, 12.0, 45.0, 112.0, Concourse, [0.76, 0.42, 0.34]),
        ],
        towers: &[tower!("PJA_MAIN", "Pajala Lapland Tower", 100.0, -190.0, 32.0, 8.5, true)],
        landmarks: &[
            lmark!(Highway, -200.0, -680.0, 2400.0, 1.0, 18.0, 112.0),
            lmark!(ResidentialHouses, -300.0, -960.0, 1200.0, 10.0, 520.0, 0.0),
        ],
    },

    // 18. LSZH — Zurich Airport (Kloten)
    AirportDef {
        icao: "LSZH", iata: "ZRH",
        name: "Zurich Airport", city: "Zurich", country: "Switzerland",
        region: Switzerland, difficulty: 4, unlock_cost: 1350, latitude_deg: 47.4582, elevation_ft: 1416,
        description: "Swiss precision hub with three crossing runways (14/32, 16/34, 10/28), Dock E midfield terminal, and snow-dusted Alps on the horizon.",
        famous_for: "Crossing runways 16/34 & 10/28 + Dock E & Swiss Alps horizon",
        special_feature: IntersectingRunways,
        runways: &[
            rw!("16/34", "16", "34", 156.0, -120.0, 40.0, 3700.0, 60.0, true, None, 3.0, false, "RW16_A", "RW16_B"),
            rw!("14/32", "14", "32", 136.0, 320.0, -260.0, 3300.0, 60.0, true, None, 3.0, false, "RW14_A", "RW14_B"),
            rw!("10/28", "10", "28", 96.0, 180.0, 240.0, 2500.0, 60.0, true, None, 3.0, false, "RW10_A", "RW10_B"),
        ],
        taxi_nodes: &[
            tnode!("G_A10", -40.0, 440.0, Gate, 156.0, false),
            tnode!("G_E22", 160.0, -80.0, Gate, 156.0, false),
            tnode!("R_CARGO", -340.0, 480.0, RemoteStand, 96.0, true),
            tnode!("DEICE_Z", 60.0, -320.0, DeIcePad, 156.0, false),
            tnode!("TW_A", 20.0, 160.0, Taxi, 0.0, false),
            tnode!("TW_E", 120.0, -220.0, Taxi, 0.0, false),
            tnode!("RW16_A", -872.0, -1650.0, RunwayEnd, 156.0, false),
            tnode!("RW16_B", 632.0, 1730.0, RunwayEnd, 336.0, false),
            tnode!("RW14_A", -826.0, -1447.0, RunwayEnd, 136.0, false),
            tnode!("RW14_B", 1466.0, 927.0, RunwayEnd, 316.0, false),
            tnode!("RW10_A", -1063.0, 109.0, RunwayEnd, 96.0, false),
            tnode!("RW10_B", 1423.0, 371.0, RunwayEnd, 276.0, false),
        ],
        taxi_edges: &[
            tedge!("G_A10", "TW_A", "A"), tedge!("G_E22", "TW_E", "E"), tedge!("R_CARGO", "TW_A", "W"),
            tedge!("DEICE_Z", "TW_E", "R"), tedge!("TW_A", "TW_E", "H"),
            tedge!("TW_E", "RW16_A", "H"), tedge!("TW_A", "RW16_B", "B"),
            tedge!("TW_E", "RW14_A", "E"), tedge!("TW_A", "RW14_B", "E"),
            tedge!("TW_A", "RW10_A", "C"), tedge!("TW_A", "RW10_B", "C"),
            tedge!("RW16_A", "RW16_B", "16"), tedge!("RW14_A", "RW14_B", "14"), tedge!("RW10_A", "RW10_B", "10"),
        ],
        terminals: &[
            term!("Airside Center & Dock A/B", -20.0, 480.0, 260.0, 22.0, 110.0, 156.0, Pier, [0.88, 0.90, 0.92]),
            term!("Midfield Dock E", 160.0, -120.0, 240.0, 18.0, 45.0, 156.0, Concourse, [0.85, 0.88, 0.92]),
        ],
        towers: &[tower!("ZRH_MAIN", "Zurich Tower", -60.0, 360.0, 54.0, 10.0, true)],
        landmarks: &[
            lmark!(ResidentialHouses, 1200.0, 1200.0, 1200.0, 12.0, 1100.0, 0.0),
            lmark!(CitySkyline, 400.0, 2700.0, 1000.0, 130.0, 900.0, 0.0),
            lmark!(AlpsPeaks, 2600.0, 2800.0, 6200.0, 740.0, 1800.0, 20.0),
        ],
    },

    // 19. LSGG — Geneva Airport (Cointrin)
    AirportDef {
        icao: "LSGG", iata: "GVA",
        name: "Geneva Airport", city: "Geneva", country: "Switzerland",
        region: Switzerland, difficulty: 2, unlock_cost: 550, latitude_deg: 46.2381, elevation_ft: 1411,
        description: "Perched on the French-Swiss border beside Lake Geneva and the Mont Blanc massif, handling heavy winter ski charters and diplomatic jets.",
        famous_for: "Lake Geneva & Mont Blanc Alpine approach + winter ski traffic",
        special_feature: SteepGlideslope,
        runways: &[
            rw!("22/04", "22", "04", 224.0, 0.0, 0.0, 3900.0, 50.0, true, None, 3.0, false, "RW22_A", "RW22_B"),
        ],
        taxi_nodes: &[
            tnode!("G_A1", -120.0, -210.0, Gate, 224.0, false),
            tnode!("G_B20", 120.0, -190.0, Gate, 224.0, false),
            tnode!("DEICE_G", -260.0, -160.0, DeIcePad, 224.0, false),
            tnode!("TW_A", 0.0, -110.0, Taxi, 0.0, false),
            tnode!("RW22_A", 1354.0, -1403.0, RunwayEnd, 224.0, false),
            tnode!("RW22_B", -1354.0, 1403.0, RunwayEnd, 44.0, false),
        ],
        taxi_edges: &[
            tedge!("G_A1", "TW_A", "A"), tedge!("G_B20", "TW_A", "B"), tedge!("DEICE_G", "TW_A", "D"),
            tedge!("TW_A", "RW22_A", "A"), tedge!("TW_A", "RW22_B", "A"),
            tedge!("RW22_A", "RW22_B", "22"),
        ],
        terminals: &[
            term!("Geneva Main & Satellites", 0.0, -260.0, 320.0, 20.0, 85.0, 224.0, Crescent, [0.87, 0.89, 0.92]),
        ],
        towers: &[tower!("GVA_MAIN", "Cointrin Control Tower", -190.0, -220.0, 48.0, 9.5, true)],
        landmarks: &[
            lmark!(WaterBay, 2200.0, 900.0, 2800.0, 1.0, 3600.0, 20.0),
            lmark!(ResidentialHouses, 800.0, 1100.0, 1200.0, 12.0, 900.0, 0.0),
            lmark!(AlpsPeaks, 2800.0, 2400.0, 5600.0, 820.0, 1800.0, 35.0),
        ],
    },

    // 20. EDDF — Frankfurt Airport
    AirportDef {
        icao: "EDDF", iata: "FRA",
        name: "Frankfurt Airport", city: "Frankfurt am Main", country: "Germany",
        region: Germany, difficulty: 5, unlock_cost: 1900, latitude_deg: 50.0379, elevation_ft: 364,
        description: "Germany's colossal Lufthansa hub with four runways (including Runway West 18 & Northwest 07L/25R) and CargoCity South.",
        famous_for: "Runway 18 West takeoff bridge, Autobahn bridge & Lufthansa super-hub",
        special_feature: MultiTowerShuttle,
        runways: &[
            rw!("07C/25C", "07C", "25C", 69.0, 0.0, -140.0, 4000.0, 60.0, true, Some("07R/25L"), 3.0, false, "RW07C_A", "RW07C_B"),
            rw!("07R/25L", "07R", "25L", 69.0, 80.0, 140.0, 4000.0, 45.0, true, Some("07C/25C"), 3.0, false, "RW07R_A", "RW07R_B"),
            rw!("07L/25R", "07L", "25R", 69.0, -520.0, -680.0, 2800.0, 45.0, true, None, 3.0, false, "RW07L_A", "RW07L_B"),
            rw!("18/36", "18", "36", 179.0, -1040.0, 420.0, 4000.0, 45.0, false, None, 3.0, false, "RW18_A", "RW18_B"),
        ],
        taxi_nodes: &[
            tnode!("G_A20", -120.0, -340.0, Gate, 69.0, false),
            tnode!("G_Z50", 140.0, -340.0, Gate, 69.0, false),
            tnode!("G_E5", 340.0, -290.0, Gate, 69.0, false),
            tnode!("R_CARGO_S", -240.0, 380.0, RemoteStand, 69.0, true),
            tnode!("DEICE_F", -420.0, -240.0, DeIcePad, 69.0, false),
            tnode!("TW_N", 0.0, -260.0, Taxi, 0.0, false),
            tnode!("TW_S", -180.0, 260.0, Taxi, 0.0, false),
            tnode!("RW07C_A", -1867.0, 577.0, RunwayEnd, 69.0, false),
            tnode!("RW07C_B", 1867.0, -857.0, RunwayEnd, 249.0, false),
            tnode!("RW07R_A", -1787.0, 857.0, RunwayEnd, 69.0, false),
            tnode!("RW07R_B", 1947.0, -577.0, RunwayEnd, 249.0, false),
            tnode!("RW07L_A", -1827.0, -178.0, RunwayEnd, 69.0, false),
            tnode!("RW07L_B", 787.0, -1182.0, RunwayEnd, 249.0, false),
            tnode!("RW18_A", -1075.0, -1580.0, RunwayEnd, 179.0, false),
            tnode!("RW18_B", -1005.0, 2420.0, RunwayEnd, 359.0, false),
        ],
        taxi_edges: &[
            tedge!("G_A20", "TW_N", "N"), tedge!("G_Z50", "TW_N", "N"), tedge!("G_E5", "TW_N", "N"),
            tedge!("R_CARGO_S", "TW_S", "S"), tedge!("DEICE_F", "TW_N", "N"), tedge!("TW_N", "TW_S", "M"),
            tedge!("TW_N", "RW07C_A", "N"), tedge!("TW_N", "RW07C_B", "N"),
            tedge!("TW_S", "RW07R_A", "S"), tedge!("TW_S", "RW07R_B", "S"),
            tedge!("TW_N", "RW07L_A", "P"), tedge!("TW_N", "RW07L_B", "P"),
            tedge!("TW_N", "RW18_A", "W"), tedge!("TW_S", "RW18_B", "W"),
            tedge!("RW07C_A", "RW07C_B", "07C"), tedge!("RW07R_A", "RW07R_B", "07R"),
            tedge!("RW07L_A", "RW07L_B", "07L"), tedge!("RW18_A", "RW18_B", "18"),
        ],
        terminals: &[
            term!("Terminal 1 (A/B/C/Z)", 20.0, -400.0, 520.0, 24.0, 140.0, 69.0, Pier, [0.85, 0.87, 0.90]),
            term!("Terminal 2", 360.0, -340.0, 240.0, 24.0, 90.0, 69.0, Concourse, [0.88, 0.90, 0.93]),
        ],
        towers: &[
            tower!("FRA_DFS", "Frankfurt DFS Main Tower", 60.0, -280.0, 70.0, 12.0, true),
            tower!("FRA_WEST", "Frankfurt Apron West Tower", -680.0, -160.0, 52.0, 10.0, false),
        ],
        landmarks: &[
            lmark!(Highway, 0.0, -780.0, 3800.0, 1.0, 34.0, 69.0),
            lmark!(ResidentialHouses, 400.0, -1350.0, 1600.0, 12.0, 800.0, 0.0),
            lmark!(CitySkyline, 2600.0, -2600.0, 1100.0, 270.0, 1100.0, 0.0),
        ],
    },

    // 21. EDDM — Munich Airport (Franz Josef Strauss)
    AirportDef {
        icao: "EDDM", iata: "MUC",
        name: "Munich Airport", city: "Munich", country: "Germany",
        region: Germany, difficulty: 3, unlock_cost: 1000, latitude_deg: 48.3538, elevation_ft: 1487,
        description: "Clean, symmetrical dual-parallel Bavarian hub with the glass-roofed MAC Forum and snow-capped Alps in the southern distance.",
        famous_for: "Dual independent 4,000m parallel runways & iconic MAC Forum",
        special_feature: SimultaneousParallel,
        runways: &[
            rw!("08L/26R", "08L", "26R", 81.0, 0.0, -560.0, 4000.0, 60.0, true, Some("08R/26L"), 3.0, false, "RW08L_A", "RW08L_B"),
            rw!("08R/26L", "08R", "26L", 81.0, 120.0, 560.0, 4000.0, 60.0, true, Some("08L/26R"), 3.0, false, "RW08R_A", "RW08R_B"),
        ],
        taxi_nodes: &[
            tnode!("G_T1", -180.0, 0.0, Gate, 81.0, false),
            tnode!("G_T2", 180.0, 0.0, Gate, 81.0, false),
            tnode!("G_SAT", 420.0, 0.0, Gate, 81.0, false),
            tnode!("R_CARGO", -380.0, 320.0, RemoteStand, 81.0, true),
            tnode!("DEICE_M", -340.0, -280.0, DeIcePad, 81.0, false),
            tnode!("TW_N", 0.0, -320.0, Taxi, 0.0, false),
            tnode!("TW_S", 60.0, 320.0, Taxi, 0.0, false),
            tnode!("RW08L_A", -1975.0, -247.0, RunwayEnd, 81.0, false),
            tnode!("RW08L_B", 1975.0, -873.0, RunwayEnd, 261.0, false),
            tnode!("RW08R_A", -1855.0, 873.0, RunwayEnd, 81.0, false),
            tnode!("RW08R_B", 2095.0, 247.0, RunwayEnd, 261.0, false),
        ],
        taxi_edges: &[
            tedge!("G_T1", "TW_N", "N"), tedge!("G_T2", "TW_N", "N"), tedge!("G_SAT", "TW_S", "S"),
            tedge!("R_CARGO", "TW_S", "S"), tedge!("DEICE_M", "TW_N", "N"), tedge!("TW_N", "TW_S", "W"),
            tedge!("TW_N", "RW08L_A", "N"), tedge!("TW_N", "RW08L_B", "N"),
            tedge!("TW_S", "RW08R_A", "S"), tedge!("TW_S", "RW08R_B", "S"),
            tedge!("RW08L_A", "RW08L_B", "08L"), tedge!("RW08R_A", "RW08R_B", "08R"),
        ],
        terminals: &[
            term!("Terminal 1", -200.0, 0.0, 80.0, 22.0, 320.0, 81.0, Concourse, [0.85, 0.87, 0.90]),
            term!("Terminal 2 & Satellite", 260.0, 0.0, 120.0, 24.0, 360.0, 81.0, Pier, [0.88, 0.90, 0.94]),
        ],
        towers: &[tower!("MUC_MAIN", "Munich Control Tower", 20.0, -40.0, 78.0, 12.0, true)],
        landmarks: &[
            lmark!(ResidentialHouses, -1000.0, -1400.0, 1400.0, 12.0, 900.0, 0.0),
            lmark!(AlpsPeaks, 400.0, 3400.0, 5800.0, 520.0, 1600.0, 0.0),
        ],
    },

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
