'use strict';
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { spawn, execFileSync } = require('node:child_process');
const root = path.resolve(__dirname, '..');
const { chromium } = require('playwright');
const { serverBinary, browserOptions, mediaBinary, captureFailure } = require('./test-runtime.cjs');
const output = path.join(root,'test-output','silence-'+Date.now());
fs.mkdirSync(output,{recursive:true});
const ffmpeg=mediaBinary('ffmpeg');
const ffprobe=mediaBinary('ffprobe');
const external=process.env.SUBTEXTO_TEST_ORIGIN;
if(external && (new URL(external).protocol!=='http:' || new URL(external).hostname!=='127.0.0.1'))throw new Error('Las pruebas solo admiten un servidor local.');
const child=external?null:spawn(serverBinary,[],{cwd:root,windowsHide:true,env:{...process.env,PORT:'0',SUBTEXTO_DATA:output,SUBTEXTO_EXIT_ON_STDIN_CLOSE:'1'},stdio:['pipe','pipe','pipe']});
let origin=external?new URL(external).origin:null,browser,diagnostics='';
child?.stderr.on('data',chunk=>{diagnostics+=chunk;});
const ready=external?Promise.resolve():new Promise((resolve,reject)=>{
  const timer=setTimeout(()=>reject(new Error('El servidor no inició: '+diagnostics)),15000);
  child.on('error',reject);child.on('exit',code=>{if(!origin){clearTimeout(timer);reject(new Error('Servidor: '+code));}});
  child.stdout.on('data',chunk=>{const found=chunk.toString().match(/http:\/\/127\.0\.0\.1:\d+/);if(found){origin=found[0];clearTimeout(timer);resolve();}});
});
const captions=[{id:'test-speech',start:0.8,end:4.7,text:'Primero segundo',words:[{start:1.1,end:1.7,text:'Primero'},{start:3.6,end:4.3,text:'segundo'}]}];
async function response(url,body,method='POST'){
  const result=await fetch(origin+url,body===undefined?{}:{method,headers:{'Content-Type':'application/json'},body:JSON.stringify(body)});
  const data=await result.json();return {status:result.status,data};
}
async function json(url,body,method){const r=await response(url,body,method);assert(r.status<300,JSON.stringify(r));return r.data;}
async function wait(id){
  const deadline=Date.now()+90000;
  while(Date.now()<deadline){const job=await json('/api/jobs/'+id);if(job.state!=='running')return job;await new Promise(resolve=>setTimeout(resolve,100));}
  throw new Error('Trabajo demorado: '+id);
}
async function completed(url,body){const task=await json(url,body);const job=await wait(task.id);assert.equal(job.state,'done',job.error);return {id:task.id,result:job.result};}
async function upload(file){const r=await fetch(origin+'/api/projects?name='+encodeURIComponent(path.basename(file)),{method:'POST',headers:{'Content-Type':'application/octet-stream'},body:fs.readFileSync(file)});assert(r.ok,await r.clone().text());return r.json();}
function fixture(name,seconds,expression,options={}){
  const file=path.join(output,name+'.mp4');
  const args=['-v','error','-nostdin','-y','-f','lavfi','-i',`color=c=black:s=${options.size||'480x270'}:r=${options.fps||30}:d=${seconds}`];
  if(options.audioDelay)args.push('-itsoffset',String(options.audioDelay));
  if(expression!==null)args.push('-f','lavfi','-i',`aevalsrc=exprs='${expression}':s=48000:d=${seconds}`);
  args.push('-c:v','libx264','-preset','ultrafast','-pix_fmt',options.pixelFormat||'yuv420p');
  if(expression!==null)args.push('-c:a','aac','-b:a','128k');else args.push('-an');
  args.push(file);execFileSync(ffmpeg,args,{windowsHide:true});return file;
}
function analyze(project,settings={padding:0.1}){return completed(`/api/projects/${project.id}/silences/analyze`,{settings});}
function cut(project,analysisId,entries=captions){return completed(`/api/projects/${project.id}/silences/cut`,{analysisId,captions:entries,name:'Prueba de cortes'});}
async function main(){
  await ready;
  // Broadband test noise is deliberately non-speech and non-musical; it makes
  // the known audible/silent boundaries deterministic for signal-level tests.
  const normal=await upload(fixture('pauses',5.5,'if(between(t,1,2)+between(t,3.5,4.5),0.15*(random(0)*2-1),0)'));
  const analysis=await analyze(normal);const plan=analysis.result;
  fs.writeFileSync(path.join(output,'plan.json'),JSON.stringify(plan,null,2));
  assert.equal(plan.removed.length,3,JSON.stringify(plan));assert.equal(plan.kept.length,2);
  assert(Math.abs(plan.duration-2.4)<0.15,JSON.stringify(plan));
  assert.equal((await response(`/api/projects/${normal.id}/silences/analyze`,{settings:{thresholdDb:-500}})).status,422);
  const result=(await cut(normal,analysis.id)).result;
  assert(result.id!==normal.id);assert.equal(result.original.id,normal.id);
  assert(Math.abs(result.duration-plan.duration)<0.08,JSON.stringify({duration:result.duration,plan:plan.duration}));
  assert.equal(result.captions.length,2);assert.deepEqual(result.captions.map(c=>c.text),['Primero','segundo']);
  for(const cue of result.captions){assert(cue.start>=0&&cue.end<=result.duration+1e-6);assert(cue.words?.length===1);assert(cue.words[0].start>=cue.start-1e-6&&cue.words[0].end<=cue.end+1e-6);}
  const original=await json('/api/projects/'+normal.id);assert.equal(original.duration,normal.duration);
  const video=await fetch(origin+`/api/projects/${result.id}/video`);const cropped=path.join(output,'cropped.mp4');fs.writeFileSync(cropped,Buffer.from(await video.arrayBuffer()));
  const probe=JSON.parse(execFileSync(ffprobe,['-v','error','-show_streams','-of','json',cropped],{windowsHide:true,encoding:'utf8'}));
  const vd=Number(probe.streams.find(s=>s.codec_type==='video').duration),ad=Number(probe.streams.find(s=>s.codec_type==='audio').duration);
  assert(Math.abs(vd-ad)<0.06,JSON.stringify({vd,ad}));
  console.log('PASS: detección, corte real, sincronización audiovisual y subtítulos por palabra');
  const manual=(await cut(normal,analysis.id,[{start:0.8,end:4.7,text:'Texto editado completo'}])).result;
  assert.equal(manual.captions.length,1);assert.equal(manual.captions[0].text,'Texto editado completo');assert(!manual.captions[0].words);
  const quiet=await upload(fixture('quiet',3,'0'));const quietPlan=await analyze(quiet);
  assert.equal(quietPlan.result.kept.length,0);assert.equal((await response(`/api/projects/${quiet.id}/silences/cut`,{analysisId:quietPlan.id,captions:[]})).status,400);
  const noAudio=await upload(fixture('no-audio',2,null));assert.equal((await response(`/api/projects/${noAudio.id}/silences/analyze`,{})).status,400);
  const loud=await upload(fixture('no-pauses',2,'0.15*(random(0)*2-1)'));const loudPlan=await analyze(loud);assert.equal(loudPlan.result.removed.length,0);
  assert.equal((await response(`/api/projects/${loud.id}/silences/cut`,{analysisId:analysis.id,captions:[]})).status,409);
  console.log('PASS: original intacto, texto manual, audio totalmente silencioso, sin audio y análisis de otro video');
  const stress=await upload(fixture('many-pauses',25.6,'if(lt(mod(t,0.8),0.3),0.15*(random(0)*2-1),0)'));
  const stressPlan=await analyze(stress,{minimumSilence:0.25,padding:0.05});assert(stressPlan.result.kept.length>=30);
  const stressResult=(await cut(stress,stressPlan.id,[])).result;
  assert(Math.abs(stressResult.duration-stressPlan.result.duration)<0.08,JSON.stringify({actual:stressResult.duration,expected:stressPlan.result.duration}));
  const cancelled=await json(`/api/projects/${stress.id}/silences/cut`,{analysisId:stressPlan.id,captions:[],name:'Cancelar'});
  await json('/api/jobs/'+cancelled.id,{},'DELETE');const stopped=await wait(cancelled.id);assert.equal(stopped.state,'cancelled',JSON.stringify(stopped));
  assert.equal((await json('/api/projects/'+stress.id)).duration,stress.duration);
  console.log('PASS: más de 30 cortes sin deriva acumulada y cancelación sin modificar el original');
  const legacy=await upload(fixture('legacy-60fps',3.5,'if(between(t,0.5,1)+between(t,2,2.5),0.15*(random(0)*2-1),0)',{fps:60}));
  if(!external){const manifest=path.join(output,'projects',legacy.id,'project.json');const savedLegacy=JSON.parse(fs.readFileSync(manifest,'utf8'));delete savedLegacy.frameRate;fs.writeFileSync(manifest,JSON.stringify(savedLegacy));}
  const legacyPlan=await analyze(legacy);assert.equal(legacyPlan.result.frameRate,60);
  assert.equal((await cut(legacy,legacyPlan.id,[])).result.frameRate,60);
  const delayed=await upload(fixture('delayed-audio',3.5,'if(between(t,0.5,1)+between(t,2,2.5),0.15*(random(0)*2-1),0)',{audioDelay:0.4}));
  const delayedPlan=await analyze(delayed);assert(delayedPlan.result.kept[0].start>0.7,JSON.stringify(delayedPlan.result));await cut(delayed,delayedPlan.id,[]);
  console.log('PASS: proyectos antiguos a 60 fps y audio con inicio desplazado');
  browser=await chromium.launch(browserOptions);
  const page=await browser.newPage({viewport:{width:1280,height:1000}});const errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.context().tracing.start({screenshots:true,snapshots:true});
  await page.goto(origin);await page.waitForFunction(()=>Boolean(document.getElementById('save-status').dataset.projectId));await page.locator('#caption-overlay').waitFor({state:'visible'});
  await page.evaluate(data=>localStorage.setItem('subtexto-project-v1',JSON.stringify(data)),{id:normal.id,name:'Prueba',captions,current:1.2,style:{font:'georgia',mode:'karaoke',x:45,y:70},language:'es'});
  await page.reload();await page.waitForFunction(()=>Boolean(document.getElementById('save-status').dataset.projectId));await page.locator('#silence-button').click();await page.locator('#silence-padding').fill('0.1');await page.locator('#silence-padding').dispatchEvent('change');
  await page.locator('#silence-analyze').click();await page.waitForFunction(()=>!document.getElementById('silence-apply').disabled);
  assert((await page.locator('#silence-summary').innerText()).includes('3 pausas'));
  await page.waitForFunction(()=>document.getElementById('silence-preview').readyState>=1);
  await page.evaluate(()=>{document.getElementById('silence-preview').currentTime=0.2;});await page.waitForFunction(()=>document.getElementById('silence-preview').currentTime>0.8);
  await page.locator('#silence-preview-skip').uncheck();await page.evaluate(()=>{document.getElementById('silence-preview').currentTime=0.2;});await page.waitForTimeout(100);
  assert(Math.abs(await page.locator('#silence-preview').evaluate(v=>v.currentTime)-0.2)<0.01);
  await page.locator('#silence-threshold').fill('-36');await page.locator('#silence-threshold').dispatchEvent('change');assert(await page.locator('#silence-apply').isDisabled());
  await page.locator('#silence-analyze').click();await page.waitForFunction(()=>!document.getElementById('silence-apply').disabled);
  await page.waitForFunction(()=>document.getElementById('silence-preview').readyState>=2);
  await page.screenshot({path:path.join(output,'analysis.png'),fullPage:true});
  await page.locator('#silence-apply').click();await page.locator('#silence-dialog').waitFor({state:'hidden'});await page.locator('#cut-summary').waitFor({state:'visible'});
  const saved=()=>page.evaluate(()=>JSON.parse(localStorage.getItem('subtexto-project-v1')));
  const savedCut=await saved();assert.notEqual(savedCut.id,normal.id);assert.equal(savedCut.captions.length,2);assert.equal(savedCut.style.font,'georgia');assert.equal(savedCut.style.x,45);
  await page.waitForFunction(()=>!JSON.parse(localStorage.getItem('subtexto-project-v1')).dirty);
  const library=await json('/api/projects');
  assert.equal(library.filter(p=>p.projectId===normal.id).length,1);
  assert.equal(library.find(p=>p.projectId===normal.id).mediaId,savedCut.id);
  await page.reload();await page.waitForFunction(()=>Boolean(document.getElementById('save-status').dataset.projectId));await page.locator('#cut-summary').waitFor({state:'visible'});await page.screenshot({path:path.join(output,'cropped-editor.png'),fullPage:true});
  await page.locator('#restore-cut').click();await page.locator('#cut-summary').waitFor({state:'hidden'});
  const restored=await saved();assert.equal(restored.id,normal.id);assert.equal(restored.captions[0].text,captions[0].text);assert.equal(restored.captions[0].words[1].start,3.6);
  await page.waitForFunction(()=>!JSON.parse(localStorage.getItem('subtexto-project-v1')).dirty);
  assert.equal((await json('/api/projects/'+normal.id+'/editor')).mediaId,normal.id);
  await page.evaluate(id=>localStorage.setItem('subtexto-project-v1',JSON.stringify({id,captions:[],current:0})),noAudio.id);await page.reload();await page.waitForFunction(()=>Boolean(document.getElementById('save-status').dataset.projectId));
  await page.waitForFunction(()=>document.getElementById('film-name').textContent==='no-audio.mp4');assert(await page.locator('#silence-button').isDisabled());
  await page.evaluate(id=>localStorage.setItem('subtexto-project-v1',JSON.stringify({id,captions:[],current:0})),quiet.id);await page.reload();await page.waitForFunction(()=>Boolean(document.getElementById('save-status').dataset.projectId));await page.locator('#silence-button').click();await page.locator('#silence-analyze').click();
  await page.waitForFunction(()=>document.getElementById('silence-summary').textContent.includes('Todo el audio'));assert(await page.locator('#silence-apply').isDisabled());
  assert.deepEqual(errors,[]);
  console.log('PASS: interfaz, vista previa con/sin saltos, cambios de ajustes, aplicación, guardado y restauración');
  console.log('Resultados: '+output);
}
main().catch(async error=>{await captureFailure(browser,output,error);console.error(error.stack);process.exitCode=1;}).finally(async()=>{
  if(browser)await browser.close();if(child){child.stdin.end();const timer=setTimeout(()=>child.kill(),5000);timer.unref();child.once('exit',()=>clearTimeout(timer));}
});
