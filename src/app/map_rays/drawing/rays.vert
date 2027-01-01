layout(location = 0) in vec3 start;
layout(location = 1) in vec3 end_point;
layout(location = 2) in vec4 tint;
uniform mat3 camera;
uniform float globe_radius;
uniform bool station;
uniform mat4 projection;
uniform vec2 pixel_to_clip;
uniform float width;
uniform float dpi;
out vec2 local;
out vec3 globe_position;
flat out float radius;
out vec4 color;

// A soft light fixed above the viewer's left shoulder. Use the true
// position on the arc, including points outside the projected Earth.
float globe_light(vec3 p) {
    float r = length(p);
    vec3 n = p / r;
    float diffuse = max(dot(n, vec3(-0.36, 0.44, 0.82)), 0.0);
    float light = 0.50 + 0.26 * max(n.z, 0.0) + 0.32 * diffuse;
    // Lift the crests relative to the feet of the rays over the first ~320 km.
    return min(1.0, light * (0.85 + 0.15 * clamp((r - 1.0) * 20.0, 0.0, 1.0)));
}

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
    globe_position = vec3(0.0, 0.0, 1.0);
    color = tint;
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
        bool raised = globe_radius > 0.0 && !dot_marker;
        float r2 = globe_radius * globe_radius;
        if (max(a.z, b.z) < 0.0 && (!raised || max(dot(a.xy, a.xy), dot(b.xy, b.xy)) < r2)) {
            gl_Position = vec4(2.0, 2.0, 0.0, 1.0);
            return;
        }
        if (raised) {
            // Interpolate the trajectory centre line in Earth radii across
            // the strip. High samples can clear the rim on the far side.
            vec3 p = (gl_VertexID == 0 || gl_VertexID == 2) ? a : b;
            globe_position = vec3(p.xy / globe_radius, p.z);
            color.rgb *= globe_light(globe_position);
        } else {
            if (a.z < 0.0) a.xy = mix(a.xy, b.xy, a.z / (a.z - b.z));
            if (b.z < 0.0) b.xy = mix(b.xy, a.xy, b.z / (b.z - a.z));
        }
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
    gl_Position = vec4(p * pixel_to_clip, 0.0, 1.0);
}
