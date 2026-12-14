#include "Dfl/upgrades.h"

namespace dfl {

const std::vector<UpgradeDef>& upgrade_catalogue() {
    static const std::vector<UpgradeDef> defs = {
        {UpgradeId::AdvancedRadar, "STARS+ Predictive Radar", "Extends radar vectoring range and adds conflict-alert rings.", 600, 3},
        {UpgradeId::CatIiiIls, "CAT-III Autoland Array", "Allows precision landings in dense fog and low-ceiling storms.", 800, 3},
        {UpgradeId::ExpressDeIce, "Express De-Icing Fleet", "Cuts winter snow de-icing turnaround time by 35% per level.", 550, 3},
        {UpgradeId::ExtraGroundCrew, "Extra Ramp & Ground Crew", "Faster tugs, baggage trains, fueling, and sky-cargo loading.", 500, 3},
        {UpgradeId::EspressoBar, "Barista Espresso Machine", "Doubles alertness recovery and slows fatigue during night shifts.", 350, 3},
        {UpgradeId::HighSpeedShuttle, "Airside Express Shuttle", "High-speed airside shuttle transfer between multi-tower cabs.", 450, 2},
        {UpgradeId::ArffRapidResponse, "ARFF Rapid Crash Tender", "Fire & medical trucks clear runway emergencies twice as fast.", 700, 3},
    };
    return defs;
}

const UpgradeDef* find_upgrade(UpgradeId id) {
    for (const UpgradeDef& d : upgrade_catalogue()) if (d.id == id) return &d;
    return nullptr;
}

const char* upgrade_id_name(UpgradeId id) {
    switch (id) {
        case UpgradeId::AdvancedRadar: return "AdvancedRadar";
        case UpgradeId::CatIiiIls: return "CatIiiIls";
        case UpgradeId::ExpressDeIce: return "ExpressDeIce";
        case UpgradeId::ExtraGroundCrew: return "ExtraGroundCrew";
        case UpgradeId::EspressoBar: return "EspressoBar";
        case UpgradeId::HighSpeedShuttle: return "HighSpeedShuttle";
        case UpgradeId::ArffRapidResponse: return "ArffRapidResponse";
    }
    return "AdvancedRadar";
}

bool upgrade_id_from_name(const std::string& s, UpgradeId& out) {
    for (const UpgradeDef& d : upgrade_catalogue()) if (s == upgrade_id_name(d.id)) { out = d.id; return true; }
    return false;
}

std::optional<uint32_t> upgrade_cost(UpgradeId id, uint8_t current_level) {
    const UpgradeDef* def = find_upgrade(id);
    if (!def || current_level >= def->max_level) return std::nullopt;
    return def->base_cost * (static_cast<uint32_t>(current_level) + 1u);
}

} // namespace dfl
