// native/gyroid-lidinoid: the lidinoid, a flight through it, its faces tinted
// by which way they face, colored through the three accent colors.
//
// The lidinoid (Lidin, 1990) is the level set L = 0 of
//     L(p) = (sin 2x cos y sin z + sin 2y cos z sin x + sin 2z cos x sin y) / 2
//          - (cos 2x cos 2y + cos 2y cos 2z + cos 2z cos 2x) / 2,
// a triply periodic minimal surface of the same gyroidal family but knotted
// tighter: each chamber joins three ways, and the tunnels double back where
// the gyroid's run straight. It is drawn like the soap-film plates of the
// old mathematics atlases: each face takes its color from the direction it
// faces, the three accents standing for the three axes of space, so the
// surface reads as an iridescent mineral and its orientation field is
// visible at a glance.
//
// The bass rocks the whole lattice (a slow tilt of the world), the mids
// thicken the walls, the kick is the usual warmth, the treble a wet glint.
//
// |grad L| stays under 3 sqrt(3)/2 = 2.6, so |L|/3.0 bounds the true
// distance and the march is a safe sphere trace.

const TAU: f32 = 6.283185307179586;
const K: f32 = 2.1;
const FAR: f32 = 7.5;
const STEPS: i32 = 46;
const LIPS: f32 = 3.0;
const FOG: f32 = 0.38;

fn lidi(q: vec3<f32>) -> f32 {
    let s2 = vec3<f32>(sin(2.0 * q.x), sin(2.0 * q.y), sin(2.0 * q.z));
    let c2 = vec3<f32>(cos(2.0 * q.x), cos(2.0 * q.y), cos(2.0 * q.z));
    return 0.5 * (s2.x * cos(q.y) * sin(q.z) + s2.y * cos(q.z) * sin(q.x)
                + s2.z * cos(q.x) * sin(q.y))
         - 0.5 * (c2.x * c2.y + c2.y * c2.z + c2.z * c2.x);
}

fn lidi_grad(q: vec3<f32>) -> vec3<f32> {
    let e = 0.012;
    return vec3<f32>(
        lidi(q + vec3<f32>(e, 0.0, 0.0)) - lidi(q - vec3<f32>(e, 0.0, 0.0)),
        lidi(q + vec3<f32>(0.0, e, 0.0)) - lidi(q - vec3<f32>(0.0, e, 0.0)),
        lidi(q + vec3<f32>(0.0, 0.0, e)) - lidi(q - vec3<f32>(0.0, 0.0, e)),
    ) / (2.0 * e);
}

fn drift(t: f32) -> vec3<f32> {
    let a = t * TAU / 3600.0;
    var p = vec3<f32>(
        2.2 * sin(11.3 * a + 1.9) + 0.4 * sin(4.7 * a),
        2.5 * sin(8.9 * a + 3.7) + 0.5 * sin(3.1 * a + 0.8),
        2.3 * sin(12.7 * a + 5.3) + 0.4 * sin(5.9 * a + 2.2),
    );
    // climbed toward a channel's spine, so the knotted walls stand off
    for (var i = 0; i < 6; i = i + 1) {
        let q = p * K;
        let v = lidi(q);
        let g = lidi_grad(q);
        let err = v - 0.8 * sign(v);
        let step = clamp(err / max(dot(g, g), 0.5), -0.6, 0.6);
        p = p - g * (step / K);
    }
    return p;
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let aspect = u.resolution.x / max(u.resolution.y, 1.0);
    let bass = 1.0 - exp(-1.4 * u.bass);
    let level = 0.20 * (clamp(u.mid * 0.6, 0.0, 1.0) - 0.5);
    // the bass rocks the lattice, slowly
    let tilt = 0.30 * (bass - 0.5) + 0.2 * sin(u.time * 0.07);
    let ct = vec2<f32>(cos(tilt), sin(tilt));

    let ro = drift(u.time);
    let ta = drift(u.time + 1.5);
    let fwd = normalize(ta - ro);
    let sright = normalize(cross(fwd, vec3<f32>(0.0, 1.0, 0.0)));
    let up = cross(sright, fwd);
    let px = (in.uv - vec2<f32>(0.5)) * vec2<f32>(2.0 * aspect, 2.0);
    let rd = normalize(fwd * 1.3 + sright * px.x + up * px.y);

    var t = 0.0;
    var glow = 0.0;
    var hit = false;
    var p = ro;
    var q = vec3<f32>(0.0);
    for (var i = 0; i < STEPS; i = i + 1) {
        p = ro + rd * t;
        // the tilted world
        let xy = vec2<f32>(p.x * ct.x - p.y * ct.y, p.x * ct.y + p.y * ct.x);
        q = vec3<f32>(xy, p.z) * K;
        let f = lidi(q) - level;
        let d = abs(f) / (K * LIPS);
        glow = glow + exp(-2.4 * abs(f)) * max(d, 0.02);
        let eps = 0.0012 + 0.0016 * t;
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
    let fogc = u.accents[0] * 0.08 + u.accents[1] * 0.06;
    var col = fogc * fog_amt;
    if (hit) {
        let n0 = lidi_grad(q) * 0.024;
        var n = normalize(vec3<f32>(n0.x * ct.x + n0.y * ct.y, -n0.x * ct.y + n0.y * ct.x, n0.z));
        if (dot(n, rd) > 0.0) {
            n = -n;
        }
        // the soap-film atlas: color by which way the face points
        let an = abs(n);
        var surf = u.accents[0] * an.x + u.accents[1] * an.y + u.accents[2] * an.z;
        let key = normalize(vec3<f32>(0.5, 0.7, 0.45));
        let shade = 0.30 + 0.70 * pow(0.5 + 0.5 * dot(n, key), 1.3);
        let spec = pow(max(dot(reflect(rd, n), key), 0.0), 28.0) * (0.15 + 0.5 * u.treb);
        let pal = (u.accents[0] + u.accents[1] + u.accents[2]) / 3.0;
        surf = surf * shade + pal * spec;
        col = mix(surf, fogc * 1.6, fog_amt);
    }
    col = col + u.accents[1] * (glow * 0.10);

    let kick = exp(-6.0 * fract(u.beat));
    col = col * (0.72 + 0.45 * kick) + u.accents[1] * (0.18 * kick);
    col = col + u.accents[2] * (0.08 * u.treb);
    return vec4<f32>(col * u.fade, u.fade);
}
