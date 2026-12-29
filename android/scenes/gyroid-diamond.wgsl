// native/gyroid-diamond: Schwarz's Diamond surface as a dark cathedral,
// colored through the three accent colors.
//
// Schwarz D is the level set D = 0 of
//     D(p) = sin x sin y sin z + sin x cos y cos z
//          + cos x sin y cos z + cos x cos y sin z,
// the minimal surface of the diamond lattice: two interpenetrating
// tetrahedral networks, the twin of the gyroid (same Bonnet family, turned
// all the way to its flat point). Where the gyroid is all handed spirals,
// the diamond is vaulted halls: this scene keeps the walls near-black and
// lets the fog carry the light, so the structure arrives as silhouette and
// rim, hall after hall out of the dark.
//
// The mids breathe the fog's density and the bass deepens the halls (the
// level value drifts with it); the kick is a warmth rising through the fog,
// never a flash.
//
// Each gradient component of D is cos x cos(y-z) - sin x sin(y+z), bounded
// by sqrt(2), so |D|/2 is a safe step and the march is a sphere trace.

const TAU: f32 = 6.283185307179586;
const K: f32 = 1.55;
const FAR: f32 = 8.5;
const STEPS: i32 = 44;
const LIPS: f32 = 2.1;

fn dia(q: vec3<f32>) -> f32 {
    return sin(q.x) * sin(q.y) * sin(q.z) + sin(q.x) * cos(q.y) * cos(q.z)
         + cos(q.x) * sin(q.y) * cos(q.z) + cos(q.x) * cos(q.y) * sin(q.z);
}

fn dia_grad(q: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        cos(q.x) * cos(q.y - q.z) - sin(q.x) * sin(q.y + q.z),
        cos(q.y) * cos(q.z - q.x) - sin(q.y) * sin(q.z + q.x),
        cos(q.z) * cos(q.x - q.y) - sin(q.z) * sin(q.x + q.y),
    );
}

fn drift(t: f32, fl: vec3<f32>) -> vec3<f32> {
    let a = t * TAU / 3600.0;
    var p = vec3<f32>(
        3.1 * sin(7.9 * a + 0.8) + 0.6 * sin(3.1 * a),
        2.9 * sin(9.3 * a + 2.6) + 0.5 * sin(4.3 * a + 1.0),
        3.3 * sin(6.7 * a + 4.9) + 0.5 * sin(2.7 * a + 0.3),
    );
    // climbed toward a channel's spine, so the vaults stand off at arm's length
    for (var i = 0; i < 6; i = i + 1) {
        let q = p * K - fl;
        let v = dia(q);
        let g = dia_grad(q);
        let err = v - 1.0 * sign(v);
        let step = clamp(err / max(dot(g, g), 0.35), -0.7, 0.7);
        p = p - g * (step / K);
    }
    return p;
}

fn flow(t: f32) -> vec3<f32> {
    let a = t * TAU / 3600.0;
    return vec3<f32>(
        1.6 * sin(1.7 * a + 1.1),
        1.8 * sin(2.1 * a + 3.3),
        1.5 * sin(1.3 * a + 5.0),
    );
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let aspect = u.resolution.x / max(u.resolution.y, 1.0);
    let bass = 1.0 - exp(-1.4 * u.bass);
    let level = 0.30 * (bass - 0.55);
    let fl = flow(u.time);
    let ro = drift(u.time, fl);
    let ta = drift(u.time + 1.7, fl);
    let fwd = normalize(ta - ro);
    let roll = 0.26 * sin(u.time * 0.083);
    let sright = normalize(cross(fwd, vec3<f32>(0.0, 1.0, 0.0)));
    let right = sright * cos(roll) + cross(fwd, sright) * sin(roll);
    let up = cross(right, fwd);
    let px = (in.uv - vec2<f32>(0.5)) * vec2<f32>(2.0 * aspect, 2.0);
    let rd = normalize(fwd * 1.3 + right * px.x + up * px.y);

    // the mids thin and thicken the air itself
    let fogd = 0.22 + 0.18 * clamp(u.mid * 0.55, 0.0, 1.0);

    var t = 0.0;
    var glow = 0.0;
    var hit = false;
    var p = ro;
    for (var i = 0; i < STEPS; i = i + 1) {
        p = ro + rd * t;
        let f = dia(p * K - fl) - level;
        let d = abs(f) / (K * LIPS);
        glow = glow + exp(-2.2 * abs(f)) * max(d, 0.02);
        let eps = 0.0010 + 0.0016 * t;
        if (d < eps) {
            hit = true;
            break;
        }
        t = t + min(d * 0.95, 0.6);
        if (t > FAR) {
            break;
        }
    }

    // luminous fog, dark structure: the inverse of a lit cave. The airlight
    // is gathered over the hall's own depth, not the march's far plane.
    let fog_amt = 1.0 - exp(-fogd * min(t, 2.2));
    let fogc = u.accents[2] * 0.16 + u.accents[0] * 0.06 + u.accents[1] * 0.04;
    var col = fogc * fog_amt;
    if (hit) {
        var n = normalize(dia_grad(p * K - fl));
        if (dot(n, rd) > 0.0) {
            n = -n;
        }
        // the walls are near-black stone; the light is only their rim
        let rim = pow(clamp(1.0 + dot(n, rd), 0.0, 1.0), 3.0);
        var surf = u.accents[0] * 0.06 + u.accents[1] * (0.10 * rim) + u.accents[2] * (0.30 * rim * rim);
        col = mix(surf, fogc * 1.7, fog_amt);
    }
    col = col + u.accents[2] * (glow * 0.20) + u.accents[0] * (glow * 0.06);

    let kick = exp(-6.0 * fract(u.beat));
    col = col * (0.70 + 0.40 * kick) + u.accents[2] * (0.12 * kick);
    col = col + u.accents[1] * (0.10 * u.treb * u.treb);
    return vec4<f32>(col * u.fade, u.fade);
}
