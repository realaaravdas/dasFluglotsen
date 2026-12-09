struct PostOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@group(0) @binding(0)
var t_hdr: texture_2d<f32>;
@group(0) @binding(1)
var t_bloom: texture_2d<f32>;
@group(0) @binding(2)
var s_linear: sampler;

struct PostParams {
    sun: vec4<f32>,   // xy = sun screen uv, z = visibility, w = aspect
    misc: vec4<f32>,  // x = time, y = night, z = exposure, w = overcast
};
@group(0) @binding(3)
var<uniform> pp: PostParams;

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

@fragment
fn fs_bloom_extract(in: PostOut) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(t_hdr));
    let px = 1.0 / max(dims, vec2<f32>(1.0));
    // 4-tap box downsample to prevent shimmer on thin airport edge lights
    let c0 = textureSampleLevel(t_hdr, s_linear, in.uv + vec2<f32>(-px.x, -px.y), 0.0).rgb;
    let c1 = textureSampleLevel(t_hdr, s_linear, in.uv + vec2<f32>( px.x, -px.y), 0.0).rgb;
    let c2 = textureSampleLevel(t_hdr, s_linear, in.uv + vec2<f32>(-px.x,  px.y), 0.0).rgb;
    let c3 = textureSampleLevel(t_hdr, s_linear, in.uv + vec2<f32>( px.x,  px.y), 0.0).rgb;
    let c = (c0 + c1 + c2 + c3) * 0.25;

    let lum = max(c.r, max(c.g, c.b));
    let threshold = 1.05;
    let knee = 0.40;
    let rq = clamp(lum - threshold + knee, 0.0, 2.0 * knee);
    let soft = (rq * rq) / max(4.0 * knee, 0.0001);
    let weight = max(soft, lum - threshold) / max(lum, 0.0001);
    let bloom = max(c * weight, vec3<f32>(0.0));
    return vec4<f32>(min(bloom, vec3<f32>(12.0)), 1.0);
}

fn gaussian_blur(uv: vec2<f32>, dir: vec2<f32>) -> vec4<f32> {
    let dims = vec2<f32>(textureDimensions(t_hdr));
    let texel = dir / max(dims, vec2<f32>(1.0));
    let w = array<f32, 5>(0.227027, 0.1945946, 0.1216216, 0.054054, 0.016216);
    var acc = textureSampleLevel(t_hdr, s_linear, uv, 0.0).rgb * w[0];
    for (var i = 1; i < 5; i = i + 1) {
        let off = texel * f32(i) * 1.45;
        acc += textureSampleLevel(t_hdr, s_linear, uv + off, 0.0).rgb * w[i];
        acc += textureSampleLevel(t_hdr, s_linear, uv - off, 0.0).rgb * w[i];
    }
    return vec4<f32>(acc, 1.0);
}

@fragment
fn fs_bloom_blur_h(in: PostOut) -> @location(0) vec4<f32> {
    return gaussian_blur(in.uv, vec2<f32>(1.0, 0.0));
}

@fragment
fn fs_bloom_blur_v(in: PostOut) -> @location(0) vec4<f32> {
    return gaussian_blur(in.uv, vec2<f32>(0.0, 1.0));
}

// AgX-inspired Filmic Tone Curve (preserves rich sunset highlights & deep shadow fidelity without chalky clipping)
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

fn interleaved_gradient_noise(frag_xy: vec2<f32>) -> f32 {
    let magic = vec3<f32>(0.06711056, 0.00583715, 52.9829189);
    return fract(magic.z * fract(dot(frag_xy, magic.xy)));
}

fn hash12(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

@fragment
fn fs_composite(in: PostOut) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(t_hdr));
    let px = 1.0 / max(dims, vec2<f32>(1.0));
    let centered = in.uv - vec2<f32>(0.5);
    let r2 = dot(centered * vec2<f32>(pp.sun.w, 1.0), centered * vec2<f32>(pp.sun.w, 1.0));

    // Lens: radial chromatic aberration (sub-pixel at centre, ~1.5px at corners)
    let ca = centered * (r2 * 2.2 + 0.0) * px * 0.35;
    let c_center = vec3<f32>(
        textureSampleLevel(t_hdr, s_linear, in.uv + ca, 0.0).r,
        textureSampleLevel(t_hdr, s_linear, in.uv, 0.0).g,
        textureSampleLevel(t_hdr, s_linear, in.uv - ca, 0.0).b
    );
    let c_n = textureSampleLevel(t_hdr, s_linear, in.uv + vec2<f32>(0.0, -px.y), 0.0).rgb;
    let c_s = textureSampleLevel(t_hdr, s_linear, in.uv + vec2<f32>(0.0,  px.y), 0.0).rgb;
    let c_w = textureSampleLevel(t_hdr, s_linear, in.uv + vec2<f32>(-px.x, 0.0), 0.0).rgb;
    let c_e = textureSampleLevel(t_hdr, s_linear, in.uv + vec2<f32>( px.x, 0.0), 0.0).rgb;
    // 5-tap Contrast Adaptive Sharpening (CAS-lite) before tone mapping, luminance-limited to avoid HDR halos
    let avg_nbr = (c_n + c_s + c_w + c_e) * 0.25;
    let sharp = clamp(c_center + (c_center - avg_nbr) * 0.5, c_center * 0.6, c_center * 1.6 + vec3<f32>(0.02));

    // Wide physically-motivated glare: 3-radius bloom pyramid (tight core + mid + broad veil)
    let b0 = textureSampleLevel(t_bloom, s_linear, in.uv, 0.0).rgb;
    var b1 = vec3<f32>(0.0);
    var b2 = vec3<f32>(0.0);
    let taps = array<vec2<f32>, 8>(
        vec2<f32>( 1.0,  0.0), vec2<f32>(-1.0,  0.0), vec2<f32>( 0.0,  1.0), vec2<f32>( 0.0, -1.0),
        vec2<f32>( 0.7,  0.7), vec2<f32>(-0.7,  0.7), vec2<f32>( 0.7, -0.7), vec2<f32>(-0.7, -0.7),
    );
    for (var i = 0; i < 8; i = i + 1) {
        b1 += textureSampleLevel(t_bloom, s_linear, in.uv + taps[i] * px * 14.0, 0.0).rgb;
        b2 += textureSampleLevel(t_bloom, s_linear, in.uv + taps[i] * px * 42.0, 0.0).rgb;
    }
    let bloom = b0 * 0.30 + b1 * 0.045 + b2 * 0.02;

    var col = sharp + bloom * 0.34;

    // Sun glare + crepuscular rays marched through the (already blurred) bright-pass: occluders cast shafts
    if pp.sun.z > 0.01 {
        let to_sun = pp.sun.xy - in.uv;
        var ray = vec3<f32>(0.0);
        var wgt = 1.0;
        var p = in.uv;
        let step_v = to_sun / 28.0;
        for (var i = 0; i < 28; i = i + 1) {
            p += step_v;
            ray += textureSampleLevel(t_bloom, s_linear, clamp(p, vec2<f32>(0.001), vec2<f32>(0.999)), 0.0).rgb * wgt;
            wgt *= 0.955;
        }
        let sd = length(to_sun * vec2<f32>(pp.sun.w, 1.0));
        let falloff = exp(-sd * 1.7);
        col += ray * (1.0 / 28.0) * 0.55 * falloff * pp.sun.z;
        // soft veiling glare around the sun and faint anamorphic streak
        let streak = exp(-abs(to_sun.y) * 38.0) * exp(-abs(to_sun.x) * 2.4) * 0.012;
        col += vec3<f32>(1.0, 0.82, 0.62) * (exp(-sd * 5.5) * 0.10 + streak) * pp.sun.z;
    }

    col *= pp.misc.z;

    // Cinematic peripheral lens vignette (natural cos^4 style)
    let vig = 1.0 - smoothstep(0.10, 0.95, r2) * 0.30;
    col *= vig;

    var ldr = agx_filmic(col);
    // Filmic grade: gentle S-curve contrast, colour-rich mids, warm highlights / cool shadows
    let luma = dot(ldr, vec3<f32>(0.2126, 0.7152, 0.0722));
    ldr = clamp(mix(vec3<f32>(luma), ldr, 1.10), vec3<f32>(0.0), vec3<f32>(1.0));
    ldr = mix(ldr, ldr * mix(vec3<f32>(0.95, 0.99, 1.06), vec3<f32>(1.05, 1.01, 0.95), smoothstep(0.14, 0.86, luma)), 0.34);
    ldr = clamp(mix(ldr, ldr * ldr * (3.0 - 2.0 * ldr), 0.30), vec3<f32>(0.0), vec3<f32>(1.0));

    // Fine film grain (luma-weighted, strongest in shadows / night) + 8-bit dither
    let grain = (hash12(in.clip_pos.xy + vec2<f32>(fract(pp.misc.x * 7.31) * 311.0, fract(pp.misc.x * 3.17) * 173.0)) - 0.5);
    ldr += vec3<f32>(grain) * (0.022 + 0.018 * pp.misc.y) * (1.0 - luma * 0.7);
    let dither = (interleaved_gradient_noise(in.clip_pos.xy) - 0.5) / 255.0;
    ldr = clamp(ldr + vec3<f32>(dither), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(ldr, 1.0);
}
