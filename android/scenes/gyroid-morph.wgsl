// native/gyroid-morph: the gyroid turning into the lidinoid and back, a
// topological phase transition played by the music, colored through the
// three accent colors.
//
// The gyroid and the lidinoid share a symmetry, so their potentials can be
// blended continuously:
//     F(p, s) = (1 - s) G(p) / sqrt(3)  +  s L(p) / 2.35,
// and every intermediate level set F = 0 is a real triply periodic surface
// of the same family — the handles let go and rejoin in the lidinoid's
// tighter knot as s crosses the middle, the pinch-offs a copolymer melt
// passes through. The camera barely moves; the surface itself is the
// animation, the mids pushing it along the family while a slow cycle sweeps
// the whole route there and back.
//
// Both terms are normalized so their gradients are bounded by 1, so the
// blend's is too, and |F| * 0.8 is a safe sphere trace. Near the middle of
// the route the surface passes through its pinches; the pixel-scaled
// epsilon and the fog keep those honest.

const TAU: f32 = 6.283185307179586;
const K: f32 = 2.3;
const FAR: f32 = 7.0;
const STEPS: i32 = 44;
const FOG: f32 = 0.34;

fn gyro(p: vec3<f32>) -> f32 {
    return (sin(p.x) * cos(p.y) + sin(p.y) * cos(p.z) + sin(p.z) * cos(p.x)) / 1.732;
}

fn lidi(q: vec3<f32>) -> f32 {
    let s2 = vec3<f32>(sin(2.0 * q.x), sin(2.0 * q.y), sin(2.0 * q.z));
    let c2 = vec3<f32>(cos(2.0 * q.x), cos(2.0 * q.y), cos(2.0 * q.z));
    return (0.5 * (s2.x * cos(q.y) * sin(q.z) + s2.y * cos(q.z) * sin(q.x)
                 + s2.z * cos(q.x) * sin(q.y))
          - 0.5 * (c2.x * c2.y + c2.y * c2.z + c2.z * c2.x)) / 2.35;
}

fn field(p: vec3<f32>, s: f32, fl: vec3<f32>) -> f32 {
    let q = p * K - fl;
    return mix(gyro(q), lidi(q), s);
}

fn drift(t: f32, s: f32, fl: vec3<f32>) -> vec3<f32> {
    let a = t * TAU / 3600.0;
    var p = vec3<f32>(
        1.1 * sin(5.3 * a + 1.1) + 0.3 * sin(2.1 * a),
        1.0 * sin(6.7 * a + 3.0) + 0.3 * sin(3.3 * a + 0.7),
        1.2 * sin(4.1 * a + 5.2) + 0.3 * sin(2.9 * a + 1.9),
    );
    // climbed toward the moving surface's channel spine, so the re-tiling
    // walls stand off as they let go and rejoin
    for (var i = 0; i < 6; i = i + 1) {
        let v = field(p, s, fl);
        let e = 0.012;
        let g = vec3<f32>(
            field(p + vec3<f32>(e, 0.0, 0.0), s, fl) - field(p - vec3<f32>(e, 0.0, 0.0), s, fl),
            field(p + vec3<f32>(0.0, e, 0.0), s, fl) - field(p - vec3<f32>(0.0, e, 0.0), s, fl),
            field(p + vec3<f32>(0.0, 0.0, e), s, fl) - field(p - vec3<f32>(0.0, 0.0, e), s, fl),
        );
        let err = v - 0.45 * sign(v);
        let step = clamp(err / max(dot(g, g), 0.05), -0.5, 0.5);
        p = p - g * step;
    }
    return p;
}

fn flow(t: f32) -> vec3<f32> {
    let a = t * TAU / 3600.0;
    return vec3<f32>(
        1.4 * sin(1.7 * a + 0.5),
        1.2 * sin(2.3 * a + 2.7),
        1.5 * sin(1.3 * a + 4.6),
    );
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let aspect = u.resolution.x / max(u.resolution.y, 1.0);
    // the route along the family: a slow sweep, the mids leaning on it
    let s = clamp(0.5 + 0.42 * sin(u.time * TAU / 47.0) + 0.18 * (clamp(u.mid * 0.55, 0.0, 1.0) - 0.5), 0.0, 1.0);
    let fl = flow(u.time);
    let ro = drift(u.time, s, fl);
    let ta = drift(u.time + 2.2, s, fl);
    let fwd = normalize(ta - ro);
    let sright = normalize(cross(fwd, vec3<f32>(0.0, 1.0, 0.0)));
    let up = cross(sright, fwd);
    let px = (in.uv - vec2<f32>(0.5)) * vec2<f32>(2.0 * aspect, 2.0);
    let rd = normalize(fwd * 1.3 + sright * px.x + up * px.y);

    var t = 0.0;
    var glow = 0.0;
    var hit = false;
    var p = ro;
    for (var i = 0; i < STEPS; i = i + 1) {
        p = ro + rd * t;
        let f = field(p, s, fl);
        let d = abs(f) / K * 0.8;
        glow = glow + exp(-3.0 * abs(f)) * max(d, 0.02);
        let eps = 0.0009 + 0.0016 * t;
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
    let fogc = u.accents[0] * 0.07 + u.accents[1] * 0.05;
    var col = fogc * fog_amt;
    if (hit) {
        let e = 0.012;
        var n = normalize(vec3<f32>(
            field(p + vec3<f32>(e, 0.0, 0.0), s, fl) - field(p - vec3<f32>(e, 0.0, 0.0), s, fl),
            field(p + vec3<f32>(0.0, e, 0.0), s, fl) - field(p - vec3<f32>(0.0, e, 0.0), s, fl),
            field(p + vec3<f32>(0.0, 0.0, e), s, fl) - field(p - vec3<f32>(0.0, 0.0, e), s, fl),
        ));
        if (dot(n, rd) > 0.0) {
            n = -n;
        }
        let key = normalize(vec3<f32>(0.5, 0.72, 0.4));
        let dif = pow(0.5 + 0.5 * dot(n, key), 1.25);
        let spec = pow(max(dot(reflect(rd, n), key), 0.0), 32.0) * (0.15 + 0.4 * u.treb);
        // porcelain: the mid and hot accents fired together, the cool one in
        // the shadow — and the glaze warms as the surface approaches the
        // lidinoid's end of the route
        var surf = mix(u.accents[0] * 0.6, mix(u.accents[1], u.accents[2], 0.35 + 0.3 * s), dif);
        let pal = (u.accents[0] + u.accents[1] + u.accents[2]) / 3.0;
        surf = surf + pal * spec;
        col = mix(surf, fogc * 1.6, fog_amt);
    }
    col = col + u.accents[2] * (glow * 0.14);

    let kick = exp(-6.0 * fract(u.beat));
    col = col * (0.72 + 0.45 * kick) + u.accents[1] * (0.18 * kick);
    col = col + u.accents[2] * (0.08 * u.treb);
    return vec4<f32>(col * u.fade, u.fade);
}
