// Df night sky: stars, milky-way band, moon disc, aurora. Additive unlit dome following the camera.
// @out float4 Emissive.rgb
// @in WP float3 wp
// @in CamPos float3 campos
// @in TimeS float time
// @in NightFactor float mpc:NightFactor
// @in Overcast float mpc:Overcast
// @in Aurora float mpc:AuroraStrength
// @in StarNits float param:25
// @in MoonNits float param:300
// @in MoonSize float param:0.02
// @in MoonDir float3 vec:0.45,0.45,0.55
float3 d = normalize(WP - CamPos);
float3 ad = abs(d);
float2 fc = d.xy / max(ad.z, 0.001);
float fid = (d.z > 0.0) ? 5.0 : 6.0;
if (ad.x > ad.y && ad.x > ad.z) { fc = d.yz / ad.x; fid = (d.x > 0.0) ? 1.0 : 2.0; }
else if (ad.y > ad.z) { fc = d.xz / ad.y; fid = (d.y > 0.0) ? 3.0 : 4.0; }
float2 gp = fc * 220.0 + fid * 37.0;
float2 gi = floor(gp);
float2 gf = frac(gp);
float present = step(0.93, DF_H21(gi));
float2 sp = DF_H22(gi + 3.0) * 0.6 + 0.2;
float sd = length(gf - sp);
float mag = DF_H21(gi + 9.0);
float twinkle = 1.0 + 0.25*sin(TimeS*3.0 + mag*40.0);
float star = present * smoothstep(0.14, 0.0, sd) * (0.15 + pow(mag, 4.0)*3.0) * twinkle;
float3 starCol = lerp(float3(1.0,0.85,0.7), float3(0.7,0.85,1.0), DF_H21(gi + 21.0)) * star;
float3 gal = normalize(float3(0.3, 0.5, 0.8));
float band = exp(-pow(dot(d, gal), 2.0) * 18.0);
float3 milky = band * (0.04 + 0.12*DF_FBM3(fc*14.0 + fid*5.0)) * float3(0.7,0.8,1.0);
float hz = smoothstep(0.0, 0.25, d.z);
float nf = smoothstep(0.35, 0.95, saturate(NightFactor));
float clearK = 1.0 - saturate(Overcast);
float3 col = (starCol + milky) * StarNits * 0.1 * nf * hz * clearK;
float3 md = normalize(MoonDir);
float ang = length(cross(d, md));
float onSide = step(0.0, dot(d, md));
float disc = smoothstep(MoonSize, MoonSize*0.85, ang) * onSide;
float halo = exp(-ang*45.0) * onSide;
col += (disc * MoonNits * float3(0.85,0.9,1.0) + halo * MoonNits * 0.01 * float3(0.6,0.7,1.0)) * nf * clearK * smoothstep(-0.05, 0.1, d.z);
float2 ap = float2(atan2(d.x, -d.y), d.z);
float av = DF_FBM3(float2(ap.x*6.0 + TimeS*0.05, TimeS*0.03));
float ray = DF_VN(float2(ap.x*60.0, TimeS*0.2));
float prof = smoothstep(0.08, 0.3, d.z) * (1.0 - smoothstep(0.5, 0.9, d.z));
float3 acol = lerp(float3(0.1,1.0,0.35), float3(0.55,0.2,0.9), smoothstep(0.35, 0.8, d.z));
col += acol * saturate(Aurora) * av*av * (0.4 + 0.6*ray) * prof * smoothstep(-0.3, 0.4, -d.y) * 6.0 * nf * clearK;
return float4(col, 1.0);
