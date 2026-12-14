// Df building: facade window grid from world position + vertex normal, interior-mapped litW windows, roofs.
// @out float4 BaseColor.rgb Roughness.a
// @extra Normal float3
// @extra Metallic float
// @extra Emissive float3
// @extra Spec float
// @in WP float3 wp
// @in VC float4 vcolor
// @in NrmWS float3 vnormal
// @in CamVec float3 camvec
// @in CamPos float3 campos
// @in VCGamma float param:1
// @in TexAmt float param:1
// @in FloorHeight float param:3.6
// @in BayWidth float param:3.0
// @in WindowAmount float param:1
// @in InteriorNits float param:6
// @in Wetness float mpc:Wetness
// @in SnowCover float mpc:SnowCover
// @in BuildingLit float mpc:BuildingLit
// @in TexConcA tex tex:L2_albedo
// @in TexRoofA tex tex:L9_albedo
float3 n = normalize(NrmWS);
float isRoof = smoothstep(0.55, 0.8, n.z);
float3 vc = pow(max(VC.rgb, float3(0.0,0.0,0.0)), VCGamma);
float3 wpm = WP * 0.01;
float2 tdir = normalize(float2(-n.y, n.x) + float2(0.0001, 0.0));
float u = dot(wpm.xy, tdir);
float v = wpm.z;
float bid = DF_H21(floor(vc.rg*251.0) + floor(vc.b*97.0));
float floorH = FloorHeight * (0.9 + 0.3*frac(bid*7.7));
float bayW = BayWidth * (0.85 + 0.4*frac(bid*3.1));
float2 cell = float2(u / bayW, v / floorH);
float2 cid = floor(cell);
float2 cf = frac(cell);
float curtain = smoothstep(0.03, 0.07, vc.b - vc.r);
float hangar = (1.0 - smoothstep(0.31, 0.33, DF_LUM(vc))) * (1.0 - curtain);
float2 lo = lerp(float2(0.14,0.22), float2(0.03,0.10), curtain);
float2 hi = lerp(float2(0.86,0.80), float2(0.97,0.92), curtain);
float2 inside = step(lo, cf) * step(cf, hi);
float rnd = DF_H21(cid + bid*97.0);
float win = inside.x * inside.y * (1.0 - isRoof) * WindowAmount;
win *= 1.0 - hangar * step(0.15, rnd) * 1.0;
float fm = min(min(cf.x - lo.x, hi.x - cf.x) * bayW, min(cf.y - lo.y, hi.y - cf.y) * floorH);
float frameM = (1.0 - smoothstep(0.04, 0.09, fm)) * win;

// wall
float4 cT = Texture2DSample(TexConcA, TexConcASampler, float2(u, -v) / 3.0);
float rC = clamp(DF_LUM(cT.rgb) / 0.1831, 0.4, 2.2);
float3 wall = vc * lerp(1.0, rC, TexAmt*0.7) * (0.92 + 0.16*DF_VN(float2(u, v)*0.35 + bid*50.0));
float streak = DF_VN(float2(u*6.0, v*0.25) + bid*10.0);
wall *= 1.0 - 0.25*smoothstep(0.55, 0.9, streak)*(1.0 - cf.y);

// roof
float2 rpos = wpm.xy;
float4 rT = Texture2DSample(TexRoofA, TexRoofASampler, rpos / 2.0);
float rR = clamp(DF_LUM(rT.rgb) / 0.1134, 0.4, 2.2);
float seam = (1.0 - smoothstep(0.0, 0.03, min(frac(rpos.x/1.2), 1.0 - frac(rpos.x/1.2)) * 1.2)) * 0.25;
float3 roof = vc * (0.8 + 0.4*DF_FBM3(rpos*0.5)) * lerp(1.0, rR, TexAmt*0.6) * (1.0 - seam) * (0.9 + 0.2*DF_VN(rpos*45.0));
roof = lerp(roof, float3(0.75,0.78,0.82), saturate(SnowCover) * smoothstep(0.15, 0.5, SnowCover*1.2 + DF_FBM3(rpos*0.4) - 0.5));

float3 albedo = lerp(wall, roof, isRoof);
albedo = lerp(albedo, float3(0.06,0.07,0.075), frameM*0.9);
albedo = lerp(albedo, float3(0.012,0.016,0.02), win*(1.0 - frameM));
float wetK = saturate(Wetness);
albedo *= lerp(1.0, 0.75, wetK*(1.0 - win));

// interior mapping for the litW windows
float3 V = normalize(CamVec);
float vt = dot(V.xy, tdir);
float vn = max(dot(V, n), 0.12);
float D = 3.5 + 2.0*frac(rnd*5.7);
float2 hit = float2(u, v) - float2(vt, V.z) / vn * D;
float2 hc = floor(hit / float2(bayW, floorH));
float roomPat = DF_H21(hc*1.7 + rnd*13.0);
float litW = step(rnd, saturate(BuildingLit));
float3 warm = lerp(float3(1.0,0.78,0.52), float3(0.7,0.85,1.0), step(0.78, frac(rnd*9.1)));
Emissive = warm * litW * (0.35 + 0.65*roomPat) * InteriorNits * win * (1.0 - frameM);

float rough = lerp(0.85, 0.9, isRoof);
rough = lerp(rough, 0.05, win*(1.0 - frameM));
rough = lerp(rough, 0.35, frameM);
rough = lerp(rough, rough*0.6, wetK);
Metallic = frameM * 0.6;
Spec = lerp(0.4, 0.6, win);
Normal = float3(0.0, 0.0, 1.0);
return float4(albedo, saturate(rough));
