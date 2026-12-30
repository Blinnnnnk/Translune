// 生成界面截图：用本机 Chrome（无头模式）打开预览服务里的页面，按真实窗口尺寸与缩放截图。
//
// 用法（先启动 tools/preview-server.mjs）：
//   node tools/screenshot.mjs --page main  --out docs/screenshots/main.png
//   node tools/screenshot.mjs --page quick --out docs/screenshots/quick.png
//
// 可选参数：--url <地址>（默认 http://127.0.0.1:18951）、--scale <倍数>（默认 2.5）、
//           --port <调试端口>（默认 9333）。
// 页面用的是 app.js 里的预览桩数据；截图前会往界面里填入一段示例翻译结果。

import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const args = process.argv.slice(2);
const opt = (name, fallback) => {
  const i = args.indexOf('--' + name);
  return i >= 0 && args[i + 1] ? args[i + 1] : fallback;
};

const PAGE = opt('page', 'main');
const OUT = opt('out', 'docs/screenshots/' + PAGE + '.png');
const BASE = opt('url', 'http://127.0.0.1:18951');
const SCALE = Number(opt('scale', '2.5'));
const PORT = Number(opt('port', '9333'));
const SIZE = PAGE === 'quick' ? { width: 540, height: 470 } : { width: 1120, height: 700 };
const URL = BASE + (PAGE === 'quick' ? '/quick.html' : '/index.html');

const SAMPLE_SOURCE =
  'The UE shall support the PDU session establishment procedure and report the supported QoS profiles to the network.\n\n' +
  'The AMF selects the SMF based on the requested DNN and the UE subscription.';
const SAMPLE_RESULT =
  '<p>UE 应支持 PDU 会话建立流程，并向网络上报其支持的 QoS 配置文件。</p>' +
  '<p>AMF 根据所请求的 DNN 与 UE 签约信息选择 SMF。</p>';

const SETUP = PAGE === 'quick'
  ? `(() => {
      const q = (name) => document.querySelector('#quick [data-el="' + name + '"]');
      const src = q('source-text'); if (src) src.value = ${JSON.stringify(SAMPLE_SOURCE)};
      const cnt = q('char-count'); if (cnt) cnt.textContent = '114 字符';
      const empty = q('result-empty'); if (empty) empty.hidden = true;
      const res = q('result'); if (res) res.innerHTML = ${JSON.stringify(SAMPLE_RESULT)};
      const st = q('status-text'); if (st) st.textContent = '翻译完成';
      const el = q('elapsed'); if (el) el.textContent = '0.7 秒';
      const dot = q('status-dot'); if (dot) dot.className = 'status-dot done';
      ['btn-copy', 'btn-replace'].forEach((n) => { const b = q(n); if (b) b.disabled = false; });
      const stop = q('btn-stop'); if (stop) stop.hidden = true;
      const rerun = q('btn-rerun'); if (rerun) rerun.hidden = false;
    })()`
  : `(() => {
      const set = (id, v) => { const el = document.getElementById(id); if (el) el.textContent = v; };
      const src = document.getElementById('source-text'); if (src) src.value = ${JSON.stringify(SAMPLE_SOURCE)};
      set('char-count', '191 字符');
      const empty = document.getElementById('result-empty'); if (empty) empty.hidden = true;
      const res = document.getElementById('result'); if (res) res.innerHTML = ${JSON.stringify(SAMPLE_RESULT)};
      set('status-text', '翻译完成');
      set('elapsed', '0.8 秒');
      const banner = document.getElementById('api-banner'); if (banner) banner.hidden = true;
      const dot = document.getElementById('status-dot'); if (dot) dot.className = 'status-dot done';
      ['btn-copy', 'btn-replace'].forEach((id) => { const b = document.getElementById(id); if (b) b.disabled = false; });
      const stop = document.getElementById('btn-stop'); if (stop) stop.hidden = true;
      const rerun = document.getElementById('btn-rerun'); if (rerun) rerun.hidden = false;
      document.querySelectorAll('#style-chips .chip').forEach((c, i) => c.classList.toggle('is-active', i === 0));
    })()`;

const CANDIDATES = [
  process.env.CHROME_PATH,
  'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
  'C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe',
  'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
  'C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe',
].filter(Boolean);
const chrome = CANDIDATES.find((p) => fs.existsSync(p));
if (!chrome) {
  console.error('找不到 Chrome / Edge，可用 CHROME_PATH 环境变量指定');
  process.exit(1);
}

const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'translune-shot-'));
const child = spawn(chrome, [
  '--headless=new',
  '--disable-gpu',
  '--hide-scrollbars',
  '--no-first-run',
  '--no-default-browser-check',
  '--remote-debugging-port=' + PORT,
  '--user-data-dir=' + profile,
  'about:blank',
], { stdio: 'ignore' });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function waitForDebugger() {
  for (let i = 0; i < 60; i++) {
    try {
      const res = await fetch('http://127.0.0.1:' + PORT + '/json/version');
      if (res.ok) return;
    } catch {}
    await sleep(250);
  }
  throw new Error('Chrome 调试端口没有就绪');
}

function connect(wsUrl) {
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(wsUrl);
    let seq = 0;
    const pending = new Map();
    const events = new Map();
    ws.addEventListener('open', () => resolve({
      send(method, params = {}) {
        const id = ++seq;
        return new Promise((res, rej) => {
          pending.set(id, { res, rej });
          ws.send(JSON.stringify({ id, method, params }));
        });
      },
      once(event) {
        return new Promise((res) => events.set(event, res));
      },
      close() { ws.close(); },
    }));
    ws.addEventListener('error', (e) => reject(e));
    ws.addEventListener('message', (m) => {
      const msg = JSON.parse(m.data);
      if (msg.id && pending.has(msg.id)) {
        const { res, rej } = pending.get(msg.id);
        pending.delete(msg.id);
        if (msg.error) rej(new Error(msg.error.message));
        else res(msg.result);
      } else if (msg.method && events.has(msg.method)) {
        events.get(msg.method)(msg.params);
        events.delete(msg.method);
      }
    });
  });
}

try {
  await waitForDebugger();
  const created = await (await fetch('http://127.0.0.1:' + PORT + '/json/new?about:blank', { method: 'PUT' })).json();
  const cdp = await connect(created.webSocketDebuggerUrl);
  await cdp.send('Page.enable');
  await cdp.send('Emulation.setDeviceMetricsOverride', {
    width: SIZE.width,
    height: SIZE.height,
    deviceScaleFactor: SCALE,
    mobile: false,
  });
  const loaded = cdp.once('Page.loadEventFired');
  await cdp.send('Page.navigate', { url: URL });
  await loaded;
  await sleep(700);
  await cdp.send('Runtime.evaluate', { expression: SETUP, awaitPromise: true });
  await sleep(400);
  const shot = await cdp.send('Page.captureScreenshot', { format: 'png' });
  fs.mkdirSync(path.dirname(OUT), { recursive: true });
  fs.writeFileSync(OUT, Buffer.from(shot.data, 'base64'));
  console.log('saved', OUT, SIZE.width + 'x' + SIZE.height, '@' + SCALE + 'x');
  cdp.close();
} finally {
  child.kill();
  await sleep(300);
  try { fs.rmSync(profile, { recursive: true, force: true }); } catch {}
}
