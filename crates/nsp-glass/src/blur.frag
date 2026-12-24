// Halves (u_up = 0) or doubles (u_up = 1) a picture and smooths it on the way.
// blur.wgsl holds the same for Direct3D and Metal: change both.
uniform sampler2D u_from;
uniform vec4 u_pixel; // the size of a target pixel, and how far apart samples are
uniform vec4 u_bounds; // what may be read
uniform float u_up;
out vec4 color;

vec4 at(vec2 p) {
    return texture(u_from, clamp(p, u_bounds.xy, u_bounds.zw));
}

void main() {
    vec2 p = gl_FragCoord.xy * u_pixel.xy;
    vec2 h = u_pixel.zw;
    if (u_up < 0.5) {
        color = at(p) * 4.0 + at(p - h) + at(p + h) + at(p + vec2(h.x, -h.y)) + at(p + vec2(-h.x, h.y));
        color /= 8.0;
    } else {
        color = at(p + vec2(-h.x * 2.0, 0.0)) + at(p + vec2(h.x * 2.0, 0.0));
        color += at(p + vec2(0.0, -h.y * 2.0)) + at(p + vec2(0.0, h.y * 2.0));
        color += (at(p + vec2(-h.x, h.y)) + at(p + h) + at(p + vec2(h.x, -h.y)) + at(p - h)) * 2.0;
        color /= 12.0;
    }
}
