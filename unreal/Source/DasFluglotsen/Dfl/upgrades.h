// Upgrade catalogue and costs. Port of src/state/upgrades.rs (F-STORY-05).
#pragma once
#include <cstdint>
#include <optional>
#include <string>
#include <vector>

namespace dfl {

enum class UpgradeId { AdvancedRadar, CatIiiIls, ExpressDeIce, ExtraGroundCrew, EspressoBar, HighSpeedShuttle, ArffRapidResponse };

struct UpgradeDef {
    UpgradeId id;
    const char* name;
    const char* description;
    uint32_t base_cost;
    uint8_t max_level;
};

const std::vector<UpgradeDef>& upgrade_catalogue();
const UpgradeDef* find_upgrade(UpgradeId id);
/** Rust `{:?}` of the enum ("AdvancedRadar", ...): also the key used in the DFL1 save code. */
const char* upgrade_id_name(UpgradeId id);
bool upgrade_id_from_name(const std::string& s, UpgradeId& out);
/** base_cost * (current_level + 1); nullopt at max level. */
std::optional<uint32_t> upgrade_cost(UpgradeId id, uint8_t current_level);

// --- gameplay effects (FEATURES.md F-STORY-05; the sim multiplies its own constants with these) ---
inline float upgrade_deice_mult(uint8_t lvl) { return 1.0f + static_cast<float>(lvl) * 0.35f; }          // winter de-ice speed
inline float upgrade_ground_crew_mult(uint8_t lvl) { return 1.0f + static_cast<float>(lvl) * 0.3f; }    // ground ops speed
inline float upgrade_ground_crew_taxi_mult(uint8_t lvl) { return 1.0f + static_cast<float>(lvl) * 0.25f; } // aircraft taxi speed/turnaround
inline float upgrade_alertness_drain_mult(uint8_t lvl) { return 1.0f / (1.0f + static_cast<float>(lvl) * 0.4f); }

} // namespace dfl
