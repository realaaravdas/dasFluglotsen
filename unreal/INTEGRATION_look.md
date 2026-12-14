# INTEGRATION - look package

Branch: `worktree-agent-a1d883ea28624b305` (based on `claude/ecstatic-darwin-jjkzxu`). **Nothing was compiled or run.**
Own paths only: `Source/DasFluglotsen/Look/`, `Tools/look_materials.py`, `Content/Look/`, `Tools/coretests/tests/test_look_math.cpp`.

## 1. What was built
| File | Purpose |
|---|---|
| `Look/DfLookMath.h` | Plain C++ (no Unreal): F-WORLD-04 lighting (`compute_lighting`, golden values from FEATURES.md acceptance), weather multipliers, fog table, cloud slab table, F-GFX-04 grade, quality cvar tables, lightning envelope. 11 tests, green. |
| `Look/DfLookComponent.h/.cpp` | `UDfLookComponent`: spawns an unbound `APostProcessVolume` (Lumen, bloom, vignette, AO, motion blur, histogram auto-exposure + range, local exposure, filmic curve, grade by time/weather); applies quality profiles (`sg.*` + `r.*` cvars via `IConsoleManager`, `SetByCode`); drives sun/moon/sky-light/height-fog/volumetric-cloud values found on `ADfEnvironmentActor` by component class; night star dome; rain/snow streak cylinders; lightning; writes `MPC_DfLook`. |
| `Look/DfLookActor.h/.cpp` | `ADfLookActor` = scene root + `UDfLookComponent`. |
| `Look/DfLookMaterials.h/.cpp` | `DfLook::AirportSectionMaterial(section, fallback)`, `DfLook::ApplyCctvFilter(capture, seed, indoor, night, signal)`. |
| `Tools/look_materials.py` | Imports `Content/Raw/textures` L0/L1/L2/L9 (+globe), creates `MPC_DfLook`, `M_DfGround`, `M_DfBuilding`, `M_DfWater`, `M_DfGlass`, `M_DfAircraftPaint`, `M_DfStars`, `M_DfRain`, `M_DfSnow`, `PP_DfCctv` and `MI_*` instances in `/Game/Look`. Per-asset try/except, idempotent. |
| `Content/Look/hlsl/*.hlsl` | Shading code; header `// @in` lines define node inputs. `look_tuning.json` = runtime overrides. |

## 2. Wiring (integrator)
1. **No Build.cs change** (Json, Engine already present). Add to `DefaultGame.ini`: `+DirectoriesToAlwaysStageAsNonUFS=(Path="Look")` (only if the tuning json must work in packaged builds).
2. **GameMode `StartPlay`**, after the environment actor is spawned: `if (TActorIterator<ADfLookActor>(World)) {} else World->SpawnActor<ADfLookActor>();` (`#include "Look/DfLookActor.h"`). The component finds the env actor itself and follows `TimeOfDayHours`; set `Look->Look->Hour/Weather` or call `SetWeatherIndex(static_cast<int>(sim.weather()), true)` whenever the sim weather changes (and `SetLatitude`, `SetPowerOutage`, `SetShelter(0..1)`, `SetWind`).
3. **DfAirportActor** (`BuildAll`, the section push loop): replace `if (Mat) Mesh->SetMaterial(i, Mat);` by
   `Mesh->SetMaterial(i, DfLook::AirportSectionMaterial(i, Mat));` (`#include "Look/DfLookMaterials.h"`). Sections: 0 terrain, 1 pavement, 2 markings, 3 roads, 4 buildings.
4. **CCTV**: on the `USceneCaptureComponent2D` of a camera feed: `UMaterialInstanceDynamic* M = DfLook::ApplyCctvFilter(Capture, Seed, bIndoor, NightFactor, bSignal);` and later `DfLook::UpdateCctvFilter(...)`.
5. **Config suggestions** (`DefaultEngine.ini [/Script/Engine.RendererSettings]`): `r.SupportSkyAtmosphereAffectsHeightFog=True`, `r.VolumetricFog=True`, `r.Lumen.TraceMeshSDFs=0` only if Lumen is slow. Single Layer Water shading model must be enabled for the preferred `M_DfWater` (Project Settings > Rendering > "Single Layer Water"); otherwise the script builds the translucent fallback.
6. Models (aircraft): create instances of `M_DfAircraftPaint`, override `TexBase` with the GLB's embedded base-colour texture and `PaintTint` with the livery colour.
7. Run `Tools > Execute Python Script > Tools/look_materials.py` once (after `sync_assets` so `Content/Raw/textures` exists), then read the Output Log (filter `DfLook`, then `error`).

## 3. Risks (everything unverified)
Compile risks, all isolated and cheap to cut:
- `DfLookComponent.cpp` top: `DF_LOOK_PP_EXPOSURE_RANGE`, `DF_LOOK_PP_LOCAL_EXPOSURE`, `DF_LOOK_PP_LUMEN_EXTRA`, `DF_LOOK_PP_FILM_GRAIN` (default 0), `DF_LOOK_FOG_LUMINANCE`: if a `FPostProcessSettings` / fog member is unknown in 5.9, set the macro to 0 (or delete the lines).
- Engine calls I am least sure about: `UExponentialHeightFogComponent::SetVolumetricFog`, `UVolumetricCloudComponent::SetLayerBottomAltitude/SetLayerHeight`, `FWeightedBlendable` fields, `S.ColorSaturation = FVector4(...)` (type may be double), `Settings.LumenSceneDetail/LumenSceneViewDistance`, `AutoExposureMin/MaxBrightness`.
Runtime/visual risks:
- **HLSL never compiled** (Custom nodes with `#define` macros and `Texture2DSample`). A typo makes that material fail in the Output Log; ground/building then render with the default/fallback vertex-colour material. Python's connect names (`UVs`/`Coordinates`, additional outputs, `MP_CUSTOM_DATA0`, `MaterialExpressionSingleLayerWaterMaterialOutput`, `MaterialParameterCollection` struct fields) are guesses with fallbacks; each failure is logged by the script.
- **ProceduralMeshComponent is not in the Lumen scene** (no mesh cards): terrain/buildings receive Lumen GI but do not bounce light or appear in Lumen reflections; convert to static/dynamic mesh for full quality.
- PMC has no tangents: normal maps use a fixed X tangent (fine on flat ground; walls get no normal map).
- Vertex colours are assumed linear (as `DfAirportActor` writes them); if the ground is too bright/dark set `VCGamma` 2.2 on the instances.
- Light units: absolute exposure depends on `r.DefaultFeature.AutoExposure.ExtendDefaultLuminanceRange=True`; sun/moon lux, `ExposureMin/MaxEV`, `NightExposureEV`, star/moon nits are guesses to tune.
- UE `FogDensity` conversion (Rust density per metre x10) assumes UE divides by 1000 internally; use `FogDensityScale`.
- Moon is a second directional light that shares atmosphere slot 0 (brightest wins). If the sky looks wrong at night set `bEnableMoon=false`.
- Substrate: if enabled in 5.9, legacy pin hookups auto-convert; check clear-coat on aircraft.
- Rain/snow cylinders and the star dome are translucent static meshes; stars show through clouds (faded by `Overcast`), rain passes through cab glass unless `SetShelter(1)`.

## 4. Eyeball checklist (in this order)
1. Output Log after the script: any `[DfLook] ... FAILED`, any HLSL `error`.
2. Press Play: ground is not black/white; runway dark with cracks at 5 m; apron concrete joints; grass has texture; bay is dark blue with ripples.
3. Sun position/golden hour at hour 17.25; exposure sane (not blown or black); `r.ExposureCompensation`/`ClearSunLux` first.
4. Hour 22: stars, moon, lit windows (`BuildingLit`), exposure not equal to day.
5. `SetWeather` Rain: fog thicker, ground darker and glossy, streak layers around camera, none with `SetShelter(1)`. Snow: white roofs/grass. Thunderstorm: flashes every 4-14 s.
6. Quality Low..Ultra: `stat fps`; missing-cvar warnings in the log are harmless.
7. CCTV: scene capture shows green tint, scanlines, vignette.
8. `stat gpu`: ground/building materials under ~1.5 ms each at 1440p.

## 5. Not done
- `M_DfClouds` (custom volumetric cloud material for weather coverage): the engine default cloud material is kept; weather only changes slab height/thickness and fog. Cloud shadows on ground, glass interior mapping at far distance, aurora tuning, LODs, snow on vegetation, runway rubber/touchdown marks, night airfield lights (F-GFX-07, not in scope), lens flare/DOF/motion-blur beyond the basic PP values, globe renderer (textures are only imported to `/Game/Look/Globe`).
