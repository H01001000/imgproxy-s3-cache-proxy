import {fork, spawn} from 'node:child_process';
import {createWriteStream} from 'node:fs';
import {mkdir} from 'node:fs/promises';
import net from 'node:net';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
export const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
export const work = path.join(root, 'bench/work');
export const sleep = ms => new Promise(r => setTimeout(r, ms));
export async function fixture() {
  if (process.env.PROXY_TEST_DOCKER_IMAGE) return (await import('./docker.mjs')).dockerFixture();
  const child = fork(path.join(root, 'bench/fixture.mjs'), [], {stdio:['ignore','ignore','inherit','ipc']});
  const port = await new Promise((resolve, reject) => {child.once('message', m=>resolve(m.port)); child.once('error', reject); child.once('exit', code=>reject(new Error(`fixture exited ${code}`)));});
  return {child, url:`http://127.0.0.1:${port}`};
}
export async function freePort() {
  const server = net.createServer(); await new Promise(r=>server.listen(0,'127.0.0.1',r));
  const port = server.address().port; await new Promise(r=>server.close(r)); return port;
}
export async function launch(kind, upstream, entry, overrides={}) {
  if (kind === 'rust' && process.env.PROXY_TEST_DOCKER_IMAGE) return (await import('./docker.mjs')).dockerProxy(upstream, overrides);
  await mkdir(work, {recursive:true});
  const port = await freePort();
  const env = {...process.env, PORT:String(port), LISTEN_ADDRESS:`127.0.0.1:${port}`,
    IMGPROXY_URL:upstream, S3_DEFAULT_REGION:'us-east-1', S3_ACCESS_KEY_ID:'fixture',
    S3_SECRET_ACCESS_KEY:'fixture-not-a-secret', S3_ENDPOINT_URL:upstream,
    S3_BUCKET_NAME:'cache', AWS_EC2_METADATA_DISABLED:'true', AWS_MAX_ATTEMPTS:'1',
    RUST_LOG:'info', OTEL_SDK_DISABLED:'true', TOKIO_WORKER_THREADS:'1', NO_PROXY:'127.0.0.1,localhost', ...overrides};
  const command = kind === 'node' ? process.execPath : (process.env.RUST_PROXY_BIN ?? path.join(root,'target/release',process.platform==='win32'?'imgproxy-s3-cache-proxy.exe':'imgproxy-s3-cache-proxy'));
  const args = kind === 'node' ? [entry] : [];
  const log = createWriteStream(path.join(work, `${kind}-${port}.log`));
  const child = spawn(command,args,{cwd:work,env,stdio:['ignore','pipe','pipe'],windowsHide:true});
  child.stdout.pipe(log); child.stderr.pipe(log);
  let failed; child.once('error', e=>{failed=e;});
  const url = `http://127.0.0.1:${port}`;
  for (let i=0;i<200;i++) {
    if (failed || child.exitCode !== null) throw failed ?? new Error(`${kind} exited ${child.exitCode}; see bench/work logs`);
    try { const res=await fetch(`${url}/healthz`); if(res.ok) return {child,url,log}; } catch {}
    await sleep(50);
  }
  child.kill(); throw new Error(`${kind} did not become healthy`);
}
export async function stop(proc) {
  if (proc?.cleanup) { await proc.cleanup(); return; }
  if (!proc?.child || proc.child.exitCode !== null) return;
  await new Promise(resolve=>{proc.child.once('exit',resolve); proc.child.kill();});
  proc.log?.end();
}
export async function stats(url) { return fetch(`${url}/control/stats`).then(r=>r.json()); }
export async function reset(url) { await fetch(`${url}/control/reset`); }
export async function waitFor(predicate, label) {
  for(let i=0;i<100;i++){if(await predicate())return; await sleep(50);}
  throw new Error(`timed out: ${label}`);
}
