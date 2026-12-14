# Look package (graphics / "hyper-realism")

Nothing here was ever compiled or run (no Unreal in the authoring environment). Read `unreal/INTEGRATION_look.md` first.

## What is where
| Path | What |
|---|---|
| `Look/DfLookMath.h` | Plain C++: F-WORLD-04 sun/ambient, weather tables, fog/cloud slabs, grade, quality tables. Tested (`make -C unreal/Tools/coretests test`). |
| `Look/DfLookComponent.*`, `DfLookActor.*` | Post-process volume, quality profiles, time-of-day + weather driving, stars, rain/snow cylinders, lightning. |
| `Look/DfLookMaterials.*` | `DfLook::AirportSectionMaterial`, `DfLook::ApplyCctvFilter`. |
| `Look/DfMaterialLibrary.*`, `DfProcTex.h` | **Default materials**: textures + material graphs generated at runtime in C++ (see `unreal/INTEGRATION_gfx_materials.md`). No script needed. |
| `Tools/look_materials.py` | Editor script: textures, `MPC_DfLook`, all materials/instances under `/Game/Look`. |
| `Content/Look/hlsl/*.hlsl` | The actual shading code (Custom-node bodies). Edit + re-run the script to change a material. |
| `Content/Look/look_tuning.json` | Runtime overrides without recompiling. |

## Tuning (in order of how much it matters)
1. **Brightness/exposure**: `ClearSunLux` (default 10 = the env actor), `NightExposureEV`, `ExposureMinEV/MaxEV`, `BloomIntensity` on the `DfLookComponent` (select the Look actor in the level, Details panel).
2. **Quality**: `Quality` property (Low/Medium/High/Ultra) or `SetQuality()`. Built-in table: `DfLookMath.h` (`quality_cvars`, `quality_look`). Add your own overrides in `look_tuning.json`:
   ```json
   { "look": { "ClearSunLux": 12.0, "bEnableStars": false },
     "cvars": { "all": { "r.Lumen.Reflections.Allow": 1 }, "Ultra": { "r.ScreenPercentage": 100 } } }
   ```
   `look` keys are float/bool property names of `UDfLookComponent`; unknown names are logged.
3. **Materials**: select e.g. `MI_DfTerrain` in `/Game/Look`, edit the scalar parameters (`TexAmt`, `NormalStrength`, `GrassTile`, `VCGamma`, ...). Weather values (wetness, snow, night windows) come from `MPC_DfLook`, written by the component.
4. **Console while playing**: `r.ScreenPercentage 100`, `r.Lumen.Reflections.Allow 0`, `stat gpu`, `profilegpu` find the expensive part.

## Weather
`SetWeather(EDfLookWeather)` / `SetWeatherIndex(int)` (cast of `dfl::WeatherType`). Fog, clouds (layer height only), sun/sky light, wetness, snow cover and rain/snow streaks blend over `TransitionSeconds`. `SetShelter(1)` hides precipitation inside the cab. Thunder: bind `OnLightning`.
