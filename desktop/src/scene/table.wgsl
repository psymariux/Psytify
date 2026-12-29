// The full screen's 3D scene (D-057): a white deck, the sleeve of the song and its title as solid letters, on a coloured
// table under one sun that crosses it with the song. Traced light; `engine.rs` averages the passes.
//
// head: picture width, height, pass, weight of the pass
// p0 eye, field of view | p1 looked at, night | p2 sun round, sun high, spread, the record's angle | p3 ground
// p4 what the shade leaves of the ground | p5 progress, loudness, axis x, axis y | p6 accent, parts (1 deck, 2 stand,
// 4 letters, 16 sleeve) | p7 sleeve centre, yaw | p8 letters' colour, how much of the accent their sides take
// p9 letters' centre x, base, z, width | p10 height, depth, yaw, - | p11 sleeve lean, roll, size, -
// p14 the lamp's pool by night: its centre x, z and its half axes | p15 samples, the corner of what is drawn, - | p16 the room by night
struct U { head: vec4<f32>, p: array<vec4<f32>, 18> };
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var cover: texture_2d<f32>;
@group(0) @binding(2) var title: texture_2d<f32>;
@group(0) @binding(3) var groove: texture_2d<f32>;
@group(0) @binding(4) var samp: sampler;

const PI: f32 = 3.14159265;
const FAR: f32 = 1e9;

@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(i32(i & 1u) * 4 - 1), f32(i32(i >> 1u) * 4 - 1), 0.0, 1.0);
}

var<private> seed: vec4<u32>;
fn pcg4() -> vec4<f32> {
    seed = seed * 1664525u + 1013904223u;
    seed.x += seed.y * seed.w; seed.y += seed.z * seed.x; seed.z += seed.x * seed.y; seed.w += seed.y * seed.z;
    seed = seed ^ (seed >> vec4<u32>(16u));
    seed.x += seed.y * seed.w; seed.y += seed.z * seed.x; seed.z += seed.x * seed.y; seed.w += seed.y * seed.z;
    return vec4<f32>(seed) / 4294967296.0;
}
// Low-discrepancy pair for pass `n`, turned by a per-pixel random offset: far less noise than plain random.
fn r2(n: f32, turn: vec2<f32>) -> vec2<f32> {
    return fract(turn + n * vec2<f32>(0.7548776662, 0.5698402910));
}
fn hash1(x: f32) -> f32 { return fract(sin(x * 127.1) * 43758.5453); }

fn luma(c: vec3<f32>) -> f32 { return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)); }

fn basis(n: vec3<f32>) -> mat3x3<f32> {
    let s = select(-1.0, 1.0, n.z >= 0.0);
    let a = -1.0 / (s + n.z);
    let b = n.x * n.y * a;
    return mat3x3<f32>(vec3(1.0 + s * n.x * n.x * a, s * b, -s * n.x), vec3(b, s + n.y * n.y * a, -n.y), n);
}
fn cosine(n: vec3<f32>, r: vec2<f32>) -> vec3<f32> {
    let phi = 2.0 * PI * r.x;
    let q = sqrt(r.y);
    return normalize(basis(n) * vec3(cos(phi) * q, sin(phi) * q, sqrt(max(0.0, 1.0 - r.y))));
}
fn cone(dir: vec3<f32>, r: vec2<f32>, spread: f32) -> vec3<f32> {
    let phi = 2.0 * PI * r.x;
    let q = sqrt(r.y) * spread;
    return normalize(basis(dir) * vec3(cos(phi) * q, sin(phi) * q, 1.0));
}

// Every solid is convex: an intersection is the interval of the ray inside it.
fn slab(o: f32, d: f32, lo: f32, hi: f32) -> vec2<f32> {
    let inv = 1.0 / select(d, 1e-9, abs(d) < 1e-9);
    let a = (lo - o) * inv;
    let b = (hi - o) * inv;
    return vec2(min(a, b), max(a, b));
}
fn both(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> { return vec2(max(a.x, b.x), min(a.y, b.y)); }
fn box_span(ro: vec3<f32>, rd: vec3<f32>, h: vec3<f32>) -> vec2<f32> {
    return both(both(slab(ro.x, rd.x, -h.x, h.x), slab(ro.y, rd.y, -h.y, h.y)), slab(ro.z, rd.z, -h.z, h.z));
}
// Infinite cylinder along y.
fn tube_span(ro: vec3<f32>, rd: vec3<f32>, r: f32) -> vec2<f32> {
    let a = max(dot(rd.xz, rd.xz), 1e-12);
    let b = dot(ro.xz, rd.xz);
    let c = dot(ro.xz, ro.xz) - r * r;
    let h = b * b - a * c;
    if (h < 0.0) { return vec2(1.0, -1.0); }
    let s = sqrt(h);
    return vec2(-b - s, -b + s) / a;
}
fn cyl_span(ro: vec3<f32>, rd: vec3<f32>, r: f32, lo: f32, hi: f32) -> vec2<f32> {
    return both(tube_span(ro, rd, r), slab(ro.y, rd.y, lo, hi));
}
fn hull(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    if (a.x > a.y) { return b; }
    if (b.x > b.y) { return a; }
    return vec2(min(a.x, b.x), max(a.y, b.y));
}
// A box whose four vertical edges have radius r.
fn prism_span(ro: vec3<f32>, rd: vec3<f32>, h: vec3<f32>, r: f32) -> vec2<f32> {
    let outer = box_span(ro, rd, h);
    if (outer.x > outer.y || outer.y < 0.0) { return vec2(1.0, -1.0); }
    var s = both(slab(ro.x, rd.x, -h.x + r, h.x - r), slab(ro.z, rd.z, -h.z, h.z));
    s = hull(s, both(slab(ro.x, rd.x, -h.x, h.x), slab(ro.z, rd.z, -h.z + r, h.z - r)));
    let c = h.xz - r;
    s = hull(s, tube_span(ro - vec3(c.x, 0.0, c.y), rd, r));
    s = hull(s, tube_span(ro - vec3(-c.x, 0.0, c.y), rd, r));
    s = hull(s, tube_span(ro - vec3(c.x, 0.0, -c.y), rd, r));
    s = hull(s, tube_span(ro - vec3(-c.x, 0.0, -c.y), rd, r));
    return both(s, slab(ro.y, rd.y, -h.y, h.y));
}
// The outward normal of that solid at p, with an edge softened over `bevel`.
fn prism_normal(p: vec3<f32>, h: vec3<f32>, r: f32, bevel: f32) -> vec3<f32> {
    let q = abs(p.xz) - (h.xz - r);
    let out2 = length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - r;
    var side = max(q, vec2(0.0));
    if (max(q.x, q.y) <= 0.0) { side = select(vec2(0.0, 1.0), vec2(1.0, 0.0), q.x > q.y); }
    let ns = vec3(normalize(side + 1e-9).x * sign(p.x), 0.0, normalize(side + 1e-9).y * sign(p.z));
    let up = vec3(0.0, sign(p.y), 0.0);
    let dy = h.y - abs(p.y);
    let ds = -out2;
    let wy = clamp(1.0 - dy / bevel, 0.0, 1.0);
    let ws = clamp(1.0 - ds / bevel, 0.0, 1.0);
    if (dy < ds) { return normalize(up + ns * ws * ws); }
    return normalize(ns + up * wy * wy);
}
fn capsule(ro: vec3<f32>, rd: vec3<f32>, pa: vec3<f32>, pb: vec3<f32>, r: f32) -> f32 {
    let ba = pb - pa; let oa = ro - pa;
    let baba = dot(ba, ba); let bard = dot(ba, rd); let baoa = dot(ba, oa);
    let rdoa = dot(rd, oa); let oaoa = dot(oa, oa);
    let a = baba - bard * bard;
    var b = baba * rdoa - baoa * bard;
    var c = baba * oaoa - baoa * baoa - r * r * baba;
    var h = b * b - a * c;
    if (h >= 0.0) {
        let t = (-b - sqrt(h)) / a;
        let y = baoa + t * bard;
        if (y > 0.0 && y < baba) { return t; }
        let oc = select(ro - pb, oa, y <= 0.0);
        b = dot(rd, oc); c = dot(oc, oc) - r * r; h = b * b - c;
        if (h > 0.0) { return -b - sqrt(h); }
    }
    return -1.0;
}
// Flat-ended cylinder between two points: t in x, the axis position (0..1) in y; negative when missed.
fn rod(ro: vec3<f32>, rd: vec3<f32>, a: vec3<f32>, b: vec3<f32>, r: f32) -> vec4<f32> {
    let ba = b - a; let oc = ro - a;
    let baba = dot(ba, ba); let bard = dot(ba, rd); let baoc = dot(ba, oc);
    let k2 = baba - bard * bard;
    let k1 = baba * dot(oc, rd) - baoc * bard;
    let k0 = baba * dot(oc, oc) - baoc * baoc - r * r * baba;
    var h = k1 * k1 - k2 * k0;
    if (h < 0.0) { return vec4(-1.0); }
    h = sqrt(h);
    var t = (-k1 - h) / k2;
    let y = baoc + t * bard;
    if (y > 0.0 && y < baba) { return vec4(t, (oc + t * rd - ba * y / baba) / r); }
    t = (select(baba, 0.0, y < 0.0) - baoc) / bard;
    if (abs(k1 + k2 * t) < h) { return vec4(t, ba * sign(y) / sqrt(baba)); }
    return vec4(-1.0);
}
fn turn_y(p: vec3<f32>, a: f32) -> vec3<f32> {
    let c = cos(a); let s = sin(a);
    return vec3(c * p.x - s * p.z, p.y, s * p.x + c * p.z);
}
fn turn_x(p: vec3<f32>, a: f32) -> vec3<f32> {
    let c = cos(a); let s = sin(a);
    return vec3(p.x, c * p.y - s * p.z, s * p.y + c * p.z);
}
// Light beyond full turns paler and never changes hue.
fn shoulder(c: vec3<f32>) -> vec3<f32> {
    let m = max(c.r, max(c.g, c.b));
    if (m <= 1.0) { return c; }
    let over = 1.0 - 1.0 / m;
    return mix(c / m, vec3(1.0), over);
}

@group(0) @binding(5) var mark: texture_2d<f32>;

const DECK_H: vec3<f32> = vec3(2.35, 0.27, 1.82);
const TOP: f32 = 0.74;
const SPIN: vec3<f32> = vec3(-0.55, 0.74, 0.04);
const PIVOT: vec3<f32> = vec3(1.52, 0.74, -1.12);
const EPS: f32 = 1.5e-3;
// By night: how much of the day's shade things keep in the lamp's pool and round it.
const SHADE_POOL: f32 = 0.72;
const SHADE_ROOM: f32 = 0.30;

struct Hit { t: f32, n: vec3<f32>, m: i32, q: vec3<f32> };
fn part(b: u32) -> bool { return (u32(u.p[6].w) & b) != 0u; }
fn keep(h: ptr<function, Hit>, t: f32, n: vec3<f32>, m: i32, q: vec3<f32>) {
    if (t > EPS && t < (*h).t) { (*h).t = t; (*h).n = n; (*h).m = m; (*h).q = q; }
}
fn ring_n(q: vec3<f32>, top: bool) -> vec3<f32> { return select(normalize(vec3(q.x, 0.0, q.z)), vec3(0.0, 1.0, 0.0), top); }

fn needle_r() -> f32 { return mix(1.45, 0.62, u.p[5].x); }
fn arm_angle(r: f32) -> f32 {
    let d = length((SPIN - PIVOT).xz); let l = 2.36;
    let c = clamp((d * d + l * l - r * r) / (2.0 * d * l), -1.0, 1.0);
    return atan2(SPIN.z - PIVOT.z, SPIN.x - PIVOT.x) - acos(c);
}

// ---- the title, cut out of a thick board
fn letters_sdf(q: vec3<f32>, w: f32, hh: f32, dep: f32) -> f32 {
    let uv = vec2(q.x / w + 0.5, 0.5 - q.y / hh);
    let d2 = -textureSampleLevel(title, samp, uv, 0.0).r * w;
    let r = 0.03;
    let k = vec2(d2 + r, abs(q.z) - dep * 0.5 + r);
    return length(max(k, vec2(0.0))) + min(max(k.x, k.y), 0.0) - r;
}
fn letters(ro: vec3<f32>, rd: vec3<f32>, far: f32) -> vec4<f32> {
    let w = u.p[9].w; let hh = u.p[10].x; let dep = u.p[10].y;
    let s = box_span(ro, rd, vec3(w * 0.5, hh * 0.5, dep * 0.5 + 0.002));
    if (s.x > s.y || s.y < 0.0 || s.x > far) { return vec4(-1.0); }
    var t = max(s.x, EPS);
    for (var i = 0; i < 48; i++) {
        let d = letters_sdf(ro + rd * t, w, hh, dep);
        if (d < 0.0012) {
            let p = ro + rd * t; let e = 0.010;
            let a = letters_sdf(p + vec3(e, -e, -e), w, hh, dep); let b = letters_sdf(p + vec3(-e, -e, e), w, hh, dep);
            let c = letters_sdf(p + vec3(-e, e, -e), w, hh, dep); let f = letters_sdf(p + vec3(e, e, e), w, hh, dep);
            let n = normalize(vec3(a - b - c + f, -a - b + c + f, -a + b - c + f) + vec3(0.0, 0.0, 1e-7));
            // On a sharp edge the slope can point away from the eye, which would shade it black.
            return vec4(t, normalize(n - rd * max(dot(n, rd) + 0.02, 0.0)));
        }
        t += max(d * 0.96, 0.003);
        if (t > s.y) { break; }
    }
    return vec4(-1.0);
}

fn deck(ro: vec3<f32>, rd: vec3<f32>, h: ptr<function, Hit>, any: bool) {
    let bound = box_span(ro - vec3(0.0, 0.66, 0.0), rd, vec3(2.40, 0.66, 1.90));
    if (bound.x > bound.y || bound.y < 0.0 || bound.x > (*h).t) { return; }
    let c = vec3(0.0, TOP - DECK_H.y, 0.0);
    var s = prism_span(ro - c, rd, DECK_H, 0.34);
    if (s.x < s.y && s.y > EPS) { let q = ro - c + rd * s.x; keep(h, s.x, prism_normal(q, DECK_H, 0.34, 0.045), 2, q); }
    if (any && (*h).t < FAR) { return; }
    for (var i = 0; i < 4; i++) {
        let f = vec3(select(-1.75, 1.75, (i & 1) == 1), 0.0, select(-1.25, 1.25, i > 1));
        s = cyl_span(ro - f, rd, 0.24, 0.0, 0.22);
        if (s.x < s.y) { let q = ro - f + rd * s.x; keep(h, s.x, ring_n(q, false), 8, q); }
    }
    let o = ro - SPIN;
    s = cyl_span(o, rd, 1.62, 0.0, 0.115);
    if (s.x < s.y) { let q = o + rd * s.x; keep(h, s.x, ring_n(q, q.y > 0.1149), 3, q); }
    s = cyl_span(o, rd, 1.54, 0.115, 0.135);
    if (s.x < s.y) { let q = o + rd * s.x; keep(h, s.x, ring_n(q, q.y > 0.1349), 12, q); }
    s = cyl_span(o, rd, 1.5, 0.135, 0.16);
    if (s.x < s.y) { let q = o + rd * s.x; keep(h, s.x, ring_n(q, q.y > 0.1599), 4, q); }
    s = cyl_span(o, rd, 0.5, 0.16, 0.166);
    if (s.x < s.y) { let q = o + rd * s.x; keep(h, s.x, ring_n(q, q.y > 0.1659), 5, q); }
    s = cyl_span(o, rd, 0.036, 0.16, 0.30);
    if (s.x < s.y) { let q = o + rd * s.x; keep(h, s.x, ring_n(q, q.y > 0.299), 6, q); }
    if (any && (*h).t < FAR) { return; }
    // Tonearm.
    let a = arm_angle(needle_r());
    let dir = vec3(cos(a), 0.0, sin(a));
    let hub = PIVOT + vec3(0.0, 0.42, 0.0);
    let po = ro - PIVOT;
    s = cyl_span(po, rd, 0.40, 0.0, 0.10);
    if (s.x < s.y) { let q = po + rd * s.x; keep(h, s.x, ring_n(q, q.y > 0.0999), 14, q); }
    s = cyl_span(po, rd, 0.20, 0.10, 0.34);
    if (s.x < s.y) { let q = po + rd * s.x; keep(h, s.x, ring_n(q, q.y > 0.3399), 6, q); }
    let tip = PIVOT + dir * 2.02 + vec3(0.0, 0.30, 0.0);
    var t = capsule(ro, rd, hub - dir * 0.30, tip, 0.036);
    if (t > 0.0) { let p = ro + rd * t; let ax = normalize(tip - hub); keep(h, t, normalize(p - hub - ax * dot(p - hub, ax)), 6, p); }
    var w = rod(ro, rd, hub - dir * 0.24, hub - dir * 0.62, 0.15);
    keep(h, w.x, normalize(w.yzw), 8, ro + rd * w.x);
    w = rod(ro, rd, hub - dir * 0.30, hub - dir * 0.36, 0.156);
    keep(h, w.x, normalize(w.yzw), 7, ro + rd * w.x);
    w = rod(ro, rd, hub - vec3(0.0, 0.10, 0.0), hub + vec3(0.0, 0.075, 0.0), 0.115);
    keep(h, w.x, normalize(w.yzw), 6, ro + rd * w.x);
    let ha = -a + 0.38;
    let hc = PIVOT + dir * 2.20 + vec3(0.0, 0.262, 0.0);
    let lo = turn_y(ro - hc, -ha); let ld = turn_y(rd, -ha);
    s = prism_span(lo, ld, vec3(0.24, 0.022, 0.095), 0.05);
    if (s.x < s.y) { let q = lo + ld * s.x; keep(h, s.x, turn_y(prism_normal(q, vec3(0.24, 0.022, 0.095), 0.05, 0.012), ha), 6, q); }
    let cc = vec3(0.05, -0.062, 0.0);
    s = box_span(lo - cc, ld, vec3(0.13, 0.042, 0.066));
    if (s.x < s.y) { let q = lo - cc + ld * s.x; keep(h, s.x, turn_y(prism_normal(q, vec3(0.13, 0.042, 0.066), 0.004, 0.012), ha), 7, q); }
    t = capsule(lo, ld, vec3(0.24, 0.0, -0.09), vec3(0.30, 0.05, -0.19), 0.013);
    keep(h, t, vec3(0.0, 1.0, 0.0), 6, ro);
    // Start button, pitch fader.
    let bc = vec3(-1.95, TOP, 1.42);
    s = prism_span(ro - bc, rd, vec3(0.20, 0.045, 0.20), 0.06);
    if (s.x < s.y) { let q = ro - bc + rd * s.x; keep(h, s.x, prism_normal(q, vec3(0.20, 0.045, 0.20), 0.06, 0.02), 7, q); }
    let fc = vec3(1.92, TOP + 0.02, 0.86);
    s = prism_span(ro - fc, rd, vec3(0.13, 0.06, 0.075), 0.03);
    if (s.x < s.y) { let q = ro - fc + rd * s.x; keep(h, s.x, prism_normal(q, vec3(0.13, 0.06, 0.075), 0.03, 0.02), 8, q); }
}

// Standing things face +z in their own frame: turned by yaw, leaning back by lean, rolled by roll.
fn into(p: vec3<f32>, yaw: f32, lean: f32, roll: f32) -> vec3<f32> {
    let a = turn_x(turn_y(p, yaw), lean);
    let c = cos(roll); let s = sin(roll);
    return vec3(c * a.x + s * a.y, -s * a.x + c * a.y, a.z);
}
fn outof(p: vec3<f32>, yaw: f32, lean: f32, roll: f32) -> vec3<f32> {
    let c = cos(roll); let s = sin(roll);
    return turn_y(turn_x(vec3(c * p.x - s * p.y, s * p.x + c * p.y, p.z), -lean), -yaw);
}

fn trace(ro: vec3<f32>, rd: vec3<f32>, any: bool) -> Hit {
    var h: Hit; h.t = FAR; h.m = 0;
    if (!any && rd.y < 0.0) { let t = -ro.y / rd.y; keep(&h, t, vec3(0.0, 1.0, 0.0), 1, ro + rd * t); }
    if (part(1u)) { deck(ro, rd, &h, any); if (any && h.t < FAR) { return h; } }
    if (part(16u)) {
        let sc = u.p[7].xyz; let yaw = u.p[7].w; let lean = u.p[11].x; let roll = u.p[11].y; let k = u.p[11].z;
        let so = into(ro - sc, yaw, lean, roll); let sd = into(rd, yaw, lean, roll);
        let sh = vec3(1.575 * k, 1.575 * k, 0.030);
        let s = box_span(so, sd, sh);
        if (s.x < s.y && s.x > EPS && s.x < h.t) {
            let q = so + sd * s.x;
            var n = vec3(0.0, 0.0, sign(q.z)); var m = select(10, 9, q.z > 0.0);
            if (abs(q.x) > sh.x - 1e-3) { n = vec3(sign(q.x), 0.0, 0.0); m = 10; }
            else if (abs(q.y) > sh.y - 1e-3) { n = vec3(0.0, sign(q.y), 0.0); m = 10; }
            keep(&h, s.x, outof(n, yaw, lean, roll), m, q / k);
        }
        if (part(2u)) {
            let c = vec3(sc.x, 0.12, sc.z) + turn_y(vec3(0.0, 0.0, 0.26), -yaw);
            let o = turn_y(ro - c, yaw); let d = turn_y(rd, yaw); let sz = vec3(0.60, 0.12, 0.24);
            let b = prism_span(o, d, sz, 0.09);
            if (b.x < b.y) { let q = o + d * b.x; keep(&h, b.x, turn_y(prism_normal(q, sz, 0.09, 0.03), -yaw), 7, q); }
        }
        if (any && h.t < FAR) { return h; }
    }
    if (part(4u)) {
        let lc = vec3(u.p[9].x, u.p[9].y + u.p[10].x * 0.5, u.p[9].z); let ly = u.p[10].z;
        let l = letters(turn_y(ro - lc, ly), turn_y(rd, ly), h.t);
        if (l.x > EPS) { let n = l.yzw; keep(&h, l.x, turn_y(n, -ly), select(15, 13, n.z > 0.7), ro + rd * l.x); }
    }
    return h;
}

fn sun_dir() -> vec3<f32> {
    let a = radians(u.p[2].x); let e = radians(u.p[2].y);
    return vec3(sin(a) * cos(e), sin(e), cos(a) * cos(e));
}
fn night() -> f32 { return u.p[1].w; }
fn tint() -> vec3<f32> { return u.p[4].rgb; }
fn calm() -> vec3<f32> { return mix(tint(), vec3(luma(tint())), 0.70); }
// By night the sun is a lamp: a pool of light on the table, with a clean edge as on the flat turntable. What stands in it
// is lit from its foot to its top.
fn pool(p: vec3<f32>) -> f32 {
    if (night() < 0.5) { return 1.0; }
    return smoothstep(1.006, 0.994, length((p.xz - u.p[14].xy) / u.p[14].zw));
}
// The light things have without the lamp.
fn dusk(p: vec3<f32>) -> f32 { return mix(1.0, mix(SHADE_ROOM, SHADE_POOL, pool(p)), night()); }
// What polished things mirror: the table, the open sky, a white window, one dark edge that gives metal its line.
fn mirror(rd: vec3<f32>) -> vec3<f32> {
    let g = u.p[3].rgb;
    var c = mix(g * 0.9, mix(g, vec3(1.0), 0.6), smoothstep(-0.05, 0.7, rd.y));
    c = mix(c, vec3(0.08), smoothstep(0.05, 0.0, abs(rd.y - 0.15) - 0.05) * 0.9);
    let w = smoothstep(0.08, 0.0, abs(rd.x + 0.35) - 0.24) * smoothstep(0.06, 0.0, abs(rd.y - 0.62) - 0.24) * step(0.0, rd.z);
    return mix(c, vec3(1.25), w) * mix(1.0, 0.22, night());
}

struct Mat { alb: vec3<f32>, f0: f32, rough: f32, metal: f32 };
fn lod(tex: vec2<u32>, span: f32, foot: f32) -> f32 { return clamp(log2(foot * f32(tex.x) / span) - 0.35, 0.0, 7.0); }
fn label(q: vec2<f32>, a: f32, foot: f32) -> vec3<f32> {
    let c = cos(a); let s = sin(a); let r = length(q);
    if (r > 0.486) { return vec3(0.88); }
    if (r < 0.036) { return vec3(0.02); }
    let p = vec2(c * q.x + s * q.y, -s * q.x + c * q.y);
    return textureSampleLevel(cover, samp, p + 0.5, lod(textureDimensions(cover), 1.0, foot)).rgb * 0.92;
}
fn material(h: Hit, p: vec3<f32>, foot: f32) -> Mat {
    var m: Mat; m.alb = vec3(0.8); m.f0 = 0.0; m.rough = 0.3; m.metal = 0.0;
    switch (h.m) {
        // Round the lamp the table is the room: the bars of the window lie on it.
        case 1: { m.alb = mix(u.p[16].rgb, u.p[3].rgb, pool(p)); }
        case 2, 14: {
            m.alb = vec3(0.815, 0.808, 0.79); m.f0 = 0.04; m.rough = 0.05;
            if (h.m == 2) {
                if (h.q.y > DECK_H.y - 0.002) {
                    let s = h.q.xz - vec2(1.92, 0.86);
                    if (abs(s.x) < 0.018 && abs(s.y) < 0.62) { m.alb = vec3(0.045); }
                    let marks = abs(fract((s.y + 0.62) / 0.124 + 0.5) - 0.5) * 0.124;
                    if (s.x < -0.17 && s.x > select(-0.24, -0.29, abs(s.y) < 0.02) && abs(s.y) < 0.64 && marks < 0.007) { m.alb = vec3(0.30); }
                    let d = length(p.xz - SPIN.xz);
                    if (d > 1.66 && d < 1.672) { m.alb = vec3(0.45); }
                } else if (abs(h.q.y + 0.06) < 0.011) { m.alb = u.p[6].rgb; }
                // The mark, printed on the front.
                let k = vec2(h.q.x - 1.86, 0.105 - h.q.y) / 0.215;
                if (h.q.z > DECK_H.z - 0.01 && all(abs(k) < vec2(0.5))) {
                    let ink = textureSampleLevel(mark, samp, k + 0.5, lod(textureDimensions(mark), 0.215, foot)).a;
                    m.alb = mix(m.alb, vec3(0.045), ink);
                }
            }
        }
        case 3: {
            m.alb = vec3(0.66, 0.66, 0.67); m.f0 = 0.6; m.rough = 0.22; m.metal = 1.0;
            if (h.q.y < 0.1149) {
                let a = (atan2(h.q.z, h.q.x) + u.p[2].w) / (2.0 * PI);
                let cell = vec2(fract(a * 128.0) - 0.5, fract(h.q.y / 0.0385) - 0.5) * vec2(2.065, 1.0);
                m.metal = 0.0; m.f0 = 0.05; m.alb = vec3(select(0.05, 0.92, length(cell) < 0.31));
            }
        }
        case 5: { m.alb = label(h.q.xz, u.p[2].w, foot); m.f0 = 0.02; m.rough = 0.4; }
        case 6: { m.alb = vec3(0.86, 0.86, 0.87); m.f0 = 0.8; m.rough = 0.10; m.metal = 1.0; }
        case 7: { m.alb = u.p[6].rgb; m.f0 = 0.04; m.rough = 0.07; }
        case 8: { m.alb = vec3(0.030); m.f0 = 0.04; m.rough = 0.30; }
        case 9: {
            let q = vec2(h.q.x, -h.q.y) / 3.15 + 0.5;
            m.alb = textureSampleLevel(cover, samp, q, lod(textureDimensions(cover), 3.15 * u.p[11].z, foot)).rgb * 0.96;
            m.f0 = 0.03; m.rough = 0.22;
        }
        case 10: { m.alb = vec3(0.86, 0.85, 0.82); }
        case 12: { m.alb = u.p[6].rgb * 0.8; }
        case 13: { m.alb = u.p[8].rgb; m.f0 = 0.04; m.rough = 0.08; }
        case 15: { m.alb = mix(u.p[8].rgb, u.p[6].rgb, u.p[8].w); m.f0 = 0.04; m.rough = 0.10; }
        default: {}
    }
    return m;
}

// Groove walls stand at 45 degrees, so a record shines across its grooves and never along them. Loud passages
// open the walls and scatter more: the rings one sees are the song's real loudness, first bar outside.
fn vinyl(q: vec3<f32>, v: vec3<f32>, l: vec3<f32>) -> f32 {
    let r = length(q.xz);
    let b = vec3(q.x, 0.0, q.z) / r; let t = vec3(-b.z, 0.0, b.x);
    let hv = normalize(l + v);
    if (hv.y < 0.02) { return 0.0; }
    let along = (1.45 - r) / 0.83;
    let loud = select(0.0, textureSampleLevel(groove, samp, vec2(along, 0.5), 0.0).r, along > 0.0 && along < 1.0);
    let cut = select(0.0, 1.0, r > 0.60 && r < 1.462);
    let ht = dot(hv, t) / hv.y;
    let tilt = atan2(abs(dot(hv, b)), hv.y);
    let wall = (tilt - 0.80) / mix(0.20, 0.36, loud);
    let land = tilt / 0.07;
    let across = exp(-pow(ht / mix(0.055, 0.12, loud), 2.0));
    let fine = 0.70 + 0.60 * hash1(floor(r * 210.0));
    let g = exp(-wall * wall) * (0.35 + 0.95 * loud) * fine;
    return across * mix(exp(-land * land) * 1.4, g + 0.4 * exp(-land * land), cut) * (1.0 + 0.7 * u.p[5].y);
}

// What is seen in a reflection, at a glance: no light is followed from there.
fn glance(ro: vec3<f32>, rd: vec3<f32>, l: vec3<f32>, lamp: vec3<f32>, foot: f32) -> vec3<f32> {
    let h = trace(ro, rd, false);
    if (h.t >= FAR) { return mirror(rd); }
    if (h.m == 4) { return vec3(0.02); }
    let p = ro + rd * h.t;
    let lit = lamp * pool(p) * max(dot(h.n, l), 0.0) * 0.7;
    return material(h, p, foot * 2.0).alb * (calm() * dusk(p) + lit);
}
// What the ray from the eye met first.
var<private> met: i32;
// The record is drawn for every frame: its light is what falls on it and one look round, not the light's whole way.
var<private> brief: bool;
fn radiance(ro0: vec3<f32>, rd0: vec3<f32>, n: f32, pix: f32) -> vec3<f32> {
    met = 0;
    var ro = ro0; var rd = rd0;
    var thr = vec3(1.0); var sum = vec3(0.0); var air = tint(); var dist = 0.0;
    let sun = sun_dir();
    // The level table in full light is exactly its token: lamp + shade = 1. Neutral things get a whiter pair.
    let lift = 1.0 / max(sun.y, 0.42);
    let lamp_g = (vec3(1.0) - tint()) * lift; let lamp_n = (vec3(1.0) - calm()) * lift;
    for (var b = 0; b < 4; b++) {
        let h = trace(ro, rd, false);
        if (b == 0) { met = h.m; }
        if (h.t >= FAR * 0.5) {
            if (b == 0) { return u.p[16].rgb; }
            sum += thr * air;
            break;
        }
        dist += h.t;
        let p = ro + rd * h.t; let o = p + h.n * EPS * 1.5;
        let foot = dist * pix / max(0.10, abs(dot(h.n, rd)));
        let turn = pcg4(); let r = r2(n, turn.xy); let r3 = r2(n, turn.zw);
        let l = cone(sun, r, u.p[2].z);
        let lit = pool(p);
        if (h.m == 4) {
            let q = h.q; let v = -rd; let ll = l;
            let flat2 = v.y > 0.0 && length(q.xz) < 1.4995;
            let base = vec3(0.008);
            let seen = dot(h.n, l) > 0.0 && lit > 0.0 && trace(o, l, true).t >= FAR;
            if (seen) { sum += thr * lamp_n * lit * (base * max(ll.y, 0.0) + select(0.0, 0.66 * vinyl(q, v, ll), flat2)); }
            if (b > 0) { break; }
            // A dim, wide look at what stands around, smeared across the grooves.
            let b2 = vec3(q.x, 0.0, q.z) / max(length(q.xz), 1e-3); let tn = vec3(-b2.z, 0.0, b2.x);
            let gx = select(-1.0, 1.0, r3.x > 0.5) * mix(0.15, 0.95, fract(r3.x * 2.0)) * select(0.25, 1.0, length(q.xz) > 0.6);
            let hn = normalize(vec3(0.0, 1.0, 0.0) + b2 * gx + tn * (r3.y - 0.5) * 0.14);
            var rr = reflect(-v, hn); rr = vec3(rr.x, abs(rr.y) + 0.02, rr.z);
            thr *= 0.022 + 0.42 * pow(1.0 - max(dot(v, vec3(0.0, 1.0, 0.0)), 0.0), 5.0);
            sum += thr * glance(o, normalize(rr), l, lamp_n, foot);
            break;
        }
        let m = material(h, p, foot);
        let ground = h.m == 1;
        let lamp = select(lamp_n, lamp_g, ground) * lit;
        let fr = m.f0 + (1.0 - m.f0) * pow(1.0 - max(dot(-rd, h.n), 0.0), 5.0) * select(1.0, 0.5, m.rough > 0.2);
        let nl = dot(h.n, l);
        let clear = nl > 0.0 && lit > 0.0 && trace(o, l, true).t >= FAR;
        if (m.f0 > 0.0) {
            let hv = normalize(l - rd);
            let k = pow(max(dot(hv, h.n), 0.0), mix(1400.0, 40.0, m.rough / 0.4));
            let glint = select(0.0, k * 1.8, clear);
            let to = cone(reflect(rd, h.n), r, m.rough * 0.6);
            if (m.metal > 0.5) {
                sum += thr * m.alb * lamp * glint;
                thr *= m.alb; rd = to; ro = o;
                if (dot(rd, h.n) <= 0.0) { break; }
                if (trace(ro, rd, false).t >= FAR) { sum += thr * mirror(rd); break; }
                continue;
            }
            // What lacquer mirrors is added to its colour, never drawn by lot: a rare bright path is a speckle.
            if (b == 0 && dot(to, h.n) > 0.0) {
                sum += thr * fr * (lamp * glint + glance(o, to, l, lamp_n, foot));
                thr *= 1.0 - fr;
            }
        }
        if (clear) { sum += thr * m.alb * lamp * nl; }
        if (brief) { sum += thr * m.alb * calm() * dusk(p); break; }
        if (b == 2) { sum += thr * m.alb * calm() * dusk(p) * 0.6; break; }
        thr *= m.alb; air = select(calm() * dusk(p), mix(vec3(1.0), tint(), lit), ground);
        ro = o; rd = cosine(h.n, r3);
    }
    return sum;
}

struct Eye { at: vec3<f32>, fwd: vec3<f32>, right: vec3<f32>, up: vec3<f32>, half: f32 };
fn eye() -> Eye {
    let fwd = normalize(u.p[1].xyz - u.p[0].xyz);
    let right = normalize(cross(fwd, vec3(0.0, 1.0, 0.0)));
    return Eye(u.p[0].xyz, fwd, right, cross(right, fwd), tan(radians(u.p[0].w) * 0.5));
}
fn seen(e: Eye, at: vec2<f32>) -> vec3<f32> {
    let uv = (at - u.head.xy * 0.5) / u.head.y * 2.0;
    return normalize(e.fwd + e.right * (uv.x - u.p[5].z) * e.half - e.up * (uv.y - u.p[5].w) * e.half);
}
// The light at a pixel: the colour, and in `a` how much of it is one of the things asked for (0: anything).
fn light(at: vec2<f32>, thing: i32) -> vec4<f32> {
    seed = vec4<u32>(u32(at.x), u32(at.y), 7u, 11u);
    let first = pcg4();
    let e = eye();
    let spp = i32(max(u.p[15].x, 1.0));
    var sum = vec4(0.0);
    brief = thing != 0;
    for (var s = 0; s < spp; s++) {
        let n = u.head.z * f32(spp) + f32(s);
        let rd = seen(e, at - 0.5 + r2(n, first.xy));
        if (thing != 0 && !on_record(e.at, rd)) { continue; }
        seed = vec4<u32>(u32(at.x), u32(at.y), 3u, 5u);
        let c = min(shoulder(radiance(e.at, rd, n, 2.0 * e.half / u.head.y)), vec3(4.0));
        if (thing == 0 || met == thing) { sum += vec4(c, 1.0); }
    }
    return sum / f32(spp);
}
// A quick look before the light is traced.
fn on_record(ro: vec3<f32>, rd: vec3<f32>) -> bool {
    let s = cyl_span(ro - SPIN, rd, 1.51, 0.13, 0.17);
    return s.x < s.y;
}

// The whole table, averaged pass after pass.
@fragment fn table(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4(light(at.xy, 0).rgb, u.head.w);
}
// The grooves alone, for every frame: their light follows the music.
@fragment fn grooves(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return light(at.xy + u.p[15].yz, 4);
}
// The label alone, which turns.
@fragment fn turning(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return light(at.xy + u.p[15].yz, 5);
}
