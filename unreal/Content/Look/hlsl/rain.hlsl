// Df rain: camera-centred cylinder (one per layer). Streaks from world position relative to the camera. Emissive + opacity.
// @out float4 Emissive.rgb
// @extra Opacity float
// @in WP float3 wp
// @in CamPos float3 campos
// @in TimeS float time
// @in RainI float mpc:RainIntensity
// @in Shelter float mpc:Shelter
// @in WindX float mpc:WindX
// @in WindY float mpc:WindY
// @in Bright float mpc:AmbientLuma
// @in LayerDensity float param:1
// @in Spacing float param:0.35
// @in HalfHeight float param:20
// @in RainNits float param:4
float3 rel = (WP - CamPos) * 0.01;
float rad = max(length(rel.xy), 0.1);
float cols = max(floor(6.2832 * rad / Spacing), 8.0);
float fall = rel.z + TimeS * 9.0;
float2 slant = float2(WindX, WindY) * 0.045;
float ang = atan2(rel.y, rel.x) / 6.2832 * cols + dot(slant, float2(1.0, 1.0)) * fall;
float ci = floor(ang);
float cx = frac(ang);
float h1 = DF_H21(float2(ci, 3.0));
float h2 = DF_H21(float2(ci, 5.0));
float h3 = DF_H21(float2(ci, 9.0));
float f = frac(fall * 0.18 + h1);
float len = 0.07 + 0.10*h2;
float streak = step(f, len) * (1.0 - f / len);
float cellW = 6.2832 * rad / cols;
float thick = 0.006 + 0.0025 * rad;
float lineM = 1.0 - smoothstep(thick * 0.5, thick, abs(cx - 0.5) * cellW);
float present = step(h3, saturate(RainI) * LayerDensity);
float capFade = 1.0 - smoothstep(0.8, 1.0, abs(rel.z) / HalfHeight);
Opacity = saturate(streak * lineM * present * capFade * 0.55 * (1.0 - saturate(Shelter)));
return float4(float3(0.8,0.85,0.95) * RainNits * (0.08 + 0.92*saturate(Bright)), 1.0);
