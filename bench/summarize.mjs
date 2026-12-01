import {readFile,writeFile} from 'node:fs/promises';
import {root} from './common.mjs';
import path from 'node:path';
const data=JSON.parse(await readFile(path.join(root,'bench/results.json'),'utf8'));
const median=values=>{const v=values.filter(x=>x!==null&&x!==undefined).sort((a,b)=>a-b);return v.length?v[Math.floor(v.length/2)]:null;};
const format=(value,digits)=>value===null?'n/a':value.toFixed(digits);
const summary=[];
for(const size of [32768,262144,2097152])for(const mode of ['hit','miss']){
 const select=kind=>data.results.filter(r=>r.kind===kind&&r.size===size&&r.mode===mode);
 const stats=kind=>({rps:median(select(kind).map(r=>r.rps)),p95:median(select(kind).map(r=>r.p95Ms)),rss:median(select(kind).map(r=>r.processPeakRssMiB)),cpu:median(select(kind).map(r=>r.cpuMs===null?null:r.cpuMs/r.requests))});
 summary.push({size,mode,node:stats('node'),rust:stats('rust')});
}
const table=['| Payload | Cache | Node req/s | Rust req/s | Rust / Node | Node p95 ms | Rust p95 ms |',
'| --- | --- | ---: | ---: | ---: | ---: | ---: |',
...summary.map(r=>`| ${r.size/1024} KiB | ${r.mode} | ${r.node.rps.toFixed(0)} | ${r.rust.rps.toFixed(0)} | ${(r.rust.rps/r.node.rps).toFixed(2)}x | ${r.node.p95.toFixed(2)} | ${r.rust.p95.toFixed(2)} |`)];
const resources=['| Payload | Cache | Node peak RSS MiB | Rust peak RSS MiB | Node CPU ms/request | Rust CPU ms/request |',
'| --- | --- | ---: | ---: | ---: | ---: |',
...summary.map(r=>`| ${r.size/1024} KiB | ${r.mode} | ${format(r.node.rss,1)} | ${format(r.rust.rss,1)} | ${format(r.node.cpu,3)} | ${format(r.rust.cpu,3)} |`)];
const md=`# Measured results

${data.date}; ${data.platform} ${data.os}; ${data.cpu}; ${data.logicalCpus} logical CPUs.

Node ${data.node}; ${data.rust}; concurrency ${data.concurrency}; ${data.duration}s per run; ${data.repetitions} repetitions.

Node source commit: ${data.nodeCommit}. Rust implementation commit: ${data.rustCommit}.

Medians across repetitions; each p95 is calculated within its run.

${table.join('\n')}

${resources.join('\n')}

${data.results.reduce((n,r)=>n+r.requests,0)} successful measured requests, ${data.results.reduce((n,r)=>n+r.errors,0)} response errors. Fixture counts were asserted: every hit read storage without upstream work; every miss fetched upstream and attempted its cache write.

These are synthetic localhost proxy measurements, not image-encoding or production-fleet benchmarks. Misses compare Node's live S3 tee against Rust's complete-body RAM buffering and background upload. Peak RSS includes startup and warmup. See README.md and results.json for limitations, raw runs and baseline source hashes.
`;
await writeFile(path.join(root,'bench/RESULTS.md'),md);console.log(md);
