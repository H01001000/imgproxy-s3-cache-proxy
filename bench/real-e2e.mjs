import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import path from 'node:path';
import {mkdir,writeFile,unlink} from 'node:fs/promises';
import {docker,healthy} from './docker.mjs';
import {root,work,freePort,sleep} from './common.mjs';

const image=process.env.PROXY_TEST_DOCKER_IMAGE;
if(!image)throw new Error('Set PROXY_TEST_DOCKER_IMAGE to the locally built image');
const network=`imgproxy-real-e2e-${process.pid}`;
const source=network+'-source',storage=network+'-storage',engine=network+'-engine',proxy=network+'-proxy';
const resources=[];let networkCreated=false;
const config=path.join(work,'garage-e2e.toml');
const images={proxy:image,source:'node:24-bookworm-slim',storage:'dxflrs/garage:v2.1.0',engine:'darthsim/imgproxy:latest'};
const report={date:new Date().toISOString(),checks:[],images:{},containers:{},outcome:'running'};
const check=name=>{report.checks.push(name);console.log('PASS '+name);};
function run(name,args){docker(['run','-d','--rm','--name',name,'--network',network,...args]);resources.push(name);}
function garage(args){return docker(['exec',storage,'/garage',...args]);}
async function cacheReady(count){
 for(let i=0;i<200;i++){
  if((docker(['logs',proxy]).match(/Cached image/g)??[]).length>=count)return;
  await sleep(100);
 }
 throw new Error('cache upload did not complete');
}
try{
 await mkdir(work,{recursive:true});
 // Disposable local RPC secret; never included in the report.
 await writeFile(config,`metadata_dir = "/data/meta"
data_dir = "/data/objects"
db_engine = "sqlite"
replication_factor = 1
rpc_bind_addr = "0.0.0.0:3901"
rpc_public_addr = "127.0.0.1:3901"
rpc_secret = "${crypto.randomBytes(32).toString('hex')}"
[s3_api]
s3_region = "garage"
api_bind_addr = "0.0.0.0:3900"
`);
 docker(['network','create',network]);networkCreated=true;
 run(source,['--mount',`type=bind,source=${path.join(root,'bench')},target=/fixture,readonly`,
  '-e','FIXTURE_HOST=0.0.0.0','-e','FIXTURE_PORT=3000',images.source,'node','/fixture/fixture.mjs']);
 run(storage,['--mount',`type=bind,source=${config},target=/etc/garage.toml,readonly`,
  '--tmpfs','/data',images.storage,'/garage','server']);
 let node;
 for(let i=0;i<100;i++){
  try{node=garage(['status']).match(/^([a-f0-9]{16,64})\s/m)?.[1];if(node)break;}catch{}
  await sleep(100);
 }
 assert.ok(node,'Garage node became ready');
 garage(['layout','assign','-z','local','-c','1G',node]);garage(['layout','apply','--version','1']);
 garage(['bucket','create','cache']);
 const keyOutput=garage(['key','create','e2e-proxy']);
 const accessKey=keyOutput.match(/Key ID:\s*(\S+)/)?.[1];
 const secretKey=keyOutput.match(/Secret key:\s*(\S+)/)?.[1];
 assert.ok(accessKey&&secretKey,'created ephemeral S3 credentials');
 garage(['bucket','allow','--read','--write','cache','--key','e2e-proxy']);
 const enginePort=await freePort();
 run(engine,['-p',`127.0.0.1:${enginePort}:8080`,
  '-e','IMGPROXY_AUTO_WEBP=true','-e','IMGPROXY_ENABLE_WEBP_DETECTION=true',images.engine]);
 await healthy(`http://127.0.0.1:${enginePort}/health`);
 const proxyPort=await freePort();const env={LISTEN_ADDRESS:'0.0.0.0:3000',IMGPROXY_URL:`http://${engine}:8080`,
  S3_ENDPOINT_URL:`http://${storage}:3900`,S3_DEFAULT_REGION:'garage',S3_BUCKET_NAME:'cache',
  S3_ACCESS_KEY_ID:accessKey,S3_SECRET_ACCESS_KEY:secretKey,RUST_LOG:'info'};
 const proxyArgs=['--read-only','-p',`127.0.0.1:${proxyPort}:3000`];
 for(const [key,value]of Object.entries(env))proxyArgs.push('-e',`${key}=${value}`);
 run(proxy,[...proxyArgs,image]);const url=`http://127.0.0.1:${proxyPort}`;
 await healthy(url+'/healthz');check('container health endpoint');
 docker(['exec',proxy,'curl','--fail','--silent','http://127.0.0.1:3000/healthz']);check('in-container HTTP health probe works with curl');
 const inspect=JSON.parse(docker(['inspect',proxy]))[0];
 assert.equal(inspect.Config.User,'65532:65532');assert.equal(inspect.HostConfig.ReadonlyRootfs,true);
 assert.equal(inspect.Mounts.length,0);check('unprivileged UID/GID with read-only root and no mounts');
 const imagePath=`/unsafe/rs:fit:32:32/plain/http://${source}:3000/source.png`;
 const pngRes=await fetch(url+imagePath+'@png',{headers:{Accept:'image/png'}});
 assert.equal(pngRes.status,200);assert.equal(pngRes.headers.get('content-type'),'image/png');
 const png=Buffer.from(await pngRes.arrayBuffer());
 assert.equal(png.subarray(0,8).toString('hex'),'89504e470d0a1a0a');
 assert.equal(png.readUInt32BE(16),32);assert.equal(png.readUInt32BE(20),16);
 assert.ok(pngRes.headers.get('vary')?.includes('Accept'));
 assert.equal(pngRes.headers.get('cache-control'),'public, max-age=31536000, immutable');
 check('real imgproxy transforms 128x64 source PNG to 32x16 PNG');await cacheReady(1);
 const ordinary=await fetch(url+imagePath,{headers:{Accept:'image/png'}});
 assert.equal(ordinary.status,200);const ordinaryBody=Buffer.from(await ordinary.arrayBuffer());await cacheReady(2);
 const webpRes=await fetch(url+imagePath,{headers:{Accept:'image/webp'}});
 assert.equal(webpRes.status,200);assert.equal(webpRes.headers.get('content-type'),'image/webp');
 const webp=Buffer.from(await webpRes.arrayBuffer());
 assert.equal(webp.toString('ascii',0,4),'RIFF');assert.equal(webp.toString('ascii',8,12),'WEBP');
 assert.notEqual(ordinary.headers.get('content-type'),webpRes.headers.get('content-type'));
 check('same URL negotiates distinct format variants from Accept');await cacheReady(3);
 check('complete images uploaded through authenticated Garage S3 API');
 await writeFile(path.join(work,engine+'.log'),docker(['logs',engine]));
 docker(['stop',engine]);resources.splice(resources.indexOf(engine),1);
 for(const [requestPath,accept,expected]of [[imagePath+'@png','image/png',png],[imagePath,'image/png',ordinaryBody],[imagePath,'image/webp',webp]]){
  const cached=await fetch(url+requestPath,{headers:{Accept:accept}});
  assert.equal(cached.status,200);assert.deepEqual(Buffer.from(await cached.arrayBuffer()),expected);
  assert.ok(cached.headers.get('vary')?.includes('Accept'));
  assert.equal(cached.headers.get('cache-control'),'public, max-age=31536000, immutable');
 }
 check('all three images served byte-for-byte from Garage while imgproxy is stopped');
 report.imageDimensions={source:[128,64],result:[32,16]};report.formatVariants=[ordinary.headers.get('content-type'),webpRes.headers.get('content-type')];
 for(const [role,tag]of Object.entries(images)){
  const item=JSON.parse(docker(['image','inspect',tag]))[0];
  report.images[role]={tag,id:item.Id,repoDigests:item.RepoDigests,size:item.Size};
 }
 report.containers={proxy:{user:inspect.Config.User,readOnlyRoot:inspect.HostConfig.ReadonlyRootfs,mounts:inspect.Mounts.length}};
 report.outcome='passed';
}catch(error){report.outcome='failed';report.error=error.message;throw error;}
finally{
 for(const name of resources.toReversed()){
  try{const logs=docker(['logs',name]);await writeFile(path.join(work,name+'.log'),logs);}catch{}
  try{docker(['rm','-f',name]);}catch{}
 }
 if(networkCreated)try{docker(['network','rm',network]);}catch{}
 try{await unlink(config);}catch{}
 report.cleanedUp=true;await writeFile(path.join(root,'bench',process.env.DOCKER_E2E_REPORT ?? 'docker-e2e-results.json'),JSON.stringify(report,null,2)+'\n');
}
