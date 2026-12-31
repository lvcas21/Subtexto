const megabytes=value=>(value/1024/1024).toFixed(1)+' MB';
const errorText=error=>error?.message || String(error);

export function setupUpdates({bridge=window.__SUBTEXTO_UPDATER__,canInstall,flush,lockEditor}) {
  const $=id=>document.getElementById(id);
  const dialog=$('update-dialog');
  const installedVersion=$('installed-version');
  let view={phase:'idle'},dismissed=null,request=false,lastCheck=0,localError='',installing=false;
  if(!bridge){$('check-updates').title='Disponible en la aplicación de escritorio para Windows.';return;}
  function render(){
    const busy=request || ['checking','downloading','installing'].includes(view.phase);
    const available=Boolean(view.version)&&['available','downloading','ready','installing'].includes(view.phase);
    $('check-updates').disabled=busy;
    $('update-current').textContent=view.currentVersion?'Versión instalada: '+view.currentVersion:'';
    installedVersion.textContent=view.currentVersion?'Subtexto '+view.currentVersion:'';
    installedVersion.hidden=!view.currentVersion;
    $('update-banner').hidden=!available || dismissed===view.version;
    $('update-banner-text').textContent=view.phase==='downloading'?'Descargando Subtexto '+view.version+'…':view.phase==='ready'?'Subtexto '+view.version+' está listo para instalar.':'Hay una nueva versión: Subtexto '+view.version;
    const labels={idle:'Revisa si hay una nueva versión de Subtexto.',checking:'Buscando actualizaciones en GitHub Releases…',current:'Estás usando la versión más reciente disponible.',available:'Está disponible Subtexto '+view.version+'.',downloading:'Descargando '+megabytes(view.downloaded||0)+(view.total?' de '+megabytes(view.total):'')+'…',ready:'Descarga verificada. Puedes instalarla cuando estés listo.',installing:'Instalando. Subtexto se reiniciará al terminar.',error:'No se pudo revisar si hay actualizaciones. Puedes intentarlo de nuevo.'};
    $('update-status').textContent=labels[view.phase]||labels.idle;
    const error=localError || view.error;
    $('update-error').hidden=!error;$('update-error').textContent=error || '';
    $('update-notes').hidden=!view.notes;$('update-notes').textContent=view.notes || '';
    const progress=$('update-progress');progress.hidden=!['downloading','installing'].includes(view.phase);
    if(view.phase==='downloading'&&view.total)progress.value=Math.min(100,100*(view.downloaded||0)/view.total);else progress.removeAttribute('value');
    $('update-cancel-download').hidden=view.phase!=='downloading';
    $('update-close').disabled=installing;
    const allowed=canInstall();
    $('update-blocked').hidden=view.phase!=='ready'||allowed.allowed;
    $('update-blocked').textContent=allowed.message || '';
    $('update-action').textContent=view.phase==='ready'?'Instalar y reiniciar':view.phase==='available'?'Descargar actualización':'Revisar de nuevo';
    $('update-action').disabled=busy || (view.phase==='ready'&&!allowed.allowed);
  }
  async function sync(){
    try{view=await bridge.status();if(installing)view={...view,phase:'installing'};render();}catch(error){localError=errorText(error);render();}
  }
  async function check(manual=false){
    if(request || ['checking','downloading','installing'].includes(view.phase))return;
    if(manual){dismissed=null;if(!dialog.open)dialog.showModal();}
    request=true;localError='';view={...view,phase:'checking',error:null};render();lastCheck=Date.now();
    try{view=await bridge.check();}catch(error){localError=errorText(error);await sync();}
    finally{request=false;render();}
  }
  async function download(){
    request=true;localError='';view={...view,phase:'downloading',downloaded:0,total:null,error:null};render();
    try{view=await bridge.download();}catch(error){localError=errorText(error);await sync();}
    finally{request=false;render();}
  }
  async function install(){
    localError='';
    try{
      let allowed=canInstall();if(!allowed.allowed)throw Error(allowed.message);
      await flush();
      allowed=canInstall();if(!allowed.allowed)throw Error(allowed.message);
      if(!window.confirm('¿Instalar Subtexto '+view.version+' y reiniciar? Los cambios ya están guardados.'))return;
      lockEditor(true);installing=true;request=true;view={...view,phase:'installing',error:null};render();
      await bridge.install();
    }catch(error){installing=false;lockEditor(false);request=false;localError=errorText(error);await sync();render();}
  }
  $('check-updates').addEventListener('click',()=>check(true));
  $('update-open').addEventListener('click',()=>{if(!dialog.open)dialog.showModal();});
  $('update-dismiss').addEventListener('click',()=>{dismissed=view.version;render();});
  $('update-close').addEventListener('click',()=>dialog.close());
  dialog.addEventListener('cancel',event=>{if(installing)event.preventDefault();});
  $('update-cancel-download').addEventListener('click',async()=>{try{await bridge.cancel();}catch(error){localError=errorText(error);render();}});
  $('update-action').addEventListener('click',()=>{if(view.phase==='ready')install();else if(view.phase==='available')download();else check(true);});
  const poll=setInterval(()=>{if(request||['checking','downloading','installing','ready'].includes(view.phase))sync();},500);
  const periodic=setInterval(()=>{if(document.visibilityState==='visible'&&Date.now()-lastCheck>4*60*60*1000)check();},60*1000);
  const startup=setTimeout(()=>check(),1500);
  window.addEventListener('pagehide',()=>{clearInterval(poll);clearInterval(periodic);clearTimeout(startup);},{once:true});
  sync();
}
