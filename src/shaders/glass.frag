in vec2 uv;
out vec4 fragment;
uniform vec2 surface_size;
uniform float radius_px;
uniform float shine;
uniform float light_palette;

void main() {
    vec2 half_size = surface_size * 0.5;
    float radius = min(radius_px, min(half_size.x, half_size.y));
    vec2 q = abs(uv * surface_size - half_size) - half_size + radius;
    float edge = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - radius;
    float coverage = 1.0 - smoothstep(-1.0, 0.0, edge);
    float y_top = 1.0 - smoothstep(0.0, 0.23, uv.y);
    float glint = (0.25 + 0.75 * (1.0 - uv.x) * (1.0 - uv.x)) *
        exp(-max(-edge, 0.0) * 0.75) * y_top;
    float band = 1.0 - smoothstep(0.0, 0.4, abs(uv.x + 0.58 * uv.y - 0.56));
    float reflection = band * band * (1.0 - uv.y) * 0.06;
    float shade = smoothstep(0.62, 1.0, uv.y) * mix(0.085, 0.065, light_palette);
    float energy = glint * mix(0.24, 0.15, light_palette) + reflection - shade;
    float alpha = abs(energy) * coverage * (0.35 + 0.65 * shine);
    // egui uses premultiplied alpha. No texture or framebuffer samples.
    fragment = vec4(vec3(energy > 0.0 ? alpha : 0.0), alpha);
}
