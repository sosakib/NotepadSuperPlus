// A pane of glass. pane.wgsl holds the same for Direct3D and Metal: change both.
uniform sampler2D u_sharp;
uniform sampler2D u_soft;
uniform vec4 u[11];
out vec4 color;

#define RECT u[0]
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
#define LAMP u[6].xy
#define GLOW u[6].z
#define HEIGHT u[6].w
#define TEXEL u[7].xy
#define ONLY_SHADOW u[7].z
#define CORNER u[8].xy
#define POWER u[8].z
#define RIM u[9].rgb
#define HOT u[10].rgb

// OpenGL counts rows from the bottom.
vec2 uv(vec2 p) { return vec2(p.x, HEIGHT - p.y) * TEXEL; }

// The corners are parts of a superellipse (corner.rs), so that light runs round them without a
// kink. This is where a point stands in its corner, and how the outline grows from there.
vec3 around(vec2 e) {
    float f = max(pow(pow(e.x, POWER) + pow(e.y, POWER), 1.0 / POWER), 1e-4);
    return vec3(pow(e / f, vec2(POWER - 1.0)) / CORNER, f);
}

float outside(vec2 p, vec2 h) {
    vec2 q = abs(p) - h + CORNER;
    if (q.x > 0.0 && q.y > 0.0) {
        vec3 a = around(q / CORNER);
        return (a.z - 1.0) / length(a.xy);
    }
    return max(q.x - CORNER.x, q.y - CORNER.y);
}

vec2 outward(vec2 p, vec2 h) {
    vec2 q = abs(p) - h + CORNER;
    vec2 s = vec2(p.x < 0.0 ? -1.0 : 1.0, p.y < 0.0 ? -1.0 : 1.0);
    if (q.x > 0.0 && q.y > 0.0) return normalize(around(q / CORNER).xy) * s;
    return q.x - CORNER.x > q.y - CORNER.y ? vec2(s.x, 0.0) : vec2(0.0, s.y);
}

vec4 seen(vec2 p, float soft) {
    vec2 at = uv(p);
    return mix(texture(u_sharp, at), texture(u_soft, at), soft);
}

vec4 lighten(vec4 c, vec3 light, float k) {
    return mix(c, vec4(light, 1.0), clamp(k, 0.0, 1.0));
}

// How strongly the lamp lights a point of the pane, and how strongly the opposite side answers.
// lib.rs has the same as `lit`.
vec2 lit(vec2 p, vec2 h) {
    vec2 near = clamp(LAMP - RECT.xy - h, -h, h);
    float reach = 0.7 * (h.x + h.y);
    return exp(-vec2(dot(p - near, p - near), dot(p + near, p + near)) / (reach * reach));
}

// What spills over the rim: how much light there is this far away from it.
float spill(float d, vec2 l) {
    return GLOW * exp(-d / (6.0 * UNIT)) * (0.04 + 0.34 * l.x * l.x + 0.12 * l.y * l.y);
}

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
    vec2 l = lit(p, h);
    if (ONLY_SHADOW > 0.5) {
        // Light lies over the shadow.
        float light = spill(max(d, 0.0), l) * 0.7;
        color = vec4(RIM * light, light + dark * (1.0 - light)) * OPACITY;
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

    // As much of each pixel as the line covers, so that it is even on a curve as well.
    float line = clamp(max(0.75 * UNIT, 1.0) + d + 0.5, 0.0, 1.0);
    vec3 rim = mix(RIM, HOT, l.x * l.x);
    c = lighten(c, vec3(1.0), SHINE * 0.05 * (0.5 - 0.5 * p.y / h.y));
    c = lighten(c, RIM, SHINE * spill(depth, l));
    c = mix(c, vec4(EDGE.rgb, 1.0), EDGE.a * line);
    c = lighten(c, rim, SHINE * line * (0.10 + 0.85 * l.x * l.x + 0.42 * l.y * l.y));
    c.rgb += noise(gl_FragCoord.xy) / 255.0;

    color = mix(here, mix(below, c, cover), OPACITY);
}
