// CCTV (F-CCTV-03): distorted sample UV. Mode 0/1/2 = R/G/B (chroma split), 3..6 = soft-lens neighbours.
// @out float2
// @in UV0 float2 uv
// @in TimeS float time
// @in Seed float param:0.3
// @in Mode float const
// @in PixelSize float2 vec2:0.000520833,0.000925926
float t = TimeS;
float sd = frac(Seed) * 10.0;
float2 c = UV0 * 2.0 - 1.0;
float2 cs = c * float2(0.62, 1.0);
float r2 = dot(cs, cs);
c *= (1.0 + 0.085 * r2);
float2 uv = c * 0.5 + 0.5;
uv.x += sin(uv.y * 47.0 + 2.3 * t + sd) * 0.0005 + (DF_H21(float2(floor(uv.y * 1080.0), floor(t * 24.0) + sd)) - 0.5) * 0.0032;
float bar = frac(0.045 * t + 0.037 * sd);
uv.x += (1.0 - smoothstep(0.0, 0.055, abs(uv.y - bar))) * 0.012;
float period = 9.0 + 1.7 * sd;
float burst = step(frac(t / period), 0.035);
uv.x += (DF_H21(float2(floor(uv.y * 22.0), floor(t * 18.0))) - 0.5) * 0.08 * burst;
float ca = 0.0011 + 0.0012 * r2 + 0.006 * burst;
if (Mode < 0.5) { uv.x += ca * c.x; }
else if (Mode < 1.5) { }
else if (Mode < 2.5) { uv.x -= ca * c.x; }
else if (Mode < 3.5) { uv += float2(PixelSize.x * 1.4, 0.0); }
else if (Mode < 4.5) { uv -= float2(PixelSize.x * 1.4, 0.0); }
else if (Mode < 5.5) { uv += float2(0.0, PixelSize.y * 1.4); }
else { uv -= float2(0.0, PixelSize.y * 1.4); }
return uv;
