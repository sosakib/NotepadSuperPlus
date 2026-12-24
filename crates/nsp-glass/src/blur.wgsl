// Halves (u[2].x = 0) or doubles (u[2].x = 1) a picture and smooths it on the way.
// blur.frag holds the same for OpenGL: change both.
// u[0]: the size of a target pixel, and how far apart samples are. u[1]: what may be read.

fn at(p: vec2f) -> vec4f {
    return textureSampleLevel(sharp, linear, clamp(p, u[1].xy, u[1].zw), 0.0);
}

@fragment
fn blur(@builtin(position) place: vec4f) -> @location(0) vec4f {
    let p = place.xy * u[0].xy;
    let h = u[0].zw;
    let k = vec2f(h.x, -h.y);
    if u[2].x < 0.5 {
        return (at(p) * 4.0 + at(p - h) + at(p + h) + at(p + k) + at(p - k)) / 8.0;
    }
    let x = vec2f(h.x * 2.0, 0.0);
    let y = vec2f(0.0, h.y * 2.0);
    let far = at(p - x) + at(p + x) + at(p - y) + at(p + y);
    let near = at(p - k) + at(p + h) + at(p + k) + at(p - h);
    return (far + near * 2.0) / 12.0;
}
