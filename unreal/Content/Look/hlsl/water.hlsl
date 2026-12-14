// Df water: analytic wave normals + colour/roughness/foam; used by M_DfWater (single-layer-water or translucent fallback).
// @out float4 BaseColor.rgb Roughness.a
// @extra Normal float3
// @extra Opacity float
// @in WP float3 wp
// @in CamPos float3 campos
// @in CamVec float3 camvec
// @in TimeS float time
// @in WaterChop float mpc:WaterChop
// @in WindDeg float mpc:WindDir
// @in DeepColor float3 vec:0.010,0.034,0.046
// @in FoamAmount float param:1
float2 p = WP.xy * 0.01;
float camD = length(WP - CamPos) * 0.01;
float chop = 0.3 + saturate(WaterChop);
float wd = radians(WindDeg);
float2 w0 = float2(cos(wd), sin(wd));
float2 w1 = float2(-w0.y, w0.x);
float2 d1 = normalize(w0*1.0 + w1*0.15);
float2 d2 = normalize(w0*1.0 - w1*0.45);
float2 d3 = normalize(w0*0.7 + w1*0.8);
float2 d4 = normalize(w0*0.5 - w1*0.9);
float lowF = 1.0 - smoothstep(60.0, 700.0, camD);
float2 ws = d1 * cos(dot(p, d1)*0.22 + TimeS*1.47) * 0.035
          + d2 * cos(dot(p, d2)*0.51 + TimeS*2.24) * 0.030
          + (d3 * cos(dot(p, d3)*1.30 + TimeS*3.57) * 0.022 + d4 * cos(dot(p, d4)*2.90 + TimeS*5.30) * 0.018) * lowF;
ws *= chop;
float foam = smoothstep(0.78, 0.95, DF_FBM3(p*0.9 + TimeS*0.15 + ws*3.0)) * smoothstep(0.55, 1.0, chop) * FoamAmount;
float3 V = normalize(CamVec);
float fres = pow(1.0 - saturate(dot(V, float3(0.0,0.0,1.0))), 5.0);
Normal = normalize(float3(ws.x, ws.y, sqrt(max(1.0 - dot(ws, ws), 0.05))));
Opacity = saturate(lerp(0.82, 1.0, fres) + foam);
float rough = lerp(0.05 + 0.2*(1.0 - lowF), 0.5, foam);
return float4(lerp(DeepColor, float3(0.7,0.72,0.74), foam), saturate(rough));
