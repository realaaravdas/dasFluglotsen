// World-building math with no Unreal dependency (owner: gfx-world). Frame: x = east, z = south, metres.
// Used by Private/World/* : surface classification, tree scatter, exclusion mask, ear clipping, gable-roof fitting,
// runway marking layout (threshold stripes, touchdown zone, designator digits).
#pragma once
#include <cstdint>
#include <vector>

namespace dfl {
namespace world {

struct WPt { double x = 0, z = 0; };

// ---- hashing -------------------------------------------------------------------------------------------------
uint32_t hash_u32(uint32_t v);
float rand01(uint32_t seed);               // [0,1)

// ---- terrain surface id (written to the terrain vertex colour alpha) -----------------------------------------
enum Surface : uint8_t { SurfGrass = 0, SurfForest = 1, SurfFarmland = 2, SurfBuiltUp = 3, SurfSand = 4, SurfRock = 5, SurfSeaBed = 6 };
constexpr float kRockSlope = 0.55f;        // rise/run (about 29 degrees) above which a land vertex is rock

/// Channels are 0..1 land-cover values (R forest, G water, B built-up, A farmland). `slope` is rise/run.
/// `near_water_land` = land vertex close to a water vertex (shoreline).
uint8_t classify_surface(float forest, float water, float builtup, float farm, float slope, bool near_water_land);
float slope_from_gradient(float dx, float dz);

// ---- 2D helpers ----------------------------------------------------------------------------------------------
double seg_dist(double px, double pz, double ax, double az, double bx, double bz);
double polygon_area2(const std::vector<WPt>& p);          // signed, twice the area (positive = counter-clockwise in x/z)
/// Cumulative perimeter distance at each vertex of a closed ring (size n+1; last = total perimeter). Used for wall U.
std::vector<double> perimeter_cumulative(const std::vector<WPt>& ring);
/// Removes the closing duplicate and consecutive near-duplicates.
std::vector<WPt> clean_ring(const std::vector<WPt>& in);
/// Ear clipping of a simple polygon (no holes). Appends index triples (counter-clockwise) into `out`.
void ear_clip(const std::vector<WPt>& pts, std::vector<int>& out);

// ---- roofs ---------------------------------------------------------------------------------------------------
struct GableFit
{
    bool ok = false;
    WPt c[4];                    // the four footprint corners in input order
    WPt ridge_a, ridge_b;        // ridge end points (mid points of the two short edges)
    int short_edge_a = 0;        // edge index (c[i] -> c[i+1]) of the first short edge; the other is (i+2)%4
    double length = 0, width = 0;
};
/// ok only for a (nearly) rectangular 4-corner footprint.
GableFit fit_gable(const std::vector<WPt>& ring);
float gable_rise(float short_width_m);
/// Building height from OSM (>0) or a fallback from footprint area / kind (kind 1 terminal, 3 hangar, 4 parking structure).
float building_height(float osm_height, double area_m2, int kind);

// ---- exclusion mask (no trees on pavement / buildings) ---------------------------------------------------------
class ExclusionMask
{
public:
    ExclusionMask(float half_extent_m, float cell_m);
    void stamp_circle(double x, double z, double r);
    void stamp_capsule(double ax, double az, double bx, double bz, double r);
    void stamp_polygon(const std::vector<WPt>& ring, double margin);
    bool blocked(double x, double z) const;   // outside the mask counts as free
    int cells() const { return n_; }
private:
    float half_, cell_;
    int n_;
    std::vector<uint8_t> bits_;
};

// ---- tree scatter ----------------------------------------------------------------------------------------------
enum TreeVariant : uint8_t { TreeConifer = 0, TreeBroadleaf = 1, TreeBush = 2 };
struct TreeSpec { float x, z, scale, yaw; uint8_t variant; };
struct ScatterParams
{
    float radius_m = 2500.f;       // only inside this radius of the origin
    float cell_m = 7.f;            // candidate grid spacing
    float forest_p = 0.95f;        // probability of a tree per candidate in full-density forest
    float city_p = 0.06f;          // built-up cells (street/garden trees)
    float grass_p = 0.004f;        // open grass / farmland edge
    float lc_half_m = 6000.f;      // half extent of the land-cover raster
    int max_trees = 20000;
    uint32_t seed = 1;
};
/// `rgba` = land-cover raster (size x size, row 0 = north), may be null (then nothing is produced).
/// If more than max_trees candidates exist the nearest ones win (deterministically thinned by a distance-weighted key).
void scatter_trees(const uint8_t* rgba, int lc_size, const ExclusionMask* excl, const ScatterParams& prm, std::vector<TreeSpec>& out);

// ---- runway marking layout -------------------------------------------------------------------------------------
/// Rectangle in the runway frame. `along` is metres from the runway centre toward end B (direction of the heading),
/// `lat` is metres to the RIGHT of that direction. len = size along, wid = size across.
struct MarkRect { float along, lat, len, wid; };
/// Edge lines, threshold stripes, aiming points, touchdown zone, centre dashes (no designators).
void runway_markings(float length_m, float width_m, bool precision, std::vector<MarkRect>& out);
/// Designator text such as "10L" painted at the A end (is_end_a) or B end. Text rows: digits, then the letter row.
void runway_designator(const char* text, float length_m, bool is_end_a, std::vector<MarkRect>& out);

} // namespace world
} // namespace dfl
