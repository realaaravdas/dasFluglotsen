// Df glass: tint + fresnel opacity + rain beads (translucent).
// @out float4 BaseColor.rgb Roughness.a
// @extra Normal float3
// @extra Opacity float
// @in WP float3 wp
// @in NrmWS float3 vnormal
// @in CamVec float3 camvec
// @in TimeS float time
// @in Tint float3 vec:0.05,0.07,0.08
// @in BaseOpacity float param:0.12
// @in Dirt float param:0.15
// @in Wetness float mpc:Wetness
// @in RainI float mpc:RainIntensity
// @in Shelter float mpc:Shelter
float3 n = normalize(NrmWS);
float3 V = normalize(CamVec);
float fres = pow(1.0 - saturate(abs(dot(V, n))), 4.0);
float2 tdir = normalize(float2(-n.y, n.x) + float2(0.0001, 0.0));
float2 q = float2(dot(WP.xy*0.01, tdir), WP.z*0.01);
float2 gp = q * 14.0;
float2 gi = floor(gp);
float2 gf = frac(gp);
float2 c = DF_H22(gi) * 0.6 + 0.2;
float bead = (1.0 - smoothstep(0.08, 0.2, length(gf - c))) * step(DF_H21(gi + 3.0), 0.55);
float slide = DF_VN(float2(q.x*40.0, q.y*3.0 + TimeS*0.4));
float trail = smoothstep(0.7, 0.9, slide) * 0.4;
float rainOn = saturate(Wetness) * saturate(RainI) * (1.0 - saturate(Shelter));
float drops = saturate(bead + trail) * rainOn;
float dirt = Dirt * (0.4 + 0.6*DF_FBM3(q*0.7));
Opacity = saturate(BaseOpacity + fres*0.85 + drops*0.5 + dirt*0.25);
float2 off = (gf - c) * bead * rainOn * 0.6;
Normal = normalize(float3(off.x, off.y, 1.0));
float rough = lerp(0.03, 0.35, saturate(dirt + drops*0.6));
return float4(Tint + dirt*0.05, rough);
