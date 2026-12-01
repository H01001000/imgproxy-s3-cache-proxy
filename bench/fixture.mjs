import http from 'node:http';

// Deliberately minimal local S3 HTTP fixture: validates proxy behavior, not AWS
// signatures or production S3 performance. Never use production credentials.
const objects = new Map();
let discardUploads = false;
const stats = { gets: 0, puts: 0, putsCompleted: 0, upstream: 0 };
const payloads = new Map();
function payload(size) {
  if (!payloads.has(size)) payloads.set(size, Buffer.alloc(size, 0x61));
  return payloads.get(size);
}
const server = http.createServer(async (req, res) => {
  const url = new URL(req.url, 'http://localhost');
  if (url.pathname === '/control/reset') {
    objects.clear(); discardUploads = false;
    for (const key of Object.keys(stats)) stats[key] = 0;
    res.end('ok'); return;
  }
  if (url.pathname === '/control/discard-uploads') { discardUploads = true; res.end('ok'); return; }
  if (url.pathname === '/control/stats') {
    res.setHeader('content-type', 'application/json');
    res.end(JSON.stringify({...stats, objects: objects.size})); return;
  }
  if (url.pathname === '/source.png') {
    res.setHeader('content-type','image/png');
    res.end(Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAIAAAABACAIAAABdtOgoAAAAjUlEQVR4nO3RQQ0AIAzAwMlBGBIRiIw9ekkFNLk592mxWT+IBwBAOwAA2gEA0A4AgHYAALQDAKAdAADtAABoBwBAOwAA2gEA0A4AgHYAALQDAKAdAADtAABoBwBAOwAA2gEA0A4AgHYAALQDAKAdAADtAABoBwBAOwAA2gEA0A4AgHYAALQDAKAdAADtPrDRAlmLBpnKAAAAAElFTkSuQmCC','base64')); return;
  }
  if (url.pathname.startsWith('/unsafe/')) {
    stats.upstream++;
    const size = Number(url.pathname.match(/size:(\d+)/)?.[1] ?? 32768);
    if (url.pathname.includes('status:404')) { res.writeHead(404); res.end(); return; }
    if (url.pathname.includes('slow:1')) await new Promise(r => setTimeout(r, 600));
    res.setHeader('content-type', req.headers.accept?.includes('avif') ? 'image/avif' : 'image/jpeg');
    res.setHeader('content-length', size);
    if (url.pathname.includes('broken:1')) {
      res.write(payload(size).subarray(0, Math.floor(size / 2)));
      setTimeout(() => res.destroy(), 20); return;
    }
    res.end(payload(size)); return;
  }
  if (req.method === 'GET') {
    stats.gets++;
    if (url.pathname.startsWith('/read-fail/')) { res.writeHead(503); res.end(); return; }
    const object = objects.get(url.pathname);
    if (!object) {
      res.writeHead(404, {'content-type': 'application/xml'});
      res.end('<Error><Code>NoSuchKey</Code><Message>Missing</Message></Error>'); return;
    }
    res.writeHead(200, {'content-type': object.type, 'content-length': object.body.length});
    res.end(object.body); return;
  }
  if (req.method === 'PUT') {
    stats.puts++;
    if (url.pathname.startsWith('/write-fail/')) { req.resume(); res.writeHead(403); res.end(); return; }
    const chunks = [];
    try { for await (const chunk of req) { if (!discardUploads) chunks.push(chunk); } }
    catch { res.destroy(); return; }
    if (!discardUploads) objects.set(url.pathname, {body: Buffer.concat(chunks), type: req.headers['content-type'] ?? 'application/octet-stream'});
    stats.putsCompleted++;
    res.setHeader('ETag', '"fixture"'); res.end(); return;
  }
  res.writeHead(405); res.end();
});
server.listen(Number(process.env.FIXTURE_PORT ?? 0), process.env.FIXTURE_HOST ?? '127.0.0.1', () => process.send?.({port: server.address().port}));
