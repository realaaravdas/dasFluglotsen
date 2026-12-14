// Prepended to every Custom node by Tools/look_materials.py. Expression-only macros (a Custom node body cannot hold functions).
#define DF_S(t) ((t)*(t)*(3.0-2.0*(t)))
#define DF_H21(c) frac(sin(dot(fmod((c), float2(251.0,251.0)), float2(12.9898,78.233))) * 43758.5453)
#define DF_H22(c) float2(DF_H21(c), DF_H21((c)+float2(41.7,17.3)))
#define DF_VN(p) lerp(lerp(DF_H21(floor(p)), DF_H21(floor(p)+float2(1.0,0.0)), DF_S(frac(p).x)), lerp(DF_H21(floor(p)+float2(0.0,1.0)), DF_H21(floor(p)+float2(1.0,1.0)), DF_S(frac(p).x)), DF_S(frac(p).y))
#define DF_FBM3(p) ((0.5*DF_VN(p) + 0.25*DF_VN((p)*2.03+float2(17.3,5.1)) + 0.125*DF_VN((p)*4.07+float2(3.7,29.9))) / 0.875)
#define DF_LUM(c) dot((c), float3(0.2126,0.7152,0.0722))
