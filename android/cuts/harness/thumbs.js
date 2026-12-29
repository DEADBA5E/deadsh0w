#!/usr/bin/env node
// Render each dead-* cut on black at 320x180 and write its jpg thumbnail to
// android/cuts/thumbs/<name>.jpg (the size of V1Z's shipped thumbs).
const { spawnSync } = require("child_process");
const fs = require("fs");
const path = require("path");

const CHROME = process.env.CHROME || "chromium";
const PORT = process.env.PORT || "8791";
const HERE = __dirname;
const THUMBS = path.resolve(HERE, "../thumbs");
const BASE = `http://127.0.0.1:${PORT}/`;
// a representative moment for each cut
const CUTS = [["dead-mandelbrot", 30], ["dead-borders-burn", 5], ["dead-blade", 30], ["dead-ripple", 30], ["dead-tide", 30]];

const args = [
  "--headless=new", "--no-sandbox", "--use-angle=swiftshader", "--enable-unsafe-swiftshader",
  "--window-size=320,180", "--hide-scrollbars", "--force-device-scale-factor=1", "--disable-lcd-text",
];

fs.mkdirSync(THUMBS, { recursive: true });

for (const [name, t] of CUTS) {
  const png = path.join(THUMBS, name + ".png");
  const jpg = path.join(THUMBS, name + ".jpg");
  spawnSync(CHROME, [...args, `--screenshot=${png}`, "--virtual-time-budget=5000", `${BASE}?cut=${name}&t=${t}&thumb=1`], { stdio: "ignore" });
  if (fs.existsSync(png)) {
    const r = spawnSync("ffmpeg", ["-y", "-loglevel", "error", "-i", png, "-q:v", "3", jpg], { stdio: "ignore" });
    fs.rmSync(png, { force: true });
    console.log(`${name}.jpg ${r.status === 0 ? "ok" : "ffmpeg failed " + r.status}`);
  } else {
    console.log(`${name}: no screenshot`);
  }
}
