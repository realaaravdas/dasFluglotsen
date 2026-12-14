// Df ground: Mode 0 terrain, 1 pavement, 2 road, 3 marking. Vertex colour = land-cover / pavement tint from DfAirportActor.
// @out float4 BaseColor.rgb Roughness.a
// @extra Normal float3
// @extra Metallic float
// @in WP float3 wp
// @in VC float4 vcolor
// @in NrmWS float3 vnormal
// @in CamPos float3 campos
// @in TimeS float time
// @in Mode float param:0
// @in VCGamma float param:1
// @in TexAmt float param:1
// @in NormalStrength float param:0.8
// @in GrassTile float param:4
// @in AsphTile float param:5
// @in ConcTile float param:6
// @in Wetness float mpc:Wetness
// @in RainI float mpc:RainIntensity
// @in SnowCover float mpc:SnowCover
// @in WaterChop float mpc:WaterChop
// @in TexGrassA tex tex:L1_albedo
// @in TexGrassP tex tex:L1_pbr
// @in TexAsphA tex tex:L0_albedo
// @in TexAsphP tex tex:L0_pbr
// @in TexConcA tex tex:L2_albedo
// @in TexConcP tex tex:L2_pbr
float3 wpm = WP * 0.01;
float2 p = wpm.xy;
float camD = length(WP - CamPos) * 0.01;
float3 vc = pow(max(VC.rgb, float3(0.0,0.0,0.0)), VCGamma);
float lum = DF_LUM(vc);
float3 nws = normalize(NrmWS);
float wet = saturate(Wetness);
float rain = saturate(RainI);
float isTerrain = 1.0 - step(0.5, Mode);
float isMark = step(2.5, Mode);
float isPave = (1.0 - isTerrain) * (1.0 - isMark);
float fineFade = 1.0 - smoothstep(30.0, 220.0, camD);

// ---- textures (anti-tiled albedo, single PBR sample) ----
float2 pr = float2(p.x*0.8660 - p.y*0.5, p.x*0.5 + p.y*0.8660);
float aw = smoothstep(0.35, 0.65, DF_VN(p*0.043 + float2(7.1,3.3)));
float4 gT = lerp(Texture2DSample(TexGrassA, TexGrassASampler, p / GrassTile), Texture2DSample(TexGrassA, TexGrassASampler, pr / (GrassTile*1.37) + 0.31), aw);
float4 aT = lerp(Texture2DSample(TexAsphA, TexAsphASampler, p / AsphTile), Texture2DSample(TexAsphA, TexAsphASampler, pr / (AsphTile*1.37) + 0.31), aw);
float4 cT = lerp(Texture2DSample(TexConcA, TexConcASampler, p / ConcTile), Texture2DSample(TexConcA, TexConcASampler, pr / (ConcTile*1.37) + 0.31), aw);
float4 gP = Texture2DSample(TexGrassP, TexGrassPSampler, p / GrassTile);
float4 aP = Texture2DSample(TexAsphP, TexAsphPSampler, p / AsphTile);
float4 cP = Texture2DSample(TexConcP, TexConcPSampler, p / ConcTile);
float rG = clamp(DF_LUM(gT.rgb) / 0.1262, 0.35, 2.4);
float rA = clamp(DF_LUM(aT.rgb) / 0.1300, 0.35, 2.4);
float rC = clamp(DF_LUM(cT.rgb) / 0.1831, 0.35, 2.4);
float3 chG = gT.rgb / max(DF_LUM(gT.rgb), 0.01);

// ---- terrain ----
float waterM = saturate((vc.b - vc.g*1.15) * 40.0);
float forestM = (1.0 - smoothstep(0.08, 0.11, vc.g)) * (1.0 - waterM);
float farmM = saturate((vc.r - vc.b - 0.05) * 6.0);
float builtM = saturate((lum - 0.15) * 20.0) * (1.0 - farmM);
float bladeAmp = 1.0 - smoothstep(4.0, 45.0, camD);
float blades = DF_VN(p*float2(38.0,38.0) + float2(DF_VN(p*3.1)*4.0, 0.0));
float clump = DF_FBM3(p*0.9);
float patchN = DF_FBM3(p*0.045 + float2(5.2,1.3));
float3 grass = vc;
grass *= lerp(float3(1.0,1.0,1.0), float3(1.28,1.08,0.62), saturate((patchN-0.45)*2.2)*0.55);
grass *= (0.78 + 0.5*clump) * lerp(1.0, 0.8 + 0.4*blades, bladeAmp);
grass *= lerp(1.0, rG, TexAmt) * lerp(float3(1.0,1.0,1.0), chG, 0.22*TexAmt);
float canopy = DF_FBM3(p*0.25 + 11.0);
grass *= lerp(1.0, 0.55 + 0.9*canopy, forestM);
float3 urb = vc * lerp(1.0, rC, TexAmt) * (0.8 + 0.4*DF_FBM3(p*0.12));
float rockM = smoothstep(0.22, 0.42, 1.0 - nws.z) * (1.0 - waterM);
float3 rock = float3(0.13,0.115,0.10) * (0.6 + 0.8*DF_FBM3(p*0.6));
float3 terr = lerp(lerp(grass, urb, builtM), rock, rockM);

// ---- pavement ----
float cw = smoothstep(0.095, 0.125, lum) * (1.0 - smoothstep(0.30, 0.38, lum));
float mw = smoothstep(0.30, 0.38, lum);
float macroA = 0.78 + 0.5*DF_FBM3(p*0.07 + 3.0);
float oil = smoothstep(0.60, 0.78, DF_FBM3(p*0.8 + 19.0));
float crackA = 1.0 - smoothstep(0.0, 0.025, abs(DF_FBM3(p*0.33 + 41.0) - 0.5));
float crackB = 1.0 - smoothstep(0.0, 0.045, abs(DF_FBM3(p*1.3 + 13.0) - 0.5));
float crack = saturate(crackA*0.9 + crackB*0.45) * fineFade;
float3 asph = vc * lerp(1.0, rA, TexAmt) * macroA * (1.0 - 0.45*oil) * (1.0 - 0.5*crack);
float2 slab = float2(6.0, 7.5);
float2 sc = floor(p / slab);
float2 sf = frac(p / slab);
float2 jd = min(sf, float2(1.0,1.0) - sf) * slab;
float joint = (1.0 - smoothstep(0.0, 0.035, min(jd.x, jd.y))) * (1.0 - smoothstep(60.0, 300.0, camD));
float3 conc = vc * lerp(1.0, rC, TexAmt) * (0.9 + 0.2*DF_H21(sc)) * macroA * (1.0 - 0.5*joint) * (1.0 - 0.3*oil) * (1.0 - 0.35*crack);
float3 pave = lerp(lerp(asph, conc, cw), vc, mw);

// ---- markings ----
float chip = smoothstep(0.55, 0.8, DF_FBM3(p*3.0));
float3 mark = vc * (1.0 - 0.45*chip) * (0.88 + 0.12*DF_FBM3(p*1.7));

float3 albedo = terr*isTerrain + pave*isPave + mark*isMark;

// ---- roughness / normal from the PBR textures ----
float4 pp = lerp(lerp(aP, cP, cw), gP, isTerrain);
pp = lerp(pp, float4(0.5,0.5,0.6,1.0), isMark);
float2 nxy = (pp.xy*2.0 - 1.0) * NormalStrength * TexAmt;
float rough = lerp(0.8, pp.z, TexAmt);
rough = lerp(rough, 0.35, oil*isPave*0.6);
rough = lerp(rough, 0.55, isMark);
float metal = mw*0.7*isPave;
rough = lerp(rough, 0.35, mw*isPave);

// ---- wetness, puddles, ripples ----
float puddle = smoothstep(0.52, 0.68, DF_FBM3(p*0.28 + 77.0)) * wet * lerp(1.0, 0.45, isTerrain);
albedo *= lerp(1.0, 0.62, wet*(1.0 - 0.5*isMark)) * lerp(1.0, 0.7, puddle);
rough = lerp(rough, rough*0.55, wet);
rough = lerp(rough, 0.04, puddle);
float2 rp = p * 3.5;
float2 rc = floor(rp);
float2 rf = frac(rp) - DF_H22(rc);
float rph = frac(TimeS*0.8 + DF_H21(rc + 5.0));
float rr = length(rf);
float rw = sin(rr*38.0 - rph*22.0) * (1.0 - rph) * (1.0 - smoothstep(0.0, 0.45, rr));
nxy += (rf / max(rr, 0.001)) * rw * 0.22 * puddle * rain * fineFade;
nxy *= lerp(1.0, 0.25, puddle);

// ---- snow ----
float snowM = saturate(SnowCover) * smoothstep(0.6, 0.9, nws.z) * lerp(1.0, 0.6, isPave) * (1.0 - 0.5*isMark);
snowM *= smoothstep(0.15, 0.5, SnowCover*1.2 + (DF_FBM3(p*0.8) - 0.5));
albedo = lerp(albedo, float3(0.78,0.80,0.84), snowM);
rough = lerp(rough, 0.7, snowM);
nxy *= 1.0 - 0.6*snowM;

// ---- water (terrain cells that the land cover marks as water) ----
float chop = 0.3 + saturate(WaterChop);
float2 d1 = float2(0.80, 0.60);
float2 d2 = float2(-0.40, 0.92);
float2 d3 = float2(0.95, -0.31);
float2 d4 = float2(-0.71, -0.71);
float lowF = 1.0 - smoothstep(60.0, 600.0, camD);
float2 ws = d1 * cos(dot(p, d1)*0.22 + TimeS*1.47) * 0.035
          + d2 * cos(dot(p, d2)*0.51 + TimeS*2.24) * 0.030
          + (d3 * cos(dot(p, d3)*1.30 + TimeS*3.57) * 0.022 + d4 * cos(dot(p, d4)*2.90 + TimeS*5.30) * 0.018) * lowF;
ws *= chop;
float foam = smoothstep(0.78, 0.95, DF_FBM3(p*0.9 + TimeS*0.15)) * smoothstep(0.55, 1.0, chop);
float3 wcol = lerp(float3(0.010,0.032,0.045), float3(0.7,0.72,0.74), foam);
float wr = lerp(0.05 + 0.2*(1.0 - lowF), 0.5, foam);
albedo = lerp(albedo, wcol, waterM*isTerrain);
rough = lerp(rough, wr, waterM*isTerrain);
nxy = lerp(nxy, ws, waterM*isTerrain);
metal = metal * (1.0 - waterM*isTerrain);

Normal = normalize(float3(nxy.x, nxy.y, sqrt(max(1.0 - dot(nxy, nxy), 0.05))));
Metallic = metal;
return float4(albedo, saturate(rough));
