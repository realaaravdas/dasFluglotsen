struct Uniforms {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    ambient_color: vec4<f32>,
    fog_color_density: vec4<f32>, // xyz = fog color, w = density
    env_params: vec4<f32>,        // x = time_s, y = night_factor, z = aurora_strength, w = wet_ground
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

// ---- Helpers ----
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
    let twilight = clamp(1.0 - abs(sun_dir.y) * 2.6, 0.0, 1.0);

    // Rich indie/AAA atmospheric sky gradient
    let day_zenith = vec3<f32>(0.10, 0.32, 0.72);
    let day_horizon = mix(vec3<f32>(0.60, 0.78, 0.94), vec3<f32>(0.98, 0.66, 0.42), twilight * 0.72);
    let night_zenith = vec3<f32>(0.012, 0.025, 0.068);
    let night_horizon = vec3<f32>(0.06, 0.11, 0.22);

    var sky = mix(
        mix(day_horizon, day_zenith, pow(max(up, 0.0), 0.50)),
        mix(night_horizon, night_zenith, pow(max(up, 0.0), 0.62)),
        night
    );

    let sunset_glow = pow(1.0 - abs(up), 3.4) * pow(sun_dot, 2.2) * twilight;
    sky += vec3<f32>(1.0, 0.44, 0.16) * sunset_glow * 1.05;

    // Weather overcast blend
    sky = mix(sky, u.fog_color_density.xyz, clamp(u.fog_color_density.w * 250.0, 0.0, 0.78));

    // Sun disc + warm atmospheric god-ray halo
    if sun_dir.y > -0.15 {
        let sun_disc = smoothstep(0.99935, 0.99985, sun_dot);
        let sun_halo = pow(sun_dot, 32.0) * 0.55 * day;
        let sun_bloom = pow(sun_dot, 6.0) * 0.16 * day;
        sky += u.sun_color.xyz * (sun_disc * 3.6 + sun_halo + sun_bloom);
    }

    // Moon & stars at night
    if night > 0.22 && up > 0.02 {
        let moon_dir = normalize(vec3<f32>(-sun_dir.x, max(-sun_dir.y, 0.28), -sun_dir.z));
        let moon_dot = max(dot(dir, moon_dir), 0.0);
        let moon_disc = smoothstep(0.9995, 0.9998, moon_dot);
        let moon_halo = pow(moon_dot, 64.0) * 0.28;
        sky += vec3<f32>(0.84, 0.90, 1.0) * (moon_disc * 1.55 + moon_halo) * night;

        let star_uv = dir.xz / (up + 0.35) * 165.0;
        let star_val = hash21(floor(star_uv));
        if star_val > 0.9935 {
            let twinkle = 0.55 + 0.45 * sin(u.env_params.x * 2.8 + star_val * 90.0);
            sky += vec3<f32>(0.90, 0.95, 1.0) * night * twinkle * smoothstep(0.02, 0.22, up);
        }
    }

    // Painterly Sculpted FBM Cloud Layer
    if up > 0.02 {
        let cloud_uv = dir.xz / (up + 0.18) * 1.45 + vec2<f32>(u.env_params.x * 0.010, u.env_params.x * 0.004);
        let base_c = fbm4(cloud_uv * 1.9);
        let shade_c = fbm4(cloud_uv * 1.9 + sun_dir.xz * 0.12);
        let cloud_mask = smoothstep(0.48, 0.80, base_c) * smoothstep(0.02, 0.22, up);
        let sun_edge = clamp((base_c - shade_c) * 3.4 + 0.52, 0.0, 1.0);
        let cloud_lit = mix(
            mix(vec3<f32>(0.98, 0.96, 0.94), vec3<f32>(1.0, 0.72, 0.45), twilight),
            vec3<f32>(0.22, 0.28, 0.40),
            night
        );
        let cloud_shadow = mix(vec3<f32>(0.46, 0.56, 0.70), vec3<f32>(0.08, 0.11, 0.19), night);
        let cloud_col = mix(cloud_shadow, cloud_lit, sun_edge * 0.78 + pow(sun_dot, 3.0) * 0.35);
        sky = mix(sky, cloud_col, cloud_mask * 0.75);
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

    let layer_idx = clamp(i32(in.tex_params.x + 0.5), 0, 7);
    let tiled_uv = in.uv * in.tex_params.yz;
    let tex_sample = textureSample(t_albedo, s_albedo, tiled_uv, layer_idx);
    let tex_blend = clamp(in.tex_params.w, 0.0, 1.0);

    // Tactile micro-bump perturbation from texture luminance derivatives!
    let luma = dot(tex_sample.rgb, vec3<f32>(0.299, 0.587, 0.114));
    let dx_luma = dpdx(luma);
    let dy_luma = dpdy(luma);
    let bump_str = tex_blend * (1.0 - smoothstep(120.0, 900.0, dist)) * 0.35;
    let n = normalize(base_n - vec3<f32>(dx_luma, 0.0, dy_luma) * bump_str * 12.0);

    var albedo = in.base_color_alpha.rgb * mix(vec3<f32>(1.0), tex_sample.rgb, tex_blend);
    var emissive = in.emissive_rgb_str.rgb * in.emissive_rgb_str.a;
    var rough = clamp(in.material_params.x, 0.08, 1.0);
    let metal = in.material_params.y;
    let pmode = i32(in.material_params.z + 0.5);
    let unlit = in.material_params.w;

    if layer_idx == 3 && tex_blend > 0.2 {
        let win_mask = tex_sample.a;
        let night_boost = 0.25 + u.env_params.y * 1.35;
        let flicker = 0.88 + 0.12 * sin(u.env_params.x * 1.4 + in.world_pos.x * 0.07);
        emissive += tex_sample.rgb * win_mask * night_boost * flicker * 0.85;
    }

    if layer_idx == 5 && tex_sample.a > 0.3 {
        rough = 0.12;
        emissive += vec3<f32>(1.0, 0.86, 0.58) * u.env_params.y * 0.35;
    }

    if pmode == 1 {
        let g = noise2d(in.world_pos.xz * 0.09);
        albedo *= (0.88 + g * 0.22);
        rough = mix(rough, 0.14, u.env_params.w * 0.85);
    } else if pmode == 2 {
        let g1 = fbm4(in.world_pos.xz * 0.008);
        albedo *= (0.80 + g1 * 0.38);
    } else if pmode == 4 {
        let r1 = sin(in.world_pos.x * 0.14 + u.env_params.x * 1.4) * cos(in.world_pos.z * 0.17 - u.env_params.x * 1.1);
        albedo += vec3<f32>(0.03, 0.05, 0.08) * r1;
        rough = 0.10;
    }

    let raw_ndotl = max(dot(n, l), 0.0);
    let shadow = sample_shadow_pcf(in.world_pos, raw_ndotl);

    var lit_color = albedo;
    if unlit < 0.5 {
        // Warm-key / cool-shadow painterly wrapped diffuse + AAA 3x3 PCF sun shadow
        let wrapped = clamp((dot(n, l) + 0.22) / 1.22, 0.0, 1.0);
        let stepped = floor(wrapped * 5.0) / 5.0;
        let painter_diff = mix(wrapped, stepped, 0.20) * mix(0.28, 1.0, shadow);

        let hemi = 0.5 + 0.5 * n.y;
        let cool_shadow = u.ambient_color.rgb * vec3<f32>(0.80, 0.90, 1.18);
        let ambient = mix(cool_shadow * 0.62, u.ambient_color.rgb * 1.24, hemi);

        // Cook-Torrance GGX Specular + Fresnel Sky Reflection
        let ndoth = max(dot(n, h), 0.0);
        let ndotv = max(dot(n, v), 0.001);
        let f0 = mix(vec3<f32>(0.04), albedo, metal);
        let spec = ggx_spec(ndoth, ndotv, max(raw_ndotl, 0.001), rough, f0) * raw_ndotl * shadow;

        let fresnel_sky = pow(1.0 - ndotv, 3.5) * (1.0 - rough * 0.65) * (0.28 + 0.45 * metal);
        let sky_refl = mix(u.fog_color_density.rgb, vec3<f32>(0.45, 0.68, 0.95), 1.0 - u.env_params.y) * fresnel_sky;

        lit_color = albedo * (1.0 - metal * 0.35) * (ambient + u.sun_color.rgb * painter_diff)
            + u.sun_color.rgb * spec
            + sky_refl;
    }

    var final_col = lit_color + emissive;

    // Height-based + Exponential distance atmospheric mist
    let fog_density = u.fog_color_density.w;
    let height_mist = exp(-max(in.world_pos.y, 0.0) * 0.008) * clamp(fog_density * 900.0, 0.05, 0.35);
    let dist_fog = 1.0 - exp(-dist * fog_density);
    let total_fog = clamp(dist_fog + height_mist * (1.0 - exp(-dist * 0.0005)), 0.0, 0.94);
    final_col = mix(final_col, u.fog_color_density.rgb, total_fog);

    return vec4<f32>(aces_filmic(final_col), in.base_color_alpha.a);
}
