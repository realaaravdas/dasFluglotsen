struct Uniforms {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,           // xyz = camera world pos, w = 1.0 / shadow_res
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    ambient_color: vec4<f32>,
    fog_color_density: vec4<f32>, // xyz = base weather fog color, w = density
    env_params: vec4<f32>,        // x = time_s, y = night_factor, z = aurora_strength, w = wet_ground
    cab_light_pos: vec4<f32>,     // xyz = tower cab practical light pos, w = radius
    geo_params: vec4<f32>,        // x = land-cover half extent (0 = none), y = sea level y, z = real-world airport flag
    cab_params: vec4<f32>,        // x = camera_sheltered (1 inside the cab glass line, 0 on the balcony / outside), y = glass-line radius, z = cab floor y, w = cab roof y
    flash_pos: vec4<f32>,         // handheld flashlight: xyz = source, w = intensity (0 = off)
    flash_dir: vec4<f32>,         // xyz = beam direction, w = cos(outer cone)
    wx_kind: vec4<f32>,           // blended weather weights: rain, storm, snow, fog (eased on the CPU, sim::environment::WeatherBlend)
    wx_cloud: vec4<f32>,          // cloud cover, stratiform share, storm darkening, precipitation intensity
    wx_wind: vec4<f32>,           // xy = integrated cloud drift (m), zw = cloud-level wind (m/s)
    light_view_proj_near: mat4x4<f32>, // near sun-shadow cascade (a 72 m box round the eye)
    shadow_near: vec4<f32>,       // x = 1 / near map size, y = 1 / near depth range (m), z = near texel (m), w = 1 when on
    light_view_proj_wide: mat4x4<f32>, // wide sun-shadow cascade (a 6 km box ahead of the view)
    shadow_wide: vec4<f32>,       // as shadow_near, for the wide cascade
};

@group(0) @binding(0)
var<uniform> u: Uniforms;
@group(0) @binding(1)
var t_albedo: texture_2d_array<f32>;
@group(0) @binding(2)
var s_albedo: sampler;
@group(0) @binding(3)
var t_shadow: texture_depth_2d;
@group(0) @binding(4)
var s_shadow: sampler_comparison;
@group(0) @binding(5)
var t_pbr: texture_2d_array<f32>;
@group(0) @binding(6)
var t_landcover: texture_2d<f32>;
// GLB-embedded model textures: tile families (base sRGB / packed normal.xy, rough/0.8, metal) and per-aircraft fuselage maps
@group(0) @binding(7)
var t_mt_base: texture_2d_array<f32>;
@group(0) @binding(8)
var t_mt_nrm: texture_2d_array<f32>;
@group(0) @binding(9)
var t_mf_base: texture_2d_array<f32>;
@group(0) @binding(10)
var t_mf_nrm: texture_2d_array<f32>;
@group(0) @binding(11)
var t_shadow_xtra: texture_depth_2d_array; // layer 0 = near cascade, 1 = wide cascade
@group(0) @binding(12)
var t_shore: texture_2d<f32>; // r = signed distance to the shoreline, m (+ over water); g = built shore (render/shore.rs)

// Standing-water coverage of the current fragment (set by the pavement / ground shaders, read by the PBR stage)
var<private> g_puddle: f32 = 0.0;
// Open-water coverage of the current fragment (ocean plane / bay terrain); drives sky + cloud reflection strength
var<private> g_water: f32 = 0.0;

// ---- Noise & Filmic Tone Mapping ----
fn hash21(p: vec2<f32>) -> f32 {
    let h = dot(p, vec2<f32>(127.1, 311.7));
    return fract(sin(h) * 43758.5453123);
}

fn noise2d(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u2 = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u2.x), mix(c, d, u2.x), u2.y);
}

fn fbm4(p_in: vec2<f32>) -> f32 {
    var p = p_in;
    var val = 0.0;
    var amp = 0.5;
    for (var i = 0; i < 4; i = i + 1) {
        val += amp * noise2d(p);
        p = p * 2.03 + vec2<f32>(13.7, 29.1);
        amp *= 0.5;
    }
    return val;
}

fn fbm5(p_in: vec2<f32>) -> f32 {
    var p = p_in;
    var val = 0.0;
    var amp = 0.5;
    for (var i = 0; i < 5; i = i + 1) {
        val += amp * noise2d(p);
        p = p * 2.03 + vec2<f32>(11.3, 23.9);
        amp *= 0.5;
    }
    return val / 0.96875;
}

fn fbm6(p_in: vec2<f32>) -> f32 {
    var p = p_in;
    var val = 0.0;
    var amp = 0.5;
    for (var i = 0; i < 6; i = i + 1) {
        val += amp * noise2d(p);
        p = p * 2.04 + vec2<f32>(17.3, 31.7);
        amp *= 0.5;
    }
    return val;
}

fn aces_filmic(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

const PI: f32 = 3.14159265;

fn hash22(p: vec2<f32>) -> vec2<f32> {
    let q = vec2<f32>(dot(p, vec2<f32>(127.1, 311.7)), dot(p, vec2<f32>(269.5, 183.3)));
    return fract(sin(q) * 43758.5453123);
}

// Analytic flat-slab single-scattering Rayleigh + Mie atmosphere (sun-transmittance reddening at low sun,
// bright mie-hazed horizon, deep zenith). Output is linear HDR radiance.
fn atmosphere_day(dir: vec3<f32>, sun: vec3<f32>) -> vec3<f32> {
    let tau_r = vec3<f32>(0.062, 0.146, 0.372);
    let tau_m = vec3<f32>(0.070, 0.074, 0.082);
    let tau_e = tau_r + tau_m;
    let cv = max(dir.y, 0.0) + 0.028;
    let cs = max(sun.y, 0.0) + 0.028;
    let mu = dot(dir, sun);
    let ph_r = 0.0596831 * (1.0 + mu * mu);
    let g = 0.78;
    let ph_m = (1.0 - g * g) / (4.0 * PI * pow(max(1.0 + g * g - 2.0 * g * mu, 0.02), 1.5));
    let path = 1.0 / cv + 1.0 / cs;
    let ext = vec3<f32>(1.0) - exp(-tau_e * path);
    let scat = (tau_r * ph_r + tau_m * ph_m) / tau_e;
    // sunlight reaching scattering layers is reddened strongly near the horizon, little at zenith
    let w = mix(1.0, 0.10, smoothstep(0.0, 0.55, dir.y));
    let sun_tint = exp(-tau_e * (1.0 / cs - 1.0) * 0.55 * w);
    var l = scat * ext * (cs / (cs + cv)) * sun_tint * 30.0;
    // crude multi-scattering fill so the sky never goes black away from the sun
    l += tau_r * vec3<f32>(0.9, 1.3, 2.4) * 0.35 * mix(1.0, 0.3, smoothstep(0.0, 0.5, dir.y)) * mix(sun_tint, vec3<f32>(1.0), 0.3) * smoothstep(-0.12, 0.25, sun.y);
    return l * smoothstep(-0.20, 0.05, sun.y + 0.04);
}

fn compute_sky_base(dir: vec3<f32>, sun_dir: vec3<f32>, night: f32) -> vec3<f32> {
    let d = normalize(vec3<f32>(dir.x, max(dir.y, 0.0) + 0.0005, dir.z));
    let day_sky = atmosphere_day(d, sun_dir);
    let up = clamp(dir.y, -0.15, 1.0);
    let night_zenith = vec3<f32>(0.007, 0.015, 0.046);
    let night_horizon = vec3<f32>(0.040, 0.078, 0.165);
    let night_sky = mix(night_horizon, night_zenith, pow(max(up, 0.0), 0.62));
    return mix(day_sky, night_sky, night) + night_sky * 0.35 * (1.0 - night);
}

// ---- Weather: continuous parameters eased on the CPU toward the sim's weather type, so a change of weather
// builds / breaks up the clouds, thickens the fog and starts the rain over about a minute instead of popping.
struct Wx {
    rain: f32,
    storm: f32,
    snow: f32,
    fog: f32,
    cover: f32,   // cloud coverage 0..1
    strat: f32,   // 0 = heaped cumulus, 1 = flat stratus deck
    dark: f32,    // storm-cloud darkening
    precip: f32,  // precipitation intensity 0..1
}

fn wx() -> Wx {
    var o: Wx;
    o.rain = u.wx_kind.x;
    o.storm = u.wx_kind.y;
    o.snow = u.wx_kind.z;
    o.fog = u.wx_kind.w;
    o.cover = u.wx_cloud.x;
    o.strat = u.wx_cloud.y;
    o.dark = u.wx_cloud.z;
    o.precip = u.wx_cloud.w;
    return o;
}

fn wind_vel(w: Wx) -> vec2<f32> {
    return u.wx_wind.zw;
}

// Cloud-field drift: integrated on the CPU so a change of wind speed never makes the sky jump.
fn cloud_drift() -> vec2<f32> {
    return u.wx_wind.xy;
}

// Lightning: x = flash intensity (double-pulse flicker), y = bolt azimuth (radians), z = bolt strike amount
fn lightning(t: f32) -> vec3<f32> {
    let period = 5.5;
    let e = floor(t / period);
    let active_e = step(0.28, hash21(vec2<f32>(e, 3.7)));
    let start = hash21(vec2<f32>(e, 9.1)) * 3.0;
    let lt = t - e * period - start;
    if lt < 0.0 || lt > 1.6 {
        return vec3<f32>(0.0, 0.0, 0.0);
    }
    let p1 = exp(-lt * 8.0);
    let p2 = 0.85 * exp(-max(lt - 0.21, 0.0) * 9.0) * step(0.21, lt);
    let p3 = 0.5 * exp(-max(lt - 0.46, 0.0) * 12.0) * step(0.46, lt) * step(0.5, hash21(vec2<f32>(e, 1.3)));
    let f = max(p1, max(p2, p3)) * active_e;
    return vec3<f32>(f, hash21(vec2<f32>(e, 5.5)) * 6.2831, f * step(lt, 0.5));
}

fn lightning_now() -> f32 {
    let w = wx();
    if w.storm < 0.5 {
        return 0.0;
    }
    return lightning(u.env_params.x).x * smoothstep(0.5, 0.95, w.storm);
}

// ---- Cloud field shared by sky, reflections and ground cloud-shadows ----
fn cloud_map(p: vec2<f32>, t: f32) -> f32 {
    // drifts with the wind and slowly evolves: cells build, merge and decay over ~10 minutes
    let q = (p + cloud_drift()) * 0.00032;
    let ev = t * 0.0011;
    let wp = vec2<f32>(noise2d(q * 0.9 + vec2<f32>(ev, 0.0)), noise2d(q * 0.9 + vec2<f32>(7.1, 3.3 - ev))) * 0.9;
    return fbm5(q * 1.7 + wp + vec2<f32>(ev * 0.4, -ev * 0.25));
}

fn cloud_thr(cover: f32) -> f32 {
    return 0.70 - cover * 0.48;
}

fn cloud_slab(w: Wx) -> vec2<f32> {
    var base = mix(1500.0, 650.0, w.strat);
    var thick = mix(1900.0, 700.0, w.strat);
    // towering cumulonimbus / low fog-stratus blend in continuously
    base = mix(base, 950.0, w.storm);
    thick = mix(thick, 4200.0, w.storm);
    base = mix(base, 220.0, w.fog);
    thick = mix(thick, 520.0, w.fog);
    return vec2<f32>(base, thick);
}

fn hash13(p3: vec3<f32>) -> f32 {
    var q = fract(p3 * 0.1031);
    q += dot(q, q.zyx + 31.32);
    return fract((q.x + q.y) * q.z);
}

fn noise3d(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u3 = f * f * (3.0 - 2.0 * f);
    let a = mix(hash13(i), hash13(i + vec3<f32>(1.0, 0.0, 0.0)), u3.x);
    let b = mix(hash13(i + vec3<f32>(0.0, 1.0, 0.0)), hash13(i + vec3<f32>(1.0, 1.0, 0.0)), u3.x);
    let c = mix(hash13(i + vec3<f32>(0.0, 0.0, 1.0)), hash13(i + vec3<f32>(1.0, 0.0, 1.0)), u3.x);
    let d = mix(hash13(i + vec3<f32>(0.0, 1.0, 1.0)), hash13(i + vec3<f32>(1.0, 1.0, 1.0)), u3.x);
    return mix(mix(a, b, u3.y), mix(c, d, u3.y), u3.z);
}

// Cumulus: a large-scale coverage map decides WHERE clouds sit; each cell then rises steeply from a flat, slightly
// dark base into a wide rounded cauliflower head (rapid rise near the cell edge, slow growth toward the core, so
// the sides are near-vertical instead of conical). Detail is billow-noise (creased |2n-1| fbm) eroded into the
// shell: many overlapping puffs of different sizes, wispy at the edge, with an internal hollow structure.
fn billow3(p: vec3<f32>) -> f32 {
    return 1.0 - abs(noise3d(p) * 2.0 - 1.0);
}

// Extra softness of the cloud-cell edge (coverage-map units) for blurry reflections: the 5-step reflection march
// samples hundreds of metres apart, so a crisp edge reflected as hard on/off blotches on rough water.
var<private> g_cloud_soft: f32 = 0.0;

// How far (fraction of the slab thickness) cloud may hang below the nominal base: per-cell base heights, lumpy
// undersides and ragged fractus. cloud_march starts its slab this much lower.
const CLOUD_BELOW: f32 = 0.17;

fn cloud_density(p: vec3<f32>, t: f32, w: Wx, slab: vec2<f32>, detail: bool) -> f32 {
    let h = (p.y - slab.x) / slab.y;
    if h <= -CLOUD_BELOW || h >= 1.0 {
        return 0.0;
    }
    let thr = cloud_thr(w.cover);
    // Height-varying horizontal displacement (moving with the cloud): every altitude slice gets its own outline, so
    // towers lean, bulge and tuck in instead of being a 2D shape pushed straight up with vertical combed sides.
    let drift = cloud_drift();
    let hp = vec3<f32>(p.x + drift.x, p.y + t * 0.6, p.z + drift.y) * vec3<f32>(0.0019, 0.0032, 0.0019);
    let dw = vec2<f32>(noise3d(hp), noise3d(hp + vec3<f32>(11.3, 4.7, 8.1))) - 0.5;
    let dw2 = vec2<f32>(noise3d(hp * 2.7 + 3.3), noise3d(hp * 2.7 + vec3<f32>(5.9, 1.1, 7.4))) - 0.5;
    let reach = mix(110.0, 380.0, smoothstep(0.0, 0.75, max(h, 0.0))) * (1.0 - 0.65 * w.strat);
    let m = cloud_map(p.xz + dw * reach + dw2 * reach * 0.35, t);
    let cov = smoothstep(thr - 0.03 - g_cloud_soft, thr + 0.10 + g_cloud_soft, m) * (1.0 - g_cloud_soft * 1.6);
    if cov <= 0.002 {
        return 0.0;
    }
    let grow = 1.0 - exp(-max(m - thr, 0.0) * 4.8);
    let topv = mix(0.10 + 0.90 * grow, 1.0, w.strat);
    let hn = max(h, 0.0) / topv;
    if hn >= 1.0 {
        return 0.0;
    }
    // rounded top shoulder
    let dome = pow(max(1.0 - hn * hn * hn, 0.0), 0.55);
    // Base. Not one flat plate at the slab bottom: (1) every cell sits at its own condensation height (about +-80 m
    // at the 1.9 km cumulus slab, from a low-frequency map moving with the cloud), (2) the underside curves up toward
    // the cell rim (a shallow convex bowl, up to ~0.11 of the slab, so edges thin out into a lens instead of ending
    // on a hard horizontal line), (3) in the detailed march the billow noise below moves the local base up and down
    // and erodes the bottom tenth harder (rounded lobes, ragged wisps). Stratus decks keep flatter bases.
    let shape = (1.0 - 0.75 * w.strat) * (1.0 - 0.55 * w.storm);
    let cell = noise2d((p.xz + drift) * 0.0009 + vec2<f32>(3.7, 8.1)) - 0.5;
    let rim_b = 1.0 - smoothstep(thr, thr + 0.24, m);
    let hb = h - (cell * 0.22 + rim_b * rim_b * 0.17) * shape;
    let bw = mix(0.04, 0.12, w.strat);
    let prof = cov * mix(dome, 1.0 - hn * 0.5, w.strat * 0.7);
    if !detail {
        // the cheap shell starts a little lower so the march still finds the lumps hanging below it
        return prof * smoothstep(-0.075 * shape, bw, hb) * 0.9;
    }
    let wv = cloud_drift();
    let q = vec3<f32>(p.x + wv.x, p.y * 1.35 + t * 1.2, p.z + wv.y);
    // domain warp so puffs are not axis-aligned
    let wq = q + (vec3<f32>(noise3d(q * 0.0031), noise3d(q * 0.0031 + 5.2), noise3d(q * 0.0031 + 9.7)) - 0.5) * 140.0;
    let b1 = billow3(wq * 0.0042);
    let b2 = billow3(wq * 0.0105 + vec3<f32>(3.1, 1.7, 8.3));
    let b3 = billow3(wq * 0.026 + vec3<f32>(7.7, 4.1, 2.9));
    let b4 = noise3d(wq * 0.07 + vec3<f32>(1.3, 9.2, 5.5));
    let billow = b1 * 0.42 + b2 * 0.30 + b3 * 0.20 + b4 * 0.08;
    let hb2 = hb + (billow - 0.58) * 0.13 * shape;
    var d = prof * smoothstep(0.0, bw, hb2);
    let low = (1.0 - smoothstep(0.0, 0.12, hb)) * shape;
    // erosion: strongest on the upper / outer shell and at the cell rim (wispy edges), gentle in the core and in stratus
    let rim = 1.0 - smoothstep(thr, thr + 0.14, m);
    let er = (mix(0.34, 0.86, smoothstep(0.05, 0.85, h / max(topv, 0.2))) + rim * 0.30 + low * 0.32) * mix(1.0, 0.40, w.strat) * (1.0 - 0.45 * smoothstep(thr + 0.05, thr + 0.35, m));
    let thr_d = (1.0 - billow) * er;
    d = clamp((d - thr_d) / max(1.0 - thr_d, 0.05), 0.0, 1.0);
    // steep ramp at the surface: a thin soft skin, then solid cloud
    return pow(d, mix(0.55, 0.75, w.strat));
}

fn hg_phase(mu: f32, g: f32) -> f32 {
    return (1.0 - g * g) / (4.0 * PI * pow(max(1.0 + g * g - 2.0 * g * mu, 0.02), 1.5));
}

// Sun radiance reaching the atmosphere's lower layers (reddens toward the horizon)
fn sun_radiance(sun_y: f32, night: f32) -> vec3<f32> {
    let path = 1.0 / (max(sun_y, 0.0) + 0.04) - 1.0;
    let hue = exp(-vec3<f32>(0.030, 0.070, 0.160) * path);
    let day = smoothstep(-0.06, 0.12, sun_y);
    return hue * 2.7 * day + vec3<f32>(0.20, 0.27, 0.46) * night * 0.6;
}

// Ray-march the cloud slab. Returns premultiplied radiance (rgb) and opacity (a); w component of `dist_out`
// is the distance of the first cloud sample so callers can add aerial perspective.
fn cloud_march(ro: vec3<f32>, rd: vec3<f32>, sun: vec3<f32>, t: f32, steps: i32, jitter: f32, detail: bool) -> vec4<f32> {
    let w = wx();
    let slab = cloud_slab(w);
    let night = u.env_params.y;
    if rd.y < 0.002 || ro.y > slab.x + slab.y {
        return vec4<f32>(0.0);
    }
    let lo = slab.x - slab.y * CLOUD_BELOW;
    var t0 = 0.0;
    var t1 = 0.0;
    if ro.y < lo {
        t0 = (lo - ro.y) / rd.y;
        t1 = (slab.x + slab.y - ro.y) / rd.y;
    } else {
        t0 = 0.0;
        t1 = (slab.x + slab.y - ro.y) / rd.y;
    }
    t1 = min(t1, t0 + 9000.0);
    if t0 > 70000.0 {
        return vec4<f32>(0.0);
    }
    let span = t1 - t0;
    let mu = dot(rd, sun);
    let sun_l = sun_radiance(sun.y, night) * (1.0 - 0.75 * w.dark);
    // sky-light colour: blue by day, neutral grey under overcast, warm at twilight
    let tw = clamp(1.0 - abs(sun.y) * 3.0, 0.0, 1.0);
    let amb_day = mix(vec3<f32>(0.52, 0.68, 1.00), vec3<f32>(0.68, 0.73, 0.82), w.cover * w.strat) * mix(1.0, 0.34, w.dark);
    let amb = mix(amb_day * smoothstep(-0.12, 0.20, sun.y) * 1.05 + vec3<f32>(0.9, 0.5, 0.35) * tw * 0.12, vec3<f32>(0.022, 0.034, 0.078), night);
    let lit = lightning(t);
    let fl = lit.x * smoothstep(0.5, 0.95, w.storm);
    // denser cumulus so the billowed surface reads crisp (cauliflower edges) rather than as soft haze
    let sigma = 0.0115 * (1.0 + 0.5 * w.dark) * (1.0 - 0.50 * w.strat);
    var col = vec3<f32>(0.0);
    var trans = 1.0;
    var first = -1.0;
    // Detailed (sky) march: adaptive. Through clear air it strides 3 fine steps at a time on the cheap shell density;
    // on a hit it backs up and samples finely (step grows with distance, ~16 m close up to ~170 m far away) until it
    // has been in clear air again for a while. Fine sampling at the cloud surface is what removes the sliced /
    // combed look of the old fixed-count march. Reflections keep the cheap quadratic distribution.
    var tcur = t0;
    var coarse = detail;
    var empty = 0;
    let max_i = select(steps, steps * 3, detail);
    for (var i = 0; i < max_i; i = i + 1) {
        var ts = 0.0;
        var dt = 0.0;
        if detail {
            let fine = clamp(tcur * 0.0075, 16.0, 170.0);
            if coarse {
                let tc = tcur + fine * 3.0 * jitter;
                if tc > t1 { break; }
                if cloud_density(ro + rd * tc, t, w, slab, false) > 0.002 {
                    coarse = false;
                    empty = 0;
                    tcur = max(t0, tc - fine * 3.0);
                } else {
                    tcur += fine * 3.0;
                }
                continue;
            }
            ts = tcur + fine * jitter;
            dt = fine;
            tcur += fine;
            if ts > t1 { break; }
        } else {
            let u_a = (f32(i) + jitter) / f32(steps);
            ts = t0 + span * u_a * u_a;
            dt = span * 2.0 * u_a / f32(steps);
        }
        let p = ro + rd * ts;
        let d = cloud_density(p, t, w, slab, detail);
        if d <= 0.004 {
            empty += 1;
            if empty > 6 { coarse = detail; }
        }
        if d > 0.004 {
            empty = 0;
            if first < 0.0 { first = ts; }
            let h = clamp((p.y - slab.x) / slab.y, 0.0, 1.0);
            // optical depth toward the sun: four samples out to ~700 m so billows shade each other
            var od = 0.0;
            if detail {
                od = cloud_density(p + sun * 45.0, t, w, slab, true) * 45.0
                    + cloud_density(p + sun * 130.0, t, w, slab, false) * 90.0
                    + cloud_density(p + sun * 320.0, t, w, slab, false) * 220.0
                    + cloud_density(p + sun * 760.0, t, w, slab, false) * 520.0;
            } else {
                od = cloud_density(p + sun * 130.0, t, w, slab, false) * 260.0 + cloud_density(p + sun * 520.0, t, w, slab, false) * 700.0;
            }
            od = od * sigma;
            // multiple-scattering approximation: each octave lowers extinction, widens the phase and loses energy
            var lum = vec3<f32>(0.0);
            var oa = 1.0;
            var ob = 1.0;
            var oc = 1.0;
            for (var o = 0; o < 3; o = o + 1) {
                let ph = mix(hg_phase(mu, 0.70 * oc), hg_phase(mu, -0.25 * oc), 0.30) * 4.0 * PI;
                lum += ob * exp(-od * oa) * ph;
                oa *= 0.38;
                ob *= 0.55;
                oc *= 0.55;
            }
            let powder = 1.0 - exp(-d * dt * sigma * 2.2);
            let sun_term = sun_l * lum * (0.40 + 0.60 * powder) * 1.30;
            // sky light: bright on tops, dim and grey in the thick underbelly
            let occ = exp(-od * 0.07);
            let amb_term = amb * (1.15 + 0.7 * w.cover * w.strat) * mix(0.45, 1.2, h) * mix(0.72, 1.0, occ) * mix(0.9, 0.35, w.dark * (1.0 - h));
            // lightning lights the inside of the cloud
            var fl_term = vec3<f32>(0.0);
            if fl > 0.001 {
                let az = atan2(rd.x, rd.z);
                let da = abs(fract((az - lit.y) / 6.2831 + 0.5) - 0.5) * 6.2831;
                fl_term = vec3<f32>(0.62, 0.68, 1.0) * fl * (2.2 + 7.0 * exp(-da * da * 2.5)) * (0.4 + 0.6 * d);
            }
            let tau = d * dt * sigma;
            let a = 1.0 - exp(-tau);
            col += trans * (sun_term + amb_term + fl_term) * a;
            trans *= 1.0 - a;
            if trans < 0.02 { break; }
        }
    }
    if first < 0.0 {
        return vec4<f32>(0.0);
    }
    // far decks thin out gradually toward the 70 km cut-off instead of ending on a hard line
    let far_fade = 1.0 - smoothstep(22000.0, 68000.0, t0);
    return vec4<f32>(col, 1.0 - trans) * far_fade;
}

fn cloud_shadow_at(wp: vec3<f32>) -> f32 {
    let s = normalize(u.sun_dir.xyz);
    if s.y < 0.03 {
        return 1.0;
    }
    let w = wx();
    let slab = cloud_slab(w);
    let ymid = slab.x + slab.y * 0.35;
    let k = (ymid - wp.y) / max(s.y, 0.14);
    let cp = wp.xz + s.xz * k;
    let thr = cloud_thr(w.cover);
    let m = smoothstep(thr, thr + 0.16, cloud_map(cp, u.env_params.x));
    return 1.0 - m * mix(0.55, 0.28, w.cover * w.strat) * smoothstep(0.03, 0.2, s.y);
}

// ---- Precipitation: depth-layered screen-space rain streaks / snow flakes. A layer at metric depth z only shows on
// surfaces (or sky) farther than z, so near drops pass in front of far geometry and never over close objects. ----
fn rain_layer(frag: vec2<f32>, z: f32, t: f32, slant: f32, dens: f32, seed: f32) -> f32 {
    let f = 900.0;
    let w = 360.0 / z;
    let len = 1000.0 / z;
    let h = len * 3.4;
    var p = frag;
    p.x -= p.y * slant;
    p.y -= t * (9.0 * f / z);
    let cx = floor(p.x / w);
    let oy = hash21(vec2<f32>(cx, seed)) * h * 11.0;
    let py = p.y + oy;
    let cy = floor(py / h);
    let r = hash22(vec2<f32>(cx, cy) + vec2<f32>(seed * 3.1, seed * 1.7));
    if r.x > dens {
        return 0.0;
    }
    let lx = p.x - cx * w;
    let ly = py - cy * h;
    let xc = (0.15 + 0.7 * r.y) * w;
    let y0 = hash21(vec2<f32>(cx, cy) * 1.31 + seed) * max(h - len, 1.0);
    let s = (ly - y0) / len;
    if s < 0.0 || s > 1.0 {
        return 0.0;
    }
    let th = max(0.8, 11.0 / z);
    let across = smoothstep(th, 0.0, abs(lx - xc));
    return across * s * s * (1.0 - 0.6 * s);
}

fn snow_layer(frag: vec2<f32>, z: f32, t: f32, drift: f32, seed: f32) -> f32 {
    let w = 340.0 / z;
    var p = frag;
    p.y -= t * (1.5 * 900.0 / z);
    p.x -= t * drift * (900.0 / z);
    let c = floor(p / w);
    let r = hash22(c + vec2<f32>(seed * 5.1, seed * 2.3));
    if r.x > 0.50 {
        return 0.0;
    }
    var ctr = vec2<f32>(0.2 + 0.6 * r.y, 0.2 + 0.6 * hash21(c + seed));
    ctr.x += sin(t * 1.4 + r.y * 40.0) * 0.14;
    ctr.y += cos(t * 1.1 + r.x * 33.0) * 0.08;
    let d = length((fract(p / w) - ctr) * w);
    let rad = max(1.3, 26.0 / z);
    return smoothstep(rad, rad * 0.35, d);
}

fn flash_tint(f: f32) -> vec3<f32> {
    return vec3<f32>(0.62, 0.68, 1.0) * f;
}

fn apply_precip(rgb_in: vec3<f32>, frag: vec2<f32>, dist: f32) -> vec3<f32> {
    let w = wx();
    if w.precip < 0.01 {
        return rgb_in;
    }
    let t = u.env_params.x;
    let right = normalize(vec3<f32>(u.view_proj[0].x, u.view_proj[1].x, u.view_proj[2].x));
    let wv = wind_vel(w);
    let lat = wv.x * right.x + wv.y * right.z;
    let fl = lightning_now();
    let fogc = u.fog_color_density.rgb;
    let sheltered = clamp(u.cab_params.x, 0.0, 1.0);
    var rgb = rgb_in;
    if w.snow > 0.5 {
        let drift = clamp(lat * 0.18, -2.0, 2.0);
        var acc = 0.0;
        var zs = array<f32, 5>(3.5, 7.0, 14.0, 28.0, 56.0);
        for (var i = 0; i < 5; i = i + 1) {
            let z = zs[i];
            if dist > z {
                // sheltered camera (inside the cab glass): no flakes between the eye and the panes
                let shel = select(1.0, 1.0 - sheltered, z < 12.0);
                acc += snow_layer(frag, z, t, drift, f32(i) + 1.0) * shel * mix(1.0, 0.65, f32(i) / 4.0) * exp(-z * u.fog_color_density.w * 0.35);
            }
        }
        let flake_col = min(fogc * 2.2 + vec3<f32>(0.10), vec3<f32>(1.25));
        rgb = mix(rgb, flake_col, clamp(acc * 0.85, 0.0, 0.85));
    } else {
        let slant = clamp(lat / 9.0 * 0.9, -0.7, 0.7);
        var acc = 0.0;
        var zs = array<f32, 8>(2.4, 4.5, 8.0, 14.0, 26.0, 48.0, 92.0, 180.0);
        let dens = 0.92 * (0.55 + 0.45 * w.precip);
        for (var i = 0; i < 8; i = i + 1) {
            let z = zs[i];
            if dist > z {
                // nearer drops are bigger, faint, motion-blurred smears; far ones are thin sharp threads
                // sheltered camera (inside the cab glass): the near layers (between eye and panes) vanish; streaks beyond the
                // glass line stay visible, dimmed a touch by the pane
                let shel = select(1.0 + 0.7 * sheltered, 1.0 - sheltered, z < 12.0);
                acc += rain_layer(frag, z, t, slant, dens, f32(i) + 1.0) * shel * exp(-z * u.fog_color_density.w * 0.5) * mix(0.42, 0.30, f32(i) / 7.0) * select(1.0, 0.55, i == 0);
            }
        }
        // streaks are lit by the overcast sky (bright against dark backgrounds, faint against the bright sky), not painted white
        let bg_l = dot(rgb, vec3<f32>(0.3, 0.55, 0.15));
        let streak_col = fogc * (1.5 + 0.8 * clamp(1.0 - bg_l * 0.5, 0.0, 1.0)) + vec3<f32>(0.03, 0.04, 0.06) + flash_tint(fl) * 3.0;
        rgb = mix(rgb, streak_col, clamp(acc * w.precip * 1.1, 0.0, 0.62));
        // mist wash-out: contrast and saturation fall with depth in heavy rain
        let mist = (1.0 - exp(-dist * 0.00055)) * w.precip * 0.22 * (1.0 - 0.5 * sheltered * (1.0 - smoothstep(4.0, 14.0, dist)));
        let rl = dot(rgb, vec3<f32>(0.3, 0.55, 0.15));
        rgb = mix(rgb, mix(vec3<f32>(rl), fogc * 1.25, 0.55), mist);
        // distant rain curtain: faint vertically-streaked sheet that grows with depth
        if dist > 90.0 {
            let q = vec2<f32>(frag.x - frag.y * slant, frag.y - t * 60.0) * vec2<f32>(0.9, 0.035);
            let curtain = fbm4(q) * smoothstep(90.0, 600.0, dist);
            rgb = mix(rgb, fogc * 1.25, clamp(curtain * 0.30 * w.precip, 0.0, 0.3));
        }
    }
    return rgb;
}

// Raindrop ripples on standing water: rings expanding from random impact points + a tiny splash crown.
// xy = normal-space gradient, z = splash brightness
fn rain_ripples(p: vec2<f32>, t: f32, inten: f32) -> vec3<f32> {
    let cs = 0.85;
    let ip = floor(p / cs);
    var g = vec2<f32>(0.0);
    var sp = 0.0;
    for (var j = -1; j <= 1; j = j + 1) {
        for (var i = -1; i <= 1; i = i + 1) {
            let c = ip + vec2<f32>(f32(i), f32(j));
            let r = hash22(c + vec2<f32>(7.0, 2.0));
            let x = t * (0.6 + 0.6 * r.x) + r.y * 9.0;
            let cyc = floor(x);
            let life = x - cyc;
            let act = step(1.0 - inten * 0.9, hash21(c * 1.37 + cyc * 0.713));
            let ctr = (c + 0.15 + 0.7 * hash22(c + cyc * 3.1)) * cs;
            let dv = p - ctr;
            let d = length(dv);
            let rr = life * 0.34;
            let ring = exp(-pow((d - rr) / 0.032, 2.0));
            let amp = (1.0 - life) * (1.0 - life) * act;
            let ph = (d - rr) * 62.0;
            let dh = amp * ring * (-sin(ph) * 62.0 - 2.0 * (d - rr) / (0.032 * 0.032) * cos(ph));
            g += dv / max(d, 0.001) * dh;
            sp += act * exp(-d * d / 0.00045) * smoothstep(0.10, 0.0, life);
        }
    }
    return vec3<f32>(g * 0.0035, sp);
}

// Water droplets and runnels on a vertical glass pane. uv in metres (x along the pane, y up).
// n = lens-like normal offset, cover = water coverage (0..1), lens = vertical position inside a drop (-1 top .. 1 bottom),
// body = drop body mask (drops act as tiny inverting lenses; the caller paints the inverted sky / ground into them)
struct GlassOut {
    n: vec2<f32>,
    cover: f32,
    lens: f32,
    body: f32,
    rim: f32,
}

fn glass_drops(uv: vec2<f32>, t: f32, inten: f32) -> GlassOut {
    var o: GlassOut;
    var nrm = vec2<f32>(0.0);
    var cover = 0.0;
    var body_m = 0.0;
    var lens_y = 0.0;
    var rim_m = 0.0;
    // 1) large drops that slide with a trail (two overlapping grids so the pane never looks regular)
    for (var layer = 0; layer < 2; layer = layer + 1) {
        let cw = select(0.24, 0.17, layer == 1);
        let ch = select(0.34, 0.25, layer == 1);
        let uvl = uv + select(vec2<f32>(0.0), vec2<f32>(0.37, 0.11), layer == 1);
        let id = floor(uvl / vec2<f32>(cw, ch));
        let lp = (uvl / vec2<f32>(cw, ch) - id);
        let r = hash22(id + vec2<f32>(3.0 + f32(layer) * 5.0, 8.0));
        let r2 = hash21(id * 0.77 + 4.0 + f32(layer));
        if r.x < inten * 0.30 {
            // drops creep, pause, then slide a short way and leave a trail
            let tt = t * (0.010 + 0.016 * r.y) + r2;
            let ph = fract(tt);
            let slide = smoothstep(0.55, 0.62, ph) * (1.0 - smoothstep(0.62, 0.95, ph) * 0.0);
            let dy = 1.0 - (0.10 + 0.78 * (ph * ph * (3.0 - 2.0 * ph)) * (0.55 + 0.45 * slide));
            let cx = 0.5 + (r.y - 0.5) * 0.45 + sin(uvl.y * 40.0 + r2 * 6.0) * 0.012;
            let rad = (0.030 + 0.034 * r2) * select(1.0, 0.75, layer == 1);
            let dv = (lp - vec2<f32>(cx, dy)) * vec2<f32>(cw, ch);
            let dd = length(dv * vec2<f32>(1.0, 0.80));
            let rr = rad * 0.30;
            let body = smoothstep(rr, rr * 0.82, dd);
            if body > body_m {
                body_m = body;
                lens_y = clamp(dv.y / rr, -1.0, 1.0);
            }
            cover = max(cover, body);
            rim_m = max(rim_m, smoothstep(rr * 0.55, rr * 0.95, dd) * body);
            nrm += -dv / rr * body * 0.9;
            // thin trail left above the drop, with tiny satellite beads along it
            let above = lp.y - dy;
            let tr = smoothstep(0.0, 0.03, above) * (1.0 - smoothstep(0.1, 0.9, above))
                * smoothstep(0.0075, 0.0015, abs(lp.x - cx) * cw);
            cover = max(cover, tr * 0.5);
            nrm.x += (lp.x - cx) * cw * 80.0 * tr * 0.3;
        }
    }
    // 2) fine beads of water everywhere
    let fw = 0.055;
    let fid = floor(uv / fw);
    let fr = hash22(fid + vec2<f32>(11.0, 5.0));
    let fd = length((fract(uv / fw) - (0.2 + 0.6 * fr)) * fw);
    let frad = 0.0045 + 0.0075 * fr.x;
    let live = step(fr.y, inten * 0.50) * step(0.30, hash21(fid * 1.9));
    let bead = smoothstep(frad, frad * 0.5, fd) * live;
    cover = max(cover, bead);
    nrm += (fract(uv / fw) - (0.2 + 0.6 * fr)) * bead * 1.5;
    // finer mist droplets
    let mw = 0.021;
    let mid = floor(uv / mw);
    let mr = hash22(mid + vec2<f32>(5.0, 17.0));
    let md = length((fract(uv / mw) - (0.25 + 0.5 * mr)) * mw);
    let mist = smoothstep(0.0045, 0.002, md) * step(mr.y, inten * 0.55);
    cover = max(cover, mist * 0.8);
    nrm += (fract(uv / mw) - (0.25 + 0.5 * mr)) * mist * 1.0;
    // 3) thin sheet film
    cover = max(cover, 0.10 * inten);
    o.n = nrm * 0.7;
    o.cover = cover;
    o.lens = lens_y;
    o.body = body_m;
    o.rim = rim_m;
    return o;
}

// ============================= SHADOW PASS =============================
struct VertexIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

struct InstanceIn {
    @location(3) model_0: vec4<f32>,
    @location(4) model_1: vec4<f32>,
    @location(5) model_2: vec4<f32>,
    @location(6) model_3: vec4<f32>,
    @location(7) base_color_alpha: vec4<f32>,
    @location(8) emissive_rgb_str: vec4<f32>,
    @location(9) material_params: vec4<f32>,
    @location(10) tex_params: vec4<f32>,
};

// shadow passes get only the model matrix (culled per cascade on the CPU)
struct ShadowInstIn {
    @location(3) model_0: vec4<f32>,
    @location(4) model_1: vec4<f32>,
    @location(5) model_2: vec4<f32>,
    @location(6) model_3: vec4<f32>,
};

@vertex
fn vs_shadow(v: VertexIn, inst: ShadowInstIn) -> @builtin(position) vec4<f32> {
    let model = mat4x4<f32>(inst.model_0, inst.model_1, inst.model_2, inst.model_3);
    let wp = model * vec4<f32>(v.pos, 1.0);
    return u.light_view_proj * wp;
}

@vertex
fn vs_shadow_near(v: VertexIn, inst: ShadowInstIn) -> @builtin(position) vec4<f32> {
    let model = mat4x4<f32>(inst.model_0, inst.model_1, inst.model_2, inst.model_3);
    let wp = model * vec4<f32>(v.pos, 1.0);
    return u.light_view_proj_near * wp;
}

@vertex
fn vs_shadow_wide(v: VertexIn, inst: ShadowInstIn) -> @builtin(position) vec4<f32> {
    let model = mat4x4<f32>(inst.model_0, inst.model_1, inst.model_2, inst.model_3);
    let wp = model * vec4<f32>(v.pos, 1.0);
    return u.light_view_proj_wide * wp;
}

// ============================= SKY PASS =============================
struct SkyOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_sky(@builtin(vertex_index) vid: u32) -> SkyOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    var out: SkyOut;
    let p = pos[vid];
    // reversed Z: the sky sits at depth 0 (the far plane), where the depth buffer is cleared
    out.clip_pos = vec4<f32>(p, 0.0, 1.0);
    out.ndc = p;
    return out;
}

@fragment
fn fs_sky(in: SkyOut) -> @location(0) vec4<f32> {
    let world_far = u.inv_view_proj * vec4<f32>(in.ndc, 0.0, 1.0);
    let dir = normalize(world_far.xyz / world_far.w - u.cam_pos.xyz);
    let up = clamp(dir.y, -0.2, 1.0);
    let night = u.env_params.y;
    let day = 1.0 - night;
    let sun_dir = normalize(u.sun_dir.xyz);
    let sun_dot = max(dot(dir, sun_dir), 0.0);
    let twilight = clamp(1.0 - abs(sun_dir.y) * 3.0, 0.0, 1.0);
    let w = wx();
    let t = u.env_params.x;
    let fl = lightning(t).x * smoothstep(0.5, 0.95, w.storm);

    var sky = compute_sky_base(dir, sun_dir, night);

    // Twilight: warm glow hugging the horizon toward the sun, pink Belt of Venus on the anti-solar side
    if twilight > 0.01 {
        let az_sun = pow(max(dot(normalize(vec3<f32>(dir.x, 0.0, dir.z) + vec3<f32>(1e-4)), normalize(vec3<f32>(sun_dir.x, 0.0, sun_dir.z) + vec3<f32>(1e-4))), 0.0), 3.0);
        let band = exp(-max(dir.y, 0.0) * 7.0) * twilight * smoothstep(-0.15, 0.05, sun_dir.y);
        sky += vec3<f32>(1.05, 0.42, 0.14) * band * az_sun * 0.9 * (1.0 - w.cover * 0.6);
        let anti = pow(max(-dot(normalize(vec3<f32>(dir.x, 0.0, dir.z) + vec3<f32>(1e-4)), normalize(vec3<f32>(sun_dir.x, 0.0, sun_dir.z) + vec3<f32>(1e-4))), 0.0), 2.0);
        sky += vec3<f32>(0.55, 0.28, 0.40) * smoothstep(0.0, 0.18, dir.y) * (1.0 - smoothstep(0.18, 0.42, dir.y)) * anti * twilight * 0.30 * (1.0 - w.cover);
    }

    // Weather haze toward the horizon (fog weather: sky dissolves completely)
    let fog_sky = u.fog_color_density.xyz * (0.55 + 0.45 * smoothstep(-0.1, 0.5, sun_dir.y));
    let fogw = clamp((u.fog_color_density.w - 2.5e-4) / 9.0e-4, 0.0, 1.0);
    let haze_top = mix(0.08, 0.80, w.fog);
    sky = mix(sky, fog_sky, clamp(w.cover * w.strat * 0.55 * (1.0 - 0.7 * w.storm) + fogw * 0.85, 0.0, 0.95) * (1.0 - smoothstep(0.0, mix(0.35, 1.3, w.fog), up) * (1.0 - haze_top)));

    let cloudless = 1.0 - w.cover * 0.95;
    if sun_dir.y > -0.14 {
        // Sun disc with limb darkening, atmospheric-extinction tinted, tight glare + wide aureole
        let sun_c = sun_radiance(sun_dir.y, night) * 0.37 + u.sun_color.xyz * 0.15;
        let sun_disc = smoothstep(0.99955, 0.99985, sun_dot);
        let sun_glare = pow(sun_dot, 180.0) * 2.2 * day;
        let sun_halo = pow(sun_dot, 38.0) * 0.85 * day;
        let sun_bloom = pow(sun_dot, 6.0) * 0.30 * day;
        let sun_vis = (1.0 - fogw * 0.9) * smoothstep(-0.05, 0.04, sun_dir.y);
        sky += sun_c * (sun_disc * 14.0 + sun_glare + sun_halo + sun_bloom) * sun_vis;
    }

    if night > 0.35 && up > 0.0 {
        let star_vis = smoothstep(0.35, 0.85, night) * (1.0 - fogw) * (1.0 - w.cover * 0.5);
        let moon_dir = normalize(vec3<f32>(-sun_dir.x, max(-sun_dir.y, 0.28), -sun_dir.z));
        let moon_dot = max(dot(dir, moon_dir), 0.0);
        let moon_disc = smoothstep(0.9995, 0.9998, moon_dot);
        let moon_halo = pow(moon_dot, 72.0) * 0.36 + pow(moon_dot, 12.0) * 0.05;
        sky += vec3<f32>(0.85, 0.91, 1.0) * (moon_disc * 2.6 + moon_halo) * star_vis;

        // Two star populations (faint dense field + sparse bright magnitudes) on a rotating dome
        let ca = cos(t * 0.004);
        let sa = sin(t * 0.004);
        let dr = vec3<f32>(dir.x * ca - dir.z * sa, dir.y, dir.x * sa + dir.z * ca);
        for (var layer = 0; layer < 2; layer = layer + 1) {
            let sc = select(340.0, 160.0, layer == 1);
            let star_uv = dr.xz / (abs(dr.y) + 0.35) * sc + f32(layer) * 31.0;
            let star_cell = floor(star_uv);
            let star_val = hash21(star_cell);
            let thr = select(0.986, 0.9955, layer == 1);
            if star_val > thr {
                let sub = fract(star_uv) - vec2<f32>(0.5) + (hash22(star_cell + 4.0) - 0.5) * 0.4;
                let mag = (star_val - thr) / (1.0 - thr);
                let sd = smoothstep(0.30 + 0.12 * mag, 0.0, length(sub));
                let temp = hash21(star_cell + 9.1);
                let star_col = mix(vec3<f32>(1.0, 0.78, 0.60), vec3<f32>(0.68, 0.82, 1.0), temp);
                let twinkle = 0.65 + 0.35 * sin(t * 2.6 + star_val * 95.0);
                sky += star_col * star_vis * twinkle * sd * (0.9 + 2.4 * mag) * smoothstep(0.0, 0.22, up) * select(0.8, 1.6, layer == 1);
            }
        }
        // Milky Way band with dust lanes
        let mw_c = dot(dir, normalize(vec3<f32>(0.35, 0.55, 0.75)));
        let mwuv = dir.xz / (up + 0.4);
        let mw = exp(-mw_c * mw_c * 22.0) * (0.45 + 0.9 * fbm4(mwuv * 6.0)) * (1.0 - 0.5 * smoothstep(0.5, 0.75, fbm4(mwuv * 14.0 + 3.0)));
        sky += vec3<f32>(0.11, 0.125, 0.20) * mw * star_vis * smoothstep(0.03, 0.3, up) * 0.65;
    }

    // Layered volumetric-looking clouds: ray-marched slab (cumulus / stratus / cumulonimbus by weather), lit by the sun
    // with self-shadowing, powder darkening and silver lining; drifts with the wind. Sun and stars sit behind it.
    if dir.y > 0.003 {
        // white-noise start offset: fine-grained grain instead of the structured stripes interleaved-gradient
        // noise leaves without a temporal resolve
        let jit = fract(sin(dot(in.clip_pos.xy, vec2<f32>(12.9898, 78.233))) * 43758.5453);
        let cl = cloud_march(vec3<f32>(u.cam_pos.x, max(u.cam_pos.y, 0.0), u.cam_pos.z), dir, sun_dir, t, 72, jit, true);
        var ccol = cl.rgb;
        var ca2 = cl.a;
        // aerial perspective: distant cloud decks sink into the horizon haze
        let haze = compute_sky_base(vec3<f32>(dir.x, 0.02, dir.z), sun_dir, night) * 0.9 + fog_sky * (w.cover * 0.4 + fogw * 0.6);
        let far_f = 1.0 - smoothstep(0.015, 0.20, dir.y);
        ccol = mix(ccol, haze * ca2, far_f * 0.85);
        ca2 = ca2 * (1.0 - far_f * 0.25);
        sky = sky * (1.0 - ca2) + ccol;

        // High cirrus streaks (only in fair weather)
        let cir_p = (u.cam_pos.xz + dir.xz * (9000.0 / max(dir.y, 0.03))) * 0.00022 + vec2<f32>(t * 0.0012, 0.0);
        let cirrus_n = fbm4(cir_p * vec2<f32>(0.7, 3.2) + vec2<f32>(fbm4(cir_p * 1.3) * 0.8, 0.0));
        let cirrus_mask = smoothstep(0.52, 0.86, cirrus_n) * smoothstep(0.02, 0.2, dir.y) * 0.42 * (1.0 - w.cover) * (1.0 - ca2);
        let cirrus_col = mix(sun_radiance(sun_dir.y, night) * 0.16 + u.ambient_color.rgb * 0.5, u.ambient_color.rgb * 0.6, night);
        sky = mix(sky, cirrus_col, cirrus_mask);
    }

    // Lightning: flash illuminates the whole sky, a jagged forked bolt hangs from the cloud deck
    if fl > 0.001 {
        sky += vec3<f32>(0.34, 0.38, 0.62) * fl * (0.4 + 0.6 * smoothstep(0.0, 0.5, up)) * 0.9;
        let lg = lightning(t);
        if lg.z > 0.01 && dir.y > 0.0 {
            let az = atan2(dir.x, dir.z);
            let el = dir.y;
            let top = 0.42;
            let k = clamp(el / top, 0.0, 1.0);
            let wob = (noise2d(vec2<f32>(el * 22.0, lg.y * 3.0)) - 0.5) * 0.10 + (noise2d(vec2<f32>(el * 70.0, lg.y)) - 0.5) * 0.025;
            let bx = lg.y + wob * k;
            let da = abs(fract((az - bx) / 6.2831 + 0.5) - 0.5) * 6.2831;
            let core = exp(-da * da * 90000.0) + 0.4 * exp(-da * 160.0);
            let fork = exp(-pow((da - 0.02 * (1.0 - k) - (el - 0.15) * 0.15) * 700.0, 2.0)) * step(0.1, el) * step(el, 0.30);
            sky += vec3<f32>(0.80, 0.86, 1.0) * (core + fork * 0.7) * step(el, top) * lg.z * 5.0;
        }
    }

    // Multi-band Aurora Borealis
    if u.env_params.z > 0.04 && up > 0.05 {
        let auv = dir.xz / (up + 0.20);
        let swirl = fbm4(auv * 1.8 + vec2<f32>(t * 0.06, 0.0));
        let wave1 = sin(auv.x * 4.2 + t * 0.42 + swirl * 4.2);
        let wave2 = sin(auv.x * 7.5 - t * 0.28 + swirl * 2.8);
        let curtain = smoothstep(0.24, 0.96, wave1 * 0.7 + wave2 * 0.3)
            * smoothstep(0.05, 0.32, up)
            * (1.0 - smoothstep(0.42, 0.92, up));
        let aur_emerald = vec3<f32>(0.10, 0.96, 0.56);
        let aur_violet = vec3<f32>(0.55, 0.22, 0.98);
        let aur_col = mix(aur_emerald, aur_violet, clamp(swirl * 1.3 - 0.2, 0.0, 1.0));
        sky += aur_col * curtain * u.env_params.z * 1.35 * cloudless;
    }

    sky = apply_precip(sky, in.clip_pos.xy, 1.0e9);

    // Linear HDR radiance (tone-mapped + bloomed in post.wgsl)
    return vec4<f32>(max(sky, vec3<f32>(0.0)), 1.0);
}

fn interleaved_gradient(p: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2<f32>(0.06711056, 0.00583715))));
}

// ============================= WORLD PASS =============================
struct WorldOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) base_color_alpha: vec4<f32>,
    @location(4) emissive_rgb_str: vec4<f32>,
    @location(5) material_params: vec4<f32>,
    @location(6) tex_params: vec4<f32>,
    @location(7) model_dim: vec2<f32>,
    @location(8) obj_pos: vec3<f32>,
    @location(9) obj_n: vec3<f32>,
};

@vertex
fn vs_world(v: VertexIn, inst: InstanceIn) -> WorldOut {
    let model = mat4x4<f32>(inst.model_0, inst.model_1, inst.model_2, inst.model_3);
    let wp = model * vec4<f32>(v.pos, 1.0);
    // Exact inverse-transpose (cofactor) normal matrix so non-uniformly scaled meshes shade accurately
    let c0 = cross(inst.model_1.xyz, inst.model_2.xyz);
    let c1 = cross(inst.model_2.xyz, inst.model_0.xyz);
    let c2 = cross(inst.model_0.xyz, inst.model_1.xyz);
    let inv_det = 1.0 / max(abs(dot(inst.model_0.xyz, c0)), 1e-6);
    let nmat = mat3x3<f32>(c0 * inv_det, c1 * inv_det, c2 * inv_det);
    var out: WorldOut;
    out.world_pos = wp.xyz;
    out.world_normal = normalize(nmat * v.normal);
    out.uv = v.uv;
    out.clip_pos = u.view_proj * wp;
    out.base_color_alpha = inst.base_color_alpha;
    out.emissive_rgb_str = inst.emissive_rgb_str;
    out.material_params = inst.material_params;
    out.tex_params = inst.tex_params;
    // exact box dimensions (x width, z length) for scaled unit boxes: stable pavement coordinates (derivative-based ones jitter far away)
    out.model_dim = vec2<f32>(length(inst.model_0.xyz), length(inst.model_2.xyz));
    out.obj_pos = v.pos;
    out.obj_n = v.normal;
    return out;
}

// 16-tap Poisson disk comparison filter; `dz` = receiver-plane depth slope per shadow-map uv (0 = none)
fn shadow_disk(tex: texture_depth_2d, uv: vec2<f32>, z: f32, radius: f32, dz: vec2<f32>) -> f32 {
    let offsets = array<vec2<f32>, 16>(
        vec2<f32>(-0.9420, -0.3990), vec2<f32>( 0.9455, -0.7689),
        vec2<f32>(-0.0941, -0.9293), vec2<f32>( 0.3449,  0.2938),
        vec2<f32>(-0.9158,  0.4577), vec2<f32>(-0.8154, -0.8791),
        vec2<f32>(-0.3827,  0.2767), vec2<f32>( 0.9748,  0.7564),
        vec2<f32>( 0.4432, -0.9751), vec2<f32>( 0.5374, -0.4737),
        vec2<f32>(-0.2649, -0.4189), vec2<f32>( 0.7919,  0.1909),
        vec2<f32>(-0.2418,  0.9970), vec2<f32>(-0.8140,  0.9143),
        vec2<f32>( 0.1998,  0.7864), vec2<f32>( 0.1438, -0.1410),
    );
    var sum = 0.0;
    for (var i = 0; i < 16; i = i + 1) {
        let o = offsets[i] * radius;
        let suv = clamp(uv + o, vec2<f32>(0.001), vec2<f32>(0.999));
        sum += textureSampleCompareLevel(tex, s_shadow, suv, z + dot(o, dz));
    }
    return sum * 0.0625;
}

fn shadow_disk_layer(layer: i32, uv: vec2<f32>, z: f32, radius: f32, dz: vec2<f32>) -> f32 {
    let offsets = array<vec2<f32>, 16>(
        vec2<f32>(-0.9420, -0.3990), vec2<f32>( 0.9455, -0.7689),
        vec2<f32>(-0.0941, -0.9293), vec2<f32>( 0.3449,  0.2938),
        vec2<f32>(-0.9158,  0.4577), vec2<f32>(-0.8154, -0.8791),
        vec2<f32>(-0.3827,  0.2767), vec2<f32>( 0.9748,  0.7564),
        vec2<f32>( 0.4432, -0.9751), vec2<f32>( 0.5374, -0.4737),
        vec2<f32>(-0.2649, -0.4189), vec2<f32>( 0.7919,  0.1909),
        vec2<f32>(-0.2418,  0.9970), vec2<f32>(-0.8140,  0.9143),
        vec2<f32>( 0.1998,  0.7864), vec2<f32>( 0.1438, -0.1410),
    );
    var sum = 0.0;
    for (var i = 0; i < 16; i = i + 1) {
        let o = offsets[i] * radius;
        let suv = clamp(uv + o, vec2<f32>(0.001), vec2<f32>(0.999));
        sum += textureSampleCompareLevel(t_shadow_xtra, s_shadow, suv, layer, z + dot(o, dz));
    }
    return sum * 0.0625;
}

// receiver-plane depth slope d(depth)/d(uv) from the screen-space derivatives of a shadow coordinate, clamped
fn receiver_dz(ddx: vec3<f32>, ddy: vec3<f32>, dz_max: f32) -> vec2<f32> {
    let det = ddx.x * ddy.y - ddx.y * ddy.x;
    var dz = vec2<f32>(0.0);
    if abs(det) > 1e-14 {
        dz = vec2<f32>(ddy.y * ddx.z - ddx.y * ddy.z, ddx.x * ddy.z - ddy.x * ddx.z) / det;
    }
    return clamp(dz, vec2<f32>(-dz_max), vec2<f32>(dz_max));
}

// Sun shadow: the near cascade (72 m round the eye, a few cm per texel, receiver-plane depth bias so it needs only a
// centimetre-scale constant bias) where the point is inside it, blended at its rim into the far cascade (1.56 km round
// the tower / view, u.cam_pos.w = 1 / its size), and that at its rim into the wide cascade (6 km ahead of the view, a few
// m per texel: aircraft, hangars and terminals out to the far runway ends and the approaches).
fn sample_shadow_pcf(world_pos: vec3<f32>, n_dot_l: f32) -> f32 {
    // derivatives first, while control flow is still uniform
    let nclip = u.light_view_proj_near * vec4<f32>(world_pos, 1.0);
    let nsc = vec3<f32>(nclip.x * 0.5 + 0.5, 0.5 - nclip.y * 0.5, nclip.z);
    let ddx = dpdx(nsc);
    let ddy = dpdy(nsc);
    let wclip = u.light_view_proj_wide * vec4<f32>(world_pos, 1.0);
    let wsc = vec3<f32>(wclip.x * 0.5 + 0.5, 0.5 - wclip.y * 0.5, wclip.z);
    let wddx = dpdx(wsc);
    let wddy = dpdy(wsc);
    let tanv = clamp(sqrt(max(1.0 - n_dot_l * n_dot_l, 0.0)) / max(n_dot_l, 0.08), 0.0, 6.0);

    var near_w = 0.0;
    var near_v = 1.0;
    if u.shadow_near.w > 0.5 {
        let edge = min(min(nsc.x, 1.0 - nsc.x), min(nsc.y, 1.0 - nsc.y));
        near_w = smoothstep(0.015, 0.09, edge) * select(0.0, 1.0, nsc.z >= 0.0 && nsc.z <= 1.0);
        if near_w > 0.0 {
            // receiver plane: solve d(depth)/d(uv) from the screen-space derivatives (clamped at silhouettes)
            let dz = receiver_dz(ddx, ddy, 6.0 * u.shadow_near.z / (u.shadow_near.x * (1.0 / u.shadow_near.y)) ); // 6:1
            let bias = (0.012 + u.shadow_near.z * 0.6 * tanv) * u.shadow_near.y;
            near_v = shadow_disk_layer(0, nsc.xy, nsc.z - bias, u.shadow_near.x * 1.7, dz);
        }
    }
    if near_w >= 0.999 {
        return near_v;
    }

    let light_clip = u.light_view_proj * vec4<f32>(world_pos, 1.0);
    let proj = light_clip.xyz / max(light_clip.w, 0.0001);
    let shadow_uv = vec2<f32>(proj.x * 0.5 + 0.5, 0.5 - proj.y * 0.5);
    let in_bounds = shadow_uv.x >= 0.02 && shadow_uv.x <= 0.98 && shadow_uv.y >= 0.02 && shadow_uv.y <= 0.98 && proj.z >= 0.0 && proj.z <= 1.0;
    var far_v = 1.0;
    var far_w = 0.0;
    if in_bounds {
        let texel = clamp(u.cam_pos.w, 0.0001, 0.002) * 2.1;
        let bias = max(0.0010 * (1.0 - n_dot_l), 0.00028);
        far_v = shadow_disk(t_shadow, shadow_uv, proj.z - bias, texel, vec2<f32>(0.0));
        far_w = smoothstep(0.0, 0.12, min(min(shadow_uv.x, 1.0 - shadow_uv.x), min(shadow_uv.y, 1.0 - shadow_uv.y)));
    }
    var wide_v = 1.0;
    if far_w < 0.999 && u.shadow_wide.w > 0.5 {
        let wedge = min(min(wsc.x, 1.0 - wsc.x), min(wsc.y, 1.0 - wsc.y));
        if wedge > 0.0 && wsc.z >= 0.0 && wsc.z <= 1.0 {
            let dz = receiver_dz(wddx, wddy, 4.0 * u.shadow_wide.z / (u.shadow_wide.x * (1.0 / u.shadow_wide.y)));
            let bias = (0.35 + u.shadow_wide.z * 0.8 * tanv) * u.shadow_wide.y;
            let v = shadow_disk_layer(1, wsc.xy, wsc.z - bias, u.shadow_wide.x * 1.4, dz);
            wide_v = mix(1.0, v, smoothstep(0.0, 0.08, wedge));
        }
    }
    far_v = mix(wide_v, far_v, far_w);
    return mix(far_v, near_v, near_w);
}

// Screen-space derivative cotangent frame for exact tangent->world normal mapping without vertex tangents
fn perturb_normal(base_n: vec3<f32>, view_vec: vec3<f32>, uv: vec2<f32>, map_xy: vec2<f32>, str_val: f32) -> vec3<f32> {
    let tn = vec3<f32>(map_xy.x * str_val, map_xy.y * str_val, 1.0);
    let dp1 = dpdx(-view_vec);
    let dp2 = dpdy(-view_vec);
    let duv1 = dpdx(uv);
    let duv2 = dpdy(uv);
    let dp2perp = cross(dp2, base_n);
    let dp1perp = cross(base_n, dp1);
    let t_dir = dp2perp * duv1.x + dp1perp * duv2.x;
    let b_dir = dp2perp * duv1.y + dp1perp * duv2.y;
    let invmax = inverseSqrt(max(dot(t_dir, t_dir), dot(b_dir, b_dir)) + 1e-8);
    let tbn = mat3x3<f32>(t_dir * invmax, b_dir * invmax, base_n);
    return normalize(tbn * tn);
}

// Same cotangent frame, but from derivatives taken earlier in uniform control flow (usable inside branches)
fn perturb_normal_d(base_n: vec3<f32>, dp1: vec3<f32>, dp2: vec3<f32>, duv1: vec2<f32>, duv2: vec2<f32>, map_xy: vec2<f32>, str_val: f32) -> vec3<f32> {
    let tn = vec3<f32>(map_xy.x * str_val, map_xy.y * str_val, 1.0);
    let dp2perp = cross(dp2, base_n);
    let dp1perp = cross(base_n, dp1);
    let t_dir = dp2perp * duv1.x + dp1perp * duv2.x;
    let b_dir = dp2perp * duv1.y + dp1perp * duv2.y;
    let invmax = inverseSqrt(max(dot(t_dir, t_dir), dot(b_dir, b_dir)) + 1e-8);
    let tbn = mat3x3<f32>(t_dir * invmax, b_dir * invmax, base_n);
    return normalize(tbn * tn);
}

fn ggx_spec(ndoth: f32, ndotv: f32, ndotl: f32, rough: f32, f0: vec3<f32>) -> vec3<f32> {
    let a = rough * rough;
    let a2 = a * a;
    let denom = ndoth * ndoth * (a2 - 1.0) + 1.0;
    let d = a2 / max(3.14159 * denom * denom, 0.0001);
    let f = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - ndoth, 5.0);
    let k = (rough + 1.0) * (rough + 1.0) * 0.125;
    let gv = ndotv / (ndotv * (1.0 - k) + k);
    let gl = ndotl / (ndotl * (1.0 - k) + k);
    return (d * f * gv * gl) / max(4.0 * ndotv * ndotl, 0.001);
}

struct WaterOut {
    n: vec3<f32>,
    albedo: vec3<f32>,
    rough: f32,
    foam: f32,
}

// Water fraction of the baked land-cover raster around a world point: x = mean within ~45 m, y = ~140 m, z = ~420 m.
// Gives every shoreline fragment a distance-to-shore / depth proxy (shallows, foam, tidal flats) without extra geometry.
fn lc_water_at(p: vec2<f32>) -> f32 {
    let uv = p / max(2.0 * u.geo_params.x, 1.0) + vec2<f32>(0.5);
    return textureSampleLevel(t_landcover, s_albedo, clamp(uv, vec2<f32>(0.001), vec2<f32>(0.999)), 0.0).g;
}
fn shore_ctx(p: vec2<f32>) -> vec3<f32> {
    let d = array<vec2<f32>, 4>(vec2<f32>(0.92, 0.38), vec2<f32>(-0.38, 0.92), vec2<f32>(-0.92, -0.38), vec2<f32>(0.38, -0.92));
    var a = 0.0;
    var b = 0.0;
    var c = 0.0;
    for (var i = 0; i < 4; i = i + 1) {
        a += lc_water_at(p + d[i] * 45.0);
        b += lc_water_at(p + d[i] * 140.0 + d[(i + 1) % 4] * 30.0);
        c += lc_water_at(p + d[i] * 420.0 + d[(i + 2) % 4] * 90.0);
    }
    return vec3<f32>(a, b, c) * 0.25;
}

// Signed distance to the shoreline (m): + out over the water, - inland. Half the land-cover resolution, bilinear,
// so the coast it describes is smooth rather than stair-stepped on the 2.9 m land-cover texels.
fn shore_s(p: vec2<f32>) -> vec2<f32> {
    let uv = p / max(2.0 * u.geo_params.x, 1.0) + vec2<f32>(0.5);
    return textureSampleLevel(t_shore, s_albedo, clamp(uv, vec2<f32>(0.0005), vec2<f32>(0.9995)), 0.0).rg;
}
fn shore_d(p: vec2<f32>) -> f32 {
    return shore_s(p).x;
}

struct Surf {
    slope: vec2<f32>, // wave slope to add to the water normal
    crest: f32,       // 0..1 wave height on the crests (sub-surface brightening)
    foam: f32,        // whitewater / foam cover on the water
    run: f32,         // swash front right now (m inland of the waterline)
    run_max: f32,     // furthest run-up (m inland): the wet band
    up: f32,          // 1 while the swash runs up (bubbly front), fading as it drains back
    energy: f32,
}

// Surf zone. Wave fronts follow the shoreline-distance iso-lines (refracted parallel to the coast) and travel
// shoreward; two trains of different length and period beat into sets. Every crest breaks along its own
// stretches of the shore. Inside the break line the crest turns into a whitewater bore trailing foam; at the
// waterline each bore of the long train runs up the land as a swash sheet and drains back. Energy follows the
// wind (calm-bay ripples to storm surf), how far the wind blows onshore, and the fetch (open bay vs a pond).
// `gd` = unit gradient of the shore distance (points offshore), `fetch` = water fraction within ~420 m.
fn surf_at(p: vec2<f32>, d: f32, gd: vec2<f32>, dist: f32, fetch: f32) -> Surf {
    var o: Surf;
    let t = u.env_params.x;
    let w = wx();
    let wd = normalize(wind_vel(w) + vec2<f32>(1e-4, 0.0));
    let wind = 0.55 + w.rain * 0.55 + w.storm * 1.5 - w.fog * 0.25 + w.snow * 0.2;
    let onshore = dot(wd, -gd);
    // a bay always carries some chop and swell from across it; onshore wind and storms build real surf. `fetch`
    // right at a straight coast is ~0.5 (half the ring is land), a pond or a narrow channel far less
    let fetch_k = mix(0.35, 1.0, smoothstep(0.12, 0.5, fetch));
    let e = clamp((0.45 + 0.85 * wind * mix(0.65, 1.15, smoothstep(-0.4, 0.6, onshore))) * fetch_k, 0.12, 2.6);
    o.energy = e;
    let px = dist * 0.0017;
    let wob = vfbm(p * 0.016 + vec2<f32>(7.0, 3.0)) * 2.4;
    // break line (m offshore), wandering along the shore and moving out with bigger waves
    let db = (5.0 + 6.0 * e) * (0.65 + 0.7 * vn(p * 0.021 + vec2<f32>(1.0, 9.0)));
    var slope = vec2<f32>(0.0);
    var crest = 0.0;
    var foam = 0.0;
    let lam = array<f32, 2>(12.5, 8.0);
    let per = array<f32, 2>(3.1, 2.3);
    let amp0 = array<f32, 2>(1.0, 0.55);
    for (var i = 0; i < 2; i = i + 1) {
        let fi = f32(i);
        let ph = d / lam[i] + t / per[i] + wob * (1.0 - 0.4 * fi) + fi * 0.37;
        let wid = floor(ph);
        let wv = fract(ph);
        let seg = smoothstep(0.28, 0.62, vn(p * 0.024 + vec2<f32>(wid * 7.31 + fi * 3.0, wid * 3.17)));
        // shoaling: waves grow toward the break line, then lose height as a bore
        let shoal = smoothstep(75.0, 12.0, d) * (1.0 + 0.7 * smoothstep(db * 2.5, db, d)) * mix(0.55, 1.0, smoothstep(-1.0, db, d));
        let a = 0.16 * e * amp0[i] * shoal * mix(0.55, 1.0, seg);
        // profile over one wavelength (wv grows offshore): steep shoreward face up to the crest at 0.18, long back
        let u1 = clamp(wv / 0.18, 0.0, 1.0);
        let u2 = clamp((wv - 0.18) / 0.82, 0.0, 1.0);
        let hw = u1 * u1 * (3.0 - 2.0 * u1) * (1.0 - u2 * u2 * (3.0 - 2.0 * u2));
        let dhdw = select(-6.0 * u2 * (1.0 - u2) / 0.82, 6.0 * u1 * (1.0 - u1) / 0.18, wv < 0.18);
        // waves shorter than ~3 px fade into the mean surface (no aliasing from the tower 1-3 km away)
        let lod = 1.0 - smoothstep(lam[i] * 0.10, lam[i] * 0.30, px);
        slope += gd * (a * dhdw / lam[i]) * lod;
        crest = max(crest, hw * smoothstep(75.0, 12.0, d) * mix(0.5, 1.0, seg) * lod * amp0[i]);
        // whitewater: the crest spills at the break line, inside it a bore with a foam trail behind it
        let brk = smoothstep(db * 1.6, db * 0.9, d) * seg;
        let bore = smoothstep(db * 1.05, db * 0.45, d) * mix(0.45, 0.9, seg);
        let spill = smoothstep(0.06, 0.16, wv) * (1.0 - smoothstep(0.20, 0.34, wv));
        let trail = smoothstep(0.03, 0.12, wv) * (1.0 - smoothstep(0.18, 0.78, wv));
        let f_i = (spill * brk + trail * bore * 0.85) * amp0[i];
        let mean_f = (0.10 * brk + 0.30 * bore * 0.85) * amp0[i];
        foam = max(foam, mix(mean_f, f_i, lod));
        if i == 0 {
            // swash of the long train: a bore reaches the waterline when the crest phase there passes 0.18
            let ph0 = t / per[0] + wob - 0.18;
            let tau = fract(ph0);
            let sseg = smoothstep(0.28, 0.62, vn(p * 0.024 + vec2<f32>((floor(ph0) + 0.0) * 7.31, (floor(ph0) + 0.0) * 3.17 + 0.0)));
            o.run_max = (0.9 + 2.0 * e) * (0.6 + 0.8 * vn(p * 0.05 + vec2<f32>(4.0, 2.0)));
            o.run = o.run_max * sin(3.14159 * min(tau / 0.78, 1.0)) * mix(0.35, 1.0, sseg);
            o.up = 1.0 - smoothstep(0.30, 0.55, tau);
        }
    }
    // thin persistent foam line hugging the waterline
    let edge = (1.0 - smoothstep(0.0, 2.0 + 1.2 * e, d)) * smoothstep(-1.2, 0.0, d);
    foam = max(foam, edge * 0.5);
    // lacy texture carried shoreward with the bores: holes and streaks rather than flat white paint
    let adv = p + gd * (t * 4.0);
    let lace_n = vn(adv * 0.9) * 0.55 + vn(adv * 3.1 + vec2<f32>(5.0, 1.0)) * 0.30 + vn(p * 9.0) * 0.15;
    let lace = mix(0.62, smoothstep(0.28, 0.68, lace_n), 1.0 - smoothstep(0.12, 0.5, px));
    o.foam = clamp(foam * lace * 1.6 * smoothstep(0.05, 0.5, e), 0.0, 0.95);
    o.slope = slope * (1.0 - smoothstep(1500.0, 3200.0, dist));
    o.crest = crest;
    return o;
}

// Ocean / bay surface: a directional wave spectrum (dispersive deep-water waves around the wind direction, each with
// its own heading and phase so nothing repeats), summed analytically for height + slope. Waves too small for the
// pixel footprint fade out into extra roughness instead of aliasing. Wind-driven weather raises amplitude, chop and
// whitecaps; colour is murky bay green-blue with sub-surface brightening on the crests.
fn water_surface(p: vec2<f32>, dist: f32) -> WaterOut {
    var o: WaterOut;
    let t = u.env_params.x;
    let wxn = wx();
    let wd = normalize(wind_vel(wxn));
    let wind = 0.55 + wxn.rain * 0.55 + wxn.storm * 1.5 + wxn.fog * (-0.25) + wxn.snow * 0.2;
    var h = 0.0;
    var slope = vec2<f32>(0.0);
    var vr = 0.0;
    // Pixel footprint for the wave filter. At a grazing angle one pixel covers far more water along the view than
    // across it (g_px holds that stretched axis); filtering by distance alone left waves 10-40x below the pixel in
    // the spectrum, which showed up as white per-pixel speckle over the whole bay. Use the geometric mean of the
    // two axes (still keeps the streaky glitter real water has at grazing angles), as an equivalent distance.
    let px_iso = dist * 0.0017;
    let fdist = sqrt(max(g_px, px_iso) * px_iso) / 0.0017;
    // gentle domain warp keeps crests from forming straight rails
    let warp = vec2<f32>(noise2d(p * 0.013 + vec2<f32>(t * 0.02, 0.0)), noise2d(p * 0.013 + vec2<f32>(5.0, t * 0.02))) - vec2<f32>(0.5);
    let q = p + warp * 14.0;
    var lam = 46.0;
    for (var i = 0; i < 10; i = i + 1) {
        let fi = f32(i);
        let ang = (hash21(vec2<f32>(fi, 3.17)) - 0.5) * (1.7 + 0.15 * fi);
        let ca = cos(ang);
        let sa = sin(ang);
        let dir = vec2<f32>(wd.x * ca - wd.y * sa, wd.x * sa + wd.y * ca);
        let k = 6.2831853 / lam;
        let om = sqrt(9.81 * k);
        let ph = hash21(vec2<f32>(fi, 8.9)) * 6.2831853;
        let amp = 0.0052 * lam * wind * (0.55 + 0.45 * hash21(vec2<f32>(fi, 1.9)));
        let fade = smoothstep(fdist * 0.0075, fdist * 0.022, lam);
        let arg = dot(dir, q) * k - om * t + ph;
        // peaked crests (trochoid-like): sharpen the sine slightly
        let sv = sin(arg);
        let cv = cos(arg);
        h += amp * fade * (sv + 0.18 * sin(2.0 * arg));
        slope += dir * amp * k * fade * (cv + 0.36 * cos(2.0 * arg));
        vr += pow(amp * k, 2.0) * (1.0 - fade) * 0.5;
        lam = lam * 0.64;
    }
    // capillary ripples and wind-streak chop (finite-difference of a cheap noise, close range only)
    let cap_f = 1.0 - smoothstep(6.0, 110.0, fdist);
    let e = 0.06;
    let cp = p * 2.3 + vec2<f32>(t * 0.9, -t * 0.55) * wd;
    let c0 = noise2d(cp);
    let cx = (noise2d(cp + vec2<f32>(e, 0.0)) - c0) / e;
    let cz = (noise2d(cp + vec2<f32>(0.0, e)) - c0) / e;
    slope += vec2<f32>(cx, cz) * 0.014 * cap_f * (0.5 + wind);
    vr += (1.0 - cap_f) * 0.0006 * (0.5 + wind);
    // distance LOD: far water averages its sub-pixel slopes toward the mean surface (no sparkly aliasing); gust patches
    // of wind-roughened water ("cat's paws") break up the sky-mirror at long range the way real bays do
    slope *= mix(1.0, 0.28, smoothstep(120.0, 2800.0, dist));
    let gust_n = fbm4(p * 0.0024 + vec2<f32>(t * 0.006, 1.7));
    let gust = smoothstep(0.38, 0.68, gust_n);
    o.n = normalize(vec3<f32>(-slope.x, 1.0, -slope.y));
    // colour: murky bay water; brighter, greener sub-surface scatter on crests and in shallow-looking patches
    let depth_mix = smoothstep(0.35, 0.7, fbm4(p * 0.0035 + vec2<f32>(2.0, 6.0)));
    let deep_c = vec3<f32>(0.016, 0.070, 0.115);
    let mid_c = vec3<f32>(0.040, 0.150, 0.170);
    var wc = mix(deep_c, mid_c, depth_mix * 0.75);
    let hmax = 0.0052 * 46.0 * wind * 1.4;
    let crest = clamp(h / max(hmax, 0.01) * 0.5 + 0.5, 0.0, 1.0);
    wc = mix(wc, wc * 1.9 + vec3<f32>(0.012, 0.045, 0.040), smoothstep(0.55, 1.0, crest) * 0.55);
    // whitecaps: only where the wind is strong, on the steepest crest tops, breaking up with noise
    let wcap = clamp((wind - 0.9) * 0.9, 0.0, 1.0);
    let foam_n = noise2d(p * 0.7 + vec2<f32>(t * 0.4, 0.0)) * 0.6 + noise2d(p * 2.1 - vec2<f32>(0.0, t * 0.5)) * 0.4;
    let foam = wcap * smoothstep(0.80, 0.97, crest + (foam_n - 0.5) * 0.35) * (1.0 - smoothstep(300.0, 2000.0, dist));
    wc = mix(wc, vec3<f32>(0.80, 0.84, 0.85), foam * 0.85);
    o.foam = foam;
    o.albedo = wc;
    let r0 = mix(0.045, 0.17, smoothstep(400.0, 4000.0, dist));
    o.rough = clamp(sqrt(r0 * r0 + vr * 2.2) + gust * 0.085 * (0.5 + wind) + foam * 0.45, 0.03, 0.62);
    o.albedo = mix(o.albedo, o.albedo * vec3<f32>(0.80, 0.92, 0.95), gust * 0.6);
    return o;
}

// ---------------- Material-detail helpers: integer-hash noise (stable at any world offset), footprint LOD ----------------
// Approximate metric footprint of one pixel at the current fragment; detail finer than this is faded out (no shimmer)
var<private> g_px: f32 = 0.01;
// Wet / lacquer clear-coat lobe: x = strength, y = roughness
var<private> g_coat: vec2<f32> = vec2<f32>(0.0, 0.08);
// Vegetation translucency / sheen weight
var<private> g_veg: f32 = 0.0;
// Procedural micro-slope added to the shading normal (xz components)
var<private> g_dn: vec2<f32> = vec2<f32>(0.0, 0.0);
// Retro-reflective glass-bead / aggregate glint energy
var<private> g_spark: f32 = 0.0;
// Pavement kind of the current fragment (-1 = not pavement); used for reflected airfield lighting
var<private> g_kind: i32 = -1;
var<private> g_dimT: f32 = 1.0;
var<private> g_dimB: f32 = 1.0;

fn pcg_u(v: u32) -> u32 {
    let s = v * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}
fn vh(p: vec2<f32>) -> f32 {
    let i = vec2<i32>(floor(p));
    return f32(pcg_u(u32(i.x) + pcg_u(u32(i.y)))) * (1.0 / 4294967295.0);
}
fn vh3(p: vec3<f32>) -> f32 {
    let i = vec3<i32>(floor(p));
    return f32(pcg_u(u32(i.x) + pcg_u(u32(i.y) + pcg_u(u32(i.z))))) * (1.0 / 4294967295.0);
}
fn vn(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    return mix(mix(vh(i), vh(i + vec2<f32>(1.0, 0.0)), w.x), mix(vh(i + vec2<f32>(0.0, 1.0)), vh(i + vec2<f32>(1.0, 1.0)), w.x), w.y);
}
fn vn3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    let a = mix(mix(vh3(i), vh3(i + vec3<f32>(1.0, 0.0, 0.0)), w.x), mix(vh3(i + vec3<f32>(0.0, 1.0, 0.0)), vh3(i + vec3<f32>(1.0, 1.0, 0.0)), w.x), w.y);
    let b = mix(mix(vh3(i + vec3<f32>(0.0, 0.0, 1.0)), vh3(i + vec3<f32>(1.0, 0.0, 1.0)), w.x), mix(vh3(i + vec3<f32>(0.0, 1.0, 1.0)), vh3(i + vec3<f32>(1.0, 1.0, 1.0)), w.x), w.y);
    return mix(a, b, w.z);
}
fn vfbm(p_in: vec2<f32>) -> f32 {
    var p = p_in;
    var v = 0.0;
    var a = 0.5;
    for (var i = 0; i < 4; i = i + 1) {
        v += a * vn(p);
        p = vec2<f32>(p.x * 0.8 - p.y * 0.6, p.x * 0.6 + p.y * 0.8) * 2.07 + vec2<f32>(5.3, 9.1);
        a *= 0.5;
    }
    return v / 0.9375;
}
// Fade factor for detail whose feature size is `feature_m` metres
fn dfade(feature_m: f32) -> f32 {
    return 1.0 - smoothstep(feature_m * 0.30, feature_m * 1.15, g_px);
}
// Anti-aliased line coverage: signed-free distance `d` (m) to a line of full width `w` (m)
fn aaline(d: f32, w: f32) -> f32 {
    let we = max(w, g_px * 1.4);
    return (1.0 - smoothstep(we * 0.35, we * 0.65, d)) * min(1.0, w / we + 0.12 * (1.0 - dfade(w * 2.0)));
}
fn rot2(p: vec2<f32>, a: f32) -> vec2<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec2<f32>(p.x * c - p.y * s, p.x * s + p.y * c);
}

// ---------------- Procedural land cover: farmland patchwork, hedgerows, rural roads, forests, mowed airfield ----------------
// The real-data terrain mesh's material (geomesh.rs): base colour, ground texture layer 1 at 100 m per repeat, blended 0.6
const TERRAIN_RGB: vec3<f32> = vec3<f32>(0.24, 0.34, 0.21);
const TERRAIN_TEX_BLEND: f32 = 0.6;

struct TerrTex {
    a: vec4<f32>,
    p: vec4<f32>,
}

// The terrain's ground texture at world position p, with the same anti-tiling as the generic texture path, for surfaces
// that must blend seamlessly into the terrain (the grass verges along pavements). dpx / dpy: screen derivatives of p.
fn terrain_tex(p: vec2<f32>, dpx: vec2<f32>, dpy: vec2<f32>, dist: f32) -> TerrTex {
    let uv = p * 0.01;
    let dx = dpx * 0.01;
    let dy = dpy * 0.01;
    var a = textureSampleGrad(t_albedo, s_albedo, uv, 1, dx, dy);
    var pb = textureSampleGrad(t_pbr, s_albedo, uv, 1, dx, dy);
    if dist < 900.0 {
        let ang = 1.13;
        let uv2 = rot2(uv, ang) * 0.87 + vec2<f32>(0.37, 0.71);
        let a2 = textureSampleGrad(t_albedo, s_albedo, uv2, 1, rot2(dx, ang) * 0.87, rot2(dy, ang) * 0.87);
        var p2 = textureSampleGrad(t_pbr, s_albedo, uv2, 1, rot2(dx, ang) * 0.87, rot2(dy, ang) * 0.87);
        let nxy = rot2(p2.xy * 2.0 - vec2<f32>(1.0), -ang) * 0.5 + vec2<f32>(0.5);
        p2 = vec4<f32>(nxy, p2.zw);
        let wgt = smoothstep(0.30, 0.70, noise2d(uv * 0.23 + vec2<f32>(7.0, 3.0)) * 0.7 + noise2d(uv * 0.071 + vec2<f32>(1.0, 9.0)) * 0.3)
            * (1.0 - smoothstep(500.0, 900.0, dist));
        a = mix(a, a2, wgt);
        pb = mix(pb, p2, wgt);
    }
    var o: TerrTex;
    o.a = a;
    o.p = pb;
    return o;
}

struct GroundOut {
    albedo: vec3<f32>,
    rough: f32,
    n: vec3<f32>,
    ao: f32,
}

// x = F1 dist, y = (F2 - F1) edge dist, zw = per-cell random pair
fn voronoi_cell(p: vec2<f32>) -> vec4<f32> {
    let ip = floor(p);
    let fp = fract(p);
    var d1 = 9.0;
    var d2 = 9.0;
    var cid = vec2<f32>(0.0);
    for (var j = -1; j <= 1; j = j + 1) {
        for (var i = -1; i <= 1; i = i + 1) {
            let g = vec2<f32>(f32(i), f32(j));
            let o = hash22(ip + g);
            let r = g + (0.15 + 0.7 * o) - fp;
            let d = dot(r, r);
            if d < d1 {
                d2 = d1;
                d1 = d;
                cid = ip + g;
            } else if d < d2 {
                d2 = d;
            }
        }
    }
    let rr = hash22(cid * 1.7 + vec2<f32>(3.1, 8.7));
    return vec4<f32>(sqrt(d1), sqrt(d2) - sqrt(d1), rr.x, rr.y);
}

fn tuft_height(p: vec2<f32>) -> f32 {
    return noise2d(p * 2.3) * 0.5 + noise2d(p * 7.1) * 0.32 + noise2d(p * 19.0) * 0.18;
}

// One grass shell stack: marches the view ray down through `nsh` height layers over a hashed blade-cell lattice.
// Returns (colour, ambient occlusion).
fn grass_shell(p_in: vec2<f32>, gv_in: vec3<f32>, sc: f32, sh: f32, nsh: i32, col: vec3<f32>, wdt0: f32, ang: f32) -> vec4<f32> {
    let p = rot2(p_in, ang);
    let gv = vec3<f32>(rot2(gv_in.xz, ang), gv_in.y).xzy;
    var hit = false;
    var shade = 0.0;
    var tint = 0.0;
    for (var k = 0; k < nsh; k = k + 1) {
        let t = 1.0 - (f32(k) + 0.5) / f32(nsh);
        let pk = p + gv.xz * (t * sh / max(gv.y, 0.12));
        let cell = floor(pk * sc);
        let hh = 0.35 + 0.65 * vh(cell);
        let jit = (hash22(cell + vec2<f32>(5.0, 9.0)) - vec2<f32>(0.5)) * 0.85;
        let lp = fract(pk * sc) - vec2<f32>(0.5) - jit;
        let wdt = wdt0 * (1.12 - t / hh);
        if hh > t && length(lp) < wdt {
            hit = true;
            shade = clamp(t / hh, 0.0, 1.0);
            tint = vh(cell + vec2<f32>(17.0, 3.0));
            break;
        }
    }
    if !hit {
        return vec4<f32>(col * 0.28, 0.55);
    }
    let warm = smoothstep(0.55, 1.0, tint);
    let cool = smoothstep(0.35, 0.0, tint);
    let tipc = mix(mix(vec3<f32>(1.0), vec3<f32>(1.25, 1.15, 0.70), warm), vec3<f32>(0.80, 1.06, 0.92), cool);
    let c = col * mix(0.48, 1.36, shade * shade) * mix(vec3<f32>(1.0), tipc, shade);
    return vec4<f32>(c, mix(0.70, 1.0, shade));
}

fn shade_ground(wp: vec3<f32>, dist: f32, base: vec3<f32>, n_in: vec3<f32>, wet: f32, lc: vec4<f32>, lc_ok: bool) -> GroundOut {
    var o: GroundOut;
    let p = wp.xz;
    let lum = dot(base, vec3<f32>(0.3, 0.55, 0.15));
    let is_snow = lum > 0.62;
    let is_desert = base.r > base.g * 1.18 && !is_snow;
    let radius = length(p);

    let macro_n = fbm4(p * 0.0021 + vec2<f32>(4.0, 9.0));
    let meso_n = fbm4(p * 0.0113);
    let micro_n = noise2d(p * 0.9);

    // Land use masks
    let field_proc = smoothstep(1000.0, 1900.0, radius) * (1.0 - smoothstep(35.0, 130.0, wp.y));
    // With baked real land cover only mapped farmland gets crop fields; open land stays meadow
    let field_w = select(field_proc, smoothstep(0.3, 0.7, lc.a) * (1.0 - lc.b), lc_ok);
    let vor = voronoi_cell(p / 235.0 + vec2<f32>(3.7, 1.9));
    let crop = vor.z;
    let rowdir_a = vor.w * 6.2831;
    let rowdir = vec2<f32>(cos(rowdir_a), sin(rowdir_a));
    let row_phase = dot(p, rowdir);
    let detail_fade = 1.0 - smoothstep(90.0, 700.0, dist);
    let fine_fade = 1.0 - smoothstep(25.0, 260.0, dist);

    var col = base;
    var rough = 0.9;
    var relief = tuft_height(p) * fine_fade;
    var relief_amp = 0.55;
    var ao = 1.0;

    if is_desert {
        let sand = vec3<f32>(0.62, 0.50, 0.35);
        let dust = vec3<f32>(0.70, 0.56, 0.38);
        let rock = vec3<f32>(0.42, 0.33, 0.26);
        col = mix(sand, dust, macro_n);
        col = mix(col, rock, smoothstep(0.55, 0.78, meso_n));
        let wash = abs(sin((p.x * 0.7 + p.y * 0.35) * 0.004 + macro_n * 9.0));
        col *= 1.0 - 0.22 * smoothstep(0.0, 0.18, 1.0 - wash);
        let scrub = smoothstep(0.62, 0.78, fbm4(p * 0.011 + 3.0)) * detail_fade;
        col = mix(col, vec3<f32>(0.24, 0.26, 0.15), scrub * (0.35 + 0.65 * noise2d(p * 1.3)));
        col *= 0.88 + micro_n * 0.24;
        rough = 0.93;
        relief_amp = 0.7;
    } else {
        // Airfield mowed grass with ride-on-mower stripes
        // Real airfield turf is not lime and not uniform: olive and straw tones in drifting patches (drainage, soil, last
        // mow), lusher dark green in the damp lows by the bay, and faint mower passes whose heading wanders by region.
        // Mowing: the turf is cut in blocks laid out along the runways (geo_params.w = main runway axis), each block
        // mown in passes parallel or across the runway; alternate passes lay the blades over in opposite directions,
        // so a pass whose blades lean away from the viewer shows their pale lit sides and the next one their dark
        // bases. The stripes flip when seen from the other side, are strongest at grazing angles and fade with age.
        let mow_a = u.geo_params.w;
        let pr = rot2(p, -mow_a);
        let blk = floor(pr / vec2<f32>(160.0, 95.0) + vec2<f32>(0.37, 0.61));
        let bh = vh(blk + vec2<f32>(31.0, 7.0));
        let m_ang = mow_a + select(0.0, 1.5708, bh > 0.68) + (vh(blk + vec2<f32>(2.0, 9.0)) - 0.5) * 0.05;
        let md = vec2<f32>(cos(m_ang), sin(m_ang));
        let across_m = dot(p, vec2<f32>(-md.y, md.x)) + bh * 37.0;
        let pass_s = clamp(sin(across_m * 3.14159 / 4.6) * 4.0, -1.0, 1.0);
        let to_eye = normalize(u.cam_pos.xz - p + vec2<f32>(1e-3, 0.0));
        let eye_v = normalize(u.cam_pos.xyz - wp);
        let lean = pass_s * dot(md, to_eye) * (0.55 + 0.45 * (1.0 - eye_v.y));
        let mow_age = vh(blk + vec2<f32>(5.0, 5.0));
        let mow_k = (0.06 + 0.09 * (1.0 - mow_age)) * dfade(2.6) * (1.0 - smoothstep(500.0, 1600.0, dist));
        let pa = vfbm(p * 0.017 + vec2<f32>(3.0, 7.0));
        let pb = vfbm(p * 0.071 + vec2<f32>(11.0, 2.0));
        let pc = vn(p * 0.29 + vec2<f32>(5.0, 1.0));
        let low = 1.0 - smoothstep(1.5, 9.0, wp.y);
        let lush_c = vec3<f32>(0.205, 0.290, 0.100);
        let mid_c = vec3<f32>(0.310, 0.365, 0.150);
        let olive_c = vec3<f32>(0.440, 0.420, 0.210);
        let straw_c = vec3<f32>(0.620, 0.550, 0.320);
        var airfield = mix(lush_c, mid_c, smoothstep(0.28, 0.55, pa + low * 0.0));
        airfield = mix(airfield, olive_c, smoothstep(0.48, 0.74, pa * 0.65 + pb * 0.55));
        let dry_n = smoothstep(0.55, 0.82, vfbm(p * 0.0062 + vec2<f32>(9.0, 4.0)) + smoothstep(15.0, 140.0, wp.y) * 0.35);
        airfield = mix(airfield, straw_c * (0.85 + 0.3 * meso_n), dry_n * 0.60);
        airfield = mix(airfield, lush_c * 1.05, low * 0.30);
        airfield *= (0.78 + 0.46 * pb) * (0.92 + 0.16 * pc);
        airfield = mix(airfield * (1.0 + mow_k * lean), airfield * vec3<f32>(1.10, 1.08, 0.90), max(lean, 0.0) * mow_k * 1.2);
        airfield *= 0.94 + meso_n * 0.12 + micro_n * 0.06;

        // Farmland: 6 crop families with row structure
        var f_col = vec3<f32>(0.19, 0.31, 0.11);
        let kind = i32(floor(crop * 6.0));
        var row_amp = 0.0;
        var row_freq = 2.0;
        if kind == 0 { f_col = vec3<f32>(0.20, 0.33, 0.12); row_amp = 0.06; row_freq = 3.2; }
        else if kind == 1 { f_col = vec3<f32>(0.64, 0.54, 0.24); row_amp = 0.12; row_freq = 2.6; }
        else if kind == 2 { f_col = vec3<f32>(0.33, 0.23, 0.15); row_amp = 0.26; row_freq = 1.6; rough = 0.97; }
        else if kind == 3 { f_col = vec3<f32>(0.27, 0.43, 0.13); row_amp = 0.12; row_freq = 2.9; }
        else if kind == 4 { f_col = vec3<f32>(0.36, 0.38, 0.17); row_amp = 0.05; row_freq = 3.6; }
        else { f_col = vec3<f32>(0.14, 0.25, 0.09); row_amp = 0.10; row_freq = 2.2; }
        let rows = 0.5 + 0.5 * sin(row_phase * 6.2831 / row_freq);
        let row_vis = detail_fade * (1.0 - smoothstep(0.15, 0.45, abs(dot(vec2<f32>(0.0), p))));
        f_col *= 1.0 - row_amp * rows * row_vis;
        f_col *= 0.84 + macro_n * 0.32 + (fract(vor.z * 31.0) - 0.5) * 0.18;
        f_col *= 0.94 + micro_n * 0.12 * fine_fade;
        f_col = mix(f_col, f_col * vec3<f32>(1.08, 1.04, 0.92), meso_n);

        // Hedgerows / tree lines / farm tracks on cell borders
        let edge_w = vor.y;
        let border_kind = fract(vor.z * 17.0 + vor.w * 5.0);
        let hedge = (1.0 - smoothstep(0.012, 0.030, edge_w)) * step(0.40, border_kind) * detail_fade;
        let track = (1.0 - smoothstep(0.010, 0.017, edge_w)) * step(border_kind, 0.14) * (1.0 - smoothstep(300.0, 1500.0, dist));
        let hedge_tex = 0.5 + 0.5 * noise2d(p * 1.4);
        f_col = mix(f_col, mix(vec3<f32>(0.07, 0.15, 0.05), vec3<f32>(0.14, 0.25, 0.08), hedge_tex), hedge);
        f_col = mix(f_col, vec3<f32>(0.36, 0.31, 0.24), track);
        // (only where there is farmland: unweighted, the hedge relief / AO drew straight light-dark bands across the
        // airfield turf along the invisible field borders)
        relief += hedge * (0.9 + hedge_tex) * field_w;
        ao *= 1.0 - 0.25 * hedge * field_w;

        col = mix(airfield, f_col, field_w);
        rough = mix(0.88, rough, field_w);

        // Forest canopy: wooded hills and scattered woodlots
        let forest_noise = fbm4(p * 0.0012 + vec2<f32>(17.0, 5.0));
        let slope = clamp(1.0 - n_in.y, 0.0, 1.0);
        let tree_line = 1.0 - smoothstep(170.0, 280.0, wp.y);
        let woodland_proc = smoothstep(0.54, 0.64, forest_noise + slope * 0.35 + 0.12 * smoothstep(20.0, 140.0, wp.y))
            * tree_line * smoothstep(850.0, 1500.0, radius);
        let woodland = select(woodland_proc, smoothstep(0.35, 0.65, lc.r) * tree_line, lc_ok);
        let speck = noise2d(p * 0.45) * 0.55 + noise2d(p * 1.55) * 0.3 + noise2d(p * 5.2) * 0.15;
        let conifer = smoothstep(0.35, 0.65, noise2d(p * 0.0042 + 40.0));
        let canopy_lo = mix(vec3<f32>(0.055, 0.115, 0.045), vec3<f32>(0.035, 0.085, 0.045), conifer);
        let canopy_hi = mix(vec3<f32>(0.17, 0.27, 0.085), vec3<f32>(0.10, 0.18, 0.07), conifer);
        let canopy = mix(canopy_lo, canopy_hi, smoothstep(0.25, 0.8, speck));
        col = mix(col, canopy, woodland);
        rough = mix(rough, 0.96, woodland);
        relief = mix(relief, speck * (0.55 + 0.45 * fine_fade) * 1.9, woodland * detail_fade);
        relief_amp = mix(relief_amp, 1.7, woodland);
        ao *= mix(1.0, 0.50 + 0.50 * smoothstep(0.2, 0.8, speck), woodland);

        // Alpine meadow / scree above tree line
        let alpine = smoothstep(150.0, 260.0, wp.y);
        col = mix(col, vec3<f32>(0.30, 0.34, 0.21) * (0.9 + meso_n * 0.3), alpine * 0.6 * (1.0 - woodland));
    }

    if lc_ok && !is_desert && !is_snow {
        // Built-up ground between buildings & roads: yards, lawns, gravel and concrete patches
        let yard = mix(vec3<f32>(0.21, 0.31, 0.14), vec3<f32>(0.40, 0.39, 0.37), smoothstep(0.35, 0.65, fbm4(p * 0.09)));
        let urban = smoothstep(0.3, 0.7, lc.b) * (1.0 - smoothstep(0.35, 0.65, lc.r));
        col = mix(col, yard * (0.9 + micro_n * 0.2), urban);
        rough = mix(rough, 0.85, urban);
    }

    // Exposed rock on steep slopes
    let steep = clamp(1.0 - n_in.y, 0.0, 1.0);
    let rock_mask = smoothstep(0.22, 0.50, steep + (macro_n - 0.5) * 0.18) * step(8.0, wp.y);
    let rock_col = mix(vec3<f32>(0.34, 0.32, 0.30), vec3<f32>(0.46, 0.43, 0.39), noise2d(p * 0.07 + wp.y * 0.05));
    col = mix(col, rock_col, rock_mask);
    rough = mix(rough, 0.88, rock_mask);

    if is_snow {
        let dusted = vec3<f32>(0.34, 0.37, 0.34);
        let tree_mask = smoothstep(0.55, 0.66, fbm4(p * 0.0012 + vec2<f32>(17.0, 5.0))) * 0.55 * smoothstep(850.0, 1500.0, radius);
        col = mix(vec3<f32>(0.86, 0.90, 0.96), vec3<f32>(0.78, 0.84, 0.93), meso_n);
        col = mix(col, dusted, tree_mask * 0.7);
        col = mix(col, rock_col * 1.1, rock_mask * 0.6);
        rough = 0.62;
        relief_amp = 0.4;
    }

    // Blade-scale grass: three octaves of stretched speckle give the sward individual blades up close; it averages out with distance
    let veg_ok = select(1.0, 0.0, is_desert || is_snow) * (1.0 - rock_mask);
    let fb1 = dfade(0.03);
    let fb2 = dfade(0.10);
    // blades lean in tuft-sized groups: sample the speckle in a locally rotated frame, stretched along the blade
    let lean = vn(p * 0.9 + vec2<f32>(2.0, 8.0)) * 6.2831;
    let lc_ = cos(lean);
    let ls_ = sin(lean);
    let bq = vec2<f32>(p.x * lc_ - p.y * ls_, p.x * ls_ + p.y * lc_);
    let blade = vn(bq * vec2<f32>(70.0, 13.0)) * 0.40 + vn(bq * vec2<f32>(26.0, 6.0) + vec2<f32>(3.0, 1.0)) * 0.35 + vn(p * 5.3 + vec2<f32>(7.0, 2.0)) * 0.25;
    col *= mix(1.0, 0.58 + 0.85 * blade, 0.80 * fb1 * veg_ok * (1.0 - 0.7 * (1.0 - smoothstep(6.0, 16.0, dist))));
    col *= mix(1.0, 0.80 + 0.40 * vn(p * 2.2), 0.8 * fb2 * veg_ok);
    // tuft clumps and patches at 0.5-8 m keep the mid-distance sward from going smooth
    let tuft_m = vn(p * 0.9 + vec2<f32>(4.0, 2.0)) * 0.55 + vn(p * 0.31 + vec2<f32>(1.0, 9.0)) * 0.45;
    col *= mix(1.0, 0.78 + 0.46 * tuft_m, 0.85 * dfade(0.5) * veg_ok);
    col = mix(col, col * vec3<f32>(1.18, 1.08, 0.78), smoothstep(0.62, 0.9, vn(p * 0.12 + vec2<f32>(6.0, 6.0))) * 0.5 * veg_ok);
    // dead blades, bare soil flecks and clover / weed speckle
    let fcell = floor(p * 7.0);
    let sp = vh(fcell);
    let floc = fract(p * 7.0) - vec2<f32>(0.5) - (hash22(fcell + vec2<f32>(3.0, 1.0)) - vec2<f32>(0.5)) * 0.5;
    let fmask = smoothstep(0.30, 0.08, length(floc * vec2<f32>(1.0, 1.6)));
    col = mix(col, vec3<f32>(0.46, 0.38, 0.24), step(0.965, sp) * fmask * 0.55 * fb1 * veg_ok);
    col = mix(col, vec3<f32>(0.62, 0.60, 0.30), step(sp, 0.025) * fmask * 0.6 * fb1 * veg_ok);
    g_veg = veg_ok * 0.85;

    // Shell-textured blades: the sward is ray-marched through height shells so single blades occlude each other and parallax
    // with the view (dark roots, pale straw / blue-green tips, soil between the stems).  Two scales: a coarse tuft layer
    // (5 cm cells, out to ~30 m) and a fine blade layer (1.4 cm cells, out to ~12 m).
    let gv = normalize(u.cam_pos.xyz - wp);
    let shell_ok = veg_ok * smoothstep(0.08, 0.30, gv.y) * select(1.0, 0.0, is_snow);
    // sward height varies by region: mown airfield turf vs longer unmown verges
    let sward = 0.65 + 0.7 * smoothstep(0.35, 0.8, vfbm(p * 0.045 + vec2<f32>(21.0, 4.0)));
    if shell_ok > 0.01 && dist < 34.0 {
        let fc = shell_ok * (1.0 - smoothstep(14.0, 34.0, dist)) * dfade(0.06) * 0.85;
        if fc > 0.01 {
            let r = grass_shell(p, gv, 18.0, 0.13 * sward, 6, col, 0.44, 0.52);
            col = mix(col, r.rgb, fc);
            ao *= mix(1.0, r.a, fc);
        }
        let ff = shell_ok * (1.0 - smoothstep(6.0, 13.0, dist)) * dfade(0.014) * 0.92;
        if ff > 0.01 {
            let r = grass_shell(p, gv, 70.0, 0.075 * sward, select(6, 10, dist < 3.5), col, 0.34, 1.07);
            col = mix(col, r.rgb * 1.06, ff);
            ao *= mix(1.0, r.a, ff);
        }
    }

    // Normal from analytic-finite-difference relief (grass tufts, furrows, canopy bumps)
    let e = 0.35;
    let hx = tuft_height(p + vec2<f32>(e, 0.0)) * fine_fade;
    let hz = tuft_height(p + vec2<f32>(0.0, e)) * fine_fade;
    let h0 = tuft_height(p) * fine_fade;
    var nn = n_in;
    nn = normalize(vec3<f32>(n_in.x - (hx - h0) / e * 0.22 * relief_amp, max(n_in.y, 0.3), n_in.z - (hz - h0) / e * 0.22 * relief_amp));
    // broad terrain undulation for gently rolling light response
    let eps = 14.0;
    let g0 = fbm4(p * 0.0045) + noise2d(p * 0.028) * 0.22;
    let gx = fbm4((p + vec2<f32>(eps, 0.0)) * 0.0045) + noise2d((p + vec2<f32>(eps, 0.0)) * 0.028) * 0.22;
    let gz = fbm4((p + vec2<f32>(0.0, eps)) * 0.0045) + noise2d((p + vec2<f32>(0.0, eps)) * 0.028) * 0.22;
    nn = normalize(vec3<f32>(nn.x - (gx - g0) * 1.1, nn.y, nn.z - (gz - g0) * 1.1));
    // blade-scale slope
    let be = 0.012;
    let bh0 = vn(p * 41.0) * 0.5 + vn(p * 15.0) * 0.5;
    let bhx = vn((p + vec2<f32>(be, 0.0)) * 41.0) * 0.5 + vn((p + vec2<f32>(be, 0.0)) * 15.0) * 0.5;
    let bhz = vn((p + vec2<f32>(0.0, be)) * 41.0) * 0.5 + vn((p + vec2<f32>(0.0, be)) * 15.0) * 0.5;
    nn = normalize(nn + vec3<f32>(-(bhx - bh0), 0.0, -(bhz - bh0)) / be * 0.045 * fb1 * veg_ok);

    // Seen at a grazing angle turf shows the sides of the blades instead of the soil between them: paler, yellower
    let gz_v = normalize(u.cam_pos.xyz - wp);
    let graze = pow(1.0 - clamp(gz_v.y, 0.0, 1.0), 5.0) * veg_ok * (1.0 - wet * 0.6);
    col = mix(col, col * vec3<f32>(1.16, 1.12, 0.86) + vec3<f32>(0.012, 0.012, 0.004), graze * 0.45);

    // Wet ground darkens and gets glossy
    let pnoise = fbm4(p * 0.019 + vec2<f32>(8.0, 2.0)) * 0.75 + noise2d(p * 0.13) * 0.25;
    let puddle = smoothstep(0.74 - 0.10 * wet, 0.88 - 0.08 * wet, pnoise) * smoothstep(0.30, 0.85, wet) * 0.9 * (1.0 - smoothstep(600.0, 3000.0, dist));
    col *= 1.0 - 0.34 * wet - 0.30 * puddle;
    rough = mix(rough * (1.0 - 0.35 * wet), 0.025, puddle);
    g_puddle = puddle;

    o.albedo = col * (0.94 + relief * 0.14 * fine_fade);
    o.rough = rough;
    o.n = nn;
    o.ao = ao * (0.88 + 0.12 * clamp(relief, 0.0, 1.0));
    return o;
}

struct PavOut {
    col: vec3<f32>,
    rough: f32,
    ao: f32,
}

// Tar-filled crack lines from a voronoi tessellation; returns (line coverage, cell random)
fn is_pavm(pm: i32) -> bool {
    return pm == 1 || (pm >= 43 && pm <= 46) || pm == 51;
}

fn crack_net(p_in: vec2<f32>, cell: f32, seed: f32, w: f32) -> vec2<f32> {
    // domain-warped so the crack network meanders instead of showing straight polygon edges
    let p = p_in + (vec2<f32>(vn(p_in / cell * 1.7 + vec2<f32>(seed, 3.0)), vn(p_in / cell * 1.7 + vec2<f32>(9.0, seed))) - vec2<f32>(0.5)) * cell * 0.55;
    let c = voronoi_cell(p / cell + vec2<f32>(seed, seed * 0.37 + 2.0));
    return vec2<f32>(aaline(c.y * cell * 0.5, w), c.z);
}

// Surface kinds: 0 generic asphalt, 1 runway, 2 taxiway, 3 apron concrete, 4 major road, 5 minor road, 6 service road, 7 plain concrete
fn shade_pavement(wp: vec3<f32>, uv: vec2<f32>, dist: f32, kind: i32, base_in: vec3<f32>, wet: f32, Tm: f32, Lm: f32) -> PavOut {
    var o: PavOut;
    let p = wp.xz;
    let conc = kind == 3 || kind == 7;
    let lum = dot(base_in, vec3<f32>(0.3, 0.55, 0.15));
    var col = vec3<f32>(0.40, 0.405, 0.42);
    if conc {
        col = vec3<f32>(0.64, 0.625, 0.595) * clamp(lum / 0.47, 0.7, 1.25);
    } else {
        col = vec3<f32>(0.355, 0.357, 0.368) * pow(clamp(lum / 0.17, 0.6, 1.8), 0.85);
    }
    var rough = select(0.84, 0.90, conc);
    var ao = 1.0;
    var wear_dark = 0.0;   // rubber / oil darkening that also smooths the micro relief
    var gloss_add = 0.0;   // polished / oily glossiness
    var dn = vec2<f32>(0.0);

    // ---- macro ageing: sun-bleached vs fresh patches at 10-100 m, plus broad repaving blocks ----
    let age = vfbm(p * 0.011 + vec2<f32>(3.0, 8.0));
    let age2 = vfbm(p * 0.052 + vec2<f32>(12.0, 1.0));
    col *= 0.82 + 0.42 * age + 0.14 * (age2 - 0.5);
    col = mix(col, col * vec3<f32>(1.06, 1.03, 0.97), vn(p * 0.03 + 4.0));

    // ---- paving geometry ----
    var seam_dark = 0.0;
    var sd_m = 100.0;
    if conc {
        // slab grid (rotated off the world axes so it never reads as a graph-paper tiling)
        let slab = select(vec2<f32>(6.1, 6.1), vec2<f32>(4.6, 3.8), kind == 7);
        let q = rot2(p, 0.31) / slab;
        let sid = floor(q);
        let sf = fract(q);
        let dxm = min(sf.x, 1.0 - sf.x) * slab.x;
        let dym = min(sf.y, 1.0 - sf.y) * slab.y;
        sd_m = min(dxm, dym);
        let rnd = vh(sid + vec2<f32>(3.0, 7.0));
        let rnd2 = vh(sid + vec2<f32>(11.0, 2.0));
        col *= 0.90 + 0.17 * rnd;
        col = mix(col, col * vec3<f32>(0.95, 0.97, 1.0), step(0.8, rnd2));
        // sealed joints, a wider expansion joint every fourth slab
        let wide = select(0.0, 1.0, fract(sid.x * 0.25) < 0.01 || fract(sid.y * 0.25) < 0.01);
        let jw = mix(0.016, 0.032, wide);
        seam_dark = aaline(sd_m, jw);
        // arris chamfer catches light, sealant is dark and recessed
        let arris = 1.0 - smoothstep(jw * 0.5, jw * 0.5 + 0.07, sd_m);
        col *= 1.0 + 0.10 * arris * dfade(0.05);
        // per-slab tilt: every slab catches the sky differently (visible in gloss and wet reflections)
        let tilt = vec2<f32>(vh(sid + vec2<f32>(5.0, 1.0)) - 0.5, vh(sid + vec2<f32>(2.0, 9.0)) - 0.5) * 0.012 * (1.0 - smoothstep(60.0, 900.0, dist));
        dn += tilt;
        // joint spalling: broken chips along the seams
        let spall = smoothstep(0.55, 0.85, vn(p * 6.0)) * (1.0 - smoothstep(0.0, 0.10, sd_m)) * dfade(0.05);
        col *= 1.0 - spall * 0.22;
        // corner / diagonal hairline cracks
        if dist < 120.0 {
            let hc = crack_net(p, 3.7, 17.0, 0.012);
            col *= 1.0 - hc.x * step(0.80, hc.y) * 0.28;
        }
        // weathering streaks: rain-washed bands across the slabs
        col *= 0.95 + 0.07 * vn(vec2<f32>(p.x * 0.7, p.y * 0.09) + 4.0) * 2.0;
    }

    // ---- aggregate grain: multi-scale, LOD-faded so far pavement just averages to its tone ----
    let f1 = dfade(0.14);
    let f2 = dfade(0.036);
    let f3 = dfade(0.010);
    let g1 = vn(p * 7.3 + vec2<f32>(1.0, 5.0));
    let g2 = vn(p * 29.0 + vec2<f32>(9.0, 3.0));
    let g3 = vn(p * 113.0 + vec2<f32>(2.0, 6.0));
    let gscale = select(1.0, 0.55, conc);
    col *= 1.0 + gscale * ((g1 - 0.5) * 0.15 * f1 + (g2 - 0.5) * 0.20 * f2 + (g3 - 0.5) * 0.30 * f3);
    // pale quartzite / dark basalt chips in the matrix
    let chipc = vh(floor(p * select(86.0, 60.0, conc)));
    let fleck = step(0.955, chipc) * f3 * select(1.0, 0.5, conc);
    let pit = step(chipc, 0.03) * f3;
    col += vec3<f32>(0.16, 0.16, 0.15) * fleck;
    col *= 1.0 - pit * 0.35;
    g_spark = fleck * 0.9;
    // micro relief: three octaves of the same noise, gradient by finite difference
    let hh = (g1 * 0.16 * f1 + g2 * 0.35 * f2 + g3 * 0.20 * f3) * select(1.0, 0.35, conc);
    let e = max(g_px * 0.5, 0.0035);
    let h_x = (vn((p + vec2<f32>(e, 0.0)) * 7.3 + vec2<f32>(1.0, 5.0)) * 0.16 * f1 + vn((p + vec2<f32>(e, 0.0)) * 29.0 + vec2<f32>(9.0, 3.0)) * 0.35 * f2 + vn((p + vec2<f32>(e, 0.0)) * 113.0 + vec2<f32>(2.0, 6.0)) * 0.20 * f3) * select(1.0, 0.35, conc);
    let h_z = (vn((p + vec2<f32>(0.0, e)) * 7.3 + vec2<f32>(1.0, 5.0)) * 0.16 * f1 + vn((p + vec2<f32>(0.0, e)) * 29.0 + vec2<f32>(9.0, 3.0)) * 0.35 * f2 + vn((p + vec2<f32>(0.0, e)) * 113.0 + vec2<f32>(2.0, 6.0)) * 0.20 * f3) * select(1.0, 0.35, conc);
    dn += -vec2<f32>(h_x - hh, h_z - hh) / e * 0.05;

    // ---- paving lanes / construction seams (asphalt) ----
    var across = (uv.x - 0.5) * Tm;
    if !conc && kind <= 2 {
        let lane_w = 7.5;
        let lq = (uv.x * Tm) / lane_w;
        let lid = floor(lq);
        let ld = min(fract(lq), 1.0 - fract(lq)) * lane_w;
        col *= 0.95 + 0.10 * vh(vec2<f32>(lid, 4.0));
        let isjoint = select(0.0, 1.0, kind >= 1 && uv.y > -50.0);
        col *= 1.0 - 0.30 * aaline(ld, 0.018) * isjoint;
    }

    // ---- cracks, tar-sealed snakes, alligator cracking, patches ----
    var tar = 0.0;
    if dist < 700.0 {
        // sealed cracks: sparse, thin and mostly linear (real airfield asphalt is largely intact) rather than a polygon mesh
        let crk = crack_net(p, 19.0, 11.0, 0.013);
        tar += crk.x * step(0.90, crk.y) * select(0.7, 0.0, conc);
        if dist < 160.0 {
            let crk2 = crack_net(p, 4.4, 31.0, 0.007);
            tar += crk2.x * step(0.93, crk2.y) * select(0.6, 0.2, conc);
        }
        // saw-cut transverse joints every 25 m on runways / taxiways, hot-poured sealant lines along the paving lanes
        if !conc && kind <= 2 && dist < 400.0 {
            let tj = (uv.y * Lm) / 25.0;
            let tjd = min(fract(tj), 1.0 - fract(tj)) * 25.0;
            tar += aaline(tjd, 0.012) * 0.55 * select(0.0, 1.0, uv.y > -50.0) * dfade(0.03);
        }
    }
    // fatigue ("alligator") cracking in worn zones
    let gator_zone = smoothstep(0.58, 0.80, vfbm(p * 0.045 + vec2<f32>(41.0, 7.0))) * select(1.0, 0.0, conc);
    if gator_zone > 0.02 && dist < 60.0 {
        let ag = crack_net(p, 0.34, 3.0, 0.007);
        tar += ag.x * gator_zone * dfade(0.12) * 0.8;
    }
    // patches: rectangular repairs with sealed outlines
    let pcell = select(26.0, 15.0, kind >= 4);
    let pid = floor(p / pcell);
    let pr = vh(pid + vec2<f32>(21.0, 3.0));
    let pc = (p / pcell - pid);
    let plo = vec2<f32>(0.12 + 0.2 * vh(pid + vec2<f32>(1.0, 8.0)), 0.15 + 0.2 * vh(pid + vec2<f32>(8.0, 2.0)));
    let phi = vec2<f32>(0.55 + 0.35 * vh(pid + vec2<f32>(4.0, 4.0)), 0.55 + 0.35 * vh(pid + vec2<f32>(6.0, 9.0)));
    let pin = step(plo.x, pc.x) * step(pc.x, phi.x) * step(plo.y, pc.y) * step(pc.y, phi.y);
    let pe = min(min(pc.x - plo.x, phi.x - pc.x), min(pc.y - plo.y, phi.y - pc.y)) * pcell;
    let patch_on = step(select(0.90, 0.86, conc), pr) * pin;
    let patch_tone = mix(0.72, 1.18, vh(pid + vec2<f32>(9.0, 1.0)));
    col = mix(col, col * patch_tone * (0.96 + 0.08 * g2 * f2), patch_on);
    tar += patch_on * aaline(pe, 0.035) * 0.9;
    rough = mix(rough, rough - 0.05 * (patch_tone - 1.0), patch_on * 0.5);
    col *= 1.0 - tar * 0.55;
    gloss_add += tar * 0.35;

    // ---- rubber, oil and traffic wear ----
    var rubber = 0.0;
    if kind == 1 {
        // runway: aircraft touchdown zones (two wheel-track bands each side of the centreline, repeated smears)
        let dend = min(uv.y, 1.0 - uv.y) * Lm;
        let zone = smoothstep(60.0, 160.0, dend) * (1.0 - smoothstep(520.0, 1100.0, dend));
        let bandw = smoothstep(1.8, 3.8, abs(across)) * (1.0 - smoothstep(8.0, 15.0, abs(across)));
        // two smooth octaves only (no high-frequency fbm: foreshortened along the runway it would alias into dashes)
        let streak_raw = vn(vec2<f32>(across * 2.0, dend * 0.045) + vec2<f32>(3.0, 1.0)) * 0.6 + vn(vec2<f32>(across * 0.55, dend * 0.019) + vec2<f32>(8.0, 4.0)) * 0.4;
        let streak = mix(0.58, streak_raw, dfade(2.5));
        let smear = smoothstep(0.40, 0.78, streak);
        let ev = vh(vec2<f32>(floor(dend / 21.0), floor(across / 3.4)));
        let cl = exp(-pow(across / 1.4, 2.0));
        rubber = zone * (bandw * (smear * 0.80 + smoothstep(0.5, 0.85, ev) * 0.25) + cl * 0.45 * smear);
        // light general rubber film along the whole centre third and brake-dust around the aiming point
        rubber += (1.0 - smoothstep(0.0, 9.0, abs(across))) * 0.10 * smoothstep(0.4, 0.8, vfbm(vec2<f32>(across * 0.7, dend * 0.01)));
        rubber = clamp(rubber, 0.0, 1.0);
        // the trafficked keel (main-gear paths within ~15 m of the centreline) stays dark, dense and slightly
        // polished; outside it the binder oxidises to a paler, bluish grey with loose fines, as on any old runway
        let keel = 1.0 - smoothstep(11.0, 19.0, abs(across) + (vn(vec2<f32>(dend * 0.012, across * 0.05)) - 0.5) * 4.0);
        let oxid = (1.0 - keel) * (0.75 + 0.25 * vfbm(vec2<f32>(across * 0.08, dend * 0.004) + vec2<f32>(3.0, 3.0)));
        col *= mix(vec3<f32>(1.0), vec3<f32>(1.13, 1.14, 1.17), oxid);
        col *= 1.0 - 0.05 * keel;
        rough = mix(rough, rough + 0.05, oxid);
        gloss_add += keel * 0.04;
    } else if kind == 2 {
        // taxiway: nose-wheel polish and oil along the centreline, jet-blast scour at the edges
        let cl = exp(-pow(across / 1.7, 2.0));
        rubber = cl * 0.28 * smoothstep(0.35, 0.7, vfbm(vec2<f32>(across * 1.8, uv.y * 16.0 * 0.15)));
        gloss_add += cl * 0.12;
        col *= 1.0 - (1.0 - smoothstep(0.0, 1.2, (0.5 - abs(uv.x - 0.5)) * Tm)) * 0.08;
    } else if kind >= 4 && kind <= 6 && uv.y > -50.0 {
        // road: polished, oil-dripped wheel tracks in each lane
        let lanes = select(2.0, 1.0, kind == 6);
        let lw = Tm / (2.0 * lanes);
        let lc = (floor((across + Tm * 0.5) / lw) + 0.5) * lw - Tm * 0.5;
        let ld = across - lc;
        let tr = exp(-pow((abs(ld) - 0.85) / 0.30, 2.0)) * smoothstep(0.4, 1.4, lw);
        rubber = tr * 0.22 * smoothstep(0.3, 0.7, vfbm(vec2<f32>(across * 1.3, uv.y * 16.0 * 0.12)));
        gloss_add += tr * 0.10;
    }
    col *= 1.0 - rubber * 0.40;
    gloss_add += rubber * 0.02;
    wear_dark += rubber;

    // ---- oil / hydraulic fluid / fuel stains: blotches with dendritic edges and tiny drip dots (strongest on aprons) ----
    let ocell = select(44.0, 30.0, conc);
    let oid = floor(p / ocell);
    let o_r = vh(oid + vec2<f32>(5.0, 13.0));
    let o_c = (vec2<f32>(vh(oid + vec2<f32>(2.0, 3.0)), vh(oid + vec2<f32>(7.0, 5.0))) * 0.6 + 0.2) * ocell;
    let o_size = mix(1.0, 3.4, vh(oid + vec2<f32>(9.0, 9.0))) * select(1.0, 1.4, conc);
    let od = length((p - oid * ocell - o_c) * vec2<f32>(1.0, 1.0 + 0.7 * vh(oid + vec2<f32>(3.0, 3.0)))) / o_size;
    let od_n = od + (vfbm(p * 1.7) - 0.5) * 0.7 + (vn(p * 9.0) - 0.5) * 0.18;
    let oil_p = select(0.55, 0.30, conc);
    let oil = (1.0 - smoothstep(0.55, 1.0, od_n)) * step(oil_p, o_r) * select(1.0, 0.6, kind >= 4);
    // scattered dots
    let dcell = 2.3;
    let did = floor(p / dcell);
    let dpos = (vec2<f32>(vh(did + vec2<f32>(1.0, 4.0)), vh(did + vec2<f32>(8.0, 1.0))) * 0.7 + 0.15) * dcell;
    let dd = length(p - did * dcell - dpos);
    let drip = (1.0 - smoothstep(0.02, 0.07 + vh(did) * 0.10, dd)) * step(0.55, vh(did + vec2<f32>(6.0, 6.0))) * dfade(0.05) * select(1.0, 1.6, conc);
    let oil_all = clamp(oil * 0.85 + drip * 0.8, 0.0, 1.0);
    col = mix(col, col * vec3<f32>(0.50, 0.46, 0.43), oil_all * 0.7 * select(1.0, 0.7, conc));
    gloss_add += oil_all * 0.38;
    wear_dark += oil_all * 0.5;

    // ---- final surface response ----
    rough = clamp(rough - gloss_add * 0.6 + (g1 - 0.5) * 0.10 * f1 + (g3 - 0.5) * 0.10 * f3, 0.56, 0.95);
    // wet: darkening, patchy glossy film, and puddles pooling in dips and along slab joints
    let wdark = select(0.54, 0.68, conc);
    let film_n = vn(p * 0.55 + vec2<f32>(3.0, 3.0)) * 0.55 + vn(p * 3.1) * 0.25 + vn(p * 17.0) * 0.20;
    let film = clamp(smoothstep(0.08, 0.55, wet * 1.35 - film_n * 0.45 * (1.0 - wet * 0.5)), 0.0, 1.0);
    col *= mix(1.0, wdark, clamp(wet * 1.1, 0.0, 1.0) * (0.55 + 0.45 * film));
    let pn = vfbm(p * 0.052 + vec2<f32>(3.0, 9.0)) * 0.65 + vfbm(p * 0.33) * 0.35;
    let dish = select(0.0, 0.10 * (1.0 - smoothstep(0.0, 0.5, sd_m)), conc);
    let puddle = smoothstep(0.70 - 0.10 * wet, 0.84 - 0.08 * wet, pn + dish) * smoothstep(0.30, 0.85, wet) * 0.92 * (1.0 - smoothstep(900.0, 3500.0, dist));
    rough = mix(rough, 0.17 + 0.10 * (g1 - 0.5) * f1, film * wet * 0.9);
    rough = mix(rough, 0.025, puddle);
    col *= 1.0 - 0.14 * puddle;
    g_puddle = puddle;
    // wet film behaves like a clear-coat over the paving micro-relief
    g_coat = vec2<f32>(film * wet * 0.75, 0.07);
    // rubber and joint sealant stay darker than the film
    col *= 1.0 - seam_dark * select(0.30, 0.50, conc);
    // tonal break of the micro-relief with the sun: AO in the grain
    ao = 1.0 - wear_dark * 0.05 - seam_dark * 0.25;
    g_dn = dn * (1.0 - 0.8 * puddle);

    // ---- road marking paint integrated in the surface (lane lines, edge lines) ----
    if kind >= 4 && kind <= 5 && uv.y > -50.0 {
        let along = uv.y * 16.0;
        let halfw = Tm * 0.5;
        let edge_d = halfw - abs(across);
        var white = 0.0;
        var yellow = 0.0;
        if kind == 4 {
            white = aaline(abs(edge_d - 0.45), 0.15);
            yellow = aaline(abs(abs(across) - 0.11), 0.10);
            if Tm >= 12.0 {
                let lanes = max(floor(Tm / 3.6), 2.0);
                let ls = Tm / lanes;
                let lq = (across + halfw) / ls;
                let nd = abs((lq - round(lq)) * ls);
                let not_center = step(0.5, abs(lq - lanes * 0.5));
                white = max(white, aaline(nd, 0.12) * step(fract(along / 12.0), 0.33) * not_center);
            }
        } else {
            white = max(aaline(abs(across), 0.12) * step(fract(along / 9.0), 0.35), aaline(abs(edge_d - 0.3), 0.08) * 0.8);
        }
        let wear = 0.40 + 0.5 * smoothstep(0.35, 0.8, vfbm(p * 0.9 + vec2<f32>(7.0, 7.0)));
        let chip = mix(0.55, 1.0, smoothstep(0.30, 0.75, vn(p * 38.0) * 0.6 + vn(p * 9.0) * 0.4));
        let pm = wear * chip;
        col = mix(col, vec3<f32>(0.74, 0.74, 0.72) * (0.85 + 0.15 * g2), clamp(white * pm, 0.0, 1.0));
        col = mix(col, vec3<f32>(0.84, 0.64, 0.12) * (0.85 + 0.15 * g2), clamp(yellow * pm, 0.0, 1.0));
        rough = mix(rough, 0.58, clamp(max(white, yellow) * pm, 0.0, 1.0));
    }

    o.col = col;
    o.rough = rough;
    o.ao = ao;
    return o;
}

// Mirror-like reflections of runway edge lights / taxiway centreline + edge lights in wet pavement. The light rows are
// analytic in the pavement's own (across, along) frame, so a flat-mirror ray test locates them; roughness stretches them
// along the view direction into the long streaks seen in rain footage, and ripple normals break them up.
fn wet_light_reflect(wp: vec3<f32>, uv: vec2<f32>, kind: i32, Tm: f32, Lm: f32, fT: vec3<f32>, fB: vec3<f32>,
                     v: vec3<f32>, n: vec3<f32>, rough: f32) -> vec3<f32> {
    if kind != 1 && kind != 2 { return vec3<f32>(0.0); }
    let r = reflect(-v, n);
    if r.y < 0.004 { return vec3<f32>(0.0); }
    let Tn = normalize(fT.xz + vec2<f32>(1e-6, 0.0));
    let Bn = normalize(fB.xz + vec2<f32>(0.0, 1e-6));
    let hl = select(0.14, 0.05, kind == 1);
    let t = hl / r.y;
    let off = r.xz * t;
    let Dl = length(off);
    if Dl > 260.0 { return vec3<f32>(0.0); }
    let across = (uv.x - 0.5) * Tm + dot(off, Tn);
    let along = uv.y * Lm + dot(off, Bn);
    let rh = normalize(r.xz + vec2<f32>(1e-6, 0.0));
    let rc = vec2<f32>(dot(rh, Tn), dot(rh, Bn));
    let pc = vec2<f32>(-rc.y, rc.x);
    let rr = clamp(0.05 + rough * 0.5, 0.06, 0.16);
    let sig_r = 0.16 + Dl * rr * 2.2;
    let sig_l = 0.12 + Dl * rr * 0.45;
    var acc = vec3<f32>(0.0);
    if kind == 1 {
        // runway centreline lights: flush, every 30 m from the runway's midpoint
        let rel = along - 0.5 * Lm;
        let d = vec2<f32>(across, (rel / 30.0 - round(rel / 30.0)) * 30.0);
        let q = vec2<f32>(dot(d, rc), dot(d, pc));
        let gi = exp(-0.5 * (q.x * q.x / (sig_r * sig_r) + q.y * q.y / (sig_l * sig_l))) * min(1.0, 1.2 / (sig_r * sig_l));
        acc += vec3<f32>(1.0, 0.95, 0.82) * 9.0 * gi;
    } else {
        // taxiway: green centreline lights every 14 m (first at 7 m), blue edge lights every 22 m (first at 11 m)
        let ac = across;
        let al = uv.y * Lm + dot(off, Bn);
        let dc = vec2<f32>(ac, ((al - 7.0) / 14.0 - round((al - 7.0) / 14.0)) * 14.0);
        let qc = vec2<f32>(dot(dc, rc), dot(dc, pc));
        acc += vec3<f32>(0.15, 1.0, 0.35) * 7.0 * exp(-0.5 * (qc.x * qc.x / (sig_r * sig_r) + qc.y * qc.y / (sig_l * sig_l))) * min(1.0, 1.2 / (sig_r * sig_l));
        let hw = Tm * 0.5 + 0.7;
        let de = vec2<f32>((abs(ac) - hw) * select(-1.0, 1.0, ac > 0.0), ((al - 11.0) / 22.0 - round((al - 11.0) / 22.0)) * 22.0);
        let qe = vec2<f32>(dot(de, rc), dot(de, pc));
        acc += vec3<f32>(0.18, 0.34, 1.0) * 10.0 * exp(-0.5 * (qe.x * qe.x / (sig_r * sig_r) + qe.y * qe.y / (sig_l * sig_l))) * min(1.0, 1.2 / (sig_r * sig_l));
    }
    return acc;
}

// Interior mapping: ray-march a box "room" behind a glass pane so curtain walls show lit offices, ceilings, floors and
// furniture instead of a flat dark mirror. `cell` = rooms per uv unit (x along wall, y per floor), world metres derived
// from screen-space derivatives. Returns rgb radiance (before glass reflection is added by the PBR path).
fn interior_room(wp: vec3<f32>, uvc: vec2<f32>, V: vec3<f32>, T: vec3<f32>, B: vec3<f32>, N: vec3<f32>,
                 cell: vec2<f32>, night: f32, wall_n: vec3<f32>) -> vec3<f32> {
    let Tn = normalize(T); let Bn = normalize(B);
    let W = max(length(T) / cell.x, 0.5);
    let H = max(length(B) / cell.y, 0.5);
    let D = 7.5;
    let rc = floor(uvc * cell);
    let lp = fract(uvc * cell);
    let id = hash21(rc + vec2<f32>(floor(wp.x * 0.01), floor(wp.z * 0.01)) * 7.0);
    // ray in room space: x along wall, y downward from ceiling, z into the room
    let rd = vec3<f32>(dot(V, Tn), dot(V, Bn), dot(V, -wall_n));
    let ro = vec3<f32>(lp.x * W, lp.y * H, 0.0);
    let dzc = max(rd.z, 0.02);
    var tx = 1e9;
    if rd.x > 1e-4 { tx = (W - ro.x) / rd.x; } else if rd.x < -1e-4 { tx = -ro.x / rd.x; }
    var ty = 1e9;
    if rd.y > 1e-4 { ty = (H - ro.y) / rd.y; } else if rd.y < -1e-4 { ty = -ro.y / rd.y; }
    let tz = D / dzc;
    let t = min(tz, min(tx, ty));
    let hp = ro + rd * t;
    let lit = step(0.30, id);
    let tint = mix(vec3<f32>(0.80, 0.78, 0.72), vec3<f32>(0.62, 0.70, 0.78), hash21(rc + vec2<f32>(3.0, 9.0)));
    var col = tint * 0.55;
    if t == ty && rd.y > 0.0 {
        // floor: carpet
        let tile = (floor(hp.x * 0.5) + floor(hp.z * 0.5));
        col = vec3<f32>(0.24, 0.25, 0.28) * (0.85 + 0.15 * fract(tile * 0.5));
    } else if t == ty {
        // ceiling with recessed light panels (these glow at night)
        let px = abs(fract(hp.x / 2.4 - 0.5) - 0.5) * 2.4;
        let pz = abs(fract(hp.z / 3.0 - 0.5) - 0.5) * 3.0;
        let panel = step(px, 0.55) * step(pz, 0.9);
        col = vec3<f32>(0.80) + panel * vec3<f32>(1.6, 1.5, 1.2) * (0.4 + night * 1.6) * lit;
    } else if t == tz {
        // back wall: partitions, a desk line and a door
        col = tint * 0.62;
        let yy = hp.y / H;
        if yy > 0.68 && id > 0.45 { col = vec3<f32>(0.20, 0.16, 0.13); }
        if hp.x > W * 0.35 && hp.x < W * 0.5 && yy > 0.28 { col = tint * 0.38; }
    } else {
        col = tint * 0.50;
    }
    let depthfade = exp(-t * 0.045);
    let day_gain = 0.07 + 0.05 * (1.0 - night);
    let gain = day_gain + night * 1.05 * lit;
    return col * gain * depthfade;
}


// ---- Tower cab interior lighting -------------------------------------------------------------------------------------
// The cab is lit by 36 recessed LED troffers (rings of 6 / 12 / 18 at 2.0 / 4.2 / 6.4 m in the model's reference units),
// daylight pours in through the glass ring, the console monitors add cool bounce.  Per fragment only the three nearest
// troffers of each ring are evaluated (angular indexing), with soft "area light" falloff / roughness widening.
struct CabLit {
    diff: vec3<f32>,
    spec: vec3<f32>,
}

fn cab_troffers(p: vec3<f32>, n: vec3<f32>, v: vec3<f32>, rough: f32, f0: vec3<f32>, cab_c: vec2<f32>, floor_y: f32, s: f32, night: f32) -> CabLit {
    var out: CabLit;
    out.diff = vec3<f32>(0.0);
    out.spec = vec3<f32>(0.0);
    let q = p.xz - cab_c;
    let th = atan2(q.x, -q.y);
    let TAU = 6.2831853;
    let ly = floor_y + 3.338;
    // LED troffer colour (4000 K) - a little brighter by night when it is the only source
    let lcol = vec3<f32>(1.0, 0.955, 0.86) * mix(9.0, 11.0, night);
    var ring_rho = array<f32, 3>(2.0, 4.2, 6.4);
    var ring_cnt = array<f32, 3>(6.0, 12.0, 18.0);
    var ring_off = array<f32, 3>(0.0, 0.13, 0.0);
    for (var r = 0; r < 3; r = r + 1) {
        let cnt = ring_cnt[r];
        let k0 = round(th / TAU * cnt - ring_off[r]);
        for (var dk = -1; dk <= 1; dk = dk + 1) {
            let a = TAU * (k0 + f32(dk) + ring_off[r]) / cnt;
            let lp = vec3<f32>(cab_c.x + sin(a) * ring_rho[r] * s, ly, cab_c.y - cos(a) * ring_rho[r] * s);
            let lv = lp - p;
            let d2 = dot(lv, lv);
            let d = sqrt(d2);
            let L = lv / max(d, 0.001);
            let ndl = dot(n, L);
            let wrapped = clamp((ndl + 0.45) / 1.45, 0.0, 1.0);
            // luminous panel faces down: dim at grazing angles
            let emit = 0.30 + 0.70 * clamp(-L.y, 0.0, 1.0);
            let att = emit / (d2 + 0.8);
            out.diff += lcol * att * wrapped;
            // area-light highlight: widen the lobe with the panel's apparent size
            let rr = clamp(rough + 0.34 / max(d, 0.7), 0.06, 1.0);
            let H = normalize(L + v);
            let ndv = max(dot(n, v), 0.001);
            out.spec += lcol * att * ggx_spec(max(dot(n, H), 0.0), ndv, max(ndl, 0.001), rr, f0) * max(ndl, 0.0) * 1.6 * (1.0 - 0.75 * smoothstep(0.55, 0.95, rough));
        }
    }
    return out;
}


// Analytic radiance of the cab seen from inside: LED troffers on the acoustic ceiling, the sky through the glass ring (with
// mullions), knee wall, header, dark carpet.  Used for reflections on metal / gloss surfaces and on the glass itself.
fn cab_env(p: vec3<f32>, d: vec3<f32>, cab_c: vec2<f32>, floor_y: f32, s: f32, night: f32, sky: vec3<f32>, rough: f32) -> vec3<f32> {
    let TAU = 6.2831853;
    let rw = 8.7 * s;
    let dxz = d.xz;
    let pxz = p.xz - cab_c;
    // distance along the ray to the glass cylinder (solve |pxz + t dxz| = rw)
    let a = dot(dxz, dxz);
    var t_wall = 1.0e9;
    if a > 1.0e-6 {
        let b = dot(pxz, dxz);
        let c = dot(pxz, pxz) - rw * rw;
        let disc = b * b - a * c;
        if disc > 0.0 {
            t_wall = (-b + sqrt(disc)) / a;
        }
    }
    let ceil_y = floor_y + 3.34;
    var col = vec3<f32>(0.0);
    let soft = clamp(rough * 0.9 + 0.012, 0.012, 0.7);
    var t_ceil = 1.0e9;
    if d.y > 0.01 {
        t_ceil = (ceil_y - p.y) / d.y;
    }
    var t_floor = 1.0e9;
    if d.y < -0.01 {
        t_floor = (floor_y - p.y) / d.y;
    }
    let tmin = min(t_wall, min(t_ceil, t_floor));
    let hit = p + d * tmin;
    let hq = hit.xz - cab_c;
    let lamp = vec3<f32>(1.0, 0.955, 0.86) * mix(3.4, 4.4, night);
    if tmin == t_ceil {
        // acoustic tile lit by the panels (brighter near them), with the grid lines
        var base = vec3<f32>(0.30, 0.305, 0.30) * mix(1.0, 1.3, night);
        let th = atan2(hq.x, -hq.y);
        let r = length(hq) / s;
        var emit = 0.0;
        var halo = 0.0;
        for (var ri = 0; ri < 3; ri = ri + 1) {
            let rho = select(select(2.0, 4.2, ri == 1), 6.4, ri == 2);
            let cnt = select(select(6.0, 12.0, ri == 1), 18.0, ri == 2);
            let off = select(0.0, 0.13, ri == 1);
            let k = round(th / TAU * cnt - off);
            let da = th - TAU * (k + off) / cnt;
            let dar = atan2(sin(da), cos(da));
            let tang = abs(dar) * rho;
            let rad = abs(r - rho);
            emit = max(emit, (1.0 - smoothstep(0.30 - soft * 0.3, 0.30 + soft * 0.3 + 0.01, tang)) * (1.0 - smoothstep(0.60 - soft * 0.3, 0.60 + soft * 0.3 + 0.01, rad)));
            halo = max(halo, exp(-(tang * tang + rad * rad * 0.35) * 0.9));
        }
        col = mix(base * (1.0 + 1.4 * halo), lamp, emit);
    } else if tmin == t_wall {
        let hy = hit.y - floor_y;
        let ang = atan2(hq.x, -hq.y);
        let mull = abs(fract(ang / TAU * 20.0 + 0.5) - 0.5) * 2.0;
        if hy > 0.85 && hy < 3.15 {
            let mk = smoothstep(0.035 + soft * 0.1, 0.07 + soft * 0.1, mull);
            col = mix(vec3<f32>(0.02), sky, mk);
        } else if hy <= 0.85 {
            col = vec3<f32>(0.10, 0.108, 0.12) * mix(1.0, 1.4, night);
        } else {
            col = vec3<f32>(0.02, 0.022, 0.026);
        }
    } else {
        col = vec3<f32>(0.075, 0.08, 0.09) * mix(1.0, 1.5, night);
    }
    return col;
}

@fragment
fn fs_world(in: WorldOut) -> @location(0) vec4<f32> {
    let base_n = normalize(in.world_normal);
    let v_vec = u.cam_pos.xyz - in.world_pos;
    let dist = length(v_vec);
    let v = v_vec / max(dist, 0.001);
    let l = normalize(u.sun_dir.xyz);
    let h = normalize(l + v);

    let layer_idx = clamp(i32(in.tex_params.x + 0.5), 0, 22);
    // negative tex_params.y marks an authored-model part: its GLB texture id is -(y + 1), z = metres per object-space repeat
    let is_mt = in.tex_params.y < -0.5;
    let tiled_uv = select(in.uv * in.tex_params.yz, in.uv, is_mt);
    var tex_sample = textureSample(t_albedo, s_albedo, tiled_uv, layer_idx);
    var pbr_sample = textureSample(t_pbr, s_albedo, tiled_uv, layer_idx);
    let tex_blend = clamp(in.tex_params.w, 0.0, 1.0);
    // Stochastic anti-tiling for the photo-scanned layers (asphalt, ground, concrete, roofing): a second, rotated and
    // rescaled lookup is blended in by large-scale noise so the repeat of the bitmap never reads at any distance.
    let uv_dx = dpdx(tiled_uv);
    let uv_dy = dpdy(tiled_uv);
    let mt_dx = dpdx(in.obj_pos);
    let mt_dy = dpdy(in.obj_pos);
    if (layer_idx == 0 || layer_idx == 1 || layer_idx == 2 || layer_idx == 9) && tex_blend > 0.2 && dist < 900.0 {
        let ang = 1.13;
        let uv2 = rot2(tiled_uv, ang) * 0.87 + vec2<f32>(0.37, 0.71);
        let a2 = textureSampleGrad(t_albedo, s_albedo, uv2, layer_idx, rot2(uv_dx, ang) * 0.87, rot2(uv_dy, ang) * 0.87);
        var p2 = textureSampleGrad(t_pbr, s_albedo, uv2, layer_idx, rot2(uv_dx, ang) * 0.87, rot2(uv_dy, ang) * 0.87);
        let nxy = rot2(p2.xy * 2.0 - vec2<f32>(1.0), -ang) * 0.5 + vec2<f32>(0.5);
        p2 = vec4<f32>(nxy, p2.zw);
        let wgt = smoothstep(0.30, 0.70, noise2d(tiled_uv * 0.23 + vec2<f32>(7.0, 3.0)) * 0.7 + noise2d(tiled_uv * 0.071 + vec2<f32>(1.0, 9.0)) * 0.3)
            * (1.0 - smoothstep(500.0, 900.0, dist));
        tex_sample = mix(tex_sample, a2, wgt);
        pbr_sample = mix(pbr_sample, p2, wgt);
    }
    // screen-space tangent frame for interior mapping (computed in uniform control flow)
    let dp1 = dpdx(in.world_pos);
    let dp2 = dpdy(in.world_pos);
    let duv1 = dpdx(in.uv);
    let duv2 = dpdy(in.uv);
    let det = duv1.x * duv2.y - duv2.x * duv1.y;
    let idet = select(0.0, 1.0 / det, abs(det) > 1e-12);
    let frame_T = (dp1 * duv2.y - dp2 * duv1.y) * idet;
    let frame_B = (dp2 * duv1.x - dp1 * duv2.x) * idet;
    let frame_Tm = length(frame_T);
    let frame_Bm = length(frame_B);
    g_px = clamp(dist * 0.0017 / max(dot(base_n, v), 0.07), 0.0004, 40.0);

    // Pattern mode 7: soft volumetric light beam (cone apex at the lamp). Fades along the axis and towards the silhouette
    // so it reads as scattered light in haze instead of a hard solid triangle.
    if abs(in.material_params.z - 7.0) < 0.5 {
        if in.uv.y > 1.5 { discard; }
        let ndv = abs(dot(base_n, v));
        let axial = pow(clamp(1.0 - in.uv.y, 0.0, 1.0), 1.6);
        let rim = pow(ndv, 3.0);
        let flick = 0.96 + 0.04 * sin(u.env_params.x * 37.0);
        let a = in.base_color_alpha.a * rim * axial * flick;
        let col = in.emissive_rgb_str.rgb * in.emissive_rgb_str.a;
        return vec4<f32>(col, a);
    }

    // Pattern mode 62: volumetric smoke puff (sphere). material_params.x = per-puff seed, .y = age 0..1 (older = wispier).
    // The sphere silhouette is dissolved by 3D noise, lit by wrapped sun + sky ambient + forward scatter, tinted by base colour;
    // emissive adds fire light that glows through the young core.
    if abs(in.material_params.z - 62.0) < 0.5 {
        let seed = in.material_params.x;
        let age = clamp(in.material_params.y, 0.0, 1.0);
        let ndv = abs(dot(base_n, v));
        let q = in.obj_pos * 4.6 + vec3<f32>(seed * 13.7, seed * 7.1 - u.env_params.x * 0.5, seed * 3.3);
        let nz = noise3d(q) * 0.52 + noise3d(q * 2.07 + vec3<f32>(5.2, 1.3, 8.1)) * 0.30 + noise3d(q * 4.3 + vec3<f32>(2.0, 9.0, 4.0)) * 0.18;
        let edge = pow(ndv, 0.9);
        let erode = mix(0.10, 0.52, age);
        let dens = smoothstep(erode, erode + 0.38, nz) * edge;
        let wrap = clamp(dot(base_n, l) * 0.5 + 0.5, 0.0, 1.0);
        let fwd = pow(max(dot(v, -l), 0.0), 5.0);
        let amb = compute_sky_base(vec3<f32>(0.0, 1.0, 0.0), l, u.env_params.y) * 0.9;
        let sun = u.sun_color.rgb * (1.0 - u.env_params.y);
        let lit = in.base_color_alpha.rgb * (sun * (0.22 + 0.78 * wrap) * 0.9 + amb * 0.75) + sun * fwd * 0.35 * in.base_color_alpha.rgb;
        let glow = in.emissive_rgb_str.rgb * in.emissive_rgb_str.a * pow(1.0 - age, 7.0) * (0.4 + 0.6 * nz);
        return vec4<f32>(lit + glow, clamp(in.base_color_alpha.a * dens, 0.0, 1.0));
    }
    // Pattern mode 63: flame / fireball lick (sphere or cone). x = seed, y = age. Hot white-yellow core, orange body,
    // dark red fringe; flickers with scrolling noise; HDR emissive so bloom carries the glow.
    if abs(in.material_params.z - 63.0) < 0.5 {
        let seed = in.material_params.x;
        let age = clamp(in.material_params.y, 0.0, 1.0);
        let ndv = abs(dot(base_n, v));
        let q = in.obj_pos * 4.0 + vec3<f32>(seed * 9.1, seed * 4.7 - u.env_params.x * 3.2, seed * 2.3);
        let nz = noise3d(q) * 0.6 + noise3d(q * 2.3 + vec3<f32>(3.0, 7.0, 1.0)) * 0.4;
        let core = clamp(pow(ndv, 1.5) * (1.1 - age) * (0.6 + 0.8 * nz), 0.0, 1.0);
        let col = mix(vec3<f32>(0.55, 0.10, 0.02), mix(vec3<f32>(1.0, 0.45, 0.06), vec3<f32>(1.0, 0.86, 0.50), core * core), clamp(core * 1.4, 0.0, 1.0));
        let a = clamp((nz - 0.18 - age * 0.35) * 2.6, 0.0, 1.0) * pow(ndv, 0.7) * in.base_color_alpha.a;
        return vec4<f32>(col * in.emissive_rgb_str.a * (1.0 - age * 0.6), a);
    }

    // Baked real-world land cover (R forest, G water, B built-up, A farmland); none when half-extent is 0
    let lc_half = u.geo_params.x;
    let lc_uv = in.world_pos.xz / max(2.0 * lc_half, 1.0) + vec2<f32>(0.5);
    let lc_in = lc_half > 0.0 && lc_uv.x > 0.0 && lc_uv.x < 1.0 && lc_uv.y > 0.0 && lc_uv.y < 1.0;
    let lcv = select(vec4<f32>(0.0), textureSampleLevel(t_landcover, s_albedo, clamp(lc_uv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0), lc_in);
    let lc_ok = lc_in;

    // True tangent-space PBR normal perturbation via cotangent frame
    let n_map_xy = pbr_sample.xy * 2.0 - vec2<f32>(1.0, 1.0);
    let pmode_pre = i32(in.material_params.z + 0.5);
    // procedural pavements / facades carry their own micro-relief; the tiled texture normal would only add visible repetition
    let tex_n_k = select(select(0.92, 0.12, pmode_pre == 1), 0.0, pmode_pre >= 40);
    let norm_str = tex_blend * (1.0 - smoothstep(180.0, 1400.0, dist)) * select(0.92, 0.0, layer_idx == 8 || layer_idx == 22) * tex_n_k / 0.92;
    var n = perturb_normal(base_n, v_vec, tiled_uv, n_map_xy, norm_str);

    var albedo = in.base_color_alpha.rgb * mix(vec3<f32>(1.0), tex_sample.rgb, tex_blend);
    var emissive = in.emissive_rgb_str.rgb * in.emissive_rgb_str.a;
    var rough = mix(clamp(in.material_params.x, 0.04, 1.0), clamp(pbr_sample.b, 0.04, 0.98), tex_blend * 0.72);
    var ao = mix(1.0, clamp(pbr_sample.a, 0.25, 1.0), tex_blend * 0.85);
    var metal = in.material_params.y;
    let pmode = i32(in.material_params.z + 0.5);
    let unlit = in.material_params.w;
    var glass_amt = 0.0;

    // Layer 3 active windows (mirrored architectural glass by day, warm/cool illuminated offices at dusk/night)
    if layer_idx == 3 && tex_blend > 0.2 {
        let win_mask = tex_sample.a;
        rough = mix(0.38, 0.045, win_mask);
        metal = mix(metal, 0.32, win_mask);
        let night_boost = smoothstep(0.28, 0.82, u.env_params.y) * 2.8;
        let flicker = 0.92 + 0.08 * sin(u.env_params.x * 1.4 + in.world_pos.x * 0.07);
        emissive += tex_sample.rgb * win_mask * (night_boost * flicker + 0.06);
    }

    // Layers 11-15: airline livery masks (R primary, G secondary, B grey); emissive.rgb carries the secondary colour
    // Real glass: reflective pane with a lit, ray-marched interior behind it (layers 3 and 10, pane texels only)
    if (layer_idx == 3 || layer_idx == 10) && tex_blend > 0.2 && pbr_sample.b < 0.12 && dist < 650.0 && length(frame_T) > 0.01 && length(frame_B) > 0.01 {
        let night_i = smoothstep(0.25, 0.8, u.env_params.y);
        let cell = select(vec2<f32>(2.0, 1.0), vec2<f32>(2.0, 2.0), layer_idx == 3);
        let uvc = in.uv * in.tex_params.yz;
        var room = interior_room(in.world_pos, uvc, -v, frame_T, frame_B, base_n, cell, night_i, base_n);
        room *= 1.0 - smoothstep(350.0, 650.0, dist);
        // per-wall-section glazing type: clear (shows the interior), or tinted solar-control glass (bronze / green / grey-blue)
        // with a fully reflective, opaque look (no interior modelled behind it)
        let gsec = hash21(floor(in.world_pos.xz / 36.0) + vec2<f32>(17.0, 5.0));
        albedo = vec3<f32>(0.012, 0.018, 0.024);
        glass_amt = 1.0;
        emissive = room;
        rough = 0.035;
        metal = 0.0;
        if gsec > 0.72 {
            var tint = vec3<f32>(0.10, 0.075, 0.045);        // bronze
            if gsec > 0.94 { tint = vec3<f32>(0.03, 0.09, 0.06); }      // green
            else if gsec > 0.83 { tint = vec3<f32>(0.04, 0.06, 0.09); } // blue-grey
            albedo = tint;
            emissive = room * 0.12 + tint * 0.2;
            glass_amt = 1.8;
            rough = 0.02;
            metal = 0.18;
        }
    }

    if layer_idx >= 11 && layer_idx <= 15 && tex_blend > 0.2 {
        // bilinear magnification rounds the stripe edges of the mask: re-sharpen them close up (fades out with distance so thin
        // stripes survive mip-mapping)
        let m0 = tex_sample.rgb;
        let m = mix(m0, smoothstep(vec3<f32>(0.42), vec3<f32>(0.58), m0), 1.0 - smoothstep(40.0, 160.0, dist));
        var c = vec3<f32>(0.93, 0.94, 0.95);
        let body = in.base_color_alpha.rgb;
        let sec = in.emissive_rgb_str.rgb;
        if layer_idx == 15 {
            c = mix(body, sec, m.g);
            c = mix(c, vec3<f32>(0.93, 0.94, 0.95), m.b);
        } else {
            c = mix(c, body, m.r);
            c = mix(c, sec, m.g);
            c = mix(c, vec3<f32>(0.50, 0.52, 0.56), m.b);
        }
        albedo = c;
        emissive = vec3<f32>(0.0);
    }

    // Layer 10 curtain-wall: lit interiors (blinds bays) glow at night
    if layer_idx == 10 && tex_sample.a < 0.7 {
        let night = smoothstep(0.25, 0.8, u.env_params.y);
        emissive += vec3<f32>(1.0, 0.82, 0.52) * tex_sample.rgb * night * 2.2;
    }

    // Layer 16 shopfronts: lit interiors and fascia signs glow at night
    if layer_idx == 16 && tex_sample.a < 0.7 {
        let night = smoothstep(0.2, 0.7, u.env_params.y);
        emissive += tex_sample.rgb * (night * 2.6 + 0.05);
    }

    // Layer 5 aircraft cabin windows
    if layer_idx == 5 && tex_sample.a > 0.3 {
        rough = 0.04;
        emissive += vec3<f32>(1.0, 0.86, 0.58) * (0.30 + u.env_params.y * 0.75);
    }

    // Layer 8 crisp glowing STARS+ ATC monitor screen inside tower cab
    if (layer_idx == 8 || layer_idx == 22) && tex_blend > 0.2 {
        if layer_idx == 8 && pmode >= 90 && pmode < 100 {
            // colleagues' screens are alive: a radar sweep with afterglow over the scope, slowly drifting blips, the strip
            // list's highlight stepping down the bay and a blinking cursor. pmode 90..99 seeds each screen differently.
            let sd = f32(pmode - 90) * 0.731 + 0.17;
            let t = u.env_params.x;
            let uvs = in.uv;
            let rx = (uvs.x - 0.335) / 0.26;
            let ry = (uvs.y - 0.50) / 0.34;
            let rr = length(vec2<f32>(rx, ry));
            if uvs.x < 0.62 && uvs.y > 0.135 && uvs.y < 0.87 && rr < 1.0 {
                let ang = atan2(ry, rx);
                let sw = t * (1.05 + sd * 0.2) + sd * 6.2831;
                let lag = fract((sw - ang) / 6.2831853);
                emissive += vec3<f32>(0.10, 0.85, 0.40) * exp(-lag * 7.0) * 0.55 * (1.0 - rr * 0.4);
                for (var k = 0; k < 4; k = k + 1) {
                    let fk = f32(k);
                    let ba = sd * 9.0 + fk * 1.7 + t * (0.010 + 0.006 * fk) * select(1.0, -1.0, k % 2 == 1);
                    let br = 0.25 + 0.55 * fract(sd * 3.3 + fk * 0.37 + t * 0.004);
                    let bp = vec2<f32>(cos(ba), sin(ba)) * br;
                    let bd = length(vec2<f32>(rx, ry) - bp);
                    let fresh = exp(-fract((sw - ba) / 6.2831853) * 3.0);
                    emissive += vec3<f32>(0.40, 1.0, 0.55) * (1.0 - smoothstep(0.025, 0.05, bd)) * (0.5 + 1.4 * fresh);
                }
            } else if uvs.x > 0.65 && uvs.x < 0.93 && uvs.y > 0.34 && uvs.y < 0.87 {
                let row = floor(uvs.y * 9.0);
                let hl = floor(fract(t * 0.045 + sd) * 5.0) + 3.0;
                emissive += vec3<f32>(0.25, 0.45, 0.9) * select(0.0, 0.35, row == hl);
                if row == 7.0 && uvs.x > 0.67 && uvs.x < 0.68 && fract(t * 0.8 + sd) < 0.5 {
                    emissive += vec3<f32>(0.9, 0.95, 1.0);
                }
            }
        }
        // LCD sub-structure: the pixel grid shows up when the screen is close enough to resolve it (1280x720 panel)
        let pxf = fract(in.uv * vec2<f32>(1280.0, 720.0));
        let gridm = smoothstep(0.0, 0.16, pxf.x) * smoothstep(0.0, 0.16, pxf.y);
        let fp = max(length(duv1 * vec2<f32>(1280.0, 720.0)), length(duv2 * vec2<f32>(1280.0, 720.0)));
        let gk = 1.0 - smoothstep(0.55, 1.5, fp);
        let rgbm = vec3<f32>(1.0) + gk * 0.10 * vec3<f32>(cos(pxf.x * 6.2831 + 0.0), cos(pxf.x * 6.2831 - 2.094), cos(pxf.x * 6.2831 + 2.094));
        emissive += tex_sample.rgb * (0.85 + tex_sample.a * 1.05) * mix(1.0, 0.84 + 0.16 * gridm, gk) * rgbm;
        rough = 0.05;
    }

    // Authored-model PBR maps from the GLB: colour modulation (dirt, panel seams, wear), roughness / metal modulation and
    // a tangent-space normal map.  Tile families are projected in object space along the dominant normal axis, the
    // per-aircraft fuselage atlas uses the mesh UVs (t along the fuselage, angle around it).
    if is_mt && unlit < 0.5 {
        let mid = i32(-in.tex_params.y - 0.5);
        var mb = vec4<f32>(1.0);
        var mp = vec4<f32>(0.5, 0.5, 0.8, 1.0);
        var muv = in.uv;
        var mdx = uv_dx;
        var mdy = uv_dy;
        if mid >= 32 {
            mb = textureSampleGrad(t_mf_base, s_albedo, in.uv, mid - 32, uv_dx, uv_dy);
            mp = textureSampleGrad(t_mf_nrm, s_albedo, in.uv, mid - 32, uv_dx, uv_dy);
        } else {
            if in.tex_params.z > 0.0 {
                let an = abs(in.obj_n);
                let sc = 1.0 / in.tex_params.z;
                if an.x >= an.y && an.x >= an.z {
                    muv = in.obj_pos.zy * sc; mdx = mt_dx.zy * sc; mdy = mt_dy.zy * sc;
                } else if an.y >= an.z {
                    muv = in.obj_pos.xz * sc; mdx = mt_dx.xz * sc; mdy = mt_dy.xz * sc;
                } else {
                    muv = in.obj_pos.xy * sc; mdx = mt_dx.xy * sc; mdy = mt_dy.xy * sc;
                }
            }
            mb = textureSampleGrad(t_mt_base, s_albedo, muv, mid, mdx, mdy);
            mp = textureSampleGrad(t_mt_nrm, s_albedo, muv, mid, mdx, mdy);
        }
        // base colour is sampled linear (sRGB texture); the colour path here works on display-referred values (decoded at the end)
        albedo *= pow(max(mb.rgb, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.15));
        rough = clamp(rough * mp.b * 1.25, 0.04, 0.98);
        metal = clamp(metal * mp.a, 0.0, 1.0);
        let mk = 1.0 - smoothstep(120.0, 700.0, dist);
        n = perturb_normal_d(n, dp1, dp2, mdx, mdy, mp.xy * 2.0 - vec2<f32>(1.0), mk);
    }

    // Aircraft skin (pmode 64 painted skin with clearcoat, 65 bare/painted structure): airflow-aligned grime streaks, belly and
    // wing-root soiling, ambient occlusion on the undersides, and a thin clear-coat lobe over the livery paint.
    if pmode == 64 || pmode == 65 {
        let upf = clamp(base_n.y * 0.5 + 0.5, 0.0, 1.0);
        let op = in.obj_pos;
        let fl = smoothstep(0.50, 0.82, noise3d(op * vec3<f32>(1.7, 1.9, 0.16) + vec3<f32>(3.0, 1.0, 7.0)));
        let fl2 = noise3d(op * vec3<f32>(5.0, 5.0, 0.6) + vec3<f32>(9.0, 2.0, 4.0));
        let belly = (1.0 - upf) * (1.0 - upf);
        let wear = 0.5 * fl * (0.5 + 0.5 * fl2) + 0.42 * belly * (0.6 + 0.4 * fl2);
        let grime = mix(vec3<f32>(1.0), vec3<f32>(0.62, 0.60, 0.56), clamp(wear, 0.0, 0.65));
        albedo *= grime * (1.0 - 0.06 * fl2);
        ao *= mix(0.86, 1.0, upf);
        if pmode == 64 {
            g_coat = vec2<f32>(0.62, 0.055);
            rough = min(rough, 0.34);
        }
    }

    // World-space procedural materials: weathered pavement (pmode 1), land-cover terrain (pmode 2), ocean (pmode 4)
    if is_pavm(pmode) {
        // kind: 0 asphalt, 1 runway, 2 taxiway, 3 apron concrete, 4 major road, 5 minor road, 6 service road, 7 plain concrete
        var kind = 0;
        if pmode == 1 {
            kind = select(select(0, 3, layer_idx == 2), 1, in.tex_params.y > 2.0);
        } else if pmode == 43 { kind = 2; }
        else if pmode == 44 { kind = 3; }
        else if pmode == 45 { kind = 4; }
        else if pmode == 46 { kind = 5; }
        else if pmode == 51 { kind = 7; }
        g_kind = kind;
        var pTm = frame_Tm;
        var pLm = frame_Bm;
        if kind == 1 && pmode == 1 {
            pTm = in.model_dim.x;
            pLm = in.model_dim.y;
        }
        g_dimT = pTm;
        g_dimB = pLm;
        let pv = shade_pavement(in.world_pos, in.uv, dist, kind, in.base_color_alpha.rgb, u.env_params.w, pTm, pLm);
        albedo = pv.col;
        rough = pv.rough;
        ao *= pv.ao;
        n = normalize(n + vec3<f32>(g_dn.x, 0.0, g_dn.y));
    } else if pmode == 2 {
        let gr = shade_ground(in.world_pos, dist, albedo, n, u.env_params.w, lcv, lc_ok);
        albedo = gr.albedo;
        rough = gr.rough;
        n = gr.n;
        ao *= gr.ao;
        if u.geo_params.z > 0.5 {
            // sea & lakes: land-cover mask inside the raster, sea-level test beyond it
            var wm = select(1.0 - smoothstep(u.geo_params.y + 0.6, u.geo_params.y + 2.5, in.world_pos.y), smoothstep(0.35, 0.65, lcv.g), lc_ok);
            var sc = vec3<f32>(1.0);
            let near_shore = lc_ok && dist < 5000.0;
            var sd = 250.0;
            var s_built = 0.0;
            var sf: Surf;
            var has_surf = false;
            if near_shore {
                sc = shore_ctx(in.world_pos.xz);
                // the waterline from the smooth shore-distance field (not the stair-stepped land-cover texels),
                // slightly ragged
                let ss = shore_s(in.world_pos.xz);
                sd = ss.x;
                s_built = ss.y;
                wm = smoothstep(-0.35, 0.35, sd + (vn(in.world_pos.xz * 0.45) - 0.5) * 0.9);
                if abs(sd) < 90.0 {
                    let g = vec2<f32>(shore_d(in.world_pos.xz + vec2<f32>(3.0, 0.0)) - sd, shore_d(in.world_pos.xz + vec2<f32>(0.0, 3.0)) - sd);
                    sf = surf_at(in.world_pos.xz, sd, normalize(g + vec2<f32>(1e-5, 0.0)), dist, sc.z);
                    has_surf = true;
                }
            }
            let wl = in.world_pos.y - u.geo_params.y;
            // ---- tidal mudflats and salt marsh on low ground next to the water: wet silt, ripple marks, channels, pickleweed ----
            if near_shore && wm < 0.99 {
                let near_w = clamp(max(sc.x * 1.0, max(sc.y * 0.9, sc.z * 0.55)), 0.0, 1.0);
                let urb = smoothstep(0.35, 0.7, lcv.b);
                let flat_k = 1.0 - smoothstep(1.35, 3.2, wl);
                let mud_m = smoothstep(0.10, 0.55, near_w) * flat_k * (1.0 - urb) * (1.0 - wm);
                if mud_m > 0.01 {
                    let mp = in.world_pos.xz;
                    let tide = smoothstep(0.35, 0.8, sc.y);
                    // zonation: bare wet silt next to the water, cordgrass then pickleweed / salt-grass on the high marsh
                    let zone = smoothstep(0.15, 0.85, 1.0 - tide + (vfbm(mp * 0.012 + vec2<f32>(4.0, 8.0)) - 0.5) * 0.5);
                    let silt_c = mix(vec3<f32>(0.115, 0.098, 0.075), vec3<f32>(0.20, 0.17, 0.125), vfbm(mp * 0.05 + vec2<f32>(2.0, 5.0)));
                    var mc = silt_c * (0.82 + 0.36 * vn(mp * 7.0) * dfade(0.15));
                    // sinuous tidal channels: dark water-filled veins (domain-warped voronoi edges)
                    let wp2 = mp + (vec2<f32>(vn(mp * 0.021), vn(mp * 0.021 + 9.0)) - vec2<f32>(0.5)) * 60.0;
                    let vc = voronoi_cell(wp2 / 42.0 + vec2<f32>(11.0, 3.0));
                    let chan = (1.0 - smoothstep(0.018, 0.07, vc.y)) * (1.0 - zone * 0.6);
                    mc = mix(mc, vec3<f32>(0.04, 0.05, 0.05), chan);
                    // ripple marks left by the ebbing tide
                    let rip = 0.5 + 0.5 * sin(dot(mp, vec2<f32>(0.62, 0.78)) * 5.5 + vfbm(mp * 0.07) * 9.0);
                    mc *= mix(1.0, 0.86 + 0.20 * rip, dfade(0.4) * (1.0 - zone));
                    // vegetated marsh
                    let veg_n = vn(mp * 0.6) * 0.5 + vn(mp * 2.4) * 0.5;
                    let pickle = mix(vec3<f32>(0.30, 0.22, 0.10), vec3<f32>(0.20, 0.27, 0.10), vn(mp * 0.09 + 3.0)) * (0.65 + 0.7 * veg_n);
                    let marsh_cov = smoothstep(0.30, 0.65, zone + (veg_n - 0.5) * 0.35) * (1.0 - chan);
                    mc = mix(mc, pickle, marsh_cov * 0.9);
                    albedo = mix(albedo, mc, mud_m);
                    rough = mix(rough, mix(0.30 + 0.25 * vn(mp * 3.0), 0.9, marsh_cov), mud_m);
                    ao = mix(ao, 0.8 + 0.2 * veg_n, mud_m * marsh_cov);
                    g_veg = mix(g_veg, 0.6, mud_m * marsh_cov);
                    // wet-sheen on bare silt: glossy coat catches the sky
                    g_coat = vec2<f32>(mud_m * (1.0 - marsh_cov) * 0.55 * (1.0 - zone), 0.12);
                    let mn = vec3<f32>(vn(mp * 11.0) - 0.5, 0.0, vn(mp * 11.0 + 6.0) - 0.5) * 0.16 * dfade(0.08);
                    n = normalize(n + mn * mud_m);
                }
            }
            // ---- the waterline on land: rock revetment or sand strip, the wet band, and the swash sheet that runs
            // up with every wave and drains back ----
            if has_surf && sd < 0.6 {
                let mp = in.world_pos.xz;
                let x = max(-sd, 0.0);
                // built shore (revetments and sea walls within ~1 km of a runway, harbour edges in built-up areas),
                // sand beaches elsewhere
                let rockk = max(s_built, smoothstep(0.3, 0.6, lcv.b));
                let wstrip = mix(10.0, 5.0, rockk) * (0.7 + 0.6 * vn(mp * 0.03 + vec2<f32>(2.0, 7.0))) + sf.run_max;
                let strip = 1.0 - smoothstep(wstrip - 1.2, wstrip + 1.2, x + (vn(mp * 0.4) - 0.5) * 1.6);
                if strip > 0.001 {
                    // riprap: packed ~1.3 m boulders, dark gaps, grey to brown
                    let vc = voronoi_cell(mp / 1.3);
                    let gap = mix(0.7, smoothstep(0.02, 0.16, vc.y), dfade(0.5));
                    var rc = mix(vec3<f32>(0.42, 0.41, 0.38), vec3<f32>(0.52, 0.48, 0.41), vc.z) * (0.75 + 0.5 * vc.w);
                    rc *= 0.85 + 0.3 * vn(mp * 6.0) * dfade(0.1);
                    rc = mix(rc * 0.25, rc, gap);
                    // sand: pale, finely mottled
                    var snd = mix(vec3<f32>(0.50, 0.44, 0.33), vec3<f32>(0.42, 0.37, 0.28), vn(mp * 0.2));
                    snd *= 0.92 + 0.16 * vn(mp * 3.5) * dfade(0.2);
                    albedo = mix(albedo, mix(snd, rc, rockk), strip);
                    rough = mix(rough, mix(0.85, 0.75, rockk), strip);
                    ao = mix(ao, mix(1.0, mix(0.45, 1.0, gap), rockk), strip);
                    let bn = vec3<f32>(vn(mp * 1.6) - 0.5, 0.0, vn(mp * 1.6 + vec2<f32>(5.0, 3.0)) - 0.5) * 0.9 * rockk * dfade(0.6);
                    n = normalize(n + bn * strip);
                    g_veg = g_veg * (1.0 - strip);
                }
                // wet band up to the highest run-up; the sheet covering it right now; a bubbly front as it runs up.
                // Sub-pixel from the tower, so far away the bands give way to their time-averaged cover.
                let aa = smoothstep(0.35, 1.4, g_px);
                // (the wet band also widens with the footprint far away, so the shore keeps a dark wet edge from the cab)
                let wet_w = max(sf.run_max, g_px * 0.35 * smoothstep(0.6, 4.0, g_px));
                let wet = (1.0 - smoothstep(wet_w * 0.75, wet_w * 1.25 + 0.4, x)) * smoothstep(0.1, 0.4, sf.energy);
                let avg = (1.0 - smoothstep(0.0, sf.run_max + 0.3, x)) * 0.45;
                let sheet = mix(1.0 - smoothstep(sf.run - 0.35, sf.run + 0.05, x), avg, aa);
                let front = mix(smoothstep(sf.run - 1.0, sf.run - 0.2, x) * (1.0 - smoothstep(sf.run - 0.35, sf.run + 0.05, x)) * sf.up, avg * 0.35, aa);
                albedo *= mix(1.0, 0.58, wet);
                rough = mix(rough, 0.28, wet);
                albedo = mix(albedo, albedo * 0.7 + vec3<f32>(0.01, 0.025, 0.03), sheet * 0.6);
                rough = mix(rough, 0.06, sheet);
                n = normalize(mix(n, vec3<f32>(0.0, 1.0, 0.0), sheet * 0.7));
                g_coat = vec2<f32>(max(g_coat.x, wet * 0.35 + sheet * 0.6), 0.06);
                let fl = mix(0.6, smoothstep(0.35, 0.7, vn(mp * 2.2 + vec2<f32>(u.env_params.x * 0.5, 0.0)) * 0.6 + vn(mp * 6.5) * 0.4), dfade(0.4));
                let sfoam = clamp(front * 0.95 + sheet * 0.25 * fl, 0.0, 0.92) * mix(0.55, 1.0, fl);
                albedo = mix(albedo, vec3<f32>(0.86, 0.88, 0.88), sfoam);
                rough = mix(rough, 0.5, sfoam);
            }
            if wm > 0.01 {
                let ws = water_surface(in.world_pos.xz, dist);
                var wc = ws.albedo;
                var wr = ws.rough;
                var wn = ws.n;
                if near_shore {
                    // depth colour: sediment-laden green-brown shallows grading to deep slate blue offshore
                    let depth_k = clamp(sc.x * 0.35 + sc.y * 0.35 + sc.z * 0.30, 0.0, 1.0);
                    let deep = smoothstep(0.55, 1.0, depth_k);
                    let sed = vfbm(in.world_pos.xz * 0.01 + vec2<f32>(u.env_params.x * 0.01, 3.0));
                    let shallow_c = mix(vec3<f32>(0.115, 0.17, 0.12), vec3<f32>(0.19, 0.21, 0.14), sed);
                    wc = mix(shallow_c, wc, deep);
                    // surf (surf_at): shore-parallel waves, breaking crests, whitewater bores and the waterline foam
                    let t = u.env_params.x;
                    var foam = 0.0;
                    if has_surf {
                        wn = normalize(vec3<f32>(wn.x - sf.slope.x, wn.y, wn.z - sf.slope.y));
                        wc = mix(wc, wc * 1.7 + vec3<f32>(0.012, 0.045, 0.038), sf.crest * 0.45);
                        foam = sf.foam;
                        // far away (from the cab, 1-3 km at a grazing angle) the surf zone is under a pixel: keep the
                        // bright line of broken water and glare along the shore by widening it with the footprint
                        let far_k = smoothstep(0.6, 4.0, g_px);
                        foam = max(foam, (1.0 - smoothstep(0.0, max(2.5, g_px * 0.55), sd)) * far_k * mix(0.22, 0.6, smoothstep(0.4, 1.6, sf.energy)));
                        // the bottom shows through the last few metres of water
                        wc = mix(wc, wc * 1.35 + vec3<f32>(0.03, 0.026, 0.016), (1.0 - smoothstep(0.0, 3.5, sd)) * 0.55);
                    }
                    // whitecaps in wind-driven weather
                    let wxs = wx();
                    foam += (wxs.rain * 0.12 + wxs.storm * 0.35) * smoothstep(0.72, 0.9, vn(in.world_pos.xz * 0.55 + vec2<f32>(t * 0.9, t * 0.4))) * deep * (1.0 - smoothstep(250.0, 1500.0, dist)) * (1.0 - smoothstep(600.0, 2600.0, dist));
                    foam = clamp(foam, 0.0, 0.92) * (1.0 - smoothstep(3500.0, 5000.0, dist));
                    wc = mix(wc, vec3<f32>(0.86, 0.88, 0.88), foam);
                    wr = mix(wr, 0.55, foam);
                    wn = normalize(mix(wn, vec3<f32>(0.0, 1.0, 0.0), foam * 0.4));
                }
                g_water = wm;
                albedo = mix(albedo, wc, wm);
                rough = mix(rough, wr, wm);
                n = normalize(mix(n, wn, wm));
                ao = mix(ao, 1.0, wm);
            }
        }
    } else if pmode == 54 {
        // ---- Verge along pavement edges: a crumbly lip of soil and gravel at the pavement edge, a lusher run-off band
        //      and thinner, straw-tinted turf in the blast zone, then turf shaded exactly like the terrain (same ground
        //      texture, same shade_ground), so the verge melts into the surrounding grass with no visible boundary ----
        let sp_ = in.world_pos.xz;
        let band = max(in.tex_params.y, 0.5);                       // verge width (m) out from the pavement edge
        let d_out = (0.5 - abs(in.uv.x - 0.5)) * frame_Tm;          // m from the verge's outer edge
        let d_in = max(band - d_out, 0.0);                          // m from the pavement edge
        let tt = terrain_tex(sp_, dp1.xz, dp2.xz, dist);
        let gbase = TERRAIN_RGB * mix(vec3<f32>(1.0), tt.a.rgb, TERRAIN_TEX_BLEND);
        let n_t = perturb_normal_d(base_n, dp1, dp2, dp1.xz * 0.01, dp2.xz * 0.01, tt.p.xy * 2.0 - vec2<f32>(1.0),
            TERRAIN_TEX_BLEND * 0.92 * (1.0 - smoothstep(180.0, 1400.0, dist)));
        let gr = shade_ground(in.world_pos, dist, gbase, n_t, u.env_params.w, lcv, lc_ok);
        var vc = gr.albedo;
        let inner = 1.0 - smoothstep(0.0, band, d_in);
        let rw_k = smoothstep(4.0, 6.0, band);
        // run-off band: rain shed from the pavement keeps the turf 1-2 m out lusher and darker
        let lush = exp(-pow((d_in - 1.5) / 0.9, 2.0)) * inner;
        vc = mix(vc, vc * vec3<f32>(0.80, 0.93, 0.76), lush * 0.35);
        // blast / de-icer zone (mostly along runways): thinner, straw-tinted turf
        let dz = smoothstep(0.35, 0.7, vfbm(sp_ * 0.09 + vec2<f32>(4.0, 1.0))) * inner * mix(0.3, 1.0, rw_k);
        let straw = mix(vec3<f32>(0.47, 0.43, 0.29), vec3<f32>(0.36, 0.33, 0.24), vn(sp_ * 0.7)) * (0.85 + 0.3 * vn(sp_ * 4.0) * dfade(0.1));
        vc = mix(vc, mix(vc, straw, 0.55), dz);
        // the pavement lip: compacted soil and gravel, grass tufts growing over it, never reaching the outer edge
        let nz = vn(sp_ * 1.3) * 0.6 + vn(sp_ * 5.0 + 3.0) * 0.4;
        let lip_w = mix(0.45, 1.1, rw_k);
        var lip = 1.0 - smoothstep(lip_w * 0.4, lip_w, d_in + (nz - 0.5) * 0.7);
        let tuft = smoothstep(0.58, 0.78, vn(sp_ * 3.1 + vec2<f32>(7.0, 2.0)) * 0.7 + vn(sp_ * 11.0) * 0.3);
        lip *= 1.0 - tuft * 0.8 * smoothstep(0.1, 0.5, d_in);
        lip *= 1.0 - smoothstep(band - 0.6, band, d_in);
        var dc = mix(vec3<f32>(0.43, 0.40, 0.34), vec3<f32>(0.31, 0.29, 0.25), vn(sp_ * 0.35 + 5.0));
        dc *= 0.80 + 0.40 * vn(sp_ * 31.0) * dfade(0.04) + 0.2 * (1.0 - dfade(0.04));
        dc = mix(dc, dc * 1.35, step(0.93, vh(floor(sp_ * 48.0))) * dfade(0.02));
        // tyre and brake dust blown off the pavement darkens the soil right at the edge
        dc *= 1.0 - 0.18 * (1.0 - smoothstep(0.0, 0.35, d_in));
        dc *= 1.0 - 0.35 * u.env_params.w;
        let sh0 = vn(sp_ * 24.0);
        let ln = normalize(base_n + vec3<f32>(-(vn((sp_ + vec2<f32>(0.01, 0.0)) * 24.0) - sh0), 0.0, -(vn((sp_ + vec2<f32>(0.0, 0.01)) * 24.0) - sh0)) / 0.01 * 0.03 * dfade(0.04));
        albedo = mix(vc, dc, lip);
        rough = mix(gr.rough, mix(0.94, 0.55, u.env_params.w * 0.6), lip);
        n = normalize(mix(gr.n, ln, lip));
        ao = gr.ao * mix(1.0, clamp(tt.p.a, 0.25, 1.0), TERRAIN_TEX_BLEND * 0.85) * mix(1.0, 0.92, lip);
        g_veg = g_veg * (1.0 - lip);
        g_puddle = g_puddle * (1.0 - lip);
    } else if pmode == 47 || pmode == 52 || pmode == 53 || (pmode >= 55 && pmode <= 58) {
        // ---- Building facades: windows with frames and reflective glass, panel joints, rain streaks, grime, splash band ----
        let wpb = in.world_pos;
        let td = normalize(vec2<f32>(-base_n.z, base_n.x) + vec2<f32>(1e-5, 0.0));
        let ws = dot(wpb.xz, td);
        let wy = wpb.y;
        let vert = 1.0 - smoothstep(0.25, 0.6, abs(base_n.y));
        let reg = hash21(floor(wpb.xz / 26.0) + vec2<f32>(3.0, 5.0));
        var fc = in.base_color_alpha.rgb;
        fc *= 0.90 + 0.18 * vn(vec2<f32>(ws, wy) * 0.15 + vec2<f32>(reg * 20.0, 1.0));
        let stucco = vn(vec2<f32>(ws, wy) * 22.0) * dfade(0.05) + vn(vec2<f32>(ws, wy) * 5.0) * 0.5 * dfade(0.2);
        fc *= 0.94 + 0.10 * stucco;
        var fr = 0.90;
        var glass = 0.0;
        if pmode == 47 {
            let bay = 3.0 + 1.4 * reg;
            let fh = 3.2 + 0.5 * hash21(vec2<f32>(reg * 9.0, 2.0));
            let cu = fract(ws / bay);
            let cv = fract((wy + 0.25) / fh);
            let wid = floor(ws / bay) + floor((wy + 0.25) / fh) * 31.0;
            let in_w = smoothstep(0.17, 0.19, cu) * (1.0 - smoothstep(0.81, 0.83, cu)) * smoothstep(0.28, 0.30, cv) * (1.0 - smoothstep(0.78, 0.80, cv));
            let frame = smoothstep(0.13, 0.15, cu) * (1.0 - smoothstep(0.85, 0.87, cu)) * smoothstep(0.24, 0.26, cv) * (1.0 - smoothstep(0.82, 0.84, cv));
            let has_win = step(1.8, wy) * 0.0 + select(1.0, 0.0, wy < 0.6 && hash21(vec2<f32>(wid, 4.0)) < 0.5);
            let win = in_w * vert * has_win;
            // dirt streaks run down from every sill (rain-washed grime below each window opening)
            let sill_s = smoothstep(0.27, 0.0, cv) * smoothstep(0.15, 0.20, cu) * (1.0 - smoothstep(0.80, 0.85, cu))
                * (0.35 + 0.65 * vn(vec2<f32>(cu * 16.0 + wid * 3.7, cv * 0.8)));
            fc *= 1.0 - 0.26 * sill_s * vert * has_win;
            // frame / sill
            fc = mix(fc, fc * 0.45 + vec3<f32>(0.10), frame * (1.0 - in_w) * vert * has_win * 0.85);
            fc = mix(fc, fc * 1.2, smoothstep(0.30, 0.26, cv) * smoothstep(0.20, 0.26, cv) * vert * 0.3);
            if win > 0.5 {
                glass = 1.0;
                let night_w = smoothstep(0.2, 0.8, u.env_params.y);
                let lit = step(0.62, hash21(vec2<f32>(wid, 7.0)));
                let curtain = mix(vec3<f32>(1.0, 0.78, 0.50), vec3<f32>(0.75, 0.85, 1.0), step(0.75, hash21(vec2<f32>(wid, 11.0))));
                let room = mix(vec3<f32>(0.05, 0.055, 0.06), vec3<f32>(0.16, 0.15, 0.13), cv) * (0.5 + hash21(vec2<f32>(wid, 2.0)));
                emissive += room * 0.28 + curtain * lit * night_w * 1.6 * (0.6 + 0.4 * cv);
                fc = vec3<f32>(0.020, 0.028, 0.036);
                fr = 0.04;
            }
        } else if pmode == 52 {
            // ---- aircraft hangar cladding (uv = metres along the wall, metres down from the eave): trapezoidal
            //      profile at 333 mm pitch on 1 m coated-steel sheets, end laps every 6.1 m, a translucent daylight band
            //      under the eave flashing, fastener rows and run-off streaks below every lap (the precast plinth is
            //      separate geometry, slot 142 in geomesh) ----
            let hu = in.uv.x;
            let hd = in.uv.y;                      // depth below the eave (m)
            let pr = fract(hu / 0.333);
            let tz = abs(pr - 0.5) * 2.0;          // 0 crest centre .. 1 valley
            let prof = smoothstep(0.42, 0.58, tz); // 1 in the wide pan, 0 on the rib crest
            let slope = (smoothstep(0.40, 0.48, tz) - smoothstep(0.52, 0.60, tz));
            let rk = dfade(0.10);
            fc *= mix(1.0, 0.90 + 0.12 * (1.0 - prof), rk);
            n = normalize(n + vec3<f32>(td.x, 0.0, td.y) * sign(pr - 0.5) * slope * 0.75 * rk * vert);
            let sheet = floor(hu / 1.0);
            let lap_i = floor(hd / 6.1);
            fc *= 0.955 + 0.06 * hash21(vec2<f32>(sheet, lap_i + reg * 17.0));
            let lap = aaline(abs(fract(hd / 6.1 + 0.5) - 0.5) * 6.1, 0.035) * step(1.0, hd);
            fc *= 1.0 - 0.30 * lap * vert;
            // stitch screws along each lap and on every 3rd rib
            let screws = step(0.8, vh(floor(vec2<f32>(hu / 0.333, hd * 2.0)))) * lap * dfade(0.03);
            fc *= 1.0 - 0.25 * screws;
            // run-off streaks hanging below each lap / the eave
            let below = fract(hd / 6.1);
            let streak = smoothstep(0.6, 0.95, vn(vec2<f32>(hu * 3.1, hd * 0.12) + vec2<f32>(reg * 19.0, 0.0))) * (1.0 - smoothstep(0.0, 0.7, below)) * 0.14;
            fc *= 1.0 - streak * vert;
            // eave flashing (0 .. 0.45 m) and translucent polycarbonate daylight band (1.0 .. 2.6 m below the eave)
            let flash = 1.0 - smoothstep(0.42, 0.46, hd);
            fc = mix(fc, vec3<f32>(0.80, 0.81, 0.83), flash * vert);
            let band = smoothstep(0.98, 1.02, hd) * (1.0 - smoothstep(2.58, 2.62, hd));
            let night_b = smoothstep(0.25, 0.8, u.env_params.y);
            fc = mix(fc, vec3<f32>(0.70, 0.74, 0.72) * (0.85 + 0.15 * (1.0 - prof)), band * vert);
            emissive += vec3<f32>(1.0, 0.93, 0.78) * band * vert * (0.10 + night_b * 1.3) * (0.8 + 0.2 * (1.0 - prof));
            metal = 0.25;
            fr = 0.42;
        } else if pmode == 55 {
            // ---- tilt-up concrete warehouse: cast panels with recessed reveals, dock doors, wall packs ----
            let pw = 4.8 + 1.8 * reg;
            let pidx = floor(ws / pw);
            let pr = hash21(vec2<f32>(pidx, reg * 13.0 + 2.0));
            fc *= 0.93 + 0.11 * pr;
            fc *= 0.95 + 0.10 * vn(vec2<f32>(ws, wy) * 0.9 + vec2<f32>(pr * 40.0, 2.0));
            let jv = abs(fract(ws / pw + 0.5) - 0.5) * pw;
            let jh = abs(fract(wy / 1.22 + 0.5) - 0.5) * 1.22;
            let gv = aaline(jv, 0.035);
            let gh = aaline(jh, 0.028) * step(1.2, wy);
            fc *= 1.0 - 0.34 * max(gv, gh) * vert;
            n = normalize(n + vec3<f32>(td.x, 0.0, td.y) * sign(fract(ws / pw + 0.5) - 0.5) * gv * 0.6 * dfade(0.05) * vert);
            // roll-up dock doors in runs along some wall sections
            let sec = floor(ws / 24.0);
            let door_run = step(0.45, hash21(vec2<f32>(sec, reg * 7.0 + 1.0)));
            let dcell = floor(ws / 4.4);
            let du = fract(ws / 4.4);
            let door = door_run * step(0.25, hash21(vec2<f32>(dcell, reg + 3.0))) * smoothstep(0.10, 0.12, du) * (1.0 - smoothstep(0.88, 0.90, du))
                * smoothstep(0.35, 0.40, wy) * (1.0 - smoothstep(3.55, 3.62, wy)) * vert;
            let slat = 0.5 + 0.5 * cos(wy * 52.0);
            let dcol = mix(vec3<f32>(0.62, 0.62, 0.58), vec3<f32>(0.34, 0.37, 0.38), step(0.5, hash21(vec2<f32>(sec, 5.0)))) * (0.9 + 0.1 * mix(1.0, slat, dfade(0.08)));
            fc = mix(fc, dcol, door);
            n = normalize(n + vec3<f32>(0.0, -(sin(wy * 52.0)) * 0.20 * dfade(0.06), 0.0) * door);
            // door frame shadow + dock bumpers + sodium wall packs
            fc *= 1.0 - 0.30 * door_run * (smoothstep(0.08, 0.10, du) - smoothstep(0.10, 0.12, du) + smoothstep(0.88, 0.90, du) - smoothstep(0.90, 0.92, du)) * step(wy, 3.7) * vert;
            let pack = door_run * step(0.5, hash21(vec2<f32>(dcell, 9.0))) * smoothstep(0.02, 0.0, abs(du - 0.5)) * smoothstep(0.1, 0.0, abs(wy - 4.1)) * vert;
            emissive += vec3<f32>(1.0, 0.75, 0.38) * pack * smoothstep(0.2, 0.7, u.env_params.y) * 4.0;
            fr = 0.88;
        } else if pmode == 56 {
            // ---- ribbed pre-finished metal cladding: vertical rib profile, horizontal seams, fasteners, rust bleed at the base ----
            let rib = 0.5 + 0.5 * cos(ws * 38.0);
            fc *= 0.88 + 0.16 * mix(0.5, rib, dfade(0.10));
            n = normalize(n + vec3<f32>(td.x, 0.0, td.y) * (-sin(ws * 38.0)) * 0.38 * dfade(0.10) * vert);
            let sheet = floor(ws / 0.91);
            fc *= 0.95 + 0.07 * hash21(vec2<f32>(sheet, reg * 9.0));
            let seam = aaline(abs(fract(wy / 3.05 + 0.5) - 0.5) * 3.05, 0.03);
            fc *= 1.0 - 0.28 * seam * vert;
            let fast = step(0.86, vh(floor(vec2<f32>(ws * 10.0, wy * 3.3)))) * seam * dfade(0.04);
            fc *= 1.0 - 0.15 * fast;
            fc = mix(fc, fc * vec3<f32>(0.62, 0.42, 0.30), smoothstep(0.55, 0.9, vn(vec2<f32>(ws * 5.0, wy * 0.25))) * (1.0 - smoothstep(0.0, 1.8, wy)) * 0.7);
            metal = 0.12;
            fr = 0.46;
        } else if pmode == 57 {
            // ---- houses: stucco or horizontal lap siding, double-hung windows with trim, doors / garage doors ----
            let siding = step(0.5, reg);
            if siding > 0.5 {
                let bd = 0.16;
                let sj = aaline(abs(fract(wy / bd + 0.5) - 0.5) * bd, 0.012) * dfade(0.08);
                fc *= 1.0 - 0.26 * sj * vert;
                fc *= 1.0 + 0.06 * (fract(wy / bd) - 0.5) * dfade(0.08);
                n = normalize(n + vec3<f32>(0.0, -sign(fract(wy / bd + 0.5) - 0.5) * sj * 0.5, 0.0) * vert);
            } else {
                fc *= 0.94 + 0.12 * vn(vec2<f32>(ws, wy) * 14.0) * dfade(0.07);
                n = normalize(n + vec3<f32>(vn(vec2<f32>(ws, wy) * 40.0) - 0.5, 0.0, vn(vec2<f32>(ws, wy) * 40.0 + 7.0) - 0.5) * 0.22 * dfade(0.04) * vert);
            }
            let bay = 3.3 + 0.9 * hash21(vec2<f32>(reg * 5.0, 1.0));
            let fh = 2.9;
            let cu = fract(ws / bay);
            let cv = fract((wy + 0.15) / fh);
            let wid = floor(ws / bay) + floor((wy + 0.15) / fh) * 29.0;
            let st = floor((wy + 0.15) / fh);
            let wx_ = smoothstep(0.30, 0.31, cu) * (1.0 - smoothstep(0.69, 0.70, cu));
            let wz_ = smoothstep(0.30, 0.31, cv) * (1.0 - smoothstep(0.80, 0.81, cv));
            let has = select(1.0, 0.0, hash21(vec2<f32>(wid, 4.0)) < 0.25);
            // ground-floor door or garage door in one bay of the wall
            let gar = select(0.0, 1.0, st < 0.5 && hash21(vec2<f32>(floor(ws / bay), reg * 3.0)) < 0.22);
            let trimw = smoothstep(0.26, 0.27, cu) * (1.0 - smoothstep(0.73, 0.74, cu)) * smoothstep(0.27, 0.28, cv) * (1.0 - smoothstep(0.84, 0.85, cv));
            let win = wx_ * wz_ * vert * has * (1.0 - gar);
            fc = mix(fc, vec3<f32>(0.92, 0.91, 0.88), trimw * (1.0 - wx_ * wz_) * vert * has * (1.0 - gar));
            let gdoor = gar * smoothstep(0.12, 0.13, cu) * (1.0 - smoothstep(0.88, 0.89, cu)) * (1.0 - smoothstep(2.15, 2.2, wy + 0.15)) * smoothstep(0.0, 0.02, wy) * vert;
            fc = mix(fc, vec3<f32>(0.86, 0.85, 0.82) * (0.92 + 0.08 * mix(1.0, 0.5 + 0.5 * cos(wy * 32.0), dfade(0.1))), gdoor);
            let sill_s = smoothstep(0.30, 0.0, cv) * wx_ * (0.35 + 0.65 * vn(vec2<f32>(cu * 20.0 + wid * 3.7, cv * 0.8)));
            fc *= 1.0 - 0.24 * sill_s * vert * has * (1.0 - gar);
            if win > 0.5 {
                glass = 1.0;
                let night_w = smoothstep(0.2, 0.8, u.env_params.y);
                let lit = step(0.55, hash21(vec2<f32>(wid, 7.0)));
                let curtain = mix(vec3<f32>(1.0, 0.78, 0.50), vec3<f32>(0.75, 0.85, 1.0), step(0.8, hash21(vec2<f32>(wid, 11.0))));
                emissive += vec3<f32>(0.06, 0.065, 0.07) * 0.28 + curtain * lit * night_w * 1.5 * (0.6 + 0.4 * cv);
                // muntin cross of the double-hung sash
                let mu = max(aaline(abs(cu - 0.5) * bay, 0.03), aaline(abs(cv - 0.555) * fh, 0.04));
                fc = mix(vec3<f32>(0.020, 0.028, 0.036), vec3<f32>(0.90, 0.9, 0.88), mu * dfade(0.2));
                fr = 0.04;
            }
        } else if pmode == 58 {
            // ---- brick veneer: running bond with per-brick colour, recessed mortar, soldier-course lintels, stone sills ----
            let bh = 0.0762;
            let bw = 0.215;
            let row = floor(wy / bh);
            let off = select(0.0, 0.5, (i32(row) & 1) == 1);
            let bu = ws / bw + off;
            let bid = vec2<f32>(floor(bu), row);
            let br = vh(bid + vec2<f32>(reg * 91.0, 3.0));
            let bu_f = abs(fract(bu) - 0.5) * bw;
            let bv_f = abs(fract(wy / bh) - 0.5) * bh;
            let mortar_d = min(0.5 * bw - bu_f, 0.5 * bh - bv_f);
            let mort = 1.0 - smoothstep(0.004, 0.009, mortar_d);
            let mort_vis = mort * dfade(0.07);
            let brick_c = fc * (0.72 + 0.50 * br) * mix(vec3<f32>(1.0), vec3<f32>(1.10, 0.95, 0.85), step(0.9, br));
            fc = mix(brick_c, vec3<f32>(0.60, 0.58, 0.54) * (0.9 + 0.2 * vn(vec2<f32>(ws, wy) * 80.0)), mort_vis);
            // far away the mortar averages into the tone
            fc = mix(fc, brick_c * 0.92, (1.0 - dfade(0.07)));
            let mgrad = vec2<f32>(smoothstep(0.012, 0.0, 0.5 * bw - bu_f) * sign(fract(bu) - 0.5), smoothstep(0.012, 0.0, 0.5 * bh - bv_f) * sign(fract(wy / bh) - 0.5));
            n = normalize(n + (vec3<f32>(td.x, 0.0, td.y) * mgrad.x + vec3<f32>(0.0, 1.0, 0.0) * mgrad.y) * 0.45 * dfade(0.05) * vert);
            fc *= 0.88 + 0.22 * vn(vec2<f32>(ws, wy) * 0.35);
            // punched windows on a 3.3 m storey grid
            let bay = 3.6 + 0.8 * reg;
            let fh = 3.3;
            let cu = fract(ws / bay);
            let cv = fract((wy + 0.2) / fh);
            let wid = floor(ws / bay) + floor((wy + 0.2) / fh) * 37.0;
            let in_x = smoothstep(0.30, 0.31, cu) * (1.0 - smoothstep(0.70, 0.71, cu));
            let in_y = smoothstep(0.30, 0.31, cv) * (1.0 - smoothstep(0.82, 0.83, cv));
            let has = select(1.0, 0.0, hash21(vec2<f32>(wid, 4.0)) < 0.12);
            let win = in_x * in_y * vert * has;
            // soldier-course lintel above and limestone sill below
            let lint = smoothstep(0.82, 0.83, cv) * (1.0 - smoothstep(0.88, 0.89, cv)) * smoothstep(0.27, 0.28, cu) * (1.0 - smoothstep(0.72, 0.73, cu)) * vert * has;
            let sillm = smoothstep(0.255, 0.265, cv) * (1.0 - smoothstep(0.30, 0.31, cv)) * smoothstep(0.27, 0.28, cu) * (1.0 - smoothstep(0.72, 0.73, cu)) * vert * has;
            fc = mix(fc, fc * vec3<f32>(0.78, 0.76, 0.74), lint * 0.6);
            fc = mix(fc, vec3<f32>(0.74, 0.72, 0.66) * (0.92 + 0.10 * vn(vec2<f32>(ws, wy) * 25.0)), sillm);
            let sill_s = smoothstep(0.26, 0.0, cv) * in_x * (0.3 + 0.7 * vn(vec2<f32>(cu * 18.0 + wid * 5.1, cv * 0.7)));
            fc *= 1.0 - 0.30 * sill_s * vert * has;
            if win > 0.5 {
                glass = 1.0;
                let night_w = smoothstep(0.2, 0.8, u.env_params.y);
                let lit = step(0.58, hash21(vec2<f32>(wid, 7.0)));
                let curtain = mix(vec3<f32>(1.0, 0.76, 0.48), vec3<f32>(0.78, 0.86, 1.0), step(0.78, hash21(vec2<f32>(wid, 11.0))));
                let room = mix(vec3<f32>(0.05, 0.055, 0.06), vec3<f32>(0.16, 0.15, 0.13), cv) * (0.5 + hash21(vec2<f32>(wid, 2.0)));
                emissive += room * 0.28 + curtain * lit * night_w * 1.6 * (0.6 + 0.4 * cv);
                let mu = max(aaline(abs(cu - 0.5) * bay, 0.05), aaline(abs(cv - 0.56) * fh, 0.05));
                fc = mix(vec3<f32>(0.020, 0.028, 0.036), vec3<f32>(0.88, 0.88, 0.86), mu * dfade(0.2));
                fr = 0.04;
            }
            fr = select(0.88, fr, glass > 0.5);
        } else {
            // parking structure: slab edges and dark open bays
            let band = fract((wy - 0.2) / 3.2);
            let open_b = smoothstep(0.30, 0.34, band) * (1.0 - smoothstep(0.80, 0.84, band)) * vert * step(0.8, 1.0 - 0.0) * step(0.9, abs(fract(ws / 2.5) - 0.5) * 2.0 + 0.4);
            fc = mix(fc, vec3<f32>(0.05, 0.05, 0.055), open_b * 0.9);
            fc *= 0.96 + 0.08 * vn(vec2<f32>(ws, wy) * 3.0);
        }
        // concrete panel joints
        let pj = aaline(min(abs(fract(ws / 3.0 + 0.5) - 0.5) * 3.0, abs(fract(wy / 1.6 + 0.5) - 0.5) * 1.6), 0.012);
        fc *= 1.0 - 0.18 * pj * vert * (1.0 - glass) * select(1.0, 0.0, pmode >= 55);
        // grime: rain streaks run down from sills and parapets, thicker near the ground (splash band + damp rise)
        let rs = vn(vec2<f32>(ws * 2.6, wy * 0.10) + vec2<f32>(reg * 31.0, 0.0)) * 0.6 + vn(vec2<f32>(ws * 9.0, wy * 0.35)) * 0.4;
        var grime = smoothstep(0.52, 0.86, rs) * (0.20 + 0.45 * (1.0 - smoothstep(0.0, 14.0, wy)));
        grime += (1.0 - smoothstep(0.0, 1.1, wy)) * 0.5 + (1.0 - smoothstep(0.0, 0.25, wy)) * 0.3;
        let moss = smoothstep(0.55, 0.9, vn(vec2<f32>(ws * 0.7, wy * 0.5) + 9.0)) * (1.0 - smoothstep(0.0, 1.6, wy)) * 0.5;
        fc = mix(fc, fc * vec3<f32>(0.42, 0.40, 0.38), clamp(grime, 0.0, 0.85) * (1.0 - glass) * vert);
        fc = mix(fc, vec3<f32>(0.20, 0.27, 0.12), moss * (1.0 - glass));
        albedo = fc;
        rough = mix(fr, 0.04, glass);
        if glass > 0.5 { glass_amt = 1.0; metal = 0.0; }
        ao = mix(0.78, 1.0, smoothstep(0.0, 1.2, wy));
        let wv = u.env_params.w;
        albedo *= 1.0 - 0.30 * wv * (1.0 - glass) * vert;
        rough = mix(rough, 0.45, wv * 0.4 * (1.0 - glass));
    } else if pmode == 59 {
        // ---- standing-seam metal roof: raised seams, panel laps, oil-canning sheen, streaking ----
        let rp = in.world_pos.xz;
        let rr = hash21(floor(rp / 90.0) + vec2<f32>(5.0, 2.0));
        let q = in.uv;   // metres, rotated onto the building's long axis by the mesh builder
        let pan = floor(q.x / 0.46);
        var rc = in.base_color_alpha.rgb * (0.90 + 0.14 * hash21(vec2<f32>(pan, floor(rr * 50.0))));
        rc *= 0.88 + 0.22 * vn(rp * 0.22 + vec2<f32>(rr * 30.0, 1.0));
        let sd = abs(fract(q.x / 0.46 + 0.5) - 0.5) * 0.46;
        let seam = aaline(sd, 0.026);
        rc *= 1.0 - 0.12 * seam;
        let lap = aaline(abs(fract(q.y / 7.0 + 0.5) - 0.5) * 7.0, 0.03);
        rc *= 1.0 - 0.16 * lap;
        let streak = vn(vec2<f32>(q.x * 1.3, q.y * 0.06) + vec2<f32>(rr * 20.0, 4.0));
        rc = mix(rc, rc * vec3<f32>(0.70, 0.67, 0.62), smoothstep(0.55, 0.9, streak) * 0.35);
        albedo = rc;
        rough = 0.34 + 0.2 * vn(rp * 0.4);
        metal = 0.25;
        let wr = u.env_params.w;
        albedo *= 1.0 - 0.20 * wr;
        rough = mix(rough, 0.18, wr * 0.6);
        // seam ridge relief across the panels: world-space direction of increasing q.x from the screen-space derivatives
        let ex2 = dp1.xz;
        let ey2 = dp2.xz;
        let det2 = ex2.x * ey2.y - ex2.y * ey2.x;
        let dqx = vec2<f32>(uv_dx.x, uv_dy.x);
        let gq = vec2<f32>(dqx.x * ey2.y - dqx.y * ex2.y, ex2.x * dqx.y - ey2.x * dqx.x) / select(1e-8, det2, abs(det2) > 1e-10);
        let ud = normalize(gq + vec2<f32>(1e-7, 0.0));
        let sgn = sign(fract(q.x / 0.46 + 0.5) - 0.5);
        n = normalize(n + vec3<f32>(ud.x, 0.0, ud.y) * sgn * 0.55 * seam * dfade(0.04) + vec3<f32>(vn(rp * 3.0) - 0.5, 0.0, vn(rp * 3.0 + 5.0) - 0.5) * 0.04);
    } else if pmode == 60 {
        // ---- asphalt shingle roof: staggered tab courses, granule noise, moss and rain-wash streaks ----
        let rp = in.world_pos.xz;
        let sdir = normalize(base_n.xz + vec2<f32>(1e-5, 0.0));
        let pdir = vec2<f32>(-sdir.y, sdir.x);
        let slope_k = 1.0 / max(base_n.y, 0.4);
        let along = dot(rp, sdir) * slope_k;
        let across = dot(rp, pdir);
        let course = floor(along / 0.145);
        let tab = floor(across / 0.33 + hash21(vec2<f32>(course, 1.0)) * 0.5 * 0.0 + select(0.0, 0.5, (i32(course) & 1) == 1));
        let sr = vh(vec2<f32>(tab, course) + vec2<f32>(17.0, 3.0));
        var rc = in.base_color_alpha.rgb * (0.78 + 0.40 * sr);
        let gran = vn(rp * 90.0) * 0.5 + vn(rp * 30.0) * 0.5;
        rc *= mix(1.0, 0.82 + 0.34 * gran, dfade(0.03));
        let cj = aaline(abs(fract(along / 0.145 + 0.5) - 0.5) * 0.145, 0.012) * dfade(0.08);
        let tj = aaline(abs(fract(across / 0.33 + select(0.0, 0.5, (i32(course) & 1) == 1) + 0.5) - 0.5) * 0.33, 0.008) * step(0.5, fract(along / 0.145)) * dfade(0.06);
        rc *= 1.0 - 0.38 * cj - 0.25 * tj;
        let reg = hash21(floor(rp / 30.0) + vec2<f32>(9.0, 1.0));
        rc = mix(rc, rc * vec3<f32>(0.55, 0.60, 0.50) + vec3<f32>(0.0, 0.03, 0.0), smoothstep(0.62, 0.9, vfbm(rp * 0.5 + vec2<f32>(reg * 20.0, 5.0))) * 0.5);
        rc *= 0.90 + 0.18 * vn(rp * 0.7 + vec2<f32>(reg * 9.0, 3.0));
        albedo = rc;
        rough = 0.93;
        let wr = u.env_params.w;
        albedo *= 1.0 - 0.28 * wr;
        rough = mix(rough, 0.55, wr * 0.5);
        n = normalize(n + vec3<f32>(sdir.x, 0.0, sdir.y) * (cj * 0.8 + (fract(along / 0.145) - 0.5) * 0.25 * dfade(0.08)) + vec3<f32>(vn(rp * 40.0) - 0.5, 0.0, vn(rp * 40.0 + 3.0) - 0.5) * 0.18 * dfade(0.04));
    } else if pmode == 67 {
        // ---- hangar door: multi-leaf sliding steel door on a box face (uv * tex_params.yz = (leaf coordinate 0..N,
        //      metres down from the top)): horizontal trapezoidal sheeting, leaf stiffeners and seals, a vision-panel
        //      strip, wicket doors, kick band, rubber bottom seal and the leaf number ----
        let nl = max(in.tex_params.y, 1.0);
        let hh = max(in.tex_params.z, 1.0);
        let lu = in.uv.x * nl;
        let li = floor(lu);
        let lf = fract(lu);
        let up = (1.0 - in.uv.y) * hh;        // metres above the threshold
        let lw = 12.0;                       // nominal leaf width for line widths
        let vtop = abs(base_n.y) > 0.5;
        var dc = in.base_color_alpha.rgb * (0.95 + 0.07 * hash21(vec2<f32>(li, 3.0)));
        // horizontal sheeting ribs every 0.25 m
        let rp = fract(up / 0.25);
        let rib = smoothstep(0.38, 0.5, abs(rp - 0.5) * 2.0);
        let rk = dfade(0.08);
        dc *= mix(1.0, 0.90 + 0.12 * rib, rk);
        n = normalize(n + vec3<f32>(0.0, (smoothstep(0.30, 0.45, rp) - smoothstep(0.55, 0.70, rp)) * 0.55 * rk, 0.0));
        // leaf edges: dark seal + a stiffener post at each side, a mid rail every 6 m
        let edge_d = min(lf, 1.0 - lf) * lw;
        let seal = aaline(edge_d, 0.06);
        let post = smoothstep(0.30, 0.26, edge_d) - seal;
        dc = mix(dc, vec3<f32>(0.03), seal);
        dc *= 1.0 - 0.10 * clamp(post, 0.0, 1.0);
        let rail = aaline(abs(fract(up / 6.0 + 0.5) - 0.5) * 6.0, 0.18) * step(1.5, up);
        dc *= 1.0 - 0.14 * rail;
        // vision-panel strip at 65-72 % of the height (wired glass, lit from inside at night)
        let vy0 = hh * 0.65;
        let vis = smoothstep(vy0, vy0 + 0.05, up) * (1.0 - smoothstep(vy0 + 1.35, vy0 + 1.40, up));
        let pane = step(0.08, fract(lf * 8.0)) * step(fract(lf * 8.0), 0.92) * step(0.04, lf) * step(lf, 0.96);
        let night_d = smoothstep(0.25, 0.8, u.env_params.y);
        let glassm = vis * pane;
        dc = mix(dc, vec3<f32>(0.10, 0.12, 0.13), glassm);
        emissive += vec3<f32>(1.0, 0.92, 0.76) * glassm * (0.05 + night_d * 1.8);
        // wicket (personnel) door in every 2nd leaf, kick band and the bottom rubber seal
        let wick = step(0.5, fract(li * 0.5)) * smoothstep(0.38, 0.385, lf) * (1.0 - smoothstep(0.455, 0.46, lf)) * step(up, 2.2);
        let wick_e = wick * (1.0 - step(0.39, lf) * step(lf, 0.45) * step(up, 2.15));
        dc = mix(dc, dc * 0.55, wick_e);
        let kick = 1.0 - smoothstep(0.85, 0.9, up);
        dc = mix(dc, dc * vec3<f32>(0.72, 0.70, 0.66), kick * 0.7);
        dc = mix(dc, vec3<f32>(0.02), 1.0 - smoothstep(0.08, 0.1, up));
        // big stencilled leaf number near the top of each leaf
        let num_c = abs(lf - 0.5) * lw;
        let num = step(num_c, 0.9) * smoothstep(hh * 0.86, hh * 0.86 + 0.05, up) * (1.0 - smoothstep(hh * 0.86 + 1.6, hh * 0.86 + 1.65, up))
            * step(0.45, vn(vec2<f32>(lf * lw * 2.6 + li * 7.0, up * 2.2)));
        dc = mix(dc, vec3<f32>(0.08, 0.09, 0.10), num * dfade(0.15) * 0.85);
        // dirt: streaks from the head track, darkened lower third from tugs and jet blast
        let st = smoothstep(0.6, 0.95, vn(vec2<f32>(lu * lw * 0.45, up * 0.08))) * smoothstep(hh * 0.5, hh, up) * 0.25;
        dc *= 1.0 - st - 0.18 * (1.0 - smoothstep(0.0, hh * 0.3, up)) * vn(vec2<f32>(lu * lw * 0.3, up * 0.5));
        if vtop { dc = in.base_color_alpha.rgb * 0.6; }
        albedo = dc;
        rough = mix(0.48, 0.05, glassm);
        metal = mix(0.35, 0.0, glassm);
        ao = 1.0 - 0.3 * seal;
    } else if pmode == 68 {
        // ---- barrel-vault hangar roof (unit cylinder lying along its local Y): standing seams running over the arch
        //      every 0.6 m along the length (tex_params.y = length in m), end laps, oil-canning and ponding stains ----
        let op = in.obj_pos;
        let along = (op.y + 0.5) * max(in.tex_params.y, 1.0);
        let arc = atan2(op.x, op.z);
        let sp = fract(along / 0.6);
        let seam = aaline(abs(sp - 0.5) * 0.6, 0.05);
        let sk = dfade(0.12);
        var rc = in.base_color_alpha.rgb * (0.92 + 0.10 * hash21(vec2<f32>(floor(along / 0.6), 4.0)));
        rc *= 1.0 - 0.18 * seam * sk;
        rc *= 0.96 + 0.08 * vn(vec2<f32>(along * 0.9, arc * 18.0)) * sk;    // oil-canning
        let lap = aaline(abs(fract(arc * 2.2 + 0.5) - 0.5) / 2.2 * 20.0, 0.04);
        rc *= 1.0 - 0.15 * lap;
        let crown = clamp(base_n.y, 0.0, 1.0);
        rc *= 1.0 - 0.22 * smoothstep(0.55, 0.9, vn(vec2<f32>(along * 0.08, arc * 3.0) + 4.0)) * crown;
        // smoke vents / roof lights in a row along the crown
        let vent = step(0.998, abs(cos(arc))) * step(fract(along / 18.0), 0.10);
        rc = mix(rc, vec3<f32>(0.30, 0.33, 0.34), vent);
        albedo = rc;
        rough = 0.38 + 0.12 * (1.0 - crown);
        metal = 0.55;
    } else if pmode == 69 {
        // ---- cast-in-place concrete (tower shaft): pour lifts every 1.5 m with a bleed line, panel form joints
        //      every 2.4 m round the shaft, form-tie holes, water-run streaks and darker weathering towards the base.
        //      obj_pos is model space with the shaft axis on +Y through the origin ----
        let op = in.obj_pos;
        let rad = length(op.xz);
        let wsr = atan2(op.x, op.z) * max(rad, 0.5);
        let wyy = op.y;
        var cc = in.base_color_alpha.rgb;
        let reg = vn(vec2<f32>(wsr * 0.12, wyy * 0.08));
        cc *= 0.90 + 0.14 * reg;
        cc *= 0.95 + 0.07 * vn(vec2<f32>(wsr, wyy) * 1.7) * dfade(0.3);
        let lift = floor(wyy / 1.5);
        cc *= 0.97 + 0.05 * hash21(vec2<f32>(lift, 2.0));
        let pour = aaline(abs(fract(wyy / 1.5 + 0.5) - 0.5) * 1.5, 0.018);
        cc *= 1.0 - 0.22 * pour;
        let form = aaline(abs(fract(wsr / 2.4 + 0.5) - 0.5) * 2.4, 0.012);
        cc *= 1.0 - 0.14 * form;
        let tie = (1.0 - smoothstep(0.012, 0.02, length(vec2<f32>(fract(wsr / 0.6 + 0.5) - 0.5, (fract(wyy / 0.75 + 0.5) - 0.5) * 1.25) * 0.6))) * dfade(0.03);
        cc *= 1.0 - 0.35 * tie;
        // streaks: run down from the expansion bands / the cab skirt, dark and long
        let runs = smoothstep(0.58, 0.92, vn(vec2<f32>(wsr * 1.9, wyy * 0.05) + 3.0)) * 0.55 + smoothstep(0.65, 0.95, vn(vec2<f32>(wsr * 6.0, wyy * 0.2))) * 0.25;
        let base_w = 1.0 - smoothstep(0.0, 6.0, wyy);
        cc = mix(cc, cc * vec3<f32>(0.62, 0.61, 0.58), clamp(runs * 0.5 + base_w * 0.45, 0.0, 0.7));
        albedo = cc;
        rough = 0.86;
        metal = 0.0;
        n = normalize(n + vec3<f32>(0.0, pour * 0.25 * dfade(0.05), 0.0));
        ao = 1.0 - 0.25 * tie - 0.1 * pour;
    } else if pmode == 70 {
        // ---- KSFO tower "torch" skin: SFO Silver ACM, ~1,500 curved trapezoidal panels whose joints spiral up the shaft.
        //      obj_pos is model space: the axis leans from (0, 0, 2) at the base to (0, 66.25, 0) at the flare rim and the
        //      plan is 4% oval (tools/sfo_landmarks.py tower_shaft) ----
        let op = in.obj_pos;
        let cz = 2.0 * (1.0 - op.y / 66.25);
        let q = vec2<f32>(op.x / 1.04, (op.z - cz) / 0.96);
        let rad = max(length(q), 0.5);
        let ang = atan2(q.x, q.y);
        let around = ang / 6.2831853;
        // 1.45 m rows that climb one row every third of a turn (spiral joints), 30 panels round -> trapezoids as r changes
        let rowf = op.y / 1.45 + around * 3.0;
        let row = floor(rowf);
        let colf = around * 30.0 + row * 0.5;
        let col = floor(colf);
        let jr = abs(fract(rowf + 0.5) - 0.5) * 1.45;
        let jc = abs(fract(colf + 0.5) - 0.5) * (6.2831853 * rad / 30.0);
        let joint = max(aaline(jr, 0.010), aaline(jc, 0.009));
        let ph = hash21(vec2<f32>(row, col) + vec2<f32>(3.1, 7.7));
        var cc = in.base_color_alpha.rgb * (0.975 + 0.05 * ph);
        // grime washes down from each horizontal joint; the base gets splash-back
        let below = fract(rowf) * 1.45;
        let streak = smoothstep(0.55, 0.95, vn(vec2<f32>(ang * rad * 2.3, op.y * 0.07) + 7.0)) * (1.0 - smoothstep(0.0, 1.3, 1.45 - below));
        let splash = 1.0 - smoothstep(0.0, 3.5, op.y);
        cc *= 1.0 - 0.12 * streak - 0.18 * splash;
        cc = mix(cc, cc * 0.45, joint * 0.7);
        albedo = cc;
        // mica-silver PVDF paint, not a mirror: a broad sheen that keeps the shaft pale on the shaded side too
        rough = 0.36 + 0.08 * ph + 0.2 * streak + 0.2 * splash;
        metal = 0.45 * (1.0 - joint);
        // oil-canning: every panel bows a little, so reflections break up panel by panel
        let tng = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), n) + vec3<f32>(1e-4, 0.0, 0.0));
        let pu = fract(colf) - 0.5;
        let pv = fract(rowf) - 0.5;
        n = normalize(n + (tng * pu * (0.05 + 0.06 * ph) + vec3<f32>(0.0, pv * 0.05, 0.0)) * dfade(0.4));
        ao = 1.0 - 0.3 * joint;
        // after dark the shaft is washed by ground floodlights from the base building roof, fading up the shaft
        emissive += cc * u.env_params.y * (0.05 + 0.16 * (1.0 - smoothstep(14.0, 44.0, op.y)));
    } else if pmode == 71 {
        // ---- KSFO tower landside glass ribbon: dark glazing, transoms every 1.5 m, and an LED wash behind it that
        //      slowly cycles colour after dark (emission strength = night from landmarks.rs) ----
        let op = in.obj_pos;
        let t = u.env_params.x;
        let mull = aaline(abs(fract(op.y / 1.5 + 0.5) - 0.5) * 1.5, 0.05);
        let hue = fract(t * 0.006 + op.y * 0.005);
        let led = clamp(abs(fract(vec3<f32>(hue) + vec3<f32>(0.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - 3.0) - 1.0, vec3<f32>(0.0), vec3<f32>(1.0));
        let wash = mix(vec3<f32>(0.85, 0.92, 1.0), led * 0.85 + 0.15, 0.8);
        let band = 0.7 + 0.3 * sin(op.y * 0.3 - t * 0.5);
        albedo = mix(in.base_color_alpha.rgb, vec3<f32>(0.62, 0.64, 0.66), mull);
        rough = 0.05 + mull * 0.3;
        metal = 0.5 * (1.0 - mull) + 0.3 * mull;
        emissive = wash * band * in.emissive_rgb_str.a * (1.0 - mull);
    } else if pmode == 61 {
        // ---- chain-link fence panel: diamond mesh as an alpha mask (uv = metres along, metres up) ----
        let msh = 0.060;
        let a1 = abs(fract((in.uv.x + in.uv.y) / msh) - 0.5) * msh * 0.7071;
        let a2 = abs(fract((in.uv.x - in.uv.y) / msh) - 0.5) * msh * 0.7071;
        let wire = max(1.0 - smoothstep(0.0016, 0.0016 + max(g_px * 0.7, 0.0008), a1), 1.0 - smoothstep(0.0016, 0.0016 + max(g_px * 0.7, 0.0008), a2));
        // sub-pixel wire: stochastic screen-door at the average wire coverage
        let covg = clamp(0.045 / max(g_px, 0.0025) * 0.28, 0.0, 1.0);
        let near_w = dfade(0.012);
        let keep = mix(step(vh(floor(in.clip_pos.xy)), covg * 1.1) * 1.0, wire, near_w);
        if keep < 0.5 { discard; }
        albedo = vec3<f32>(0.60, 0.62, 0.64) * (0.80 + 0.30 * vn(in.world_pos.xz * 0.5));
        rough = 0.42;
        metal = 0.85;
        ao = 1.0;
    } else if pmode == 48 {
        // ---- Flat roofs: ballast gravel / membrane strips, patches, seams, water staining, moss ----
        let rp = in.world_pos.xz;
        let rr = hash21(floor(rp / 40.0) + vec2<f32>(1.0, 7.0));
        var rc = in.base_color_alpha.rgb;
        rc *= 0.82 + 0.34 * vn(rp * 0.18 + vec2<f32>(rr * 30.0, 2.0));
        if rr > 0.5 {
            // gravel ballast
            let gv = vh(floor(rp * 16.0));
            rc *= mix(1.0, 0.65 + 0.7 * gv, dfade(0.07)) * 1.05;
        } else {
            // single-ply membrane with seam lines every 1.8 m
            let sm = aaline(abs(fract(dot(rp, vec2<f32>(0.866, 0.5)) / 1.8) - 0.5) * 1.8, 0.02);
            rc *= 1.0 + 0.10 * (1.0 - dfade(0.1)) * 0.0;
            rc *= 1.0 - 0.18 * sm;
            rc = mix(rc, vec3<f32>(0.62, 0.62, 0.60) * (0.9 + 0.2 * vn(rp * 0.3)), 0.55 * step(0.78, rr) );
        }
        let stain = smoothstep(0.5, 0.85, vfbm(rp * 0.22 + vec2<f32>(rr * 9.0, 3.0)));
        rc = mix(rc, rc * 0.55, stain * 0.5);
        rc = mix(rc, vec3<f32>(0.18, 0.25, 0.12), smoothstep(0.7, 0.9, vn(rp * 0.6 + 4.0)) * 0.30);
        albedo = rc;
        rough = 0.86 - 0.2 * smoothstep(0.5, 0.9, vfbm(rp * 0.3 + 2.0));
        let wr = u.env_params.w;
        albedo *= 1.0 - 0.32 * wr;
        rough = mix(rough, 0.3, wr * 0.6);
        n = normalize(n + vec3<f32>(vn(rp * 12.0) - 0.5, 0.0, vn(rp * 12.0 + 7.0) - 0.5) * 0.14 * dfade(0.08));
    } else if pmode == 49 {
        // ---- Foliage: leaf-cluster albedo, self-shadowed interior, fuzzy cut-out silhouette, translucency ----
        let wpf = in.world_pos;
        let ndv = abs(dot(base_n, v));
        let hgt = in.uv.y;
        let f_leaf = dfade(0.22);
        let f_twig = dfade(0.9);
        let leaf = vn3(wpf * 3.6 + vec3<f32>(in.uv.x * 41.0, 0.0, 0.0));
        let leaf2 = vn3(wpf * 9.5 + vec3<f32>(3.0, in.uv.x * 17.0, 1.0));
        let clump = vn3(wpf * 0.55 + vec3<f32>(in.uv.x * 7.0, 2.0, 5.0));
        let mid_c = vn3(wpf * 1.4 + 7.0);
        // silhouette: leaf-card style holes that grow towards the rim of the lobe (sky shows through the crown edge)
        let rim = pow(1.0 - ndv, 1.6);
        let near_fuzz = 1.0 - smoothstep(60.0, 320.0, dist);
        let cut_thr = 0.97 - (0.34 * rim + 0.10 * (1.0 - hgt)) * near_fuzz;
        if mix(leaf, leaf2, 0.5) > cut_thr && dist < 360.0 { discard; }
        let tipness = clamp(hgt * 0.8 + rim * 0.5 + (mid_c - 0.5) * 0.7, 0.0, 1.0);
        var fc = in.base_color_alpha.rgb;
        fc *= 0.50 + 0.95 * tipness;
        fc *= mix(1.0, 0.66 + 0.72 * leaf, f_leaf * 0.8) * mix(1.0, 0.75 + 0.5 * clump, 0.8);
        // sun-bleached yellow tips, dark twig / shadow gaps
        fc = mix(fc, fc * vec3<f32>(1.35, 1.2, 0.55), smoothstep(0.62, 0.95, leaf2 * 0.6 + tipness * 0.5) * 0.5 * f_twig);
        fc *= 1.0 - 0.45 * smoothstep(0.72, 0.9, 1.0 - leaf) * f_leaf;
        albedo = fc;
        rough = 0.82;
        ao = mix(0.30, 1.0, smoothstep(0.05, 0.85, hgt)) * (0.62 + 0.38 * (1.0 - rim));
        // rustling normal from the clump noise so facets read as leaf masses, not a smooth blob
        let nn = vec3<f32>(vn3(wpf * 2.1 + 1.0), vn3(wpf * 2.1 + 5.0), vn3(wpf * 2.1 + 9.0)) - vec3<f32>(0.5);
        n = normalize(base_n + nn * 1.15 * mix(0.5, 1.0, f_leaf));
        g_veg = 1.0;
    } else if pmode == 4 {
        g_water = 1.0;
        let wsurf = water_surface(in.world_pos.xz, dist);
        n = wsurf.n;
        albedo = wsurf.albedo;
        rough = wsurf.rough;
    }

    // Rain on the tower-cab glazing (pattern mode 8): beads, sliding drops with trails, thin water film
    var out_alpha = in.base_color_alpha.a;
    var glass_m = 0.0;
    let wxv = wx();
    // ---------------- Painted markings: ragged hand-sprayed edges, chipped / worn paint, grime, glass-bead glints, raised lip ----------------
    {
        let top_flat = base_n.y > 0.95 && in.world_pos.y < 0.14 && in.world_pos.y > -0.08;
        let lum0 = dot(in.base_color_alpha.rgb, vec3<f32>(0.3, 0.55, 0.15));
        let paint_h = pmode == 0 && tex_blend < 0.05 && unlit < 0.5 && top_flat && in.emissive_rgb_str.a < 0.7 && metal < 0.1
            && in.base_color_alpha.a > 0.95 && lum0 > 0.3;
        let decal_h = pmode == 0 && unlit < 0.5 && top_flat && in.base_color_alpha.a < 0.95 && in.base_color_alpha.a > 0.2 && lum0 < 0.15 && tex_blend < 0.05;
        let pp = in.world_pos.xz;
        if pmode == 40 || paint_h {
            let edx = min(in.uv.x, 1.0 - in.uv.x) * frame_Tm;
            var ed = edx;
            if pmode == 0 { ed = min(edx, min(in.uv.y, 1.0 - in.uv.y) * frame_Bm); }
            let rag = (vn(pp * 21.0) - 0.5) * 0.05 + (vn(pp * 4.7) - 0.5) * 0.05;
            let wear_n = vfbm(pp * 0.31 + vec2<f32>(2.0, 7.0)) * 0.6 + vn(pp * 2.3) * 0.4;
            let wear = smoothstep(0.30, 0.85, wear_n);
            let chip_n = vn(pp * 57.0) * 0.45 + vn(pp * 17.0) * 0.35 + vn(pp * 3.9) * 0.20;
            let chip_thr = 0.84 - 0.34 * wear;
            let f_edge = dfade(0.05);
            let f_chip = dfade(0.035);
            if f_edge > 0.5 && ed + rag < 0.0 { discard; }
            if f_chip > 0.5 && chip_n > chip_thr { discard; }
            // grime: rubber dust, brake dust and weathering; far away the chipped fraction averages into a dirtier tone
            let grime = 0.93 + 0.10 * vn(pp * 2.9) - 0.12 * smoothstep(0.55, 0.9, vfbm(pp * 0.11 + vec2<f32>(11.0, 3.0)));
            let speck = 1.0 - 0.28 * step(0.93, vn(pp * 41.0)) * f_chip;
            albedo = in.base_color_alpha.rgb * grime * speck * (1.0 - 0.10 * wear);
            albedo = mix(albedo, vec3<f32>(0.20, 0.205, 0.22), (1.0 - f_chip) * wear * 0.22);
            albedo = mix(albedo, albedo * vec3<f32>(1.0, 0.97, 0.88), 0.35 * (1.0 - wear));
            rough = clamp(0.60 - 0.10 * (1.0 - wear) + (vn(pp * 30.0) - 0.5) * 0.12 * f_chip, 0.35, 0.8);
            metal = 0.0;
            ao = 1.0;
            let lip = (1.0 - smoothstep(0.0, 0.02, ed)) * f_edge;
            let Tn = normalize(frame_T.xz + vec2<f32>(1e-5, 0.0));
            let side = select(-1.0, 1.0, in.uv.x > 0.5);
            n = normalize(n + vec3<f32>(Tn.x, 0.0, Tn.y) * side * lip * 0.30);
            // micro-relief of the sprayed paint over asphalt grain
            n = normalize(n + vec3<f32>(vn(pp * 70.0) - 0.5, 0.0, vn(pp * 70.0 + 9.0) - 0.5) * 0.30 * dfade(0.015));
            g_spark = step(0.965, vh(floor(pp * 170.0))) * dfade(0.012) * 1.0;
            let w = u.env_params.w;
            rough = mix(rough, 0.30, w * 0.8);
            albedo *= 1.0 - 0.20 * w;
            g_coat = vec2<f32>(w * 0.5, 0.08);
        } else if decal_h {
            // weathered tyre-rubber deposits: patchy streaks with soft edges instead of a hard black rectangle
            let across_m = in.uv.x * frame_Tm;
            let along_m = in.uv.y * frame_Bm;
            let streak = vfbm(vec2<f32>(across_m * 1.7, along_m * 0.045) + vec2<f32>(4.0, 8.0));
            let edy = min(in.uv.y, 1.0 - in.uv.y) * frame_Bm;
            let edx = min(in.uv.x, 1.0 - in.uv.x) * frame_Tm;
            let a = smoothstep(0.38, 0.78, streak) * smoothstep(0.0, 1.1, edx) * smoothstep(0.0, 28.0, edy) * (0.55 + 0.45 * vn(pp * 5.0));
            out_alpha = clamp(a * 0.78, 0.0, 0.85);
            albedo = vec3<f32>(0.045, 0.045, 0.05);
            rough = 0.58 - u.env_params.w * 0.25;
            ao = 1.0;
        }
    }

    if pmode == 8 {
        let rel = in.world_pos.xz - u.cab_light_pos.xz;
        let uvg = vec2<f32>(atan2(rel.x, -rel.y) * length(rel), in.world_pos.y);
        // dust film, cleaning-cloth swirls and a few smudges on the panes: roughens the reflection, adds veiling glare
        if dist < 40.0 {
            let dn = vfbm(uvg * vec2<f32>(0.9, 0.7) + vec2<f32>(3.0, 7.0));
            let sw = vfbm(uvg * vec2<f32>(3.2, 2.4) + vec2<f32>(11.0, 2.0));
            let dust = smoothstep(0.50, 0.92, dn) * 0.55 + smoothstep(0.62, 0.9, sw) * 0.35;
            let edge_d = 1.0 - smoothstep(0.0, 0.5, min(in.world_pos.y - (u.cab_params.z + 0.85), (u.cab_params.z + 3.15) - in.world_pos.y));
            let dk = clamp(dust + edge_d * 0.25, 0.0, 1.0) * dfade(0.06);
            rough = mix(rough, 0.34, dk * 0.7);
            emissive += compute_sky_base(normalize(vec3<f32>(-v.x * 0.2, 0.4, -v.z * 0.2)), l, u.env_params.y) * dk * 0.045;
            out_alpha = max(out_alpha, dk * 0.05);
        }
        let rain_i = (wxv.rain + wxv.storm) * wxv.precip + wxv.fog * 0.25;
        if rain_i > 0.01 {
            let gd = glass_drops(uvg, u.env_params.x, rain_i);
            let tg = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), base_n));
            n = normalize(n + (tg * gd.n.x + vec3<f32>(0.0, gd.n.y, 0.0)) * 0.9);
            glass_m = gd.cover;
            out_alpha = max(out_alpha, gd.cover * 0.26);
            rough = mix(rough, 0.05, gd.cover);
            glass_amt = max(glass_amt, gd.cover * 1.2);
            // each drop is a tiny inverting lens: bright sky at its bottom, dark ground at its top, dark thick rim,
            // a hard sky highlight on the upper edge
            if gd.body > 0.01 {
                let sky_c = compute_sky_base(normalize(vec3<f32>(-v.x * 0.3, 0.35, -v.z * 0.3)), l, u.env_params.y);
                let gnd_c = sky_c * 0.18 + vec3<f32>(0.01);
                let inv = mix(gnd_c, sky_c * 0.95, smoothstep(-0.8, 0.9, gd.lens));
                emissive += inv * gd.body * 0.32;
                out_alpha = max(out_alpha, gd.body * 0.30 + gd.rim * 0.50);
                albedo = mix(albedo, vec3<f32>(0.01), gd.rim * 0.85);
            }
        }
    }

    // Wet look on ordinary upward-facing materials (roofs, aprons, vehicles): darker, glossier
    // surfaces inside the glass line of the cab (floor, desks, ceiling) are under cover: never wet
    let under_cab = select(0.0, 1.0, length(in.world_pos.xz - (u.cab_light_pos.xz + vec2<f32>(0.0, 1.8))) < u.cab_params.y - 0.1
        && in.world_pos.y > u.cab_params.z - 0.2 && in.world_pos.y < u.cab_params.w);
    if pmode == 0 && u.env_params.w > 0.05 && unlit < 0.5 {
        let wg = u.env_params.w * smoothstep(0.55, 0.9, base_n.y) * (1.0 - under_cab);
        albedo *= 1.0 - 0.22 * wg;
        rough = mix(rough, min(rough, 0.30), wg * 0.7);
    }

    // True sRGB-to-Linear Albedo Decode so AgX Filmic Tone Mapping receives accurate physical reflectance
    albedo = pow(max(albedo, vec3<f32>(0.002)), vec3<f32>(2.15));

    let in_cab_early = length(in.world_pos.xz - u.cab_light_pos.xz) < u.cab_light_pos.w * 0.95
        && in.world_pos.y > u.cab_light_pos.y - 3.1 && in.world_pos.y < u.cab_light_pos.y + 0.85;

    // Snow cover: fresh snow settles on every upward-facing outdoor surface (thinner on plowed pavement)
    if wxv.snow > 0.5 && pmode != 2 && pmode != 4 && pmode != 8 && glass_amt < 0.1 && out_alpha > 0.9 && unlit < 0.5
        && !in_cab_early && dot(emissive, vec3<f32>(0.33)) < 0.08 {
        let sn = smoothstep(0.52, 0.85, base_n.y) * select(0.92, 0.55, is_pavm(pmode)) * (1.0 - metal * 0.75)
            * (0.75 + 0.25 * smoothstep(0.2, 0.6, noise2d(in.world_pos.xz * 0.9)));
        albedo = mix(albedo, vec3<f32>(0.78, 0.82, 0.90), sn);
        rough = mix(rough, 0.78, sn);
        n = normalize(mix(n, base_n, sn * 0.7));
    }

    // Standing water: flatten the surface, then rain ripples + splash crowns
    var splash = 0.0;
    let rip_amt = max(g_puddle, 0.35 * u.env_params.w * select(0.0, 1.0, is_pavm(pmode)));
    if g_puddle > 0.02 {
        n = normalize(mix(n, vec3<f32>(0.0, 1.0, 0.0), clamp(g_puddle * 0.92, 0.0, 1.0)));
    }
    if rip_amt > 0.02 && (wxv.rain + wxv.storm) > 0.5 && dist < 80.0 && under_cab < 0.5 {
        let rp = rain_ripples(in.world_pos.xz, u.env_params.x, wxv.precip);
        let rf = rip_amt * (1.0 - smoothstep(30.0, 80.0, dist));
        n = normalize(n + vec3<f32>(rp.x, 0.0, rp.y) * rf);
        splash = rp.z * rf;
    }
    emissive += u.fog_color_density.rgb * splash * 0.9;
    // reflected runway / taxiway lights in wet pavement (night and dusk)
    if g_kind > 0 && u.env_params.w > 0.25 {
        let nv = max(dot(n, v), 0.001);
        let fr = 0.04 + 0.96 * pow(1.0 - nv, 5.0);
        let wl = wet_light_reflect(in.world_pos, in.uv, g_kind, g_dimT, g_dimB, frame_T, frame_B, v, n, rough);
        emissive += wl * fr * 1.6 * clamp(u.env_params.w * 1.2 - 0.25, 0.0, 1.0) * (0.30 + 0.70 * smoothstep(0.1, 0.6, u.env_params.y));
    }

    let raw_ndotl = max(dot(n, l), 0.0);
    let shadow = sample_shadow_pcf(in.world_pos, raw_ndotl);

    // Subtle world-space micro-detail modulation on macro materials so close surfaces never look plastic
    let micro = noise2d(in.world_pos.xz * 0.42);
    rough = clamp(rough + (micro - 0.5) * 0.05, 0.03, 0.98);
    rough = mix(rough, 0.03, g_puddle);

    // Grounded Contact Ambient Occlusion (exterior buildings + cab floor/ceiling interior seams)
    let is_vertical_or_elevated = abs(base_n.y) < 0.78 || in.world_pos.y > 0.22;
    let ground_ao = select(
        1.0,
        mix(0.62, 1.0, smoothstep(0.0, 3.8, max(in.world_pos.y, 0.0))),
        is_vertical_or_elevated && in.world_pos.y < 12.0 && pmode != 4
    );
    let cab_floor_y = u.cab_light_pos.y - 3.0;
    let cab_h = in.world_pos.y - cab_floor_y;
    let is_inside_cab = length(in.world_pos.xz - u.cab_light_pos.xz) < u.cab_light_pos.w * 0.95
        && cab_h > -0.1 && cab_h < 3.85;
    let cab_contact_ao = select(
        1.0,
        mix(0.74, 1.0, smoothstep(0.0, 0.35, cab_h)) * mix(0.78, 1.0, smoothstep(0.0, 0.35, 3.65 - cab_h)),
        is_inside_cab
    );
    let total_ao = ao * ground_ao * cab_contact_ao;
    let cloud_sh = select(cloud_shadow_at(in.world_pos), 1.0, is_inside_cab || unlit > 0.5);

    var lit_color = albedo;
    var glass_rad = vec3<f32>(0.0);
    var glass_fa = 0.0;
    if unlit < 0.5 {
        // Energy-conserving Cook-Torrance PBR + Dual-Lobe Clearcoat + Horizon-Mapped Sky/Earth IBL
        // vegetation: wrapped diffuse so leaf / blade surfaces never go flat black on the shaded side
        let wrapped = clamp(dot(n, l) * 0.62 + 0.38, 0.0, 1.0);
        let direct_diff = mix(raw_ndotl, wrapped * wrapped, g_veg) * mix(0.14, 1.0, shadow) * cloud_sh;

        let hemi = 0.5 + 0.5 * n.y;
        let amb_atmo = compute_sky_base(normalize(vec3<f32>(n.x, max(n.y, 0.0) * 0.8 + 0.35, n.z)), l, u.env_params.y);
        let sky_hemi = mix(u.ambient_color.rgb * vec3<f32>(0.88, 1.02, 1.28), amb_atmo * 0.50, 0.55);
        let ground_bounce = u.ambient_color.rgb * vec3<f32>(0.42, 0.38, 0.34);
        // --- control-tower cab interior: directional daylight, bounce fill, troffer array (see cab_troffers)
        let cab_c = u.cab_light_pos.xz + vec2<f32>(0.0, 1.8);
        let cab_s = u.cab_params.y / 7.56;
        let rel_c = in.world_pos.xz - cab_c;
        let rdist = length(rel_c);
        let interior = is_inside_cab && rdist < 8.62 * cab_s && cab_h < 3.42 && pmode != 8 && glass_amt < 0.1;
        var sky_vis = 1.0;
        var int_fill = vec3<f32>(0.0);
        if interior {
            let rdir = rel_c / max(rdist, 0.01);
            let face = dot(n.xz, rdir);
            let vis_wall = mix(0.30, 1.0, smoothstep(-0.3, 0.9, face));
            let vis_horiz = mix(0.20, 0.80, smoothstep(0.30, 0.98, rdist / (8.62 * cab_s)));
            sky_vis = mix(vis_wall, vis_horiz, clamp(abs(n.y), 0.0, 1.0));
            int_fill = vec3<f32>(0.060, 0.061, 0.066) * mix(1.0, 1.35, u.env_params.y);
        }
        let ambient = (mix(ground_bounce, sky_hemi, hemi) * sky_vis + int_fill) * total_ao;

        let ndoth = max(dot(n, h), 0.0);
        let ndotv = max(dot(n, v), 0.001);
        let f0 = mix(vec3<f32>(0.04), albedo, metal);
        let fresnel = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - ndotv, 5.0);
        let k_d = (vec3<f32>(1.0) - fresnel) * (1.0 - metal);

        let base_spec = ggx_spec(ndoth, ndotv, max(raw_ndotl, 0.001), rough, f0);
        let clearcoat = max(select(0.0, 0.48, rough < 0.25), g_coat.x * 0.85);
        let cc_rough = select(0.035, g_coat.y, g_coat.x > 0.01);
        let cc_spec = ggx_spec(ndoth, ndotv, max(raw_ndotl, 0.001), cc_rough, vec3<f32>(0.04)) * clearcoat;
        let spec = (base_spec + cc_spec) * raw_ndotl * mix(0.12, 1.0, shadow) * cloud_sh;

        // Horizon-mapped IBL: bright atmospheric sky above horizon, rich terrain/apron bounce below
        let refl_dir = reflect(-v, n);
        var sky_refl = compute_sky_base(refl_dir, l, u.env_params.y);
        if (g_puddle > 0.1 || glass_m > 0.1 || g_water > 0.1) && refl_dir.y > 0.02 {
            // rough water and wet ground blur the reflected clouds: soften the cell edges with the roughness
            g_cloud_soft = clamp(0.06 + rough * 0.45, 0.0, 0.22) * max(g_water, g_puddle * 0.6);
            let cm = cloud_march(vec3<f32>(in.world_pos.x, max(in.world_pos.y, 0.0), in.world_pos.z), refl_dir, l, u.env_params.x, 5, 0.5, false);
            g_cloud_soft = 0.0;
            // distant decks sink into the horizon haze exactly as in the sky pass (kills grazing-angle cloud speckle)
            let far_r = 1.0 - smoothstep(0.02, 0.22, refl_dir.y);
            let cm_a = cm.a * (1.0 - far_r * 0.55);
            let cm_c = mix(cm.rgb, sky_refl * cm.a, far_r * 0.85);
            sky_refl = sky_refl * (1.0 - cm_a) + cm_c;
        }
        let earth_refl = mix(vec3<f32>(0.045, 0.06, 0.075), vec3<f32>(0.015, 0.025, 0.04), u.env_params.y);
        let env_refl = mix(earth_refl, sky_refl, smoothstep(-0.16, 0.08, refl_dir.y));
        let sun_refl_pow = mix(220.0, 14.0, rough);
        let sun_refl = u.sun_color.rgb * pow(max(dot(refl_dir, l), 0.0), sun_refl_pow) * mix(1.25, 0.05, rough) * (1.0 - 0.45 * g_water);
        let env_vis = mix(pow(1.0 - rough, 1.75), pow(1.0 - rough, 0.9), g_water) * mix(0.38, 1.0, shadow * 0.5 + 0.5);
        var ibl_spec = (env_refl + sun_refl) * fresnel * env_vis * total_ao * (0.64 + metal * 0.78) * (1.0 + glass_amt * 3.6) * (1.0 + g_puddle * 1.5) * (1.0 + g_water * 0.9);
        let glass_env = pmode == 8 && u.cab_params.x > 0.5;
        if interior || glass_env {
            // mirror directions inside the cab hit the lit ceiling / panels, the glass ring or the walls
            let ce = cab_env(in.world_pos, refl_dir, cab_c, cab_floor_y, cab_s, u.env_params.y, sky_refl, rough);
            let sun_k = select(sky_vis * sky_vis, 0.0, glass_env);
            let env_vis_i = select(pow(1.0 - rough, 1.4), mix(0.55, 1.0, 1.0 - rough), glass_env);
            ibl_spec = (ce + sun_refl * sun_k) * fresnel * env_vis_i * total_ao * (0.64 + metal * 0.78) * select(1.0, 1.0 + glass_amt * 1.5, glass_env);
            if glass_env {
                // the pane reflects a fraction of the lit room and transmits the rest: handled through coverage so the reflection
                // is visible against a dark night sky as well as a bright day one
                let fg = 0.04 + 0.96 * pow(1.0 - abs(dot(n, v)), 5.0);
                glass_rad = ce * env_vis_i;
                glass_fa = clamp(fg * 1.15, 0.0, 0.8);
                ibl_spec = vec3<f32>(0.0);
            }
        }

        // 3-Layer Control Tower Cab Architectural Lighting (Warm Ceiling Specular + Cyan Console Bounce + Amber Perimeter Floor Wash)
        var cab_diff = vec3<f32>(0.0);
        var cab_spec = vec3<f32>(0.0);
        let cl_vec = u.cab_light_pos.xyz - in.world_pos;
        let cl_dist = length(cl_vec);
        if cl_dist < u.cab_light_pos.w {
            let att = pow(1.0 - cl_dist / max(u.cab_light_pos.w, 1.0), 1.55);
            let cl_dir = cl_vec / max(cl_dist, 0.001);
            let cl_ndotl = max(dot(n, cl_dir), 0.0);
            let cl_h = normalize(cl_dir + v);
            let cl_spec_brdf = ggx_spec(max(dot(n, cl_h), 0.0), ndotv, max(cl_ndotl, 0.001), rough, f0);
            let warm_ceil = vec3<f32>(1.35, 1.06, 0.74) * att * total_ao;
            let warm_k = select(1.0, 0.18, interior);
            cab_diff += warm_ceil * (cl_ndotl * 0.75 + 0.25) * 0.85 * warm_k;
            cab_spec += warm_ceil * cl_spec_brdf * cl_ndotl * 0.90 * warm_k;

            // Layer B: Cool Cyan STARS+ Console Bounce illuminating front desks & floor
            let console_pos = u.cab_light_pos.xyz + vec3<f32>(0.0, -1.75, -2.1);
            let cv = console_pos - in.world_pos;
            let cd = length(cv);
            let catt = pow(1.0 - min(cd / max(u.cab_light_pos.w * 0.75, 1.0), 1.0), 1.8);
            let cdir = cv / max(cd, 0.001);
            let cndotl = max(dot(n, cdir), 0.0);
            let cyan_col = vec3<f32>(0.24, 0.72, 1.15) * catt * 0.52 * total_ao;
            cab_diff += cyan_col * (cndotl * 0.6 + 0.4);
            let ch = normalize(cdir + v);
            cab_spec += cyan_col * ggx_spec(max(dot(n, ch), 0.0), ndotv, max(cndotl, 0.001), rough, f0) * cndotl * 0.55;

            // Layer C: Warm Amber Under-Sill Perimeter Wash near floor
            let low_wash = smoothstep(1.2, 0.0, max(cab_h, 0.0)) * att * total_ao;
            cab_diff += vec3<f32>(1.1, 0.68, 0.30) * low_wash * 0.22;
        }

        if interior {
            let tl = cab_troffers(in.world_pos, n, v, rough, f0, cab_c, cab_floor_y, cab_s, u.env_params.y);
            cab_diff += tl.diff * total_ao;
            cab_spec += tl.spec * total_ao;
        }

        // handheld flashlight: warm-white spot with a soft cone edge and distance falloff
        if u.flash_pos.w > 0.001 {
            let fv = u.flash_pos.xyz - in.world_pos;
            let fd = length(fv);
            if fd < 38.0 {
                let fl = fv / max(fd, 0.001);
                let cosang = dot(-fl, u.flash_dir.xyz);
                let cone = smoothstep(u.flash_dir.w, mix(u.flash_dir.w, 1.0, 0.45), cosang);
                let fatt = cone * u.flash_pos.w * (1.0 - smoothstep(10.0, 38.0, fd)) / (1.0 + 0.09 * fd * fd);
                let fndl = max(dot(n, fl), 0.0);
                let fcol = vec3<f32>(1.0, 0.90, 0.72) * fatt * 6.5;
                let fh = normalize(fl + v);
                cab_diff += fcol * (fndl * 0.9 + 0.08 * cone);
                cab_spec += fcol * ggx_spec(max(dot(n, fh), 0.0), ndotv, max(fndl, 0.001), rough, f0) * fndl * 0.6;
            }
        }

        // vegetation back-lighting (light scattered through leaves / blades) and grazing sheen
        let trans = g_veg * pow(clamp(dot(-v, l), 0.0, 1.0), 3.0) * (1.0 - raw_ndotl) * 0.75 * mix(0.25, 1.0, shadow) * cloud_sh;
        let veg_extra = albedo * (u.sun_color.rgb * trans * vec3<f32>(1.0, 1.1, 0.55)) + g_veg * pow(1.0 - ndotv, 3.0) * 0.10 * sky_hemi * albedo;
        // retro-reflective glass beads / aggregate facets glint under the sun
        let glint = u.sun_color.rgb * g_spark * raw_ndotl * mix(0.0, 1.0, shadow) * cloud_sh
            * (0.05 + 0.45 * pow(clamp(dot(reflect(-v, n), l), 0.0, 1.0), 6.0));
        lit_color = k_d * albedo * (ambient + u.sun_color.rgb * direct_diff + cab_diff) + veg_extra + glint
            + u.sun_color.rgb * spec
            + cab_spec
            + ibl_spec;
    }

    lit_color += emissive;
    if glass_fa > 0.0 {
        let a0 = out_alpha;
        out_alpha = a0 + glass_fa - a0 * glass_fa;
        lit_color = (lit_color * a0 + glass_rad * glass_fa) / max(out_alpha, 0.001);
    }
    let flash = lightning_now();
    if flash > 0.001 && unlit < 0.5 && !in_cab_early {
        lit_color += albedo * vec3<f32>(0.60, 0.66, 1.0) * flash * 2.2 * (0.45 + 0.55 * base_n.y) * ao
            + vec3<f32>(0.45, 0.5, 0.9) * flash * 0.35 * pow(1.0 - rough, 2.0);
    }

    // Aerial perspective: wavelength-dependent extinction toward the *same* atmosphere model used by the sky,
    // so distant terrain, buildings and the horizon always match. Weather fog layered on top.
    let night = u.env_params.y;
    let view_dir = -v;
    let height_atten = exp(-max(in.world_pos.y, 0.0) * 0.00055);
    let haze_dir = normalize(vec3<f32>(view_dir.x, clamp(view_dir.y, 0.0, 0.6) * 0.30 + 0.02, view_dir.z));
    let haze_col = compute_sky_base(haze_dir, l, night);
    lit_color += haze_col * glass_m * 0.35;
    let beta = (vec3<f32>(0.000015, 0.000034, 0.000082) * 1.05 + vec3<f32>(0.000014)) * mix(0.55, 1.0, height_atten);
    let t_atm = exp(-beta * dist);

    // Height-dependent exponential fog, integrated analytically along the view ray (thick ground fog / rain mist,
    // thinning with altitude) so looking down from the tower through the layer reads as volumetric.
    let fogw = clamp((u.fog_color_density.w - 8.0e-4) / 5.0e-4, 0.0, 1.0);
    let fk = mix(0.0020, 0.0042, fogw);
    let y0 = max(u.cam_pos.y, 0.0);
    let y1 = max(in.world_pos.y, 0.0);
    let dyv = y1 - y0;
    var havg = exp(-fk * y0);
    if abs(dyv) > 0.5 {
        havg = (exp(-fk * y0) - exp(-fk * y1)) / (fk * dyv);
    }
    let dens_eff = u.fog_color_density.w * (1.0 + wxv.snow * 1.3 + (wxv.rain + wxv.storm) * 0.35);
    let t_fog = exp(-dens_eff * dist * mix(0.30, 0.10, fogw) - dens_eff * dist * havg * mix(0.70, 0.90, fogw));
    var lit_fogged = lit_color * t_atm + haze_col * (vec3<f32>(1.0) - t_atm);
    let sd = max(dot(view_dir, l), 0.0);
    var fog_rgb = u.fog_color_density.rgb * (1.0 + 0.9 * pow(sd, 6.0) * (0.3 + wxv.fog + wxv.snow * 0.5)) + vec3<f32>(0.45, 0.5, 0.9) * flash * 0.9;
    var out_rgb = mix(fog_rgb, lit_fogged, t_fog);
    if dist < 28.0 && out_alpha < 0.5 {
        out_rgb = lit_color;
    }
    out_rgb = apply_precip(out_rgb, in.clip_pos.xy, dist);

    // Linear HDR radiance (bloomed + ACES tone-mapped in post.wgsl)
    return vec4<f32>(max(out_rgb, vec3<f32>(0.0)), out_alpha);
}
