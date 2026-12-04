struct Uniforms {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    ambient_color: vec4<f32>,
    fog_color_density: vec4<f32>, // xyz = fog color, w = density
    env_params: vec4<f32>,        // x = time_s, y = night_factor, z = aurora_strength, w = wet_ground
};

@group(0) @binding(0)
var<uniform> u: Uniforms;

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

    // Horizon & Zenith colors
    let day_zenith = vec3<f32>(0.14, 0.42, 0.84);
    let day_horizon = vec3<f32>(0.64, 0.80, 0.95);
    let night_zenith = vec3<f32>(0.015, 0.025, 0.065);
    let night_horizon = vec3<f32>(0.05, 0.08, 0.16);

    let sun_dot = max(dot(dir, normalize(u.sun_dir.xyz)), 0.0);
    let sunset_glow = pow(1.0 - abs(up), 4.0) * pow(sun_dot, 3.0) * clamp(1.0 - abs(u.sun_dir.y) * 2.5, 0.0, 1.0);

    var sky = mix(
        mix(day_horizon, day_zenith, pow(max(up, 0.0), 0.55)),
        mix(night_horizon, night_zenith, pow(max(up, 0.0), 0.65)),
        night
    );

    sky += vec3<f32>(1.0, 0.45, 0.16) * sunset_glow * 0.75;
    // Weather overcast blend
    sky = mix(sky, u.fog_color_density.xyz, clamp(u.fog_color_density.w * 280.0, 0.0, 0.78));

    // Sun disc + corona
    if u.sun_dir.y > -0.15 {
        let sun_disc = smoothstep(0.9994, 0.99985, sun_dot);
        let sun_halo = pow(sun_dot, 48.0) * 0.45 * day;
        sky += u.sun_color.xyz * (sun_disc * 3.2 + sun_halo);
    }

    // Moon & stars at night
    if night > 0.25 && up > 0.02 {
        let moon_dir = normalize(vec3<f32>(-u.sun_dir.x, max(-u.sun_dir.y, 0.28), -u.sun_dir.z));
        let moon_dot = max(dot(dir, moon_dir), 0.0);
        let moon_disc = smoothstep(0.99955, 0.9998, moon_dot);
        sky += vec3<f32>(0.82, 0.88, 0.98) * moon_disc * night * 1.4;

        let star_uv = dir.xz / (up + 0.35) * 140.0;
        let star_val = hash21(floor(star_uv));
        if star_val > 0.994 {
            let twinkle = 0.6 + 0.4 * sin(u.env_params.x * 3.0 + star_val * 90.0);
            sky += vec3<f32>(0.9, 0.94, 1.0) * night * twinkle * smoothstep(0.02, 0.25, up);
        }
    }

    // Procedural Cloud Layer
    if up > 0.03 {
        let cloud_uv = dir.xz / (up + 0.18) * 1.6 + vec2<f32>(u.env_params.x * 0.012, u.env_params.x * 0.005);
        let c1 = noise2d(cloud_uv * 2.2);
        let c2 = noise2d(cloud_uv * 4.8);
        let cloud = smoothstep(0.54, 0.85, c1 * 0.65 + c2 * 0.35) * smoothstep(0.03, 0.24, up);
        let cloud_col = mix(vec3<f32>(0.94, 0.96, 0.99), vec3<f32>(0.15, 0.18, 0.26), night);
        sky = mix(sky, cloud_col, cloud * 0.55);
    }

    // Aurora Borealis at high latitudes (ESUP Pajala!)
    if u.env_params.z > 0.05 && up > 0.06 {
        let auv = dir.xz / (up + 0.22);
        let wave = sin(auv.x * 3.8 + u.env_params.x * 0.45 + noise2d(auv * 2.0) * 3.0);
        let ribbon = smoothstep(0.35, 0.95, wave) * smoothstep(0.06, 0.35, up) * (1.0 - smoothstep(0.45, 0.95, up));
        let aurora_col = mix(vec3<f32>(0.12, 0.95, 0.52), vec3<f32>(0.48, 0.22, 0.95), sin(auv.y * 2.5 + u.env_params.x * 0.2) * 0.5 + 0.5);
        sky += aurora_col * ribbon * u.env_params.z * 0.85;
    }

    return vec4<f32>(sky, 1.0);
}

// ============================= WORLD PASS =============================
struct VertexIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
};

struct InstanceIn {
    @location(2) model_0: vec4<f32>,
    @location(3) model_1: vec4<f32>,
    @location(4) model_2: vec4<f32>,
    @location(5) model_3: vec4<f32>,
    @location(6) base_color_alpha: vec4<f32>,
    @location(7) emissive_rgb_str: vec4<f32>,
    @location(8) material_params: vec4<f32>, // x=roughness, y=metallic, z=pattern_mode, w=unlit_flag
};

struct WorldOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) base_color_alpha: vec4<f32>,
    @location(3) emissive_rgb_str: vec4<f32>,
    @location(4) material_params: vec4<f32>,
};

@vertex
fn vs_world(v: VertexIn, inst: InstanceIn) -> WorldOut {
    let model = mat4x4<f32>(inst.model_0, inst.model_1, inst.model_2, inst.model_3);
    let wp = model * vec4<f32>(v.pos, 1.0);
    // Transform normal using upper 3x3 (approximate uniform/non-sheared scale)
    let nmat = mat3x3<f32>(inst.model_0.xyz, inst.model_1.xyz, inst.model_2.xyz);
    var out: WorldOut;
    out.world_pos = wp.xyz;
    out.world_normal = normalize(nmat * v.normal);
    out.clip_pos = u.view_proj * wp;
    out.base_color_alpha = inst.base_color_alpha;
    out.emissive_rgb_str = inst.emissive_rgb_str;
    out.material_params = inst.material_params;
    return out;
}

@fragment
fn fs_world(in: WorldOut) -> @location(0) vec4<f32> {
    let n = normalize(in.world_normal);
    let v_vec = u.cam_pos.xyz - in.world_pos;
    let dist = length(v_vec);
    let v = v_vec / max(dist, 0.001);
    let l = normalize(u.sun_dir.xyz);
    let h = normalize(l + v);

    var albedo = in.base_color_alpha.rgb;
    var emissive = in.emissive_rgb_str.rgb * in.emissive_rgb_str.a;
    var rough = clamp(in.material_params.x, 0.08, 1.0);
    let metal = in.material_params.y;
    let pmode = i32(in.material_params.z + 0.5);
    let unlit = in.material_params.w;

    // Procedural surface detail modes
    if pmode == 1 {
        // Asphalt / runway micro-grain & rain wetness
        let g = noise2d(in.world_pos.xz * 0.45);
        albedo *= (0.90 + g * 0.18);
        rough = mix(rough, 0.16, u.env_params.w * 0.85);
    } else if pmode == 2 {
        // Grass / terrain mottling
        let g1 = noise2d(in.world_pos.xz * 0.03);
        let g2 = noise2d(in.world_pos.xz * 0.18);
        albedo *= (0.82 + g1 * 0.24 + g2 * 0.12);
    } else if pmode == 3 {
        // Active Kowloon / Terminal building lit windows!
        let wx = floor((in.world_pos.x + in.world_pos.z) * 0.35);
        let wy = floor(in.world_pos.y * 0.32);
        let win_hash = hash21(vec2<f32>(wx, wy));
        let in_win = step(0.25, fract((in.world_pos.x + in.world_pos.z) * 0.35)) * step(0.28, fract(in.world_pos.y * 0.32));
        let night_boost = 0.25 + u.env_params.y * 1.15;
        let flicker = 0.85 + 0.15 * sin(u.env_params.x * 1.5 + win_hash * 30.0);
        if in_win > 0.5 && win_hash > 0.38 {
            let warm = mix(vec3<f32>(1.0, 0.82, 0.46), vec3<f32>(0.65, 0.90, 1.0), step(0.75, win_hash));
            emissive += warm * night_boost * flicker * 0.85;
        }
    } else if pmode == 4 {
        // Water specular ripples
        let r1 = sin(in.world_pos.x * 0.18 + u.env_params.x * 1.6) * cos(in.world_pos.z * 0.21 - u.env_params.x * 1.1);
        albedo += vec3<f32>(0.03, 0.05, 0.08) * r1;
        rough = 0.12;
    }

    var lit_color = albedo;
    if unlit < 0.5 {
        let ndotl = max(dot(n, l), 0.0);
        let hemi = 0.5 + 0.5 * n.y;
        let ambient = mix(u.ambient_color.rgb * 0.55, u.ambient_color.rgb * 1.15, hemi);
        let spec_pow = mix(96.0, 8.0, rough);
        let ndoth = max(dot(n, h), 0.0);
        let spec_strength = mix(0.22, 0.85, metal) * (1.0 - rough * 0.7);
        let spec = pow(ndoth, spec_pow) * spec_strength * ndotl;
        lit_color = albedo * (ambient + u.sun_color.rgb * ndotl) + u.sun_color.rgb * spec;
    }

    var final_col = lit_color + emissive;

    // Exponential distance atmospheric fog
    let fog_density = u.fog_color_density.w;
    let fog_factor = 1.0 - exp(-dist * fog_density);
    final_col = mix(final_col, u.fog_color_density.rgb, clamp(fog_factor, 0.0, 0.95));

    return vec4<f32>(final_col, in.base_color_alpha.a);
}
