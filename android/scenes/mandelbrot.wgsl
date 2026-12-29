// native/mandelbrot: a zoom into the Mandelbrot set that never ends and never
// starts over, colored through the three accent colors.
//
// It zooms into a Misiurewicz point: a c whose orbit of 0 lands, after four
// steps, on a fixed point A it never leaves. Around such a point the set is
// self-similar: magnify by |2A| and turn by arg(2A) and it is the same picture
// (Tan Lei, 1990). Three such steps turn it almost exactly once round, so the
// picture repeats every 3 ln|2A| e-folds of zoom, and u.zoom is kept inside
// that period (crates/scene/src/zoom.rs): at the wrap nothing changes.
//
// zoom-period: 0.8517678028847219
//
// f32 cannot hold a point this deep, so nothing here is a point of the plane:
// a pixel is its offset d from C, and the orbit is carried as its offset from
// C's own orbit (z = Z[n] + w), which f32 holds exactly as well however small.

// The orbit of 0 under z*z + C, C = -0.10109636384562218 + 0.9562865108091415i:
// Z[4] is the fixed point A, and every later step is A again.
const ORBIT: array<vec2<f32>, 5> = array<vec2<f32>, 5>(
    vec2<f32>(0.0, 0.0),
    vec2<f32>(-0.10109636384562218, 0.9562865108091415),
    vec2<f32>(-1.005359779818338, 0.7629323327342985),
    vec2<f32>(0.3275861786993566, -0.5777564532989491),
    vec2<f32>(-0.32758617869935613, 0.5777564532989495),
);
const PERIOD: f32 = 0.8517678028847219;
// What is left of three turns of arg(2A) after a whole turn is taken off, in radians.
const TURN: f32 = -0.023399272963460227;
// The plane's width across the screen at the start of a period: deep enough
// that the repeat is exact to a small part of a pixel.
const WIDTH: f32 = 0.00004;
const STEPS: i32 = 220;

fn mul(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(a.x * b.x - a.y * b.y, a.x * b.y + a.y * b.x);
}

// A smooth color cycling through the three accents.
fn gradient(t: f32) -> vec3<f32> {
    let x = fract(t) * 3.0;
    let i = u32(x);
    let f = x - f32(i);
    let a = u.accents[i % 3u];
    let b = u.accents[(i + 1u) % 3u];
    return mix(a, b, smoothstep(0.0, 1.0, f));
}

// Smooth escape time of the pixel at offset d from C; STEPS when it stays.
fn escape(d: vec2<f32>) -> f32 {
    var w: vec2<f32> = vec2<f32>(0.0);
    for (var n: i32 = 0; n < STEPS; n = n + 1) {
        let at = ORBIT[min(n, 4)];
        w = 2.0 * mul(at, w) + mul(w, w) + d;
        let z = ORBIT[min(n + 1, 4)] + w;
        let m = dot(z, z);
        if (m > 65536.0) {
            return f32(n) + 4.0 - log2(log2(m));
        }
    }
    return f32(STEPS);
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let aspect = u.resolution.x / max(u.resolution.y, 1.0);
    // how far through the period: 0 to 1
    let through = clamp(u.zoom / PERIOD, 0.0, 1.0);
    let turn = TURN * through;
    let scale = WIDTH * exp(-PERIOD * through);
    let p = (in.uv - vec2<f32>(0.5)) * vec2<f32>(1.0, 1.0 / aspect);
    let d = mul(p, vec2<f32>(cos(-turn), sin(-turn))) * scale;
    let m = escape(d);
    // a period deeper every point takes three steps more to leave: taking
    // them off as the period goes keeps the colors whole across the wrap
    var rgb = gradient((m - 3.0 * through) / 24.0);
    if (m >= f32(STEPS)) {
        // the set itself, dark, tinted by the cool accent
        rgb = u.accents[0] * 0.12;
    }
    // a kick on the beat brightens and pushes toward the hot accent
    let kick = exp(-6.0 * fract(u.beat));
    rgb = rgb * (0.72 + 0.45 * kick) + u.accents[1] * (0.18 * kick);
    // the treble adds a faint sparkle to the glow
    rgb = rgb + u.accents[2] * (0.08 * u.treb);
    return vec4<f32>(rgb * u.fade, u.fade);
}
