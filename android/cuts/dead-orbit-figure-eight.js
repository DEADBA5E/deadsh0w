// dead-orbit-figure-eight — the three-body figure-eight choreography.
//
// Three equal masses chase each other round a single lemniscate, the periodic
// orbit Chenciner and Montgomery proved exists: at any instant the three are a
// third of a period apart on the one curve. We integrate one period of the
// planar three-body problem with Newtonian gravity (a fixed RK4 pass, once, at
// load) and lay it down; the bodies then ride the recorded orbit, trails
// smeared behind them. The lows stretch the eight, the highs brighten the
// beads, every beat a pulse travels the curve. A drop tightens the eight and
// lets it spring back. Light on nothing: the space between is transparent.

const TAU = Math.PI * 2;

// --- the reading's beat clock, inlined ---
function clock(r, t) {
  const beats = r.beats, bars = r.bars, len = 60 / r.bpm;
  const find = (a) => {
    let lo = 0, hi = a.length;
    while (lo < hi) { const m = (lo + hi) >> 1; if (a[m] <= t) lo = m + 1; else hi = m; }
    return lo - 1;
  };
  const b = find(beats), bar = find(bars);
  const phase = b < 0 ? 0 : Math.min(1, (t - beats[b]) / ((b + 1 < beats.length ? beats[b + 1] : beats[b] + len) - beats[b]));
  const e = r.energy, hz = e.hz, u = Math.max(0, Math.min(e.full.length - 1, t * hz));
  const i = Math.floor(u), j = Math.min(e.full.length - 1, i + 1), f = u - i;
  const lerp = (a) => a[i] + (a[j] - a[i]) * f;
  return { beat: b, phase, bar, low: lerp(e.low), mid: lerp(e.mid), high: lerp(e.high), full: lerp(e.full) };
}

function lastDrop(r, t) {
  let out = null, n = -1;
  for (const m of r.moments) { if (m.t > t) break; if (m.kind === "drop") { n++; out = m; } }
  return out && { ...out, n, age: t - out.t };
}

// --- one period of the figure-eight, integrated once at load ---
// Chenciner–Montgomery initial conditions, G = m = 1, period ≈ 6.32591398.
const PERIOD = 6.32591398;
const SAMPLES = 720;                 // points per body per period
let orbit = null;                    // Float32Array [SAMPLES][3][2], filled lazily

function computeOrbit() {
  let s = [
    0.97000436, -0.24308753, -0.97000436, 0.24308753, 0, 0,            // positions
    0.4662036850, 0.4323657300, 0.4662036850, 0.4323657300, -0.93240737, -0.86473146, // velocities
  ];
  const acc = (p) => {
    const a = [0, 0, 0, 0, 0, 0];
    for (let i = 0; i < 3; i++) for (let j = 0; j < 3; j++) {
      if (i === j) continue;
      const dx = p[2 * j] - p[2 * i], dy = p[2 * j + 1] - p[2 * i + 1];
      const r = Math.hypot(dx, dy), f = 1 / (r * r * r);
      a[2 * i] += f * dx; a[2 * i + 1] += f * dy;
    }
    return a;
  };
  const deriv = (st) => st.slice(6).concat(acc(st));
  const add = (a, b, k) => a.map((x, i) => x + b[i] * k);
  const dt = PERIOD / SAMPLES;
  orbit = new Float32Array(SAMPLES * 6);
  for (let k = 0; k < SAMPLES; k++) {
    for (let i = 0; i < 6; i++) orbit[k * 6 + i] = s[i];
    const k1 = deriv(s), k2 = deriv(add(s, k1, dt / 2)), k3 = deriv(add(s, k2, dt / 2)), k4 = deriv(add(s, k3, dt));
    s = add(add(add(s, k1, dt / 6), k2, dt / 3), k3, dt / 6); s = add(s, k4, dt / 6);
  }
}

// position of body b at phase u ∈ [0,1) of the period, linearly interpolated
function bodyAt(b, u) {
  u = ((u % 1) + 1) % 1;
  const x = u * SAMPLES, i = Math.floor(x) % SAMPLES, j = (i + 1) % SAMPLES, f = x - Math.floor(x);
  const oi = i * 6 + b * 2, oj = j * 6 + b * 2;
  return [orbit[oi] + (orbit[oj] - orbit[oi]) * f, orbit[oi + 1] + (orbit[oj + 1] - orbit[oi + 1]) * f];
}

export default {
  name: "dead-orbit-figure-eight",
  about: "the three-body figure-eight choreography: three equal masses chasing round one lemniscate, a real periodic orbit of Newtonian gravity; a drop tightens and releases it",
  inputs: ["reading", "moments", "lanes"],

  draw(ctx, t, shape, input) {
    if (!orbit) computeOrbit();
    const r = input.reading;
    const c = clock(r, t);
    const { w, h } = shape;
    const d = lastDrop(r, t);

    const cx = w / 2, cy = h / 2;
    // a drop squeezes the eight in for a beat, then it springs back
    let squeeze = 0;
    if (d && d.age < 60 / r.bpm * 2) {
      const k = d.age / (60 / r.bpm * 2);
      squeeze = 0.22 * (1 - k) * (1 - k);
    }
    const sx = Math.min(w, h) * 0.46 * (1 - squeeze) * (0.92 + 0.2 * c.low);
    const sy = sx * (0.34 + 0.06 * c.mid);   // the eight is three times wider than tall
    const beat = Math.pow(1 - c.phase, 2);
    const u = t / (PERIOD * 2.2) + c.bar * 0.0; // one lap every couple of periods of the music's choosing

    ctx.clearRect(0, 0, w, h);
    ctx.globalCompositeOperation = "lighter";
    ctx.lineJoin = ctx.lineCap = "round";

    const P = (p) => [cx + p[0] * sx, cy + p[1] * sy];

    // the shared curve, faint: the path all three obey
    ctx.strokeStyle = `rgba(255,246,232,${0.10 + 0.08 * c.mid})`;
    ctx.lineWidth = 1;
    ctx.beginPath();
    for (let k = 0; k <= 240; k++) {
      const p = P(bodyAt(0, k / 240));
      k === 0 ? ctx.moveTo(p[0], p[1]) : ctx.lineTo(p[0], p[1]);
    }
    ctx.closePath();
    ctx.stroke();

    // a pulse that runs the curve on the beat
    const pulseU = ((t - r.beats[Math.max(0, c.beat)]) / (60 / r.bpm)) * 0.5;
    if (c.beat >= 0 && pulseU < 1) {
      ctx.strokeStyle = `rgba(255,252,250,${0.35 * (1 - pulseU)})`;
      ctx.lineWidth = 1.6;
      ctx.beginPath();
      const uu = (Math.floor(u) + pulseU) % 1;
      for (let k = 0; k <= 60; k++) {
        const p = P(bodyAt(0, uu + (k / 60) * 0.08));
        k === 0 ? ctx.moveTo(p[0], p[1]) : ctx.lineTo(p[0], p[1]);
      }
      ctx.stroke();
    }

    // the three bodies, a third of a period apart, with smeared trails
    for (let b = 0; b < 3; b++) {
      const ub = u + b / 3;
      // trail: recent positions, fading
      ctx.beginPath();
      const TRAIL = 44;
      for (let k = TRAIL; k >= 0; k--) {
        const p = P(bodyAt(b, ub - (k / TRAIL) * 0.16));
        k === TRAIL ? ctx.moveTo(p[0], p[1]) : ctx.lineTo(p[0], p[1]);
      }
      ctx.strokeStyle = `rgba(255,250,242,${0.30 + 0.30 * c.high})`;
      ctx.lineWidth = 1.4 + 1.6 * c.high;
      ctx.stroke();

      // the bead
      const p = P(bodyAt(b, ub));
      const pr = (3.2 + 2.6 * c.full + 2.6 * beat) * (1 + 0.1 * b);
      const g = ctx.createRadialGradient(p[0], p[1], 0, p[0], p[1], pr * 3.2);
      g.addColorStop(0, `rgba(255,255,250,${0.55 + 0.4 * beat})`);
      g.addColorStop(0.35, `rgba(255,250,240,${0.28 + 0.2 * c.high})`);
      g.addColorStop(1, "rgba(255,240,220,0)");
      ctx.fillStyle = g;
      ctx.beginPath(); ctx.arc(p[0], p[1], pr * 3.2, 0, TAU); ctx.fill();
    }

    ctx.globalCompositeOperation = "source-over";
  },
};
