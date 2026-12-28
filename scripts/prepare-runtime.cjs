'use strict';
// Reuse the exact processing binaries from our pinned, already distributed release.
const fs=require('node:fs'),path=require('node:path'),crypto=require('node:crypto');
const {execFileSync}=require('node:child_process');
const {Readable}=require('node:stream');
const {pipeline}=require('node:stream/promises');
const root=path.resolve(__dirname,'..');
const manifest=require('../resources/runtime/manifest.json');
const digest=file=>crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex');
async function prepare(){
  if(process.platform!=='win32')throw Error('The release runtime targets Windows x64.');
  const runtime=path.join(root,'resources/runtime');
  if(!process.argv.includes('--ensure-base-installer')&&manifest.files.every(item=>fs.existsSync(path.join(runtime,item.file))&&digest(path.join(runtime,item.file))===item.sha256)){
    console.log('Runtime verified against the pinned manifest.');return;
  }
  const cache=path.join(root,'.tools','release-runtime');fs.mkdirSync(cache,{recursive:true});
  const installer=path.join(cache,'base-1.4.0.exe');
  if(!fs.existsSync(installer)||digest(installer)!==manifest.source.sha256){
    const response=await fetch(manifest.source.url);if(!response.ok)throw Error('Runtime download: HTTP '+response.status);
    await pipeline(Readable.fromWeb(response.body),fs.createWriteStream(installer));
  }
  if(digest(installer)!==manifest.source.sha256)throw Error('Base installer checksum mismatch.');
  const extracted=path.join(cache,'extracted');fs.mkdirSync(extracted,{recursive:true});
  execFileSync(process.env.SUBTEXTO_7ZIP||'7z',['x','-y','-o'+extracted,installer],{windowsHide:true,stdio:'pipe'});
  function find(directory,name){
    for(const entry of fs.readdirSync(directory,{withFileTypes:true})){
      const file=path.join(directory,entry.name);
      if(entry.isDirectory()){const found=find(file,name);if(found)return found;}
      else if(entry.isFile()&&entry.name===name)return file;
    }
  }
  for(const item of manifest.files){
    const target=path.join(runtime,item.file);
    if(fs.existsSync(target)){
      if(digest(target)!==item.sha256)throw Error('Existing runtime differs; preserving '+target);
      continue;
    }
    const source=find(extracted,path.basename(item.file));
    if(!source||digest(source)!==item.sha256)throw Error('Missing or invalid processing resource: '+item.file);
    fs.mkdirSync(path.dirname(target),{recursive:true});fs.copyFileSync(source,target);
  }
  console.log('Runtime extracted and verified: FFmpeg, FFprobe, Whisper and model.');
}
prepare().catch(error=>{console.error(error.message);process.exitCode=1;});
