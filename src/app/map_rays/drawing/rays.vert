layout(location = 0) in vec3 start;
layout(location = 1) in vec3 end_point;
layout(location = 2) in vec4 tint;
uniform mat3 camera;
uniform float pixel_to_clip;
uniform float width;
uniform float dpi;
out vec2 local;
flat out float radius;
flat out vec4 color;
void main() {
    bool dot_marker = all(equal(end_point, vec3(0.0)));
    vec3 a = camera * start;
    vec3 b = dot_marker ? a : camera * end_point;
    if (max(a.z, b.z) < 0.0) {
        gl_Position = vec4(2.0, 2.0, 0.0, 1.0);
        return;
    }
    if (a.z < 0.0) a.xy = mix(a.xy, b.xy, a.z / (a.z - b.z));
    if (b.z < 0.0) b.xy = mix(b.xy, a.xy, b.z / (b.z - a.z));
    vec2 side = vec2((gl_VertexID == 0 || gl_VertexID == 2) ? -1.0 : 1.0,
                     (gl_VertexID < 2) ? -1.0 : 1.0);
    vec2 p;
    if (dot_marker) {
        radius = -(width + 1.5) * dpi;
        local = side * (0.5 - radius);
        p = a.xy + local;
    } else {
        vec2 d = b.xy - a.xy;
        vec2 normal = vec2(-d.y, d.x) * inversesqrt(max(dot(d,d), 1e-12));
        radius = 0.5 * width * dpi;
        local = vec2(0.0, side.y * (radius + 0.5));
        p = (side.x < 0.0 ? a.xy : b.xy) + normal * local.y;
    }
    color = tint;
    gl_Position = vec4(p * pixel_to_clip, 0.0, 1.0);
}
