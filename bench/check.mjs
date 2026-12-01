import assert from 'node:assert/strict';
import http from 'node:http';
import {fixture,launch,stop,stats,reset,waitFor} from './common.mjs';

const f=await fixture(); let proxy;
const requestPath='/unsafe/size:32768/plain/http://example.invalid/image.jpg';
const headers={Accept:'image/jpeg'};
let passed=0;
async function check(name, test) {await test(); console.log(`PASS ${name}`); passed++;}
async function start(env={}) {await stop(proxy); proxy=await launch('rust', f.upstream ?? f.url, null, env);}
async function image(path=requestPath, options={}) {
  const res=await fetch(proxy.url+path,{headers,...options});
  const body=Buffer.from(await res.arrayBuffer()); return {res,body};
}
try {
 await start();
 await check('configured upstream, exact bytes and cache headers on misses and hits',async()=>{
   await reset(f.url);
   const first=await image(); assert.equal(first.res.status,200);
   assert.equal(first.body.length,32768); assert.ok(first.body.every(b=>b===0x61));
   assert.equal(first.res.headers.get('vary')?.includes('Accept'),true);
   assert.equal(first.res.headers.get('cache-control'),'public, max-age=31536000, immutable');
   await waitFor(async()=> (await stats(f.url)).objects===1,'cache population');
   const second=await image(); assert.deepEqual(second.body,first.body);
   assert.equal(second.res.headers.get('cache-control'),first.res.headers.get('cache-control'));
   assert.equal(second.res.headers.get('vary')?.includes('Accept'),true);
   assert.equal((await stats(f.url)).upstream,1);
 });
 await check('Accept variants use separate keys',async()=>{
   const out=await image(requestPath,{headers:{Accept:'image/avif'}});
   assert.equal(out.res.headers.get('content-type'),'image/avif');
   await waitFor(async()=> (await stats(f.url)).objects===2,'format variant');
 });
 await check('non-success upstream status is preserved and never cached',async()=>{
   await reset(f.url); const out=await image('/unsafe/status:404');
   assert.equal(out.res.status,404); assert.equal((await stats(f.url)).puts,0);
 });
 await check('cache read outage falls back to upstream',async()=>{
   await start({S3_BUCKET_NAME:'read-fail'}); const out=await image();
   assert.equal(out.res.status,200); assert.equal(out.body.length,32768);
 });
 await check('cache upload rejection cannot truncate the client response',async()=>{
   await reset(f.url); await start({S3_BUCKET_NAME:'write-fail'});
   const out=await image('/unsafe/size:2097152/plain/http://example.invalid/large.jpg');
   assert.equal(out.body.length,2097152); assert.ok(out.body.every(b=>b===0x61));
   await waitFor(async()=> (await stats(f.url)).puts>0,'rejected upload attempted');
 });
 await check('upstream disconnect fails the body and never uploads partial bytes',async()=>{
   await reset(f.url); await start();
   await assert.rejects(()=>image('/unsafe/size:32768/broken:1'));
   assert.equal((await stats(f.url)).puts,0);
 });
 await check('large objects have no size cutoff and are cached completely',async()=>{
   await reset(f.url); await start();
   const out=await image('/unsafe/size:16777216/plain/http://example.invalid/large.jpg');
   assert.equal(out.body.length,16777216); assert.ok(out.body.every(b=>b===0x61));
   await waitFor(async()=> (await stats(f.url)).objects===1,'large object cached');
   const cached=await image('/unsafe/size:16777216/plain/http://example.invalid/large.jpg');
   assert.deepEqual(cached.body,out.body);assert.equal((await stats(f.url)).upstream,1);
 });
 await check('client disconnect cannot populate a partial cache entry',async()=>{
   await reset(f.url); await start();
   await new Promise(resolve=>{
     const req=http.get(proxy.url+'/unsafe/size:8388608', {headers},res=>{
       res.once('data',()=>{res.destroy();resolve();});res.on('error',()=>{});
     });req.on('error',()=>resolve());
   });
   await new Promise(r=>setTimeout(r,100));
   assert.equal((await stats(f.url)).puts,0);
 });
 console.log(`${passed} integration checks passed`);
} finally {await stop(proxy);await stop(f);}
