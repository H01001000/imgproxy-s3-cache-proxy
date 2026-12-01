import {createRequire} from 'node:module';
import {readFile, mkdir, writeFile, symlink, lstat} from 'node:fs/promises';
import path from 'node:path';
import crypto from 'node:crypto';

export async function prepareBaseline(sourceRepo, workDir) {
  const require = createRequire(path.join(sourceRepo, 'package.json'));
  const {transformSync} = require('@swc/core');
  const sourceDir = path.join(sourceRepo, 'apps/imgproxy-proxy/src');
  const output = path.join(workDir, 'node');
  const hashes = {};
  await mkdir(path.join(output, 'utils'), {recursive: true});
  await writeFile(path.join(output, 'package.json'), JSON.stringify({type:'module'}));
  for (const name of ['server.ts', 'utils/s3-client.ts', 'utils/dotenvx.ts']) {
    const source = await readFile(path.join(sourceDir, name), 'utf8');
    hashes[name] = crypto.createHash('sha256').update(source).digest('hex');
    const {code} = transformSync(source, {filename:name, jsc:{parser:{syntax:'typescript'}, target:'es2022'}, module:{type:'es6'}});
    await writeFile(path.join(output, name.replace(/\.ts$/, '.js')), code);
  }
  const modules = path.join(output, 'node_modules');
  try { await lstat(modules); } catch { await symlink(path.join(sourceRepo, 'node_modules'), modules, 'junction'); }
  return {entry:path.join(output, 'server.js'), hashes};
}
