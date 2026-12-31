in vec2 local;
flat in float extent;
flat in float radius;
flat in vec4 color;
flat in vec2 dash;
uniform float dpi;
out vec4 result;
void main() {
    if (dash.x >= 0.0) {
        float t = clamp(local.x / max(extent, 1e-6), 0.0, 1.0);
        if (mod(dash.x + t * dash.y, 12.0) >= 8.0) discard;
    }
    vec2 d = vec2(local.x - clamp(local.x, 0.0, extent), local.y);
    result = color * clamp(0.5 + (radius - length(d)) * dpi, 0.0, 1.0);
}
