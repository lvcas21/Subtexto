import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import {createHash} from 'node:crypto';
import release from '../scripts/prepare-release.cjs';
import pkg from '../package.json' with {type:'json'};
import config from '../src-tauri/tauri.conf.json' with {type:'json'};

test('production updater retains its fixed HTTPS channel, signed version and narrow permissions',()=>{
  assert.deepEqual(config.plugins.updater.endpoints,['https://github.com/lvcas21/Subtexto/releases/latest/download/latest.json']);
  assert.equal(config.plugins.updater.requireSignedVersion,true);
  assert(!config.plugins.updater.dangerousInsecureTransportProtocol);
  assert.equal(config.plugins.updater.pubkey,fs.readFileSync(new URL('../src-tauri/updater.pub',import.meta.url),'utf8').trim());
  const capability=JSON.parse(fs.readFileSync(new URL('../src-tauri/capabilities/updates.json',import.meta.url),'utf8'));
  assert.deepEqual(capability.windows,['main']);assert.deepEqual(capability.remote.urls,['http://127.0.0.1:41631/*']);
  assert.deepEqual(capability.permissions.sort(),['allow-update-status','allow-check-updates','allow-download-update','allow-cancel-update','allow-install-update'].sort());
});

test('stable feed excludes prereleases and mismatched application tags',()=>{
  for(const version of ['1.5.0-rc.1','01.5.0','v1.5.0','1.5','../1.5.0'])assert.throws(()=>release.stableVersion(version));
  assert.equal(release.validateTag('v'+pkg.version),pkg.version);
  assert.throws(()=>release.validateTag('v999.0.0'));
});
test('release manifest includes only signed Windows x64 assets and matching checksums',t=>{
  const prefix=path.join(os.tmpdir(),'subtexto-release-');
  const directory=fs.mkdtempSync(prefix);
  t.after(()=>{assert(path.resolve(directory).startsWith(prefix));fs.rmSync(directory,{recursive:true,force:true});});
  const name='Subtexto_1.5.0_x64-setup.exe';
  fs.copyFileSync(new URL('../src-tauri/tests/fixtures/update-package.txt',import.meta.url),path.join(directory,name));
  assert.throws(()=>release.prepare('1.5.0',directory));
  fs.copyFileSync(new URL('../src-tauri/tests/fixtures/update-package.txt.sig',import.meta.url),path.join(directory,name+'.sig'));
  const artifacts=release.prepare('1.5.0',directory);
  assert.equal(artifacts.length,4);
  const manifest=JSON.parse(fs.readFileSync(path.join(directory,'latest.json'),'utf8'));
  assert.deepEqual(Object.keys(manifest.platforms),['windows-x86_64']);
  assert.equal(manifest.version,'1.5.0');
  assert.equal(manifest.platforms['windows-x86_64'].url,'https://github.com/lvcas21/Subtexto/releases/download/v1.5.0/'+name);
  for(const line of fs.readFileSync(path.join(directory,'SHA256SUMS.txt'),'utf8').trim().split('\n')){
    const [hash,file]=line.split('  ');assert.equal(hash,createHash('sha256').update(fs.readFileSync(path.join(directory,file))).digest('hex'));
  }
});
