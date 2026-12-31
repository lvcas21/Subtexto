'use strict';
const assert=require('node:assert/strict');
const fs=require('node:fs');
const http=require('node:http');
const path=require('node:path');
const {spawn,execFileSync}=require('node:child_process');
const {chromium}=require('playwright');
const {root,serverBinary,browserOptions,mediaBinary,captureFailure,enterEditor,enterProjects}=require('./test-runtime.cjs');
const output=path.join(root,'test-output','progress-'+Date.now());
fs.mkdirSync(output,{recursive:true});
const child=spawn(serverBinary,[],{cwd:root,windowsHide:true,env:{...process.env,PORT:'0',SUBTEXTO_DATA:output,SUBTEXTO_EXIT_ON_STDIN_CLOSE:'1'},stdio:['pipe','pipe','pipe']});
let origin,browser;
const started=new Promise((resolve,reject)=>{
  let text='';const timer=setTimeout(()=>reject(new Error('El servidor no inició. '+text)),15000);
  child.on('error',reject);child.stderr.on('data',chunk=>{text+=chunk;});
  child.stdout.on('data',chunk=>{text+=chunk;const found=text.match(/http:\/\/127\.0\.0\.1:\d+/);if(found){origin=found[0];clearTimeout(timer);resolve();}});
});
async function json(url,init){const response=await fetch(origin+url,init);const value=await response.json();assert(response.ok,JSON.stringify(value));return value;}
const folders=()=>fs.readdirSync(path.join(output,'projects')).length;
async function until(check,message){const end=Date.now()+15000;while(Date.now()<end){if(await check())return;await new Promise(r=>setTimeout(r,50));}throw new Error('No ocurrió: '+message);}
const ffmpeg=args=>execFileSync(mediaBinary('ffmpeg'),['-v','error','-nostdin','-y',...args],{windowsHide:true});

async function main(){
  await started;
  const video=path.join(output,'listo.mp4'),convert=path.join(output,'convertir.avi'),broken=path.join(output,'roto.mp4');
  ffmpeg(['-f','lavfi','-i','color=c=black:s=320x180:r=30:d=2','-f','lavfi','-i','anullsrc=r=16000:cl=mono','-shortest','-c:a','aac','-c:v','libx264','-pix_fmt','yuv420p',video]);
  // MPEG-4 needs a converted preview, long enough to follow and to cancel it.
  ffmpeg(['-f','lavfi','-i','testsrc2=s=1280x720:r=30:d=60','-c:v','mpeg4','-q:v','6',convert]);
  fs.writeFileSync(broken,'esto no es un video');
  browser=await chromium.launch(browserOptions);
  const page=await browser.newPage({viewport:{width:1440,height:1000}});
  await page.context().tracing.start({screenshots:true,snapshots:true});
  const errors=[];page.on('pageerror',error=>errors.push(error.message));
  let posts=0;page.on('request',request=>{if(request.method()==='POST'&&request.url().includes('/api/projects?'))posts++;});
  const $=id=>page.locator('#'+id);
  const opened=()=>page.evaluate(()=>document.getElementById('save-status').dataset.projectId);
  const ready=()=>enterEditor(page);
  const choose=file=>$('video-input').setInputFiles(file);
  const idle=()=>page.waitForFunction(()=>!document.getElementById('import-button').disabled);
  const stage=text=>page.waitForFunction(text=>document.getElementById('activity-stage').textContent.includes(text),text);
  await page.goto(origin);await ready();

  // Every stage is recorded, starting with the one before the transfer.
  await page.evaluate(()=>{
    window.seen=[];
    const note=()=>{const bar=document.getElementById('activity-bar');seen.push({hidden:document.getElementById('activity').hidden,stage:document.getElementById('activity-stage').textContent,value:bar.hasAttribute('value')?bar.value:null});};
    new MutationObserver(note).observe(document.getElementById('activity'),{subtree:true,childList:true,attributes:true,characterData:true});
  });
  await choose(convert);
  assert(await $('activity').isVisible());assert.equal(await $('activity-title').innerText(),'convertir.avi');
  assert.equal(await page.locator('.editor-grid').getAttribute('aria-busy'),'true');
  await choose(video);await page.waitForFunction(()=>document.getElementById('toast').textContent.includes('Espera a que termine'));
  await stage('Convirtiendo');
  await page.waitForFunction(()=>/^\d+%$/.test(document.getElementById('activity-percent').textContent));
  await page.screenshot({path:path.join(output,'importando.png')});
  await page.waitForFunction(()=>document.getElementById('save-status').dataset.projectId!=='demo',null,{timeout:60000});await idle();
  const seen=await page.evaluate(()=>seen);
  assert(!seen[0].hidden);assert(seen.some(s=>s.stage.startsWith('Guardando los cambios')));
  assert(seen.some(s=>s.stage.startsWith('Copiando')));assert(seen.some(s=>s.stage.startsWith('Abriendo')));
  const real=seen.filter(s=>s.stage.startsWith('Convirtiendo')&&s.value!==null).map(s=>s.value);
  assert(real.length&&real.every((value,i)=>value<100&&(!i||value>=real[i-1])),JSON.stringify(real));
  assert(seen.filter(s=>/^(Guardando|Analizando|Creando|Abriendo)/.test(s.stage)).at(-1).value===null);
  assert(await $('activity').isHidden());assert.equal(await page.locator('.editor-grid').getAttribute('aria-busy'),'false');
  assert.equal(posts,1);
  console.log('PASS: importación visible desde el primer momento, porcentaje real y sin envíos dobles');

  const current=await opened(),kept=folders();
  await $('import-button').focus();await choose(convert);
  assert.equal(await page.evaluate(()=>document.activeElement.id),'activity-cancel');
  await stage('Convirtiendo');await $('activity-cancel').click();await idle();
  assert(await $('activity').isHidden());assert((await $('toast').innerText()).includes('cancelada'));
  assert.equal(await page.evaluate(()=>document.activeElement.id),'import-button');
  assert.equal(await opened(),current);await until(()=>folders()===kept,'limpiar la importación cancelada');
  await choose(convert);await stage('Convirtiendo');
  // The import stays where it started, and says why.
  assert(await $('projects-button').isDisabled());assert((await $('projects-button').getAttribute('title')).includes('importación'));
  await page.locator('.brand').click();assert(await $('workspace').isVisible());
  await page.waitForFunction(()=>document.getElementById('toast').textContent.includes('cancélala'));
  await page.reload();await ready();
  await until(()=>folders()===kept,'limpiar la importación abandonada');
  // Another transfer keeps the server busy, so this import is still waiting.
  const busy=http.request(origin+'/api/projects?name=lento.mp4',{method:'POST',headers:{'Content-Type':'application/octet-stream','Content-Length':1000000}});
  busy.on('error',()=>{});busy.write('inicio');await until(()=>folders()===kept+1,'ocupar el servidor');
  await choose(video);await stage('Copiando');await $('activity-cancel').click();await idle();
  assert((await $('toast').innerText()).includes('cancelada'));
  busy.destroy();await until(()=>folders()===kept,'limpiar la transferencia interrumpida');
  console.log('PASS: cancelar, recargar o interrumpir limpia los archivos y conserva el proyecto abierto');

  await choose(broken);await $('activity-retry').waitFor({state:'visible'});
  assert((await $('activity-stage').innerText()).startsWith('No se pudo leer el video.'));assert(await $('activity-bar').isHidden());
  await page.screenshot({path:path.join(output,'error.png')});
  assert(await $('import-button').isEnabled());await $('activity-close').click();assert(await $('activity').isHidden());
  await page.route('**/api/projects?*',route=>route.abort());
  await choose(video);await $('activity-retry').waitFor({state:'visible'});await page.unroute('**/api/projects?*');
  await page.route('**/api/session',route=>route.fulfill({status:500,json:{error:'Fallo de prueba.'}}));
  posts=0;await $('activity-retry').click();await stage('no se pudo abrir');assert.equal(posts,1);
  await page.unroute('**/api/session');await $('activity-retry').click();
  await page.waitForFunction(old=>document.getElementById('save-status').dataset.projectId!==old,current);await idle();
  assert.equal(posts,1);assert.equal(folders(),kept+1);assert(await $('activity').isHidden());
  console.log('PASS: los errores permanecen visibles y reintentar no repite una importación terminada');

  const second=await opened();
  let failing=true;
  await page.route('**/api/library',async route=>{await new Promise(r=>setTimeout(r,500));if(failing)await route.fulfill({status:500,json:{error:'Biblioteca de prueba.'}});else await route.continue();});
  await page.reload();
  await page.waitForFunction(()=>document.getElementById('library-status').textContent==='Cargando proyectos…');assert.equal(await $('project-library').getAttribute('aria-busy'),'true');
  await page.waitForFunction(()=>document.getElementById('library-status').textContent==='Biblioteca de prueba.');
  await page.screenshot({path:path.join(output,'biblioteca-error.png')});
  failing=false;await $('project-library').getByRole('button',{name:'Reintentar'}).click();
  await page.locator('.library-project').first().waitFor();await page.waitForFunction(()=>!document.getElementById('library-status').textContent);
  // The periodic refresh keeps the list when it fails and clears its own error.
  failing=true;await page.waitForFunction(()=>document.getElementById('library-status').textContent==='Biblioteca de prueba.',null,{timeout:8000});
  assert(await page.locator('.library-project').count()>0);
  failing=false;await page.waitForFunction(()=>!document.getElementById('library-status').textContent,null,{timeout:8000});
  await page.unroute('**/api/library');
  const row=await json('/api/projects/'+second+'/editor');
  const cardOf=id=>page.locator('.library-project[data-project-id="'+id+'"]');
  const card=cardOf(row.projectId);
  // A dismissed file dialog must not leave its project as the target of a drop.
  page.once('dialog',dialog=>dialog.accept());
  const chooser=page.waitForEvent('filechooser');await card.getByRole('button',{name:'Reemplazar video'}).click();await chooser;
  const data=fs.readFileSync(video).toString('base64');
  await page.evaluate(data=>{
    const transfer=new DataTransfer();transfer.items.add(new File([Uint8Array.from(atob(data),c=>c.charCodeAt(0))],'soltado.mp4',{type:'video/mp4'}));
    document.dispatchEvent(new DragEvent('drop',{dataTransfer:transfer,bubbles:true,cancelable:true}));
  },data);
  await $('workspace').waitFor({state:'visible'});await idle();
  assert.equal(await page.evaluate(()=>document.activeElement.id),'editor-heading');
  assert.equal((await json('/api/projects/'+row.projectId+'/editor')).mediaId,row.mediaId);
  const mine=await json('/api/projects/'+await opened()+'/editor');
  // Importing from Proyectos stays there; cancelling returns the focus to its origin.
  await enterProjects(page);
  let input=page.waitForEvent('filechooser');await $('library-import').click();
  await (await input).setFiles(convert);await stage('Convirtiendo');
  assert(await $('projects-view').isVisible());assert(await $('new-project').isDisabled());
  assert(await cardOf(row.projectId).getByRole('button',{name:'Abrir',exact:true}).isDisabled());
  assert((await $('library-status').innerText()).includes('importación'));
  assert.equal(await page.evaluate(()=>document.activeElement.id),'activity-cancel');
  await page.screenshot({path:path.join(output,'importando-proyectos.png')});
  await $('activity-cancel').click();await page.waitForFunction(()=>document.activeElement.id==='library-import');
  const replaceWith=async file=>{
    page.once('dialog',dialog=>dialog.accept());input=page.waitForEvent('filechooser');
    await cardOf(mine.projectId).getByRole('button',{name:'Reemplazar video'}).click();await (await input).setFiles(file);
  };
  await replaceWith(convert);await stage('Convirtiendo');await $('activity-cancel').click();
  await page.waitForFunction(id=>document.activeElement.dataset.action==='Reemplazar video'&&document.activeElement.closest('.library-project').dataset.projectId===id,mine.projectId);
  assert.equal((await json('/api/projects/'+mine.projectId+'/editor')).mediaId,mine.mediaId);
  // The server already replaced the video: only opening it is retried.
  const failOpen=()=>page.route('**/api/session',route=>route.request().method()==='POST'?route.fulfill({status:500,json:{error:'Fallo de prueba.'}}):route.continue());
  await failOpen();posts=0;await replaceWith(video);await stage('no se pudo abrir');
  await page.waitForFunction(()=>!document.getElementById('new-project').disabled);
  assert(await $('projects-view').isVisible());assert(await $('activity-close').isVisible());
  const kept1=(await json('/api/projects/'+mine.projectId+'/editor')).mediaId;assert.notEqual(kept1,mine.mediaId);
  await page.unroute('**/api/session');await $('activity-retry').click();await $('workspace').waitFor({state:'visible'});await idle();
  assert.equal(await opened(),kept1);assert.equal(posts,1);assert(await $('activity').isHidden());
  // Reloading after a saved replacement that could not be opened finds the new video.
  await enterProjects(page);await failOpen();await replaceWith(video);await stage('no se pudo abrir');await page.unroute('**/api/session');
  const reloaded=(await json('/api/projects/'+mine.projectId+'/editor')).mediaId;assert.notEqual(reloaded,kept1);
  await page.reload();await ready();assert.equal(await opened(),reloaded);
  await page.waitForTimeout(600);assert.equal((await json('/api/projects/'+mine.projectId+'/editor')).mediaId,reloaded);
  // Retrying while the video plays pauses and saves it, without mixing both videos.
  await page.route('**/api/projects?*',route=>route.abort());await choose(video);await $('activity-retry').waitFor({state:'visible'});await idle();
  await page.unroute('**/api/projects?*');await $('play').click();await page.waitForFunction(()=>!document.getElementById('video').paused);
  await $('activity-retry').click();await page.waitForFunction(old=>document.getElementById('save-status').dataset.projectId!==old,reloaded);await idle();
  assert.equal((await json('/api/projects/'+mine.projectId+'/editor')).mediaId,reloaded);
  await enterProjects(page);await page.route('**/api/projects?*',route=>route.abort());await cardOf(mine.projectId).getByRole('button',{name:'Abrir',exact:true}).click();
  await $('workspace').waitFor({state:'visible'});await enterProjects(page);await replaceWith(video);await $('activity-retry').waitFor({state:'visible'});await page.unroute('**/api/projects?*');
  await $('activity-retry').click();await $('workspace').waitFor({state:'visible'});await idle();
  assert.equal(await opened(),(await json('/api/projects/'+mine.projectId+'/editor')).mediaId);assert.notEqual(await opened(),reloaded);
  // An old retry must not survive opening the project: it would undo later work.
  await enterProjects(page);await failOpen();await replaceWith(video);await stage('no se pudo abrir');await page.unroute('**/api/session');
  await cardOf(mine.projectId).getByRole('button',{name:'Abrir',exact:true}).click();await $('workspace').waitFor({state:'visible'});
  const kept2=await opened();assert.notEqual(kept2,reloaded);assert(await $('activity').isHidden());
  assert.equal((await json('/api/projects/'+mine.projectId+'/editor')).mediaId,kept2);

  // Attaching the video of an empty project from its editor locks it only meanwhile.
  const empty=async()=>{await enterProjects(page);page.once('dialog',dialog=>dialog.accept('Vacío'));await $('new-project').click();await $('workspace').waitFor({state:'visible'});return json('/api/projects/'+await opened()+'/editor');};
  const attach=async file=>{input=page.waitForEvent('filechooser');await $('import-button').click();await (await input).setFiles(file);};
  let blank=await empty();
  await attach(convert);await stage('Convirtiendo');
  assert(await page.locator('.editor-grid').evaluate(node=>node.inert));assert(await $('project-name').isDisabled());
  await $('activity-cancel').click();await idle();
  assert(!await page.locator('.editor-grid').evaluate(node=>node.inert));assert(await $('project-name').isEnabled());
  await failOpen();await attach(video);await stage('no se pudo abrir');await idle();
  assert(await page.locator('.editor-grid').evaluate(node=>node.inert));assert(await $('export-button').isDisabled());
  // While the editor stays locked, the notice that explains it cannot be closed.
  assert(await $('activity-close').isHidden(),'aviso sin cerrar con el editor bloqueado');
  await page.waitForTimeout(600);await page.unroute('**/api/session');
  // Nor does cancelling another import leave the lock unexplained.
  await choose(convert);await stage('Convirtiendo');await $('activity-cancel').click();await idle();
  assert(await $('activity-retry').isVisible());assert((await $('activity-stage').innerText()).includes('no se pudo abrir'));
  await $('activity-retry').focus();await page.keyboard.press('Enter');
  await page.waitForFunction(id=>document.getElementById('save-status').dataset.projectId!==id,blank.mediaId);await idle();
  assert.equal(await page.evaluate(()=>document.activeElement.id),'import-button','foco tras reintentar con el teclado');
  assert.equal(await opened(),(await json('/api/projects/'+blank.projectId+'/editor')).mediaId);
  // Leaving the locked editor opens the replaced video, never the old one.
  blank=await empty();await failOpen();await attach(video);await stage('no se pudo abrir');await idle();await page.unroute('**/api/session');
  await enterProjects(page);assert(await $('activity').isHidden());
  await cardOf(blank.projectId).getByRole('button',{name:'Abrir',exact:true}).click();await $('workspace').waitFor({state:'visible'});
  assert.equal(await opened(),(await json('/api/projects/'+blank.projectId+'/editor')).mediaId);assert.notEqual(await opened(),blank.mediaId);
  await enterProjects(page);await cardOf(mine.projectId).getByRole('button',{name:'Abrir',exact:true}).click();
  await page.waitForFunction(id=>document.getElementById('save-status').dataset.projectId===id,kept2);
  console.log('PASS: Proyectos con carga y reintento; importar desde ambas vistas y un video importado sin abrir no se pierde ni se duplica');

  let task={state:'running',label:'Reconociendo la voz…',progress:40,result:null};
  await page.route('**/api/projects/*/transcribe',async route=>{await new Promise(r=>setTimeout(r,900));await route.fulfill({json:{id:'controlled'}});});
  await page.route('**/api/jobs/controlled',route=>route.fulfill({json:task}));
  const open=async id=>{await enterProjects(page);await cardOf(id).getByRole('button',{name:'Abrir',exact:true}).click();await $('workspace').waitFor({state:'visible'});};
  await $('generate').click();assert(await $('cancel-task').isDisabled());
  await open(row.projectId);assert(await $('task-progress').isHidden());assert(await $('generate').isEnabled());
  await page.waitForTimeout(1000);await open(mine.projectId);
  assert(await $('task-progress').isVisible());assert(await $('cancel-task').isEnabled());assert(await $('generate').isDisabled());
  assert.equal(await $('task-label').innerText(),'Reconociendo la voz…');
  task={state:'failed',error:'Fallo de voz.'};
  await $('task-retry').waitFor({state:'visible'});assert((await $('task-label').innerText()).includes('Fallo de voz.'));
  await open(row.projectId);assert(await $('task-progress').isHidden());await open(mine.projectId);assert(await $('task-retry').isVisible());
  // The notice belongs to that video, and must be seen from the style tab too.
  const failedVideo=await opened();await enterProjects(page);await replaceWith(video);await page.waitForFunction(old=>document.getElementById('save-status').dataset.projectId!==old,failedVideo);await idle();
  assert(await $('task-progress').isHidden(),'error de transcripción del video anterior');
  await $('generate').click();await $('style-tab').click();
  await page.waitForFunction(()=>document.getElementById('toast').textContent.includes('Fallo de voz.'),null,{timeout:4000}).then(()=>true,()=>false).then(ok=>assert(ok,'error de transcripción desde la pestaña Estilo'));
  await $('transcript-tab').click();await $('task-retry').waitFor({state:'visible'});
  task={state:'done',result:[{start:0,end:1,text:'Hola'}]};
  await $('task-retry').click();await page.getByLabel('Texto del subtítulo 1',{exact:true}).waitFor();
  await page.waitForFunction(()=>document.getElementById('task-progress').hidden);
  console.log('PASS: la transcripción conserva su estado, error y reintento al cambiar de proyecto');

  await page.route('**/api/projects/*/export',route=>route.fulfill({status:500,json:{error:'Disco lleno.'}}));
  await $('export-button').click();await $('export-confirm').click();await $('export-error').waitFor({state:'visible'});
  assert((await $('export-error').innerText()).includes('Disco lleno.'));assert(await $('export-confirm').isEnabled());
  await $('export-cancel').click();await $('export-button').click();assert(await $('export-error').isHidden());await $('export-cancel').click();
  await page.route('**/api/projects/*/editor',route=>route.request().method()==='PUT'?route.abort():route.continue());
  await $('project-name').fill('Con reintento');await $('project-name').dispatchEvent('change');
  const retry=$('save-status').getByRole('button',{name:'Reintentar'});await retry.waitFor();
  await page.unroute('**/api/projects/*/editor');await retry.click();
  await page.waitForFunction(()=>document.getElementById('save-status').textContent.includes('Cambios guardados'));
  assert.equal((await json('/api/projects/'+mine.projectId+'/editor')).name,'Con reintento');
  assert.deepEqual(errors,[]);
  assert(!fs.readdirSync(path.join(output,'projects'),{recursive:true}).some(name=>name.endsWith('import.partial')));
  console.log('PASS: exportar y guardar muestran el error y permiten reintentar');
  console.log('Resultados: '+output);
}
main().catch(async error=>{await captureFailure(browser,output,error);console.error(error.stack);process.exitCode=1;}).finally(async()=>{
  if(browser)await browser.close();child.stdin.end();const fallback=setTimeout(()=>child.kill(),5000);fallback.unref();child.once('exit',()=>clearTimeout(fallback));
});
