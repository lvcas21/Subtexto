'use strict';
const assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path');
const {spawn}=require('node:child_process');const {chromium}=require('playwright');
const {root,serverBinary,browserOptions,captureFailure,enterEditor,enterProjects}=require('./test-runtime.cjs');
const output=path.join(root,'test-output','updates-'+Date.now());fs.mkdirSync(output,{recursive:true});
let child,browser,origin;
async function main(){
  child=spawn(serverBinary,[],{cwd:root,windowsHide:true,env:{...process.env,PORT:'0',SUBTEXTO_DATA:output,SUBTEXTO_EXIT_ON_STDIN_CLOSE:'1'},stdio:['pipe','pipe','pipe']});
  await new Promise((resolve,reject)=>{let stdout='',diagnostics='';const timer=setTimeout(()=>reject(Error('Server timeout: '+diagnostics)),15000);child.on('error',reject);child.stderr.on('data',chunk=>{diagnostics+=chunk;});child.stdout.on('data',chunk=>{stdout+=chunk;const found=stdout.match(/http:\/\/127\.0\.0\.1:\d+/);if(found){origin=found[0];clearTimeout(timer);resolve();}});});
  browser=await chromium.launch(browserOptions);
  const standalone=await browser.newPage();await standalone.goto(origin);assert(await standalone.locator('#check-updates').isDisabled());assert(await standalone.locator('#installed-version').isHidden());await standalone.close();
  const context=await browser.newContext();await context.tracing.start({screenshots:true,snapshots:true});
  await context.addInitScript(()=>{
    const currentVersion='1.4.0-alpha.1';
    const fixture=window.updateFixture={checks:0,installs:0,kind:'available',installError:false,view:{phase:'idle',currentVersion}};
    const copy=()=>structuredClone(fixture.view);
    window.__SUBTEXTO_UPDATER__={
      status:async()=>copy(),
      check:async()=>{
        fixture.checks++;
        if(fixture.kind==='error'){fixture.view={phase:'error',currentVersion,error:'Sin conexión con GitHub'};throw Error(fixture.view.error);}
        fixture.view=fixture.kind==='current'?{phase:'current',currentVersion}:{phase:'available',currentVersion,version:'1.5.0',notes:'<img src=x onerror="window.untrustedNotes=true">\nNotas de la versión'};
        return copy();
      },
      download:()=>new Promise((resolve,reject)=>{
        fixture.view={...fixture.view,phase:'downloading',downloaded:50*1024*1024,total:100*1024*1024,error:null};
        fixture.finish=()=>{fixture.view={...fixture.view,phase:'ready',downloaded:fixture.view.total};resolve(copy());};
        fixture.stop=()=>{fixture.view={...fixture.view,phase:'available',error:'Descarga cancelada'};reject(Error('Descarga cancelada'));};
      }),
      cancel:async()=>fixture.stop(),
      install:async()=>{
        fixture.installs++;fixture.locked=document.querySelector('main').inert&&document.querySelector('.topbar').inert;
        const draft=JSON.parse(localStorage.getItem('subtexto-project-v1'));
        if(draft)fixture.savedName=(await fetch('/api/projects/'+draft.id+'/editor').then(response=>response.json())).name;
        if(fixture.installError){fixture.view={...fixture.view,phase:'ready',error:'No se pudo iniciar el instalador'};throw Error(fixture.view.error);}
        fixture.view={...fixture.view,phase:'installing'};return new Promise(()=>{});
      },
    };
  });
  const page=await context.newPage();await page.goto(origin);await page.locator('[data-action="Abrir ejemplo"]').waitFor();
  const installedVersion=page.locator('#installed-version');
  await installedVersion.waitFor({state:'visible'});
  assert.equal(await installedVersion.textContent(),'Subtexto 1.4.0-alpha.1');
  await page.setViewportSize({width:760,height:700});
  assert(await installedVersion.evaluate(node=>node.scrollWidth<=node.clientWidth));
  await page.setViewportSize({width:1280,height:720});
  await page.locator('#update-banner').waitFor({state:'visible'});assert.equal(await page.evaluate(()=>updateFixture.checks),1);
  assert.equal(await installedVersion.textContent(),'Subtexto 1.4.0-alpha.1');
  await page.locator('#update-open').click();assert.equal(await page.locator('#update-notes img').count(),0);assert.equal(await page.evaluate(()=>Boolean(window.untrustedNotes)),false);
  await page.locator('#update-close').click();await page.locator('#update-dismiss').click();assert(await page.locator('#update-banner').isHidden());
  await page.locator('#check-updates').click();assert(await page.locator('#update-dialog').isVisible());assert(await page.locator('#update-banner').isVisible());
  await page.locator('#update-close').click();await page.evaluate(()=>{updateFixture.kind='current';});await page.locator('#check-updates').click();
  await page.waitForFunction(()=>document.getElementById('update-status').textContent.includes('más reciente'));assert(await page.locator('#update-banner').isHidden());
  await page.locator('#update-close').click();await page.evaluate(()=>{updateFixture.kind='error';});await page.locator('#check-updates').click();
  await page.waitForFunction(()=>document.getElementById('update-error').textContent.includes('Sin conexión'));assert.equal(await page.locator('main').evaluate(node=>node.inert),false);
  await page.locator('#update-close').click();
  assert.equal(await installedVersion.textContent(),'Subtexto 1.4.0-alpha.1');
  await page.evaluate(()=>{updateFixture.kind='available';});await page.locator('#check-updates').click();
  await page.getByRole('button',{name:'Descargar actualización',exact:true}).click();
  await page.waitForFunction(()=>document.getElementById('update-progress').value===50);
  await page.locator('#update-cancel-download').click();await page.getByRole('button',{name:'Descargar actualización',exact:true}).waitFor();
  await page.getByRole('button',{name:'Descargar actualización',exact:true}).click();await page.waitForFunction(()=>updateFixture.view.phase==='downloading');
  await page.evaluate(()=>updateFixture.finish());await page.getByRole('button',{name:'Instalar y reiniciar',exact:true}).waitFor();
  console.log('PASS: comprobación automática/manual, aviso pospuesto, errores de red, notas seguras, progreso y cancelación/reintento');
  // Without any open project the update can be installed; if it fails, Proyectos is usable again.
  assert.equal(await page.evaluate(()=>document.getElementById('save-status').dataset.projectId),undefined);
  await page.evaluate(()=>{updateFixture.installError=true;});
  page.once('dialog',dialog=>dialog.accept());await page.locator('#update-action').click();
  await page.waitForFunction(()=>document.getElementById('update-error').textContent.includes('No se pudo iniciar'));
  assert.equal(await page.evaluate(()=>updateFixture.installs),1);assert.equal(await page.evaluate(()=>updateFixture.locked),true);
  assert.equal(await page.locator('main').evaluate(node=>node.inert),false);
  await page.evaluate(()=>{updateFixture.installError=false;updateFixture.installs=0;updateFixture.view.error=null;});
  await page.locator('#update-close').click();await enterEditor(page);
  console.log('PASS: instalar desde Proyectos sin proyecto abierto y recuperar la vista si falla');
  let taskDone=false;
  await page.route('**/api/projects/demo/transcribe',route=>route.fulfill({json:{id:'background'}}));
  await page.route('**/api/jobs/background',route=>route.fulfill({json:{state:taskDone?'cancelled':'running',projectId:'demo',label:'Reconociendo',progress:40}}));
  await page.locator('#generate').click();await page.locator('#confirm-generate').click();await page.waitForFunction(()=>!document.getElementById('cancel-task').disabled);
  await enterProjects(page);
  await page.locator('#update-open').click();await page.waitForFunction(()=>document.getElementById('update-action').disabled);assert(await page.locator('#update-blocked').isVisible());
  assert.equal(await page.evaluate(()=>updateFixture.installs),0);taskDone=true;await page.waitForFunction(()=>document.getElementById('task-progress').hidden);
  await page.waitForFunction(()=>!document.getElementById('update-action').disabled);
  await page.locator('#update-close').click();await enterEditor(page);
  await page.route('**/api/projects/demo/editor',route=>route.request().method()==='PUT'?route.abort():route.continue());
  await page.locator('#project-name').fill('Cambios antes de instalar');await page.locator('#project-name').dispatchEvent('change');
  await page.waitForFunction(()=>document.getElementById('save-status').textContent.includes('No se pudo guardar'));
  await page.locator('#update-open').click();await page.locator('#update-action').click();
  await page.waitForFunction(()=>{const error=document.getElementById('update-error');return !error.hidden&&!error.textContent.includes('No se pudo iniciar');});assert.equal(await page.evaluate(()=>updateFixture.installs),0);assert.equal(await page.locator('main').evaluate(node=>node.inert),false);
  await page.unroute('**/api/projects/demo/editor');await page.locator('#update-close').click();
  await page.locator('#project-name').dispatchEvent('change');await page.waitForFunction(()=>!JSON.parse(localStorage.getItem('subtexto-project-v1')).dirty);
  await page.evaluate(()=>{updateFixture.installError=true;});await page.locator('#update-open').click();
  page.once('dialog',dialog=>dialog.accept());await page.locator('#update-action').click();
  await page.waitForFunction(()=>updateFixture.installs===1&&!document.querySelector('main').inert);
  await page.waitForFunction(()=>document.getElementById('update-error').textContent.includes('No se pudo iniciar'));
  assert.equal(await page.evaluate(()=>updateFixture.savedName),'Cambios antes de instalar');assert.equal(await page.locator('main').evaluate(node=>node.inert),false);
  await page.evaluate(()=>{updateFixture.installError=false;});page.once('dialog',dialog=>dialog.accept());await page.locator('#update-action').click();
  await page.waitForFunction(()=>document.querySelector('main').inert);assert(await page.locator('#update-close').isDisabled());
  await page.keyboard.press('Escape');assert(await page.locator('#update-dialog').isVisible());
  assert.equal(await page.evaluate(()=>updateFixture.installs),2);assert.equal(await page.evaluate(()=>updateFixture.savedName),'Cambios antes de instalar');
  await page.screenshot({path:path.join(output,'installing.png'),fullPage:true});
  console.log('PASS: tareas activas y guardado fallido bloquean la instalación; confirmación, guardado real, recuperación del fallo e instalación sin edición simultánea');
  console.log('Resultados: '+output);
}
main().catch(async error=>{await captureFailure(browser,output,error);console.error(error.stack);process.exitCode=1;}).finally(async()=>{
  if(browser)await browser.close();if(child&&child.exitCode===null){child.stdin.end();const timer=setTimeout(()=>child.kill(),5000);timer.unref();child.once('exit',()=>clearTimeout(timer));}
});
