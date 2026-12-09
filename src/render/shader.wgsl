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

// Standing-water coverage of the current fragment (set by the pavement / ground shaders, read by the PBR stage)
var<private> g_puddle: f32 = 0.0;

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

// ---- Weather decode. The renderer only uploads fog density + wet factor (distinct per weather type), so the weather
// kind is recovered from those. (density, wet): clear 1.8e-5/0, cloudy 1.4e-4/.1, shear 3.2e-4/.6, rain 3.8e-4/1,
// snow 5.2e-4/.2, storm 5.8e-4/1, fog 1.25e-3/.35.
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
    let d = u.fog_color_density.w;
    let wet = u.env_params.w;
    var o: Wx;
    let hi = step(0.85, wet);
    o.storm = hi * step(4.8e-4, d);
    o.rain = hi * (1.0 - o.storm);
    o.snow = step(abs(wet - 0.2), 0.04) * step(3.5e-4, d);
    o.fog = step(8.0e-4, d);
    o.cover = 0.30;
    o.strat = 0.0;
    o.dark = 0.0;
    if d > 1.0e-4 { o.cover = 0.64; o.strat = 0.35; o.dark = 0.10; }
    if abs(wet - 0.6) < 0.05 { o.cover = 0.60; o.strat = 0.25; o.dark = 0.25; }
    if o.rain > 0.5 { o.cover = 0.95; o.strat = 0.85; o.dark = 0.55; }
    if o.snow > 0.5 { o.cover = 0.97; o.strat = 0.90; o.dark = 0.30; }
    if o.storm > 0.5 { o.cover = 1.00; o.strat = 0.20; o.dark = 1.00; }
    if o.fog > 0.5 { o.cover = 1.00; o.strat = 1.00; o.dark = 0.20; }
    o.precip = o.rain * 0.78 + o.storm + o.snow * 0.85;
    return o;
}

fn wind_vel(w: Wx) -> vec2<f32> {
    let spd = 7.0 + w.rain * 6.0 + w.storm * 16.0 + w.snow * 3.0 - w.fog * 5.0;
    return vec2<f32>(0.93, 0.36) * spd;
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
    return lightning(u.env_params.x).x;
}

// ---- Cloud field shared by sky, reflections and ground cloud-shadows ----
fn cloud_map(p: vec2<f32>, t: f32) -> f32 {
    let w = wx();
    let q = (p + wind_vel(w) * t) * 0.00032;
    let wp = vec2<f32>(noise2d(q * 0.9), noise2d(q * 0.9 + vec2<f32>(7.1, 3.3))) * 0.9;
    return fbm5(q * 1.7 + wp);
}

fn cloud_thr(cover: f32) -> f32 {
    return 0.70 - cover * 0.48;
}

fn cloud_slab(w: Wx) -> vec2<f32> {
    var base = mix(1700.0, 650.0, w.strat);
    var thick = mix(1800.0, 700.0, w.strat);
    if w.storm > 0.5 {
        base = 950.0;
        thick = 4200.0;
    }
    if w.fog > 0.5 {
        base = 220.0;
        thick = 520.0;
    }
    return vec2<f32>(base, thick);
}

// Volumetric-looking density: 2D coverage map x vertical profile, eroded by 3D-ish detail noise.
fn cloud_density(p: vec3<f32>, t: f32, w: Wx, slab: vec2<f32>, detail: bool) -> f32 {
    let h = (p.y - slab.x) / slab.y;
    if h <= 0.0 || h >= 1.0 {
        return 0.0;
    }
    let thr = cloud_thr(w.cover);
    let m = cloud_map(p.xz, t);
    let cov = smoothstep(thr, thr + 0.12, m);
    let top = mix(clamp((m - thr) * 3.2 + 0.18, 0.12, 1.0), 1.0, w.strat);
    let prof = smoothstep(0.0, 0.10, h) * (1.0 - smoothstep(top * 0.55, top, h));
    var d = cov * prof;
    if detail {
        let wv = wind_vel(w) * t;
        let q = (p.xz + wv) * 0.0012 + vec2<f32>(p.y * 0.0007, p.y * 0.0005);
        let n = noise2d(q) * 0.62 + noise2d(q * 2.7 + vec2<f32>(5.0, 1.0)) * 0.38;
        d = clamp(d * 1.35 - (1.0 - n) * 0.50 * (0.35 + 0.65 * h), 0.0, 1.0);
    }
    return d;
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
    var t0 = 0.0;
    var t1 = 0.0;
    if ro.y < slab.x {
        t0 = (slab.x - ro.y) / rd.y;
        t1 = (slab.x + slab.y - ro.y) / rd.y;
    } else {
        t0 = 0.0;
        t1 = (slab.x + slab.y - ro.y) / rd.y;
    }
    t1 = min(t1, t0 + 7000.0);
    if t0 > 70000.0 {
        return vec4<f32>(0.0);
    }
    let dt = (t1 - t0) / f32(steps);
    let mu = dot(rd, sun);
    let phase = mix(hg_phase(mu, 0.62) * 4.0 * PI, hg_phase(mu, -0.28) * 4.0 * PI, 0.45) * 0.62;
    let sun_l = sun_radiance(sun.y, night) * (1.0 - 0.75 * w.dark);
    // sky-light colour: blue by day, neutral grey under overcast, warm at twilight
    let tw = clamp(1.0 - abs(sun.y) * 3.0, 0.0, 1.0);
    let amb_day = mix(vec3<f32>(0.60, 0.72, 0.98), vec3<f32>(0.70, 0.74, 0.82), w.cover * w.strat) * mix(1.0, 0.34, w.dark);
    let amb = mix(amb_day * smoothstep(-0.12, 0.20, sun.y) * 1.00 + vec3<f32>(0.9, 0.5, 0.35) * tw * 0.10, vec3<f32>(0.022, 0.034, 0.078), night);
    let lit = lightning(t);
    let fl = lit.x * step(0.5, w.storm);
    let sigma = 0.0042 * (1.0 + 0.7 * w.dark);
    var col = vec3<f32>(0.0);
    var trans = 1.0;
    var first = -1.0;
    let sun_step = sun * 260.0;
    for (var i = 0; i < steps; i = i + 1) {
        let ts = t0 + (f32(i) + jitter) * dt;
        let p = ro + rd * ts;
        let d = cloud_density(p, t, w, slab, detail);
        if d > 0.003 {
            if first < 0.0 { first = ts; }
            let h = clamp((p.y - slab.x) / slab.y, 0.0, 1.0);
            // optical depth toward the sun
            let s1 = cloud_density(p + sun_step * 0.5, t, w, slab, false);
            let s2 = cloud_density(p + sun_step * 1.6, t, w, slab, false);
            let od = (s1 * 130.0 + s2 * 420.0 ) * sigma * 2.4;
            let tsun = max(exp(-od), exp(-od * 0.22) * 0.30);
            let powder = 1.0 - exp(-d * dt * sigma * 2.0);
            let sun_term = sun_l * tsun * phase * (0.55 + 0.45 * powder);
            let amb_term = amb * mix(0.55, 1.15, h) * (1.0 - 0.28 * d) * (mix(0.9, 0.35, w.dark * (1.0 - h)));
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
    return vec4<f32>(col, 1.0 - trans);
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
    var rgb = rgb_in;
    if w.snow > 0.5 {
        let drift = clamp(lat * 0.18, -2.0, 2.0);
        var acc = 0.0;
        var zs = array<f32, 5>(3.5, 7.0, 14.0, 28.0, 56.0);
        for (var i = 0; i < 5; i = i + 1) {
            let z = zs[i];
            if dist > z {
                acc += snow_layer(frag, z, t, drift, f32(i) + 1.0) * mix(1.0, 0.65, f32(i) / 4.0) * exp(-z * u.fog_color_density.w * 0.35);
            }
        }
        let flake_col = min(fogc * 2.2 + vec3<f32>(0.10), vec3<f32>(1.25));
        rgb = mix(rgb, flake_col, clamp(acc * 0.85, 0.0, 0.85));
    } else {
        let slant = clamp(lat / 9.0 * 0.9, -0.7, 0.7);
        var acc = 0.0;
        var zs = array<f32, 5>(4.5, 9.0, 18.0, 36.0, 72.0);
        let dens = 0.80 * (0.55 + 0.45 * w.precip);
        for (var i = 0; i < 5; i = i + 1) {
            let z = zs[i];
            if dist > z {
                acc += rain_layer(frag, z, t, slant, dens, f32(i) + 1.0) * exp(-z * u.fog_color_density.w * 0.5) * mix(0.60, 0.34, f32(i) / 4.0);
            }
        }
        let streak_col = fogc * 1.9 + vec3<f32>(0.04, 0.05, 0.07) + flash_tint(fl) * 3.0;
        rgb = mix(rgb, streak_col, clamp(acc * w.precip, 0.0, 0.70));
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
// xy = lens-like normal offset, z = water coverage (0..1)
fn glass_drops(uv: vec2<f32>, t: f32, inten: f32) -> vec3<f32> {
    var nrm = vec2<f32>(0.0);
    var cover = 0.0;
    // 1) large drops that slide with a trail
    let cw = 0.24;
    let ch = 0.34;
    let id = floor(uv / vec2<f32>(cw, ch));
    let lp = (uv / vec2<f32>(cw, ch) - id);
    let r = hash22(id + vec2<f32>(3.0, 8.0));
    let r2 = hash21(id * 0.77 + 4.0);
    if r.x < inten * 0.75 {
        let phase = fract(t * (0.010 + 0.016 * r.y) + r2);
        let dy = 1.0 - (0.08 + 0.84 * (phase * phase * (3.0 - 2.0 * phase)));
        let cx = 0.5 + (r.y - 0.5) * 0.45 + sin(uv.y * 40.0 + r2 * 6.0) * 0.012;
        let rad = (0.040 + 0.045 * r2) ;
        let dv = (lp - vec2<f32>(cx, dy)) * vec2<f32>(cw, ch);
        let d = length(dv * vec2<f32>(1.0, 0.82));
                let body = smoothstep(rad * 0.30, rad * 0.18, d);
        cover = max(cover, body);
        nrm += -dv / (rad * 0.30) * body * 0.9;
        // trail above the drop
        let above = lp.y - dy;
        let tr = smoothstep(0.0, 0.03, above) * (1.0 - smoothstep(0.1, 0.9, above))
            * smoothstep(0.0075, 0.0015, abs(lp.x - cx) * cw);
        cover = max(cover, tr * 0.55);
        nrm.x += (lp.x - cx) * cw * 80.0 * tr * 0.3;
    }
    // 2) fine beads of water everywhere
    let fw = 0.055;
    let fid = floor(uv / fw);
    let fr = hash22(fid + vec2<f32>(11.0, 5.0));
    let fd = length((fract(uv / fw) - (0.2 + 0.6 * fr)) * fw);
    let frad = 0.0045 + 0.0075 * fr.x;
    let live = step(fr.y, inten * 0.42) * step(0.35, hash21(fid * 1.9));
    let bead = smoothstep(frad, frad * 0.5, fd) * live;
    cover = max(cover, bead);
    nrm += (fract(uv / fw) - (0.2 + 0.6 * fr)) * bead * 3.0;
    // 3) thin sheet film
    cover = max(cover, 0.10 * inten);
    return vec3<f32>(nrm * 0.7, cover);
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

@vertex
fn vs_shadow(v: VertexIn, inst: InstanceIn) -> @builtin(position) vec4<f32> {
    let model = mat4x4<f32>(inst.model_0, inst.model_1, inst.model_2, inst.model_3);
    let wp = model * vec4<f32>(v.pos, 1.0);
    return u.light_view_proj * wp;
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
    out.clip_pos = vec4<f32>(p, 0.9999, 1.0);
    out.ndc = p;
    return out;
}

@fragment
fn fs_sky(in: SkyOut) -> @location(0) vec4<f32> {
    let world_far = u.inv_view_proj * vec4<f32>(in.ndc, 1.0, 1.0);
    let dir = normalize(world_far.xyz / world_far.w - u.cam_pos.xyz);
    let up = clamp(dir.y, -0.2, 1.0);
    let night = u.env_params.y;
    let day = 1.0 - night;
    let sun_dir = normalize(u.sun_dir.xyz);
    let sun_dot = max(dot(dir, sun_dir), 0.0);
    let twilight = clamp(1.0 - abs(sun_dir.y) * 3.0, 0.0, 1.0);
    let w = wx();
    let t = u.env_params.x;
    let fl = select(0.0, lightning(t).x, w.storm > 0.5);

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
        let jit = interleaved_gradient(in.clip_pos.xy);
        let cl = cloud_march(vec3<f32>(u.cam_pos.x, max(u.cam_pos.y, 0.0), u.cam_pos.z), dir, sun_dir, t, i32(mix(22.0, 12.0, smoothstep(0.05, 0.4, dir.y))), jit, true);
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
    return out;
}

// 16-tap rotated Poisson disk shadow filter (using dynamic u.cam_pos.w = 1.0 / shadow_res)
fn sample_shadow_pcf(world_pos: vec3<f32>, n_dot_l: f32) -> f32 {
    let light_clip = u.light_view_proj * vec4<f32>(world_pos, 1.0);
    let proj = light_clip.xyz / max(light_clip.w, 0.0001);
    let shadow_uv = vec2<f32>(proj.x * 0.5 + 0.5, 0.5 - proj.y * 0.5);
    let in_bounds = shadow_uv.x >= 0.02 && shadow_uv.x <= 0.98 && shadow_uv.y >= 0.02 && shadow_uv.y <= 0.98 && proj.z >= 0.0 && proj.z <= 1.0;

    let texel = clamp(u.cam_pos.w, 0.0001, 0.002) * 2.1;
    let bias = max(0.0010 * (1.0 - n_dot_l), 0.00028);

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
        let suv = clamp(shadow_uv + offsets[i] * texel, vec2<f32>(0.001), vec2<f32>(0.999));
        sum += textureSampleCompare(t_shadow, s_shadow, suv, proj.z - bias);
    }
    let pcf = sum * 0.0625;
    let edge_fade = smoothstep(0.0, 0.12, min(min(shadow_uv.x, 1.0 - shadow_uv.x), min(shadow_uv.y, 1.0 - shadow_uv.y)));
    if !in_bounds {
        return 1.0;
    }
    return mix(1.0, pcf, edge_fade);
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
}

fn water_surface(p: vec2<f32>, dist: f32) -> WaterOut {
    var o: WaterOut;
    let t = u.env_params.x;
    let wx = sin(p.x * 0.09 + p.y * 0.03 + t * 1.4) * 0.055
        + cos(p.y * 0.17 - p.x * 0.06 - t * 1.9) * 0.045
        + sin(p.x * 0.42 + t * 2.7) * 0.024
        + cos((p.x + p.y) * 0.85 - t * 3.4) * 0.014;
    let wz = cos(p.y * 0.11 - p.x * 0.04 + t * 1.2) * 0.055
        + sin((p.x + p.y) * 0.08 - t * 1.7) * 0.045
        + cos(p.y * 0.46 + t * 2.5) * 0.024
        + sin((p.x - p.y) * 0.88 + t * 3.1) * 0.014;
    let chop = noise2d(p * 0.9 + vec2<f32>(t * 0.7, -t * 0.4)) - 0.5;
    let chop2 = noise2d(p * 2.6 + vec2<f32>(-t * 1.1, t * 0.9)) - 0.5;
    let amp = 1.0 - smoothstep(150.0, 1800.0, dist) * 0.8;
    let wfade = 1.0 - smoothstep(250.0, 2500.0, dist) * 0.92;
    o.n = normalize(vec3<f32>(wx * wfade + chop * 0.05 * amp, 1.0, wz * wfade + chop2 * 0.04 * amp));
    let depth_mix = smoothstep(0.35, 0.7, fbm4(p * 0.0035 + vec2<f32>(2.0, 6.0)));
    o.albedo = mix(vec3<f32>(0.020, 0.115, 0.215), vec3<f32>(0.055, 0.215, 0.26), depth_mix * 0.7);
    o.rough = mix(0.035, 0.16, smoothstep(300.0, 3500.0, dist));
    return o;
}

// ---------------- Procedural land cover: farmland patchwork, hedgerows, rural roads, forests, mowed airfield ----------------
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
        let stripe = 0.5 + 0.5 * sin(dot(p, vec2<f32>(0.9, 0.43)) * 0.42);
        let mowed = vec3<f32>(0.21, 0.35, 0.13) * (0.90 + 0.17 * smoothstep(0.35, 0.65, stripe));
        var airfield = mix(mowed, vec3<f32>(0.26, 0.37, 0.15), macro_n * 0.8);
        airfield *= 0.92 + meso_n * 0.18 + micro_n * 0.06;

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
        relief += hedge * (0.9 + hedge_tex);
        ao *= 1.0 - 0.25 * hedge;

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

    // Wet ground darkens and gets glossy
    let pnoise = fbm4(p * 0.019 + vec2<f32>(8.0, 2.0)) * 0.75 + noise2d(p * 0.13) * 0.25;
    let puddle = smoothstep(0.66 - 0.17 * wet, 0.74 - 0.15 * wet, pnoise) * smoothstep(0.25, 0.8, wet) * (1.0 - smoothstep(600.0, 3000.0, dist));
    col *= 1.0 - 0.34 * wet - 0.30 * puddle;
    rough = mix(rough * (1.0 - 0.35 * wet), 0.025, puddle);
    g_puddle = puddle;

    o.albedo = col * (0.94 + relief * 0.14 * fine_fade);
    o.rough = rough;
    o.n = nn;
    o.ao = ao * (0.88 + 0.12 * clamp(relief, 0.0, 1.0));
    return o;
}

// Weathered airfield pavement: tar-snake cracks, repair patches, oil drips, tire rubber at touchdown zones
fn shade_pavement(wp: vec3<f32>, uv: vec2<f32>, dist: f32, is_runway: bool, layer: f32, albedo_in: vec3<f32>, wet: f32) -> vec4<f32> {
    let p = wp.xz;
    var col = albedo_in;
    var rough = 0.0;
    let g = fbm4(p * 0.045);
    col *= 0.86 + g * 0.30 + noise2d(p * 0.85) * 0.07;
    // panel joints / slab seams
    let slab = vec2<f32>(7.6, 5.4);
    let sp = fract(p / slab);
    let sd = min(min(sp.x, 1.0 - sp.x) * slab.x, min(sp.y, 1.0 - sp.y) * slab.y);
    let is_conc = abs(layer - 2.0) < 0.5;
    let seam = (1.0 - smoothstep(0.0, 0.05 + dist * 0.00012, sd)) * select(0.0, 1.0, is_conc);
    let slab_id = floor(p / slab);
    let hf = 1.0 - smoothstep(120.0, 700.0, dist);
    col *= 1.0 + (hash21(slab_id) - 0.5) * 0.05 * hf;
    col *= 1.0 - seam * 0.24 * (1.0 - smoothstep(80.0, 520.0, dist));
    // random cracks
    let crk = voronoi_cell(p / 5.5 + vec2<f32>(11.0, 4.0));
    let crack = 1.0 - smoothstep(0.0, 0.035, crk.y);
    col *= 1.0 - crack * 0.12 * (1.0 - smoothstep(20.0, 120.0, dist)) * step(0.85, crk.z);
    // repair patches
    let patch_id = floor(p / 23.0);
    let patch_r = hash21(patch_id);
    let pp = fract(p / 23.0);
    let patch_in = step(0.93, patch_r) * step(0.2, pp.x) * step(pp.x, 0.75) * step(0.3, pp.y) * step(pp.y, 0.82);
    col = mix(col, col * 0.70, patch_in * hf);
    // oil stains
    let oil = smoothstep(0.66, 0.86, fbm4(p * 0.35 + vec2<f32>(5.0, 2.0)));
    col *= 1.0 - oil * 0.38 * (0.4 + 0.6 * hf);
    var oil_gloss = oil;
    // tire rubber near runway ends
    var rubber = 0.0;
    if is_runway {
        let along = uv.y;
        let across = uv.x;
        let end_d = min(along, 1.0 - along);
        let zone = 1.0 - smoothstep(0.04, 0.15, end_d);
        let tracks = exp(-pow((across - 0.5 - 0.11) * 13.0, 2.0)) + exp(-pow((across - 0.5 + 0.11) * 13.0, 2.0));
        let smear = smoothstep(0.35, 0.85, fbm4(vec2<f32>(across * 45.0, along * 900.0)));
        let wide = exp(-pow((across - 0.5) * 3.6, 2.0));
        rubber = clamp(zone * (tracks * smear * 0.95 + wide * 0.35 * smear), 0.0, 1.0);
        col *= 1.0 - rubber * 0.55;
    }
    rough = 0.80 - oil_gloss * 0.30 - rubber * 0.06;
    // Rain film everywhere plus deeper standing puddles in the low spots (dark water, near-mirror finish)
    let pn = fbm4(p * 0.05 + vec2<f32>(3.0, 9.0)) * 0.7 + fbm4(p * 0.31) * 0.3;
    let puddle = smoothstep(0.64 - 0.17 * wet, 0.72 - 0.15 * wet, pn) * smoothstep(0.25, 0.8, wet) * (1.0 - smoothstep(900.0, 3500.0, dist));
    rough = mix(rough, 0.22, wet * 0.85 * (1.0 - rubber * 0.5));
    rough = mix(rough, 0.025, puddle);
    col *= 1.0 - 0.36 * wet;
    col *= 1.0 - 0.30 * puddle;
    g_puddle = puddle;
    return vec4<f32>(col, rough);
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

@fragment
fn fs_world(in: WorldOut) -> @location(0) vec4<f32> {
    let base_n = normalize(in.world_normal);
    let v_vec = u.cam_pos.xyz - in.world_pos;
    let dist = length(v_vec);
    let v = v_vec / max(dist, 0.001);
    let l = normalize(u.sun_dir.xyz);
    let h = normalize(l + v);

    let layer_idx = clamp(i32(in.tex_params.x + 0.5), 0, 17);
    let tiled_uv = in.uv * in.tex_params.yz;
    let tex_sample = textureSample(t_albedo, s_albedo, tiled_uv, layer_idx);
    let pbr_sample = textureSample(t_pbr, s_albedo, tiled_uv, layer_idx);
    let tex_blend = clamp(in.tex_params.w, 0.0, 1.0);
    // screen-space tangent frame for interior mapping (computed in uniform control flow)
    let dp1 = dpdx(in.world_pos);
    let dp2 = dpdy(in.world_pos);
    let duv1 = dpdx(in.uv);
    let duv2 = dpdy(in.uv);
    let det = duv1.x * duv2.y - duv2.x * duv1.y;
    let idet = select(0.0, 1.0 / det, abs(det) > 1e-12);
    let frame_T = (dp1 * duv2.y - dp2 * duv1.y) * idet;
    let frame_B = (dp2 * duv1.x - dp1 * duv2.x) * idet;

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

    // Baked real-world land cover (R forest, G water, B built-up, A farmland); none when half-extent is 0
    let lc_half = u.geo_params.x;
    let lc_uv = in.world_pos.xz / max(2.0 * lc_half, 1.0) + vec2<f32>(0.5);
    let lc_in = lc_half > 0.0 && lc_uv.x > 0.0 && lc_uv.x < 1.0 && lc_uv.y > 0.0 && lc_uv.y < 1.0;
    let lcv = select(vec4<f32>(0.0), textureSampleLevel(t_landcover, s_albedo, clamp(lc_uv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0), lc_in);
    let lc_ok = lc_in;

    // True tangent-space PBR normal perturbation via cotangent frame
    let n_map_xy = pbr_sample.xy * 2.0 - vec2<f32>(1.0, 1.0);
    let norm_str = tex_blend * (1.0 - smoothstep(180.0, 1400.0, dist)) * select(0.92, 0.0, layer_idx == 8);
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
        let m = tex_sample.rgb;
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
    if layer_idx == 8 && tex_blend > 0.2 {
        emissive += tex_sample.rgb * (0.85 + tex_sample.a * 1.05);
        rough = 0.05;
    }

    // World-space procedural materials: weathered pavement (pmode 1), land-cover terrain (pmode 2), ocean (pmode 4)
    if pmode == 1 {
        let pv = shade_pavement(in.world_pos, in.uv, dist, in.tex_params.y > 2.0, in.tex_params.x, albedo, u.env_params.w);
        albedo = pv.rgb;
        rough = mix(rough, pv.a, 0.85);
    } else if pmode == 2 {
        let gr = shade_ground(in.world_pos, dist, albedo, n, u.env_params.w, lcv, lc_ok);
        albedo = gr.albedo;
        rough = gr.rough;
        n = gr.n;
        ao *= gr.ao;
        if u.geo_params.z > 0.5 {
            // sea & lakes: land-cover mask inside the raster, sea-level test beyond it
            let wm = select(1.0 - smoothstep(u.geo_params.y + 0.6, u.geo_params.y + 2.5, in.world_pos.y), smoothstep(0.35, 0.65, lcv.g), lc_ok);
            if wm > 0.01 {
                let ws = water_surface(in.world_pos.xz, dist);
                albedo = mix(albedo, ws.albedo, wm);
                rough = mix(rough, ws.rough, wm);
                n = normalize(mix(n, ws.n, wm));
                ao = mix(ao, 1.0, wm);
            }
        }
    } else if pmode == 4 {
        let wsurf = water_surface(in.world_pos.xz, dist);
        n = wsurf.n;
        albedo = wsurf.albedo;
        rough = wsurf.rough;
    }

    // Rain on the tower-cab glazing (pattern mode 8): beads, sliding drops with trails, thin water film
    var out_alpha = in.base_color_alpha.a;
    var glass_m = 0.0;
    let wxv = wx();
    if pmode == 8 {
        let rel = in.world_pos.xz - u.cab_light_pos.xz;
        let uvg = vec2<f32>(atan2(rel.x, -rel.y) * length(rel), in.world_pos.y);
        let rain_i = (wxv.rain + wxv.storm) * wxv.precip + wxv.fog * 0.25;
        if rain_i > 0.01 {
            let gd = glass_drops(uvg, u.env_params.x, rain_i);
            let tg = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), base_n));
            n = normalize(n + (tg * gd.x + vec3<f32>(0.0, gd.y, 0.0)) * 0.9);
            glass_m = gd.z;
            out_alpha = max(out_alpha, gd.z * 0.50);
            rough = mix(rough, 0.05, gd.z);
            glass_amt = max(glass_amt, gd.z * 1.2);
        }
    }

    // Wet look on ordinary upward-facing materials (roofs, aprons, vehicles): darker, glossier
    if pmode == 0 && u.env_params.w > 0.05 && unlit < 0.5 {
        let wg = u.env_params.w * smoothstep(0.55, 0.9, base_n.y);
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
        let sn = smoothstep(0.52, 0.85, base_n.y) * select(0.92, 0.55, pmode == 1) * (1.0 - metal * 0.75)
            * (0.75 + 0.25 * smoothstep(0.2, 0.6, noise2d(in.world_pos.xz * 0.9)));
        albedo = mix(albedo, vec3<f32>(0.78, 0.82, 0.90), sn);
        rough = mix(rough, 0.78, sn);
        n = normalize(mix(n, base_n, sn * 0.7));
    }

    // Standing water: flatten the surface, then rain ripples + splash crowns
    var splash = 0.0;
    let rip_amt = max(g_puddle, 0.35 * u.env_params.w * select(0.0, 1.0, pmode == 1 || pmode == 2));
    if g_puddle > 0.02 {
        n = normalize(mix(n, vec3<f32>(0.0, 1.0, 0.0), clamp(g_puddle * 0.92, 0.0, 1.0)));
    }
    if rip_amt > 0.02 && (wxv.rain + wxv.storm) > 0.5 && dist < 80.0 {
        let rp = rain_ripples(in.world_pos.xz, u.env_params.x, wxv.precip);
        let rf = rip_amt * (1.0 - smoothstep(30.0, 80.0, dist));
        n = normalize(n + vec3<f32>(rp.x, 0.0, rp.y) * rf);
        splash = rp.z * rf;
    }
    emissive += u.fog_color_density.rgb * splash * 0.9;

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
    if unlit < 0.5 {
        // Energy-conserving Cook-Torrance PBR + Dual-Lobe Clearcoat + Horizon-Mapped Sky/Earth IBL
        let direct_diff = raw_ndotl * mix(0.14, 1.0, shadow) * cloud_sh;

        let hemi = 0.5 + 0.5 * n.y;
        let amb_atmo = compute_sky_base(normalize(vec3<f32>(n.x, max(n.y, 0.0) * 0.8 + 0.35, n.z)), l, u.env_params.y);
        let sky_hemi = mix(u.ambient_color.rgb * vec3<f32>(0.88, 1.02, 1.28), amb_atmo * 0.50, 0.55);
        let ground_bounce = u.ambient_color.rgb * vec3<f32>(0.42, 0.38, 0.34);
        let ambient = mix(ground_bounce, sky_hemi, hemi) * total_ao;

        let ndoth = max(dot(n, h), 0.0);
        let ndotv = max(dot(n, v), 0.001);
        let f0 = mix(vec3<f32>(0.04), albedo, metal);
        let fresnel = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - ndotv, 5.0);
        let k_d = (vec3<f32>(1.0) - fresnel) * (1.0 - metal);

        let base_spec = ggx_spec(ndoth, ndotv, max(raw_ndotl, 0.001), rough, f0);
        let clearcoat = select(0.0, 0.48, rough < 0.25);
        let cc_spec = ggx_spec(ndoth, ndotv, max(raw_ndotl, 0.001), 0.035, vec3<f32>(0.04)) * clearcoat;
        let spec = (base_spec + cc_spec) * raw_ndotl * mix(0.12, 1.0, shadow) * cloud_sh;

        // Horizon-mapped IBL: bright atmospheric sky above horizon, rich terrain/apron bounce below
        let refl_dir = reflect(-v, n);
        var sky_refl = compute_sky_base(refl_dir, l, u.env_params.y);
        if (g_puddle > 0.1 || glass_m > 0.1) && refl_dir.y > 0.02 {
            let cm = cloud_march(vec3<f32>(in.world_pos.x, max(in.world_pos.y, 0.0), in.world_pos.z), refl_dir, l, u.env_params.x, 5, 0.5, false);
            sky_refl = sky_refl * (1.0 - cm.a) + cm.rgb;
        }
        let earth_refl = mix(vec3<f32>(0.045, 0.06, 0.075), vec3<f32>(0.015, 0.025, 0.04), u.env_params.y);
        let env_refl = mix(earth_refl, sky_refl, smoothstep(-0.16, 0.08, refl_dir.y));
        let sun_refl_pow = mix(220.0, 14.0, rough);
        let sun_refl = u.sun_color.rgb * pow(max(dot(refl_dir, l), 0.0), sun_refl_pow) * mix(1.25, 0.05, rough);
        let env_vis = pow(1.0 - rough, 1.75) * mix(0.38, 1.0, shadow * 0.5 + 0.5);
        let ibl_spec = (env_refl + sun_refl) * fresnel * env_vis * total_ao * (0.64 + metal * 0.78) * (1.0 + glass_amt * 3.6) * (1.0 + g_puddle * 1.5);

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
            cab_diff += warm_ceil * (cl_ndotl * 0.75 + 0.25) * 0.85;
            cab_spec += warm_ceil * cl_spec_brdf * cl_ndotl * 0.90;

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

        lit_color = k_d * albedo * (ambient + u.sun_color.rgb * direct_diff + cab_diff)
            + u.sun_color.rgb * spec
            + cab_spec
            + ibl_spec;
    }

    lit_color += emissive;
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
