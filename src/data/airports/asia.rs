use super::*;
use crate::data::airlines::RegionTag::{ChinaHK, India};
use crate::{lmark, rw, tedge, term, tnode, tower};
use LandmarkKind::*;
use SpecialFeature::*;
use TaxiNodeKind::*;
use TerminalStyle::*;

pub static ASIA_AIRPORTS: &[AirportDef] = &[
    // 23. VIDP — Indira Gandhi International Airport (Delhi)
    AirportDef {
        icao: "VIDP", iata: "DEL",
        name: "Indira Gandhi International Airport", city: "New Delhi", country: "India",
        region: India, difficulty: 4, unlock_cost: 1300, latitude_deg: 28.5562, elevation_ft: 777,
        description: "India's mega-gateway with four parallel east-west runways, massive Terminal 3 piers, and dense winter fog CAT-III ops.",
        famous_for: "Four parallel runways & iconic 102m Delhi ATC Tower",
        special_feature: SimultaneousParallel,
        runways: &[
            rw!("11R/29L", "11R", "29L", 107.0, -80.0, 520.0, 4430.0, 60.0, true, Some("11L/29R"), 3.0, false, "RW11R_A", "RW11R_B"),
            rw!("11L/29R", "11L", "29R", 107.0, 40.0, 260.0, 4400.0, 45.0, true, Some("11R/29L"), 3.0, false, "RW11L_A", "RW11L_B"),
            rw!("10/28", "10", "28", 107.0, 120.0, -180.0, 3810.0, 45.0, true, None, 3.0, false, "RW10_A", "RW10_B"),
            rw!("09/27", "09", "27", 92.0, -240.0, -480.0, 2816.0, 45.0, true, None, 3.0, false, "RW09_A", "RW09_B"),
        ],
        taxi_nodes: &[
            tnode!("G_T3A", -140.0, 40.0, Gate, 107.0, false),
            tnode!("G_T3B", 140.0, 20.0, Gate, 107.0, false),
            tnode!("G_T2", 260.0, -320.0, Gate, 107.0, false),
            tnode!("R_CARGO", -420.0, -300.0, RemoteStand, 107.0, true),
            tnode!("TW_N", -200.0, 80.0, Taxi, 0.0, false),
            tnode!("TW_M", 220.0, 80.0, Taxi, 0.0, false),
            tnode!("RW11R_A", -2198.0, -128.0, RunwayEnd, 107.0, false),
            tnode!("RW11R_B", 2038.0, 1168.0, RunwayEnd, 287.0, false),
            tnode!("RW11L_A", -2064.0, -383.0, RunwayEnd, 107.0, false),
            tnode!("RW11L_B", 2144.0, 903.0, RunwayEnd, 287.0, false),
            tnode!("RW10_A", -1702.0, -737.0, RunwayEnd, 107.0, false),
            tnode!("RW10_B", 1942.0, 377.0, RunwayEnd, 287.0, false),
            tnode!("RW09_A", -1647.0, -529.0, RunwayEnd, 92.0, false),
            tnode!("RW09_B", 1167.0, -431.0, RunwayEnd, 272.0, false),
        ],
        taxi_edges: &[
            tedge!("G_T3A", "TW_N", "N"), tedge!("G_T3B", "TW_M", "M"), tedge!("G_T2", "TW_M", "E"),
            tedge!("R_CARGO", "TW_N", "K"), tedge!("TW_N", "TW_M", "P"),
            tedge!("TW_N", "RW11R_A", "N"), tedge!("TW_M", "RW11R_B", "N"),
            tedge!("TW_N", "RW11L_A", "L"), tedge!("TW_M", "RW11L_B", "L"),
            tedge!("TW_N", "RW10_A", "D"), tedge!("TW_M", "RW10_B", "D"),
            tedge!("TW_N", "RW09_A", "C"), tedge!("TW_M", "RW09_B", "C"),
            tedge!("RW11R_A", "RW11R_B", "11R"), tedge!("RW11L_A", "RW11L_B", "11L"),
            tedge!("RW10_A", "RW10_B", "10"), tedge!("RW09_A", "RW09_B", "09"),
        ],
        terminals: &[
            term!("Terminal 3", 0.0, 30.0, 420.0, 24.0, 140.0, 107.0, Pier, [0.87, 0.88, 0.90]),
            term!("Terminal 2", 260.0, -360.0, 190.0, 20.0, 80.0, 107.0, Concourse, [0.85, 0.85, 0.87]),
        ],
        towers: &[tower!("DEL_MAIN", "Delhi 102m Iconic Tower", 40.0, -140.0, 102.0, 13.0, true)],
        landmarks: &[lmark!(Highway, 200.0, -980.0, 3400.0, 1.0, 32.0, 107.0)],
    },

    // 24. VABB — Chhatrapati Shivaji Maharaj International Airport (Mumbai)
    AirportDef {
        icao: "VABB", iata: "BOM",
        name: "Chhatrapati Shivaji Maharaj International", city: "Mumbai", country: "India",
        region: India, difficulty: 5, unlock_cost: 1650, latitude_deg: 19.0896, elevation_ft: 39,
        description: "The world's busiest single-active crossing-runway operation (09/27 & 14/32), framed by the Lotus-inspired Terminal 2 and dense city neighborhoods.",
        famous_for: "Crossing runways 09/27 & 14/32 + Lotus T2 terminal & Arabian Sea",
        special_feature: IntersectingRunways,
        runways: &[
            rw!("09/27", "09", "27", 92.0, 0.0, 0.0, 3445.0, 60.0, true, None, 3.0, false, "RW09_A", "RW09_B"),
            rw!("14/32", "14", "32", 142.0, 220.0, 80.0, 2871.0, 46.0, true, None, 3.0, false, "RW14_A", "RW14_B"),
        ],
        taxi_nodes: &[
            tnode!("G_T2_1", 120.0, -240.0, Gate, 92.0, false),
            tnode!("G_T2_2", 340.0, -210.0, Gate, 142.0, false),
            tnode!("G_T1", -420.0, -220.0, Gate, 92.0, false),
            tnode!("R_CARGO", -180.0, 260.0, RemoteStand, 92.0, true),
            tnode!("TW_N", 180.0, -120.0, Taxi, 0.0, false),
            tnode!("TW_M", -280.0, -110.0, Taxi, 0.0, false),
            tnode!("RW09_A", -1721.0, -60.0, RunwayEnd, 92.0, false),
            tnode!("RW09_B", 1721.0, 60.0, RunwayEnd, 272.0, false),
            tnode!("RW14_A", -664.0, -1051.0, RunwayEnd, 142.0, false),
            tnode!("RW14_B", 1104.0, 1211.0, RunwayEnd, 322.0, false),
        ],
        taxi_edges: &[
            tedge!("G_T2_1", "TW_N", "N"), tedge!("G_T2_2", "TW_N", "E"), tedge!("G_T1", "TW_M", "M"),
            tedge!("R_CARGO", "TW_M", "S"), tedge!("TW_N", "TW_M", "N"),
            tedge!("TW_M", "RW09_A", "M"), tedge!("TW_N", "RW09_B", "N"),
            tedge!("TW_M", "RW14_A", "E"), tedge!("TW_N", "RW14_B", "E"),
            tedge!("RW09_A", "RW09_B", "09"), tedge!("RW14_A", "RW14_B", "14"),
        ],
        terminals: &[
            term!("Terminal 2 (Lotus Roof)", 240.0, -320.0, 280.0, 30.0, 130.0, 142.0, Lotus, [0.92, 0.90, 0.87]),
            term!("Terminal 1", -460.0, -290.0, 200.0, 18.0, 80.0, 92.0, Concourse, [0.84, 0.85, 0.88]),
        ],
        towers: &[tower!("BOM_MAIN", "Mumbai Iconic Sculpted Tower", -40.0, -220.0, 84.0, 12.0, true)],
        landmarks: &[
            lmark!(WaterBay, -3200.0, 0.0, 2400.0, 1.0, 5000.0, 0.0),
            lmark!(CitySkyline, -1600.0, 1600.0, 2400.0, 180.0, 1600.0, 0.0),
        ],
    },

    // 25. VHHH — Hong Kong International Airport (Chek Lap Kok)
    AirportDef {
        icao: "VHHH", iata: "HKG",
        name: "Hong Kong International Airport", city: "Hong Kong", country: "China / Hong Kong",
        region: ChinaHK, difficulty: 4, unlock_cost: 1600, latitude_deg: 22.3080, elevation_ft: 28,
        description: "Reclaimed island super-hub off Lantau with three long parallel runways, Norman Foster's Y-shaped Terminal 1, and deep-water approaches.",
        famous_for: "Reclaimed island three-runway system & Y-shaped Terminal 1",
        special_feature: MultiTowerShuttle,
        runways: &[
            rw!("07L/25R", "07L", "25R", 74.0, -140.0, -680.0, 3800.0, 60.0, true, Some("07C/25C"), 3.0, false, "RW07L_A", "RW07L_B"),
            rw!("07C/25C", "07C", "25C", 74.0, 0.0, -320.0, 3800.0, 60.0, true, Some("07R/25L"), 3.0, false, "RW07C_A", "RW07C_B"),
            rw!("07R/25L", "07R", "25L", 74.0, 120.0, 420.0, 3800.0, 60.0, true, Some("07C/25C"), 3.0, false, "RW07R_A", "RW07R_B"),
        ],
        taxi_nodes: &[
            tnode!("G_T1W", -120.0, 40.0, Gate, 74.0, false),
            tnode!("G_T1E", 260.0, 20.0, Gate, 74.0, false),
            tnode!("G_MF", -460.0, 60.0, Gate, 74.0, false),
            tnode!("R_CARGO", 140.0, 660.0, RemoteStand, 74.0, true),
            tnode!("TW_A", 0.0, -140.0, Taxi, 0.0, false),
            tnode!("TW_J", 40.0, 220.0, Taxi, 0.0, false),
            tnode!("RW07L_A", -1966.0, -156.0, RunwayEnd, 74.0, false),
            tnode!("RW07L_B", 1686.0, -1204.0, RunwayEnd, 254.0, false),
            tnode!("RW07C_A", -1826.0, 204.0, RunwayEnd, 74.0, false),
            tnode!("RW07C_B", 1826.0, -844.0, RunwayEnd, 254.0, false),
            tnode!("RW07R_A", -1706.0, 944.0, RunwayEnd, 74.0, false),
            tnode!("RW07R_B", 1946.0, -104.0, RunwayEnd, 254.0, false),
        ],
        taxi_edges: &[
            tedge!("G_T1W", "TW_A", "A"), tedge!("G_T1E", "TW_A", "A"), tedge!("G_MF", "TW_J", "W"),
            tedge!("R_CARGO", "TW_J", "S"), tedge!("TW_A", "TW_J", "K"),
            tedge!("TW_A", "RW07L_A", "N"), tedge!("TW_A", "RW07L_B", "N"),
            tedge!("TW_A", "RW07C_A", "A"), tedge!("TW_A", "RW07C_B", "A"),
            tedge!("TW_J", "RW07R_A", "J"), tedge!("TW_J", "RW07R_B", "J"),
            tedge!("RW07L_A", "RW07L_B", "07L"), tedge!("RW07C_A", "RW07C_B", "07C"),
            tedge!("RW07R_A", "RW07R_B", "07R"),
        ],
        terminals: &[
            term!("HKIA Terminal 1", 120.0, 20.0, 460.0, 26.0, 160.0, 74.0, Pier, [0.87, 0.90, 0.94]),
            term!("Midfield Concourse", -460.0, 60.0, 240.0, 22.0, 80.0, 74.0, Concourse, [0.85, 0.88, 0.91]),
        ],
        towers: &[
            tower!("HKG_MAIN", "Chek Lap Kok Central Tower", 160.0, -40.0, 79.0, 12.0, true),
            tower!("HKG_NORTH", "HKIA North Runway Tower", -100.0, -500.0, 58.0, 10.0, false),
        ],
        landmarks: &[
            lmark!(WaterBay, 0.0, -2400.0, 7000.0, 1.0, 3200.0, 0.0),
            lmark!(MountainRange, 200.0, 2200.0, 5200.0, 640.0, 1800.0, 0.0),
            lmark!(HarborShips, 1900.0, -1800.0, 480.0, 24.0, 480.0, 0.0),
        ],
    },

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
            lmark!(WaterBay, 400.0, 700.0, 4600.0, 1.0, 3800.0, 0.0),
            lmark!(KowloonActiveApartments, -1100.0, -1080.0, 1200.0, 125.0, 950.0, 45.0),
            lmark!(CheckerboardHill, -1550.0, -680.0, 260.0, 98.0, 240.0, 47.0),
            lmark!(HarborShips, -600.0, 950.0, 420.0, 22.0, 420.0, 0.0),
        ],
    },

    // 27. ZSPD — Shanghai Pudong International Airport
    AirportDef {
        icao: "ZSPD", iata: "PVG",
        name: "Shanghai Pudong International Airport", city: "Shanghai", country: "China / Hong Kong",
        region: ChinaHK, difficulty: 4, unlock_cost: 1700, latitude_deg: 31.1443, elevation_ft: 13,
        description: "Coastal megahub featuring parallel runway pairs, twin gull-wing Terminals 1 & 2, the 430 km/h Shanghai Maglev line, and East/West towers.",
        famous_for: "430 km/h Shanghai Maglev train corridor & gull-wing terminals",
        special_feature: MaglevCorridor,
        runways: &[
            rw!("17L/35R", "17L", "35R", 165.0, -540.0, 0.0, 4000.0, 60.0, true, Some("17R/35L"), 3.0, false, "RW17L_A", "RW17L_B"),
            rw!("17R/35L", "17R", "35L", 165.0, -860.0, 40.0, 3800.0, 60.0, true, Some("17L/35R"), 3.0, false, "RW17R_A", "RW17R_B"),
            rw!("16R/34L", "16R", "34L", 165.0, 480.0, -40.0, 3800.0, 60.0, true, Some("16L/34R"), 3.0, false, "RW16R_A", "RW16R_B"),
            rw!("16L/34R", "16L", "34R", 165.0, 820.0, 20.0, 3400.0, 60.0, true, Some("16R/34L"), 3.0, false, "RW16L_A", "RW16L_B"),
        ],
        taxi_nodes: &[
            tnode!("G_T1", -120.0, -80.0, Gate, 165.0, false),
            tnode!("G_T2", 160.0, -60.0, Gate, 165.0, false),
            tnode!("G_S1", -40.0, 260.0, Gate, 165.0, false),
            tnode!("R_CARGO", 240.0, -480.0, RemoteStand, 165.0, true),
            tnode!("TW_W", -280.0, 0.0, Taxi, 0.0, false),
            tnode!("TW_E", 280.0, 0.0, Taxi, 0.0, false),
            tnode!("RW17L_A", -1058.0, -1932.0, RunwayEnd, 165.0, false),
            tnode!("RW17L_B", -22.0, 1932.0, RunwayEnd, 345.0, false),
            tnode!("RW17R_A", -1352.0, -1795.0, RunwayEnd, 165.0, false),
            tnode!("RW17R_B", -368.0, 1875.0, RunwayEnd, 345.0, false),
            tnode!("RW16R_A", -12.0, -1875.0, RunwayEnd, 165.0, false),
            tnode!("RW16R_B", 972.0, 1795.0, RunwayEnd, 345.0, false),
            tnode!("RW16L_A", 380.0, -1622.0, RunwayEnd, 165.0, false),
            tnode!("RW16L_B", 1260.0, 1662.0, RunwayEnd, 345.0, false),
        ],
        taxi_edges: &[
            tedge!("G_T1", "TW_W", "W"), tedge!("G_T2", "TW_E", "E"), tedge!("G_S1", "TW_W", "S"),
            tedge!("R_CARGO", "TW_E", "K"), tedge!("TW_W", "TW_E", "M"),
            tedge!("TW_W", "RW17L_A", "A"), tedge!("TW_W", "RW17L_B", "A"),
            tedge!("TW_W", "RW17R_A", "B"), tedge!("TW_W", "RW17R_B", "B"),
            tedge!("TW_E", "RW16R_A", "C"), tedge!("TW_E", "RW16R_B", "C"),
            tedge!("TW_E", "RW16L_A", "D"), tedge!("TW_E", "RW16L_B", "D"),
            tedge!("RW17L_A", "RW17L_B", "17L"), tedge!("RW17R_A", "RW17R_B", "17R"),
            tedge!("RW16R_A", "RW16R_B", "16R"), tedge!("RW16L_A", "RW16L_B", "16L"),
        ],
        terminals: &[
            term!("Terminal 1", -140.0, -100.0, 90.0, 24.0, 420.0, 165.0, Crescent, [0.86, 0.89, 0.93]),
            term!("Terminal 2", 160.0, -80.0, 90.0, 24.0, 420.0, 165.0, Crescent, [0.86, 0.89, 0.93]),
            term!("Satellite S1/S2", 10.0, 320.0, 340.0, 20.0, 90.0, 165.0, Concourse, [0.84, 0.86, 0.90]),
        ],
        towers: &[
            tower!("PVG_WEST", "Pudong West Tower", 0.0, -180.0, 88.0, 12.0, true),
            tower!("PVG_EAST", "Pudong East Tower", 240.0, 40.0, 95.0, 12.0, false),
        ],
        landmarks: &[
            lmark!(WaterBay, 3200.0, 0.0, 3200.0, 1.0, 6200.0, 0.0),
            lmark!(MaglevTrack, -220.0, -1400.0, 2800.0, 8.0, 14.0, 75.0),
        ],
    },

    // 28. ZBAA — Beijing Capital International Airport
    AirportDef {
        icao: "ZBAA", iata: "PEK",
        name: "Beijing Capital International Airport", city: "Beijing", country: "China / Hong Kong",
        region: ChinaHK, difficulty: 5, unlock_cost: 2100, latitude_deg: 40.0799, elevation_ft: 116,
        description: "Monumental northern capital hub with three parallel N-S runways, Norman Foster's crimson-and-gold Dragon Terminal 3, and dual control towers.",
        famous_for: "Dragon-shaped Terminal 3 & triple parallel N-S runways",
        special_feature: MultiTowerShuttle,
        runways: &[
            rw!("18R/36L", "18R", "36L", 179.0, -560.0, 40.0, 3200.0, 50.0, true, Some("18L/36R"), 3.0, false, "RW18R_A", "RW18R_B"),
            rw!("18L/36R", "18L", "36R", 179.0, 60.0, 0.0, 3800.0, 60.0, true, Some("01/19"), 3.0, false, "RW18L_A", "RW18L_B"),
            rw!("01/19", "01", "19", 359.0, 840.0, -40.0, 3800.0, 60.0, true, Some("18L/36R"), 3.0, false, "RW01_A", "RW01_B"),
        ],
        taxi_nodes: &[
            tnode!("G_T3C", 460.0, -200.0, Gate, 179.0, false),
            tnode!("G_T3E", 480.0, 220.0, Gate, 179.0, false),
            tnode!("G_T2", -260.0, 40.0, Gate, 179.0, false),
            tnode!("R_CARGO", -240.0, -360.0, RemoteStand, 179.0, true),
            tnode!("DEICE_B", 260.0, -340.0, DeIcePad, 179.0, false),
            tnode!("TW_W", -240.0, 0.0, Taxi, 0.0, false),
            tnode!("TW_E", 320.0, 0.0, Taxi, 0.0, false),
            tnode!("RW18R_A", -588.0, -1560.0, RunwayEnd, 179.0, false),
            tnode!("RW18R_B", -532.0, 1640.0, RunwayEnd, 359.0, false),
            tnode!("RW18L_A", 27.0, -1900.0, RunwayEnd, 179.0, false),
            tnode!("RW18L_B", 93.0, 1900.0, RunwayEnd, 359.0, false),
            tnode!("RW01_A", 873.0, 1860.0, RunwayEnd, 359.0, false),
            tnode!("RW01_B", 807.0, -1940.0, RunwayEnd, 179.0, false),
        ],
        taxi_edges: &[
            tedge!("G_T3C", "TW_E", "E"), tedge!("G_T3E", "TW_E", "E"), tedge!("G_T2", "TW_W", "W"),
            tedge!("R_CARGO", "TW_W", "N"), tedge!("DEICE_B", "TW_E", "D"), tedge!("TW_W", "TW_E", "K"),
            tedge!("TW_W", "RW18R_A", "W"), tedge!("TW_W", "RW18R_B", "W"),
            tedge!("TW_W", "RW18L_A", "C"), tedge!("TW_E", "RW18L_B", "C"),
            tedge!("TW_E", "RW01_A", "E"), tedge!("TW_E", "RW01_B", "E"),
            tedge!("RW18R_A", "RW18R_B", "18R"), tedge!("RW18L_A", "RW18L_B", "18L"),
            tedge!("RW01_A", "RW01_B", "01"),
        ],
        terminals: &[
            term!("Dragon Terminal 3", 480.0, 0.0, 170.0, 28.0, 620.0, 0.0, DragonCurve, [0.78, 0.20, 0.16]),
            term!("Terminals 1 & 2", -280.0, 40.0, 110.0, 20.0, 320.0, 0.0, Concourse, [0.85, 0.87, 0.90]),
        ],
        towers: &[
            tower!("PEK_EAST", "Beijing T3 East Tower", 420.0, 20.0, 98.5, 13.0, true),
            tower!("PEK_WEST", "Beijing West Tower", -210.0, 120.0, 68.0, 11.0, false),
        ],
        landmarks: &[
            lmark!(Highway, -900.0, 1200.0, 3400.0, 1.0, 34.0, 45.0),
            lmark!(MountainRange, -1200.0, -3400.0, 5400.0, 480.0, 1500.0, 0.0),
        ],
    },
];
