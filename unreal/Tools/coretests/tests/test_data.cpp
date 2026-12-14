#include "tests/test_main.h"
#include "Dfl/types.h"
using namespace dfl;
#ifndef DFL_DATA_DIR
#define DFL_DATA_DIR "unreal/Content/Data"
#endif
DFL_TEST(data_tables_load) {
    Database db; std::string err;
    DFL_CHECK(db.load_tables(DFL_DATA_DIR, &err));
    DFL_CHECK(db.airport_index.size() == 28); DFL_CHECK(db.airlines.size() == 64); DFL_CHECK(db.aircraft_types.size() == 10);
    DFL_CHECK(db.find_type("B737") != nullptr);
}
DFL_TEST(ksfo_loads_with_taxi_graph) {
    AirportDef a; std::string err;
    DFL_CHECK(Database::load_airport(DFL_DATA_DIR, "KSFO", a, &err));
    DFL_CHECK(a.runways.size() == 4); DFL_CHECK(a.taxi_nodes.size() == 985); DFL_CHECK(a.taxi_edges.size() == 1309);
    DFL_CHECK_NEAR(a.runways[0].heading_deg, 117.74, 0.01);
}
