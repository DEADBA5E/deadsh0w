// native/mandelbrot: an endless zoom into a minibrot, colored through the
// three accent colors. The CPU advances u.zoom (riding the bass) and resets it
// before f32 precision runs out; the reset is hidden by the crossfade in u.fade
// and a kick on the beat.

const CENTER: vec2<f32> = vec2<f32>(-0.743643887037151, 0.131825904205330);
// The plane width at zoom 1, in the plane's units.
const WIDTH: f32 = 3.0;

// A smooth color cycling through the three accents.
fn gradient(t: f32) -> vec3<f32> {
    let x = fract(t) * 3.0;
    let i = u32(x);
    let f = x - f32(i);
    let a = u.accents[i % 3u];
    let b = u.accents[(i + 1u) % 3u];
    return mix(a, b, smoothstep(0.0, 1.0, f));
}

// Smooth escape time: the iteration count, plus a fraction from how far past
// the bailout the orbit flew.
fn escape(c: vec2<f32>) -> f32 {
    var z: vec2<f32> = vec2<f32>(0.0);
    for (var n: i32 = 0; n < 256; n = n + 1) {
        z = vec2<f32>(z.x * z.x - z.y * z.y, 2.0 * z.x * z.y) + c;
        let m = dot(z, z);
        if (m > 65536.0) {
            return f32(n) + 4.0 - log2(log2(m));
        }
    }
    return 256.0;
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let aspect = u.resolution.x / max(u.resolution.y, 1.0);
    let d = vec2<f32>(WIDTH / u.zoom, WIDTH / u.zoom / aspect);
    let c = CENTER + (in.uv - vec2<f32>(0.5)) * d;
    let m = escape(c);
    var rgb = gradient(m / 48.0);
    if (m >= 256.0) {
        // the interior, dark, tinted by the cool accent
        rgb = u.accents[0] * 0.12;
    }
    // a kick on the beat brightens and pushes toward the hot accent
    let kick = exp(-6.0 * fract(u.beat));
    rgb = rgb * (0.72 + 0.45 * kick) + u.accents[1] * (0.18 * kick);
    // the treble adds a faint sparkle to the glow
    rgb = rgb + u.accents[2] * (0.08 * u.treb);
    return vec4<f32>(rgb * u.fade, u.fade);
}
