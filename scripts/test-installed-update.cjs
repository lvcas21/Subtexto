'use strict';
// Runs only on a disposable Windows Actions runner: installs and updates the real NSIS.
const assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path'),http=require('node:http');
const {spawn,execFileSync}=require('node:child_process');const {chromium}=require('playwright');const {createHash}=require('node:crypto');
const {root,captureFailure}=require('./test-runtime.cjs');
const output=path.join(root,'test-output','installed-update-'+Date.now());
const installRoot=path.join(root,'.tools','installer-validation','client');
const binary=path.join(installRoot,'subtexto-desktop.exe');
const bundle=path.join(root,'target/release/bundle/nsis');
const version=require('../package.json').version;
const installer=path.join(bundle,'Subtexto_'+version+'_x64-setup.exe');
const seed=path.join(root,'.tools','installer-validation','seed','subtexto-desktop.exe');
const origin='http://127.0.0.1:61381';let browser,child,server,mode='valid',requests=0;
fs.mkdirSync(output,{recursive:true});
async function pause(ms=150){await new Promise(resolve=>setTimeout(resolve,ms));}
async function waitFor(test,ms=60000){const end=Date.now()+ms;let last;while(Date.now()<end){try{const result=await test();if(result)return result;}catch(error){if(error.fatal)throw error;last=error;}await pause();}throw last||Error('Timed out waiting for installed application');}
async function run(file,args){const process=spawn(file,args,{windowsHide:true,stdio:'pipe'});await new Promise((resolve,reject)=>{process.on('error',reject);process.on('exit',code=>code===0?resolve():reject(Error(path.basename(file)+' exited '+code)));});}
async function install(file){fs.mkdirSync(installRoot,{recursive:true});await run(file,['/S','/D='+installRoot]);assert(fs.existsSync(binary),'Installed application is missing');}
async function closeApplication(){
  assert(path.resolve(binary).startsWith(path.join(root,'.tools','installer-validation')+path.sep));
  execFileSync('powershell.exe',['-NoProfile','-Command',"Get-CimInstance Win32_Process -Filter \"Name='subtexto-desktop.exe'\" | Where-Object { $_.ExecutablePath -eq $env:SUBTEXTO_INSTALL_TEST_BINARY } | ForEach-Object { $p = Get-Process -Id $_.ProcessId; if (-not $p.CloseMainWindow()) { Stop-Process -Id $p.Id -Force } }"],{windowsHide:true,env:{...process.env,SUBTEXTO_INSTALL_TEST_BINARY:binary}});
  if(child&&child.exitCode===null)await waitFor(()=>child.exitCode!==null,15000);
  if(browser?.isConnected())await browser.close();browser=null;child=null;
}
async function connect(){
  await waitFor(async()=>{const response=await fetch('http://127.0.0.1:9281/json/version',{signal:AbortSignal.timeout(2000)});return response.ok;});
  browser=await chromium.connectOverCDP('http://127.0.0.1:9281');
  const page=await waitFor(()=>browser.contexts().flatMap(context=>context.pages()).find(page=>page.url().startsWith('http://127.0.0.1:41631')));
  // Version 1.4 opens the editor; later ones start in Proyectos.
  await page.waitForFunction(()=>Boolean(document.getElementById('project-name')?.value)||document.querySelector('#continue-project:not([hidden])'));
  const resume=page.locator('#continue-project:visible');if(await resume.count())await resume.click();
  await page.waitForFunction(()=>Boolean(document.getElementById('project-name')?.value));return page;
}
async function launch(testChannel=false){
  child=spawn(binary,[],{cwd:installRoot,windowsHide:true,env:{...process.env,WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:'--disable-gpu --remote-debugging-port=9281',...(testChannel?{SUBTEXTO_TEST_HEADLESS:'1',SUBTEXTO_UPDATE_TEST_ORIGIN:origin}:{})},stdio:['ignore','pipe','pipe']});
  return connect();
}
async function job(operation,body){
  const response=await fetch('http://127.0.0.1:41631/api/projects/demo/'+operation,{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)});assert(response.ok,await response.clone().text());
  const {id}=await response.json();return waitFor(async()=>{const update=await fetch('http://127.0.0.1:41631/api/jobs/'+id).then(response=>response.json());if(update.state==='failed'){const error=Error(update.error);error.fatal=true;throw error;}return update.state==='done'?update:null;},120000);
}
async function main(){
  assert(process.platform==='win32'&&process.env.GITHUB_ACTIONS==='true','Installer validation is restricted to disposable Windows Actions runners.');
  assert(fs.existsSync(installer)&&fs.existsSync(seed));
  const manifest=JSON.parse(fs.readFileSync(path.join(bundle,'latest.json'),'utf8'));
  assert.equal(manifest.version,version);
  const bad=path.join(root,'.tools','installer-validation','altered-installer.exe');fs.copyFileSync(installer,bad);
  const file=fs.openSync(bad,'r+');const byte=Buffer.alloc(1);fs.readSync(file,byte,0,1,0);byte[0]^=1;fs.writeSync(file,byte,0,1,0);fs.closeSync(file);
  server=http.createServer((request,response)=>{
    if(request.url==='/latest.json'){
      requests++;const feed=structuredClone(manifest);feed.platforms['windows-x86_64'].url=origin+'/'+path.basename(installer);response.setHeader('Content-Type','application/json');response.end(JSON.stringify(feed));return;
    }
    if(request.url!=='/'+path.basename(installer)){response.writeHead(404);response.end();return;}
    response.setHeader('Content-Type','application/octet-stream');response.setHeader('Content-Length',fs.statSync(installer).size);
    if(mode==='interrupted'){response.write(Buffer.alloc(1024));setTimeout(()=>response.destroy(),20);return;}
    fs.createReadStream(mode==='altered'?bad:installer).pipe(response);
  });await new Promise(resolve=>server.listen(61381,'127.0.0.1',resolve));
  // First verify the promised manual migration from the pre-updater production release.
  await install(path.join(root,'.tools','release-runtime','base-1.4.0.exe'));
  let page=await launch();
  const legacy={id:'demo',name:'Proyecto conservado desde 1.4',captions:[{id:'migration',start:0.2,end:2,text:'Texto conservado',words:[{text:'Texto',start:0.3,end:0.8},{text:'conservado',start:1.1,end:1.8}]}],style:{font:'georgia',mode:'karaoke',preset:'classic',size:5.5,x:32,y:68},language:'es',current:0.5};
  await page.evaluate(draft=>localStorage.setItem('subtexto-project-v1',JSON.stringify(draft)),legacy);
  await page.reload();await page.waitForFunction(()=>document.getElementById('project-name').value==='Proyecto conservado desde 1.4');
  await closeApplication();await install(installer);page=await launch();
  await page.waitForFunction(()=>document.getElementById('save-status').dataset.projectId==='demo');
  await page.waitForFunction(()=>!JSON.parse(localStorage.getItem('subtexto-project-v1')).dirty);
  let document=await fetch('http://127.0.0.1:41631/api/projects/demo/editor').then(response=>response.json());
  assert.equal(document.name,legacy.name);assert.equal(document.captions[0].text,legacy.captions[0].text);assert.deepEqual(document.captions[0].words,legacy.captions[0].words);assert.equal(document.style.x,32);
  const transcript=await job('transcribe',{language:'es'});assert(transcript.result.length>0,'Installed Whisper/model did not transcribe');
  const exported=await job('export',{captions:document.captions,style:{...document.style,font:'poppins'},name:'Instalador validado'});assert(exported.download,'Installed FFmpeg did not export');
  console.log('PASS: instalación real, migración 1.4, palabras/posición conservadas, Whisper y MP4 usando recursos instalados');
  await closeApplication();fs.copyFileSync(seed,binary);page=await launch(true);
  await page.waitForFunction(()=>document.getElementById('save-status').dataset.projectId==='demo');
  await page.locator('#update-banner').waitFor({state:'visible'});await page.locator('#update-open').click();
  mode='interrupted';await page.locator('#update-action').click();await page.locator('#update-error').waitFor({state:'visible'});
  assert.equal((await page.evaluate(()=>window.__SUBTEXTO_UPDATER__.status())).phase,'available');
  mode='altered';await page.locator('#update-action').click();await page.waitForFunction(async()=>{const state=await window.__SUBTEXTO_UPDATER__.status();return state.phase==='available'&&Boolean(state.error);},null,{timeout:120000});
  await page.waitForFunction(()=>document.getElementById('update-action').textContent==='Descargar actualización'&&!document.getElementById('update-action').disabled);
  mode='valid';await page.locator('#update-action').click();await page.waitForFunction(async()=>(await window.__SUBTEXTO_UPDATER__.status()).phase==='ready',null,{timeout:120000});
  document=await fetch('http://127.0.0.1:41631/api/projects/demo/editor').then(response=>response.json());
  page.once('dialog',dialog=>dialog.accept());await page.locator('#update-action').click().catch(error=>{if(!/closed|disconnected/i.test(error.message))throw error;});
  await waitFor(()=>child.exitCode!==null,120000);browser=null;page=await connect();
  await page.waitForFunction(version=>window.__SUBTEXTO_UPDATER__?.status().then(state=>state.currentVersion===version),version,{timeout:120000});
  await page.waitForFunction(()=>document.getElementById('save-status').dataset.projectId==='demo');
  const after=await fetch('http://127.0.0.1:41631/api/projects/demo/editor').then(response=>response.json());
  assert.equal(after.name,document.name);assert.deepEqual(after.captions,document.captions);assert.deepEqual(after.style,document.style);
  const requestCount=requests;await pause(3000);assert.equal(requests,requestCount,'Release application retained the debug test channel');
  const report={version,commit:process.env.GITHUB_SHA,installerSha256:createHash('sha256').update(fs.readFileSync(installer)).digest('hex'),verifiedAt:new Date().toISOString(),checks:['installed-migration-from-1.4','installed-whisper-and-model','installed-ffmpeg-export','interrupted-download-rejected','altered-signature-rejected','official-plugin-installed-real-nsis','automatic-restart-at-target-version','project-words-style-position-preserved','release-excludes-debug-test-channel']};
  fs.writeFileSync(path.join(bundle,'validation-report.json'),JSON.stringify(report,null,2)+'\n');
  console.log('PASS: actualización NSIS firmada real, rechazo de descarga interrumpida/alterada, reinicio y proyecto conservado');
}
main().catch(async error=>{await captureFailure(browser,output,error);console.error(error.stack);process.exitCode=1;}).finally(async()=>{try{if(process.env.GITHUB_ACTIONS==='true')await closeApplication();}catch{}if(server)server.close();});
