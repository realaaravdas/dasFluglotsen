# dasFluglotsen — Project Roadmap & Living Spec

> **"dasFluglotsen"** (*"the ATC"* in German) — A serverless, first-person 3D **WebGPU** Air Traffic Controller simulation & career game built in **Rust + WebAssembly**, styled with an authentic **Apple macOS X Yosemite (10.10) Aqua / Skeuomorphic** UI, targeting **Cloudflare Pages** static hosting (and designed for a future native desktop port).

---

## Current Status
- **Active Phase**: Native Desktop Ultra GPU Edition (Primary) + Apple Showcase & Short WebGPU Demo
- **Development Policy (Desktop-First + Web Demo Sync)**:
  - **Primary Target**: All upcoming gameplay, graphics, and engine work focuses on the **Native Desktop Distribution** (`das_fluglotsen_desktop`) to harness full DX12 / Vulkan / Metal GPU power.
  - **Website Showcase & Short Demo**: `web/` (deployed to Cloudflare Pages `dist/`) serves as an **Apple-inspired product showcase** displaying the game and Desktop Edition alongside a **short 3-airport WebGPU Demo** (`KSFO`, `VHHX`, `ESUP`, 3-movement demo shift).
  - **Sync Rule**: Whenever a major visual, simulation, or audio feature changes on Desktop, reflect the core change in the WebGPU Demo as well and verify both `.\build_desktop.ps1` and `.\build.ps1`.
- **Desktop Distribution (`das_fluglotsen_desktop`)**: Native **DX12 / Vulkan / Metal** (`wgpu` + `winit` + `egui` Yosemite UI), **4× MSAA**, **4096×4096 PCF shadows**, **16× anisotropic filtering**, **65,536-instance** capacity, unlocked native GPU limits, local disk saves (`%APPDATA%\dasFluglotsen\save.dfl`) — built via `.\build_desktop.ps1` → `dist-desktop/`
- **Browser WebGPU Demo**: Serverless Rust (`wasm32-unknown-unknown`) + `wgpu` (WebGPU primary / WebGL2 fallback, 2048×2048 shadows, 24,576 instances) + Apple Showcase & Yosemite Aqua UI — built via `./build.sh` or `.\build.ps1` → `dist/` (Cloudflare Pages)
- **Atmosphere & Terrain Pass (latest)**: Analytic Rayleigh/Mie sky shared by sky, ambient, reflections and aerial perspective; altitude-plane cumulus + cirrus with cloud shadows on the ground; procedural farmland/hedgerow/forest/desert land cover; weathered pavement (cracks, patches, oil, runway rubber); patchy rain puddles; post stack with 3-radius bloom, sun god-rays/glare, chromatic aberration, grain and time-of-day exposure. Dev capture: `DFL_CAPTURE=out.ppm DFL_NOUI=1 das_fluglotsen_desktop --shoot 8` (also `DFL_HOUR`, `DFL_ICAO`, `DFL_WEATHER`, `DFL_YAW`, `DFL_PITCH`, `DFL_LANDING`).
- **Visual Style**: AAA PBR-lite + *The Long Dark*–inspired painterly 10-layer procedural textures, soft sun shadows, bump perturbation, GGX specular, FBM clouds, and Apple macOS X Yosemite + Aqua UI

---

## Architecture Overview
- `src/data/` — 28 real-world airports (layouts, exact runway numbers & headings, named taxiways, terminals, towers, surroundings, iconic features) & 60+ real passenger/cargo airlines with callsigns and liveries.
- `src/state/` — Serializable `GameState`, Base64 Save Code (`DFL1:...`), 7-chapter Story Mode with finale & ending, Freeform Mode, upgrades, paced/interruptible captions (`Captions`), and pure-Rust procedural non-LLM `ChatEngine` with aviation realism (ATIS phonetic letters, altimeter, squawks).
- `src/sim/` — Aircraft lifecycle & A* taxiway pathfinding, animated ground ops & people, 24h daylight/weather/environment cycles, disasters, first-person tower cab interactions, animated colleagues, and cutscenes.
- `src/render/` — `wgpu` WebGPU renderer with WGSL procedural atmospheric sky (daylight, stars, clouds, aurora), PBR-lite lit instanced 3D world/interior meshes, night lighting, and weather/fire/spray particles.
- `web/` — macOS X Yosemite Aqua UI (Landing Page, Save/Load, Mode & Airport Selector, HUD, Captions bar, Interactive ATC Computer desktop with STARS Radar, Flight Strips, ATIS/Runway Control, Upgrades/Transfer, and Comms Log).

---

## Reorganized Original Prompt (Reference for Future Agents)

### 1. Core Platform & Tech Stack
- **Language**: Rust (chosen for `wgpu` WebGPU + WASM performance, memory safety, and clean future desktop target).
- **Architecture**: Fully serverless static web app using **WebGPU** (with WebGL2 fallback for browser compatibility). Desktop target may be added later.
- **Deployment**: Static build output for **Cloudflare Pages** (not GitHub Pages). Include a **favicon**.
- **Audio & Captions**: No audio synthesis required yet (custom audio engine will be built later); implement full **subtitles/captions** for all radio, colleague, ground crew, environment, and emergency callouts.

### 2. Game Modes, Progression & Save System
- **Landing Page**: Opens first — choose Load Save, Freeform Mode, or Story Mode; choose airport by difficulty/region.
- **Story Mode**: Structured career progression across escalating airports, weather, and disasters, culminating in a complete **Story Ending** (promotion ceremony, career summary, finale cutscene).
- **Freeform Mode**: Open sandbox with airport unlocking/upgrades, custom weather/time/disaster triggers, and global transfers.
- **Save System**: Persist game data in browser cache (`localStorage`) AND export/import via an arbitrary-length **Save Code** (desktop file save later).
- **Upgrades & Transfers**: Upgrade airport systems/crew and transfer between airports across US, UK, Sweden, Switzerland, Germany, India, and China/HK.

### 3. Visual Style & UI (macOS X Yosemite Aqua)
- **UI Aesthetic**: Closely mirror **Apple macOS X Yosemite (10.10)** Aqua / Skeuomorphic design — frosted translucent panels, brushed titlebars, traffic-light window controls, glossy Aqua buttons, animated Dock, smooth animations between buttons/windows.
- **3D Graphics**: First-person perspective inside the control tower with semi-realistic graphics (FSX-grade or better), all procedural/custom-built, smooth 60fps performance.

### 4. First-Person Control Tower & Full Interactivity
- **Everything Interactible**: Elevator, Coffee Machine (brews & boosts alertness), Office Chair (sit/spin), full interactive **ATC Computer** (radar, flight strips, clearances, ATIS, transfers, saves), Binoculars, Light Gun (for radio-out aircraft), Window Blinds/Dimmer, Emergency Alarm, Desk Plant, Paper Airplane, Wall Clock, Donut Box, Sticky Notes, and **Shuttle Call** for multi-tower airports.
- **Colleagues**: Animated ATC colleagues working at consoles in the cab, moving and calling out traffic/alerts via captions.
- **Cutscenes**:
  - First-time entering the control tower (elevator ride + cab entrance + colleague intro).
  - Multi-tower shuttle transfer (animated cutscene riding across the airfield between towers).
  - Story mode ending cutscene.

### 5. Living World, Cycles & Disasters
- **Time & Shifts**: Shift timers (Morning/Afternoon/Night) and continuous 24h daylight cycle (sunrise, noon, sunset, starry night, automatic airport/city lighting).
- **Weather & Disasters**: Dynamic weather cycles (clear, clouds, rain, fog, snow, thunderstorm, wind shear) + emergencies/disasters (engine fire, gear issue, medical, radio blackout, tower power outage, runway FOD/dropped bag, microburst).
- **Living Ground Ops & People**:
  - Pushback tugs pushing aircraft out of gates/stalls.
  - Jetbridges extending/retracting at terminal gates.
  - Stair trucks + passenger buses + walking passenger figures at remote stands.
  - Baggage cart trains that occasionally **drop a suitcase**, stop, have a worker walk back to pick it up, and resume.
  - Fuel trucks, Sky Cargo hi-loaders, Lavatory (toilet) trucks, De-icing trucks (in snow/ice), ARFF fire trucks & ambulances.
- **Living Surroundings**: Highways with moving traffic, harbor boats, city skylines, Maglev train (Shanghai), active apartment buildings (Kai Tak), park joggers/kites (Berlin Tempelhof).

### 6. Accurate Airports & Real Airlines
- **Airports** (accurate terminal buildings, runway counts/orientations/numbering, named taxiways, tower locations, surroundings, and famous quirks):
  - **US**: `KSFO` (simultaneous parallel landings), `KLAX` (Theme Building & dual pairs), `KDEN` (peaked tent terminal), `KATL` (5 parallel runways & multi-tower shuttle), `KJFK` (TWA wing & complex bays), `KIAD` (Saarinen terminal & mobile-lounge gates), `KDTW` (McNamara tunnel concourse), `KORD` (complex intersecting runways & multi-tower), plus `KSEA`, `KLAS`, `KSAN`.
  - **UK (4 London airports)**: `EGLL` (Heathrow), `EGKK` (Gatwick), `EGSS` (Stansted), `EGLC` (London City steep approach & Canary Wharf).
  - **Sweden**: `ESSA` (Stockholm Arlanda), `ESUP` (Pajala — Arctic aurora).
  - **Switzerland**: `LSZH` (Zurich), `LSGG` (Geneva — Alps & winter ops).
  - **Germany**: `EDDF` (Frankfurt), `EDDM` (Munich), `EDDI` (Berlin Tempelhof — abandoned joke airport with park joggers & kites on the runway!).
  - **India**: `VIDP` (Delhi), `VABB` (Mumbai — crossing runways & Lotus T2).
  - **China / HK**: `VHHH` (HKIA Chek Lap Kok), `VHHX` (Kai Tak — active Kowloon buildings & Checkerboard Hill curved approach), `ZSPD` (Shanghai Pudong + Maglev), `ZBAA` (Beijing Capital Dragon T3).
- **Airlines**: Comprehensive roster of real passenger & cargo airlines (United, Delta, American, Southwest, JetBlue, Alaska, British Airways, Lufthansa, Swiss, SAS, Air India, IndiGo, Cathay Pacific, Air China, China Eastern, FedEx, UPS, DHL, Cargolux, Atlas Air, etc.) with real radio callsigns and liveries.

---

## Feature Checklist

### Step 1: Toolchain & Scaffold
- [x] `wasm32-unknown-unknown` target & `wasm-bindgen-cli` installed
- [x] `Cargo.toml`, `.gitignore`, `build.ps1`, `build.sh`
- [x] `web/_headers` (Cloudflare Pages) & `web/favicon.svg`
- [x] `ROADMAP.md` created

### Step 2: World Data (28 Airports & 60+ Airlines)
- [x] `src/data/airlines.rs` — 60+ passenger & cargo airlines with real callsigns & liveries
- [x] `src/data/airports/us.rs` — 11 US airports (`KSFO`, `KLAX`, `KDEN`, `KATL`, `KJFK`, `KIAD`, `KDTW`, `KORD`, `KSEA`, `KLAS`, `KSAN`)
- [x] `src/data/airports/europe.rs` — 11 European airports (`EGLL`, `EGKK`, `EGSS`, `EGLC`, `ESSA`, `ESUP`, `LSZH`, `LSGG`, `EDDF`, `EDDM`, `EDDI`)
- [x] `src/data/airports/asia.rs` — 6 Asian airports (`VIDP`, `VABB`, `VHHH`, `VHHX`, `ZSPD`, `ZBAA`)
- [x] Unit tests validating all 28 airports & airlines

### Step 3: State, Story, Upgrades, Save System & Captions
- [x] `src/state/mod.rs` — `GameState` & `DFL1:` Base64 Save Code export/import
- [x] `src/state/story.rs` — 7-chapter Story Mode + Grand Finale Ending
- [x] `src/state/upgrades.rs` — Career upgrades & airport unlocking/transfers
- [x] `src/state/captions.rs` — Multi-category captions/subtitles system with per-channel pacing cooldowns (`RADIO` / `LOCAL`), queue draining, and rare stepped-on interruptions
- [x] `src/state/chat_engine.rs` — Procedural non-LLM aviation comms generator with anti-repetition ring buffer, airport-specific phraseology, ATIS phonetic letters, altimeter, and emergency handling

### Step 4: Simulation Engine
- [x] `src/sim/aircraft.rs` — Full flight/ground lifecycle & A* named taxiway routing + iconic approaches
- [x] `src/sim/ground.rs` — Pushback tug, jetbridge, stair truck, bus + walking pax, baggage cart + dropped bag event, fuel, cargo hi-loader, lavatory, de-icing, ARFF
- [x] `src/sim/environment.rs` — 24h daylight cycle, shift timer, weather cycle, active surroundings (highways, boats, Maglev, Kowloon windows, Tempelhof park)
- [x] `src/sim/disasters.rs` — Engine fire, gear fault, medical, radio blackout, runway FOD, power outage, microburst
- [x] `src/sim/tower.rs` — First-person cab interactions (all objects), animated colleagues, and multi-shot director cutscenes (`TowerEntry`, `TowerShuttle`, `StoryEnding`) with smootherstep/Bezier paths, camera roll, dynamic FOV, dip-to-black cuts, and `CutsceneMeta` shot telemetry

### Step 5: AAA 3D Modeling, True PBR & Atmospheric Renderer (*Star Citizen* / *The Long Dark* Fidelity)
- [x] `src/render/mesh.rs` — 16 sculpted procedural 3D meshes (`MESH_COUNT = 16`) with strict per-triangle outward CCW winding verification across all 16 meshes (`build_cylinder`, `build_cone`, `build_dome` closed base, `build_chamfer_box`, `build_vehicle_body`, per-triangle `append_loft`, smoothed `TerrainHills` normals): 24-seg airliner fuselage, NACA cambered airfoil wings with winglets, 3D dorsal-fillet tailfin, beveled architectural blocks, turbofan `EngineNacelle`, setback `Skyscraper`, 5-tier `PineTree`, `VehicleBody`, 360° `TerrainHills`, `DeskConsole` & `OfficeChair`
- [x] `src/render/textures.rs` — Dual 10-layer procedural PBR texture arrays (**1024×1024** Desktop Ultra / **512×512** Web Demo): fine aggregate grooved asphalt (`TEX_ASPHALT`), coastal chaparral/meadow/ochre terrain (`TEX_TERRAIN`), rain-weathered poured concrete (`TEX_CONCRETE`), dark mirrored skyscraper glass (`TEX_WINDOWS`), satin rift-cut walnut (`TEX_WOOD`), riveted fuselage, ocean waves, brushed anodized cladding (`TEX_ENAMEL`), live STARS display, slate shingles
- [x] `src/render/shader.wgsl` & `src/render/post.wgsl` — Linear HDR (`Rgba16Float`) sky & world rendering with true sRGB-to-linear albedo decoding (`pow(albedo, 2.15)`), 4-pass separable half-res Gaussian bloom + `fs_composite` 5-tap CAS contrast sharpening, **AgX-inspired Filmic Tone Mapping** with midtone chroma lift, warm/cool grade, subtle S-curve, lens vignette, and gradient dithering; energy-conserving Cook-Torrance PBR with dual-lobe clearcoat, mirrored architectural curtain-wall glass (`layer_idx == 3`), analytical procedural mountain normals & slope-stratified terrain biomes (`pmode == 2`), horizon-mapped sky/earth IBL Fresnel reflections, 3-layer cab lighting (warm ceiling specular + cool cyan STARS+ console bounce + warm amber perimeter floor wash + cab contact AO), domain-warped 6-octave Beer-Lambert 3-sample volumetric cumulus + Henyey-Greenstein silver lining + cirrus clouds, night stars strictly below dusk threshold, 5-octave ocean swell water (`pmode == 4`), crystal-clear cab glass haze exclusion, and 16-tap rotated Poisson PCF shadows
- [x] `src/render/iconic.rs`, `src/render/mod.rs`, `src/render/scene.rs`, `src/sim/mod.rs`, `src/sim/tower.rs`, `src/sim/aircraft.rs`, `src/sim/environment.rs` & `src/data/airports/us.rs` — Native Desktop Ultra (`4× MSAA`, `4096×4096` shadows centered on active tower `±780 m`, `16×` anisotropy, `65,536` instances) + WebGPU Demo (`2048×2048` shadows, `24,576` instances), physical 3D signature monuments & architecture for **all 28 airports** (`KSFO` International Terminal seagull-wing roof, animated elevated AirTrain pods, Transamerica Pyramid, Salesforce Tower & Bay suspension bridge; `KLAX` crossed-arch Theme Building & glowing pylons; `KDEN` 14 Jeppesen tent peaks; `KJFK` 4-wing TWA Flight Center & red carpet tube; `KIAD` Saarinen canted piers & Mobile Lounges; `KATL`/`KORD`/`KDTW` ExpressTram; `KSEA` 960m Mount Rainier; `KLAS` Luxor Pyramid + sky beam, Stratosphere & color-cycling MSG Sphere; `KSAN` Laurel St approach parking garage; `VHHX` giant 6×8 illuminated Checkerboard Hill & Kowloon vertical neon signs; `VHHH` barrel roofs & Tsing Ma Bridge; `ZSPD` Maglev T-piers & station canopy; `ZBAA` T3 crimson-gold dragon roof ribs; `VIDP`/`VABB` lotus petals; `EGLL`/`EGKK` 197m over-taxiway Pier 6 Skybridge/`EGSS`/`EGLC` One Canada Square pyramid & Royal Docks cranes; `ESSA`/`ESUP` Falu-red Arctic timber lodge; `LSZH`/`LSGG` 140m Jet d'Eau plume & Mont Blanc; `EDDF` A3 Autobahn overpass & A380 hangar/`EDDM`/`EDDI` Tempelhof hangar arc & field tents), unburied `WaterBay` shorelines (`y = -0.08`), ALSF-2 light piers & blue taxiway lights, `push_populated_terminal_fleet` airline gate fleets, `sync_to_airport` default cab framing, heavily detailed 360° control tower cab interior, rolled camera views & 3D cutscene props, and tailored articulated ATC colleagues
- [x] `src/lib.rs`, `src/sim/mod.rs` & `src/render/scene.rs` — Unified 3D World + Radar Live Gameplay (`ui_snapshot_with_aspect` exact GPU 3D-to-screen projection for `screen_pos`/`dist_m`/`needs_action`, `look_at_aircraft` direct optical tracking, ARFF fire truck/ambulance physical emergency dispatch, 3D flickering `EngineFire` flames + billowing smoke plumes, `GearMalfunction` runway friction sparks, `RadioBlackout` NORDO pulse beacon, and 260m volumetric tower Light Gun signal beam) + WASM Demo bridge (`DasFluglotsenEngine`) & native `desktop_ui` exposure

### Step 6: macOS X Yosemite UI & Interactive ATC Computer
- [x] `web/styles/yosemite.css` — Deep Mac OS X Aqua gel skeuomorphic controls (top specular caps, luminous breathing primary fill, 3D traffic light gems, animated candy-striped progress tube) & OS X 10.10 Yosemite vibrancy translucency (frosted menubar, frosted HUD cards & Dock over Half-Dome Sierra sunset iMac wallpaper, smoked-glass captions, macOS Yosemite overlay scrollbars)
- [x] `web/js/ui.js`, `web/index.html`, `web/js/main.js`, `src/desktop_ui.rs` — Apple-style Product Showcase Landing Page, 3-airport Short WebGPU Demo (`KSFO`, `VHHX`, `ESUP`), First-Person HUD with **clickable 3D Spatial Aircraft Callsign Tags** locked onto live 3D aircraft outside the cab window, contextual **Direct Out-the-Window ATC Clearance Bar** (`[1]`/`[2]` hotkeys, `Clear Land`/`Clear Takeoff`/`Line Up & Wait`/`Taxi Out`/`Go Around`/`🔭 Track in 3D` synced bidirectionally with STARS+ radar), and smooth 3D monitor camera zoom
- [x] `web/js/atc_computer.js` — Interactive STARS Radar, Flight Strips (in-place DOM updates), ATIS/Runway Control, Upgrades/Transfers, Save & Share
- [x] `web/js/captions.js` — Subtitles/captions bar with `RADIO` vs `LOCAL` channel indicators & Comms log

### Step 7: Build & Verification
- [x] `cargo test --lib` passing (14/14 unit tests, including `world_aircraft_projection_and_direct_look_at_sync`, `all_28_airports_build_iconic_3d_landmarks`, `cutscene_multi_shot_progression_and_handoff`, `chat_engine_swearing_toggle_gates_profanity`, and outward winding validation across all 16 meshes)
- [x] `.\build_desktop.ps1` + `das_fluglotsen_desktop.exe --smoke-test` passing on `Vulkan · NVIDIA GeForce RTX 5080 Laptop GPU (4x MSAA · 4096px Shadows)`
- [x] `.\build.ps1` producing complete Cloudflare Pages `dist/`
- [x] Live browser verification (`WebGPU` active, 0 console/WGSL errors, single-line Yosemite menubar `yosemite.css?v=20261204d`, True Linear HDR PBR + AgX chroma lift + Beer-Lambert volumetric clouds + analytical mountain normals + mirrored skyline glass + 3-layer specular cab lighting + satin walnut reflections, KSFO & VHHX physical 3D icons verified, clickable `.world-ac-tag` spatial tags & `#world-atc-bar` direct out-the-window clearances (`GIANT 1543 Heavy` takeoff roll & `UNITED 1186 Heavy` 3D tracking + landing clearance synced live across 3D world & radio captions), 4-shot anamorphic 2.39:1 cutscenes, Story cutscene at `ESUP`, ATC Computer clearances/`SQK`/`ATIS`, Freeform `KSFO` & `VHHX`, Save Codes, `🔊 SFX` + cutscene audio cues, `🤬 Swearing: ON` / `😇 Swearing: OFF` toggle)

### Step 8: Procedural Chat Engine, Pacing, Interruptions & Barotrauma-Style SFX
- [x] `web/js/audio_sfx.js` — Web Audio procedural synthesizer inspired by *Barotrauma* (`radio` PTT click + bandpass static squelch + transceive chirp, `stepped_on` dual-carrier heterodyne + snap, `emergency` degraded VHF dual-tone squelch, warm non-radio `local` proximity cab cue) + menubar `🔊 SFX` / `🔇 Muted` toggle
- [x] `src/sim/aircraft.rs`, `src/sim/mod.rs`, `src/state/mod.rs` & `src/state/chat_engine.rs` — 4-digit octal transponder squawk (`7700`/`7600` emergencies), ATIS Info letter & altimeter progression, paced comms with ~8% stepped-on talk-over chance, and `swearing_enabled`-gated `gen_emergency_callout` / go-around / FOD / severe-weather profanity (persisted in `PlayerProfile` save codes)
- [x] `web/js/captions.js`, `web/js/atc_computer.js`, `web/js/ui.js`, `web/js/main.js`, `src/desktop_ui.rs` — Audio triggers per newly visible / interrupted caption, `.interrupted` visual styling, `SQK xxxx` + `ATIS` / altimeter displays, and menubar `🤬 Swearing: ON / 😇 Swearing: OFF` toggle button in both Desktop Ultra and WebGPU Demo UIs

### Step 9: Native Desktop Distribution (Ultra GPU) & Web Demo Split
- [x] `Cargo.toml` — Platform-split dependencies enabling native `das_fluglotsen_desktop` (`dx12`, `vulkan`, `metal`, `winit`, `pollster`, `egui`, `egui-wgpu`, `egui-winit`) alongside `wasm32` Web Demo (`--lib`)
- [x] `src/render/mod.rs` — Cross-platform `QualityProfile` (`QualityProfile::desktop_ultra()` with 4× MSAA resolve render pass, 4096×4096 shadows, 16× anisotropic sampling, 65,536 instances, unlocked native GPU limits; `QualityProfile::web_demo()` for browser), `new_native`, and `render_with_overlay`
- [x] `src/desktop_ui.rs` & `src/bin/desktop.rs` — Native frosted Yosemite `egui` HUD & full ATC Computer (STARS Radar, Flight Strips, ATIS & Disasters, Upgrades & 28 Airports, Comms Log, Local Disk Saves `%APPDATA%\dasFluglotsen\save.dfl` / `~/.local/share/dasFluglotsen/save.dfl` + `--smoke-test` harness)
- [x] `build_desktop.ps1` & `web/index.html` — Stages `dist-desktop\das_fluglotsen_desktop.exe`, labels browser build as WebGPU Demo

---

## Building Desktop Distribution vs. WebGPU Demo
- **Native Desktop Build (Windows Ultra GPU)**: `powershell -ExecutionPolicy Bypass -File .\build_desktop.ps1` → `.\dist-desktop\das_fluglotsen_desktop.exe` (`--smoke-test` supported)
- **WebGPU Demo Build (Windows)**: `powershell -ExecutionPolicy Bypass -File .\build.ps1` → `dist/`
- **WebGPU Demo Build (Linux/macOS / Cloudflare Pages Build Command)**: `./build.sh`
- **Cloudflare Pages Build Output Directory**: `dist` (Framework Preset: None — Static HTML + WASM)


---

## Direction Update: Desktop-Only, Real-Data Airports
The web/WASM build is no longer a target; work focuses on the native desktop app. The "all procedural" constraint is lifted.

- **Real-data pipeline** (`tools/`): `bake_airport.py ICAO` pulls OurAirports runway thresholds, OpenStreetMap (taxiways, aprons, terminals, buildings with heights, roads, rail, land use, water) and AWS Terrarium DEM, and emits `assets/real/ICAO.geo`, `_lc.png`, `_dem.png` plus `src/data/real/<icao>.rs`. `bake_textures.py` fetches CC0 Poly Haven PBR materials into `assets/textures/`. Per-airport metadata lives in `tools/meta/ICAO.json`.
- **Renderer**: `src/render/geomesh.rs` builds terrain/buildings/ribbons from baked data; land-cover raster drives shader water/forest/urban; photo PBR layers with full mip chains.
- **Status**: KSFO converted (survey-grade, ~meter accuracy, not photogrammetry). The other 27 airports still use hand-authored layouts; run the baker per airport to convert.
- **Debug env vars**: `DFL_HOUR, DFL_ICAO, DFL_WEATHER, DFL_YAW, DFL_PITCH, DFL_NOUI, DFL_LANDING, DFL_FF, DFL_CAPTURE` with `--shoot N`.
- **Attribution**: map data © OpenStreetMap contributors (ODbL); textures CC0 (Poly Haven); elevation from AWS Terrain Tiles.


### Update: All 28 Airports Surveyed, Globe Selector, Living Ramp
- **Airports**: 26 of 28 are generated from OpenStreetMap + OurAirports + AWS Terrarium DEM via `tools/bake_airport.py` (`src/data/real/<icao>.rs`, `assets/real/<ICAO>.*`). Kai Tak (`VHHX`) and Tempelhof (`EDDI`) are closed airports with no usable survey data and keep their hand-authored layouts. Per-airport metadata (description, difficulty, special feature, legacy runway flags) lives in `tools/meta/<ICAO>.json`, dumped from the old tables by `cargo test dump_meta_json -- --ignored`.
- **Globe** (`src/render/globe.rs`, `globe.wgsl`, `desktop_ui.rs`): ray-traced Earth (NASA Blue Marble / Black Marble, relief bump, ocean glint, drifting clouds with shadows, city lights, real terminator from the system clock, Rayleigh/Mie atmosphere, stars). Used on the start screen and from the in-game `🌍 Globe` menu; click a pin, then fly down into the airport. Pins are glowing discs on the sphere plus egui labels. Env: `DFL_GLOBE=lat,lon,dist`, `DFL_SELECT=index`, `DFL_SUN=lat,lon`.
- **Ramp life** (`src/sim/ground.rs`): service vehicles drive the real taxi graph. Tugs are dispatched ahead of departure, couple a tow bar, push the aircraft 30 m with a speed ramp, release and return. Baggage tractors tow three articulated carts to the aircraft; ramp handlers carry suitcases from the carts onto the belt loader; fuel/lav/stair/bus units dock by aircraft geometry; crew buggies patrol between stands. Parked fleet at real stands has its own animated crew (`push_gate_fleet`).
- **Tower**: carpeted cab, equipment racks with live status LEDs, strip bench with crash phone, troffer light panels; cab radius 9 m on surveyed airports.
- **Honest limits**: survey-grade data (about metre accuracy) and 4K NASA imagery, not photogrammetry; buildings are extruded footprints; aircraft/vehicles are still low-poly.

## Terminal facades, stands and boarding bridges (latest pass)

- Terminals and tall buildings now use a tiled curtain-wall texture (layer 10: mullions, transoms, spandrels, sky-reflective glass, some blinds-drawn bays that glow at night), whole bays per wall so mullions meet at corners, parapets with coping and rooftop plant boxes.
- `find_airport` returns a cached copy of the airport whose gate nodes are pulled back along their heading until the nose clears real building footprints (`clear_stands`), so aircraft no longer poke through terminal walls.
- Simulated aircraft now taxi onto the stand with the fuselage centre 0.34 L behind the stand node (nose wheel on the node) and creep in straight before squaring up.
- Boarding bridges are drawn per parked aircraft from the nearest terminal wall to the forward-left door (rotunda, two telescoping sections, wheeled column, docking hood). The baked OSM jet-bridge boxes are no longer drawn.
- Still true: buildings are extruded OSM footprints, not photogrammetry; aircraft and vehicles are low-poly.

## Authored 3D models (aircraft and ground vehicles)
- `tools/make_models.py` generates real glTF/GLB models into `assets/models/` (9 airliner/GA types: A320, B737, B777, B787, A350, A380, B747F, MD11F, E190, C172; 14 ground vehicles; person, suitcase). Loaded by `src/render/models.rs` and drawn through the instanced renderer.
- Airline liveries: fuselage/tail mask texture layers (11-15) tinted per airline (primary/secondary colour plus one of 4 patterns chosen from the airline ICAO). Gear retracts in flight (`|gear` material suffix).
- Honest limits: procedurally generated (not artist-made or scanned), no real logos or lettering, no articulated control surfaces or spinning fans yet. Vehicles are simpler than aircraft.
- `DFL_SHOWCASE=1` with `--shoot` renders a model line-up for review.

### Update: high-detail animated models, shopfronts, per-type stands
- Aircraft models are ~55k triangles each and animated by the engine through glTF node tags (`g:<channel>,k,pivot,axis`): landing gear retract/extend with gear doors, slats, flaps (inboard/outboard), spoilers on rollout, ailerons, elevators, rudder, spinning 18-blade fans, C172 propeller. `Pose::for_aircraft` derives them from flight phase, altitude, speed, bank and pitch. `DFL_SHOWCASE=1 DFL_POSE=gear,flap,spoiler,roll` previews them.
- Vehicles gained wheel arches, grilles, lamps, mirrors, wipers, door outlines, hazard bumpers.
- Terminals: landside ground floors are shopfronts (new texture layer 16, lit at night) under canopies with columns, pilaster fins on the bay lines, single-ply roof membrane texture (layer 17).
- Stands: `gate_fit` checks each aircraft's fuselage, wings and tailplane against building footprints and neighbouring stands; spawning downsizes the type to what fits and avoids occupied/adjacent stands.
- Still open: taxiing widebodies on tight real taxiways is not wing-checked; no moving wheels on vehicles; buildings remain extruded footprints.

## Update: jetbridges, road traffic, artist vehicles, tower cab, airfield detail
- Jetbridges are now authored GLB parts (`tools/make_jetbridge.py`: rotunda, column, telescoping sections, cab) docked to the aircraft door.
- Ambient road traffic: ~260 cars/vans/buses/taxis driving looped OSM road centrelines (time-based, wrap-around; not simulated).
- `tools/vehicles.py`: rebuilt road and ground-support vehicle models (procedurally generated, not hand-modelled).
- Tower cab interior rebuilt (consoles, screens, furniture).
- Airfield detail: taxiway centreline lights, runway centreline lights, hold-short signs, stand lead-in lines, stop bars and stand boards.
- Engine decision: staying on wgpu (PBR, shadows, instancing already in place).
- Known gaps: models are procedural, buildings are extruded footprints, vehicle wheels do not rotate, no real logos.

## Update: real glass, bridges, menu
- Curtain-wall glass (texture layers 3 and 10) now uses shader interior mapping: a ray-marched room (floor, ceiling light panels, back wall, desks) sits behind each pane, lit at night, with strong sky/sun reflection on top. Some wall sections use tinted solar-control glass (bronze/green/blue-grey) with no interior.
- Roads: round caps/joins at junctions; OSM bridge/layer tags are baked (level in the high nibble of the line kind) and drawn as elevated decks with parapets and piers; ambient traffic follows deck heights. Only KSFO has been re-baked so far.
- Main menu restyled (dark cinematic layout, amber accent).
- Not done: per-airport photo-based building recreation for all 28 airports, real terminal interiors beyond the shader room, text rendering could not be verified in the headless renderer.
