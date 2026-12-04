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

fn compute_sky_base(dir: vec3<f32>, sun_dir: vec3<f32>, night: f32) -> vec3<f32> {
    let up = clamp(dir.y, -0.15, 1.0);
    let sun_dot = max(dot(dir, sun_dir), 0.0);
    let twilight = clamp(1.0 - abs(sun_dir.y) * 2.2, 0.0, 1.0);

    let day_zenith = vec3<f32>(0.045, 0.185, 0.56);
    let day_horizon = mix(vec3<f32>(0.48, 0.72, 0.96), vec3<f32>(1.18, 0.56, 0.28), twilight * 0.85);
    let night_zenith = vec3<f32>(0.008, 0.018, 0.052);
    let night_horizon = vec3<f32>(0.045, 0.088, 0.185);

    var sky = mix(
        mix(day_horizon, day_zenith, pow(max(up, 0.0), 0.45)),
        mix(night_horizon, night_zenith, pow(max(up, 0.0), 0.62)),
        night
    );

    let horizon_band = pow(1.0 - abs(up), 3.1);
    let mie_glow = pow(sun_dot, 3.2) * horizon_band * (0.45 + 1.35 * twilight) * (1.0 - night * 0.88);
    sky += vec3<f32>(1.15, 0.52, 0.18) * mie_glow;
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

    if sun_dir.y > -0.14 {
        let sun_disc = smoothstep(0.99945, 0.99990, sun_dot);
        let sun_halo = pow(sun_dot, 42.0) * 1.15 * day;
        let sun_bloom = pow(sun_dot, 5.0) * 0.36 * day;
        sky += u.sun_color.xyz * (sun_disc * 6.5 + sun_halo + sun_bloom);
    }

    if night > 0.45 && up > 0.02 {
        let star_vis = smoothstep(0.45, 0.85, night);
        let moon_dir = normalize(vec3<f32>(-sun_dir.x, max(-sun_dir.y, 0.28), -sun_dir.z));
        let moon_dot = max(dot(dir, moon_dir), 0.0);
        let moon_disc = smoothstep(0.9995, 0.9998, moon_dot);
        let moon_halo = pow(moon_dot, 72.0) * 0.36;
        sky += vec3<f32>(0.85, 0.91, 1.0) * (moon_disc * 2.6 + moon_halo) * star_vis;

        let star_uv = dir.xz / (up + 0.35) * 210.0;
        let star_val = hash21(floor(star_uv));
        if star_val > 0.9945 {
            let twinkle = 0.55 + 0.45 * sin(u.env_params.x * 2.6 + star_val * 95.0);
            sky += vec3<f32>(0.90, 0.95, 1.0) * star_vis * twinkle * smoothstep(0.03, 0.24, up) * 1.5;
        }
    }

    // Domain-Warped 6-Octave Cumulus with 3-Sample Directional Beer-Lambert Optical Depth & Silver Lining
    if up > 0.010 {
        let c_base_uv = dir.xz / (up + 0.15) * 1.38 + vec2<f32>(u.env_params.x * 0.008, u.env_params.x * 0.003);
        let warp = vec2<f32>(fbm4(c_base_uv * 0.7), fbm4(c_base_uv * 0.7 + vec2<f32>(5.2, 1.3))) * 0.24;
        let cloud_uv = c_base_uv + warp;
        let base_c = fbm6(cloud_uv * 1.85);
        let s1 = fbm4(cloud_uv * 1.85 + sun_dir.xz * 0.05);
        let s2 = fbm4(cloud_uv * 1.85 + sun_dir.xz * 0.13);
        let s3 = fbm4(cloud_uv * 1.85 + sun_dir.xz * 0.24);
        let opt_depth = max((s1 + s2 + s3) / 3.0 - 0.38, 0.0) * 2.6;
        let beer = exp(-opt_depth * 2.1);
        let powder = 1.0 - exp(-opt_depth * 3.8);
        let direct_trans = clamp(beer * (0.45 + 0.85 * powder), 0.12, 1.0);

        let cloud_mask = smoothstep(0.47, 0.78, base_c) * smoothstep(0.010, 0.20, up);
        let hg = (1.0 - 0.65 * 0.65) / (4.0 * 3.14159 * pow(max(1.0 + 0.65 * 0.65 - 2.0 * 0.65 * sun_dot, 0.04), 1.5));
        let silver_lining = clamp(hg * 0.62, 0.0, 2.4) * (1.0 - smoothstep(0.47, 0.80, base_c)) * day;
        let cloud_lit = mix(
            mix(vec3<f32>(1.45, 1.38, 1.28), vec3<f32>(2.15, 0.96, 0.42), twilight),
            vec3<f32>(0.18, 0.24, 0.36),
            night
        );
        let cloud_shadow = mix(vec3<f32>(0.24, 0.34, 0.52), vec3<f32>(0.05, 0.08, 0.15), night);
        let cloud_col = mix(cloud_shadow, cloud_lit, direct_trans)
            + u.sun_color.rgb * silver_lining * 0.45;
        sky = mix(sky, cloud_col, cloud_mask * 0.88);

        // High-altitude wispy ice cirrus deck
        let cirrus_uv = dir.xz / (up + 0.32) * 3.0 + vec2<f32>(u.env_params.x * 0.003, -u.env_params.x * 0.002);
        let cirrus_n = fbm4(cirrus_uv * vec2<f32>(0.8, 2.7));
        let cirrus_mask = smoothstep(0.55, 0.86, cirrus_n) * smoothstep(0.05, 0.30, up) * 0.38;
        let cirrus_col = mix(mix(vec3<f32>(1.05, 1.06, 1.12), vec3<f32>(1.55, 0.78, 0.45), twilight), vec3<f32>(0.12, 0.16, 0.26), night);
        sky = mix(sky, cirrus_col, cirrus_mask * (1.0 - cloud_mask * 0.78));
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
    let pbr_sample = textureSample(t_pbr, s_albedo, tiled_uv, layer_idx);
    let tex_blend = clamp(in.tex_params.w, 0.0, 1.0);

    // True tangent-space PBR normal perturbation via cotangent frame
    let n_map_xy = pbr_sample.xy * 2.0 - vec2<f32>(1.0, 1.0);
    let norm_str = tex_blend * (1.0 - smoothstep(180.0, 1400.0, dist)) * select(0.92, 0.0, layer_idx == 8);
    var n = perturb_normal(base_n, v_vec, tiled_uv, n_map_xy, norm_str);

    var albedo = in.base_color_alpha.rgb * mix(vec3<f32>(1.0), tex_sample.rgb, tex_blend);
    var emissive = in.emissive_rgb_str.rgb * in.emissive_rgb_str.a;
    var rough = mix(clamp(in.material_params.x, 0.04, 1.0), clamp(pbr_sample.b, 0.04, 0.98), tex_blend * 0.72);
    let ao = mix(1.0, clamp(pbr_sample.a, 0.25, 1.0), tex_blend * 0.85);
    var metal = in.material_params.y;
    let pmode = i32(in.material_params.z + 0.5);
    let unlit = in.material_params.w;

    // Layer 3 active windows (mirrored architectural glass by day, warm/cool illuminated offices at dusk/night)
    if layer_idx == 3 && tex_blend > 0.2 {
        let win_mask = tex_sample.a;
        rough = mix(0.38, 0.045, win_mask);
        metal = mix(metal, 0.32, win_mask);
        let night_boost = smoothstep(0.28, 0.82, u.env_params.y) * 2.8;
        let flicker = 0.92 + 0.08 * sin(u.env_params.x * 1.4 + in.world_pos.x * 0.07);
        emissive += tex_sample.rgb * win_mask * (night_boost * flicker + 0.06);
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

    // World-space macro detail + analytical procedural terrain normals (pmode == 2)
    if pmode == 1 {
        let g = fbm4(in.world_pos.xz * 0.045);
        let micro_asph = noise2d(in.world_pos.xz * 0.85);
        albedo *= (0.84 + g * 0.26 + micro_asph * 0.08);
        rough = mix(rough, 0.07, u.env_params.w * 0.88);
    } else if pmode == 2 {
        let eps = 8.0;
        let p = in.world_pos.xz;
        let h0 = fbm4(p * 0.0045) + noise2d(p * 0.028) * 0.22;
        let hx = fbm4((p + vec2<f32>(eps, 0.0)) * 0.0045) + noise2d((p + vec2<f32>(eps, 0.0)) * 0.028) * 0.22;
        let hz = fbm4((p + vec2<f32>(0.0, eps)) * 0.0045) + noise2d((p + vec2<f32>(0.0, eps)) * 0.028) * 0.22;
        let dhx = (hx - h0) * 1.45;
        let dhz = (hz - h0) * 1.45;
        n = normalize(vec3<f32>(n.x - dhx, max(n.y, 0.35), n.z - dhz));
        let slope_rock = clamp(1.0 - n.y, 0.0, 1.0);
        let elev_band = smoothstep(8.0, 110.0, in.world_pos.y);
        let meadow_col = albedo * (0.72 + h0 * 0.45);
        let ridge_gold = meadow_col * vec3<f32>(1.18, 1.02, 0.78);
        let granite = vec3<f32>(0.36, 0.35, 0.33);
        albedo = mix(meadow_col, ridge_gold, elev_band * 0.65);
        albedo = mix(albedo, granite, smoothstep(0.16, 0.46, slope_rock));
    } else if pmode == 4 {
        // 5-octave directional Gerstner-inspired ocean swell + capillary shimmer
        let t = u.env_params.x;
        let p = in.world_pos.xz;
        let wx = sin(p.x * 0.09 + p.y * 0.03 + t * 1.4) * 0.055
            + cos(p.y * 0.17 - p.x * 0.06 - t * 1.9) * 0.045
            + sin(p.x * 0.42 + t * 2.7) * 0.024
            + cos((p.x + p.y) * 0.85 - t * 3.4) * 0.014;
        let wz = cos(p.y * 0.11 - p.x * 0.04 + t * 1.2) * 0.055
            + sin((p.x + p.y) * 0.08 - t * 1.7) * 0.045
            + cos(p.y * 0.46 + t * 2.5) * 0.024
            + sin((p.x - p.y) * 0.88 + t * 3.1) * 0.014;
        n = normalize(vec3<f32>(wx, 1.0, wz));
        albedo = vec3<f32>(0.018, 0.085, 0.145);
        rough = 0.035;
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

    var lit_color = albedo;
    if unlit < 0.5 {
        // Energy-conserving Cook-Torrance PBR + Dual-Lobe Clearcoat + Horizon-Mapped Sky/Earth IBL
        let direct_diff = raw_ndotl * mix(0.14, 1.0, shadow);

        let hemi = 0.5 + 0.5 * n.y;
        let sky_hemi = u.ambient_color.rgb * vec3<f32>(0.88, 1.02, 1.28);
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
        let spec = (base_spec + cc_spec) * raw_ndotl * mix(0.12, 1.0, shadow);

        // Horizon-mapped IBL: bright atmospheric sky above horizon, rich terrain/apron bounce below
        let refl_dir = reflect(-v, n);
        let sky_refl = compute_sky_base(refl_dir, l, u.env_params.y);
        let earth_refl = mix(vec3<f32>(0.045, 0.06, 0.075), vec3<f32>(0.015, 0.025, 0.04), u.env_params.y);
        let env_refl = mix(earth_refl, sky_refl, smoothstep(-0.16, 0.08, refl_dir.y));
        let sun_refl_pow = mix(220.0, 14.0, rough);
        let sun_refl = u.sun_color.rgb * pow(max(dot(refl_dir, l), 0.0), sun_refl_pow) * mix(1.25, 0.05, rough);
        let env_vis = pow(1.0 - rough, 1.75) * mix(0.38, 1.0, shadow * 0.5 + 0.5);
        let ibl_spec = (env_refl + sun_refl) * fresnel * env_vis * total_ao * (0.64 + metal * 0.78);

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

    // Height-Exponential Atmospheric Rayleigh/Mie Scattering (layered valley/hill depth)
    let night = u.env_params.y;
    let sun_dot = max(dot(-v, l), 0.0);
    let twilight = clamp(1.0 - abs(l.y) * 2.2, 0.0, 1.0);
    let clear_haze = mix(
        mix(vec3<f32>(0.42, 0.64, 0.88), vec3<f32>(0.98, 0.58, 0.34), pow(sun_dot, 3.0) * twilight),
        vec3<f32>(0.04, 0.07, 0.14),
        night
    );
    let fog_tint = mix(clear_haze, u.fog_color_density.rgb, clamp(u.fog_color_density.w * 1200.0, 0.0, 1.0));
    let height_atten = exp(-max(in.world_pos.y, 0.0) * 0.0020);
    let fog_factor = (1.0 - exp(-dist * u.fog_color_density.w)) * mix(0.45, 1.0, height_atten);
    let aerial = smoothstep(950.0, 12500.0, dist) * 0.28 * mix(0.5, 1.0, height_atten);
    var total_fog = clamp(fog_factor + aerial * (1.0 - fog_factor), 0.0, 0.90);
    if dist < 28.0 && in.base_color_alpha.a < 0.5 {
        total_fog = 0.0;
    }

    let out_rgb = mix(lit_color, fog_tint, total_fog);
    // Linear HDR radiance (bloomed + ACES tone-mapped in post.wgsl)
    return vec4<f32>(max(out_rgb, vec3<f32>(0.0)), in.base_color_alpha.a);
}
