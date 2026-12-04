struct Uniforms {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    ambient_color: vec4<f32>,
    fog_color_density: vec4<f32>, // xyz = base weather fog color, w = density
    env_params: vec4<f32>,        // x = time_s, y = night_factor, z = aurora_strength, w = wet_ground
    cab_light_pos: vec4<f32>,     // xyz = tower cab practical light pos, w = radius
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

// ---- Noise & Tone Mapping ----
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

fn aces_filmic(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn compute_sky_base(dir: vec3<f32>, sun_dir: vec3<f32>, night: f32) -> vec3<f32> {
    let up = clamp(dir.y, -0.15, 1.0);
    let sun_dot = max(dot(dir, sun_dir), 0.0);
    let twilight = clamp(1.0 - abs(sun_dir.y) * 2.4, 0.0, 1.0);

    let day_zenith = vec3<f32>(0.09, 0.30, 0.72);
    let day_horizon = mix(vec3<f32>(0.56, 0.76, 0.95), vec3<f32>(0.98, 0.64, 0.38), twilight * 0.78);
    let night_zenith = vec3<f32>(0.012, 0.025, 0.068);
    let night_horizon = vec3<f32>(0.055, 0.105, 0.21);

    var sky = mix(
        mix(day_horizon, day_zenith, pow(max(up, 0.0), 0.48)),
        mix(night_horizon, night_zenith, pow(max(up, 0.0), 0.62)),
        night
    );

    // Mie forward-scattering golden-hour band
    let horizon_band = pow(1.0 - abs(up), 3.4);
    let mie_glow = pow(sun_dot, 3.0) * horizon_band * (0.35 + 1.05 * twilight) * (1.0 - night * 0.85);
    sky += vec3<f32>(1.0, 0.48, 0.18) * mie_glow;
    return sky;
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
    sky = mix(sky, u.fog_color_density.xyz, clamp(u.fog_color_density.w * 280.0, 0.0, 0.76));

    // Sun disc + Mie corona
    if sun_dir.y > -0.15 {
        let sun_disc = smoothstep(0.9994, 0.99986, sun_dot);
        let sun_halo = pow(sun_dot, 36.0) * 0.62 * day;
        let sun_bloom = pow(sun_dot, 5.0) * 0.18 * day;
        sky += u.sun_color.xyz * (sun_disc * 3.8 + sun_halo + sun_bloom);
    }

    // Moon & crisp twinkling starfield at night
    if night > 0.20 && up > 0.02 {
        let moon_dir = normalize(vec3<f32>(-sun_dir.x, max(-sun_dir.y, 0.28), -sun_dir.z));
        let moon_dot = max(dot(dir, moon_dir), 0.0);
        let moon_disc = smoothstep(0.9995, 0.9998, moon_dot);
        let moon_halo = pow(moon_dot, 72.0) * 0.28;
        sky += vec3<f32>(0.85, 0.91, 1.0) * (moon_disc * 1.65 + moon_halo) * night;

        let star_uv = dir.xz / (up + 0.35) * 185.0;
        let star_val = hash21(floor(star_uv));
        if star_val > 0.9942 {
            let twinkle = 0.55 + 0.45 * sin(u.env_params.x * 2.6 + star_val * 95.0);
            sky += vec3<f32>(0.90, 0.95, 1.0) * night * twinkle * smoothstep(0.02, 0.22, up);
        }
    }

    // Dual-layer Painterly Cumulus + Cirrus Clouds with sunlit silver/gold rims
    if up > 0.015 {
        let cloud_uv = dir.xz / (up + 0.17) * 1.45 + vec2<f32>(u.env_params.x * 0.009, u.env_params.x * 0.004);
        let base_c = fbm4(cloud_uv * 1.9);
        let shade_c = fbm4(cloud_uv * 1.9 + sun_dir.xz * 0.11);
        let cloud_mask = smoothstep(0.49, 0.82, base_c) * smoothstep(0.015, 0.22, up);
        let sun_edge = clamp((base_c - shade_c) * 3.6 + 0.52, 0.0, 1.0);
        let cloud_lit = mix(
            mix(vec3<f32>(0.99, 0.97, 0.94), vec3<f32>(1.0, 0.72, 0.44), twilight),
            vec3<f32>(0.22, 0.28, 0.40),
            night
        );
        let cloud_shadow = mix(vec3<f32>(0.45, 0.55, 0.69), vec3<f32>(0.08, 0.11, 0.19), night);
        let cloud_col = mix(cloud_shadow, cloud_lit, sun_edge * 0.80 + pow(sun_dot, 3.0) * 0.35);
        sky = mix(sky, cloud_col, cloud_mask * 0.76);
    }

    // Multi-band Aurora Borealis curtains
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
        sky += aur_col * curtain * u.env_params.z * 0.98;
    }

    return vec4<f32>(aces_filmic(sky), 1.0);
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
    let nmat = mat3x3<f32>(inst.model_0.xyz, inst.model_1.xyz, inst.model_2.xyz);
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

fn sample_shadow_pcf(world_pos: vec3<f32>, n_dot_l: f32) -> f32 {
    let light_clip = u.light_view_proj * vec4<f32>(world_pos, 1.0);
    let proj = light_clip.xyz / max(light_clip.w, 0.0001);
    let shadow_uv = vec2<f32>(proj.x * 0.5 + 0.5, 0.5 - proj.y * 0.5);
    let in_bounds = shadow_uv.x >= 0.02 && shadow_uv.x <= 0.98 && shadow_uv.y >= 0.02 && shadow_uv.y <= 0.98 && proj.z >= 0.0 && proj.z <= 1.0;

    let bias = max(0.0012 * (1.0 - n_dot_l), 0.00035);
    let texel = 1.0 / 2048.0;
    var sum = 0.0;
    for (var ox = -1; ox <= 1; ox = ox + 1) {
        for (var oy = -1; oy <= 1; oy = oy + 1) {
            let suv = clamp(shadow_uv + vec2<f32>(f32(ox), f32(oy)) * texel * 1.4, vec2<f32>(0.001), vec2<f32>(0.999));
            sum += textureSampleCompare(t_shadow, s_shadow, suv, proj.z - bias);
        }
    }
    let pcf = sum / 9.0;
    let edge_fade = smoothstep(0.0, 0.12, min(min(shadow_uv.x, 1.0 - shadow_uv.x), min(shadow_uv.y, 1.0 - shadow_uv.y)));
    if !in_bounds {
        return 1.0;
    }
    return mix(1.0, pcf, edge_fade);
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

@fragment
fn fs_world(in: WorldOut) -> @location(0) vec4<f32> {
    let base_n = normalize(in.world_normal);
    let v_vec = u.cam_pos.xyz - in.world_pos;
    let dist = length(v_vec);
    let v = v_vec / max(dist, 0.001);
    let l = normalize(u.sun_dir.xyz);
    let h = normalize(l + v);

    let layer_idx = clamp(i32(in.tex_params.x + 0.5), 0, 9);
    let tiled_uv = in.uv * in.tex_params.yz;
    let tex_sample = textureSample(t_albedo, s_albedo, tiled_uv, layer_idx);
    let tex_blend = clamp(in.tex_params.w, 0.0, 1.0);

    // Tactile micro-bump normal perturbation (skip sharp UI/window grid layers 3 & 8)
    let luma = dot(tex_sample.rgb, vec3<f32>(0.299, 0.587, 0.114));
    let dx_luma = dpdx(luma);
    let dy_luma = dpdy(luma);
    let allow_bump = select(1.0, 0.0, layer_idx == 3 || layer_idx == 8);
    let bump_str = tex_blend * allow_bump * (1.0 - smoothstep(140.0, 950.0, dist)) * 0.32;
    var n = normalize(base_n - vec3<f32>(dx_luma, 0.0, dy_luma) * bump_str * 10.0);

    var albedo = in.base_color_alpha.rgb * mix(vec3<f32>(1.0), tex_sample.rgb, tex_blend);
    var emissive = in.emissive_rgb_str.rgb * in.emissive_rgb_str.a;
    var rough = clamp(in.material_params.x, 0.06, 1.0);
    let metal = in.material_params.y;
    let pmode = i32(in.material_params.z + 0.5);
    let unlit = in.material_params.w;

    // Layer 3 active windows (skyscrapers & houses)
    if layer_idx == 3 && tex_blend > 0.2 {
        let win_mask = tex_sample.a;
        let night_boost = 0.22 + u.env_params.y * 1.45;
        let flicker = 0.88 + 0.12 * sin(u.env_params.x * 1.4 + in.world_pos.x * 0.07);
        emissive += tex_sample.rgb * win_mask * night_boost * flicker * 0.88;
    }

    // Layer 5 aircraft cabin window band
    if layer_idx == 5 && tex_sample.a > 0.3 {
        rough = 0.10;
        emissive += vec3<f32>(1.0, 0.86, 0.58) * u.env_params.y * 0.42;
    }

    // Layer 8 glowing Yosemite STARS+ monitor screen inside cab!
    if layer_idx == 8 && tex_blend > 0.2 {
        emissive += tex_sample.rgb * (0.65 + tex_sample.a * 0.85);
        rough = 0.08;
    }

    // Surface macro-detail modes
    if pmode == 1 {
        let g = noise2d(in.world_pos.xz * 0.09);
        albedo *= (0.88 + g * 0.22);
        rough = mix(rough, 0.14, u.env_params.w * 0.85);
    } else if pmode == 2 {
        let g1 = fbm4(in.world_pos.xz * 0.008);
        albedo *= (0.78 + g1 * 0.42);
    } else if pmode == 4 {
        // Hyper-realistic multi-wave glittering ocean water!
        let t = u.env_params.x;
        let wx = sin(in.world_pos.x * 0.11 + t * 1.4) * 0.06 + cos(in.world_pos.z * 0.19 - t * 1.9) * 0.05;
        let wz = cos(in.world_pos.z * 0.13 + t * 1.2) * 0.06 + sin((in.world_pos.x + in.world_pos.z) * 0.07 - t * 1.6) * 0.05;
        n = normalize(vec3<f32>(wx, 1.0, wz));
        rough = 0.07;
    }

    let raw_ndotl = max(dot(n, l), 0.0);
    let shadow = sample_shadow_pcf(in.world_pos, raw_ndotl);

    var lit_color = albedo;
    if unlit < 0.5 {
        let wrapped = clamp((dot(n, l) + 0.22) / 1.22, 0.0, 1.0);
        let stepped = floor(wrapped * 5.5) / 5.5;
        let painter_diff = mix(wrapped, stepped, 0.18) * mix(0.30, 1.0, shadow);

        let hemi = 0.5 + 0.5 * n.y;
        let cool_shadow = u.ambient_color.rgb * vec3<f32>(0.80, 0.90, 1.18);
        let ambient = mix(cool_shadow * 0.65, u.ambient_color.rgb * 1.26, hemi);

        let ndoth = max(dot(n, h), 0.0);
        let ndotv = max(dot(n, v), 0.001);
        let f0 = mix(vec3<f32>(0.04), albedo, metal);
        let spec = ggx_spec(ndoth, ndotv, max(raw_ndotl, 0.001), rough, f0) * raw_ndotl * shadow;

        // Sky-reflected Fresnel (mirrors the true sky above water, glass, and aircraft!)
        let refl_dir = reflect(-v, n);
        let sky_sample = compute_sky_base(vec3<f32>(refl_dir.x, max(refl_dir.y, 0.02), refl_dir.z), l, u.env_params.y);
        let fresnel_k = pow(1.0 - ndotv, 3.4) * (1.0 - rough * 0.72) * mix(0.28, 0.92, select(metal, 0.85, pmode == 4));

        // Warm practical interior ceiling light inside the control tower cab!
        let cab_delta = u.cab_light_pos.xyz - in.world_pos;
        let cab_dist = length(cab_delta);
        let cab_atten = clamp(1.0 - cab_dist / max(u.cab_light_pos.w, 1.0), 0.0, 1.0);
        let cab_ndotl = max(dot(n, cab_delta / max(cab_dist, 0.01)), 0.0);
        let cab_light = vec3<f32>(1.0, 0.84, 0.62) * (cab_atten * cab_atten) * (0.35 + 0.65 * cab_ndotl) * 0.85;

        lit_color = albedo * (1.0 - metal * 0.35) * (ambient + u.sun_color.rgb * painter_diff + cab_light)
            + u.sun_color.rgb * spec
            + sky_sample * fresnel_k;
    }

    var final_col = lit_color + emissive;

    // Luminous directional aerial perspective matching the true sky horizon!
    let view_dir = normalize(in.world_pos - u.cam_pos.xyz);
    let aerial_col = mix(
        compute_sky_base(vec3<f32>(view_dir.x, max(view_dir.y, 0.02), view_dir.z), l, u.env_params.y),
        u.fog_color_density.rgb,
        clamp(u.fog_color_density.w * 650.0, 0.0, 0.90)
    );
    let fog_density = u.fog_color_density.w;
    let dist_fog = 1.0 - exp(-dist * fog_density);
    let total_fog = clamp(dist_fog, 0.0, 0.90);
    final_col = mix(final_col, aerial_col, total_fog);

    return vec4<f32>(aces_filmic(final_col), in.base_color_alpha.a);
}
