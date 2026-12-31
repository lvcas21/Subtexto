'use strict';
const assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path'),net=require('node:net');
const {spawn}=require('node:child_process');
const {chromium}=require('playwright');
const {root,captureFailure,enterEditor}=require('./test-runtime.cjs');
const output=path.join(root,'test-output','desktop-'+Date.now());fs.mkdirSync(output,{recursive:true});
let child,browser;
async function free(port){return new Promise((resolve,reject)=>{const socket=net.createServer();socket.once('error',()=>reject(Error('Test port '+port+' is occupied; existing applications were left running.')));socket.listen(port,'127.0.0.1',()=>socket.close(resolve));});}
async function main(){
  assert.equal(process.platform,'win32','This test exercises Windows WebView2.');
  await free(41631);await free(9281);
  child=spawn(path.join(root,'target/debug/subtexto-desktop.exe'),[],{cwd:root,windowsHide:true,env:{...process.env,SUBTEXTO_DATA:output,SUBTEXTO_TEST_HEADLESS:'1',WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:'--disable-gpu --remote-debugging-port=9281'},stdio:['ignore','pipe','pipe']});
  let diagnostics='';child.stderr.on('data',chunk=>{diagnostics+=chunk;});child.on('error',error=>{diagnostics+=error.message;});
  const deadline=Date.now()+60000;let available=false;
  while(Date.now()<deadline){
    if(child.exitCode!==null)throw Error('Desktop exited: '+child.exitCode+' '+diagnostics);
    try{const response=await fetch('http://127.0.0.1:9281/json/version');if(response.ok){available=true;break;}}catch{}
    await new Promise(resolve=>setTimeout(resolve,200));
  }
  if(!available){
    let apiStatus;try{apiStatus=await fetch('http://127.0.0.1:41631/api/status',{signal:AbortSignal.timeout(2000)}).then(response=>response.json());}catch(error){apiStatus=error.message;}
    fs.writeFileSync(path.join(output,'diagnostics.json'),JSON.stringify({apiStatus,diagnostics,exitCode:child.exitCode,webviewRuntime:process.env.WEBVIEW2_BROWSER_EXECUTABLE_FOLDER||null},null,2));
  }
  assert(available,'WebView2 debugger did not start: '+diagnostics);
  browser=await chromium.connectOverCDP('http://127.0.0.1:9281');
  let page;
  while(Date.now()<deadline){
    page=browser.contexts().flatMap(context=>context.pages()).find(page=>page.url().startsWith('http://127.0.0.1:41631'));
    if(page)break;
    await new Promise(resolve=>setTimeout(resolve,100));
  }
  assert(page,'Local editor WebView was not found');
  await page.locator('#projects-view').waitFor({state:'visible'});await enterEditor(page);
  await page.waitForFunction(()=>document.getElementById('save-status')?.dataset.projectId==='demo');
  const status=await page.evaluate(()=>window.__SUBTEXTO_UPDATER__.status());assert(['idle','checking','current','error','available'].includes(status.phase));assert.equal(status.currentVersion,require('../package.json').version);
  const installedVersion=page.locator('#installed-version');
  await installedVersion.waitFor({state:'visible'});
  assert.equal(await installedVersion.textContent(),'Subtexto '+status.currentVersion);
  const denied=await page.evaluate(async()=>{try{await window.__TAURI_INTERNALS__.invoke('plugin:updater|check');return '';}catch(error){return String(error);}});assert.match(denied,/not allowed|not permitted|denied/i);
  const installRejected=await page.evaluate(async()=>{try{await window.__SUBTEXTO_UPDATER__.install();return '';}catch(error){return String(error);}});assert.match(installRejected,/No hay una actualización|Descarga y verifica|otra operación/);
  await page.locator('#project-name').fill('Guardado después de rechazar instalación');await page.locator('#project-name').dispatchEvent('change');
  await page.waitForFunction(()=>!JSON.parse(localStorage.getItem('subtexto-project-v1')).dirty);
  assert.equal(JSON.parse(fs.readFileSync(path.join(output,'demo/editor.json'),'utf8')).name,'Guardado después de rechazar instalación');
  console.log('PASS: escritorio Tauri/WebView2 real, puente autorizado, plugin directo bloqueado y editor operativo tras instalar sin paquete');
  console.log('Resultados: '+output);
}
main().catch(async error=>{await captureFailure(browser,output,error);console.error(error.stack);process.exitCode=1;}).finally(async()=>{
  if(browser)await browser.close();
  if(child&&child.exitCode===null){child.kill();await new Promise(resolve=>child.once('exit',resolve));}
});
