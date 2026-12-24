// Post-processing for dasFluglotsen: linear depth, screen-space AO + bounce GI, contact shadows, SSR on wet ground,
// auto-exposure with eye adaptation, multi-mip HDR bloom, depth of field, camera motion blur, volumetric light shafts,
// sun glare / lens flare, AgX tonemap with time-of-day grading, CAS sharpening, film grain.
//
// All passes share one bind group layout. Slot use per pass:
//   t0 = main input, t1 = secondary (bloom chain / previous exposure), t_depth = raw MSAA depth,
//   t_dlin = linear view depth (R32F, metres, load-only), t6 = AO/GI, t7 = exposure state (1x1: exposure, focus, sun visibility, avg luminance)

struct PostOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@group(0) @binding(0) var t0: texture_2d<f32>;
@group(0) @binding(1) var t1: texture_2d<f32>;
@group(0) @binding(2) var s_linear: sampler;

struct PostParams {
    prev_vp: mat4x4<f32>,
    cam_pos: vec4<f32>,      // xyz, w = near
    cam_right: vec4<f32>,    // xyz, w = far
    cam_up: vec4<f32>,       // xyz, w = proj[0][0]
    cam_fwd: vec4<f32>,      // xyz, w = proj[1][1]
    sun_dir: vec4<f32>,      // xyz, w = quality (1 desktop, 0.5 web)
    sun_color: vec4<f32>,    // rgb
    sun: vec4<f32>,          // xy = sun screen uv, z = visibility, w = aspect
    misc: vec4<f32>,         // x = time, y = night, z = manual exposure, w = overcast
    misc2: vec4<f32>,        // x = dt, y = auto-exposure key, z = exposure min, w = exposure max
    misc3: vec4<f32>,        // x = wet, y = fog density, z = dof strength, w = motion blur strength
    grade: vec4<f32>,        // x = saturation, y = contrast, z = EV bias, w = AO/GI strength
    wb: vec4<f32>,           // rgb white balance, w = vignette
    shadow_tint: vec4<f32>,  // rgb, w = amount
    high_tint: vec4<f32>,    // rgb, w = amount
    screen: vec4<f32>,       // w, h, 1/w, 1/h
    cctv: vec4<f32>,         // x = security-camera filter on, y = signal (0 = static), z = camera seed, w = indoor (1) / outdoor (0)
    cctv2: vec4<f32>,        // x = glitch rate scale, y = rain on lens, z = concourse polish, w = render scale (0 = 1)
};
@group(0) @binding(3) var<uniform> pp: PostParams;
@group(0) @binding(4) var t_depth: texture_depth_2d;
@group(0) @binding(5) var t_dlin: texture_2d<f32>;
@group(0) @binding(6) var t6: texture_2d<f32>;
@group(0) @binding(7) var t7: texture_2d<f32>;

const DEPTH_SAMPLES: i32 = 1;
const PI: f32 = 3.14159265;
// debug/feature switches (DFL_POST_OFF bitmask): 1 = SSR, 2 = AO+GI, 4 = contact shadows, 8 = DoF+motion blur, 16 = shafts+glare
fn off(bit: u32) -> bool { return (u32(pp.sun_color.w + 0.5) & bit) != 0u; }
const TAU: f32 = 6.28318530;
const LUMA: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);

@vertex
fn vs_post(@builtin(vertex_index) vid: u32) -> PostOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let p = pos[vid];
    var out: PostOut;
    out.clip_pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

// ---------------------------------------------------------------------------------------------------------------
// helpers
// ---------------------------------------------------------------------------------------------------------------
fn cam_far() -> f32 { return pp.cam_right.w; }
fn cam_near() -> f32 { return pp.cam_pos.w; }

fn ign(p: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2<f32>(0.06711056, 0.00583715))));
}

fn hash12(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn dl(p: vec2<i32>) -> f32 {
    let d = vec2<i32>(textureDimensions(t_dlin));
    return textureLoad(t_dlin, clamp(p, vec2<i32>(0), d - vec2<i32>(1)), 0).r;
}

fn dl_uv(uv: vec2<f32>) -> f32 {
    let d = vec2<f32>(textureDimensions(t_dlin));
    return dl(vec2<i32>(uv * d));
}

fn is_sky_z(z: f32) -> bool { return z > cam_far() * 0.98; }

// view-space ray -> world position (precise: uses linear depth and the camera basis, no inverse matrix)
fn world_from(uv: vec2<f32>, z: f32) -> vec3<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    return pp.cam_pos.xyz
        + pp.cam_right.xyz * (ndc.x * z / pp.cam_up.w)
        + pp.cam_up.xyz * (ndc.y * z / pp.cam_fwd.w)
        + pp.cam_fwd.xyz * z;
}

// world position -> (uv.xy, view depth)
fn project(p: vec3<f32>) -> vec3<f32> {
    let rel = p - pp.cam_pos.xyz;
    let z = max(dot(rel, pp.cam_fwd.xyz), 1e-3);
    let x = dot(rel, pp.cam_right.xyz) / z * pp.cam_up.w;
    let y = dot(rel, pp.cam_up.xyz) / z * pp.cam_fwd.w;
    return vec3<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5, z);
}

fn view_dir_at(uv: vec2<f32>) -> vec3<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    return normalize(
        pp.cam_right.xyz * (ndc.x / pp.cam_up.w) + pp.cam_up.xyz * (ndc.y / pp.cam_fwd.w) + pp.cam_fwd.xyz
    );
}

// Geometric normal from the depth buffer (picks the smaller finite difference per axis to survive silhouettes).
fn normal_at(uv: vec2<f32>, zc: f32, step_px: f32) -> vec3<f32> {
    let e = pp.screen.zw * step_px;
    let zl = dl_uv(uv - vec2<f32>(e.x, 0.0));
    let zr = dl_uv(uv + vec2<f32>(e.x, 0.0));
    let zu = dl_uv(uv - vec2<f32>(0.0, e.y));
    let zd = dl_uv(uv + vec2<f32>(0.0, e.y));
    let pc = world_from(uv, zc);
    var dx: vec3<f32>;
    if abs(zl - zc) < abs(zr - zc) {
        dx = pc - world_from(uv - vec2<f32>(e.x, 0.0), zl);
    } else {
        dx = world_from(uv + vec2<f32>(e.x, 0.0), zr) - pc;
    }
    var dy: vec3<f32>;
    if abs(zu - zc) < abs(zd - zc) {
        dy = pc - world_from(uv - vec2<f32>(0.0, e.y), zu);
    } else {
        dy = world_from(uv + vec2<f32>(0.0, e.y), zd) - pc;
    }
    var n = normalize(cross(dx, dy));
    if dot(n, pp.cam_pos.xyz - pc) < 0.0 {
        n = -n;
    }
    return n;
}

// ---------------------------------------------------------------------------------------------------------------
// pass: linear depth (resolves MSAA depth by taking the nearest sample)
// ---------------------------------------------------------------------------------------------------------------
@fragment
fn fs_depth_lin(in: PostOut) -> @location(0) vec4<f32> {
    let p = vec2<i32>(in.clip_pos.xy);
    // reversed Z (1 = near plane, 0 = far / sky): the nearest sample is the largest
    var d = 0.0;
    for (var s = 0; s < DEPTH_SAMPLES; s = s + 1) {
        d = max(d, textureLoad(t_depth, p, s));
    }
    let n = cam_near();
    let f = cam_far();
    let z = n * f / max(n + d * (f - n), 1e-4);
    return vec4<f32>(min(z, f), 0.0, 0.0, 1.0);
}

// ---------------------------------------------------------------------------------------------------------------
// pass: SSAO (alchemy-style horizon-ish hemisphere) + one-bounce screen-space GI, half resolution
// ---------------------------------------------------------------------------------------------------------------
fn bayer4(p: vec2<i32>) -> f32 {
    let x = p.x & 3;
    let y = p.y & 3;
    let m = array<f32, 16>(0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0);
    return (m[y * 4 + x] + 0.5) / 16.0;
}

@fragment
fn fs_ssao(in: PostOut) -> @location(0) vec4<f32> {
    let p = vec2<i32>(in.clip_pos.xy);
    let uv = in.uv;
    let zc = dl_uv(uv);
    if is_sky_z(zc) || zc < 0.3 {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let pc = world_from(uv, zc);
    let n = normal_at(uv, zc, 2.0);
    let aspect = pp.sun.w;
    let rot = bayer4(p) * TAU;
    let hdr_dims = vec2<f32>(textureDimensions(t0));

    // ---- ambient occlusion (R = 1.6 m) ----
    let ao_r = 1.6;
    let ruv_y = clamp(ao_r * pp.cam_fwd.w / zc * 0.5, 3.0 * pp.screen.w, 110.0 * pp.screen.w);
    var occ = 0.0;
    let n_ao = 12;
    for (var i = 0; i < n_ao; i = i + 1) {
        let t = (f32(i) + 0.5) / f32(n_ao);
        let a = rot + f32(i) * 2.399963;
        let r = ruv_y * (0.08 + 0.92 * t);
        let suv = uv + vec2<f32>(cos(a) / aspect, sin(a)) * r;
        if suv.x < 0.0 || suv.x > 1.0 || suv.y < 0.0 || suv.y > 1.0 { continue; }
        let zq = dl_uv(suv);
        if is_sky_z(zq) { continue; }
        let q = world_from(suv, zq);
        let v = q - pc;
        let len = max(length(v), 1e-3);
        let fall = 1.0 - clamp(len / ao_r, 0.0, 1.0);
        occ += max(dot(n, v) / len - 0.2, 0.0) * fall * fall * 2.0;
    }
    var ao = clamp(1.0 - occ * 1.5 / f32(n_ao), 0.0, 1.0);
    // ---- contact occlusion (R = 0.3 m): grounds small objects, cable runs, keys, tile edges, seams ----
    if zc < 60.0 {
        let ao_r2 = 0.30;
        let ruv2 = clamp(ao_r2 * pp.cam_fwd.w / zc * 0.5, 2.0 * pp.screen.w, 70.0 * pp.screen.w);
        var occ2 = 0.0;
        let n2 = 10;
        for (var i = 0; i < n2; i = i + 1) {
            let t = (f32(i) + 0.5) / f32(n2);
            let a = rot * 1.3 + f32(i) * 2.399963;
            let r = ruv2 * (0.10 + 0.90 * t);
            let suv = uv + vec2<f32>(cos(a) / aspect, sin(a)) * r;
            if suv.x < 0.0 || suv.x > 1.0 || suv.y < 0.0 || suv.y > 1.0 { continue; }
            let zq = dl_uv(suv);
            if is_sky_z(zq) { continue; }
            let q = world_from(suv, zq);
            let v = q - pc;
            let len = max(length(v), 1e-3);
            let fall = 1.0 - clamp(len / ao_r2, 0.0, 1.0);
            occ2 += max(dot(n, v) / len - 0.12, 0.0) * fall * fall * 2.2;
        }
        let ao2 = clamp(1.0 - occ2 * 1.7 / f32(n2), 0.0, 1.0);
        ao = ao * mix(1.0, ao2, 1.0 - smoothstep(25.0, 60.0, zc));
    }

    // ---- one-bounce diffuse GI (R = 5 m): gather lit radiance from nearby screen surfaces ----
    var gi = vec3<f32>(0.0);
    if pp.sun_dir.w > 0.75 {
        let gi_r = 5.0;
        let guv_y = clamp(gi_r * pp.cam_fwd.w / zc * 0.5, 6.0 * pp.screen.w, 180.0 * pp.screen.w);
        let n_gi = 8;
        for (var i = 0; i < n_gi; i = i + 1) {
            let t = (f32(i) + 0.5) / f32(n_gi);
            let a = rot * 1.7 + f32(i) * 2.399963;
            let r = guv_y * (0.15 + 0.85 * t);
            let suv = uv + vec2<f32>(cos(a) / aspect, sin(a)) * r;
            if suv.x < 0.0 || suv.x > 1.0 || suv.y < 0.0 || suv.y > 1.0 { continue; }
            let zq = dl_uv(suv);
            if is_sky_z(zq) { continue; }
            let q = world_from(suv, zq);
            let v = q - pc;
            let len = max(length(v), 1e-3);
            let cosr = max(dot(n, v) / len, 0.0);
            var c = textureSampleLevel(t0, s_linear, suv, 0.0).rgb;
            let l = dot(c, LUMA);
            c = c * min(1.0, 6.0 / max(l, 1e-3));
            let w = cosr / (1.0 + (len * len) / 6.0);
            gi += c * w;
        }
        gi = gi / f32(n_gi);
    }
    return vec4<f32>(gi, ao);
}

// 4x4 depth-aware blur (matches the 4x4 Bayer rotation pattern so noise cancels exactly)
@fragment
fn fs_ssao_blur(in: PostOut) -> @location(0) vec4<f32> {
    let p = vec2<i32>(in.clip_pos.xy);
    let dims = vec2<i32>(textureDimensions(t0));
    let zc = dl_uv(in.uv);
    var acc = vec4<f32>(0.0);
    var wsum = 0.0;
    for (var y = -2; y < 2; y = y + 1) {
        for (var x = -2; x < 2; x = x + 1) {
            let q = clamp(p + vec2<i32>(x, y), vec2<i32>(0), dims - vec2<i32>(1));
            let zq = dl_uv((vec2<f32>(q) + 0.5) / vec2<f32>(dims));
            let w = exp(-abs(zq - zc) / max(zc, 0.5) * 60.0);
            acc += textureLoad(t0, q, 0) * w;
            wsum += w;
        }
    }
    return acc / max(wsum, 1e-4);
}

// ---------------------------------------------------------------------------------------------------------------
// passes: bloom (CoD-style 13 tap downsample chain with Karis-weighted first level, 9 tap tent upsample)
// ---------------------------------------------------------------------------------------------------------------
fn down13(uv: vec2<f32>, px: vec2<f32>, karis: bool, scale: f32) -> vec3<f32> {
    let a = textureSampleLevel(t0, s_linear, uv + px * vec2<f32>(-2.0, -2.0), 0.0).rgb * scale;
    let b = textureSampleLevel(t0, s_linear, uv + px * vec2<f32>( 0.0, -2.0), 0.0).rgb * scale;
    let c = textureSampleLevel(t0, s_linear, uv + px * vec2<f32>( 2.0, -2.0), 0.0).rgb * scale;
    let d = textureSampleLevel(t0, s_linear, uv + px * vec2<f32>(-1.0, -1.0), 0.0).rgb * scale;
    let e = textureSampleLevel(t0, s_linear, uv + px * vec2<f32>( 1.0, -1.0), 0.0).rgb * scale;
    let f = textureSampleLevel(t0, s_linear, uv + px * vec2<f32>(-2.0,  0.0), 0.0).rgb * scale;
    let g = textureSampleLevel(t0, s_linear, uv, 0.0).rgb * scale;
    let h = textureSampleLevel(t0, s_linear, uv + px * vec2<f32>( 2.0,  0.0), 0.0).rgb * scale;
    let i = textureSampleLevel(t0, s_linear, uv + px * vec2<f32>(-1.0,  1.0), 0.0).rgb * scale;
    let j = textureSampleLevel(t0, s_linear, uv + px * vec2<f32>( 1.0,  1.0), 0.0).rgb * scale;
    let k = textureSampleLevel(t0, s_linear, uv + px * vec2<f32>(-2.0,  2.0), 0.0).rgb * scale;
    let l = textureSampleLevel(t0, s_linear, uv + px * vec2<f32>( 0.0,  2.0), 0.0).rgb * scale;
    let m = textureSampleLevel(t0, s_linear, uv + px * vec2<f32>( 2.0,  2.0), 0.0).rgb * scale;
    if karis {
        let g0 = (a + b + f + g) * 0.25;
        let g1 = (b + c + g + h) * 0.25;
        let g2 = (f + g + k + l) * 0.25;
        let g3 = (g + h + l + m) * 0.25;
        let g4 = (d + e + i + j) * 0.25;
        let w0 = 0.125 / (1.0 + dot(g0, LUMA));
        let w1 = 0.125 / (1.0 + dot(g1, LUMA));
        let w2 = 0.125 / (1.0 + dot(g2, LUMA));
        let w3 = 0.125 / (1.0 + dot(g3, LUMA));
        let w4 = 0.5 / (1.0 + dot(g4, LUMA));
        return (g0 * w0 + g1 * w1 + g2 * w2 + g3 * w3 + g4 * w4) / (w0 + w1 + w2 + w3 + w4);
    }
    return (d + e + i + j) * 0.125 + (a + b + f + g) * 0.03125 + (b + c + g + h) * 0.03125
        + (f + g + k + l) * 0.03125 + (g + h + l + m) * 0.03125;
}

// first level: exposure applied, soft-knee bright pass (so night lamps, sun glints and specular highlights bloom;
// ordinary scene content only gets a faint veil) with Karis average against fireflies
@fragment
fn fs_bloom_down0(in: PostOut) -> @location(0) vec4<f32> {
    let px = 1.0 / vec2<f32>(textureDimensions(t0));
    let ex = textureLoad(t7, vec2<i32>(0, 0), 0).r * exp2(pp.grade.z);
    var c = down13(in.uv, px, true, ex);
    let lum = max(c.r, max(c.g, c.b));
    let knee = 0.55;
    let thr = 0.85;
    let rq = clamp(lum - thr + knee, 0.0, 2.0 * knee);
    let soft = (rq * rq) / (4.0 * knee + 1e-4);
    let w = max(soft, lum - thr) / max(lum, 1e-4);
    c = c * w + c * 0.006;
    return vec4<f32>(min(c, vec3<f32>(9.0)), 1.0);
}

@fragment
fn fs_bloom_down(in: PostOut) -> @location(0) vec4<f32> {
    let px = 1.0 / vec2<f32>(textureDimensions(t0));
    return vec4<f32>(down13(in.uv, px, false, 1.0), 1.0);
}

// additive (blend constant = level weight) 9-tap tent upsample
@fragment
fn fs_bloom_up(in: PostOut) -> @location(0) vec4<f32> {
    let px = 1.0 / vec2<f32>(textureDimensions(t0));
    let uv = in.uv;
    var c = textureSampleLevel(t0, s_linear, uv, 0.0).rgb * 4.0;
    c += textureSampleLevel(t0, s_linear, uv + px * vec2<f32>(-1.0, 0.0), 0.0).rgb * 2.0;
    c += textureSampleLevel(t0, s_linear, uv + px * vec2<f32>( 1.0, 0.0), 0.0).rgb * 2.0;
    c += textureSampleLevel(t0, s_linear, uv + px * vec2<f32>(0.0, -1.0), 0.0).rgb * 2.0;
    c += textureSampleLevel(t0, s_linear, uv + px * vec2<f32>(0.0,  1.0), 0.0).rgb * 2.0;
    c += textureSampleLevel(t0, s_linear, uv + px * vec2<f32>(-1.0, -1.0), 0.0).rgb;
    c += textureSampleLevel(t0, s_linear, uv + px * vec2<f32>( 1.0, -1.0), 0.0).rgb;
    c += textureSampleLevel(t0, s_linear, uv + px * vec2<f32>(-1.0,  1.0), 0.0).rgb;
    c += textureSampleLevel(t0, s_linear, uv + px * vec2<f32>( 1.0,  1.0), 0.0).rgb;
    return vec4<f32>(c * (1.0 / 16.0), 1.0);
}

// ---------------------------------------------------------------------------------------------------------------
// passes: auto exposure. Log-average luminance (centre weighted) -> 64x64 -> 8x8 -> 1x1 with smooth adaptation.
// State texel: r = exposure, g = focus distance, b = sun visibility (sky fraction around sun), a = avg luminance
// ---------------------------------------------------------------------------------------------------------------
@fragment
fn fs_lum0(in: PostOut) -> @location(0) vec4<f32> {
    let cell = floor(in.clip_pos.xy);
    var s = 0.0;
    for (var j = 0; j < 4; j = j + 1) {
        for (var i = 0; i < 4; i = i + 1) {
            let uv = (cell + (vec2<f32>(f32(i), f32(j)) + 0.5) * 0.25) / 64.0;
            let c = textureSampleLevel(t0, s_linear, uv, 0.0).rgb;
            let l = clamp(dot(c, LUMA), 1e-3, 48.0);
            s += log2(l);
        }
    }
    let uvc = (cell + 0.5) / 64.0 - vec2<f32>(0.5, 0.5);
    let r2 = dot(uvc, uvc);
    // centre-weighted metering, with the lower (ground) half slightly favoured over the pure sky
    let w = (0.45 + 1.6 * exp(-r2 * 7.0)) * (0.8 + 0.4 * smoothstep(0.3, 0.8, (cell.y + 0.5) / 64.0));
    return vec4<f32>(s * (1.0 / 16.0) * w, w, 0.0, 1.0);
}

@fragment
fn fs_lum1(in: PostOut) -> @location(0) vec4<f32> {
    let base = vec2<i32>(floor(in.clip_pos.xy)) * 8;
    var s = vec2<f32>(0.0);
    for (var y = 0; y < 8; y = y + 1) {
        for (var x = 0; x < 8; x = x + 1) {
            s += textureLoad(t0, base + vec2<i32>(x, y), 0).rg;
        }
    }
    return vec4<f32>(s, 0.0, 1.0);
}

@fragment
fn fs_adapt(in: PostOut) -> @location(0) vec4<f32> {
    var s = vec2<f32>(0.0);
    for (var y = 0; y < 8; y = y + 1) {
        for (var x = 0; x < 8; x = x + 1) {
            s += textureLoad(t0, vec2<i32>(x, y), 0).rg;
        }
    }
    let avg_log = s.x / max(s.y, 1e-4);
    let avg = exp2(avg_log);
    // damped metering: pulls toward the scene-lit target without flattening the look the lighting was tuned for
    let raw_t = pp.misc2.y / max(avg, 1e-4);
    var target_e = clamp(pp.misc.z * pow(raw_t / pp.misc.z, 0.65), pp.misc2.z, pp.misc2.w);

    // focus distance: centre of the frame
    let dims = vec2<f32>(textureDimensions(t_dlin));
    var fsum = 0.0;
    for (var j = -1; j <= 1; j = j + 1) {
        for (var i = -1; i <= 1; i = i + 1) {
            let z = dl_uv(vec2<f32>(0.5, 0.5) + vec2<f32>(f32(i), f32(j)) * 0.012);
            fsum += 1.0 / min(z, 400.0);
        }
    }
    let focus_t = 9.0 / max(fsum, 1e-4);

    // sun visibility: fraction of sky samples in a small disc around the sun
    var vis = 0.0;
    var cnt = 0.0;
    let sun_uv = pp.sun.xy;
    for (var j = 0; j < 8; j = j + 1) {
        for (var i = 0; i < 8; i = i + 1) {
            let o = (vec2<f32>(f32(i), f32(j)) - 3.5) * vec2<f32>(0.0045 / pp.sun.w, 0.0045);
            let suv = sun_uv + o;
            cnt += 1.0;
            if suv.x < 0.0 || suv.x > 1.0 || suv.y < 0.0 || suv.y > 1.0 {
                vis += 1.0;
            } else if is_sky_z(dl_uv(suv)) {
                vis += 1.0;
            }
        }
    }
    let vis_t = vis / cnt;

    let prev = textureLoad(t1, vec2<i32>(0, 0), 0);
    let dt = clamp(pp.misc2.x, 0.0, 0.25);
    var e = target_e;
    var f = focus_t;
    var v = vis_t;
    if prev.r > 0.0 {
        // adapting to a darker scene (exposure rising) is slower than to a brighter one
        let rate = select(2.4, 0.9, target_e > prev.r);
        e = exp2(mix(log2(prev.r), log2(target_e), 1.0 - exp(-dt * rate)));
        f = exp2(mix(log2(max(prev.g, 0.3)), log2(max(focus_t, 0.3)), 1.0 - exp(-dt * 3.0)));
        v = mix(prev.b, vis_t, 1.0 - exp(-dt * 9.0));
    }
    return vec4<f32>(e, f, v, avg);
}

// ---------------------------------------------------------------------------------------------------------------
// composite: gather (DoF / motion blur / micro CA) -> AO, bounce GI, contact shadows -> SSR -> exposure -> bloom,
// light shafts, glare -> vignette -> white balance -> AgX -> grade
// ---------------------------------------------------------------------------------------------------------------
fn agx_filmic(x: vec3<f32>) -> vec3<f32> {
    let inset = mat3x3<f32>(
        vec3<f32>(0.842479, 0.042328, 0.042375),
        vec3<f32>(0.078434, 0.878469, 0.078434),
        vec3<f32>(0.079224, 0.079166, 0.879143)
    );
    let v = log2(max(inset * x, vec3<f32>(1e-5)));
    let x_norm = clamp((v + 12.47393) / 16.5, vec3<f32>(0.0), vec3<f32>(1.0));
    let x2 = x_norm * x_norm;
    let x4 = x2 * x2;
    let mapped = 15.5 * x4 * x2 * x_norm - 40.14 * x4 * x2 + 31.96 * x4 * x_norm - 6.868 * x4 + 0.4298 * x2 * x_norm + 0.1191 * x2 - 0.00232 * x_norm;
    let outset = mat3x3<f32>(
        vec3<f32>(1.196879, -0.052897, -0.052972),
        vec3<f32>(-0.098021, 1.151903, -0.098043),
        vec3<f32>(-0.099030, -0.098961, 1.151074)
    );
    return clamp(outset * mapped, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn tex_hdr(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(t0, s_linear, uv, 0.0).rgb;
}

// bilateral upsample of the half-res AO/GI buffer
fn ao_gi_at(uv: vec2<f32>, zc: f32) -> vec4<f32> {
    let hd = vec2<f32>(textureDimensions(t6));
    let f = uv * hd - 0.5;
    let base = floor(f);
    let fr = f - base;
    var acc = vec4<f32>(0.0);
    var wsum = 0.0;
    for (var j = 0; j < 2; j = j + 1) {
        for (var i = 0; i < 2; i = i + 1) {
            let q = vec2<i32>(base) + vec2<i32>(i, j);
            let qc = clamp(q, vec2<i32>(0), vec2<i32>(hd) - vec2<i32>(1));
            let zq = dl_uv((vec2<f32>(qc) + 0.5) / hd);
            let bw = select(1.0 - fr.x, fr.x, i == 1) * select(1.0 - fr.y, fr.y, j == 1);
            let w = bw * exp(-abs(zq - zc) / max(zc, 0.5) * 50.0) + 1e-5;
            acc += textureLoad(t6, qc, 0) * w;
            wsum += w;
        }
    }
    return acc / wsum;
}

@fragment
fn fs_composite(in: PostOut) -> @location(0) vec4<f32> {
    let uv = in.uv;
    let pix = vec2<i32>(in.clip_pos.xy);
    let dims = pp.screen.xy;
    let aspect = pp.sun.w;
    let hscale = dims.y / 1080.0;
    let centered = uv - vec2<f32>(0.5);
    let r2 = dot(centered * vec2<f32>(aspect, 1.0), centered * vec2<f32>(aspect, 1.0));
    let far = cam_far();
    let zc = dl(pix);
    let sky = is_sky_z(zc);
    let ex = textureLoad(t7, vec2<i32>(0, 0), 0);
    let exposure = ex.r * exp2(pp.grade.z);
    let noise = ign(in.clip_pos.xy);
    let vdir = view_dir_at(uv);

    // ---------------- scene gather ----------------
    var col: vec3<f32>;
    var done = false;
    col = vec3<f32>(0.0);

    // depth of field (focus follows the centre of the frame)
    let focus = ex.g;
    let k_dof = 15.0 * pp.misc3.z * hscale;
    let coc_c = min(k_dof * abs(1.0 / focus - 1.0 / min(zc, 4000.0)), 3.2 * hscale);
    if coc_c > 0.45 && !done && !off(8u) {
        var acc = tex_hdr(uv);
        var wsum = 1.0;
        for (var i = 0; i < 12; i = i + 1) {
            let a = f32(i) * 2.399963 + noise * TAU;
            let rr = sqrt((f32(i) + 0.5) / 12.0);
            let off = vec2<f32>(cos(a), sin(a)) * rr * coc_c * pp.screen.zw;
            let suv = uv + off;
            let zt = dl_uv(suv);
            let coc_t = min(k_dof * abs(1.0 / focus - 1.0 / min(zt, 4000.0)), 3.2 * hscale);
            let w = clamp(coc_t - rr * coc_c + 1.0, 0.0, 1.0);
            acc += tex_hdr(suv) * w;
            wsum += w;
        }
        col = acc / wsum;
        done = true;
    }

    // camera motion blur (reprojection of this pixel's world position through last frame's matrices)
    if !done && pp.misc3.w > 0.001 && !off(8u) {
        let pw = world_from(uv, zc);
        let pc = pp.prev_vp * vec4<f32>(pw, 1.0);
        if pc.w > 0.01 {
            let puv = vec2<f32>(pc.x / pc.w * 0.5 + 0.5, 0.5 - pc.y / pc.w * 0.5);
            var vel = (puv - uv) * pp.misc3.w;
            let vpx = length(vel * dims);
            let vmax = 16.0 * hscale;
            if vpx > 1.0 && vpx < 900.0 {
                vel = vel * min(1.0, vmax / vpx);
                var acc = vec3<f32>(0.0);
                for (var i = 0; i < 10; i = i + 1) {
                    let t = (f32(i) + noise) / 10.0 - 0.5;
                    acc += tex_hdr(uv + vel * t);
                }
                col = acc * 0.1;
                done = true;
            }
        }
    }

    if !done {
        // tiny lateral CA, only towards the corners (max ~0.8 px)
        let ca = normalize(centered + vec2<f32>(1e-5)) * pp.screen.zw * (r2 * 0.55);
        col = vec3<f32>(tex_hdr(uv + ca).r, tex_hdr(uv).g, tex_hdr(uv - ca).b);
        if sky {
            // the ray-marched sky/clouds carry per-pixel jitter: resolve it over sky-only neighbours (never across the
            // horizon, so terrain edges stay crisp). Stars at night are left alone.
            var acc = col;
            var ws = 1.0;
            for (var j = -1; j <= 1; j = j + 1) {
                for (var i = -1; i <= 1; i = i + 1) {
                    if i == 0 && j == 0 { continue; }
                    let q = pix + vec2<i32>(i, j);
                    if is_sky_z(dl(q)) {
                        let wq = select(1.0, 0.7, i != 0 && j != 0);
                        acc += tex_hdr((vec2<f32>(q) + 0.5) * pp.screen.zw) * wq;
                        ws += wq;
                    }
                }
            }
            col = mix(acc / ws, col, pp.misc.y * 0.85);
        }
    }

    // ---------------- screen-space lighting integration ----------------
    let quality = pp.sun_dir.w;
    if !sky {
        let fog_fade = exp(-zc * pp.misc3.y * 1.6);
        let near_fade = 1.0 - smoothstep(180.0, 900.0, zc);
        let strength = pp.grade.w * near_fade * fog_fade;
        let pc = world_from(uv, zc);

        if strength > 0.002 && !off(2u) {
            let agi = ao_gi_at(uv, zc);
            let ao = mix(1.0, agi.a, strength);
            // AO bites ambient-lit areas harder than sun-lit areas; luminance-aware so highlights survive
            let l_here = dot(col, LUMA);
            col = col * mix(ao * ao, ao, 0.5 + 0.4 * smoothstep(0.1, 1.2, l_here));
            // bounce: tinted by the receiver's own chroma (albedo estimate)
            let alb = clamp(col / (dot(col, LUMA) + 0.04), vec3<f32>(0.0), vec3<f32>(2.0)) * 0.30;
            col += agi.rgb * alb * 0.75 * strength;
        }

        // contact shadows toward the sun (fine detail the shadow map cannot resolve)
        if pp.sun_dir.y > 0.07 && zc < 260.0 && pp.sun.z > 0.02 && !off(4u) {
            let n = normal_at(uv, zc, 1.0);
            let L = pp.sun_dir.xyz;
            var hit = 0.0;
            let steps = 12;
            let len = 1.1;
            for (var i = 0; i < steps; i = i + 1) {
                let t = (f32(i) + 0.25 + noise * 0.75) / f32(steps);
                let s = pc + n * (0.03 + zc * 0.0006) + L * (t * t * len + 0.02);
                let sp = project(s);
                if sp.x < 0.0 || sp.x > 1.0 || sp.y < 0.0 || sp.y > 1.0 { break; }
                let zs = dl_uv(sp.xy);
                let dz = sp.z - zs;
                if dz > 0.04 + sp.z * 0.002 && dz < 0.55 {
                    hit = max(hit, 1.0 - t * 0.55);
                }
            }
            let facing = smoothstep(0.0, 0.3, dot(n, L));
            col *= 1.0 - hit * 0.62 * facing * pp.sun.z * (1.0 - pp.misc.w);
        }

        // screen-space reflections on wet, flat surfaces (rain-slick tarmac, puddles, wet roofs)
        let wet = pp.misc3.x;
        // polish (cctv2.z): camera inside a terminal concourse - glossy terrazzo / porcelain floors mirror the lit hall
        let polish = pp.cctv2.z;
        if (wet > 0.04 || polish > 0.04) && !off(1u) {
            var flat_m = 1.0 - smoothstep(0.35, 1.0, abs(pc.y) / (1.0 + zc * 0.0012));
            if zc < 250.0 {
                let n = normal_at(uv, zc, 1.0);
                flat_m = max(flat_m, smoothstep(0.93, 0.99, n.y));
            }
            // not on vegetation: saturated green/brown ground stays matte
            let chroma = (max(col.r, max(col.g, col.b)) - min(col.r, min(col.g, col.b))) / (max(col.r, max(col.g, col.b)) + 0.05);
            let matte = 1.0 - smoothstep(0.22, 0.5, chroma);
            let cosv = clamp(-vdir.y, 0.0, 1.0);
            let fres = 0.03 + 0.97 * pow(1.0 - cosv, 5.0);
            // interior surfaces (the cab desk, a few metres away) stay dry; outdoor ground gets the wet mirror
            let matte_p = 1.0 - smoothstep(0.38, 0.75, chroma);
            let rw_wet = flat_m * matte * smoothstep(0.04, 0.55, wet) * fres * smoothstep(8.0, 40.0, zc);
            let rw_pol = flat_m * matte_p * polish * fres * smoothstep(0.6, 3.0, zc) * 0.8;
            let rw = max(rw_wet, rw_pol);
            if rw > 0.01 && vdir.y < -0.002 {
                let rdir = vec3<f32>(vdir.x, -vdir.y, vdir.z);
                var steps = 28;
                if quality < 0.75 { steps = 14; }
                var t = 0.35 + zc * 0.002 + noise * 0.08;
                var prev_t = 0.0;
                var found = false;
                var huv = vec2<f32>(0.0);
                for (var i = 0; i < steps; i = i + 1) {
                    let s = pc + vec3<f32>(0.0, 0.04, 0.0) + rdir * t;
                    let sp = project(s);
                    if sp.x < 0.0 || sp.x > 1.0 || sp.y < 0.0 || sp.y > 1.0 { break; }
                    let zs = dl_uv(sp.xy);
                    let dz = sp.z - zs;
                    let hy = (pc + vec3<f32>(0.0, 0.04, 0.0) + rdir * t).y;
                    if dz > 0.02 + zs * 0.002 && dz < max(0.7, t * 0.2) && !is_sky_z(zs) && hy > 0.4 + zc * 0.003 {
                        // refine between prev_t and t
                        var lo = prev_t;
                        var hi = t;
                        for (var k = 0; k < 4; k = k + 1) {
                            let mid = 0.5 * (lo + hi);
                            let sm = project(pc + vec3<f32>(0.0, 0.04, 0.0) + rdir * mid);
                            if sm.z - dl_uv(sm.xy) > 0.0 { hi = mid; } else { lo = mid; }
                        }
                        let sf = project(pc + vec3<f32>(0.0, 0.04, 0.0) + rdir * hi);
                        huv = sf.xy;
                        found = true;
                        break;
                    }
                    prev_t = t;
                    t = t * 1.17 + 0.25;
                }
                if found {
                    let edge = smoothstep(0.0, 0.08, min(min(huv.x, 1.0 - huv.x), min(huv.y, 1.0 - huv.y)));
                    // slightly cone-blurred lookup: wet asphalt is not a perfect mirror
                    let bl = 1.5 * pp.screen.zw * (1.0 + t * 0.04);
                    var rc = tex_hdr(huv) * 0.4
                        + tex_hdr(huv + bl * vec2<f32>(1.0, 0.0)) * 0.15 + tex_hdr(huv - bl * vec2<f32>(1.0, 0.0)) * 0.15
                        + tex_hdr(huv + bl * vec2<f32>(0.0, 1.0)) * 0.15 + tex_hdr(huv - bl * vec2<f32>(0.0, 1.0)) * 0.15;
                    rc = min(rc, vec3<f32>(30.0));
                    col = mix(col, rc, clamp(rw * edge * 0.85, 0.0, 0.8));
                }
            }
        }
    }

    // ---------------- exposure ----------------
    col *= exposure;

    // ---------------- bloom ----------------
    let bloom = textureSampleLevel(t1, s_linear, uv, 0.0).rgb;
    col += bloom * 0.36;

    // ---------------- sun: volumetric light shafts + glare + lens flare ----------------
    let sun_vis = pp.sun.z * ex.b;
    let sun_uv = pp.sun.xy;
    if sun_vis > 0.01 && !off(16u) {
        let to_sun = sun_uv - uv;
        let cosang = max(dot(vdir, pp.sun_dir.xyz), 0.0);
        let phase = pow(cosang, 5.0) * 0.85 + 0.12 * pow(cosang, 1.5);
        // shafts: march toward the sun through the sky mask; occluders (towers, aircraft, buildings, tree lines) cut it
        var shaft = 0.0;
        var wn = 0.0;
        var wgt = 1.0;
        let nst = 24;
        let span = to_sun * 0.9;
        for (var i = 0; i < nst; i = i + 1) {
            let t = (f32(i) + noise) / f32(nst);
            let suv = uv + span * t;
            var m = 1.0;
            if suv.x >= 0.0 && suv.x <= 1.0 && suv.y >= 0.0 && suv.y <= 1.0 {
                m = select(0.0, 1.0, is_sky_z(dl_uv(suv)));
            }
            shaft += m * wgt;
            wn += wgt;
            wgt *= 0.955;
        }
        shaft = shaft / wn;
        let hazefac = 1.0 - exp(-min(zc, 6000.0) * (0.00045 + pp.misc3.y * 3.0));
        let own = select(1.0, hazefac, !sky);
        let sd = length(to_sun * vec2<f32>(aspect, 1.0));
        let radial = exp(-sd * 1.35);
        let shaft_rad = pp.sun_color.rgb * (0.034 + pp.misc3.y * 40.0) * shaft * phase * radial * own;
        col += shaft_rad * sun_vis * exposure * 0.9;

        // soft glare veil around the disc and a faint anamorphic horizontal streak
        let sd2 = length((uv - sun_uv) * vec2<f32>(aspect, 1.0));
        let edge_fade = 1.0 - smoothstep(0.55, 0.9, max(abs(sun_uv.x - 0.5) * 2.0, abs(sun_uv.y - 0.5) * 2.0));
        let veil = exp(-sd2 * 11.0) * 0.50 + exp(-sd2 * 3.4) * 0.11;
        let streak = exp(-abs(uv.y - sun_uv.y) * 90.0) * exp(-abs(uv.x - sun_uv.x) * 3.2) * 0.020;
        let sun_tint = normalize(pp.sun_color.rgb + vec3<f32>(0.05)) * 1.6;
        col += sun_tint * (veil + streak) * sun_vis * exposure * 0.5 * mix(0.5, 1.0, edge_fade);

        // ghosts: mirrored through the lens centre
        var ghost = vec3<f32>(0.0);
        let gpos = array<f32, 4>(-0.55, 0.38, 0.85, 1.55);
        let gsz = array<f32, 4>(0.050, 0.085, 0.034, 0.12);
        let gcol = array<vec3<f32>, 4>(
            vec3<f32>(0.55, 0.85, 1.0), vec3<f32>(1.0, 0.72, 0.45), vec3<f32>(0.7, 1.0, 0.75), vec3<f32>(0.85, 0.6, 1.0)
        );
        for (var g = 0; g < 4; g = g + 1) {
            let gp = vec2<f32>(0.5) + (vec2<f32>(0.5) - sun_uv) * gpos[g];
            let gd = length((uv - gp) * vec2<f32>(aspect, 1.0));
            let rr = (gd - gsz[g]) / (gsz[g] * 0.28);
            let ring = exp(-rr * rr) * 0.8 + (1.0 - smoothstep(0.0, gsz[g], gd)) * 0.12;
            ghost += gcol[g] * ring * (0.5 + 0.5 * f32(g % 2));
        }
        let cfade = smoothstep(0.0, 0.5, 1.0 - length(sun_uv - vec2<f32>(0.5)) * 1.6);
        col += ghost * 0.0085 * sun_vis * edge_fade * cfade * exposure * (pp.sun_color.r + 0.5);
    }

    // ---------------- vignette (cos^4-ish) ----------------
    col *= 1.0 - smoothstep(0.12, 1.0, r2) * pp.wb.w;

    // ---------------- grade + tonemap ----------------
    col *= pp.wb.rgb;
    var ldr = agx_filmic(col);
    let luma = dot(ldr, LUMA);
    ldr = clamp(mix(vec3<f32>(luma), ldr, pp.grade.x), vec3<f32>(0.0), vec3<f32>(1.0));
    let tintw = smoothstep(0.10, 0.85, luma);
    let tint = mix(pp.shadow_tint.rgb, pp.high_tint.rgb, tintw);
    ldr = mix(ldr, ldr * tint, mix(pp.shadow_tint.w, pp.high_tint.w, tintw));
    ldr = clamp(mix(ldr, ldr * ldr * (3.0 - 2.0 * ldr), pp.grade.y), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(ldr, 1.0);
}

// ---------------------------------------------------------------------------------------------------------------
// final: contrast adaptive sharpening (counters MSAA / resolve softness), film grain, dither
// ---------------------------------------------------------------------------------------------------------------
fn ldr_at(p: vec2<i32>, o: vec2<i32>, dims: vec2<i32>) -> vec3<f32> {
    return textureLoad(t0, clamp(p + o, vec2<i32>(0), dims - vec2<i32>(1)), 0).rgb;
}

// window pixel -> scene pixel when the scene renders below window resolution (render scale)
fn rscale() -> f32 {
    return select(1.0, pp.cctv2.w, pp.cctv2.w > 0.01 && pp.cctv2.w < 0.999);
}

// bilinear fetch at a fractional scene-pixel position q (pixel centres at +0.5), offset by o texels
fn ldr_bi(q: vec2<f32>, o: vec2<i32>, dims: vec2<i32>) -> vec3<f32> {
    let b = q - vec2<f32>(0.5);
    let i = vec2<i32>(floor(b));
    let f = b - floor(b);
    let c00 = ldr_at(i, o, dims);
    let c10 = ldr_at(i, o + vec2<i32>(1, 0), dims);
    let c01 = ldr_at(i, o + vec2<i32>(0, 1), dims);
    let c11 = ldr_at(i, o + vec2<i32>(1, 1), dims);
    return mix(mix(c00, c10, f.x), mix(c01, c11, f.x), f.y);
}

// ---------------------------------------------------------------------------------------------------------------
// security-camera look (found-footage CCTV): barrel lens, green-teal mono grade, scanlines, line jitter, noise bars,
// RGB split, occasional signal glitch, vignette and night-vision grain.  Text overlays are drawn by the UI.
// ---------------------------------------------------------------------------------------------------------------
fn cctv_final(in: PostOut) -> vec4<f32> {
    let pix = in.clip_pos.xy * rscale();
    let dims = pp.screen.xy;
    var uv = pix * pp.screen.zw;
    let t = pp.misc.x;
    let night = pp.misc.y;
    let seed = pp.cctv.z;
    let aspect = dims.x / dims.y;

    // --- no signal: tearing static
    if (pp.cctv.y < 0.5) {
        let row = floor(pix.y / 2.0);
        let tt = floor(t * 24.0);
        let tear = (hash12(vec2<f32>(row * 0.31, tt)) - 0.5) * step(0.93, hash12(vec2<f32>(row * 0.07, tt * 1.3)));
        let q = vec2<f32>(pix.x + tear * 160.0, pix.y);
        let n = hash12(floor(q / vec2<f32>(2.0, 1.0)) + vec2<f32>(tt * 17.0, 0.0));
        let n2 = hash12(q * 0.5 + vec2<f32>(0.0, tt * 3.7));
        var v = mix(n, n2, 0.35);
        v = v * v * 0.95 + 0.04;
        let roll = smoothstep(0.0, 0.02, abs(fract(uv.y * 0.9 - t * 0.35) - 0.5) - 0.46) ;
        v = v * (0.75 + 0.25 * roll) * (0.86 + 0.14 * sin(pix.y * 2.1));
        let vg = 1.0 - smoothstep(0.45, 1.2, length((uv - 0.5) * vec2<f32>(aspect, 1.0))) * 0.7;
        return vec4<f32>(vec3<f32>(v * 0.72, v * 0.86, v * 0.78) * vg, 1.0);
    }

    // --- barrel distortion
    var c = (uv - 0.5) * 2.0;
    let rr = dot(c * vec2<f32>(0.62, 1.0), c * vec2<f32>(0.62, 1.0));
    c = c * (1.0 + 0.085 * rr);
    uv = c * 0.5 + 0.5;
    var edge = 1.0;
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) { edge = 0.0; }
    uv = clamp(uv, vec2<f32>(0.001), vec2<f32>(0.999));

    // --- line jitter: constant micro wobble, rolling noise bar, and rare full glitch bursts
    let line = floor(uv.y * dims.y * 0.5);
    let frame = floor(t * 25.0);
    var dx = sin(uv.y * 47.0 + t * 2.3 + seed) * 0.0005 + (hash12(vec2<f32>(line, frame)) - 0.5) * 0.0016;
    let bar_y = fract(t * 0.045 + seed * 0.37);
    let in_bar = smoothstep(0.0, 0.01, 0.055 - abs(uv.y - bar_y));
    dx += in_bar * (hash12(vec2<f32>(line, frame + 9.0)) - 0.5) * 0.012;
    // glitch burst: ~0.35 s once every ~11 s per camera
    let gp = fract(t / (9.0 + seed * 1.7) + seed * 0.173);
    let burst = (1.0 - smoothstep(0.0, 0.035, gp)) * pp.cctv2.x;
    let band = floor(uv.y * 22.0);
    let bh = hash12(vec2<f32>(band, floor(t * 18.0)));
    dx += burst * step(0.55, bh) * (bh - 0.75) * 0.20;
    uv.x = clamp(uv.x + dx, 0.001, 0.999);
    // --- rain on the lens (cctv2.y): beaded droplets that refract a blurred, flipped patch of the scene, plus a few
    // drips sliding down; the drops refresh slowly so the housing looks wet rather than animated
    var drop_blur = 0.0;
    let wet = pp.cctv2.y;
    if (wet > 0.01) {
        let ar = vec2<f32>(aspect, 1.0);
        for (var layer = 0; layer < 2; layer++) {
            let cells = select(9.0, 16.0, layer == 1);
            let gq = uv * ar * cells;
            let cell = floor(gq);
            let life = floor(t * 0.12 + hash12(cell + vec2<f32>(f32(layer) * 7.1, 3.3)) * 4.0);
            let h = hash12(cell + vec2<f32>(life * 1.7, f32(layer) * 13.0));
            if (h < wet * select(0.26, 0.34, layer == 1)) {
                let ctr = vec2<f32>(hash12(cell + vec2<f32>(5.1, life)), hash12(cell + vec2<f32>(life, 9.7)));
                let rad = mix(0.12, 0.30, hash12(cell + vec2<f32>(2.2, 8.8 + life)));
                let d = (gq - cell - (0.2 + 0.6 * ctr)) / rad;
                let r2 = dot(d, d);
                if (r2 < 1.0) {
                    // a lens: bend the view towards the drop centre (and flip it), soften it, darken the rim
                    uv = clamp(uv - d * rad / (cells * ar) * (0.9 + 0.6 * (1.0 - r2)), vec2<f32>(0.001), vec2<f32>(0.999));
                    drop_blur = max(drop_blur, 0.65 * (1.0 - 0.4 * r2));
                    edge *= 0.93 + 0.07 * (1.0 - smoothstep(0.7, 1.0, r2));
                }
            }
        }
        // drips: thin columns that slide down and leave a smeared trail
        let col_id = floor(uv.x * aspect * 26.0);
        let dh = hash12(vec2<f32>(col_id, 4.4));
        if (dh < wet * 0.35) {
            let head = fract(t * (0.03 + 0.05 * dh) + dh * 7.0);
            let cx = (col_id + 0.5 + (hash12(vec2<f32>(col_id, 1.9)) - 0.5) * 0.4) / (aspect * 26.0);
            let w = abs(uv.x - cx) * aspect * 26.0;
            let trail = smoothstep(0.0, 0.22, head - uv.y) * (1.0 - smoothstep(0.22, 0.6, head - uv.y)) + smoothstep(0.03, 0.0, abs(uv.y - head)) * 2.0;
            if (w < 0.12 && uv.y < head + 0.02) {
                drop_blur = max(drop_blur, 0.5 * min(trail, 1.0));
                uv.x = clamp(uv.x + (uv.x - cx) * 0.8, 0.001, 0.999);
            }
        }
    }
    let ca = 0.0011 + burst * 0.006 + 0.0012 * rr;
    let cr = textureSampleLevel(t0, s_linear, vec2<f32>(uv.x + ca, uv.y), 0.0).r;
    let cg = textureSampleLevel(t0, s_linear, uv, 0.0).g;
    let cb = textureSampleLevel(t0, s_linear, vec2<f32>(uv.x - ca, uv.y), 0.0).b;
    var col = vec3<f32>(cr, cg, cb);
    // soft lens: blend a few neighbours
    let px = pp.screen.zw * 1.4;
    let soft = (textureSampleLevel(t0, s_linear, uv + vec2<f32>(px.x, 0.0), 0.0).rgb + textureSampleLevel(t0, s_linear, uv - vec2<f32>(px.x, 0.0), 0.0).rgb
        + textureSampleLevel(t0, s_linear, uv + vec2<f32>(0.0, px.y), 0.0).rgb + textureSampleLevel(t0, s_linear, uv - vec2<f32>(0.0, px.y), 0.0).rgb) * 0.25;
    col = mix(col, soft, 0.30);
    if (drop_blur > 0.0) {
        // water on the glass: a wider blur through the drop
        let bx = pp.screen.zw * 5.0;
        let wide = (textureSampleLevel(t0, s_linear, uv + bx, 0.0).rgb + textureSampleLevel(t0, s_linear, uv - bx, 0.0).rgb
            + textureSampleLevel(t0, s_linear, uv + vec2<f32>(bx.x, -bx.y), 0.0).rgb + textureSampleLevel(t0, s_linear, uv + vec2<f32>(-bx.x, bx.y), 0.0).rgb) * 0.25;
        col = mix(col, wide, drop_blur);
    }

    // --- grade: mostly monochrome with a green-teal cast, lifted blacks, mild S-curve; night = amplified low light
    var luma = dot(col, LUMA);
    let gain = 1.0 + night * 0.65 * (1.0 - pp.cctv.w) + 0.5 * pp.cctv.w;
    luma = clamp(luma * gain, 0.0, 1.0);
    luma = pow(luma, 1.2);
    luma = luma * luma * (3.0 - 2.0 * luma) * 0.35 + luma * 0.65;
    var g = mix(vec3<f32>(luma), col * gain, 0.20);
    g = g * vec3<f32>(0.70, 1.0, 0.80) + vec3<f32>(0.010, 0.030, 0.022);
    // blown highlights bloom toward white-green

    // --- scanlines + fine pixel mask
    let sl = 0.88 + 0.12 * sin(pix.y * 2.094);
    let sl2 = 0.97 + 0.03 * sin(pix.x * 2.5);
    g *= sl * sl2;
    // slow rolling brightness band
    g *= 1.0 + 0.045 * sin(uv.y * 9.0 - t * 1.6);
    // bright noise bar (head-switching)
    g += vec3<f32>(0.05, 0.07, 0.06) * in_bar * hash12(vec2<f32>(floor(pix.x * 0.5), frame));

    // --- grain: stronger in the dark / at night, plus glitch speckle
    let n1 = hash12(pix + vec2<f32>(frame * 13.7, frame * 5.1));
    let n2 = hash12(pix * 0.5 + vec2<f32>(frame * 3.3, frame * 9.9));
    let grain = (n1 + n2 - 1.0) * (0.055 + 0.075 * night + burst * 0.25) * (1.0 - luma * 0.55);
    g += vec3<f32>(grain * 0.8, grain, grain * 0.85);
    g = mix(g, vec3<f32>(n1 * 0.9, n1, n1 * 0.9), burst * step(0.5, bh) * 0.6);

    // --- vignette and soft corners
    let v = length((in.clip_pos.xy * pp.screen.zw - 0.5) * vec2<f32>(aspect * 0.78, 1.0));
    g *= 1.0 - smoothstep(0.30, 0.95, v) * 0.78;
    g *= edge;
    let dither = (ign(pix) - 0.5) / 255.0;
    return vec4<f32>(clamp(g + vec3<f32>(dither), vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}

@fragment
fn fs_final(in: PostOut) -> @location(0) vec4<f32> {
    if (pp.cctv.x > 0.5) {
        return cctv_final(in);
    }
    let rs = rscale();
    let q = in.clip_pos.xy * rs;
    let p = vec2<i32>(q);
    let dims = vec2<i32>(textureDimensions(t0));
    var e: vec3<f32>;
    var b: vec3<f32>;
    var d: vec3<f32>;
    var f: vec3<f32>;
    var h: vec3<f32>;
    var a: vec3<f32>;
    var c: vec3<f32>;
    var g: vec3<f32>;
    var i: vec3<f32>;
    if (rs < 0.999) {
        // upscaling: bilinear taps on the scene grid, then the same contrast-adaptive sharpening
        e = ldr_bi(q, vec2<i32>(0, 0), dims);
        b = ldr_bi(q, vec2<i32>(0, -1), dims);
        d = ldr_bi(q, vec2<i32>(-1, 0), dims);
        f = ldr_bi(q, vec2<i32>(1, 0), dims);
        h = ldr_bi(q, vec2<i32>(0, 1), dims);
        a = ldr_bi(q, vec2<i32>(-1, -1), dims);
        c = ldr_bi(q, vec2<i32>(1, -1), dims);
        g = ldr_bi(q, vec2<i32>(-1, 1), dims);
        i = ldr_bi(q, vec2<i32>(1, 1), dims);
    } else {
        e = ldr_at(p, vec2<i32>(0, 0), dims);
        b = ldr_at(p, vec2<i32>(0, -1), dims);
        d = ldr_at(p, vec2<i32>(-1, 0), dims);
        f = ldr_at(p, vec2<i32>(1, 0), dims);
        h = ldr_at(p, vec2<i32>(0, 1), dims);
        a = ldr_at(p, vec2<i32>(-1, -1), dims);
        c = ldr_at(p, vec2<i32>(1, -1), dims);
        g = ldr_at(p, vec2<i32>(-1, 1), dims);
        i = ldr_at(p, vec2<i32>(1, 1), dims);
    }
    let mn1 = min(min(min(d, e), min(f, b)), h);
    let mn2 = min(min(min(mn1, a), min(c, g)), i);
    let mx1 = max(max(max(d, e), max(f, b)), h);
    let mx2 = max(max(max(mx1, a), max(c, g)), i);
    let mn = mn1 + mn2;
    let mx = mx1 + mx2;
    let amp = sqrt(clamp(min(mn, vec3<f32>(2.0) - mx) / max(mx, vec3<f32>(1e-4)), vec3<f32>(0.0), vec3<f32>(1.0)));
    let zsky = dl(p);
    let wgt = amp * (-1.0 / 5.9) * select(1.0, 0.3, is_sky_z(zsky));
    var ldr = clamp((wgt * (b + d + f + h) + e) / (1.0 + 4.0 * wgt), vec3<f32>(0.0), vec3<f32>(1.0));

    // film grain (luma weighted: strongest in shadows / at night) + 8-bit dither
    let luma = dot(ldr, LUMA);
    let tt = fract(pp.misc.x * 0.37) * 97.0;
    let g1 = hash12(in.clip_pos.xy + vec2<f32>(tt * 3.1, tt * 1.7));
    let g2 = hash12(in.clip_pos.xy * 0.5 + vec2<f32>(tt * 5.3, tt * 2.9));
    let grain = (g1 + g2 - 1.0);
    ldr += vec3<f32>(grain) * (0.016 + 0.014 * pp.misc.y) * (1.0 - luma * 0.75);
    let dither = (ign(in.clip_pos.xy) - 0.5) / 255.0;
    ldr = clamp(ldr + vec3<f32>(dither), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(ldr, 1.0);
}
