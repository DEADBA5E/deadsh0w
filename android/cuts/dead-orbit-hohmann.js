// dead-orbit-hohmann — the transfer orbit: two burns between two circles.
//
// The Hohmann transfer is the most fuel-thrifty path between two circular
// orbits: one prograde burn at the inner orbit lifts the craft onto an ellipse
// that just kisses the outer orbit at its apoapsis, where a second burn
// circularises it. Drawn true: the two circles and the half-ellipse between
// them with the sun at their shared focus, the craft coasting by Kepler's
// second law — loitering near apoapsis, whipping through periapsis. The lows
// set the outer orbit's reach, the highs brighten the coast, the first beat of
// the bar fires the departure burn, the last fires arrival. A drop fires both
// at once. Light on nothing: the transfer's interior stays transparent.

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
  return { beat: b, phase, bar, barPhase: bar < 0 ? 0 : Math.min(1, (t - bars[bar]) / ((bar + 1 < bars.length ? bars[bar + 1] : bars[bar] + len * r.beats_per_bar) - bars[bar])), beatInBar: bar < 0 ? 0 : b - (r.bar_beat[bar] ?? 0), low: lerp(e.low), mid: lerp(e.mid), high: lerp(e.high), full: lerp(e.full) };
}

function lastDrop(r, t) {
  let out = null, n = -1;
  for (const m of r.moments) { if (m.t > t) break; if (m.kind === "drop") { n++; out = m; } }
  return out && { ...out, n, age: t - out.t };
}

function keplerE(M, e) {
  M = ((M % TAU) + TAU) % TAU;
  let E = e < 0.8 ? M : Math.PI;
  for (let i = 0; i < 12; i++) E -= (E - e * Math.sin(E) - M) / (1 - e * Math.cos(E));
  return E;
}

export default {
  name: "dead-orbit-hohmann",
  about: "the Hohmann transfer: a burn at the inner circle onto an ellipse that kisses the outer, the craft coasting by Kepler's second law, a second burn to circularise; a drop fires both at once",
  inputs: ["reading", "moments", "lanes"],

  draw(ctx, t, shape, input) {
    const r = input.reading;
    const c = clock(r, t);
    const { w, h } = shape;
    const d = lastDrop(r, t);
    const cx = w / 2, cy = h / 2;
    const beat = Math.pow(1 - c.phase, 2);

    // the two orbits; the outer one's radius rides the low band
    const R1 = Math.min(w, h) * 0.17;
    const R2 = Math.min(w, h) * (0.37 + 0.05 * c.low);

    // the transfer ellipse: periapsis R1, apoapsis R2, focus at the sun.
    // a = (R1+R2)/2, e = (R2−R1)/(R2+R1); r(ν) = a(1−e²)/(1+e cosν), peri at ν=0.
    const a = (R1 + R2) / 2, e = (R2 - R1) / (R2 + R1);
    const bA = a * Math.sqrt(1 - e * e);

    // the coast: one transfer a bar, departing on the bar's first beat
    const coast = Math.min(1, Math.max(0, (c.beatInBar + c.phase) / r.beats_per_bar));
    const M = Math.PI * coast;                 // 0 at periapsis, π at apoapsis
    const E = keplerE(M, e);

    ctx.clearRect(0, 0, w, h);
    ctx.globalCompositeOperation = "lighter";
    ctx.lineJoin = ctx.lineCap = "round";

    // the sun at the shared focus
    const sg = ctx.createRadialGradient(cx, cy, 0, cx, cy, 8 + 7 * beat);
    sg.addColorStop(0, `rgba(255,255,248,${0.55 + 0.45 * beat})`);
    sg.addColorStop(1, "rgba(255,240,220,0)");
    ctx.fillStyle = sg;
    ctx.beginPath(); ctx.arc(cx, cy, 8 + 7 * beat, 0, TAU); ctx.fill();

    // the two circles
    ctx.strokeStyle = `rgba(255,246,232,${0.13 + 0.1 * c.mid})`;
    ctx.lineWidth = 1;
    ctx.beginPath(); ctx.arc(cx, cy, R1, 0, TAU); ctx.stroke();
    ctx.beginPath(); ctx.arc(cx, cy, R2, 0, TAU); ctx.stroke();

    // the transfer ellipse: focus at the sun, periapsis at angle 0 (to the
    // right), so the ellipse centre sits at cx − a·e. Upper half is the coast.
    const ocx = cx - a * e;
    ctx.strokeStyle = `rgba(255,248,238,${0.2 + 0.16 * c.high})`;
    ctx.lineWidth = 1.2 + 1.2 * c.high;
    ctx.beginPath();
    ctx.ellipse(ocx, cy, a, bA, 0, Math.PI, 2 * TAU / 2, false); // upper half
    ctx.stroke();
    // the return leg never taken, a ghost below
    ctx.strokeStyle = `rgba(255,246,232,${0.05 + 0.04 * c.mid})`;
    ctx.beginPath();
    ctx.ellipse(ocx, cy, a, bA, 0, 0, Math.PI, false);
    ctx.stroke();

    // the craft on the upper coast: r and ν from E, focus at the sun, peri right.
    const rr = a * (1 - e * Math.cos(E));
    const nu = Math.atan2(Math.sqrt(1 - e * e) * Math.sin(E), Math.cos(E) - e);
    // periapsis (ν=0) is to the right, the coast runs over the top: y up
    const px = cx + rr * Math.cos(nu);
    const py = cy - rr * Math.sin(nu);

    // the coast trace, from departure to now
    ctx.beginPath();
    const TR = 90;
    for (let k = 0; k <= TR; k++) {
      const Mk = Math.PI * Math.max(0, coast - (k / TR) * 0.3);
      const Ek = keplerE(Mk, e);
      const rk = a * (1 - e * Math.cos(Ek));
      const nuk = Math.atan2(Math.sqrt(1 - e * e) * Math.sin(Ek), Math.cos(Ek) - e);
      const tx = cx + rk * Math.cos(nuk), ty = cy - rk * Math.sin(nuk);
      k === TR ? ctx.moveTo(tx, ty) : ctx.lineTo(tx, ty);
    }
    ctx.strokeStyle = `rgba(255,250,242,${0.34 + 0.3 * c.high})`;
    ctx.lineWidth = 1.6 + 1.4 * c.high;
    ctx.stroke();

    // the craft bead
    const pr = 3 + 2.5 * c.full + 2.5 * beat;
    const g = ctx.createRadialGradient(px, py, 0, px, py, pr * 3);
    g.addColorStop(0, `rgba(255,255,250,${0.55 + 0.4 * beat})`);
    g.addColorStop(1, "rgba(255,240,220,0)");
    ctx.fillStyle = g;
    ctx.beginPath(); ctx.arc(px, py, pr * 3, 0, TAU); ctx.fill();

    // the two burns: flares at the tangent points on the bar's edge beats
    const burnAt = (bx, by, up, strength) => {
      const g2 = ctx.createRadialGradient(bx, by, 0, bx, by, 16 * strength + 6);
      g2.addColorStop(0, `rgba(255,255,252,${0.7 * strength})`);
      g2.addColorStop(0.4, `rgba(255,246,230,${0.3 * strength})`);
      g2.addColorStop(1, "rgba(255,240,220,0)");
      ctx.fillStyle = g2;
      ctx.beginPath(); ctx.arc(bx, by, 16 * strength + 6, 0, TAU); ctx.fill();
      // the burn's exhaust: a short tangent streak (vertical, the coast direction)
      ctx.strokeStyle = `rgba(255,252,248,${0.5 * strength})`;
      ctx.lineWidth = 1.5;
      ctx.beginPath(); ctx.moveTo(bx, by); ctx.lineTo(bx, by + up * (14 * strength + 4)); ctx.stroke();
    };
    const depart = c.beatInBar === 0 ? Math.pow(1 - c.phase, 3) : 0;
    const arrive = c.beatInBar === r.beats_per_bar - 1 ? Math.pow(1 - c.phase, 3) : 0;
    if (depart > 0.02) burnAt(cx + R1, cy, -1, depart);   // departure at periapsis, right
    if (arrive > 0.02) burnAt(cx - R2, cy, -1, arrive);   // arrival at apoapsis, left
    if (d && d.age < 0.5 * (60 / r.bpm)) {
      const k = Math.pow(1 - d.age / (0.5 * (60 / r.bpm)), 2);
      burnAt(cx + R1, cy, -1, k); burnAt(cx - R2, cy, -1, k);
    }

    ctx.globalCompositeOperation = "source-over";
  },
};
