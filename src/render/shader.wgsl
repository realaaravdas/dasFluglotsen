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

// ---- Cumulus layer shared by sky and ground cloud-shadows ----
fn cloud_field(p: vec2<f32>, t: f32) -> f32 {
    let q = p * 0.00036 + vec2<f32>(t * 0.0042, t * 0.0016);
    let w = vec2<f32>(noise2d(q * 0.9), noise2d(q * 0.9 + vec2<f32>(7.1, 3.3))) * 0.9;
    return fbm5(q * 1.7 + w);
}

fn overcast_amount() -> f32 {
    return smoothstep(0.00003, 0.00042, u.fog_color_density.w);
}

fn cloud_cover_threshold(overcast: f32) -> f32 {
    return mix(0.555, 0.26, overcast);
}

fn cloud_shadow_at(wp: vec3<f32>) -> f32 {
    let s = normalize(u.sun_dir.xyz);
    if s.y < 0.03 {
        return 1.0;
    }
    let oc = overcast_amount();
    let k = (2300.0 - wp.y) / max(s.y, 0.14);
    let cp = wp.xz + s.xz * k;
    let thr = cloud_cover_threshold(oc);
    let m = smoothstep(thr, thr + 0.16, cloud_field(cp, u.env_params.x));
    return 1.0 - m * mix(0.52, 0.32, oc) * smoothstep(0.03, 0.2, s.y);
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
    let twilight = clamp(1.0 - abs(sun_dir.y) * 2.4, 0.0, 1.0);

    var sky = compute_sky_base(dir, sun_dir, night);
    let oc = overcast_amount();
    let fog_sky = u.fog_color_density.xyz;
    sky = mix(sky, fog_sky * (0.55 + 0.45 * smoothstep(-0.1, 0.5, sun_dir.y)), clamp(u.fog_color_density.w * 280.0, 0.0, 0.76));

    if sun_dir.y > -0.14 {
        // Sun disc with limb darkening, atmospheric-extinction tinted, tight glare + wide aureole
        let sun_disc = smoothstep(0.99955, 0.99985, sun_dot);
        let sun_glare = pow(sun_dot, 180.0) * 2.2 * day;
        let sun_halo = pow(sun_dot, 38.0) * 0.85 * day;
        let sun_bloom = pow(sun_dot, 6.0) * 0.30 * day;
        let sun_vis = (1.0 - oc * 0.92) * smoothstep(-0.05, 0.04, sun_dir.y);
        sky += u.sun_color.xyz * (sun_disc * 14.0 + sun_glare + sun_halo + sun_bloom) * sun_vis;
    }

    if night > 0.45 && up > 0.02 {
        let star_vis = smoothstep(0.45, 0.85, night) * (1.0 - oc * 0.9);
        let moon_dir = normalize(vec3<f32>(-sun_dir.x, max(-sun_dir.y, 0.28), -sun_dir.z));
        let moon_dot = max(dot(dir, moon_dir), 0.0);
        let moon_disc = smoothstep(0.9995, 0.9998, moon_dot);
        let moon_halo = pow(moon_dot, 72.0) * 0.36;
        sky += vec3<f32>(0.85, 0.91, 1.0) * (moon_disc * 2.6 + moon_halo) * star_vis;

        let star_uv = dir.xz / (up + 0.35) * 210.0;
        let star_cell = floor(star_uv);
        let star_val = hash21(star_cell);
        if star_val > 0.9945 {
            let sub = fract(star_uv) - vec2<f32>(0.5);
            let sd = smoothstep(0.34, 0.0, length(sub));
            let temp = hash21(star_cell + 9.1);
            let star_col = mix(vec3<f32>(1.0, 0.82, 0.66), vec3<f32>(0.72, 0.84, 1.0), temp);
            let twinkle = 0.55 + 0.45 * sin(u.env_params.x * 2.6 + star_val * 95.0);
            sky += star_col * star_vis * twinkle * sd * smoothstep(0.03, 0.24, up) * 2.2;
        }
        // faint Milky Way band
        let mw_c = dot(dir, normalize(vec3<f32>(0.35, 0.55, 0.75)));
        let mw = exp(-mw_c * mw_c * 28.0) * (0.5 + 0.8 * fbm4(dir.xz * 7.0 / (up + 0.4)));
        sky += vec3<f32>(0.10, 0.12, 0.20) * mw * star_vis * smoothstep(0.05, 0.3, up) * 0.55;
    }

    // Altitude-plane cumulus: true parallax + perspective compression toward the horizon, with sun-side
    // optical depth, powder darkening, silver lining and aerial-perspective haze fade.
    if dir.y > 0.004 {
        let cam_h = max(u.cam_pos.y, 0.0);
        let t_pl = max(2300.0 - cam_h, 100.0) / dir.y;
        let cp = u.cam_pos.xz + dir.xz * t_pl;
        let thr = cloud_cover_threshold(oc);
        let base_c = cloud_field(cp, u.env_params.x);
        let sun_step = sun_dir.xz / max(sun_dir.y, 0.16) * 420.0;
        let d1 = cloud_field(cp + sun_step * 0.35, u.env_params.x);
        let d2 = cloud_field(cp + sun_step * 0.9, u.env_params.x);
        let od = (max(d1 - thr, 0.0) + max(d2 - thr, 0.0)) * 3.6;
        let beer = exp(-od * 2.4);
        let powder = 1.0 - exp(-od * 5.0);
        let direct_trans = clamp(beer * (0.55 + 0.7 * powder) + 0.06, 0.0, 1.0);

        let dens = smoothstep(thr, thr + 0.17, base_c);
        let thick = smoothstep(thr + 0.02, thr + 0.34, base_c);
        let horizon_fade = smoothstep(0.004, 0.11, dir.y);
        let hg = (1.0 - 0.58 * 0.58) / (4.0 * PI * pow(max(1.0 + 0.58 * 0.58 - 2.0 * 0.58 * sun_dot, 0.04), 1.5));
        let silver = clamp(hg * 0.55, 0.0, 3.0) * (1.0 - thick * 0.75) * day * (1.0 - oc * 0.7);
        let lit = u.sun_color.rgb * 0.52;
        let shade = u.ambient_color.rgb * vec3<f32>(1.15, 1.18, 1.32) * 1.35 + lit * 0.05;
        var cloud_col = mix(shade, lit, direct_trans) + u.sun_color.rgb * silver * 0.32;
        cloud_col = mix(cloud_col, cloud_col * vec3<f32>(0.55, 0.58, 0.64), oc * (0.45 + 0.45 * thick));
        // aerial perspective: distant cloud decks sink into the horizon haze
        let haze = compute_sky_base(vec3<f32>(dir.x, 0.02, dir.z), sun_dir, night);
        cloud_col = mix(cloud_col, haze * 1.05, 1.0 - smoothstep(0.02, 0.32, dir.y));
        sky = mix(sky, cloud_col, dens * horizon_fade * mix(0.93, 1.0, oc));

        // High-altitude cirrus streaks
        let cir_p = (u.cam_pos.xz + dir.xz * (9000.0 / max(dir.y, 0.03))) * 0.00022 + vec2<f32>(u.env_params.x * 0.0012, 0.0);
        let cirrus_n = fbm4(cir_p * vec2<f32>(0.7, 3.2) + vec2<f32>(fbm4(cir_p * 1.3) * 0.8, 0.0));
        let cirrus_mask = smoothstep(0.52, 0.86, cirrus_n) * smoothstep(0.02, 0.2, dir.y) * 0.42 * (1.0 - oc * 0.8);
        let cirrus_col = mix(u.sun_color.rgb * 0.46 + shade * 0.3, u.ambient_color.rgb * 0.6, night);
        sky = mix(sky, cirrus_col, cirrus_mask * (1.0 - dens * 0.8));
    }

    // Multi-band Aurora Borealis
    if u.env_params.z > 0.04 && up > 0.05 {
        let auv = dir.xz / (up + 0.20);
        let swirl = fbm4(auv * 1.8 + vec2<f32>(u.env_params.x * 0.06, 0.0));
        let wave1 = sin(auv.x * 4.2 + u.env_params.x * 0.42 + swirl * 4.2);
        let wave2 = sin(auv.x * 7.5 - u.env_params.x * 0.28 + swirl * 2.8);
        let curtain = smoothstep(0.24, 0.96, wave1 * 0.7 + wave2 * 0.3)
            * smoothstep(0.05, 0.32, up)
            * (1.0 - smoothstep(0.42, 0.92, up));
        let aur_emerald = vec3<f32>(0.10, 0.96, 0.56);
        let aur_violet = vec3<f32>(0.55, 0.22, 0.98);
        let aur_col = mix(aur_emerald, aur_violet, clamp(swirl * 1.3 - 0.2, 0.0, 1.0));
        sky += aur_col * curtain * u.env_params.z * 1.35;
    }

    // Linear HDR radiance (tone-mapped + bloomed in post.wgsl)
    return vec4<f32>(max(sky, vec3<f32>(0.0)), 1.0);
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
    let puddle = smoothstep(0.56, 0.74, fbm4(p * 0.019 + vec2<f32>(8.0, 2.0)) + (1.0 - fine_fade) * 0.0) * wet * (1.0 - smoothstep(400.0, 2500.0, dist));
    col *= 1.0 - 0.30 * wet - 0.25 * puddle;
    rough = mix(rough * (1.0 - 0.25 * wet), 0.05, puddle);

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
    rough = mix(rough, 0.12, wet * 0.8 * (1.0 - rubber * 0.5));
    col *= 1.0 - 0.32 * wet;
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

    // True sRGB-to-Linear Albedo Decode so AgX Filmic Tone Mapping receives accurate physical reflectance
    albedo = pow(max(albedo, vec3<f32>(0.002)), vec3<f32>(2.15));

    let raw_ndotl = max(dot(n, l), 0.0);
    let shadow = sample_shadow_pcf(in.world_pos, raw_ndotl);

    // Subtle world-space micro-detail modulation on macro materials so close surfaces never look plastic
    let micro = noise2d(in.world_pos.xz * 0.42);
    rough = clamp(rough + (micro - 0.5) * 0.05, 0.03, 0.98);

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
        let sky_refl = compute_sky_base(refl_dir, l, u.env_params.y);
        let earth_refl = mix(vec3<f32>(0.045, 0.06, 0.075), vec3<f32>(0.015, 0.025, 0.04), u.env_params.y);
        let env_refl = mix(earth_refl, sky_refl, smoothstep(-0.16, 0.08, refl_dir.y));
        let sun_refl_pow = mix(220.0, 14.0, rough);
        let sun_refl = u.sun_color.rgb * pow(max(dot(refl_dir, l), 0.0), sun_refl_pow) * mix(1.25, 0.05, rough);
        let env_vis = pow(1.0 - rough, 1.75) * mix(0.38, 1.0, shadow * 0.5 + 0.5);
        let ibl_spec = (env_refl + sun_refl) * fresnel * env_vis * total_ao * (0.64 + metal * 0.78) * (1.0 + glass_amt * 3.6);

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

    // Aerial perspective: wavelength-dependent extinction toward the *same* atmosphere model used by the sky,
    // so distant terrain, buildings and the horizon always match. Weather fog layered on top.
    let night = u.env_params.y;
    let view_dir = -v;
    let height_atten = exp(-max(in.world_pos.y, 0.0) * 0.00055);
    let haze_dir = normalize(vec3<f32>(view_dir.x, clamp(view_dir.y, 0.0, 0.6) * 0.30 + 0.02, view_dir.z));
    let haze_col = compute_sky_base(haze_dir, l, night);
    let beta = (vec3<f32>(0.000015, 0.000034, 0.000082) * 1.05 + vec3<f32>(0.000014)) * mix(0.55, 1.0, height_atten);
    let t_atm = exp(-beta * dist);
    let t_fog = exp(-u.fog_color_density.w * dist * mix(0.45, 1.0, exp(-max(in.world_pos.y, 0.0) * 0.0020)));
    var lit_fogged = lit_color * t_atm + haze_col * (vec3<f32>(1.0) - t_atm);
    var out_rgb = mix(u.fog_color_density.rgb, lit_fogged, t_fog);
    if dist < 28.0 && in.base_color_alpha.a < 0.5 {
        out_rgb = lit_color;
    }

    // Linear HDR radiance (bloomed + ACES tone-mapped in post.wgsl)
    return vec4<f32>(max(out_rgb, vec3<f32>(0.0)), in.base_color_alpha.a);
}
