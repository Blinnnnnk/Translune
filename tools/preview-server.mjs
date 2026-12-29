// 静态预览服务：在浏览器中打开 ui/ 目录检查界面（app.js 在缺少 Tauri 运行时时会退化为预览桩）。
// 用法：node tools/preview-server.mjs [端口]
import http from 'node:http';
import { readFile } from 'node:fs/promises';
import { extname, join, normalize } from 'node:path';

const root = join(import.meta.dirname, '..', 'ui');
const port = Number(process.argv[2] || 18923);
const types = {
  '.html': 'text/html; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
};

http
  .createServer(async (req, res) => {
    const url = new URL(req.url, 'http://localhost');
    let p = normalize(decodeURIComponent(url.pathname)).replace(/^[/\\]+/, '');
    if (!p) p = 'index.html';
    try {
      const data = await readFile(join(root, p));
      res.writeHead(200, { 'Content-Type': types[extname(p)] || 'application/octet-stream', 'Cache-Control': 'no-store' });
      res.end(data);
    } catch {
      res.writeHead(404, { 'Content-Type': 'text/plain; charset=utf-8' });
      res.end('not found');
    }
  })
  .listen(port, '127.0.0.1', () => console.log('preview on http://127.0.0.1:' + port));
