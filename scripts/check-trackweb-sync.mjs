#!/usr/bin/env node
// Headless-browser check for the tracker's cue sync.
//
// It builds crates/trackweb to wasm, serves it from a fake droid that drops
// the FIRST cue POST (flaky wifi), opens the page in headless chromium, and
// proves the browser retries until the droid acknowledges. It needs node,
// chromium, cargo + wasm-bindgen + wasm32-unknown-unknown on PATH (see
// android/web.sh).
//
// Run from anywhere:  node scripts/check-trackweb-sync.mjs
// Exit 0 and prints the result on success; non-zero with a message otherwise.

import { spawn, execFileSync } from 'node:child_process';
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const dist = path.join(repo, 'target/trackweb/dist');

// 1. Build the wasm + glue.
console.error('building trackweb …');
execFileSync('sh', ['android/web.sh'], { cwd: repo, stdio: 'inherit' });

const read = (f) => fs.readFileSync(path.join(dist, f));
const page = read('index.html');

// 2. The fake droid: the tracker's API, with the first cue POST dropped.
let posts = 0;
const json = (res, v) => {
  res.setHeader('Content-Type', 'application/json');
  res.end(JSON.stringify(v));
};
const server = http.createServer((req, res) => {
  const u = new URL(req.url, 'http://x');
  const p = u.pathname;
  if (p === '/tracker/trackweb.js') {
    res.setHeader('Content-Type', 'text/javascript');
    res.end(read('trackweb.js'));
    return;
  }
  if (p === '/tracker/trackweb_bg.wasm') {
    res.setHeader('Content-Type', 'application/wasm');
    res.end(read('trackweb_bg.wasm'));
    return;
  }
  if (p === '/check') {
    // The committed page plus a script that drives the check and puts its
    // result where the headless browser can read it.
    res.setHeader('Content-Type', 'text/html; charset=utf-8');
    res.end(`${page}
<script type="module">
  import init, { sync_check_start, sync_check_result } from '/tracker/trackweb.js';
  await init();
  window.__result = null;
  sync_check_start();
  (function poll() {
    const r = sync_check_result();
    if (r != null) { window.__result = r; return; }
    setTimeout(poll, 100);
  })();
</script>`);
    return;
  }
  if (p === '/api/tracker/live') {
    return json(res, { model: { track: 'check', live: false }, stamp: 0, shape: [0, 0, 0, 0, 0] });
  }
  if (p === '/api/tracker/heavy') {
    return json(res, { track: 'check', columns: [], detail: [], grid: [], presets: [], cuts: [], tape: 0, tape_grid: 0 });
  }
  if (p === '/api/tracker/cues' && req.method === 'GET') {
    return json(res, { track: 'check', cues: [], delay_ms: 0 });
  }
  if (p === '/api/tracker/cues' && req.method === 'POST') {
    posts += 1;
    if (posts === 1) {
      // flaky wifi: the first post never reaches a sheet
      res.statusCode = 500;
      res.end('dropped');
      return;
    }
    // acknowledged with the stamp the droid produced (the real one is
    // tracker::stamp_of; the check only needs the number)
    let body = '';
    req.on('data', (c) => (body += c));
    req.on('end', () => json(res, 1));
    return;
  }
  if (p === '/api/tracker/columns') {
    return json(res, []);
  }
  res.statusCode = 404;
  res.end();
});

await new Promise((r) => server.listen(0, '127.0.0.1', r));
const port = server.address().port;
const url = `http://127.0.0.1:${port}/check`;

// 3. Headless chromium, driven over the DevTools protocol.
const debug = 9223 + Math.floor(Math.random() * 1000);
const chrome = spawn(
  'chromium',
  [
    '--headless=new',
    '--no-sandbox',
    '--disable-gpu',
    `--remote-debugging-port=${debug}`,
    'about:blank',
  ],
  { stdio: 'ignore' },
);

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let ws;
try {
  // wait for the debug endpoint
  let target = null;
  for (let i = 0; i < 100; i += 1) {
    await sleep(100);
    try {
      const list = await (await fetch(`http://127.0.0.1:${debug}/json/new?${encodeURIComponent(url)}`, { method: 'PUT' })).json();
      target = list;
      break;
    } catch {
      /* not up yet */
    }
  }
  if (!target) throw new Error('chromium did not come up');

  ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.addEventListener('open', resolve);
    ws.addEventListener('error', reject);
  });

  let seq = 0;
  const pending = new Map();
  ws.addEventListener('message', (e) => {
    const msg = JSON.parse(e.data);
    if (msg.id && pending.has(msg.id)) {
      pending.get(msg.id)(msg);
      pending.delete(msg.id);
    }
  });
  const send = (method, params = {}) =>
    new Promise((resolve) => {
      const id = ++seq;
      pending.set(id, resolve);
      ws.send(JSON.stringify({ id, method, params }));
    });

  await send('Runtime.enable');
  // wait for the wasm's check to finish (it retries after ~150 ms)
  let result = null;
  for (let i = 0; i < 200; i += 1) {
    await sleep(100);
    const r = await send('Runtime.evaluate', {
      expression: 'window.__result',
      returnByValue: true,
    });
    if (r.result && r.result.result && r.result.result.value) {
      result = r.result.result.value;
      break;
    }
  }
  if (result == null) throw new Error('the check never finished');

  // the first POST was dropped and the edit still landed on the retry
  const ok = /^ack \d+ after 2 post\(s\)$/.test(result);
  console.error(`fake droid saw ${posts} cue POST(s)`);
  console.log(result);
  if (!ok) throw new Error(`unexpected result: ${result}`);
} finally {
  ws?.close();
  chrome.kill('SIGKILL');
  server.close();
}
