in vec2 local;
flat in float extent;
flat in float radius;
flat in vec4 color;
uniform float dpi;
out vec4 result;
void main() {
    vec2 d = vec2(local.x - clamp(local.x, 0.0, extent), local.y);
    result = color * clamp(0.5 + (radius - length(d)) * dpi, 0.0, 1.0);
}
