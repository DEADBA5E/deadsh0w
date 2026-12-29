// dead-glitch-rgb — chromatic mis-registration: the three channels come apart.
//
// A thin frame and a ring, drawn three times as the red, green and blue channels
// at offsets that separate on the beat. At rest they nearly coincide — a faint
// double edge of mis-registration; every beat the channels snap apart into a
// triple ghost, and a drop throws them far and skews the frame like a lens.
// Light on nothing, so the scene shows through the middle.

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
  let out = null;
  for (const m of r.moments) { if (m.t > t) break; if (m.kind === "drop") out = m; }
  return out && { ...out, age: t - out.t };
}

export default {
  name: "dead-glitch-rgb",
  about: "chromatic mis-registration: a frame and ring drawn as three channels that coincide at rest and snap apart on the beat, a drop throwing them far and skewing the lens",
  inputs: ["reading", "moments", "lanes"],

  draw(ctx, t, shape, input) {
    const r = input.reading;
    const c = clock(r, t);
    const { w, h } = shape;
    const d = lastDrop(r, t);
    const beat = 60 / r.bpm;
    const strike = Math.pow(1 - c.phase, 3);

    ctx.clearRect(0, 0, w, h);
    ctx.globalCompositeOperation = "lighter";

    const cx = w / 2, cy = h / 2;
    const R = Math.min(w, h) * 0.30;
    const inset = Math.min(w, h) * 0.06;

    // the channel split: a little at rest, wide on the beat, thrown far on a drop
    let dpx = (2 + 6 * c.high) * (0.5 + 3.0 * strike);
    if (d && d.age < beat * 1.2) dpx += 60 * (1 - d.age / (beat * 1.2));

    // the subject: an inset frame, a ring, a diameter line
    const subject = (dx, dy, alpha) => {
      ctx.strokeStyle = `rgba(255,252,246,${alpha.toFixed(3)})`;
      ctx.lineWidth = 1.4;
      ctx.beginPath();
      ctx.rect(inset + dx, inset + dy, w - 2 * inset, h - 2 * inset);
      ctx.moveTo(cx + dx, inset + dy);
      ctx.lineTo(cx + dx, h - inset + dy);
      ctx.stroke();
      ctx.beginPath();
      ctx.arc(cx + dx, cy + dy, R, 0, Math.PI * 2);
      ctx.moveTo(cx - R + dx, cy + dy);
      ctx.lineTo(cx + R + dx, cy + dy);
      ctx.stroke();
    };

    // red left, blue right, green between — offsets opposite, so the split reads
    subject(-dpx * 1.4, 0, 0.30);
    subject(0, 0, 0.42);
    subject(dpx * 1.4, 0, 0.30);

    ctx.globalCompositeOperation = "source-over";
  },
};
