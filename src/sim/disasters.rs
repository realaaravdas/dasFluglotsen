use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DisasterKind {
    EngineFire,
    GearMalfunction,
    MedicalEmergency,
    RadioBlackout,
    DroppedBagRunway,
    TowerPowerOutage,
    Microburst,
}

impl DisasterKind {
    pub fn title(self) -> &'static str {
        match self {
            Self::EngineFire => "Engine Fire / Bird Strike",
            Self::GearMalfunction => "Landing Gear Malfunction",
            Self::MedicalEmergency => "In-Flight Medical Emergency",
            Self::RadioBlackout => "NORDO Radio Blackout (Use Light Gun!)",
            Self::DroppedBagRunway => "FOD Alert: Dropped Suitcase on Runway",
            Self::TowerPowerOutage => "Tower Grid Outage (Hit Emergency Alarm/Backup)",
            Self::Microburst => "Severe Microburst Wind Shear",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "EngineFire" => Some(Self::EngineFire),
            "GearMalfunction" => Some(Self::GearMalfunction),
            "MedicalEmergency" => Some(Self::MedicalEmergency),
            "RadioBlackout" => Some(Self::RadioBlackout),
            "DroppedBagRunway" => Some(Self::DroppedBagRunway),
            "TowerPowerOutage" => Some(Self::TowerPowerOutage),
            "Microburst" => Some(Self::Microburst),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveDisaster {
    pub kind: DisasterKind,
    pub target_aircraft_id: Option<u32>,
    pub runway_fod_pos: Option<[f32; 3]>,
    pub remaining_s: f32,
    pub resolved: bool,
}
