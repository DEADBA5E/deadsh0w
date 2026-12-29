// native/gyroid-nave: a flight through Schoen's gyroid, colored through the
// three accent colors.
//
// The gyroid is the level set G = 0 of
//     G(p) = sin x cos y + sin y cos z + sin z cos x,
// a triply periodic minimal surface: mean curvature zero everywhere, no
// straight lines, no reflection symmetries. It splits space into two
// interpenetrating labyrinths, one left-handed and one right-handed, and
// this flight rides the bloodstream of one of them: the camera's drift is
// climbed by Newton steps onto the nearest channel's spine, so the walls
// always stand off at the width of the channel and the picture is all near
// stone and tunnel mouths, the fog closing off the far ends. Schoen found
// the surface at NASA in 1970; nature had it first — a diblock copolymer
// freezes into it, and a green butterfly's wing scale is one in chitin.
//
// The drift's frequency ratios are irrational: it never repeats. The bass
// thickens the walls (the level value breathes), the kick is felt as a
// warmth in the air, the treble glints on grazing faces.
//
// |grad G| <= sqrt(3) everywhere, so |G|/(K sqrt(3)) is a true lower bound
// for the distance to the surface and the march below is a safe sphere
// trace, kept a further factor 0.95 inside the bound.

const TAU: f32 = 6.283185307179586;
// world units per radian of the field: a cell (2 pi) is 2 pi/K world units
const K: f32 = 2.4;
const FAR: f32 = 7.5;
const STEPS: i32 = 48;
const LIPS: f32 = 1.95;
const FOG: f32 = 0.24;

fn gyro(p: vec3<f32>) -> f32 {
    return sin(p.x) * cos(p.y) + sin(p.y) * cos(p.z) + sin(p.z) * cos(p.x);
}

fn gyro_grad(q: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        cos(q.x) * cos(q.y) - sin(q.z) * sin(q.x),
        cos(q.y) * cos(q.z) - sin(q.x) * sin(q.y),
        cos(q.z) * cos(q.x) - sin(q.y) * sin(q.z),
    );
}

// A point mid-channel: the raw drift climbed (six Newton steps) toward the
// spine of the nearest channel of the field the walls are drawn from.
fn in_void(p0: vec3<f32>, fl: vec3<f32>) -> vec3<f32> {
    var p = p0;
    for (var i = 0; i < 6; i = i + 1) {
        let q = p * K - fl;
        let v = gyro(q);
        // toward |G| = 1.25 (the max is 1.485): into the channel's middle
        let err = v - 1.25 * sign(v);
        let g = gyro_grad(q);
        let step = clamp(err / max(dot(g, g), 0.35), -0.7, 0.7);
        p = p - g * (step / K);
    }
    return p;
}

fn drift(t: f32, fl: vec3<f32>) -> vec3<f32> {
    let a = t * TAU / 3600.0;
    let raw = vec3<f32>(
        2.6 * sin(13.0 * a) + 0.5 * sin(3.7 * a + 1.3),
        2.4 * sin(10.7 * a + 2.0) + 0.5 * sin(5.1 * a),
        2.8 * sin(9.1 * a + 4.1) + 0.4 * sin(6.3 * a + 0.7),
    );
    return in_void(raw, fl);
}

// The slow flow of the field itself against the camera.
fn flow(t: f32) -> vec3<f32> {
    let a = t * TAU / 3600.0;
    return vec3<f32>(
        1.9 * sin(2.3 * a + 0.4),
        1.7 * sin(2.9 * a + 2.2),
        1.8 * sin(1.9 * a + 4.4),
    );
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let aspect = u.resolution.x / max(u.resolution.y, 1.0);
    let bass = 1.0 - exp(-1.4 * u.bass);
    let level = 0.3 * (bass - 0.55);
    let fl = flow(u.time);
    let ro = drift(u.time, fl);
    let ta = drift(u.time + 1.4, fl);
    let fwd = normalize(ta - ro);
    let roll = 0.32 * sin(u.time * 0.11);
    let sright = normalize(cross(fwd, vec3<f32>(0.0, 1.0, 0.0)));
    let right = sright * cos(roll) + cross(fwd, sright) * sin(roll);
    let up = cross(right, fwd);
    let px = (in.uv - vec2<f32>(0.5)) * vec2<f32>(2.0 * aspect, 2.0);
    let rd = normalize(fwd * 1.05 + right * px.x + up * px.y);

    // sphere trace the zero set; the fog along the ray is gathered only over
    // the channel's own depth (airlight), not to the march's far plane
    var t = 0.0;
    var glow = 0.0;
    var hit = false;
    var p = ro;
    for (var i = 0; i < STEPS; i = i + 1) {
        p = ro + rd * t;
        let f = gyro(p * K - fl) - level;
        let d = abs(f) / (K * LIPS);
        glow = glow + exp(-2.6 * abs(f)) * max(d, 0.02);
        let eps = 0.0006 + 0.0013 * t;
        if (d < eps) {
            hit = true;
            break;
        }
        t = t + min(d * 0.95, 0.55);
        if (t > FAR) {
            break;
        }
    }
    let fog_amt = 1.0 - exp(-FOG * min(t, 1.8));

    let fogc = u.accents[0] * 0.11 + u.accents[1] * 0.05;
    var col = fogc * fog_amt;
    if (hit) {
        var n = normalize(gyro_grad(p * K - fl));
        if (dot(n, rd) > 0.0) {
            n = -n;
        }
        let key = normalize(vec3<f32>(0.45, 0.75, 0.35));
        // half-Lambert wrap: the one bounce, folded into the key
        let dif = pow(0.5 + 0.5 * dot(n, key), 1.4);
        let rim = pow(clamp(1.0 + dot(n, rd), 0.0, 1.0), 2.0);
        let spec = pow(max(dot(reflect(rd, n), key), 0.0), 24.0) * (0.2 + 0.5 * u.treb);
        var surf = mix(u.accents[0] * 0.75, u.accents[1], dif);
        surf = surf + u.accents[2] * (0.45 * rim + spec);
        col = mix(surf, fogc * 1.6, fog_amt);
    }
    col = col + u.accents[2] * (glow * 0.16) + u.accents[1] * (glow * 0.05);

    // a kick on the beat brightens and pushes toward the hot accent
    let kick = exp(-6.0 * fract(u.beat));
    col = col * (0.72 + 0.45 * kick) + u.accents[1] * (0.18 * kick);
    // the treble adds a faint sparkle to the glow
    col = col + u.accents[2] * (0.08 * u.treb);
    return vec4<f32>(col * u.fade, u.fade);
}
