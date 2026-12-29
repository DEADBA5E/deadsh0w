// native/gyroid-quasi: a quasiperiodic minimal foam — six plane waves
// standing at the golden angle's angles, colored through the three accent
// colors.
//
// Four waves at tetrahedral angles standing in phase give the gyroid; the
// sum here is the next case, the six fivefold directions of the icosahedron,
// (0, ±1, ±τ), (±1, ±τ, 0), (±τ, 0, ±1) with τ the golden ratio:
//     Q(p) = sum_i cos(k_i . p)
// Because τ is irrational the six waves never agree twice: the sum is a
// quasiperiodic function and its zero set is an aperiodic bicontinuous
// foam — the diffraction physics of an icosahedral quasicrystal made into
// country. It is the one scene here that is not periodic: no cell, no
// repeat, forever, by construction.
//
// It is drawn as depth: the fog closes off a few wavelengths in, and the
// near foam's faces are tinted in strata by how far along the ray they were
// met, so the foam reads as an infinite mineral section. The bass opens and
// closes the pores (the level breathes), the kick warms the deep fog.
//
// The six k_i are unit vectors, so |grad Q| <= 6 and |Q|/6.4 bounds the
// true distance: a safe sphere trace.

const TAU: f32 = 6.283185307179586;
// the golden ratio and the icosahedral wavevectors' normalizer
const PHI: f32 = 1.618033988749895;
const W: f32 = 0.5257311121191336; // 1/sqrt(1+phi^2)
const FAR: f32 = 8.0;
const STEPS: i32 = 44;
const LIPS: f32 = 6.4;
const FOG: f32 = 0.40;

fn quasi(q: vec3<f32>) -> f32 {
    return cos((q.y + PHI * q.z) * W) + cos((q.y - PHI * q.z) * W)
         + cos((q.z + PHI * q.x) * W) + cos((q.z - PHI * q.x) * W)
         + cos((q.x + PHI * q.y) * W) + cos((q.x - PHI * q.y) * W);
}

fn quasi_grad(q: vec3<f32>) -> vec3<f32> {
    let e = 0.015;
    return vec3<f32>(
        quasi(q + vec3<f32>(e, 0.0, 0.0)) - quasi(q - vec3<f32>(e, 0.0, 0.0)),
        quasi(q + vec3<f32>(0.0, e, 0.0)) - quasi(q - vec3<f32>(0.0, e, 0.0)),
        quasi(q + vec3<f32>(0.0, 0.0, e)) - quasi(q - vec3<f32>(0.0, 0.0, e)),
    ) / (2.0 * e);
}

fn drift(t: f32, fl: vec3<f32>) -> vec3<f32> {
    let a = t * TAU / 3600.0;
    var p = vec3<f32>(
        3.4 * sin(6.1 * a + 0.4) + 0.7 * sin(2.9 * a + 1.8),
        3.1 * sin(7.7 * a + 2.7) + 0.6 * sin(3.7 * a),
        3.6 * sin(5.3 * a + 4.6) + 0.7 * sin(2.3 * a + 0.5),
    );
    // climbed toward a pore's spine, so the foam's faces stand off
    for (var i = 0; i < 6; i = i + 1) {
        let q = p * 0.8 - fl;
        let v = quasi(q);
        let g = quasi_grad(q);
        let err = v - 2.0 * sign(v);
        let step = clamp(err / max(dot(g, g), 1.2), -0.5, 0.5);
        p = p - g * (step / 0.8);
    }
    return p;
}

fn flow(t: f32) -> vec3<f32> {
    let a = t * TAU / 3600.0;
    return vec3<f32>(
        2.2 * sin(1.1 * a + 1.5),
        2.0 * sin(1.4 * a + 3.8),
        2.4 * sin(0.9 * a + 5.3),
    );
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let aspect = u.resolution.x / max(u.resolution.y, 1.0);
    let bass = 1.0 - exp(-1.4 * u.bass);
    let level = 0.55 * (bass - 0.5);
    let fl = flow(u.time);
    let ro = drift(u.time, fl);
    let ta = drift(u.time + 1.9, fl);
    let fwd = normalize(ta - ro);
    let roll = 0.22 * sin(u.time * 0.061);
    let sright = normalize(cross(fwd, vec3<f32>(0.0, 1.0, 0.0)));
    let right = sright * cos(roll) + cross(fwd, sright) * sin(roll);
    let up = cross(right, fwd);
    let px = (in.uv - vec2<f32>(0.5)) * vec2<f32>(2.0 * aspect, 2.0);
    let rd = normalize(fwd * 1.3 + right * px.x + up * px.y);

    var t = 0.0;
    var hit = false;
    var p = ro;
    for (var i = 0; i < STEPS; i = i + 1) {
        p = ro + rd * t;
        let f = quasi(p * 0.8 - fl) - level;
        let d = abs(f) / (0.8 * LIPS);
        let eps = 0.0012 + 0.0019 * t;
        if (d < eps) {
            hit = true;
            break;
        }
        t = t + min(d * 0.95, 0.7);
        if (t > FAR) {
            break;
        }
    }

    // strata through the three accents, fading into a warm dark; the
    // airlight is gathered over the pores' own depth
    let fog_amt = 1.0 - exp(-FOG * min(t, 2.2));
    let fogc = u.accents[0] * 0.06 + u.accents[2] * 0.03;
    var col = fogc * fog_amt;
    if (hit) {
        var n = normalize(quasi_grad(p * 0.8 - fl));
        if (dot(n, rd) > 0.0) {
            n = -n;
        }
        let key = normalize(vec3<f32>(0.5, 0.7, 0.4));
        let dif = pow(0.5 + 0.5 * dot(n, key), 1.3);
        // the stratum a face lies on: hue drifts with depth along the ray
        let x = fract(t * 0.42) * 3.0;
        let i = u32(x);
        let fr = smoothstep(0.0, 1.0, x - f32(i));
        let stratum = mix(u.accents[i % 3u], u.accents[(i + 1u) % 3u], fr);
        var surf = stratum * (0.18 + 0.9 * dif);
        let spec = pow(max(dot(reflect(rd, n), key), 0.0), 26.0) * (0.15 + 0.4 * u.treb);
        surf = surf + stratum * spec;
        col = mix(surf, fogc * 1.6, fog_amt);
    }

    let kick = exp(-6.0 * fract(u.beat));
    col = col * (0.72 + 0.45 * kick) + u.accents[1] * (0.18 * kick);
    col = col + u.accents[2] * (0.08 * u.treb);
    return vec4<f32>(col * u.fade, u.fade);
}
