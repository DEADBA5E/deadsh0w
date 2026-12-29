// dead-orbit-venus-earth — the rose Venus draws around Earth over eight years.
//
// Stand on Earth and watch Venus against the stars: its path, geocentric, is an
// epitrochoid — the track of a point carried on a circle whose centre itself
// circles you. Venus laps the Sun thirteen times to Earth's eight, and the
// commensurability closes the curve into a thirteen-petalled rose, the shape
// the Maya and the astronomers knew. Here it is drawn as one continuous thread,
// a bright pen tracing the epitrochoid (R : r in the ratio 13 : 8) once around
// per phrase. The lows widen the rose, the highs sharpen the pen, every beat a
// knot of light at the pen's tip, a drop turns the whole rose by one petal.
// Light on nothing: the dark between the petals stays transparent.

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
  return { beat: b, phase, bar, barPhase: bar < 0 ? 0 : Math.min(1, (t - bars[bar]) / ((bar + 1 < bars.length ? bars[bar + 1] : bars[bar] + len * r.beats_per_bar) - bars[bar])), low: lerp(e.low), mid: lerp(e.mid), high: lerp(e.high), full: lerp(e.full) };
}

function lastDrop(r, t) {
  let out = null, n = -1;
  for (const m of r.moments) { if (m.t > t) break; if (m.kind === "drop") { n++; out = m; } }
  return out && { ...out, n, age: t - out.t };
}

// the epitrochoid: a circle of radius r rolling outside a circle of radius R,
// the pen a distance d from the rolling centre. For 13:8 we take R:r = 8:5 so
// (R+r)/r = 13/5 → thirteen petals closing after five turns of the centre.
function epitrochoid(th, R, rr, d) {
  const a = (R + rr) / rr * th;
  return [(R + rr) * Math.cos(th) - d * Math.cos(a), (R + rr) * Math.sin(th) - d * Math.sin(a)];
}

export default {
  name: "dead-orbit-venus-earth",
  about: "the thirteen-petalled rose Venus traces around Earth: an epitrochoid in the ratio 13:8, drawn as one thread once a phrase; the beat knots the pen, a drop turns the rose",
  inputs: ["reading", "moments", "lanes"],

  draw(ctx, t, shape, input) {
    const r = input.reading;
    const c = clock(r, t);
    const { w, h } = shape;
    const d = lastDrop(r, t);
    const cx = w / 2, cy = h / 2;
    const beat = Math.pow(1 - c.phase, 2);

    // the rose turns by one petal at each drop (13 petals: one petal = TAU/13)
    const turn = (d ? d.n : 0) * (TAU / 13) + (d && d.age < 1 ? (TAU / 13) * Math.min(1, d.age) : 0);

    // R:r = 8:5, the pen at the rolling centre (d = r) for the true loops
    const R = 8, rr = 5, dd = 5;
    const maxR = R + rr + dd;                       // furthest reach, in units
    const scale = (Math.min(w, h) * 0.46) / maxR * (0.9 + 0.24 * c.low);

    // draw the curve: the full rose always present as a faint thread, with the
    // pen sweeping it and a bright edge at the pen. R:r = 8:5, pen at the centre.
    const TOTAL = 5 * TAU;                          // five turns close the rose

    ctx.clearRect(0, 0, w, h);
    ctx.globalCompositeOperation = "lighter";
    ctx.lineJoin = ctx.lineCap = "round";

    // Earth at the centre
    const eg = ctx.createRadialGradient(cx, cy, 0, cx, cy, 10 + 8 * beat);
    eg.addColorStop(0, `rgba(255,255,250,${0.55 + 0.45 * beat})`);
    eg.addColorStop(1, "rgba(255,240,220,0)");
    ctx.fillStyle = eg;
    ctx.beginPath(); ctx.arc(cx, cy, 10 + 8 * beat, 0, TAU); ctx.fill();

    // the full rose, faint
    const STEPS = 1100;
    ctx.beginPath();
    for (let k = 0; k <= STEPS; k++) {
      const th = (k / STEPS) * TOTAL;
      const p = epitrochoid(th + turn, R, rr, dd);
      const px = cx + p[0] * scale, py = cy + p[1] * scale;
      k === 0 ? ctx.moveTo(px, py) : ctx.lineTo(px, py);
    }
    ctx.strokeStyle = `rgba(255,248,238,${0.14 + 0.12 * c.mid})`;
    ctx.lineWidth = 0.9 + 0.8 * c.high;
    ctx.stroke();

    // the pen sweeps the rose once every nine seconds; a bright edge at its tip
    const upTo = TOTAL * ((t / 9) % 1);
    const tail = Math.max(0, upTo - TOTAL * 0.12);
    ctx.beginPath();
    for (let k = 0; k <= 200; k++) {
      const th = tail + (k / 200) * (upTo - tail);
      const p = epitrochoid(th + turn, R, rr, dd);
      const px = cx + p[0] * scale, py = cy + p[1] * scale;
      k === 0 ? ctx.moveTo(px, py) : ctx.lineTo(px, py);
    }
    ctx.strokeStyle = `rgba(255,251,244,${0.4 + 0.3 * c.high})`;
    ctx.lineWidth = 1.8 + 1.8 * c.high;
    ctx.stroke();

    // the pen's knot of light
    const pen = epitrochoid(upTo + turn, R, rr, dd);
    const px = cx + pen[0] * scale, py = cy + pen[1] * scale;
    const g = ctx.createRadialGradient(px, py, 0, px, py, 14 + 8 * beat);
    g.addColorStop(0, `rgba(255,255,252,${0.6 + 0.4 * beat})`);
    g.addColorStop(1, "rgba(255,240,220,0)");
    ctx.fillStyle = g;
    ctx.beginPath(); ctx.arc(px, py, 14 + 8 * beat, 0, TAU); ctx.fill();

    ctx.globalCompositeOperation = "source-over";
  },
};
