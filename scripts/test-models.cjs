'use strict';
// The selector of the speech model against the real server, except for downloads and recognition:
// their addresses are fixed in the application and weigh hundreds of megabytes.
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const {spawn,execFileSync}=require('node:child_process');
const {chromium}=require('playwright');
const {root,serverBinary,browserOptions,mediaBinary,captureFailure,enterProjects}=require('./test-runtime.cjs');
const output=path.join(root,'test-output','models-'+Date.now());
fs.mkdirSync(output,{recursive:true});
const child=spawn(serverBinary,[],{cwd:root,windowsHide:true,env:{...process.env,PORT:'0',SUBTEXTO_DATA:output,SUBTEXTO_EXIT_ON_STDIN_CLOSE:'1'},stdio:['pipe','pipe','pipe']});
let origin,browser;
const started=new Promise((resolve,reject)=>{
  let text='';const timer=setTimeout(()=>reject(new Error('El servidor no inició. '+text)),15000);
  child.on('error',reject);child.stderr.on('data',chunk=>{text+=chunk;});
  child.stdout.on('data',chunk=>{text+=chunk;const found=text.match(/http:\/\/127\.0\.0\.1:\d+/);if(found){origin=found[0];clearTimeout(timer);resolve();}});
});
async function json(url,init){const response=await fetch(origin+url,init);const value=await response.json();assert(response.ok,JSON.stringify(value));return value;}
const send=(method,data)=>({method,headers:{'Content-Type':'application/json'},body:JSON.stringify(data)});
const editor=id=>json('/api/projects/'+id+'/editor');

// The state that the server would keep, moved by each test.
const speech={
  free:80e9,requests:0,flying:0,most:0,held:null,late:false,refuse:null,calls:[],
  models:{
    base:{id:'base',state:'installed',included:true,inUse:false,downloadBytes:0,downloadedBytes:0,unpackBytes:0,unpackedBytes:0,requiredBytes:0,error:null},
    parakeet:{id:'parakeet',state:'available',included:false,inUse:false,downloadBytes:520568106,downloadedBytes:0,unpackBytes:693484445,unpackedBytes:0,requiredBytes:1314052551,error:null},
    turbo:{id:'turbo',state:'available',included:false,inUse:false,downloadBytes:574041195,downloadedBytes:0,unpackBytes:0,unpackedBytes:0,requiredBytes:674041195,error:null},
  },
};
const {parakeet,turbo}=speech.models;
const job={request:null,refuse:null,view:null};
async function simulate(context){
  await context.route('**/api/models**',async route=>{
    const method=route.request().method(),[,id,operation]=new URL(route.request().url()).pathname.match(/models(?:\/(\w+)(\/download)?)?$/);
    if(method==='GET'){
      speech.requests++;speech.most=Math.max(speech.most,++speech.flying);
      await speech.held;speech.flying--;
      return route.fulfill({json:{models:Object.values(speech.models),freeBytes:speech.free}}).catch(()=>{});
    }
    speech.calls.push(method+' '+id+(operation??''));
    const model=speech.models[id],refusal=speech.refuse;speech.refuse=null;
    if(refusal)return route.fulfill({status:refusal[0],json:{error:refusal[1]}});
    if(method==='POST'){Object.assign(model,{state:'downloading',downloadedBytes:0,unpackedBytes:0,error:null});return route.fulfill({status:202,json:{id}});}
    if(!operation){model.state='available';return route.fulfill({json:{removed:true}});}
    // Activated just before the cancellation arrives.
    if(speech.late){speech.late=false;model.state='installed';}
    const cancelled=['downloading','extracting'].includes(model.state);
    if(cancelled)model.state='cancelling';
    return route.fulfill({json:{cancelled}});
  });
  await context.route('**/api/projects/*/transcribe',route=>{
    job.request={project:new URL(route.request().url()).pathname.split('/')[3],...route.request().postDataJSON()};
    if(job.refuse){const [status,error]=job.refuse;job.refuse=null;return route.fulfill({status,json:{error}});}
    job.view={state:'running',label:'Comprobando el modelo…',progress:null,result:null};
    return route.fulfill({status:202,json:{id:'voz'}});
  });
  await context.route('**/api/jobs/voz',route=>{
    if(route.request().method()==='DELETE')job.view={state:'cancelled'};
    return route.fulfill({json:job.view});
  });
}
// The captions that each engine returns: Whisper groups the words and Parakeet times each one.
const spoken={
  base:[{start:0,end:1.2,text:'Hola avión',words:[{text:'Hola',start:0,end:0.5},{text:'avión',start:0.5,end:1.2}]}],
  turbo:[{start:0.1,end:1.8,text:'Hola, avión.',words:[{text:'Hola,',start:0.1,end:0.7},{text:'avión.',start:0.9,end:1.8}]}],
  parakeet:[{start:0.24,end:0.96,text:'¿Hola?',words:[{text:'¿Hola?',start:0.24,end:0.96}]},{start:1.12,end:1.92,text:'Un avión',words:[{text:'Un',start:1.12,end:1.16},{text:'avión',start:1.2,end:1.92}]}],
};

async function main(){
  await started;
  const file=path.join(output,'clip.mp4');
  execFileSync(mediaBinary('ffmpeg'),['-v','error','-nostdin','-y','-f','lavfi','-i','color=c=0x253d37:s=640x360:r=30:d=2','-f','lavfi','-i','anullsrc=r=16000:cl=mono','-shortest','-c:a','aac','-c:v','libx264','-pix_fmt','yuv420p',file],{windowsHide:true});
  const upload=async name=>(await json('/api/projects?name='+name+'.mp4',{method:'POST',headers:{'Content-Type':'application/octet-stream'},body:fs.readFileSync(file)})).id;
  const put=(document,change)=>json('/api/projects/'+document.projectId+'/editor',send('PUT',{...document,...change}));
  const a=await upload('Alfa'),b=await upload('Beta'),before=['Primera frase','Segunda frase'];
  await put(await editor(a),{captions:before.map((text,index)=>({id:'cue-'+index,start:index,end:index+0.9,text}))});
  browser=await chromium.launch(browserOptions);
  const context=await browser.newContext({viewport:{width:1366,height:955},acceptDownloads:true});
  await context.tracing.start({screenshots:true,snapshots:true});await simulate(context);
  context.setDefaultTimeout(10000);const errors=[];context.on('weberror',error=>errors.push(error.error().message));
  const page=await context.newPage();
  // Its time can be advanced, to check what happens later without waiting for it.
  await page.clock.install();
  const $=(id,at=page)=>at.locator('#'+id);
  const option=(id,at=page)=>at.locator('[data-model="'+id+'"]');
  const act=(name,at=page)=>$('model-detail',at).getByRole('button',{name,exact:true});
  const shows=(id,text,at=page)=>at.waitForFunction(([id,text])=>document.getElementById(id)?.textContent.includes(text),[id,text]);
  const title=(text,at)=>shows('model-detail-title',text,at),said=text=>shows('model-status',text),label=text=>shows('task-label',text),toast=text=>shows('toast',text);
  const focused=()=>page.evaluate(()=>document.activeElement.id||document.activeElement.dataset.action||document.activeElement.dataset.model);
  const shot=(name,at=page)=>at.screenshot({path:path.join(output,name+'.png')});
  const value=()=>$('model-value').innerText();
  const saved=async()=>{await shows('save-status','Cambios guardados');};
  const enter=async(id,at=page)=>{
    await at.locator('.library-project[data-project-id="'+id+'"]').getByRole('button',{name:'Abrir',exact:true}).click();
    await at.waitForFunction(id=>document.getElementById('save-status').dataset.projectId===id&&!document.getElementById('workspace').hidden,id);
  };
  const open=async id=>{await enterProjects(page);await enter(id);};
  const captions=()=>page.locator('.caption-text').evaluateAll(nodes=>nodes.map(node=>node.value));
  const inspect=async id=>{if(await $('model-picker').isHidden())await $('model-toggle').click();await option(id).click();};
  const choose=async id=>{await inspect(id);await act('Usar en este proyecto').click();await saved();};
  const generate=async()=>{await $('generate').click();await $('confirm-generate').click();};

  // Nothing is requested until it opens, and the keyboard is enough.
  await page.goto(origin);await enter(a);
  assert.equal(speech.requests,0,'un proyecto con Base no consulta los modelos');
  await $('language').focus();await page.keyboard.press('Tab');assert.equal(await focused(),'model-toggle');
  assert.equal(await page.getByRole('button',{name:'Modelo Whisper Base',exact:true}).count(),1,'nombre accesible');
  await page.keyboard.press('Enter');await page.waitForFunction(()=>document.querySelector('[data-model="parakeet"]').textContent.includes('520,6 MB'));
  assert.equal(await $('model-toggle').getAttribute('aria-expanded'),'true');
  assert.match(await option('base').innerText(),/Elegido/);assert.match(await option('turbo').innerText(),/574 MB/);
  await page.keyboard.press('Tab');await page.keyboard.press('Tab');assert.equal(await focused(),'parakeet');
  await page.keyboard.press('Space');await title('Disponible para descargar');assert.equal(await focused(),'model-detail-title');
  await page.keyboard.press('Escape');assert.equal(await focused(),'model-toggle');assert(await $('model-picker').isHidden());
  await inspect('turbo');await title('Muy lento en la mayoría de los equipos');
  assert.match(await $('model-detail').innerText(),/Elegir el idioma del video acorta la espera/);assert.doesNotMatch(await $('workspace').innerText(),/\bCPU\b/);
  console.log('PASS: el selector se abre, se recorre y se cierra con el teclado');

  // Download: progress, stages, another window, and installed without being chosen.
  await inspect('parakeet');await act('Descargar').click();await title('Descargando Parakeet…');
  assert.equal(await focused(),'model-detail-title');await said('Descargando Parakeet…');
  await act('Cancelar').focus();parakeet.downloadedBytes=218700000;
  await shows('model-detail','218,7 de 520,6 MB');assert.equal(await focused(),'cancel','el progreso no quita el foco');
  assert.equal(Math.floor(await page.getByRole('progressbar',{name:'Descargando Parakeet…'}).evaluate(node=>node.value)),42);
  const second=await context.newPage();await second.goto(origin);await enter(b,second);
  await $('model-toggle',second).click();await option('parakeet',second).click();await title('Descargando Parakeet…',second);
  Object.assign(parakeet,{state:'extracting',unpackedBytes:346742222});await title('Preparando la instalación…');await said('Preparando la instalación…');
  parakeet.state='activating';await title('Instalando el modelo…');assert.equal(await page.locator('.model-meter progress').getAttribute('value'),null);
  parakeet.state='installed';await title('Descargado');await title('Descargado',second);await said('Parakeet descargado');await second.close();
  assert.equal(await value(),'Whisper Base','descargar no activa el modelo');
  let asked=speech.requests;await page.clock.runFor(20000);assert.equal(speech.requests,asked,'sondeo en reposo');
  // In another project, the end is announced and nothing is chosen.
  await inspect('turbo');await act('Descargar').click();await title('Descargando Whisper Large v3 Turbo…');await open(b);
  turbo.state='installed';await toast('Whisper Large v3 Turbo descargado');assert.equal(await value(),'Whisper Base');
  asked=speech.requests;await page.clock.runFor(20000);assert.equal(speech.requests,asked,'sondeo en reposo');
  console.log('PASS: progreso, etapas e instalación en dos ventanas, sin sondeo en reposo');

  // The choice belongs to its project. The language stays for Whisper, and the captions as they were.
  await open(a);await $('language').selectOption('pt');await choose('parakeet');
  assert.equal(await focused(),'model-toggle');assert.equal(await value(),'Parakeet');
  assert(await $('language').isHidden());assert.equal(await page.getByLabel('Idioma del video').inputValue(),'Detección automática');
  let document=await editor(a);assert.equal(document.model,'parakeet');assert.equal(document.language,'pt');
  assert.deepEqual(await captions(),before,'elegir un modelo no toca los subtítulos');
  await open(b);assert.equal(await value(),'Whisper Base');assert.equal((await editor(b)).model,undefined,'un proyecto anterior no cambia al abrirse');
  await page.reload();await enter(a);assert.equal(await value(),'Parakeet');
  // Another client saved meanwhile: the choice waits as a draft and the version on disk can be loaded.
  await put(await editor(a),{model:'turbo'});await inspect('base');await act('Usar en este proyecto').click();
  await $('save-status').getByRole('button',{name:'Cargar la versión del disco'}).click();
  await shows('model-value','Whisper Large v3 Turbo');assert.equal(await $('language').inputValue(),'pt');await saved();
  console.log('PASS: el modelo se guarda en su proyecto y conserva idioma y subtítulos');

  // Project, model and language are those of the confirmation, whatever changes later.
  await choose('parakeet');await generate();await label('Comprobando el modelo…');
  assert.deepEqual(job.request,{project:a,model:'parakeet',language:'auto'});
  Object.assign(parakeet,{state:'verifying',inUse:true});await inspect('parakeet');await shows('model-detail','Este modelo se está usando.');
  assert(await act('Retirar modelo').isHidden());
  await choose('base');assert.equal(await $('language').inputValue(),'pt');await open(b);
  Object.assign(parakeet,{state:'installed',inUse:false});job.view={state:'done',result:spoken.parakeet};
  await toast('Subtítulos guardados en «Alfa.mp4»');assert.deepEqual(await captions(),[]);assert.deepEqual((await editor(b)).captions,[]);
  document=await editor(a);assert.equal(document.model,'base');assert.deepEqual(document.captions.map(caption=>caption.text),['¿Hola?','Un avión']);
  console.log('PASS: cambiar de proyecto o de modelo no mezcla resultados');

  // The captions of each engine work in the preview and in the exported video.
  await $('style-tab').click();await $('caption-mode').selectOption('karaoke');await $('transcript-tab').click();await $('language').selectOption('fr');
  for(const [id,result] of Object.entries(spoken)){
    if(id!=='base')await choose(id);
    if((await captions()).length)await generate();else await $('generate').click();
    await label('Comprobando el modelo…');assert.deepEqual(job.request,{project:b,model:id,language:id==='parakeet'?'auto':'fr'});
    job.view={state:'done',result};await toast('Subtítulos generados');
    assert.deepEqual(await captions(),result.map(caption=>caption.text));await saved();
    assert.deepEqual((await editor(b)).captions.map(({id:_,...caption})=>caption),result,'tiempos de palabra de '+id);
    const word=result.at(-1).words.at(-1);
    await $('seek').evaluate((node,time)=>{node.value=time;node.dispatchEvent(new Event('input'));},(word.start+word.end)/2);
    await page.waitForFunction(text=>document.querySelector('#caption-overlay .active')?.textContent.trim()===text,word.text);
    await $('export-button').click();const exported=page.waitForEvent('download');await $('export-confirm').click();
    const video=await (await exported).path();
    assert.equal(execFileSync(mediaBinary('ffprobe'),['-v','error','-select_streams','v','-show_entries','stream=codec_name','-of','csv=p=0',video],{windowsHide:true}).toString().trim(),'h264');
    await $('export-dialog').waitFor({state:'hidden'});
  }
  console.log('PASS: vista previa y MP4 con los subtítulos de los tres motores');

  // What the server answers is explained, without losing the choice nor the captions.
  const kept=await captions();
  await generate();await label('Comprobando');job.view={state:'done',result:[]};await label('No se encontró voz en el audio. Los subtítulos no cambiaron.');
  assert.deepEqual(await captions(),kept);await saved();
  for(const status of [400,409,422,429]){
    job.refuse=[status,'Motivo '+status+'.'];await generate();await label('Motivo '+status+'.');
    assert.equal(await value(),'Parakeet');assert.deepEqual(await captions(),kept);
  }
  // Removed elsewhere after confirming: the preference stays, and Base or another download are offered.
  await $('generate').click();await $('confirm-dialog').waitFor();parakeet.state='available';
  job.refuse=[404,'Parakeet v3 no está instalado.'];await $('confirm-generate').click();await title('No disponible');
  assert.equal(await focused(),'model-detail-title');await label('no está instalado');
  assert.equal(await value(),'Parakeet · No disponible');assert.equal((await editor(b)).model,'parakeet');await shot('no-disponible');
  await page.reload();await enter(b);await shows('model-value','Parakeet · No disponible');
  await $('generate').click();await title('No disponible');await said('Elige Whisper Base');assert(await $('confirm-dialog').isHidden());
  assert.equal((await editor(b)).model,'parakeet','nunca se cambia en silencio');
  await act('Usar Whisper Base').click();await saved();assert.equal((await editor(b)).model,'base');assert.deepEqual(await captions(),kept);
  console.log('PASS: errores, silencio y modelo no disponible conservan la elección y los subtítulos');

  // Failures of the download, cancelling and trying again.
  await inspect('parakeet');speech.free=820e6;speech.refuse=[507,'No hay espacio suficiente.'];await act('Descargar').click();await title('Espacio insuficiente');
  await said('Se necesitan 1,32 GB libres para instalar Parakeet. Hay 820 MB disponibles.');await shot('sin-espacio');
  speech.free=80e9;await act('Reintentar').click();await title('Descargando Parakeet…');
  Object.assign(parakeet,{state:'available',error:'La descarga se interrumpió. Comprueba la conexión y vuelve a intentarlo.'});
  await title('No se pudo descargar Parakeet');await said('Comprueba tu conexión y vuelve a intentarlo.');assert.equal(await focused(),'model-detail-title');
  await act('Reintentar').click();await title('Descargando Parakeet…');await act('Cancelar').click();await title('Cancelando…');
  parakeet.state='available';await title('Descarga cancelada');await said('Descarga cancelada');
  // Too late to cancel: it was already being activated.
  await act('Reintentar').click();await title('Descargando Parakeet…');speech.late=true;await act('Cancelar').click();await title('Descargado');await said('Parakeet descargado');
  parakeet.state='available';speech.refuse=[409,'Se está instalando una actualización de Subtexto.'];
  await $('model-toggle').click();await inspect('parakeet');await act('Descargar').click();await shows('model-detail','Se está instalando una actualización de Subtexto.');
  parakeet.state='damaged';await $('model-toggle').click();await inspect('parakeet');await title('Modelo dañado');
  await act('Volver a descargar').click();await title('Descargando Parakeet…');parakeet.state='installed';await title('Descargado');
  // Removing asks first, and a refusal is explained.
  await act('Retirar modelo').click();await title('¿Retirar Parakeet?');await act('Conservar').click();await title('Descargado');assert.equal(await focused(),'model-detail-title');
  speech.refuse=[409,'Otro programa está usando los archivos.'];await act('Retirar modelo').click();await act('Retirar modelo').click();await shows('model-detail','Otro programa está usando los archivos.');
  await act('Retirar modelo').click();await act('Retirar modelo').click();await title('Disponible para descargar');await said('Modelo retirado');
  assert.equal(speech.calls.filter(call=>call==='DELETE parakeet').length,2);
  console.log('PASS: espacio, red, cancelación, daño, reintento y retirada en el mismo flujo');

  // Every size: nothing is cut nor moves sideways, and the page scrolls. 380 × 300 is 760 × 600 at 200 %.
  turbo.state='available';await $('model-toggle').click();await inspect('turbo');
  for(const [width,height] of [[1366,955],[1000,600],[760,600],[683,478],[380,300]]){
    await page.setViewportSize({width,height});
    for(const id of ['base','parakeet','turbo']){
      await inspect(id);
      const cut=await page.evaluate(()=>[...document.querySelectorAll('.inspector,.tab-panel,.transcription-settings,#model-options,.model-option,#model-detail,.model-actions')].filter(node=>node.offsetParent&&(node.scrollWidth>node.clientWidth+1||node.scrollHeight>node.clientHeight+1)).map(node=>node.className||node.id));
      assert.deepEqual(cut,[],id+' cortado a '+width+' × '+height);
      assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'desplazamiento horizontal '+width);
    }
    await act('Descargar').focus();assert(await act('Descargar').evaluate(node=>{const box=node.getBoundingClientRect();return box.top>=0&&box.bottom<=innerHeight&&box.height>=24;}),'acción visible '+width);
    await shot('tamano-'+width);
  }
  console.log('PASS: sin desbordes en ventanas pequeñas ni al 200 %');

  // Each one starts again from Proyectos, with its own project.
  await page.setViewportSize({width:1366,height:955});
  const start=async name=>{
    Object.assign(parakeet,{state:'available',inUse:false,error:null});Object.assign(turbo,{state:'available',error:null});
    const id=await upload(name);await put(await editor(id),{captions:[{id:'cue',start:0,end:1,text:'Disco'}]});
    await page.goto(origin);await enter(id);return id;
  };
  const text=()=>page.getByLabel('Texto del subtítulo 1',{exact:true});
  const cases={
    'Deshacer recupera el modelo y el idioma del borrador en conflicto, y ninguna otra edición los cambia':async()=>{
      const c=await start('Conflicto');parakeet.state='installed';
      await put(await editor(c),{model:'turbo',language:'pt'});
      await text().fill('Borrador');await $('language').selectOption('fr');await inspect('parakeet');await act('Usar en este proyecto').click();
      await $('save-status').getByRole('button',{name:'Cargar la versión del disco'}).click();
      await shows('model-value','Whisper Large v3 Turbo');assert.equal(await $('language').inputValue(),'pt');assert.equal(await text().inputValue(),'Disco');
      const state=async()=>{await saved();const {model,language,captions}=await editor(c);assert.equal(await $('language').inputValue(),language);return [model,language,captions[0].text];};
      await $('undo').click();assert.deepEqual(await state(),['parakeet','fr','Borrador']);assert.equal(await value(),'Parakeet');
      await $('redo').click();assert.deepEqual(await state(),['turbo','pt','Disco']);assert.match(await value(),/Turbo/);
      await text().fill('Otra edición');await text().blur();await choose('base');await $('language').selectOption('it');
      await $('undo').click();assert.deepEqual(await state(),['base','it','Disco']);
      // A draft that never chose a model does not undo a later choice.
      const d=await start('Sin modelo');turbo.state='installed';await put(await editor(d),{language:'pt'});await text().fill('Borrador');await text().blur();
      await $('save-status').getByRole('button',{name:'Cargar la versión del disco'}).click();await page.waitForFunction(()=>document.getElementById('language').value==='pt');
      await choose('turbo');await $('undo').click();await saved();assert.match(await value(),/Turbo$/);
      const {model,language,captions}=await editor(d);assert.deepEqual([model,language,captions[0].text],['turbo','es','Borrador']);
    },
    'el motivo de un 409 se muestra junto al modelo que otra ventana ya instaló':async()=>{
      await start('Instalado');await inspect('parakeet');await title('Disponible para descargar');
      parakeet.state='installed';speech.refuse=[409,'Este modelo ya está instalado.'];await act('Descargar').click();
      await title('Descargado');await shows('model-detail','Este modelo ya está instalado.');await said('Este modelo ya está instalado.');
      assert.equal(await $('model-detail').getAttribute('data-kind'),'');
      await act('Usar en este proyecto').waitFor();
    },
    'el motivo de un 409 se ve y se anuncia aunque la descarga de otra ventana ya vaya por otra etapa':async()=>{
      const reason='Este modelo ya se está descargando.';
      await start('Etapas');await inspect('parakeet');await title('Disponible para descargar');
      parakeet.state='extracting';speech.refuse=[409,reason];await act('Descargar').click();
      await title('Preparando la instalación…');await shows('model-detail',reason);await said(reason);
      parakeet.state='activating';await title('Instalando el modelo…');await shows('model-detail',reason);
      parakeet.state='installed';await title('Descargado');await shows('model-detail',reason);
      await option('turbo').click();await option('parakeet').click();await title('Descargado');
      assert.doesNotMatch(await $('model-detail').innerText(),/ya se está descargando/,'el motivo se olvida al cambiar de modelo');
    },
    'Rehacer devuelve tal cual un modelo desconocido o la falta de modelo':async()=>{
      for(const model of ['futuro',undefined]){
        const c=await start('Rehacer'),file=path.join(output,'projects',c,'editor.json');parakeet.state='installed';
        await put(await editor(c),{language:'pt'});
        // As a later version would leave it.
        fs.writeFileSync(file,JSON.stringify({...JSON.parse(fs.readFileSync(file)),model}));
        await inspect('parakeet');await act('Usar en este proyecto').click();
        await $('save-status').getByRole('button',{name:'Cargar la versión del disco'}).click();await shows('model-value','Whisper Base');
        await $('undo').click();await saved();assert.equal((await editor(c)).model,'parakeet');
        await $('redo').click();await saved();assert.equal((await editor(c)).model,model);assert.equal(await value(),'Whisper Base');
        await $('undo').click();await saved();assert.equal((await editor(c)).model,'parakeet');
      }
    },
    'una consulta sin respuesta caduca y se puede repetir al reabrir':async()=>{
      await start('Sin respuesta');let release;
      const hold=()=>{speech.held=new Promise(resolve=>{release=resolve;});const sent=page.waitForRequest('**/api/models');return sent;};
      const sent=hold(),before=speech.requests;await inspect('parakeet');await sent;await title('Consultando Parakeet…');
      await $('model-toggle').click();await $('model-toggle').click();await option('parakeet').click();
      await page.evaluate(()=>fetch('/api/session'));assert.equal(speech.requests,before+1,'una sola en curso');
      speech.held=null;await page.clock.runFor(5000);await title('Disponible para descargar');
      // The old answer arrives late and changes nothing.
      parakeet.state='installed';release();await page.evaluate(()=>fetch('/api/session'));await title('Disponible para descargar');
      // Without reopening, it says so and lets try again.
      await page.goto(origin);await page.locator('#continue-project').waitFor();parakeet.state='available';const again=hold();
      await $('continue-project').click();await inspect('parakeet');await again;await page.clock.runFor(5000);await title('No se pudo consultar Parakeet');
      speech.held=null;await $('model-toggle').click();await inspect('parakeet');await title('Disponible para descargar');release();
    },
    'una sola consulta a la vez, ninguna fuera del editor, y el final de la descarga se avisa al volver':async()=>{
      await start('Consultas');let release;speech.held=new Promise(resolve=>{release=resolve;});speech.most=speech.flying=0;
      const arrived=page.waitForRequest('**/api/models');
      for(let i=0;i<5;i++)await $('model-toggle').click();
      await arrived;await page.evaluate(()=>fetch('/api/session'));release();speech.held=null;
      await inspect('parakeet');await act('Descargar').click();await title('Descargando Parakeet…');assert.equal(speech.most,1,'consultas a la vez');
      await enterProjects(page);
      const pass=async()=>{for(let i=0;i<5;i++){await page.clock.runFor(1000);await page.evaluate(()=>fetch('/api/session'));}return speech.requests;};
      const settled=await pass();assert.equal(await pass(),settled,'sondeo fuera del editor');
      parakeet.state='installed';await $('continue-project').click();await said('Parakeet descargado');
      assert.equal(await value(),'Whisper Base');
      // Also when another project is opened, whose selector is closed.
      await inspect('turbo');await act('Descargar').click();await title('Descargando');await enterProjects(page);turbo.state='installed';
      await enter(b);await toast('Whisper Large v3 Turbo descargado');
    },
    'volver al mismo proyecto comprueba si su modelo sigue en el equipo':async()=>{
      await start('Retirado');parakeet.state='installed';await choose('parakeet');await enterProjects(page);
      parakeet.state='available';await $('continue-project').click();await shows('model-value','Parakeet · No disponible');
    },
  };
  for(const [name,run] of Object.entries(cases)){await run();console.log('PASS: '+name);}
  assert.deepEqual(errors,[]);
  await context.tracing.stop();
}

main().catch(async error=>{console.error(error);process.exitCode=1;await captureFailure(browser,output,error);})
  .finally(async()=>{await browser?.close();child.stdin.end();});
