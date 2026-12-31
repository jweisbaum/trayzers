layout(location = 0) in vec3 start;
layout(location = 1) in vec3 end_point;
layout(location = 2) in vec4 tint;
layout(location = 3) in float width;
uniform mat3 camera;
uniform vec2 to_clip;
uniform vec2 pan;
uniform float dpi;
out vec2 local;
flat out float extent;
flat out float radius;
flat out vec4 color;

void main() {
    vec2 a = (camera * start).xy;
    vec2 delta = (camera * end_point).xy - a;
    extent = length(delta);
    vec2 axis = extent < 1e-6 ? vec2(1.,0.) : delta / extent;
    vec2 normal = vec2(-axis.y, axis.x);
    radius = width * 0.5;
    float pad = radius + 0.5 / dpi;
    local = vec2((gl_VertexID & 1) == 0 ? -pad : extent + pad, gl_VertexID < 2 ? -pad : pad);
    vec2 p = a + axis * local.x + normal * local.y;
    color = tint;
    gl_Position = vec4((p + pan) * to_clip, 0.0, 1.0);
}
