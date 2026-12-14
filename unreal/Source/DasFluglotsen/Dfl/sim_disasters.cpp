// Disasters / emergencies (F-AIR-06). Port of src/sim/disasters.rs and the trigger/resolve/timer code in src/sim/mod.rs.
#include "Dfl/sim_impl.h"
#include <algorithm>
#include <cmath>

namespace dfl {

void Simulation::Impl::resolve_disaster(DisasterKind kind) { if (has_disaster && disaster.kind == kind) has_disaster = false; }

void Simulation::Impl::trigger_disaster(DisasterKind kind) {
    if (!loaded || ap.runways.empty()) return;
    uint32_t target_id = 0;
    const std::string& rwy0 = ap.runways[0].designator_a;
    switch (kind) {
        case DisasterKind::EngineFire: case DisasterKind::GearMalfunction: case DisasterKind::MedicalEmergency: case DisasterKind::RadioBlackout: {
            for (Aircraft& ac : aircraft) {
                if (!(ac.phase == FlightPhase::InboundApproach || ac.phase == FlightPhase::FinalApproach || ac.phase == FlightPhase::TaxiToRunway)) continue;
                ac.emergency = kind == DisasterKind::EngineFire ? EmergencyKind::EngineFire : kind == DisasterKind::GearMalfunction ? EmergencyKind::GearMalfunction
                             : kind == DisasterKind::MedicalEmergency ? EmergencyKind::MedicalEmergency : EmergencyKind::RadioBlackout;
                ac.squawk = kind == DisasterKind::RadioBlackout ? 7600 : 7700;
                target_id = ac.id;
                const std::string& rw_des = ap.runways[(size_t)ac.assigned_runway % ap.runways.size()].designator_a;
                std::string msg = phr::emergency_callout(kind, ac.radio_callsign, rw_des);
                if (kind != DisasterKind::RadioBlackout) say(RadioEvent::From::Aircraft, ac.radio_callsign, msg, true);
                notice(NoticeCategory::Emergency, ac.radio_callsign, "MAYDAY", msg, 8.0f);
                break;
            }
            break;
        }
        case DisasterKind::DroppedBagRunway: {
            const RunwayDef& rw = ap.runways[0];
            ActiveDisaster d; d.kind = kind; d.has_fod = true; d.fod_pos = Vec3{rw.center.x + 40.0f, 0.4f, rw.center.z}; d.remaining_s = 28.0f;
            disaster = d; has_disaster = true;
            notice(NoticeCategory::Emergency, "Ops Patrol", "RUNWAY FOD", "FOD alert: a dropped suitcase is lying on runway " + rw.name + "! Ops jeep dispatched \xE2\x80\x94 keep aircraft clear.", 7.5f);
            return;
        }
        case DisasterKind::TowerPowerOutage:
            notice(NoticeCategory::Emergency, "Tower Facilities", "POWER OUT", "Tower grid outage \xE2\x80\x94 lighting is down. Hit the emergency alarm to start the backup generators.", 8.0f);
            break;
        case DisasterKind::Microburst:
            weather = WeatherType::WindShear; wind_kts = 34.0f;
            notice(NoticeCategory::Emergency, "ATIS Weather", "WINDSHEAR", "Microburst wind shear alert, all runways. Expect 34 knot gusts.", 7.5f);
            break;
    }
    ActiveDisaster d; d.kind = kind; d.target_aircraft_id = target_id; d.remaining_s = 36.0f;
    disaster = d; has_disaster = true;
    (void)rwy0;
}

bool Simulation::trigger_disaster(DisasterKind k) {
    if (impl_->has_disaster) return false;
    impl_->trigger_disaster(k); return impl_->has_disaster;
}
void Simulation::trigger_disaster_forced(DisasterKind k) { impl_->trigger_disaster(k); }

void Simulation::Impl::tick_disasters(float dt) {
    if (has_disaster) {
        disaster.remaining_s -= dt;
        if (disaster.remaining_s <= 0.0f && disaster.kind == DisasterKind::DroppedBagRunway) {
            totals.bags_rescued += 1;
            notice(NoticeCategory::GroundCrew, "Ops Patrol", "CLEAR", "Ops Jeep retrieved the runaway suitcase from the runway! Surface clear.", 5.0f);
            has_disaster = false;
        } else if (disaster.remaining_s <= 0.0f && disaster.kind == DisasterKind::Microburst) {
            weather = WeatherType::Rain; wind_kts = 14.0f; has_disaster = false;
        } else if (disaster.kind == DisasterKind::EngineFire || disaster.kind == DisasterKind::GearMalfunction || disaster.kind == DisasterKind::MedicalEmergency || disaster.kind == DisasterKind::RadioBlackout) {
            // Deviation from the Rust (which could lock out all later disasters forever): an aircraft emergency also ends when its
            // aircraft is gone (diverted after 3 go-arounds) or, with no aircraft involved, when the informational timer runs out.
            bool gone = disaster.target_aircraft_id != 0 && find_ac(disaster.target_aircraft_id) == nullptr;
            bool idle = disaster.target_aircraft_id == 0 && disaster.remaining_s <= 0.0f;
            if (gone || idle) has_disaster = false;
        }
    }
    if (mode != SimMode::Landing && !has_disaster && random_disasters) {
        disaster_timer -= dt;
        if (disaster_timer <= 0.0f) {
            disaster_timer = rng.range(70.0f, 125.0f);
            static const DisasterKind kinds[6] = {DisasterKind::DroppedBagRunway, DisasterKind::MedicalEmergency, DisasterKind::EngineFire,
                                                  DisasterKind::RadioBlackout, DisasterKind::GearMalfunction, DisasterKind::TowerPowerOutage};
            trigger_disaster(kinds[rng.index(6)]);
        }
    }
}

bool Simulation::use_light_gun(bool green) {
    if (!green) return false;
    for (Aircraft& ac : impl_->aircraft) {
        if (ac.emergency != EmergencyKind::RadioBlackout) continue;
        if (ac.phase == FlightPhase::InboundApproach || ac.phase == FlightPhase::FinalApproach) ac.cleared_to_land = true; else ac.cleared_for_takeoff = true;
        ac.emergency = EmergencyKind::None;
        impl_->totals.emergencies_handled += 1;
        impl_->resolve_disaster(DisasterKind::RadioBlackout);
        impl_->notice(NoticeCategory::Radio, ac.radio_callsign, "LIGHT GUN", "Steady green \xE2\x80\x94 " + ac.radio_callsign + " acknowledged via wing-rock!", 6.0f);
        return true;
    }
    return false;
}

bool Simulation::press_emergency_alarm() {
    Impl& s = *impl_;
    s.alarm_flash = 5.0f;
    bool have = false; Vec2 target;
    for (const Aircraft& a : s.aircraft) if (a.emergency != EmergencyKind::None) { target = Vec2{a.pos.x, a.pos.z}; have = true; break; }
    if (!have && !s.ap.runways.empty()) { target = s.ap.runways[0].center; have = true; }
    if (have) for (GroundVehicle& v : s.ground.vehicles)
        if (v.kind == GroundVehicleKind::FireTruck || v.kind == GroundVehicleKind::Ambulance) { v.target_pos = target; v.beacon_on = true; v.speed_mps = 24.0f; }
    if (s.has_disaster && s.disaster.kind == DisasterKind::TowerPowerOutage) {
        s.resolve_disaster(DisasterKind::TowerPowerOutage);
        s.totals.emergencies_handled += 1;
        s.notice(NoticeCategory::Emergency, "Facilities", "BACKUP GEN", "Backup diesel generators online! Tower lighting & radar fully restored.", 5.5f);
        return true;
    }
    return false;
}

} // namespace dfl
