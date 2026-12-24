// A pane of glass. pane.wgsl holds the same for Direct3D and Metal: change both.
uniform sampler2D u_sharp;
uniform sampler2D u_soft;
uniform vec4 u[8];
out vec4 color;

#define RECT u[0]
#define RADIUS u[1].x
#define BEND u[1].y
#define BAND u[1].z
#define SPLIT u[1].w
#define TINT u[2]
#define EDGE u[3]
#define SHINE u[4].x
#define OPACITY u[4].y
#define SATURATION u[4].z
#define CLEAR u[4].w
#define SHADOW u[5].x
#define REACH u[5].y
#define DROP u[5].z
#define UNIT u[5].w
#define POINTER u[6].xyz
#define HEIGHT u[6].w
#define TEXEL u[7].xy
#define ONLY_SHADOW u[7].z

// OpenGL counts rows from the bottom.
vec2 uv(vec2 p) { return vec2(p.x, HEIGHT - p.y) * TEXEL; }

float outside(vec2 p, vec2 h) {
    vec2 q = abs(p) - h + RADIUS;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - RADIUS;
}

vec2 outward(vec2 p, vec2 h) {
    vec2 q = abs(p) - h + RADIUS;
    vec2 s = vec2(p.x < 0.0 ? -1.0 : 1.0, p.y < 0.0 ? -1.0 : 1.0);
    if (q.x > 0.0 && q.y > 0.0) return normalize(q) * s;
    return q.x > q.y ? vec2(s.x, 0.0) : vec2(0.0, s.y);
}

vec4 seen(vec2 p, float soft) {
    vec2 at = uv(p);
    return mix(texture(u_sharp, at), texture(u_soft, at), soft);
}

vec4 lighten(vec4 c, float k) { return mix(c, vec4(1.0), clamp(k, 0.0, 1.0)); }

float noise(vec2 p) {
    return fract(52.9829189 * fract(dot(p, vec2(0.06711056, 0.00583715)))) - 0.5;
}

void main() {
    vec2 at = vec2(gl_FragCoord.x, HEIGHT - gl_FragCoord.y);
    vec4 here = texture(u_sharp, uv(at));
    vec2 h = RECT.zw * 0.5;
    vec2 p = at - RECT.xy - h;
    float d = outside(p, h);

    // The shadows of a whole group are blended into the frame before its first pane is drawn,
    // so that no shadow falls on a neighbour.
    float fade = 1.0 - smoothstep(-0.5, 1.0, outside(p - vec2(0.0, DROP), h) / REACH);
    float dark = SHADOW * fade * fade;
    if (ONLY_SHADOW > 0.5) {
        color = vec4(0.0, 0.0, 0.0, dark * OPACITY);
        return;
    }
    vec4 below = mix(here, vec4(0.0, 0.0, 0.0, 1.0), dark);
    float cover = clamp(0.5 - d, 0.0, 1.0);
    if (cover <= 0.0) discard;

    vec2 n = outward(p, h);
    float depth = max(-d, 0.0);
    float t = clamp(depth / BAND, 0.0, 1.0);
    float slope = 1.0 - sqrt(t * (2.0 - t));

    float soft = 1.0 - CLEAR * slope;
    vec2 bend = -n * BEND * slope;
    vec4 c = seen(at + bend, soft);
    if (SPLIT > 0.0 && slope > 0.01) {
        c.r = seen(at + bend * (1.0 + SPLIT), soft).r;
        c.b = seen(at + bend * (1.0 - SPLIT), soft).b;
    }
    float grey = dot(c.rgb, vec3(0.2126, 0.7152, 0.0722));
    c.rgb = clamp(mix(vec3(grey), c.rgb, SATURATION), 0.0, 1.0);
    c = mix(c, vec4(TINT.rgb, 1.0), TINT.a);

    // Light comes from above, slightly from the left. The far rim answers it.
    float facing = dot(n, normalize(vec2(-0.42, -0.9)));
    float lit = 0.62 * pow(max(facing, 0.0), 2.0) + 0.26 * pow(max(-facing, 0.0), 3.0);
    float near = POINTER.z * exp(-dot(at - POINTER.xy, at - POINTER.xy) / pow(70.0 * UNIT, 2.0));
    float line = clamp(1.0 - abs(depth - 0.5 * UNIT) / (0.75 * UNIT), 0.0, 1.0);
    c = lighten(c, SHINE * 0.05 * (0.5 - 0.5 * p.y / h.y));
    c = lighten(c, SHINE * slope * slope * (0.05 + 0.20 * lit + 0.10 * near));
    c = mix(c, vec4(EDGE.rgb, 1.0), EDGE.a * line);
    c = lighten(c, SHINE * line * (lit + 0.45 * near));
    c.rgb += noise(gl_FragCoord.xy) / 255.0;

    color = mix(here, mix(below, c, cover), OPACITY);
}
