import http from 'node:http';
import assert from 'node:assert/strict';
import os from 'node:os';
import path from 'node:path';
import {writeFile, readFile} from 'node:fs/promises';
import {execFileSync} from 'node:child_process';
import {performance} from 'node:perf_hooks';
import {prepareBaseline} from './baseline.mjs';
import {root,work,fixture,launch,stop,stats,reset,waitFor} from './common.mjs';

const sourceRepo=process.argv[2];
if(!sourceRepo) throw new Error('Usage: node bench/run.mjs <Node source monorepo>');
const duration=Number(process.env.BENCH_SECONDS ?? 3);
const repetitions=Number(process.env.BENCH_REPETITIONS ?? 3);
const concurrency=Number(process.env.BENCH_CONCURRENCY ?? 16);
const baseline=await prepareBaseline(path.resolve(sourceRepo),work);
const f=await fixture(); const results=[]; let proxy;
function metrics(pid) {
 if(process.platform!=='win32') return null;
 const script=`$p=Get-Process -Id ${pid}; @{cpuMs=$p.TotalProcessorTime.TotalMilliseconds; peakRssBytes=$p.PeakWorkingSet64} | ConvertTo-Json -Compress`;
 return JSON.parse(execFileSync('powershell.exe',['-NoProfile','-Command',script],{encoding:'utf8',windowsHide:true}));
}
async function load(url,size,mode,seconds,offset=0, countLimit=Infinity) {
 const agent=new http.Agent({keepAlive:true,maxSockets:concurrency});
 const start=performance.now(); const end=start+seconds*1000;
 let count=0, errors=0, bytes=0, next=offset; const latencies=[];
 async function worker(){
  while(performance.now()<end && next-offset<countLimit){
   const id=next++;
   const requestPath=`/unsafe/size:${size}/${mode==='miss'?'id:'+id:'fixed'}/plain/http://example.invalid/image.jpg`;
   const t=performance.now();
   await new Promise(resolve=>{
    let finished=false;
    const finish=ok=>{if(finished)return;finished=true;if(ok){count++;latencies.push(performance.now()-t);}else errors++;resolve();};
    const req=http.get(url+requestPath,{agent,headers:{Accept:'image/jpeg'}},res=>{
     let received=0;res.on('data',b=>{received+=b.length;});
     res.on('end',()=>{bytes+=received;finish(res.statusCode===200&&received===size);});
     res.on('error',()=>finish(false));
    });
    req.setTimeout(15000,()=>req.destroy(new Error('request timeout')));
    req.on('error',()=>finish(false));
   });
  }
 }
 await Promise.all(Array.from({length:concurrency},worker));
 const elapsed=(performance.now()-start)/1000;agent.destroy();
 latencies.sort((a,b)=>a-b); const percentile=p=>latencies[Math.min(latencies.length-1,Math.floor(latencies.length*p))]??null;
 return {requests:count,errors,elapsedSeconds:elapsed,rps:count/elapsed,mibPerSecond:bytes/1048576/elapsed,p50Ms:percentile(.5),p95Ms:percentile(.95),p99Ms:percentile(.99)};
}
try {
 for(let repetition=0;repetition<repetitions;repetition++){
  for(const size of [32768,262144,2097152]){
   for(const mode of ['hit','miss']){
    const order=repetition%2===0?['node','rust']:['rust','node'];
    for(const kind of order){
     await reset(f.url);proxy=await launch(kind,f.url,baseline.entry);
     // Warm both runtimes and the connection paths without an unbounded miss cache.
     await load(proxy.url,size,'hit',.5);
     await waitFor(async()=> {
       const current=await stats(f.url);
       return current.objects>=1 && current.putsCompleted===current.upstream;
     },'all warmup cache fills complete');
     if(mode==='miss') await fetch(f.url+'/control/discard-uploads');
     const before=await stats(f.url);const resourcesBefore=metrics(proxy.child.pid);
     const result=await load(proxy.url,size,mode,duration,1000000);
     const drainStart=performance.now();
     const expectedPuts=before.putsCompleted+(mode==='miss'?result.requests:0);
     await waitFor(async()=> (await stats(f.url)).putsCompleted===expectedPuts,'measured cache uploads complete');
     const cacheDrainMs=performance.now()-drainStart;
     const last=await stats(f.url);
     const resourcesAfter=metrics(proxy.child.pid);
     const row={kind,repetition,size,mode,concurrency,...result,cacheDrainMs,
      cpuMs:resourcesAfter&&resourcesBefore?resourcesAfter.cpuMs-resourcesBefore.cpuMs:null,
      processPeakRssMiB:resourcesAfter?resourcesAfter.peakRssBytes/1048576:null,
      fixtureDelta:{gets:last.gets-before.gets,puts:last.puts-before.puts,upstream:last.upstream-before.upstream}};
     assert.equal(row.errors,0,`${kind} ${mode}: response errors`);
     assert.equal(row.fixtureDelta.upstream,mode==='hit'?0:row.requests,`${kind} ${mode}: unexpected upstream count`);
     assert.equal(row.fixtureDelta.gets,row.requests,`${kind} ${mode}: unexpected cache reads`);
     assert.equal(row.fixtureDelta.puts,mode==='hit'?0:row.requests,`${kind} ${mode}: incomplete cache writes`);
     results.push(row);console.log(JSON.stringify(row));
     await stop(proxy);proxy=null;
    }
   }
  }
 }
 const nodeCommit=execFileSync('git',['-C',sourceRepo,'rev-parse','HEAD'],{encoding:'utf8'}).trim();
 const rustCommit=execFileSync('git',['rev-parse','HEAD'],{cwd:root,encoding:'utf8'}).trim();
 const report={date:new Date().toISOString(),platform:process.platform,os:os.release(),cpu:os.cpus()[0].model,
  logicalCpus:os.cpus().length,node:process.version,rust:execFileSync('rustc',['--version'],{cwd:root,encoding:'utf8'}).trim(),
  rustCommit,nodeCommit,baselineSourceHashes:baseline.hashes,duration,repetitions,concurrency,
  rustWorkerThreads:1,notes:['Synthetic localhost S3/upstream; no image transformation, TLS, AWS signature validation or network latency.',
   'Node is unchanged source compiled with SWC. Rust is a release build with correctness fixes.',
   'Both processes log to files; Rust uses one Tokio worker. No CPU affinity or resource limits.',
   'Requests validate HTTP status and byte length; integration checks additionally validate bytes.',
   'Peak RSS includes process startup/warmup. CPU delta covers measured requests, upload drain, and surrounding metric sampling.',
   'Fixture and load generator run in separate Node processes on the same host; they can limit throughput.'],results};
 await writeFile(path.join(root,'bench/results.json'),JSON.stringify(report,null,2)+'\n');
}finally{await stop(proxy);await stop(f);}
