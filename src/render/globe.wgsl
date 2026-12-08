// Ray-traced Earth globe: NASA imagery, bump-mapped relief, ocean glints, volumetric-ish clouds with shadows,
// city lights, twilight terminator, analytic Rayleigh/Mie atmosphere and a star field.
struct GU {
    cam: vec4<f32>,      // xyz position, w = distance
    right: vec4<f32>,
    up: vec4<f32>,
    fwd: vec4<f32>,
    sun: vec4<f32>,      // xyz direction to sun
    p0: vec4<f32>,       // x aspect, y tan(half fov), z time, w fade
    p1: vec4<f32>,       // x srgb_out, y selected idx, z hovered idx, w pin count
    pins: array<vec4<f32>, 32>, // xyz dir, w = flags
};
@group(0) @binding(0) var<uniform> u: GU;
@group(0) @binding(1) var t_day: texture_2d<f32>;
@group(0) @binding(2) var t_night: texture_2d<f32>;
@group(0) @binding(3) var t_topo: texture_2d<f32>;
@group(0) @binding(4) var t_water: texture_2d<f32>;
@group(0) @binding(5) var smp: sampler;

struct VOut { @builtin(position) pos: vec4<f32>, @location(0) ndc: vec2<f32> };
@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> VOut {
    var p = array<vec2<f32>, 3>(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
    var o: VOut;
    o.pos = vec4(p[vi], 0.0, 1.0);
    o.ndc = p[vi];
    return o;
}

const PI: f32 = 3.14159265;

fn hash31(p: vec3<f32>) -> f32 {
    var q = fract(p * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}
fn hash33(p: vec3<f32>) -> vec3<f32> {
    var q = fract(p * vec3(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yxz + 33.33);
    return fract((q.xxy + q.yxx) * q.zyx);
}
fn vnoise(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    let a = mix(mix(hash31(i), hash31(i + vec3(1.0, 0.0, 0.0)), w.x), mix(hash31(i + vec3(0.0, 1.0, 0.0)), hash31(i + vec3(1.0, 1.0, 0.0)), w.x), w.y);
    let b = mix(mix(hash31(i + vec3(0.0, 0.0, 1.0)), hash31(i + vec3(1.0, 0.0, 1.0)), w.x), mix(hash31(i + vec3(0.0, 1.0, 1.0)), hash31(i + vec3(1.0, 1.0, 1.0)), w.x), w.y);
    return mix(a, b, w.z);
}
fn fbm(p0: vec3<f32>, oct: i32) -> f32 {
    var p = p0;
    var a = 0.5;
    var s = 0.0;
    for (var i = 0; i < oct; i++) {
        s += a * vnoise(p);
        p = p * 2.03 + vec3(7.1, 3.7, 1.3);
        a *= 0.5;
    }
    return s;
}

fn dir_uv(n: vec3<f32>) -> vec2<f32> {
    let lon = atan2(n.x, n.z);
    let lat = asin(clamp(n.y, -1.0, 1.0));
    return vec2(lon / (2.0 * PI) + 0.5, 0.5 - lat / PI);
}

fn sphere_hit(ro: vec3<f32>, rd: vec3<f32>, r: f32) -> vec2<f32> {
    let b = dot(ro, rd);
    let c = dot(ro, ro) - r * r;
    let d = b * b - c;
    if (d < 0.0) { return vec2(-1.0, -1.0); }
    let s = sqrt(d);
    return vec2(-b - s, -b + s);
}

fn cloud_cover(n: vec3<f32>, t: f32, oct: i32) -> f32 {
    // slow zonal drift; jet-stream-ish shear gives large frontal banding
    let lat = asin(clamp(n.y, -1.0, 1.0));
    let ang = t * 0.0035 * (1.0 + 0.6 * sin(lat * 3.0));
    let ca = cos(ang);
    let sa = sin(ang);
    let q = vec3(n.x * ca - n.z * sa, n.y, n.x * sa + n.z * ca);
    let base = fbm(q * 3.1, 5);
    let det = fbm(q * 11.0 + vec3(3.0), oct);
    let band = 0.5 + 0.5 * sin(lat * 6.0 + base * 4.0);
    var c = base * 0.95 + det * 0.5 + band * 0.1 - 0.86;
    return smoothstep(0.0, 0.3, c);
}

fn stars(rd: vec3<f32>) -> vec3<f32> {
    var col = vec3(0.0);
    let g = rd * 220.0;
    let id = floor(g);
    let f = fract(g) - 0.5;
    let h = hash33(id);
    let on = step(0.986, h.x);
    let d = length(f + (h - 0.5) * 0.5);
    let tw = 0.75 + 0.25 * sin(u.p0.z * (1.0 + h.y * 3.0) + h.z * 40.0);
    let tint = mix(vec3(0.7, 0.8, 1.0), vec3(1.0, 0.85, 0.7), h.y);
    col += tint * on * smoothstep(0.32, 0.0, d) * (0.4 + 1.6 * h.z) * tw;
    // soft galactic band
    let gp = normalize(vec3(0.3, 0.9, 0.35));
    let band = exp(-pow(dot(rd, gp) * 3.2, 2.0));
    let dust = fbm(rd * 6.0, 5);
    col += vec3(0.07, 0.075, 0.10) * band * (0.35 + dust * 1.3);
    return col;
}

fn atmosphere(ro: vec3<f32>, rd: vec3<f32>, t0: f32, t1: f32, sun: vec3<f32>, surf_t: f32) -> vec4<f32> {
    // returns (inscatter rgb, view transmittance)
    let steps = 14;
    let dt = (t1 - t0) / f32(steps);
    var od = 0.0;
    var acc = vec3(0.0);
    let mu = dot(rd, sun);
    let ph_r = 0.0596831 * (1.0 + mu * mu);
    let g = 0.78;
    let ph_m = 0.0795775 * (1.0 - g * g) * (1.0 + mu * mu) / ((2.0 + g * g) * pow(1.0 + g * g - 2.0 * g * mu, 1.5));
    let beta_r = vec3(5.8, 13.5, 33.1) * 0.55;
    let beta_m = 3.2;
    for (var i = 0; i < steps; i++) {
        let p = ro + rd * (t0 + (f32(i) + 0.5) * dt);
        let h = max(length(p) - 1.0, 0.0);
        let dr = exp(-h / 0.0105) * dt * 8.0;
        let dm = exp(-h / 0.0042) * dt * 8.0;
        od += dr;
        let cs = dot(normalize(p), sun);
        // approximate optical depth towards the sun (sets the red sunsets)
        let sl = 1.0 / max(cs + 0.12, 0.045);
        let ls = exp(-(beta_r * exp(-h / 0.0105) * sl * 0.22) - beta_m * 0.5 * exp(-h / 0.0042) * sl * 0.22);
        let shadow = smoothstep(-0.28, 0.08, cs);
        let att = exp(-(beta_r * od) * 0.7 - beta_m * 0.6 * od * 0.6);
        acc += att * ls * shadow * (beta_r * dr * ph_r * 1.2 + vec3(beta_m * dm * ph_m * 1.2));
    }
    let tr = exp(-(beta_r * od) * 0.7);
    return vec4(acc * 1.9, (tr.x + tr.y + tr.z) / 3.0);
}

fn aces(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51; let b = 0.03; let c = 2.43; let d = 0.59; let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3(0.0), vec3(1.0));
}

@fragment
fn fs_main(in: VOut) -> @location(0) vec4<f32> {
    let ro = u.cam.xyz;
    let rd = normalize(u.fwd.xyz + u.right.xyz * (in.ndc.x * u.p0.x * u.p0.y) + u.up.xyz * (in.ndc.y * u.p0.y));
    let sun = normalize(u.sun.xyz);
    let R_ATM = 1.028;
    let hit = sphere_hit(ro, rd, 1.0);
    let hit_a = sphere_hit(ro, rd, R_ATM);
    let t = u.p0.z;
    let dist = u.cam.w;
    let close = clamp((2.4 - dist) / 1.2, 0.0, 1.0);

    var col = vec3(0.0);
    if (hit.x > 0.0) {
        let p = ro + rd * hit.x;
        var n = normalize(p);
        let uv = dir_uv(n);
        // texel footprint -> explicit mip level (no screen derivatives, so no equirect seam artefacts)
        let cosi = max(dot(n, -rd), 0.08);
        let foot = u.right.w * hit.x / cosi;
        let lod = clamp(log2(max(foot / (2.0 * PI) * 4096.0, 1.0)), 0.0, 10.0);
        let uvs = uv;
        let day = textureSampleLevel(t_day, smp, uvs, lod).rgb;
        let nl = textureSampleLevel(t_night, smp, uvs, lod).rgb;
        let wat = textureSampleLevel(t_water, smp, uvs, lod).r;
        let e = 1.0 / 2048.0;
        let hx = textureSampleLevel(t_topo, smp, uvs + vec2(e, 0.0), lod).r - textureSampleLevel(t_topo, smp, uvs - vec2(e, 0.0), lod).r;
        let hy = textureSampleLevel(t_topo, smp, uvs + vec2(0.0, e), lod).r - textureSampleLevel(t_topo, smp, uvs - vec2(0.0, e), lod).r;
        let east = normalize(cross(vec3(0.0, 1.0, 0.0), n) + vec3(1e-5, 0.0, 0.0));
        let north = cross(n, east);
        let land = 1.0 - wat;
        let bump = (6.0 + 22.0 * close) * land;
        n = normalize(n - east * hx * bump * 0.18 + north * hy * bump * 0.18);
        let geo_n = normalize(p);

        // micro detail so extreme zoom never looks like a blurry texture
        let micro = (fbm(geo_n * 600.0, 4) - 0.5) * 0.35 * close * land;
        let micro2 = (fbm(geo_n * 2400.0, 3) - 0.5) * 0.25 * close * land;
        var alb = day * (1.0 + micro + micro2);
        alb = pow(alb, vec3(1.06)) * 1.05;

        let cs = dot(n, sun);
        let cg = dot(geo_n, sun);
        // cloud cover and its shadow on the ground
        let oct = 3 + i32(close * 3.0);
        let cc = cloud_cover(geo_n, t, oct);
        let sh_p = normalize(geo_n + sun * 0.012 - ro * 0.0);
        let cshadow = cloud_cover(sh_p, t, 3);
        let sunlit = smoothstep(-0.06, 0.12, cg);
        var lit = max(cs, 0.0) * sunlit * (1.0 - 0.55 * cshadow);

        // ocean: glint + fresnel reflection of the sky
        let V = -rd;
        let H = normalize(sun + V);
        let waves = fbm(geo_n * 420.0 + vec3(t * 0.02), 4) - 0.5;
        let nw = normalize(geo_n + (east * waves + north * (fbm(geo_n * 380.0 + vec3(9.0, t * 0.02, 1.0), 3) - 0.5)) * 0.012 * (0.4 + close));
        let nh = max(dot(nw, normalize(sun + V)), 0.0);
        let spec_w = min(pow(nh, 2600.0) * 9.0 + pow(nh, 260.0) * 0.28, 3.0);
        let fres = 0.02 + 0.98 * pow(1.0 - max(dot(geo_n, V), 0.0), 5.0);
        let sky_refl = vec3(0.12, 0.24, 0.48) * (0.35 + 0.65 * max(cg, 0.0));
        var surf = alb * (lit * vec3(1.0, 0.97, 0.92) * 1.15 + vec3(0.012, 0.018, 0.034));
        surf += wat * (spec_w * lit * (1.0 - cc * 0.8) * vec3(1.0, 0.95, 0.85) + fres * sky_refl * 0.85 * sunlit);
        // snow / ice sparkle
        let ice = smoothstep(0.78, 0.95, max(max(day.r, day.g), day.b) * (day.r + day.g + day.b) / 3.0 * 1.0) * land;
        surf += ice * pow(max(dot(reflect(-sun, n), V), 0.0), 18.0) * 0.12 * lit;

        // city lights on the night side, hidden by clouds
        let dark = 1.0 - smoothstep(-0.14, 0.04, cg);
        let lights = pow(nl, vec3(1.15)) * vec3(1.0, 0.78, 0.5) * 2.6;
        surf += lights * dark * (1.0 - cc * 0.88) * land;

        // clouds themselves
        let cl_lit = max(cg, 0.0) * 0.95 + 0.05;
        let cl_col = mix(vec3(0.04, 0.05, 0.08), vec3(1.0, 0.99, 0.97), clamp(cl_lit * smoothstep(-0.12, 0.22, cg) + 0.03, 0.0, 1.0));
        let cl_edge = mix(0.88, 1.0, fbm(geo_n * 9.0, 3));
        surf = mix(surf, cl_col * cl_edge * (0.85 + 0.3 * sunlit), cc * 0.92);

        // airport pins glow on the ground (occlusion-correct, they sit on the sphere)
        let npins = i32(u.p1.w);
        for (var i = 0; i < npins; i++) {
            let pd = u.pins[i];
            let ang = acos(clamp(dot(geo_n, pd.xyz), -1.0, 1.0));
            let rad = 0.0075 * clamp(dist - 0.95, 0.15, 3.0);
            let selected = abs(f32(i) - u.p1.y) < 0.5;
            let hov = abs(f32(i) - u.p1.z) < 0.5;
            let core = smoothstep(rad, rad * 0.35, ang);
            let ring_r = rad * (1.7 + 0.35 * sin(t * 3.0));
            let ring = smoothstep(rad * 0.28, 0.0, abs(ang - ring_r)) * select(0.0, 1.0, selected || hov);
            var pc = vec3(1.0, 0.82, 0.35);
            if (pd.w > 0.5) { pc = vec3(0.35, 1.0, 0.65); }
            if (selected) { pc = vec3(1.0, 0.35, 0.25); }
            surf += pc * (core * 2.2 + ring * 1.6) * (0.5 + 0.5 * max(1.0 - cc * 0.6, 0.2));
        }
        col = surf;

        // atmosphere in front of the surface
        let at = atmosphere(ro, rd, max(hit_a.x, 0.0), hit.x, sun, hit.x);
        col = col * mix(1.0, at.w, 0.30) + at.rgb * 0.55;
    } else {
        col = stars(rd);
        // sun disc/glare
        let mu = max(dot(rd, sun), 0.0);
        col += vec3(1.0, 0.92, 0.78) * (pow(mu, 900.0) * 14.0 + pow(mu, 60.0) * 0.18);
        if (hit_a.y > 0.0) {
            let t0 = max(hit_a.x, 0.0);
            let at = atmosphere(ro, rd, t0, hit_a.y, sun, hit_a.y);
            col = col * at.w + at.rgb;
        }
    }

    col *= 1.0;
    var mapped = aces(col * 0.9);
    // tiny vignette
    let vq = in.ndc * vec2(0.9, 1.0);
    mapped *= 1.0 - 0.22 * dot(vq, vq) * 0.5;
    mapped *= u.p0.w;
    if (u.p1.x < 0.5) {
        mapped = pow(mapped, vec3(1.0 / 2.2));
    }
    return vec4(mapped, 1.0);
}
