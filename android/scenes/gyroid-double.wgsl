// native/gyroid-double: the double gyroid — Schoen's gyroid's two
// interpenetrating labyrinths, each in its own accent, colored through the
// three accent colors.
//
// The gyroid's level set G = 0 is a wall that splits space into two
// congruent channel systems, one left-handed and one right-handed, each the
// other's mirror twin, intertwined and nowhere touching: the phase that
// diblock copolymers and butterfly wing scales freeze into, one polymer in
// each labyrinth. Drawn here at |G| = 0.55 the wall is gone and the two
// labyrinths themselves stand as tube networks; every tube is tinted by
// which labyrinth it belongs to, so the weave of the twins is the picture.
//
// The camera wanders inside one labyrinth's void (its drift is Newton-
// projected into the slab, as in gyroid-nave), so the near tubes fill the
// frame and the twin network shows through every opening. The bass breathes
// the tubes' calibre, the mids drift the field, the treble glints.
//
// |grad G| <= sqrt(3), so |G|/sqrt(3) bounds the true distance and the
// march is a safe sphere trace.

const TAU: f32 = 6.283185307179586;
const K: f32 = 2.2;
const FAR: f32 = 7.0;
const STEPS: i32 = 46;
const LIPS: f32 = 1.95;
const FOG: f32 = 0.36;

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

// the drift, descended (six Newton steps) into the gap between the two
// networks, so the tubes of both twins flank the camera at arm's length
fn in_void(p0: vec3<f32>, fl: vec3<f32>) -> vec3<f32> {
    var p = p0;
    for (var i = 0; i < 6; i = i + 1) {
        let q = p * K - fl;
        let v = gyro(q);
        if (abs(v) < 0.10) {
            break;
        }
        let g = gyro_grad(q);
        let step = clamp(v / max(dot(g, g), 0.35), -0.7, 0.7);
        p = p - g * (step / K);
    }
    return p;
}

fn drift(t: f32, fl: vec3<f32>) -> vec3<f32> {
    let a = t * TAU / 3600.0;
    let raw = vec3<f32>(
        2.4 * sin(12.1 * a + 0.7) + 0.5 * sin(4.3 * a),
        2.6 * sin(9.7 * a + 2.9) + 0.4 * sin(5.7 * a + 1.4),
        2.5 * sin(10.9 * a + 4.8) + 0.5 * sin(3.3 * a + 2.2),
    );
    return in_void(raw, fl);
}

fn flow(t: f32) -> vec3<f32> {
    let a = t * TAU / 3600.0;
    return vec3<f32>(
        1.5 * sin(2.7 * a + 1.2),
        1.7 * sin(2.1 * a + 3.6),
        1.6 * sin(2.4 * a + 5.1),
    );
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let aspect = u.resolution.x / max(u.resolution.y, 1.0);
    let bass = 1.0 - exp(-1.4 * u.bass);
    // the tubes' calibre breathes with the bass
    let level = 0.55 + 0.13 * (bass - 0.5);
    let fl = flow(u.time);
    let ro = drift(u.time, fl);
    let ta = drift(u.time + 1.5, fl);
    let fwd = normalize(ta - ro);
    let roll = 0.3 * sin(u.time * 0.094);
    let sright = normalize(cross(fwd, vec3<f32>(0.0, 1.0, 0.0)));
    let right = sright * cos(roll) + cross(fwd, sright) * sin(roll);
    let up = cross(right, fwd);
    let px = (in.uv - vec2<f32>(0.5)) * vec2<f32>(2.0 * aspect, 2.0);
    let rd = normalize(fwd * 1.1 + right * px.x + up * px.y);

    var t = 0.0;
    var glow = 0.0;
    var hit = false;
    var p = ro;
    var f = 0.0;
    for (var i = 0; i < STEPS; i = i + 1) {
        p = ro + rd * t;
        f = gyro(p * K - fl);
        // the tube walls stand at |G| = level; the camera rides the matrix
        // between them (|G| < level), so the distance is level - |G|
        let d = (level - abs(f)) / (K * LIPS);
        glow = glow + exp(-1.8 * abs(abs(f) - level)) * max(d, 0.02);
        let eps = 0.0007 + 0.0015 * t;
        if (d < eps) {
            hit = true;
            break;
        }
        t = t + min(max(d, 0.012) * 0.95, 0.55);
        if (t > FAR) {
            break;
        }
    }

    let fog_amt = 1.0 - exp(-FOG * min(t, 1.8));
    let fogc = u.accents[0] * 0.10 + u.accents[1] * 0.04;
    var col = fogc * fog_amt;
    if (hit) {
        var n = normalize(gyro_grad(p * K - fl));
        // the twin each tube belongs to: the sign of the field on it
        let twin = 0.5 + 0.5 * sign(f);
        if (dot(n, rd) > 0.0) {
            n = -n;
        }
        let key = normalize(vec3<f32>(0.4, 0.75, 0.4));
        let dif = pow(0.5 + 0.5 * dot(n, key), 1.4);
        let spec = pow(max(dot(reflect(rd, n), key), 0.0), 22.0) * (0.15 + 0.45 * u.treb);
        let own = mix(u.accents[2], u.accents[1], twin);
        var surf = own * (0.25 + 0.85 * dif) + u.accents[0] * (0.15 * (1.0 - dif));
        surf = surf + own * spec;
        col = mix(surf, fogc * 1.6, fog_amt);
    }
    col = col + u.accents[2] * (glow * 0.10) + u.accents[1] * (glow * 0.10);

    let kick = exp(-6.0 * fract(u.beat));
    col = col * (0.72 + 0.45 * kick) + u.accents[1] * (0.18 * kick);
    col = col + u.accents[2] * (0.08 * u.treb);
    return vec4<f32>(col * u.fade, u.fade);
}
