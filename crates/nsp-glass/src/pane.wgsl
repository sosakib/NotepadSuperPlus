// A pane of glass. pane.frag holds the same for OpenGL: change both.

// The corners are parts of a superellipse (corner.rs), so that light runs round them without a
// kink. This is where a point stands in its corner, and how the outline grows from there.
fn around(e: vec2f) -> vec3f {
    let power = u[8].z;
    let f = max(pow(pow(e.x, power) + pow(e.y, power), 1.0 / power), 1e-4);
    return vec3f(pow(e / f, vec2f(power - 1.0)) / u[8].xy, f);
}

fn outside(p: vec2f, h: vec2f) -> f32 {
    let q = abs(p) - h + u[8].xy;
    if q.x > 0.0 && q.y > 0.0 {
        let a = around(q / u[8].xy);
        return (a.z - 1.0) / length(a.xy);
    }
    return max(q.x - u[8].x, q.y - u[8].y);
}

fn outward(p: vec2f, h: vec2f) -> vec2f {
    let q = abs(p) - h + u[8].xy;
    let s = select(vec2f(1.0), vec2f(-1.0), p < vec2f(0.0));
    if q.x > 0.0 && q.y > 0.0 {
        return normalize(around(q / u[8].xy).xy) * s;
    }
    if q.x - u[8].x > q.y - u[8].y {
        return vec2f(s.x, 0.0);
    }
    return vec2f(0.0, s.y);
}

fn seen(p: vec2f, softness: f32) -> vec4f {
    let at = p * u[7].xy;
    let a = textureSampleLevel(sharp, linear, at, 0.0);
    let b = textureSampleLevel(soft, linear, at, 0.0);
    return mix(a, b, softness);
}

fn lighten(c: vec4f, light: vec3f, k: f32) -> vec4f {
    return mix(c, vec4f(light, 1.0), clamp(k, 0.0, 1.0));
}

// How strongly the lamp lights a point of the pane, and how strongly the opposite side answers.
// lib.rs has the same as `lit`.
fn lit(p: vec2f, h: vec2f) -> vec2f {
    let near = clamp(u[6].xy - u[0].xy - h, -h, h);
    let reach = 0.7 * (h.x + h.y);
    return exp(-vec2f(dot(p - near, p - near), dot(p + near, p + near)) / (reach * reach));
}

// What spills over the rim: how much light there is this far away from it.
fn spill(d: f32, l: vec2f) -> f32 {
    return u[6].z * exp(-d / (6.0 * u[5].w)) * (0.04 + 0.34 * l.x * l.x + 0.12 * l.y * l.y);
}

fn noise(p: vec2f) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2f(0.06711056, 0.00583715)))) - 0.5;
}

fn darkness(p: vec2f, h: vec2f) -> f32 {
    let d = outside(p - vec2f(0.0, u[5].z), h);
    let fade = 1.0 - smoothstep(-0.5, 1.0, d / u[5].y);
    return u[5].x * fade * fade;
}

// The shadows of a whole group are blended into the frame before its first pane is drawn, so
// that no shadow falls on a neighbour.
@fragment
fn shadow(@builtin(position) place: vec4f) -> @location(0) vec4f {
    let h = u[0].zw * 0.5;
    let p = place.xy - u[0].xy - h;
    // Light lies over the shadow.
    let light = spill(max(outside(p, h), 0.0), lit(p, h)) * 0.7;
    let dark = darkness(p, h) * (1.0 - light);
    return vec4f(u[9].rgb * light, light + dark) * u[4].y;
}

@fragment
fn pane(@builtin(position) place: vec4f) -> @location(0) vec4f {
    let rect = u[0];
    let bend_by = u[1].y;
    let band = u[1].z;
    let split = u[1].w;
    let tint = u[2];
    let edge = u[3];
    let shine = u[4].x;
    let opacity = u[4].y;
    let saturation = u[4].z;
    let clear = u[4].w;
    let unit = u[5].w;

    let at = place.xy;
    let here = textureSampleLevel(sharp, linear, at * u[7].xy, 0.0);
    let h = rect.zw * 0.5;
    let p = at - rect.xy - h;
    let d = outside(p, h);

    let below = mix(here, vec4f(0.0, 0.0, 0.0, 1.0), darkness(p, h));
    let cover = clamp(0.5 - d, 0.0, 1.0);
    if cover <= 0.0 {
        discard;
    }

    let n = outward(p, h);
    let depth = max(-d, 0.0);
    let t = clamp(depth / band, 0.0, 1.0);
    let slope = 1.0 - sqrt(t * (2.0 - t));

    let softness = 1.0 - clear * slope;
    let bend = -n * bend_by * slope;
    var c = seen(at + bend, softness);
    if split > 0.0 && slope > 0.01 {
        c.r = seen(at + bend * (1.0 + split), softness).r;
        c.b = seen(at + bend * (1.0 - split), softness).b;
    }
    let grey = dot(c.rgb, vec3f(0.2126, 0.7152, 0.0722));
    c = vec4f(clamp(mix(vec3f(grey), c.rgb, saturation), vec3f(0.0), vec3f(1.0)), c.a);
    c = mix(c, vec4f(tint.rgb, 1.0), tint.a);

    let l = lit(p, h);
    // As much of each pixel as the line covers, so that it is even on a curve as well.
    let line = clamp(max(0.75 * unit, 1.0) + d + 0.5, 0.0, 1.0);
    let rim = mix(u[9].rgb, u[10].rgb, l.x * l.x);
    c = lighten(c, vec3f(1.0), shine * 0.05 * (0.5 - 0.5 * p.y / h.y));
    c = lighten(c, u[9].rgb, shine * spill(depth, l));
    c = mix(c, vec4f(edge.rgb, 1.0), edge.a * line);
    c = lighten(c, rim, shine * line * (0.10 + 0.85 * l.x * l.x + 0.42 * l.y * l.y));
    c = vec4f(c.rgb + noise(at) / 255.0, c.a);

    return mix(here, mix(below, c, cover), opacity);
}
