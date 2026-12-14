# INTEGRATION - gfx-materials (runtime materials, procedural textures, lighting review)

Branch: worktree of `claude/ecstatic-darwin-jjkzxu`. **Nothing here was compiled or run in Unreal** (plain-C++ part is tested: `make -C unreal/Tools/coretests test`, 226 tests green).
Own paths only: `Source/DasFluglotsen/Look/`, `Tools/coretests/tests/test_look_tex.cpp`, this note.

## 1. What was built
| File | Purpose |
|---|---|
| `Look/DfProcTex.h` | Plain C++ (no Unreal). Tileable value-noise / fBm / Worley generators and 9 texture families: Asphalt (aggregate, cracks, oil stains), Concrete, Grass, Dirt, Rock, Roof (gravel/seams), Facade, Water (wave normals), Stars. Each gives an sRGB albedo image + a linear data image (R,G = tangent-space normal x,y, B = roughness, A = height) and the linear mean albedo. 512 px; all 9 families take about 0.8 s single threaded at -O1 (less with `ParallelFor`). 3 tests. |
| `Look/DfMaterialLibrary.h/.cpp` | `UDfMaterialLibrary` (rooted singleton in the transient package, lazy). Creates the textures (`UTexture2D`, wrap, trilinear mips) and builds `UMaterial` node graphs: **Terrain** (grass/dirt/rock/water chosen from the vertex colour + slope from the vertex normal; two-scale detail so tiling is hidden), **Pavement** (aged asphalt with cracks + rubber patches on the darkest pavement, concrete apron with 7.5 m panel joints and per-panel tone, painted-metal jet bridges), **Markings** (worn paint), **Road**, **Buildings** (wall/roof by normal; window grid, frames, glass, lit windows at night via `NightFactor`/`LitFraction`, grid fades out beyond 300 m), **Glass**, **Water**, **Model** (glTF vehicles/aircraft) and **Stars**. |
| `Look/DfLookMaterials.*` | `DfLook::AirportSectionMaterial(section, fallback)` (same signature) now returns the runtime material. New: `DfLook::GetModelMaterial()`, `GetGlassMaterial()`, `GetWaterMaterial()`. Script assets (`/Game/Look/MI_*`) are only used with console variable `df.Look.PreferScriptAssets 1` or if runtime generation failed. |
| `Look/DfLookComponent.*` | Pushes night / wetness / snow / lit-window fraction to the material library every 0.1 s; star dome uses the runtime star material when `M_DfStars` does not exist; exposure and fog fixes (section 5); logs + on-screen one-line summary of what was applied. |

## 2. How to wire it
Everything that is in `Look/` is already wired (the airport actor already calls `DfLook::AirportSectionMaterial`). **Build.cs: no new module.** (`Engine` has `UMaterialExpression*`; `ParallelFor` is `Core`; no `MaterialEditor`, no `AssetRegistry`.)

Edits in files I do not own (all small, none is required to see the new look except 2a):
- **2a. `Private/World/DfAirportActor.cpp` (lead)**: in the section loop replace
  `if (Mat) { Mesh->SetMaterial(i, DfLook::AirportSectionMaterial(i, Mat)); }` by
  `Mesh->SetMaterial(i, DfLook::AirportSectionMaterial(i, Mat));` (the library works even when `Mat` is null; `SetMaterial(i, nullptr)` is harmless). The "No vertex-colour material found" warning there can go.
- **2b. `Render/DfModelLibrary.cpp` `EnsureBaseMaterial()` (render)**: before the candidate list add
  ```cpp
  #include "Look/DfLookMaterials.h"
  if (UMaterialInterface* Generated = DfLook::GetModelMaterial()) { BaseMaterial = Generated; bParamMaterial = true; return; }
  ```
  The model material has exactly the parameters Render sets: `Roughness` (default 0.6), `Metallic` (0), `Emissive` (0; multiplies the vertex colour into EmissiveColor). Base colour = vertex colour (linear).
- **2c. Mesh builder (gfx-world)**: UV contract below. The materials do *not* depend on it (default `UseUV = 0`: coordinates are derived from the world position and the vertex normal, which gives the same result), so mismatching UVs cannot break the look. When the builder emits the contract UVs you can set `UseUV = 1` on the instances (`DfMaterialLibrary.cpp`, `MakeInstance`) to use them.
- **2d. ini (optional)**: `r.DefaultFeature.AutoExposure.ExtendDefaultLuminanceRange=True` is already set and is required: the exposure min/max below are EV100 values.

### UV contract (shared with gfx-world)
Ground / pavement / markings / roads: `UV = world position in metres` (U = East = UE +X, V = South = UE +Y). Building walls: U = metres along the wall, V = metres of height. Roofs: world metres (U East, V South). Every tile size is a scalar parameter (metres per texture repeat): `GrassTile 6`, `DirtTile 5`, `RockTile 8`, `AsphaltTile 6`, `ConcreteTile 6`, `PanelMetres 7.5`, `FacadeTile 8`, `RoofTile 8`, `BayMetres 3.0`, `FloorMetres 3.6`.
Other parameters: `NormalStrength`, `DetailAmount`, `RockColor`, `WaterRoughness`, `WindowWidth`, `WindowHeight`, `EmissiveStrength` (4), `UseUV`; environment (set automatically): `NightFactor`, `Wetness`, `SnowCover`, `LitFraction`.

### Vertex-colour semantics the materials assume (from `DfAirportActor.cpp`, linear colours)
Terrain: blue > green = water; red > green = farmland (dirt); low saturation and bright = built-up (rock/gravel detail); steep slope = rock. Pavement: luminance < 0.10 asphalt (runway < 0.045 gets rubber patches), 0.10..0.30 concrete, > 0.30 painted metal (jet bridge). Buildings: bluish wall = terminal (big glass fronts). If you add new kinds, change the ramps in `BuildTerrain`/`BuildPavement`.

## 3. Lighting / sky review (`DfLookComponent`)
Checked against UE 5.9: 10 lux sun is the engine's default atmosphere sun, `ExtendDefaultLuminanceRange=True` is set, so `ExposureMin/MaxEV = -6/14` (EV100) is valid and covers sunlit ground (about EV 4) down to the night. FogDensity conversion (x10 per-metre) is right. Fixes: (1) `DayExposureBiasEV = 0.5` added (landscape albedos are 0.03-0.15 so histogram metering at bias 0 reads slightly dark/flat); night keeps -2 EV; (2) `MinFogDensity = 0.004` floors the clear-day fog (Rust value 1.8e-4 is practically no haze, distance would not read); (3) the missing `MPC_DfLook` is no longer a warning because weather now drives the runtime materials directly; (4) summary line (log + on-screen cyan text, 8 s) with hour/weather/sun/moon/sky/fog/exposure/materials status. Not changed: the moon still shares the atmosphere-sun slot with the sun (brightest wins), which makes the night sky a dim blue; the additive star dome sits on top of it.

## 4. Risks (all unverified; first thing to check in the Output Log, filter `LogDfl`)
Compile (cheap to cut):
- `DfMaterialLibrary.cpp`: `UTexture::Source.Init(...)` + `PostEditChange()` (editor texture path). If `Source` is no longer public, set `#define DF_LOOK_TEX_SOURCE 0` at the top (textures then come from `UTexture2D::CreateTransient`, one mip level, a little shimmer in the distance).
- Editor-only material API: `UMaterial::GetExpressionCollection().AddExpression`, `UMaterialExpression::Material`, `UMaterial::GetExpressionInputForProperty`, `FExpressionInput::Connect`, `UMaterial::bTangentSpaceNormal`, `TwoSided`, `SetShadingModel`, `PreEditChange(FProperty*)/PostEditChange`. Expression member names used: `A/B` (Add, Subtract, Multiply, Divide, Min, Max, DotProduct, AppendVector), `Alpha`, `Input`, `VectorInput`, `Coordinates`, `SamplerType`, `Period`, `R/G/B/A` of ComponentMask, `Constant`, `DefaultValue`, `ParameterName`.
- `ParallelFor(int32, lambda)` from `Async/ParallelFor.h`.
Runtime / visual:
- **Shader compile time**: 9 new materials compile on first run (cold DDC: tens of seconds, the world is grey/checker until done). Texture compression also runs in the background the first time.
- Texture sampler types: albedo `TC_Default`+sRGB sampled as Color, data `TC_Masks` sampled as Masks; a mismatch shows as a red "sampler type" compile error in the material (Output Log).
- LWC: `WorldPosition` (LWC type) feeds Dot/Frac/Floor/Divide nodes; if the compiler rejects one, wrap the world position by subtracting a constant or report the error text.
- Materials use world-space normals (`bTangentSpaceNormal = false`) because `ProceduralMeshComponent` carries no tangents. If the property is renamed, walls would shade wrong.
- Substrate (if enabled in 5.9): legacy pins are auto-converted; check roughness/metal on aircraft.
- Procedural meshes are not in the Lumen scene (no cards): terrain/buildings get GI but do not bounce light; known limit from the look package.
- Window grid on far buildings fades out (300 m..1 km) to a dim average glow at night, so there is no moire; unlit/lit pattern is a per-window hash.
- Cooked/packaged builds have no `UMaterialExpression` authoring: `AirportSectionMaterial` logs one error and returns the fallback (or the Python-script assets). See "not done".

## 5. Eyeball checklist
1. Output Log: `DfLook runtime materials: OK (18 textures ... ms, 9 material graphs / N nodes ...)`, no red material compile errors.
2. Ground: grass with visible clumps and dry patches, dirt for farmland, grey gravel for built-up, rock on steep slopes, dark blue rippling water; no obvious tiling when looking down a runway.
3. Runway: dark asphalt with cracks and slightly darker patches; apron paler with joints every 7.5 m; white markings slightly worn.
4. Buildings: window grid and frames, glass fronts on the terminal; at hour 22 warm/cool lit windows, none by day.
5. Weather: Rain makes ground darker and glossy, Snow whitens roofs/ground.
6. `df.Look.PreferScriptAssets 1` before BeginPlay switches to the Python assets if they exist.

## 6. Not done
- Saving the generated textures/materials as `/Game/Generated` assets for cooked builds (needs `AssetRegistry` + `UPackage` save code; would also have to duplicate the textures with the materials). Until then a packaged game falls back to vertex-colour materials.
- Single-layer-water shading model (needs a project setting); the water material is opaque with scrolling normals and strong specular.
- Rain/snow streak materials (`MI_DfRain_*`, `MI_DfSnow_*`) and CCTV post material still come only from the Python script.
- No AO/curvature, decals, puddle masks, runway touchdown marks; faces of buildings have no per-building variation beyond vertex colour.
- Aircraft livery textures (GLB images are not decoded by Render).
