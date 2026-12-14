// Df aircraft paint: texture * tint, clear coat, mild weathering. Override TexBase with the GLB's embedded base-colour texture.
// @out float4 BaseColor.rgb Roughness.a
// @extra Metallic float
// @extra ClearCoat float
// @extra ClearCoatRough float
// @in WP float3 wp
// @in UV0 float2 uv
// @in TexBase tex tex:white
// @in PaintTint float3 vec:1,1,1
// @in MetallicAmt float param:0.15
// @in PaintRough float param:0.32
// @in ClearCoatAmt float param:1
// @in ClearCoatRoughAmt float param:0.05
// @in DirtAmount float param:0.25
// @in Wetness float mpc:Wetness
float3 texC = Texture2DSample(TexBase, TexBaseSampler, UV0).rgb;
float2 p = WP.xy * 0.01;
float grime = DF_FBM3(float2(p.x*0.8, p.y*0.8 + WP.z*0.02)) ;
float streak = DF_VN(float2(WP.x*0.05, WP.z*0.9) + 7.0);
float dirt = DirtAmount * (0.35*smoothstep(0.45, 0.85, grime) + 0.5*smoothstep(0.6, 0.95, streak));
float3 albedo = texC * PaintTint * (1.0 - 0.45*dirt);
Metallic = MetallicAmt;
ClearCoat = ClearCoatAmt * (1.0 - 0.7*dirt);
ClearCoatRough = ClearCoatRoughAmt + 0.15*saturate(Wetness)*0.0;
return float4(albedo, saturate(PaintRough + 0.3*dirt));
