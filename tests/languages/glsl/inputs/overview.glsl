#version 450 core
layout(binding = 0) uniform sampler2D heights;
layout(std140, binding = 1) uniform Contours {
    vec3 ink;
    float interval;
} style;

layout(location = 0) in vec2 uv;
layout(location = 0) out vec4 color;

void main() {
    float level = texture(heights, uv).r / style.interval;
    // Use the local gradient to convert Δlevel to screen pixels.
    float gap = abs(fract(level + 0.5) - 0.5);
    float pixels = gap / max(fwidth(level), 1e-5);
    if (pixels >= 1.0) discard;
    color = vec4(style.ink, 1.0 - smoothstep(0.0, 1.0, pixels));
}
