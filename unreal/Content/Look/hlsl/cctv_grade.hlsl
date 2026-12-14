// CCTV (F-CCTV-03) grade + noise + vignette + no-signal static. Inputs are scene samples taken at the distorted UVs.
// @out float4 Emissive.rgb
// @in SR float4 scenecolor:0
// @in SG float4 scenecolor:1
// @in SB float4 scenecolor:2
// @in S3 float4 scenecolor:3
// @in S4 float4 scenecolor:4
// @in S5 float4 scenecolor:5
// @in S6 float4 scenecolor:6
// @in UVG float2 cctvuv:1
// @in UV0 float2 uv
// @in TimeS float time
// @in Seed float param:0.3
// @in Night float param:0
// @in Indoor float param:0
// @in Signal float param:1
// @in ScreenH float param:1080
float t = TimeS;
float sd = frac(Seed) * 10.0;
float3 col = float3(SR.r, SG.g, SB.b);
col = lerp(col, (S3.rgb + S4.rgb + S5.rgb + S6.rgb) * 0.25, 0.30);
float gain = 1.0 + 0.65 * Night * (1.0 - Indoor) + 0.5 * Indoor;
float luma = pow(saturate(DF_LUM(col) * gain), 1.2);
luma = lerp(luma, luma * luma * (3.0 - 2.0 * luma), 0.35);
col = lerp(float3(luma, luma, luma), col * gain, 0.2);
col *= float3(0.70, 1.0, 0.80);
col += float3(0.010, 0.030, 0.022);
float y = UV0.y * ScreenH;
float x = UV0.x * ScreenH * 1.7778;
col *= (0.88 + 0.12 * sin(2.094 * y)) * (0.97 + 0.03 * sin(2.5 * x));
col *= 1.0 + 0.045 * sin(9.0 * UVG.y - 1.6 * t);
float period = 9.0 + 1.7 * sd;
float burst = step(frac(t / period), 0.035);
float2 gc = float2(floor(x), floor(y)) + floor(t * 24.0) * 13.7;
float n1 = DF_H21(gc);
float n2 = DF_H21(gc + 31.0);
col += (n1 + n2 - 1.0) * (0.055 + 0.075 * Night + 0.25 * burst) * (1.0 - 0.55 * luma);
float2 vv = UV0 * 2.0 - 1.0;
col *= 1.0 - 0.78 * smoothstep(0.30, 0.95, length(vv * float2(0.62, 1.0)) * 1.2);
float inFrame = step(0.0, UVG.x) * step(UVG.x, 1.0) * step(0.0, UVG.y) * step(UVG.y, 1.0);
col *= inFrame;
float2 sg = float2(floor(x * 0.5), floor(y * 0.5)) + floor(t * 24.0) * 7.3;
float stat = DF_H21(sg);
float rollBar = 1.0 - smoothstep(0.0, 0.08, abs(UV0.y - frac(t * 0.2)));
float3 noSig = float3(stat * 0.8, stat, stat * 0.85) * float3(0.6, 1.0, 0.7) * (0.6 + 0.5 * rollBar);
col = lerp(noSig, col, step(0.5, Signal));
return float4(col, 1.0);
