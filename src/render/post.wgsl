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

@fragment
fn fs_composite(in: PostOut) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(t_hdr));
    let px = 1.0 / max(dims, vec2<f32>(1.0));

    let c_center = textureSampleLevel(t_hdr, s_linear, in.uv, 0.0).rgb;
    let c_n = textureSampleLevel(t_hdr, s_linear, in.uv + vec2<f32>(0.0, -px.y), 0.0).rgb;
    let c_s = textureSampleLevel(t_hdr, s_linear, in.uv + vec2<f32>(0.0,  px.y), 0.0).rgb;
    let c_w = textureSampleLevel(t_hdr, s_linear, in.uv + vec2<f32>(-px.x, 0.0), 0.0).rgb;
    let c_e = textureSampleLevel(t_hdr, s_linear, in.uv + vec2<f32>( px.x, 0.0), 0.0).rgb;
    // 5-tap Contrast Adaptive Sharpening (CAS-lite) before tone mapping
    let avg_nbr = (c_n + c_s + c_w + c_e) * 0.25;
    let sharp = max(c_center + (c_center - avg_nbr) * 0.42, vec3<f32>(0.0));

    let bloom = textureSampleLevel(t_bloom, s_linear, in.uv, 0.0).rgb;
    var col = (sharp + bloom * 0.42) * 1.06;

    // Subtle cinematic peripheral lens vignette
    let dist_center = length((in.uv - vec2<f32>(0.5)) * vec2<f32>(1.15, 1.0));
    let vig = 1.0 - smoothstep(0.62, 1.44, dist_center) * 0.16;
    col *= vig;

    var ldr = agx_filmic(col);
    // Rich filmic saturation lift + warm-golden highlight / cool-slate shadow micro-grade + 8-bit dither
    let luma = dot(ldr, vec3<f32>(0.2126, 0.7152, 0.0722));
    ldr = clamp(mix(vec3<f32>(luma), ldr, 1.16), vec3<f32>(0.0), vec3<f32>(1.0));
    ldr = mix(ldr, ldr * mix(vec3<f32>(0.96, 0.99, 1.05), vec3<f32>(1.05, 1.01, 0.95), smoothstep(0.16, 0.86, luma)), 0.36);
    ldr = clamp(mix(ldr, ldr * ldr * (3.0 - 2.0 * ldr), 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
    let dither = (interleaved_gradient_noise(in.clip_pos.xy) - 0.5) / 255.0;
    ldr = clamp(ldr + vec3<f32>(dither), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(ldr, 1.0);
}
