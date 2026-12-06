// Liquid glass over a copy of the desktop. The bevel profile, the lens
// displacement along the edge normal, the per-channel dispersion and the
// gaussian rim follow rust-glass by MasterKPG (MIT OR Apache-2.0),
// https://github.com/masterkpg/rust-glass, rewritten as a GLSL fragment shader.

uniform sampler2D u_tex;
uniform vec2 u_screen;   // window size, px
uniform vec4 u_rect;     // x, y, w, h of the shape, px, top-left origin
uniform float u_radius;  // corner radius, px
uniform vec2 u_origin;   // window px -> texture px
uniform vec2 u_texsize;
uniform vec4 u_tint;     // rgb, mix amount
uniform vec4 u_look;     // bevel px, refraction px, blur px, rim strength
uniform vec4 u_misc;     // opacity, dispersion, dark (0/1), pixels per point

out vec4 o_color;

vec3 tap(vec2 p, float lod) {
    vec2 uv = (p + u_origin) / u_texsize;
    float s = exp2(lod) * 0.5 / u_texsize.x;
    float t = exp2(lod) * 0.5 / u_texsize.y;
    vec3 c = textureLod(u_tex, uv, lod).bgr;
    c += textureLod(u_tex, uv + vec2(s, t), lod).bgr;
    c += textureLod(u_tex, uv + vec2(-s, t), lod).bgr;
    c += textureLod(u_tex, uv + vec2(s, -t), lod).bgr;
    c += textureLod(u_tex, uv + vec2(-s, -t), lod).bgr;
    return c * 0.2;
}

void main() {
    float ppp = u_misc.w;
    vec2 p = vec2(gl_FragCoord.x, u_screen.y - gl_FragCoord.y);
    vec2 hs = u_rect.zw * 0.5;
    vec2 q = p - (u_rect.xy + hs);
    float r = min(u_radius, min(hs.x, hs.y));
    vec2 w = abs(q) - (hs - r);
    float d = length(max(w, 0.0)) + min(max(w.x, w.y), 0.0) - r; // < 0 inside
    float cover = smoothstep(0.75, -0.75, d);
    if (cover <= 0.0) discard;

    // Outward normal of the rounded box.
    vec2 n;
    if (w.x > 0.0 && w.y > 0.0) n = normalize(w) * sign(q);
    else if (w.x > w.y) n = vec2(sign(q.x), 0.0);
    else n = vec2(0.0, sign(q.y));

    float depth = max(-d, 0.0);
    float t = clamp(depth / max(u_look.x, 1.0), 0.0, 1.0);
    float bevel = 1.0 - sqrt(max(1.0 - (1.0 - t) * (1.0 - t), 0.0));
    float shift = -u_look.y * bevel;
    float disp = u_misc.y;
    float lod = clamp(log2(1.0 + u_look.z * 0.75), 0.0, 5.0);

    vec3 col;
    col.r = tap(p + n * shift * (1.0 + disp), lod).r;
    col.g = tap(p + n * shift, lod).g;
    col.b = tap(p + n * shift * (1.0 - disp), lod).b;

    // Keep text legible whatever is behind: dim for dark skins, lift for light ones.
    float lum = dot(col, vec3(0.299, 0.587, 0.114));
    col = u_misc.z > 0.5 ? mix(vec3(lum), col, 1.25) * 0.5 : mix(mix(vec3(lum), col, 0.8), vec3(1.0), 0.6);
    col = mix(col, u_tint.rgb, u_tint.a);

    // Rim: light from the top left, a faint bounce on the far side, a dark inner edge.
    vec2 L = normalize(vec2(-0.55, -0.83));
    float facing = max(dot(n, L), 0.0);
    float away = max(dot(n, -L), 0.0);
    float line = exp(-pow((depth - 0.8 * ppp) / (0.9 * ppp), 2.0));
    float soft = exp(-pow(depth / (6.0 * ppp), 2.0));
    float rim = u_look.w;
    col += vec3(rim * (facing * line * 0.85 + facing * soft * 0.22 + away * line * 0.28));
    col *= 1.0 - rim * 0.14 * exp(-pow((depth - 2.2 * ppp) / (1.6 * ppp), 2.0));

    float a = u_misc.x * cover;
    o_color = vec4(clamp(col, 0.0, 1.0) * a, a);
}
