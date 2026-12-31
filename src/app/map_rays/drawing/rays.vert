layout(location = 0) in vec3 start;
layout(location = 1) in vec3 end_point;
layout(location = 2) in vec4 tint;
uniform mat3 camera;
uniform bool station;
uniform mat4 projection;
uniform vec2 pixel_to_clip;
uniform float width;
uniform float dpi;
out vec2 local;
flat out float radius;
flat out vec4 color;
// Clip the centre line before the perspective divide. A station ray can
// cross the near plane even when it starts exactly at the viewport centre.
bool clip_station(inout vec4 a, inout vec4 b) {
    float lo = 0.0, hi = 1.0;
    for (int i = 0; i < 3; ++i) {
        for (int j = -1; j <= 1; j += 2) {
            float u = a.w + float(j) * a[i];
            float v = b.w + float(j) * b[i];
            if (u < 0.0 && v < 0.0) return false;
            if (u < 0.0) lo = max(lo, u / (u - v));
            if (v < 0.0) hi = min(hi, u / (u - v));
        }
    }
    if (lo > hi) return false;
    vec4 first = mix(a, b, lo);
    b = mix(a, b, hi);
    a = first;
    return true;
}

void main() {
    // Station space includes the origin as a valid endpoint.
    bool dot_marker = station ? end_point.z < -1e20 : all(equal(end_point, vec3(0.0)));
    vec3 a, b;
    if (station) {
        vec4 u = projection * vec4(start, 1.0);
        vec4 v = dot_marker ? u : projection * vec4(end_point, 1.0);
        if (!clip_station(u, v)) {
            gl_Position = vec4(2.0, 2.0, 0.0, 1.0);
            return;
        }
        a = vec3(u.xy / u.w / pixel_to_clip, 1.0);
        b = vec3(v.xy / v.w / pixel_to_clip, 1.0);
    } else {
        a = camera * start;
        b = dot_marker ? a : camera * end_point;
        if (max(a.z, b.z) < 0.0) {
            gl_Position = vec4(2.0, 2.0, 0.0, 1.0);
            return;
        }
        if (a.z < 0.0) a.xy = mix(a.xy, b.xy, a.z / (a.z - b.z));
        if (b.z < 0.0) b.xy = mix(b.xy, a.xy, b.z / (b.z - a.z));
    }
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
