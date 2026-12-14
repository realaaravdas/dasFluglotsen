// Df snow: drifting flakes on a camera-centred cylinder.
// @out float4 Emissive.rgb
// @extra Opacity float
// @in WP float3 wp
// @in CamPos float3 campos
// @in TimeS float time
// @in SnowI float mpc:SnowIntensity
// @in Shelter float mpc:Shelter
// @in WindX float mpc:WindX
// @in WindY float mpc:WindY
// @in Bright float mpc:AmbientLuma
// @in LayerDensity float param:1
// @in CellSize float param:0.5
// @in HalfHeight float param:20
// @in SnowNits float param:6
float3 rel = (WP - CamPos) * 0.01;
float rad = max(length(rel.xy), 0.1);
float2 uv = float2(atan2(rel.y, rel.x) * rad, rel.z + TimeS * 1.3) / CellSize;
uv.x += TimeS * (WindX + WindY) * 0.08 / CellSize;
float2 gi = floor(uv);
float2 gf = frac(uv);
float2 c = DF_H22(gi) * 0.6 + 0.2;
c.x += sin(TimeS * 1.7 + DF_H21(gi + 4.0) * 20.0) * 0.12;
float flake = (1.0 - smoothstep(0.03, 0.09, length(gf - c))) * step(DF_H21(gi + 11.0), saturate(SnowI) * LayerDensity * 0.55);
float capFade = 1.0 - smoothstep(0.8, 1.0, abs(rel.z) / HalfHeight);
Opacity = saturate(flake * capFade * (1.0 - saturate(Shelter)));
return float4(float3(0.9,0.93,1.0) * SnowNits * (0.1 + 0.9*saturate(Bright)), 1.0);
