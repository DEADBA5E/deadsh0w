// native/gyroid-iwp: the IWP surface held near its pinch-off, an endless
// molecular model of glowing nodes and struts, colored through the three
// accent colors.
//
// Schoen's IWP ("I-graph, Wrapped Package") is the level set
//     I(p) = 2 (cos x cos y + cos y cos z + cos z cos x)
//          - (cos 2x + cos 2y + cos 2z) = t.
// At t = 0 it is a balanced minimal surface of body-centred tunnels; as t
// rises the tunnels narrow at their middles and the structure gathers into
// nodes joined by throats — the same pinch-off a diblock copolymer goes
// through when its gyroid phase lets go. This scene holds the level near
// that transition (t ~ 1.4, pumped a little by the bass), so what you fly
// past is a chemistry made of light: cells of struts and nodes, each node
// swelling where the surface's own gradient slackens.
//
// |grad I| stays under 3 sqrt(3) = 5.2 (each component is
// -2 sin x (cos y + cos z) + 2 sin 2x), so |I|/5.6 bounds the true distance
// and the march is a safe sphere trace.

const TAU: f32 = 6.283185307179586;
const K: f32 = 1.85;
const FAR: f32 = 8.0;
const STEPS: i32 = 46;
const LIPS: f32 = 5.6;
const FOG: f32 = 0.34;

fn iwp(q: vec3<f32>) -> f32 {
    let c = cos(q);
    let c2 = cos(2.0 * q);
    return 2.0 * (c.x * c.y + c.y * c.z + c.z * c.x) - (c2.x + c2.y + c2.z);
}

fn iwp_grad(q: vec3<f32>) -> vec3<f32> {
    let s = sin(q);
    let c = cos(q);
    let s2 = sin(2.0 * q);
    return vec3<f32>(
        -2.0 * s.x * (c.y + c.z) + 2.0 * s2.x,
        -2.0 * s.y * (c.z + c.x) + 2.0 * s2.y,
        -2.0 * s.z * (c.x + c.y) + 2.0 * s2.z,
    );
}

fn drift(t: f32, fl: vec3<f32>, level: f32) -> vec3<f32> {
    let a = t * TAU / 3600.0;
    var p = vec3<f32>(
        2.7 * sin(8.3 * a + 0.5) + 0.5 * sin(3.9 * a + 2.4),
        2.4 * sin(10.1 * a + 3.1) + 0.4 * sin(4.9 * a),
        2.9 * sin(7.1 * a + 5.5) + 0.5 * sin(2.9 * a + 1.2),
    );
    // pushed deep into the void around the lattice, so the struts and nodes
    // hang in open space ahead
    for (var i = 0; i < 6; i = i + 1) {
        let q = p * K - fl;
        let v = iwp(q);
        let g = iwp_grad(q);
        let err = v + 2.5;
        let step = clamp(err / max(dot(g, g), 2.0), -0.5, 0.5);
        p = p - g * (step / K);
    }
    return p;
}

fn flow(t: f32) -> vec3<f32> {
    let a = t * TAU / 3600.0;
    return vec3<f32>(
        1.2 * sin(1.9 * a + 2.8),
        1.4 * sin(1.5 * a + 0.6),
        1.3 * sin(2.3 * a + 4.2),
    );
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let aspect = u.resolution.x / max(u.resolution.y, 1.0);
    let bass = 1.0 - exp(-1.4 * u.bass);
    // near the pinch: the bass swells the nodes and thins the throats
    let level = 1.35 + 0.35 * (bass - 0.5);
    let fl = flow(u.time);
    let ro = drift(u.time, fl, level);
    let ta = drift(u.time + 1.6, fl, level);
    let fwd = normalize(ta - ro);
    let roll = 0.2 * sin(u.time * 0.067);
    let sright = normalize(cross(fwd, vec3<f32>(0.0, 1.0, 0.0)));
    let right = sright * cos(roll) + cross(fwd, sright) * sin(roll);
    let up = cross(right, fwd);
    let px = (in.uv - vec2<f32>(0.5)) * vec2<f32>(2.0 * aspect, 2.0);
    let rd = normalize(fwd * 1.3 + right * px.x + up * px.y);

    var t = 0.0;
    var glow = 0.0;
    var hit = false;
    var p = ro;
    var q = vec3<f32>(0.0);
    for (var i = 0; i < STEPS; i = i + 1) {
        p = ro + rd * t;
        q = p * K - fl;
        let f = iwp(q) - level;
        let d = abs(f) / (K * LIPS);
        glow = glow + exp(-1.5 * abs(f)) * max(d, 0.02);
        let eps = 0.0014 + 0.0018 * t;
        if (d < eps) {
            hit = true;
            break;
        }
        t = t + min(d * 0.95, 0.6);
        if (t > FAR) {
            break;
        }
    }

    let fog_amt = 1.0 - exp(-FOG * min(t, 2.0));
    let fogc = u.accents[0] * 0.09 + u.accents[2] * 0.04;
    var col = fogc * fog_amt;
    if (hit) {
        let e = 0.02;
        let g = iwp_grad(q) * (2.0 * e);
        var n = normalize(g);
        // where the gradient slackens the node swells: it carries the light
        let node = 1.0 - clamp(length(g) / (2.0 * e * 4.0), 0.0, 1.0);
        if (dot(n, rd) > 0.0) {
            n = -n;
        }
        let key = normalize(vec3<f32>(0.55, 0.65, 0.4));
        let dif = pow(0.5 + 0.5 * dot(n, key), 1.4);
        // struts dark, nodes lit: the gradient magnitude is the emissive map
        var surf = mix(u.accents[0] * 0.5, u.accents[1] * 0.9, dif);
        surf = surf + u.accents[2] * (node * node * (0.55 + 0.35 * u.treb));
        col = mix(surf, fogc * 1.6, fog_amt);
    }
    col = col + u.accents[2] * (glow * 0.10) + u.accents[1] * (glow * 0.07);

    let kick = exp(-6.0 * fract(u.beat));
    col = col * (0.72 + 0.45 * kick) + u.accents[1] * (0.18 * kick);
    col = col + u.accents[2] * (0.08 * u.treb);
    return vec4<f32>(col * u.fade, u.fade);
}
