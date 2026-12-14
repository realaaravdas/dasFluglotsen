# INTEGRATION - gfx-world (terrain, water, vegetation, buildings, airfield markings)

Nothing here could be compiled in the cloud. Plain-C++ parts are tested (`make -C unreal/Tools/coretests test`, 231 tests green,
9 new in `tests/test_scatter.cpp`). The Unreal files were re-read for includes, shadowing and engine names but are unverified.

## 1. What was built, file by file
| File | Content |
|---|---|
| `Dfl/scatter.h/.cpp` (new, no Unreal) | `dfl::world`: surface-id classification, ear clipping, `clean_ring`, perimeter cumulative (wall U), gable-roof fit, building height fallback by area/kind, `ExclusionMask` (4 m cells), `scatter_trees` (deterministic, nearest-first thinning to a cap), runway marking layout (edge lines, threshold stripes by width, aiming points, touchdown zone, centre dashes) and designator glyphs (7-segment digits + L/C/R). |
| `Private/World/DfMeshBuilder.h` | UV contract (documented at the top of the file), `FSection` now with tangents, `AddFull`, `TriBoth`; `FTiledSections` (culling tiles); `AddRibbon`, `AddOrientedRect`, `AddFlatPoly`, `OffsetPolyline`; new `AddBuilding` (see 3). `FSection::Add(Pos, Normal, Color)` keeps its old signature (the tower-cab code still uses it) but UV is now world METRES (was metres/100). |
| `Private/World/DfAirportActor.cpp`, `Public/World/DfAirportActor.h` | Rewritten `BuildAll`: tiled terrain with detail patch, water, pavement shoulders, markings, tiled roads/buildings, vegetation, LogDfl statistics. |

### UV / vertex contract (summary; the authoritative text is the comment at the top of `DfMeshBuilder.h`)
- Terrain, water, pavement, markings, roads, rail: **UV = (East m, South m)**. Wall: **U = metres along the wall, continuous around the footprint, V = metres above ground** (foundation strip has V in -1..0). Roof: world metres. Tangents are supplied (TangentX = +U, TangentY = +V).
- Terrain vertex alpha = **surface id**: 0 grass, 1 forest floor, 2 farmland, 3 built-up/dirt, 4 sand/shore, 5 rock (slope >= 0.55 rise/run), 6 sea/lake bed (only visible through water). RGB keeps the land-cover tint. Read it in a material as `round(VertexColor.A * 255)`; blend neighbouring ids with the interpolated value. Airfield infield (within runway half width + 110 m) is forced to grass (id 0, mown tint).
- Water section vertex alpha = depth 0 (shoreline) .. 255 (>= 6 m); RGB water tint. Everything else alpha = 255.
- Building walls above 6 m are split at V = 4.5 m: ground-floor band tinted 0.88 of the upper band.

## 2. How to wire (integrator / other packages)
1. **Material package (gfx-materials)**: sections now have a new logical kind **5 = water**. The actor first tries `/Game/Look/MI_DfWater` (loaded directly, no Look edit needed); otherwise `DfLook::AirportSectionMaterial(5, ...)` returns the fallback vertex-colour material (opaque blue). Kinds 0..4 are unchanged (terrain, pavement, markings, roads, buildings) but there are now MANY sections per kind (terrain ~32 tiles, buildings/roads tiled); every section of a kind gets the same material.
   Foliage: optional `/Game/Look/MI_DfFoliage` and `/Game/Look/MI_DfBark` (a `Color` vector parameter is set on a dynamic instance if present); else the engine `BasicShapeMaterial` is tinted via its `Color` parameter.
2. **No Build.cs change is needed** (HISM/ISM components are in Engine; ProceduralMeshComponent already listed).
3. **No game-mode change needed.** New actor properties (all `EditAnywhere`): `TerrainGrid` (default now 481, coarse outer grid), `DetailRadiusM` 2400, `DetailSpacingM` 12, `bGenerateVegetation` true, `MaxTrees` 20000, `VegetationRadiusM` 2500, `TreeCullDistanceM` 1800, mesh overrides `ConiferCrownMesh`/`BroadleafCrownMesh`/`TrunkMesh`, material overrides `FoliageMaterial`/`BarkMaterial`. `TerrainRelief` still works (the height function `FDfTerrain::Ground` is untouched).
4. Tower-cab code (`Player/DfTowerCab.cpp`, not mine) compiles against the unchanged `FSection::Add/Quad/Tri` API; its UVs are now in metres instead of metres/100 (only matters if its material tiles by UV; the screen quad overrides UV itself).

## 3. Behaviour notes
- **Terrain**: coarse warped grid (4x4 tiles, hole in the centre) + uniform detail patch (4x4 tiles, ~160k vertices at the defaults) whose borders are the coarse axis lines; seams are hidden by 4 m double-sided skirts. Normals come from central differences of the full height field (seamless across tiles). Vertices within 14 m (inner) / 30 m (outer) of water and < 5 m above sea level get sand (id 4).
- **Water**: water-land-cover vertices are lowered below sea level by 0.35 + 5.5 * f^2 m (f = water fraction in an 8 x 2 ring neighbourhood, 40/90 m) so the shore is a gentle ramp; a flat `Water` section at sea level covers every cell with a wet corner; four quads cover the open sea outside the +-18 km DEM square (no overlap with land).
- **Buildings**: height = OSM height or fallback by area/kind (`building_height`); sunk 1 m below the lowest footprint corner (no gap/z-fight on slopes); flat roofs get a 0.9 m parapet (outer + inner faces) for buildings >= 6 m and > 60 m2; plain `PolyBuilding` rectangles (4 corners, < 260 m2, <= 12 m) get gable roofs with end triangles; palette of 12 wall colours + glazed tint above 30 m + terracotta roofs 25 %. Roof overhangs and chimneys not done.
- **Pavements / markings**: runway shoulders (width+15) and taxiway shoulders (width+5) below the asphalt; markings section (+0.07 m): runway edge lines, threshold stripes, designators (from the airport table `DesignatorA/B`), aiming points, touchdown-zone bars (ILS runways >= 1800 m), centre dashes; taxiway/taxilane yellow centrelines, taxiway edge lines, hold-short bars (two solid + two dashed) at every `PointHold`.
- **Vegetation**: scattered by `dfl::world::scatter_trees` from the land-cover raster (forest R, built-up B for street trees, little on grass; none on water), exclusion mask from buildings (1.5 m margin), aprons/parking (8 m), runway corridor (half width + 120 m), taxiways (+22 m), roads (+1 m), rail 3.5 m, towers 25 m. 3 variants: conifer (cone), broadleaf (sphere + cylinder trunk), bush (sphere). 4 `UHierarchicalInstancedStaticMeshComponent`s, collision off, cull distance `TreeCullDistanceM` (trunks 0.6x, bushes 0.5x).
- **Performance**: no collision on the airport mesh, `bUseAsyncCooking = true`, ~100 sections for culling; per-kind vertex/triangle counts are logged to `LogDfl` after every build ("Built KSFO: ... vertices, ... triangles ...").

## 4. Risks / untested
- **Tree meshes are the engine basic shapes** (`/Engine/BasicShapes/Cone|Sphere|Cylinder`), chosen because they need no extra module and no runtime `FMeshDescription` code. Sphere has several hundred triangles: 20k trees may cost several million triangles when all are in view; lower `MaxTrees`/`TreeCullDistanceM` or assign low-poly tree meshes (pivot at the base) to the three mesh override properties. Instances are scaled from the mesh bounds, so any pivot works vertically. Custom per-instance colour is not implemented (colour comes from 3 materials).
- Engine API calls I am least sure of: `UInstancedStaticMeshComponent::SetCullDistances(int32,int32)`, `AddInstances(const TArray<FTransform>&, bool)`, `UStaticMesh::GetBounds()`, `AActor::AddInstanceComponent`. All are long-standing; if one fails to compile, the fix is local to `MakeInstances` / `MakePart` in `DfAirportActor.cpp`.
- `TCHAR_TO_ANSI(*Rw.DesignatorA)` is passed straight into `runway_designator` (valid for the full expression only; that is how it is used).
- Land-cover water vs DEM: lakes at altitude are put at sea level (inherited from the existing `Ground()` rule).
- Terrain tint/surface id is computed per vertex from the 4096^2 raster at 12 m spacing; the coast therefore follows ~12 m cells (outer ring 30 m+).
- Build time rises: ~400k terrain vertices with ~30 raster lookups each, plus markings; expect 1-3 s in the editor (see log line).

## 5. Not done / left
- Barrel-vault hangar roofs, rooftop plant boxes, roof overhangs, jetbridge detail, KSFO landmark/dressing meshes (F-WORLD-06/07 dressing), edge/stand paint, taxi signs, displaced thresholds, runway lights (render/materials packages).
- Vegetation extras: hedges along field edges, farmland crops, OSM tree points (`PointTree`), generated low-poly tree `UStaticMesh` (FMeshDescription path deliberately skipped; would need `MeshDescription`/`StaticMeshDescription` in Build.cs).
- Terrain LOD / distance-based vertex budget beyond the two grids; shore foam / waves are for the water material.
