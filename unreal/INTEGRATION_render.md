# Integration note: render package

Branch `worktree-agent-ab7d953afc5e924bb` (based on `claude/ecstatic-darwin-jjkzxu`). Tests: `make -C unreal/Tools/coretests test` -> 31 tests, 0 failed
(parses all 102 GLBs, 2 769 522 triangles). Nothing Unreal-side could be compiled here.

## 1. What was built

Plain C++ (`Source/DasFluglotsen/Dfl/`, tested):
- `glb.h/.cpp` - GLB container + JSON + BIN reader: node tree (TRS/matrix -> world), meshes (pos/normal/uv/optional COLOR_0/indices, any component type),
  materials (base factor, roughness, metallic, emissive, **names**, texture refs), images (raw JPEG/PNG bytes, optional), world bounds. No node transforms occur in the
  assets (test asserts identity, as the Rust loader ignores them).
- `glb_anim.h/.cpp` - node-name decoder (`g:<ch>,k,px,py,pz,ax,ay,az` joined by `+`), `AircraftPose` / `pose_for_aircraft` (port of `Pose::for_aircraft`),
  `aircraft_part_matrix` (gear angle `k*(1-gear)`, stowed gear < 0.02 and closed gear doors hidden), `joint_chain_matrix` (13-joint figure rig), `Rig` (stand/walk/crouch/sit/reach
  from crew.rs), `ModelMetaTable` (models.json), aircraft light points + `aircraft_light_state` (nav / double-flash strobe / beacon / landing, from airlights.rs),
  `aircraft_placement` (pivot about the fuselage axis), livery roles (`livery_body|tail|trim`, `car_paint`, `vest`, `helm`, `suitcase_a`), `ModelInstance`
  (generic vehicle/person/prop instance), `ground_vehicle_model`, `CrewLook`s, `plan_jetbridge` (push_dock_bridge authored-model branch), Rust->Unreal frame helpers
  (`quat_to_unreal`, `to_unreal_transform`).
- `glb_model.h/.cpp` - `build_render_model`: GLB -> sections in the Unreal frame (cm, UE axes, **winding flipped** because the y/z swap mirrors; verified against the
  `DfMesh::FSection::Tri` rule in a test), colours baked from material factors, glass lift, `|gear` flag, detail slots, role sections, look buckets (roughness/metal/emissive),
  port of the Rust clustered LOD (`cluster_decimate`, A320 212 k tris -> 21 k far tier) and distance tiers (320 m / 520 m).
- Tests: `tests/test_glb.cpp`, `test_glb_anim.cpp`, `test_glb_model.cpp`, `test_glb_helpers.h`.

Unreal glue (`Source/DasFluglotsen/Render/`, UNCOMPILED):
- `DfModelLibrary.h/.cpp` `UDfModelLibrary` - loads `Content/Raw/models/<name>.glb` (+ `models.json`) with `FFileHelper`, caches `FDfModelAsset`, hands out materials.
- `DfModelComponent.h/.cpp` `UDfModelComponent` - one `UProceduralMeshComponent` per animated GLB node + one for all static parts; `SetModel`, `SetRoleColors`, `ApplyPose`, `SetLodTier`.
- `DfAircraftActor.h/.cpp` `ADfAircraftActor` - transform from `dfl::Aircraft`, livery, pose, LOD, 5 point lights (nav L/R, tail, beacon top/belly; strobes reuse nav/tail) + 2 landing spot lights.
- `DfVehicleActor.h/.cpp` `ADfVehicleActor` - any `dfl::ModelInstance` (vehicles, workers/passengers with joint rig, jetbridge parts, props) + flashing amber roof beacon.
- `DfTrafficRenderer.h/.cpp` `UDfTrafficRenderer` - actor component; spawn/update/release by aircraft id and by (model,id); pooled per model; mark-and-sweep, no steady-state allocation.
- `Tools/render_setup_materials.py` - creates `/Game/Materials/M_DfModel` (vertex colour + scalar params Roughness/Metallic/Emissive). Untested editor script.

## 2. How the integrator wires it
- `DasFluglotsen.Build.cs`: nothing new (ProceduralMeshComponent already listed; `Render/` is under the module dir, include as `Render/DfTrafficRenderer.h`).
- In the game mode (or any actor): `Traffic = CreateDefaultSubobject<UDfTrafficRenderer>(TEXT("Traffic"))` (or `NewObject` + `RegisterComponent`). Optionally `Traffic->Prewarm({"A320","B737","B777","B787","A350","A380","B747F","MD11F","E190","C172","tug","worker"})` in the loading phase (an airliner converts in tens of ms).
- Every frame after `sim.tick`: `Traffic->SyncAircraft(sim.aircraft(), &db, TimeSeconds, CameraLocationUE, Night01);` where `db` is the `dfl::Database*` (needed for `AircraftTypeDef::model/length/wingspan`), `CameraLocationUE` = player camera in cm, `Night01` 0..1 (0 day, 1 night; derive from the sun elevation / clock).
- Ground vehicles / people / jetbridges: the ground package fills a `std::vector<dfl::ModelInstance>` (see `Dfl/glb_anim.h`): `model` = `dfl::ground_vehicle_model("PushbackTug")` etc., `pos` (Rust frame, ground level), `heading_deg`, `id` (unique per model), `beacon`; people: `apply_look(inst, dfl::kLookRamp)` + `Rig::walk/stand` -> `inst.joints`, `inst.dy`; jetbridges: `dfl::plan_jetbridge(wall, door, dfl::aircraft_diameter(len), id_base, out)` (wall point from the terminal data, door from `dfl::aircraft_door_position`). Then `Traffic->SyncInstances(instances, CameraLocationUE, TimeSeconds, Night01);`.
- Airport change: `Traffic->ReleaseAll()`.
- Run `Tools/sync_assets` (models + models.json must be in `Content/Raw/models`) and once `Tools/render_setup_materials.py` in the editor. Without M_DfModel everything still renders with `M_DfVertexColor` (flat roughness, no lamp glow).
- Light brightness is guesswork: tune `ADfAircraftActor` candela constants / `UDfTrafficRenderer::AircraftLightScale` against the project's exposure.

## 3. Untested / at risk
- All `Render/*.cpp/.h` unverified by a compiler: engine API usage is basic (`CreateMeshSection` with the same signature as `DfAirportActor`, `NewObject`+`RegisterComponent`+`AttachToComponent`, `UPointLightComponent`/`USpotLightComponent` setters, `UMaterialInstanceDynamic`). Most likely trouble spots: `L->IntensityUnits = ELightUnits::Candelas`, `SetCastShadows`, `Equals` on `FTransform`, `TObjectPtr` with forward-declared types in headers.
- Winding/handedness is verified only against the `DfMesh` rule; if models look inside-out in the editor, flip the index order in `append_prim` (`glb_model.cpp`) - the material is two-sided so they would still show.
- Performance: aircraft are ~200-380 k triangles each as ProceduralMeshComponent geometry (no Nanite, no instancing); far tier (>520 m) uses ~10 % clustered copies, mid tier drops detail slots. Many close airliners will be heavy; an alternative is converting to `UStaticMesh` (Nanite) in editor (`Tools/import_models.py`) - not done. Livery recolour on a pooled aircraft rebuilds only the livery sections.
- `plan_jetbridge` deviates from Rust on purpose: the column origin is its top (GLB y in [-4.25,0]); the Rust code adds `cy` on top of `cab_c.y` (= cy), which looks like a bug.
- Lights: point/spot light counts ~7 per aircraft within `LightRadiusM` (3 km); no shadows.

## 4. Not done from FEATURES.md
- F-GFX-06 embedded PBR textures (JPEG fuselage panel/window maps, tiling paint/rubber/steel, normal maps, livery pattern layers): not decoded/applied - only material base-colour factors, roughness, metallic and lamp emissive. Texture names are kept in `RenderSection::base_tex/mr_tex/normal_tex`; next step is `IImageWrapper` -> `UTexture2D` + a material with texture params.
- F-GFX-07 night airfield lighting (runway/approach/PAPI/taxi lights from KSFO data, city lights, ground light pools, flare halos): not done.
- F-GROUND-01/03 choreography (fuelling, baggage cycle, chocks, marshalling...) is the sim/ground package's data; only the visual rig helpers (`Rig`) and instance rendering are here. Glass becoming see-through near the camera and interior passengers (`crew.rs`) are not ported. People in `interior`/terminal scenes are not rendered.
- Ground contact shadows / aircraft wheel steering (`steer` joint is decoded; no producer) and the `loader_belt` tilt are left to the caller (`ModelInstance.pitch_deg`).
- F-GROUND-02 jetbridge sim extension/retraction (animation of `extension`) is not mapped; `plan_jetbridge` plans the fully docked bridge only.
