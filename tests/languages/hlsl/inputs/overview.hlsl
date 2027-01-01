#define FLIP_X 0x01u
Texture2D<float4> atlas : register(t0);
SamplerState nearest : register(s0);

struct Fragment {
    float2 uv : TEXCOORD0;
    nointerpolation uint flags : TEXCOORD1;
    float4 tint : COLOR0;
};

float4 main(Fragment pixel, bool isFrontFace : SV_IsFrontFace) : SV_Target0 {
    if (!isFrontFace) return float4(0, 0, 0, 0);
    float2 uv = pixel.uv;
    uv.x = (pixel.flags & FLIP_X) ? 1.0f - uv.x : uv.x;
    float4 texel = atlas.Sample(nearest, uv) * pixel.tint;
    // Cut out transparent texels before writing depth.
    clip(texel.a - 0.5f);
    return texel;
}
