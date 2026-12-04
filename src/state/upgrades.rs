use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UpgradeId {
    AdvancedRadar,
    CatIiiIls,
    ExpressDeIce,
    ExtraGroundCrew,
    EspressoBar,
    HighSpeedShuttle,
    ArffRapidResponse,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpgradeDef {
    pub id: UpgradeId,
    pub name: &'static str,
    pub description: &'static str,
    pub base_cost: u32,
    pub max_level: u8,
}

pub static UPGRADES: &[UpgradeDef] = &[
    UpgradeDef {
        id: UpgradeId::AdvancedRadar,
        name: "STARS+ Predictive Radar",
        description: "Extends radar vectoring range and adds conflict-alert rings.",
        base_cost: 600,
        max_level: 3,
    },
    UpgradeDef {
        id: UpgradeId::CatIiiIls,
        name: "CAT-III Autoland Array",
        description: "Allows precision landings in dense fog and low-ceiling storms.",
        base_cost: 800,
        max_level: 3,
    },
    UpgradeDef {
        id: UpgradeId::ExpressDeIce,
        name: "Express De-Icing Fleet",
        description: "Cuts winter snow de-icing turnaround time by 35% per level.",
        base_cost: 550,
        max_level: 3,
    },
    UpgradeDef {
        id: UpgradeId::ExtraGroundCrew,
        name: "Extra Ramp & Ground Crew",
        description: "Faster tugs, baggage trains, fueling, and sky-cargo loading.",
        base_cost: 500,
        max_level: 3,
    },
    UpgradeDef {
        id: UpgradeId::EspressoBar,
        name: "Barista Espresso Machine",
        description: "Doubles alertness recovery and slows fatigue during night shifts.",
        base_cost: 350,
        max_level: 3,
    },
    UpgradeDef {
        id: UpgradeId::HighSpeedShuttle,
        name: "Airside Express Shuttle",
        description: "High-speed airside shuttle transfer between multi-tower cabs.",
        base_cost: 450,
        max_level: 2,
    },
    UpgradeDef {
        id: UpgradeId::ArffRapidResponse,
        name: "ARFF Rapid Crash Tender",
        description: "Fire & medical trucks clear runway emergencies twice as fast.",
        base_cost: 700,
        max_level: 3,
    },
];

pub fn upgrade_cost(id: UpgradeId, current_level: u8) -> Option<u32> {
    let def = UPGRADES.iter().find(|u| u.id == id)?;
    if current_level >= def.max_level {
        return None;
    }
    Some(def.base_cost * (u32::from(current_level) + 1))
}
