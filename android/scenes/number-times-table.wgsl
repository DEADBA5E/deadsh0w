// native/number-times-table: the modular multiplication circle — the "times
// table" drawn on a ring. N points on a circle, and from each point k a line
// to the point m*k (mod N). For m = 2 the chords envelope a cardioid, for
// other m a family of epicycloids: the real geometry of multiplication in the
// integers mod N. The multiplier m rides the endless zoom; the chord picture
// is periodic in m with period N (k -> (m+N)k mod N is k -> m k mod N), so
// one period of the zoom is set to carry m exactly N — at the wrap nothing
// changes, and the cardioid keeps opening into new curves, forever.
//
// zoom-period: 1200.0

// Points around the circle, and how tight the lines are drawn.
const N: i32 = 120;
const RADIUS: f32 = 0.5;

fn gradient(t: f32) -> vec3<f32> {
    let x = fract(t) * 3.0;
    let i = u32(x);
    let f = x - f32(i);
    let a = u.accents[i % 3u];
    let b = u.accents[(i + 1u) % 3u];
    return mix(a, b, smoothstep(0.0, 1.0, f));
}

fn seg_d2(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let ab = b - a;
    let ap = p - a;
    let t = clamp(dot(ap, ab) / max(dot(ab, ab), 1e-8), 0.0, 1.0);
    let d = ap - ab * t;
    return dot(d, d);
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let aspect = u.resolution.x / max(u.resolution.y, 1.0);
    let p = (in.uv - vec2<f32>(0.5)) * vec2<f32>(1.0, 1.0 / aspect);
    // a slow turn, and the multiplier rides the zoom from the cardioid m = 2;
    // u.zoom is kept inside one period (1200 e-folds, see above), so m sweeps
    // 2 -> 122 = 2 mod N and the picture at the wrap is the one it started from
    let ca = cos(u.time * 0.02);
    let sa = sin(u.time * 0.02);
    let q = vec2<f32>(ca * p.x + sa * p.y, -sa * p.x + ca * p.y);
    let m = 2.0 + 0.1 * u.zoom;

    var best_g: f32 = 0.0;
    var best_c: vec3<f32> = vec3<f32>(0.0);
    for (var k: i32 = 0; k < N; k = k + 1) {
        let kf = f32(k) / f32(N);
        let a0 = kf * 6.28318530718;
        let a1 = fract(m * kf) * 6.28318530718;
        let a = vec2<f32>(RADIUS * cos(a0), RADIUS * sin(a0));
        let b = vec2<f32>(RADIUS * cos(a1), RADIUS * sin(a1));
        let d2 = seg_d2(q, a, b);
        // a line a couple of pixels wide, sharp but antialiased by falloff
        let g = 1.0 / (1.0 + d2 * 350000.0);
        if (g > best_g) {
            best_g = g;
            best_c = gradient(kf * 3.0);
        }
    }

    // dark field with the brightest chord's color; the chords read as a web
    var rgb = u.accents[0] * 0.03;
    rgb = rgb + best_c * (0.85 * best_g);
    // a kick on the beat brightens and pushes toward the hot accent
    let kick = exp(-6.0 * fract(u.beat));
    rgb = rgb * (0.72 + 0.45 * kick) + u.accents[1] * (0.2 * kick);
    // the treble adds a faint sparkle to the glow
    rgb = rgb + u.accents[2] * (0.08 * u.treb);
    return vec4<f32>(rgb * u.fade, u.fade);
}
