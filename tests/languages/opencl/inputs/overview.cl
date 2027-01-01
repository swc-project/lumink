constant sampler_t edge = CLK_NORMALIZED_COORDS_FALSE |
                          CLK_ADDRESS_CLAMP_TO_EDGE | CLK_FILTER_NEAREST;

kernel void emboss(read_only image2d_t src, write_only image2d_t dst) {
    int2 p = (int2)(get_global_id(0), get_global_id(1));
    if (any(p >= get_image_dim(dst))) return;

    float4 a = read_imagef(src, edge, p);
    float4 b = read_imagef(src, edge, p + (int2)(1, 1));
    // Center the signed difference at 50% gray and preserve α.
    float3 relief = clamp(0.5f + a.xyz - b.xyz, 0.0f, 1.0f);
    write_imagef(dst, p, (float4)(relief, a.w));
}
