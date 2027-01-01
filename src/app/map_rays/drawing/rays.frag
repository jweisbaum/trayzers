in vec2 local;
in vec3 globe_position;
flat in float radius;
in vec4 color;
uniform float dpi;
uniform float opacity;
uniform float globe_radius;
out vec4 result;
void main() {
    if (globe_position.z < 0.0 && dot(globe_position.xy, globe_position.xy) < 1.0) discard;
    if (radius < 0.0) {
        float edge = 0.5 - radius - length(local);
        // Match the CPU marker's colored disc over a larger black disc.
        float outline = opacity * clamp(edge, 0.0, 1.0);
        vec4 fill = color * (opacity * clamp(edge - 0.85 * dpi, 0.0, 1.0));
        result = vec4(fill.rgb, fill.a + (1.0 - fill.a) * outline);
    } else {
        float aa = clamp(radius + 0.5 - abs(local.y), 0.0, min(2.0 * radius, 1.0));
        result = color * (opacity * aa);
        if (globe_radius > 0.0) {
            // Darken the edges of a stroke so adjacent rays remain distinct.
            float edge = min(abs(local.y) / max(radius, 1.0), 1.0);
            result.rgb *= 1.0 - 0.21 * edge * edge;
        }
    }
}
