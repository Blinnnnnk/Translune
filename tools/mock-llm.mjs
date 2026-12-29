// 本地模拟 LLM（OpenAI 兼容），用于在没有真实 API Key 时验证 Translune 的流式链路。
// 用法：node tools/mock-llm.mjs [端口]
import http from 'node:http';

const port = Number(process.argv[2] || 8787);

function pickText(body) {
  const user = body?.messages?.find((m) => m.role === 'user')?.content || '';
  const m = user.match(/<text>\n([\s\S]*)\n<\/text>/);
  return m ? m[1] : user;
}

const server = http.createServer(async (req, res) => {
  let raw = '';
  for await (const chunk of req) raw += chunk;

  if (!req.url || !req.url.endsWith('/chat/completions')) {
    res.writeHead(404, { 'Content-Type': 'application/json' });
    res.end(JSON.stringify({ error: { message: 'not found: ' + req.url } }));
    return;
  }

  let body = {};
  try {
    body = JSON.parse(raw || '{}');
  } catch {
    res.writeHead(400, { 'Content-Type': 'application/json' });
    res.end(JSON.stringify({ error: { message: 'bad json' } }));
    return;
  }

  if (!body.stream) {
    res.writeHead(200, { 'Content-Type': 'application/json' });
    res.end(JSON.stringify({ choices: [{ message: { content: 'OK' } }] }));
    return;
  }

  const system = body?.messages?.find((m) => m.role === 'system')?.content || '';
  const text = pickText(body);
  const style = (system.match(/「(.+?)」/) || [])[1] || '通用';
  const direction = (system.match(/翻译方向：(.+)/) || [])[1] || '';
  // 模拟模型按提示词做出的语言判断：目标语言为自动时，原文是中文则译成英文，否则译成中文
  const isChinese = /[\u4e00-\u9fff]/.test(text);
  const picked = /自动判断/.test(direction) ? (isChinese ? 'EN' : 'ZH') : '';
  const reply = /润色/.test(system)
    ? text.replace(/very /g, '').replace(/i think that /gi, 'It is considered that ').replace(/a lot of/gi, 'substantial') + '（润色 · ' + style + '）'
    : '【' + style + '】' + text + (direction ? '\n〔方向：' + direction + '〕' : '') + (picked ? '\n〔按规则应译为：' + picked + '〕' : '');

  res.writeHead(200, {
    'Content-Type': 'text/event-stream',
    'Cache-Control': 'no-cache',
    Connection: 'keep-alive',
  });

  const parts = reply.match(/[\s\S]{1,6}/g) || [];
  for (const part of parts) {
    res.write('data: ' + JSON.stringify({ choices: [{ delta: { content: part } }] }) + '\n\n');
    await new Promise((r) => setTimeout(r, 35));
  }
  res.write('data: [DONE]\n\n');
  res.end();
});

server.listen(port, '127.0.0.1', () => {
  console.log('mock llm listening on http://127.0.0.1:' + port + '/v1');
});
