'use strict';
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const {spawn,execFileSync}=require('node:child_process');
const {chromium}=require('playwright');
const {root,serverBinary,browserOptions,mediaBinary,captureFailure}=require('./test-runtime.cjs');
const output=path.join(root,'test-output','projects-'+Date.now());
fs.mkdirSync(output,{recursive:true});
let child,origin,browser;
async function startServer(){
  child=spawn(serverBinary,[],{cwd:root,windowsHide:true,env:{...process.env,PORT:'0',SUBTEXTO_DATA:output,SUBTEXTO_EXIT_ON_STDIN_CLOSE:'1'},stdio:['pipe','pipe','pipe']});
  await new Promise((resolve,reject)=>{
    let diagnostics='',stdout='';
    const timer=setTimeout(()=>reject(new Error('Server timeout: '+diagnostics)),15000);
    child.stderr.on('data',chunk=>{diagnostics+=chunk;});
    child.on('error',error=>{clearTimeout(timer);reject(error);});
    child.on('exit',code=>{clearTimeout(timer);reject(new Error('Server exit: '+code+' '+diagnostics));});
    child.stdout.on('data',chunk=>{stdout+=chunk;const found=stdout.match(/http:\/\/127\.0\.0\.1:\d+/);if(found){origin=found[0];clearTimeout(timer);resolve();}});
  });
}
async function stopServer(){
  if(!child || child.exitCode!==null)return;
  const process=child;
  await new Promise(resolve=>{const timer=setTimeout(()=>process.kill(),5000);process.once('exit',()=>{clearTimeout(timer);resolve();});process.stdin.end();});
  child=null;
}
async function json(url,init){const response=await fetch(origin+url,init);const value=await response.json();assert(response.ok,JSON.stringify(value));return value;}
const post=data=>({method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(data)});
async function ready(page,id){await page.waitForFunction(id=>document.getElementById('save-status').dataset.projectId===id,id);}
async function saved(page){await page.waitForFunction(()=>{const data=JSON.parse(localStorage.getItem('subtexto-project-v1'));return data?.storageVersion===2&&!data.dirty;});}
async function main(){
  await startServer();
  const file=path.join(output,'fixture.mp4');
  execFileSync(mediaBinary('ffmpeg'),['-v','error','-nostdin','-y','-f','lavfi','-i','color=c=black:s=640x360:r=30:d=3','-an','-c:v','libx264','-pix_fmt','yuv420p',file],{windowsHide:true});
  const a=await json('/api/projects?name=A.mp4',{method:'POST',headers:{'Content-Type':'application/octet-stream'},body:fs.readFileSync(file)});
  browser=await chromium.launch(browserOptions);
  let page=await browser.newPage();
  await page.context().tracing.start({screenshots:true,snapshots:true});
  await page.goto(origin);await ready(page,'demo');
  const legacy={id:a.id,name:'Proyecto A',captions:[{id:'spoken',start:0,end:2.5,text:'Hola mundo',words:[{text:'Hola',start:0.2,end:0.8},{text:'mundo',start:1.2,end:2.}]}],style:{font:'georgia',mode:'karaoke',x:35,y:65},language:'en',current:1.4};
  await page.evaluate(data=>localStorage.setItem('subtexto-project-v1',JSON.stringify(data)),legacy);
  await page.reload();await ready(page,a.id);
  let document=await json('/api/projects/'+a.id+'/editor');
  assert.equal(document.name,legacy.name);assert.equal(document.captions[0].words[1].start,1.2);assert.equal(document.language,'en');
  assert(await page.evaluate(()=>Boolean(localStorage.getItem('subtexto-project-v1-backup'))));
  const firstRevision=document.revision;await page.reload();await ready(page,a.id);
  assert.equal((await json('/api/projects/'+a.id+'/editor')).revision,firstRevision);
  console.log('PASS: migración del borrador anterior, palabras, estilo e idioma sin duplicados');
  await page.route('**/api/projects/**/editor',route=>route.request().method()==='PUT'?route.abort():route.continue());
  await page.locator('#project-name').fill('A recuperado');await page.locator('#project-name').dispatchEvent('change');
  await page.waitForFunction(()=>document.getElementById('save-status').textContent.includes('No se pudo guardar'));
  assert.equal((await json('/api/projects/'+a.id+'/editor')).name,'Proyecto A');
  await page.unroute('**/api/projects/**/editor');
  await page.reload();await ready(page,a.id);await saved(page);
  assert.equal((await json('/api/projects/'+a.id+'/editor')).name,'A recuperado');
  console.log('PASS: un fallo de guardado conserva el borrador y lo recupera al reabrir');
  await page.locator('#video-input').setInputFiles(file);
  await page.waitForFunction(old=>{const id=document.getElementById('save-status').dataset.projectId;return id&&id!==old;},a.id);
  const b=await page.evaluate(()=>JSON.parse(localStorage.getItem('subtexto-project-v1')).id);
  await page.locator('#project-name').fill('Proyecto B');await page.locator('#project-name').dispatchEvent('change');
  await page.locator('#add-caption').click();
  await page.getByLabel('Texto del subtítulo 1',{exact:true}).fill('Solo B');
  await page.locator('#style-tab').click();await saved(page);
  assert.equal((await json('/api/projects/'+a.id+'/editor')).captions[0].text,'Hola mundo');
  assert.equal((await json('/api/projects/'+b+'/editor')).captions[0].text,'Solo B');
  await browser.close();browser=null;await stopServer();await startServer();
  browser=await chromium.launch(browserOptions);page=await browser.newPage();
  await page.context().tracing.start({screenshots:true,snapshots:true});
  await page.goto(origin);await ready(page,b);
  assert.equal(await page.locator('#project-name').inputValue(),'Proyecto B');
  assert.equal(await page.getByLabel('Texto del subtítulo 1',{exact:true}).inputValue(),'Solo B');
  console.log('PASS: proyectos A/B independientes tras reiniciar Rust con un navegador sin caché');
  await json('/api/session',post({id:a.id}));await page.close();page=await browser.newPage();
  await page.context().tracing.start({screenshots:true,snapshots:true});
  await page.goto(origin);await ready(page,a.id);
  assert.equal(await page.locator('#project-name').inputValue(),'A recuperado');
  assert.equal(await page.getByLabel('Texto del subtítulo 1',{exact:true}).inputValue(),'Hola mundo');
  const catalog=await json('/api/projects');assert.equal(catalog.length,2);
  document=await json('/api/projects/'+a.id+'/editor');
  const conflict=await fetch(origin+'/api/projects/'+a.id+'/editor',{...post({...document,revision:document.revision-1,name:'Stale'}),method:'PUT'});
  assert.equal(conflict.status,409);assert.equal((await json('/api/projects/'+a.id+'/editor')).name,'A recuperado');
  console.log('PASS: reapertura desde disco, catálogo reconstruible y rechazo de guardados atrasados');
  console.log('Resultados: '+output);
}
main().catch(async error=>{await captureFailure(browser,output,error);console.error(error.stack);process.exitCode=1;}).finally(async()=>{if(browser)await browser.close();await stopServer();});
