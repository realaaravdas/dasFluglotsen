# Integration note: gfx-aircraft package

Branch: worktree of `claude/ecstatic-darwin-jjkzxu` (gfx-materials merged in). `make -C unreal/Tools/coretests test` is green. Nothing Unreal-side could be compiled here; every
Unreal file was re-read for includes / signatures / shadowed names.

## 1. What was built

### Plain C++ (`Source/DasFluglotsen/Dfl/`, tested)
- `glb_model.h/.cpp` (extended, additive): sections are now split per **embedded texture set** (`RenderSection::img_base/img_mr/img_nrm` = GLB image indices, -1 = none;
  `RenderModel::used_images`), carry **per-vertex tangents** (`tan`, 4 floats, only for sections with a normal map; `compute_tangents` - T follows +u, w chosen for Unreal's
  `cross(TangentZ, TangentX) * w`), and cabin windows (`light_cabin`) get a warm colour + `RenderLook::window` (lit only at night). Lamps/glass never carry textures. UVs were
  already carried (glTF v-down == Unreal v-down, passed as is).
- `ground_render_lights.h/.cpp`: `build_airfield_layout(AirportDef, AirfieldLayout&)` - port of `airlights.rs` geometry: runway edge (amber over the last 610 m), centreline (red last 300 m,
  alternating 300-900 m), threshold green / end red bars + wing bars, ALSF-2 approach system (ILS or > 2400 m), PAPI banks (`papi_view_angle_deg`, `papi_unit_white` with the Rust transitions
  g-0.5 / g-0.17 / g+0.17 / g+0.5), taxiway centre (green, 15 m) + edge (blue, 30 m, +-7.5 m) from the taxi graph (ramp and runway edges skipped, spacing widened above a cap),
  apron flood poles beside the gate nodes. KSFO: ~13.6 k light points, 38 poles, 32 PAPI units.
- `ground_render.h/.cpp`: `build_ground_instances(const Simulation&, std::vector<ModelInstance>&, double time_s, const GroundRenderOptions* = nullptr)`. Emits, with ids unique per model:
  vehicles (+ roof beacon rules), 3 `bag_cart`s per baggage tractor, dropped bag, `loader_belt` (pitch from lift), `towbar` while the tug couples/pushes/releases (crew.rs formula),
  **seated drivers** (`cab_rig` with the steering joint + a sat `worker`/`civ` figure with arms IK'd to the wheel, rhd airports, backwards-facing loader cab), all `GroundPerson` roles
  (baggage handlers pick/carry/place with a suitcase, pushback crew walk/crouch/wave, ramp marshals, passengers/joggers with the Rust civ palette), **wheel chocks + two chock agents**
  per turnaround aircraft (`chock_phase`), the **wand marshaller** for aircraft taxiing in (< 150 m, `marshaller_rig`), and **jetbridges** (`plan_jetbridge`, extension animated 8 m .. docked
  length, cab on the real aircraft door when an aircraft is docked at that gate) + the operator figure. Options: `db` (aircraft lengths), camera culling for figures (520 m) and drivers (117 m).
- Tests: `tests/test_glb_model.cpp` (textures, tangents), `tests/test_ground_render.cpp` (lights layout + ground instances, incl. a full arrival-turnaround-pushback run on KSFO).

### Unreal glue (`Source/DasFluglotsen/Render/`, UNCOMPILED)
- `DfMaterialFactory.h/.cpp` (new): runtime materials and textures, **editor builds only** (`WITH_EDITOR`; packaged builds get `nullptr` and fall back).
  - `GetModelMaterial(bTextured)`: vertex colour (livery tint) x `BaseTex`; `Roughness`/`Metallic` scalars x `MRTex` G/B; `NormalTex` (green flipped glTF -> Unreal, `NormalStrength` lerp);
    `Emissive` scalar (vertex colour x Emissive). Two-sided. Parameter names `Roughness`, `Metallic`, `Emissive` kept.
  - `CreateTextureFromEncoded`: `IImageWrapper` (JPEG/PNG) -> mip-mapped `UTexture2D` (editor `Source.Init` path, so mips + compression are built by the texture compiler; sRGB for
    base colour, linear masks for metal/rough, `TC_Normalmap` for normals). Rooted.
  - `GetLightBulbMaterial()` (unlit emissive, params `Color`, `Intensity`, `Grow`, `MaxGrow`) and `GetLightHaloMaterial()` (additive unlit, sphere shaded with a view-facing falloff =
    soft round glare, no billboard needed). Both grow with camera distance through a WorldPositionOffset so far lights stay visible.
- `DfModelLibrary.*` (extended): `Opt.load_images` on in editor builds; decoded textures cached by name + length + CRC (shared by all models), `FDfModelAsset::Images`,
  `GetSectionMaterial(Asset, SectionIndex)` (textured MID per texture-set + look, else look material), tangents handed to `CreateMeshSection`. Base material order for untextured looks:
  `DfLook::GetModelMaterial()` (gfx-materials) -> `/Game/Materials/M_DfModel` -> own runtime material -> `M_DfVertexColor` -> engine debug materials. Window looks glow
  `0.04 + 2.4 * night^2`, lamps `1.6 + 2.4 * night` (Rust).
- `DfModelComponent.cpp`: uses `GetSectionMaterial` and tangents.
- `DfAirfieldLights.h/.cpp` (new) `ADfAirfieldLights`: instanced emissive airfield lighting from the layout above. One `UInstancedStaticMeshComponent` per light class (sphere, or a flat cube for
  in-pavement lights) plus a halo component for the important classes, pole shafts, one small sphere per PAPI unit (red/white switched from the camera elevation every 0.2 s), and a pool of
  `NumFloodLights` (8) real `USpotLightComponent`s moved to the poles nearest the camera (`FloodRadiusM` 450 m). Everything is hidden/off by day; `BulbIntensity`, `HaloIntensity`,
  `FloodIntensityCd` are tunable UPROPERTYs. ~14 k instances, ~20 draw calls, 8 real lights.
- `DfAircraftActor.cpp`: light intensities retuned (nav 160 cd, strobe 6000, beacon 2500, landing 450 000; real fixtures are ~40/1000/400/500 000, the small lamps are boosted to read at game
  distances) behind `DF_AIRCRAFT_LIGHT_CANDELAS`. Cabin window rows glow at night via the library (see above).

## 2. How the integrator wires it
1. **Ground crew** (`Core/DfGameMode.cpp`): replace the body of `BuildGroundInstances()` by
   ```cpp
   #include "Dfl/ground_render.h"
   ...
   dfl::GroundRenderOptions Opt; Opt.db = &Db;
   Opt.has_camera = true; Opt.camera = dfl::Vec3{ float(Cam.X * 0.01), float(Cam.Z * 0.01), float(Cam.Y * 0.01) };   // optional; Cam = camera in UE cm
   dfl::build_ground_instances(*Sim, Instances, GetWorld()->GetTimeSeconds(), &Opt);
   ```
   (`Instances` stays `std::vector<dfl::ModelInstance>`; keep the existing `Traffic->SyncInstances(Instances, Cam, Time, Night)`.) The `VehicleKindName` helper becomes unused
   (`dfl::ground_vehicle_kind_name` replaces it). `bRenderGroundVehicles` can still gate the call.
2. **Airfield lights**: spawn once `AirfieldLights = World->SpawnActor<ADfAirfieldLights>()`; after every `Sim->load_airport(...)` call `AirfieldLights->BuildFromAirport(Sim->airport())`;
   every frame `AirfieldLights->SetNightFactor(Sim->night_factor())` (cheap when unchanged). It ticks itself (5 Hz) for the PAPI colours and the spot-light pool using the first player
   controller's view point. Include `Render/DfAirfieldLights.h`.
3. **Textures**: nothing to wire. Call `Traffic->Prewarm({...})` during loading: with textures an airliner now also decodes ~6-18 JPEGs on first use (the first airliner takes
   a few hundred ms; the engine then compiles the textures asynchronously, so surfaces briefly look grey right after first load).
4. **Build.cs**: nothing (`ImageWrapper`, `ProceduralMeshComponent` already listed). The factory uses `Materials/MaterialExpression*.h` and `Engine/Texture2D.h` (Engine module).
5. `Tools/render_setup_materials.py` is no longer needed.

## 3. Risks / untested (read these first when the build fails)
- Material graph API (editor only, `DfMaterialFactory.cpp`): `UMaterial::GetExpressionCollection().AddExpression`, `GetEditorOnlyData()->BaseColor.Connect(...)`, `UMaterialExpression::Material = M`,
  `SetShadingModel(MSM_Unlit)`, `UMaterialExpressionCameraVectorWS/PixelNormalWS/ObjectPositionWS/CameraPositionWS/Distance/Clamp` headers and members. These are the likeliest compile errors; each is
  a one-line fix. If graph compilation fails at runtime the log shows material errors and sections fall back to vertex colours.
- Normal maps: green is flipped in the material (`FlipG`) and tangent handedness comes from `compute_tangents`. If lighting on rubber/steel looks inverted, drop the `FlipG` multiply or
  flip `w` in `ConvertSection` (`DfModelLibrary.cpp`).
- Texture memory: the A320-class fuselage maps are 2048x1024 x3 (source BGRA kept in the transient texture, ~8 MB each); 10 airliner types ~ 250 MB source + compressed GPU copies
  (Rust measured ~229 MB VRAM). Cap in `CreateTextureFromEncoded` if needed.
- Tile textures (alu/steel/rubber/paint) use the GLB UVs (range up to +-11 on an A320); the Rust renderer ignored them for object-space triplanar tiling (`tile_metres`). Scale looks plausible
  but is unverified.
- Packaged builds: runtime `UMaterial` creation is editor-only. Without a pre-made asset set the game falls back to `DfLook::GetModelMaterial()` / vertex colours (no textures), and
  `ADfAirfieldLights` lights would be grey default-material spheres. To ship: save the four materials (model textured/untextured, light bulb, light halo) as assets from the editor and load them
  in `DfMaterialFactory` instead of building them.
- `UInstancedStaticMeshComponent::AddInstances/SetCullDistances`, `USpotLightComponent` setters, `ELightUnits::Candelas` (guard `DF_AIRFIELD_LIGHTS_CANDELAS`).
- Light brightness (candela, emissive HDR values, `FloodIntensityCd`) is untuned against the auto-exposure of the Look package; the three UPROPERTYs on `ADfAirfieldLights` and `LightScale` on aircraft
  are the knobs.
- Jetbridge: docking uses the gate's `base_pos` as the wall point (the Rust authored bridge snaps to the real terminal wall); the bridge heading comes from wall -> aircraft door.

## 4. Not done / deviations
- **Performance (goal 5)**: no code change beyond what already exists (3 LOD tiers; detail parts and clustered far copies). A320-class aircraft are still 200-380 k triangles of
  ProceduralMesh each. Recommended path (not done): convert each GLB once in the editor to a `UStaticMesh` with Nanite enabled (Interchange glTF import or a Python `import_models.py` run
  over `assets/models`), keep the part split for animated nodes as separate static meshes, and apply the same texture/material setup; Nanite makes the clustered LOD copies unnecessary and
  fixes shadow cost. A pure quick win would be dropping interior (`seat_*`, `panel_glow`) sections beyond 300 m, which tier 1 already does for the `detail` slots.
- Airfield lights not ported: guidance signs with lettering, stop bars, REIL strobes and the approach "rabbit" flashers (instances are steady), road lamp lines, city lights, light pools on
  pavement, wet-surface reflections, rotating beacon. Runway edge/centre lights are bidirectional (the Rust code changes colour by viewing end). Flood poles are placed beside gates (no apron polygon data).
- Ground crew not ported: fuelling bond/hose choreography and tubes, loader belt bag animation and handler-to-belt paths, catering lift + cleaner, bus/shuttle interior passengers, gate fleet
  decoration (`gate_stand_ops`), kite flyers, glass becoming see-through near the camera, cargo-loader/stair-truck platform lift (`lift_height_m`) beyond the belt tilt.
- Gear/wheel polish skipped. Aircraft lights remain real point/spot lights (7 per aircraft within `LightRadiusM`), only retuned.
