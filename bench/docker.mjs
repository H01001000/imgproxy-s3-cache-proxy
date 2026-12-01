import {spawnSync} from 'node:child_process';
import path from 'node:path';
import {root,freePort,sleep} from './common.mjs';

let network;
export function docker(args) {
 const result=spawnSync('docker',args,{encoding:'utf8',windowsHide:true,stdio:['ignore','pipe','pipe']});
 if(result.error)throw result.error;
 if(result.status!==0)throw new Error(`docker ${args[0]} failed: ${result.stderr.trim()}`);
 return (args[0]==='logs'?result.stdout+result.stderr:result.stdout).trim();
}
export async function healthy(url) {
 for(let i=0;i<200;i++){
  try{const r=await fetch(url,{signal:AbortSignal.timeout(1000)});if(r.ok)return;}catch{}
  await sleep(100);
 }
 throw new Error(`not healthy: ${url}`);
}
export async function dockerFixture() {
 network=`imgproxy-fixture-${process.pid}`;
 const name=`${network}-source`;const port=await freePort();
 docker(['network','create',network]);
 try {
  docker(['run','-d','--rm','--name',name,'--network',network,
   '-p',`127.0.0.1:${port}:3000`,'--mount',`type=bind,source=${path.join(root,'bench')},target=/fixture,readonly`,
   '-e','FIXTURE_HOST=0.0.0.0','-e','FIXTURE_PORT=3000',
   process.env.FIXTURE_DOCKER_IMAGE??'node:24-bookworm-slim','node','/fixture/fixture.mjs']);
  const url=`http://127.0.0.1:${port}`;await healthy(url+'/control/stats');
  return {url,upstream:`http://${name}:3000`,cleanup:async()=>{
   docker(['rm','-f',name]);docker(['network','rm',network]);
  }};
 }catch(error){try{docker(['rm','-f',name]);}catch{}try{docker(['network','rm',network]);}catch{}throw error;}
}
export async function dockerProxy(upstream,overrides={}) {
 const port=await freePort();const name=`imgproxy-fixture-proxy-${process.pid}-${port}`;
 const env={LISTEN_ADDRESS:'0.0.0.0:3000',IMGPROXY_URL:upstream,
  S3_DEFAULT_REGION:'us-east-1',S3_ACCESS_KEY_ID:'fixture',S3_SECRET_ACCESS_KEY:'fixture-not-a-secret',
  S3_ENDPOINT_URL:upstream,S3_BUCKET_NAME:'cache',RUST_LOG:'info',...overrides};
 const args=['run','-d','--rm','--name',name,'--network',network,
  '--read-only','-p',`127.0.0.1:${port}:3000`];
 for(const [key,value] of Object.entries(env))args.push('-e',`${key}=${value}`);
 args.push(process.env.PROXY_TEST_DOCKER_IMAGE);
 try{
  docker(args);const url=`http://127.0.0.1:${port}`;await healthy(url+'/healthz');
  return {url,cleanup:async()=>{docker(['rm','-f',name]);}};
 }catch(error){try{console.error(docker(['logs',name]));docker(['rm','-f',name]);}catch{}throw error;}
}
