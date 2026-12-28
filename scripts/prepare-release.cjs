'use strict';
const fs=require('node:fs'),path=require('node:path'),crypto=require('node:crypto');
const root=path.resolve(__dirname,'..');
function stableVersion(version){
  if(!/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(version))throw Error('Only a stable SemVer may enter the stable release channel.');
  return version;
}
function validateTag(tag){
  const version=stableVersion(tag.replace(/^v/,''));
  const packageVersion=require('../package.json').version;
  const config=require('../src-tauri/tauri.conf.json');
  const crates=['crates/subtexto-core/Cargo.toml','src-tauri/Cargo.toml'].map(file=>fs.readFileSync(path.join(root,file),'utf8').match(/^version\s*=\s*"([^"]+)"/m)?.[1]);
  if(tag!=='v'+version||[packageVersion,config.version,...crates].some(value=>value!==version))throw Error('Tag and all application versions must match.');
  return version;
}
function prepare(version,directory){
  stableVersion(version);
  const name='Subtexto_'+version+'_x64-setup.exe';
  const executable=path.join(directory,name);
  const signature=fs.readFileSync(executable+'.sig','utf8').trim();
  if(!signature)throw Error('The official Tauri signature is missing.');
  const bytes=fs.readFileSync(executable);
  const notesPath=path.join(root,'RELEASE_NOTES.md');
  const notes=fs.existsSync(notesPath)?fs.readFileSync(notesPath,'utf8'):'Consulta las notas completas en GitHub Releases.';
  const manifest={version,notes,pub_date:new Date().toISOString(),platforms:{'windows-x86_64':{signature,url:'https://github.com/lvcas21/Subtexto/releases/download/v'+version+'/'+name}}};
  fs.writeFileSync(path.join(directory,'latest.json'),JSON.stringify(manifest,null,2)+'\n');
  const artifacts=[name,name+'.sig','latest.json'];
  if(fs.existsSync(path.join(directory,'validation-report.json')))artifacts.push('validation-report.json');
  const checksums=artifacts.map(file=>crypto.createHash('sha256').update(file===name?bytes:fs.readFileSync(path.join(directory,file))).digest('hex')+'  '+file).join('\n')+'\n';
  fs.writeFileSync(path.join(directory,'SHA256SUMS.txt'),checksums);
  return artifacts.concat('SHA256SUMS.txt').map(file=>path.join(directory,file));
}
module.exports={stableVersion,validateTag,prepare};
if(require.main===module){
  (async()=>{
    const version=validateTag(process.argv[2]||'');
    if(process.argv.includes('--check-github')){
      const response=await fetch('https://api.github.com/repos/lvcas21/Subtexto/git/ref/tags/v'+version,{headers:{Authorization:'Bearer '+process.env.GH_TOKEN,Accept:'application/vnd.github+json'}});
      if(response.status!==404)throw Error(response.ok?'This tag already exists; its release will not be replaced.':'Could not validate the release tag: HTTP '+response.status);
    }
    if(process.argv.includes('--validate-only'))console.log('Release tag and application versions verified.');
    else {const artifacts=prepare(version,path.join(root,'target/release/bundle/nsis'));console.log('Prepared release artifacts:\n'+artifacts.map(file=>path.basename(file)).join('\n'));}
  })().catch(error=>{console.error(error.message);process.exitCode=1;});
}
