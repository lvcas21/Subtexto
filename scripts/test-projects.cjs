'use strict';
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const {spawn,execFileSync}=require('node:child_process');
const {chromium}=require('playwright');
const {root,serverBinary,browserOptions,mediaBinary,captureFailure,enterEditor,enterProjects}=require('./test-runtime.cjs');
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
const shot=(page,name)=>page.screenshot({path:path.join(output,name+'.png')});
const focused=page=>page.evaluate(()=>document.activeElement.id||document.activeElement.dataset.action);
const cardOf=(page,id)=>page.locator('.library-project[data-project-id="'+id+'"]');
async function openCard(page,id){await cardOf(page,id).getByRole('button',{name:'Abrir',exact:true}).click();await page.locator('#workspace').waitFor({state:'visible'});}
async function fits(page){assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'desplazamiento horizontal');}

// The logo stays in the corner of the window; the way back, in the corner of the content.
const logo=page=>page.locator('.brand').boundingBox();
async function placement(page){
  for(const [width,height] of [[2560,1200],[1920,1080],[1366,860],[760,600],[380,300]]){
    await page.setViewportSize({width,height});await page.evaluate(()=>scrollTo(0,0));await fits(page);
    const editor=await logo(page);assert(editor.x<=20,'logo en la esquina: '+editor.x);
    const {box,left,top,over}=await page.evaluate(()=>{
      const rect=id=>document.querySelector(id).getBoundingClientRect(),main=document.querySelector('#workspace');
      const nodes=['.brand','.project-top','#check-updates','#import-button','#export-button'].map(rect).filter(r=>r.width);
      return {box:rect('#projects-button').toJSON(),left:main.getBoundingClientRect().left,top:main.getBoundingClientRect().top,
        over:nodes.some((r,i)=>i&&r.left<nodes[i-1].right-.5)||nodes.at(-1).right>innerWidth};
    });
    assert(Math.abs(box.left-left)<1&&box.top-top<30,'volver en la esquina del contenido '+width);assert(!over,'cabecera superpuesta '+width);
    if(width>=760)assert((await page.locator('.editor-grid').boundingBox()).y<190,'altura del editor '+width);
    await enterProjects(page);await page.evaluate(()=>scrollTo(0,0));assert.deepEqual(await logo(page),editor,'el logo no se mueve '+width);
    await enterEditor(page);
  }
  await page.keyboard.press('Shift+Tab');assert.equal(await focused(page),'projects-button');
}

async function emptyStart(){
  browser=await chromium.launch(browserOptions);
  const page=await browser.newPage();await page.context().tracing.start({screenshots:true,snapshots:true});
  await page.goto(origin);
  for(const name of ['Nuevo proyecto','Importar video','Abrir ejemplo'])await page.locator('#project-library').getByRole('button',{name,exact:true}).waitFor();
  assert(await page.locator('#continue-project').isHidden());assert(await page.locator('#workspace').isHidden());
  assert.equal(await focused(page),'projects-heading');await shot(page,'proyectos-vacio');
  await page.keyboard.press('Escape');assert(await page.locator('#projects-view').isVisible());
  await enterEditor(page);await ready(page,'demo');assert.equal(await focused(page),'editor-heading');
  await page.keyboard.press('Escape');assert(await page.locator('#workspace').isVisible(),'Escape no cambia de vista');
  await page.locator('.brand').click();await page.locator('#continue-project').waitFor({state:'visible'});
  assert.match(await page.locator('#continue-project').innerText(),/Continuar «.+»/);
  await page.context().close();
  console.log('PASS: inicio vacío en Proyectos, ejemplo, foco y Continuar');
}

async function views(file){
  const upload=name=>json('/api/projects?name='+name,{method:'POST',headers:{'Content-Type':'application/octet-stream'},body:fs.readFileSync(file)});
  const editor=id=>json('/api/projects/'+id+'/editor');
  const put=(document,change)=>json('/api/projects/'+document.projectId+'/editor',{...post({...document,...change}),method:'PUT'});
  const c=(await upload('Canci%C3%B3n.mp4')).id,d=(await upload('Diario.mp4')).id,e=(await upload('Entrevista.mp4')).id;
  const cue=text=>[{id:'cue',start:0,end:2,text}];
  await put(await editor(c),{captions:cue('Original C')});
  const context=await browser.newContext({viewport:{width:1280,height:800}});await context.tracing.start({screenshots:true,snapshots:true});
  const page=await context.newPage();const errors=[];page.on('pageerror',error=>errors.push(error.message));
  const $=id=>page.locator('#'+id),text=()=>page.getByLabel('Texto del subtítulo 1',{exact:true});
  const failPut=()=>page.route('**/api/projects/*/editor',route=>route.request().method()==='PUT'?route.abort():route.continue());
  const allowPut=()=>page.unroute('**/api/projects/*/editor');
  await page.goto(origin);await cardOf(page,c).waitFor();

  await $('library-search').fill('  CANCION ');
  assert.deepEqual(await page.locator('.library-project h2').allInnerTexts(),['Canción.mp4']);
  assert.match(await $('library-summary').innerText(),/^1 de \d+ proyectos coincide/);
  await $('library-search').fill('no existe');await page.getByText('Sin resultados').waitFor();await shot(page,'proyectos-sin-resultados');
  await page.getByRole('button',{name:'Borrar búsqueda'}).click();assert.equal(await focused(page),'library-search');
  // The refresh keeps the same controls: focus and text stay where they were.
  await cardOf(page,c).getByRole('button',{name:'Duplicar',exact:true}).focus();
  await page.waitForResponse('**/api/library');await page.waitForTimeout(100);assert.equal(await focused(page),'Duplicar');
  await shot(page,'proyectos');
  for(const [width,height,name] of [[760,600,'proyectos-760x600'],[380,300,'proyectos-zoom-200']]){await page.setViewportSize({width,height});await fits(page);await shot(page,name);}
  await page.setViewportSize({width:1280,height:800});
  console.log('PASS: búsqueda sin acentos ni mayúsculas, sin resultados, foco estable y ventanas pequeñas');

  // An answer sent before the rename arrives after it.
  let release,held=new Promise(resolve=>{release=resolve;}),reached;const waiting=new Promise(resolve=>{reached=resolve;});
  await page.route('**/api/library',async route=>{const response=await route.fetch();reached();await held;await route.fulfill({response});},{times:1});
  await waiting;page.once('dialog',dialog=>dialog.accept('Canción nueva'));
  await cardOf(page,c).getByRole('button',{name:'Renombrar',exact:true}).click();
  await cardOf(page,c).getByRole('heading',{name:'Canción nueva'}).waitFor();release();await page.waitForTimeout(300);
  assert.equal(await cardOf(page,c).locator('h2').innerText(),'Canción nueva');
  await page.waitForFunction(()=>document.activeElement.dataset.action==='Renombrar');
  console.log('PASS: una respuesta anterior a la acción no deshace lo que se ve');

  await openCard(page,c);await ready(page,c);
  await page.setViewportSize({width:760,height:600});await fits(page);await shot(page,'editor-760x600');
  await page.setViewportSize({width:380,height:300});await fits(page);await page.setViewportSize({width:1280,height:800});await shot(page,'editor');
  await placement(page);await page.setViewportSize({width:1280,height:800});
  // Leaves with the field still focused: the edit is on disk before the view changes.
  await $('project-name').fill('Canción final');await text().fill('Editado C');
  await page.locator('.brand').click();await $('projects-view').waitFor({state:'visible'});
  let document=await editor(c);assert.equal(document.name,'Canción final');assert.equal(document.captions[0].text,'Editado C');
  await page.waitForFunction(id=>document.activeElement.closest('.library-project')?.dataset.projectId===id,c);assert.equal(await focused(page),'Abrir');
  assert.equal(await $('continue-name').innerText(),'Continuar «Canción final»');
  await page.keyboard.press('Control+z');assert.equal((await editor(c)).revision,document.revision);
  // The same project keeps its undo history, also after renaming it from the list.
  page.once('dialog',dialog=>dialog.accept('Canción'));await cardOf(page,c).getByRole('button',{name:'Renombrar',exact:true}).click();
  await cardOf(page,c).getByRole('heading',{name:'Canción',exact:true}).waitFor();
  await page.waitForFunction(()=>!document.getElementById('continue-project').disabled);await enterEditor(page);
  assert.equal(await $('project-name').inputValue(),'Canción');await $('undo').click();assert.equal(await text().inputValue(),'Original C');
  await enterProjects(page);document=await editor(c);assert.equal(document.captions[0].text,'Original C');assert.equal(document.name,'Canción');
  console.log('PASS: ida y vuelta guarda antes de salir, devuelve el foco y conserva Deshacer');

  await openCard(page,c);await failPut();await text().fill('Sin guardar');
  await $('projects-button').click();await page.waitForFunction(()=>document.getElementById('toast').textContent.includes('Sigues en el editor'));
  assert(await $('workspace').isVisible());assert.equal(await text().inputValue(),'Sin guardar');assert.equal((await editor(c)).captions[0].text,'Original C');
  await allowPut();await $('save-status').getByRole('button',{name:'Reintentar'}).click();
  await page.waitForFunction(()=>document.getElementById('save-status').textContent.includes('Cambios guardados'));
  assert.equal((await editor(c)).captions[0].text,'Sin guardar');
  await put(await editor(c),{captions:cue('Desde el disco')});await text().fill('Mi borrador');
  const loadDisk=$('save-status').getByRole('button',{name:'Cargar la versión del disco'});await loadDisk.waitFor();
  await $('projects-button').click();await page.waitForFunction(()=>document.getElementById('toast').textContent.includes('Sigues en el editor'));
  assert(await $('workspace').isVisible());assert.equal(await text().inputValue(),'Mi borrador');
  await shot(page,'editor-conflicto');
  // Edits made while it loads must not reach the disk later over the loaded version.
  await page.route('**/api/session',async route=>{await new Promise(resolve=>setTimeout(resolve,700));await route.continue();},{times:1});
  await text().fill('Mi borrador');await loadDisk.click();
  await page.waitForFunction(()=>document.querySelector('.editor-grid').inert);await page.waitForFunction(()=>document.querySelector('#caption-list textarea').value==='Desde el disco');
  assert.equal((await editor(c)).captions[0].text,'Desde el disco');
  await page.waitForTimeout(600);assert.equal((await editor(c)).captions[0].text,'Desde el disco');
  assert.deepEqual(await page.evaluate(id=>Object.keys(localStorage).filter(key=>key.startsWith('subtexto-conflict-v2:'+id)).map(key=>JSON.parse(localStorage.getItem(key)).captions[0].text),c),['Mi borrador']);
  await $('undo').click();assert.equal(await text().inputValue(),'Mi borrador');
  await enterProjects(page);assert.equal((await editor(c)).captions[0].text,'Mi borrador');
  console.log('PASS: un guardado fallido o en conflicto mantiene el editor y conserva el borrador');

  // Interrupted drafts of any project, not only the last one.
  const keep=(document,change)=>page.evaluate(([document,change])=>localStorage.setItem('subtexto-draft-v2:'+document.projectId,JSON.stringify({...document,id:document.mediaId,storageVersion:2,writerId:'interrumpido',sequence:5,dirty:true,...change})),[document,change]);
  await keep(await editor(d),{captions:cue('Recuperado D')});
  const stale=await editor(e);await put(stale,{captions:cue('Disco E')});await keep(stale,{captions:cue('Borrador E')});
  await page.reload();await cardOf(page,d).waitFor();assert.equal((await editor(d)).captions[0].text,'Recuperado D');
  assert.match(await $('continue-name').innerText(),/Canción/);
  await openCard(page,e);assert.equal(await text().inputValue(),'Disco E');await $('undo').click();assert.equal(await text().inputValue(),'Borrador E');
  await enterProjects(page);
  // The draft of the previous version is migrated even if its first attempt failed.
  const old=(await upload('Antiguo.mp4')).id;
  await page.evaluate(id=>localStorage.setItem('subtexto-project-v1',JSON.stringify({id,name:'Migrado',captions:[{id:'old',start:0,end:1,text:'Texto antiguo'}],style:{},language:'es',current:0})),old);
  await failPut();await page.reload();await page.waitForFunction(()=>document.getElementById('toast').textContent.includes('se conserva en este equipo'));await allowPut();
  await openCard(page,d);await enterProjects(page);await openCard(page,old);
  assert.equal(await text().inputValue(),'Texto antiguo');assert.equal((await editor(old)).name,'Migrado');
  console.log('PASS: borradores interrumpidos y migración de la versión anterior al abrir desde Proyectos');

  // A slow opening locks the list, so the session always matches the open project.
  await enterProjects(page);
  await page.route('**/api/session',async route=>{await new Promise(resolve=>setTimeout(resolve,500));await route.continue();},{times:1});
  await cardOf(page,d).getByRole('button',{name:'Abrir',exact:true}).click();
  assert(await cardOf(page,e).getByRole('button',{name:'Abrir',exact:true}).isDisabled());
  await ready(page,d);assert.equal((await json('/api/session')).id,d);

  // The result of a transcription belongs to its project, wherever the user is.
  let done=false,failed=false;
  await page.route('**/api/projects/*/transcribe',route=>route.fulfill({json:{id:'voz'}}));
  await page.route('**/api/jobs/voz',route=>route.fulfill({json:{state:failed?'failed':done?'done':'running',error:failed?'Fallo de voz.':null,label:'Reconociendo la voz…',progress:30,result:done?[{start:0,end:1,text:'Voz'}]:null}}));
  const transcribe=async()=>{done=false;await $('generate').click();await $('confirm-generate').click();await page.waitForFunction(()=>!document.getElementById('cancel-task').disabled);};
  await transcribe();await enterProjects(page);await cardOf(page,d).getByText('Procesando').waitFor();
  await page.route('**/api/library',async route=>{const rows=await (await route.fetch()).json();rows.find(row=>row.projectId===d).tasks=[{label:'Reconociendo la voz…',progress:30}];await route.fulfill({json:rows});});
  await cardOf(page,d).getByText('Reconociendo la voz… · 30%').waitFor();
  assert.equal(await $('library-announcement').textContent(),(await editor(d)).name+': Reconociendo la voz…');
  await shot(page,'proyectos-progreso');await page.unroute('**/api/library');
  await failPut();done=true;await page.waitForFunction(()=>document.getElementById('toast').textContent.includes('Su resultado está disponible'));await allowPut();
  assert.equal((await editor(d)).captions[0].text,'Recuperado D');
  page.once('dialog',dialog=>dialog.accept());await openCard(page,d);
  assert.equal(await text().inputValue(),'Voz');await $('undo').click();assert.equal(await text().inputValue(),'Recuperado D');
  await transcribe();await enterProjects(page);done=true;await page.waitForFunction(()=>document.getElementById('toast').textContent.includes('Subtítulos guardados en'));
  assert.equal((await editor(d)).captions[0].text,'Voz');await openCard(page,d);assert.equal(await text().inputValue(),'Voz');
  await $('undo').click();assert.equal(await text().inputValue(),'Recuperado D');
  // The text changed after starting: the result waits instead of replacing it.
  await transcribe();await text().fill('Corregido a mano');await enterProjects(page);
  await page.evaluate(()=>{document.getElementById('toast').textContent='';});done=true;
  await page.waitForFunction(()=>document.getElementById('toast').textContent.includes('Su resultado está disponible'));
  assert.equal((await editor(d)).captions[0].text,'Corregido a mano');
  page.once('dialog',dialog=>dialog.dismiss());await openCard(page,d);assert.equal(await text().inputValue(),'Corregido a mano');
  console.log('PASS: la transcripción permite navegar y su resultado no se pierde ni pisa correcciones');

  await transcribe();await enterProjects(page);failed=true;
  await page.waitForFunction(()=>/subtítulos de «.+»\. Fallo de voz/.test(document.getElementById('toast').textContent));
  page.once('dialog',dialog=>dialog.dismiss());await openCard(page,d);await $('task-retry').waitFor({state:'visible'});

  let stopped=false;
  await page.route('**/api/projects/*/export',route=>route.fulfill({json:{id:'mp4'}}));
  await page.route('**/api/jobs/mp4',route=>{if(route.request().method()==='DELETE')stopped=true;return route.fulfill({json:{state:stopped?'cancelled':'running',label:'Creando el MP4…',progress:20}});});
  await $('export-button').click();await $('export-confirm').click();await page.waitForFunction(()=>document.getElementById('export-status').textContent==='Creando el MP4…');
  await page.keyboard.press('Escape');assert(await $('export-dialog').isVisible());assert(await $('projects-button').isDisabled());
  await $('export-cancel').click();await $('export-dialog').waitFor({state:'hidden'});assert(await $('workspace').isVisible());assert(await $('projects-button').isEnabled());
  assert.deepEqual(errors,[]);
  console.log('PASS: la exportación se queda en su diálogo hasta cancelar');
}

async function main(){
  await startServer();
  const file=path.join(output,'fixture.mp4');
  execFileSync(mediaBinary('ffmpeg'),['-v','error','-nostdin','-y','-f','lavfi','-i','color=c=black:s=640x360:r=30:d=3','-f','lavfi','-i','anullsrc=r=16000:cl=mono','-shortest','-c:a','aac','-c:v','libx264','-pix_fmt','yuv420p',file],{windowsHide:true});
  await emptyStart();
  const a=await json('/api/projects?name=A.mp4',{method:'POST',headers:{'Content-Type':'application/octet-stream'},body:fs.readFileSync(file)});
  let page=await browser.newPage();
  await page.context().tracing.start({screenshots:true,snapshots:true});
  await page.goto(origin);await page.locator('.library-project').waitFor();
  const legacy={id:a.id,name:'Proyecto A',captions:[{id:'spoken',start:0,end:2.5,text:'Hola mundo',words:[{text:'Hola',start:0.2,end:0.8},{text:'mundo',start:1.2,end:2.}]}],style:{font:'georgia',mode:'karaoke',x:35,y:65},language:'en',current:1.4};
  await page.evaluate(data=>localStorage.setItem('subtexto-project-v1',JSON.stringify(data)),legacy);
  await page.reload();await enterEditor(page);await ready(page,a.id);
  let document=await json('/api/projects/'+a.id+'/editor');
  assert.equal(document.name,legacy.name);assert.equal(document.captions[0].words[1].start,1.2);assert.equal(document.language,'en');
  assert(await page.evaluate(()=>Boolean(localStorage.getItem('subtexto-project-v1-backup'))));
  const firstRevision=document.revision;await page.reload();await enterEditor(page);await ready(page,a.id);
  assert.equal((await json('/api/projects/'+a.id+'/editor')).revision,firstRevision);
  console.log('PASS: migración del borrador anterior, palabras, estilo e idioma sin duplicados');
  await page.route('**/api/projects/**/editor',route=>route.request().method()==='PUT'?route.abort():route.continue());
  await page.locator('#project-name').fill('A recuperado');await page.locator('#project-name').dispatchEvent('change');
  await page.waitForFunction(()=>document.getElementById('save-status').textContent.includes('No se pudo guardar'));
  assert.equal((await json('/api/projects/'+a.id+'/editor')).name,'Proyecto A');
  await page.unroute('**/api/projects/**/editor');
  await page.reload();await enterEditor(page);await ready(page,a.id);await saved(page);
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
  await page.goto(origin);await enterEditor(page);await ready(page,b);
  assert.equal(await page.locator('#project-name').inputValue(),'Proyecto B');
  assert.equal(await page.getByLabel('Texto del subtítulo 1',{exact:true}).inputValue(),'Solo B');
  console.log('PASS: proyectos A/B independientes tras reiniciar Rust con un navegador sin caché');
  await json('/api/session',post({id:a.id}));await page.close();page=await browser.newPage();
  await page.context().tracing.start({screenshots:true,snapshots:true});
  await page.goto(origin);await enterEditor(page);await ready(page,a.id);
  assert.equal(await page.locator('#project-name').inputValue(),'A recuperado');
  assert.equal(await page.getByLabel('Texto del subtítulo 1',{exact:true}).inputValue(),'Hola mundo');
  const catalog=await json('/api/projects');assert.equal(catalog.length,2);
  document=await json('/api/projects/'+a.id+'/editor');
  const conflict=await fetch(origin+'/api/projects/'+a.id+'/editor',{...post({...document,revision:document.revision-1,name:'Stale'}),method:'PUT'});
  assert.equal(conflict.status,409);assert.equal((await json('/api/projects/'+a.id+'/editor')).name,'A recuperado');
  console.log('PASS: reapertura desde disco, catálogo reconstruible y rechazo de guardados atrasados');
  const showLibrary=()=>enterProjects(page);
  const section=name=>page.locator('[data-filter="'+name+'"]').click();
  const card=id=>page.locator('.library-project[data-project-id="'+id+'"]');
  await showLibrary();page.once('dialog',dialog=>dialog.accept('Proyecto vacío'));await page.locator('#new-project').click();
  await page.waitForFunction(()=>document.getElementById('project-name').value==='Proyecto vacío');
  const empty=await page.evaluate(()=>JSON.parse(localStorage.getItem('subtexto-project-v1')).id);
  assert.equal((await json('/api/projects/'+empty)).empty,true);
  assert(await page.locator('#add-caption').isDisabled());
  await page.locator('#import-button').click();await page.locator('#video-input').setInputFiles(file);
  await page.waitForFunction(empty=>document.getElementById('save-status').dataset.projectId!==empty,empty);await saved(page);
  const attached=await json('/api/projects/'+empty+'/editor');assert.notEqual(attached.mediaId,empty);
  assert.equal((await json('/api/library')).filter(row=>row.projectId===empty).length,1);
  await showLibrary();await card(empty).getByRole('button',{name:'Duplicar',exact:true}).click();
  await page.waitForFunction(()=>Array.from(document.querySelectorAll('.library-project h2')).some(el=>el.textContent.includes('(copia)')));
  const copy=(await json('/api/library')).find(row=>row.name==='Proyecto vacío (copia)');assert(copy);
  assert(fs.existsSync(path.join(output,'projects',copy.mediaId,'source.media')));
  assert.notEqual(copy.projectId,empty);
  await card(copy.projectId).getByRole('button',{name:'Abrir',exact:true}).click();await ready(page,copy.mediaId);
  await showLibrary();await card(copy.projectId).getByRole('button',{name:'Archivar',exact:true}).click();
  await page.waitForFunction(()=>!document.getElementById('save-status').dataset.projectId);
  assert(await page.locator('#continue-project').isHidden(),'no se ofrece continuar un proyecto archivado');
  await section('archived');
  await card(copy.projectId).getByRole('button',{name:'Restaurar',exact:true}).click();
  await section('active');
  page.once('dialog',dialog=>dialog.accept());await card(copy.projectId).getByRole('button',{name:'A la papelera',exact:true}).click();
  await page.waitForFunction(()=>!Array.from(document.querySelectorAll('.library-project h2')).some(el=>el.textContent.includes('(copia)')));
  await section('trash');
  assert(fs.existsSync(path.join(output,'projects',copy.mediaId,'source.media')));
  await card(copy.projectId).getByRole('button',{name:'Restaurar',exact:true}).click();
  await section('active');
  await card(a.id).getByRole('button',{name:'Abrir',exact:true}).click();await ready(page,a.id);
  assert.equal(await page.locator('#project-name').inputValue(),'A recuperado');
  console.log('PASS: biblioteca, proyecto vacío, adjuntar video, copia independiente, archivo y papelera recuperables');
  // Relinking recreates managed media without losing the current text or style.
  fs.renameSync(path.join(output,'projects',a.id,'source.media'),path.join(output,'projects',a.id,'source.saved'));
  await showLibrary();
  const relinkChooser=page.waitForEvent('filechooser');
  await card(a.id).getByRole('button',{name:'Revincular video',exact:true}).click();
  await (await relinkChooser).setFiles(file);
  await page.waitForFunction(id=>document.getElementById('save-status').dataset.projectId!==id,a.id);await saved(page);
  const relinked=await json('/api/projects/'+a.id+'/editor');assert.notEqual(relinked.mediaId,a.id);
  assert.equal(relinked.captions[0].text,'Hola mundo');assert.equal(relinked.style.font,'georgia');
  console.log('PASS: revincular conserva el proyecto, subtítulos y estilo');
  let completed=false;
  await page.route('**/api/projects/'+relinked.mediaId+'/transcribe',route=>route.fulfill({json:{id:'controlled'}}));
  await page.route('**/api/jobs/controlled',route=>route.fulfill({json:{state:completed?'done':'running',label:'Reconociendo proyecto A',projectId:relinked.mediaId,progress:50,result:completed?[{start:0.2,end:2,text:'Resultado de A'}]:null}}));
  await page.locator('#generate').click();await page.locator('#confirm-generate').click();
  await page.waitForFunction(()=>!document.getElementById('cancel-task').disabled);
  await showLibrary();await card(b).getByRole('button',{name:'Abrir',exact:true}).click();await ready(page,b);
  assert(await page.locator('#task-progress').isHidden());
  completed=true;
  await page.waitForFunction(async id=>{const doc=await fetch('/api/projects/'+id+'/editor').then(r=>r.json());return doc.captions[0]?.text==='Resultado de A';},a.id);
  assert.equal(await page.getByLabel('Texto del subtítulo 1',{exact:true}).inputValue(),'Solo B');
  assert.equal((await json('/api/projects/'+b+'/editor')).captions[0].text,'Solo B');
  console.log('PASS: una transcripción tardía se guarda en A mientras B permanece abierto e intacto');
  await page.close();await views(file);
  console.log('Resultados: '+output);
}
main().catch(async error=>{await captureFailure(browser,output,error);console.error(error.stack);process.exitCode=1;}).finally(async()=>{if(browser)await browser.close();await stopServer();});
