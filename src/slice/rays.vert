layout(location = 0) in vec3 start;
layout(location = 1) in vec3 end_point;
layout(location = 2) in vec4 tint;
layout(location = 3) in float phase;
uniform mat3 camera;
uniform vec2 to_clip;
uniform vec2 pan;
uniform float zoom;
uniform float dpi;
uniform bool shadow;
out vec2 local;
flat out float extent;
flat out float radius;
flat out vec4 color;
flat out vec2 dash;

void main() {
    vec2 a = (camera * start).xy;
    vec2 b = (camera * end_point).xy;
    vec2 delta = b - a;
    extent = length(delta);
    vec2 axis = delta / max(extent, 1e-6);
    vec2 normal = vec2(-axis.y, axis.x);
    radius = shadow ? 1.5 : 0.75;
    float pad = radius + 0.5 / dpi;
    bool first = (gl_VertexID & 1) == 0;
    local = vec2(first ? -pad : extent + pad, gl_VertexID < 2 ? -pad : pad);
    vec2 p = a + axis * local.x + normal * local.y;
    // Anchor X-mode dashes to the path as the camera turns.
    dash = (shadow || phase < 0.0) ? vec2(-1.0, 0.0) :
        vec2(phase, distance(start, end_point)) * zoom;
    color = shadow ? vec4(0.0, 0.0, 0.0, 125.0 / 255.0) : tint;
    gl_Position = vec4((p + pan) * to_clip, 0.0, 1.0);
}
