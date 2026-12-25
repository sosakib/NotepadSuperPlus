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

// White light on its way through a prism. The colours come round twice on the way round the pane.
fn spectrum(p: vec2f, h: vec2f) -> vec3f {
    let turn = atan2(p.y / h.y, p.x / h.x);
    return 0.70 + 0.30 * cos(turn * 2.0 + vec3f(3.5, 1.4, 5.6));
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
    return vec4f(0.0, 0.0, 0.0, darkness(place.xy - u[0].xy - h, h) * u[4].y);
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
    let pointer = u[6].xyz;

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

    // Light comes from above, slightly from the left. The far rim answers it.
    let facing = dot(n, normalize(vec2f(-0.42, -0.9)));
    let lit = 0.62 * pow(max(facing, 0.0), 2.0) + 0.26 * pow(max(-facing, 0.0), 3.0);
    let to = at - pointer.xy;
    let near = pointer.z * exp(-dot(to, to) / pow(70.0 * unit, 2.0));
    let line = clamp(1.0 - abs(depth - 0.5 * unit) / (0.75 * unit), 0.0, 1.0);
    let prism = u[8].w;
    let light = mix(vec3f(1.0), spectrum(p, h), prism);
    c = lighten(c, vec3f(1.0), shine * 0.05 * (0.5 - 0.5 * p.y / h.y));
    c = lighten(c, light, shine * slope * slope * (0.05 + 0.20 * lit + 0.10 * near + 0.22 * prism));
    c = mix(c, vec4f(edge.rgb, 1.0), edge.a * line);
    c = lighten(c, light, shine * line * (lit + 0.45 * near + 0.62 * prism));
    c = vec4f(c.rgb + noise(at) / 255.0, c.a);

    return mix(here, mix(below, c, cover), opacity);
}
