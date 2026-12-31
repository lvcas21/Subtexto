'use strict';
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { spawn, execFileSync } = require('node:child_process');
const {createHash} = require('node:crypto');
const fontCatalog = require('../ui/assets/fonts/catalog.json');
const root = path.resolve(__dirname, '..');
const { chromium } = require('playwright');
const { serverBinary, browserOptions, mediaBinary, captureFailure } = require('./test-runtime.cjs');
const output = path.join(root, 'test-output', 'editor-' + Date.now());
fs.mkdirSync(output, { recursive: true });
const ffmpeg = mediaBinary('ffmpeg');
const child = spawn(serverBinary, [], { cwd:root, windowsHide:true, env:{...process.env,PORT:'0',SUBTEXTO_DATA:output,SUBTEXTO_EXIT_ON_STDIN_CLOSE:'1'},stdio:['pipe','pipe','pipe'] });
let origin, browser;
let diagnostics=''; child.stderr.on('data',chunk=>{diagnostics+=chunk;});
const ready = new Promise((resolve,reject)=>{
  const timer=setTimeout(()=>reject(new Error('El servidor no inició. '+diagnostics)),15000);
  child.on('error',reject); child.on('exit',code=>{if(!origin){clearTimeout(timer);reject(new Error('Servidor: '+code));}});
  child.stdout.on('data',chunk=>{const found=chunk.toString().match(/http:\/\/127\.0\.0\.1:\d+/);if(found){origin=found[0];clearTimeout(timer);resolve();}});
});
const sample = [{ id:'test-phrase', start:0, end:3, text:'Hola mundo', words:[{start:0.2,end:0.8,text:'Hola'},{start:1.2,end:2,text:'mundo'}] }];
const errors=[];
async function json(url,init) { const response=await fetch(origin+url,init);const value=await response.json();assert(response.ok,JSON.stringify(value));return value; }
async function exportVideo(project,mode,captions=sample,font='georgia',style={}) {
  const task=await json('/api/projects/'+project.id+'/export',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({captions,style:{mode,font,x:25,y:35,highlight:'#ffff00',...style},name:mode})});
  const deadline=Date.now()+30000;
  while(Date.now()<deadline){
    const job=await json('/api/jobs/'+task.id);
    if(job.state==='failed')throw new Error(job.error);
    if(job.state==='done'){
      const response=await fetch(origin+'/api/jobs/'+task.id+'/download');assert(response.ok);
      const file=path.join(output,mode+'.mp4');fs.writeFileSync(file,Buffer.from(await response.arrayBuffer()));return file;
    }
    await new Promise(resolve=>setTimeout(resolve,100));
  }
  throw new Error('Exportación demorada: '+mode);
}
function frame(file,time,width=640,height=360) {
  const pixels=execFileSync(ffmpeg,['-v','error','-ss',String(time),'-i',file,'-frames:v','1','-f','rawvideo','-pix_fmt','rgb24','pipe:1'],{windowsHide:true,maxBuffer:1024*1024});
  let count=0,yellow=0,left=width,right=0,top=height,bottom=0,highlightX=0;
  for(let i=0;i<pixels.length;i+=3){
    const r=pixels[i],g=pixels[i+1],b=pixels[i+2],x=(i/3)%width,y=Math.floor(i/3/width);
    if(r>180&&g>180){count++;left=Math.min(left,x);right=Math.max(right,x);top=Math.min(top,y);bottom=Math.max(bottom,y);}
    if(r>180&&g>180&&b<100){yellow++;highlightX+=x;}
  }
  return { count,yellow,left,right,top,bottom,centerX:(left+right)/2,centerY:(top+bottom)/2,highlightX:yellow?highlightX/yellow:0 };
}
// The exported text must have the size, position and line spacing of the preview.
async function matchesPreview(page,font,project,style,width,height) {
  const size=height*style.size/100,name=font.family+' '+width+'x'+height+' ';
  const expected=await page.evaluate(async({font,size})=>{
    const context=document.createElement('canvas').getContext('2d');context.font=font.weight+' '+size+'px "'+font.family+'"';
    await document.fonts.load(context.font);
    const box=context.measureText('Hola mundo');
    return {width:box.actualBoundingBoxLeft+box.actualBoundingBoxRight,height:box.actualBoundingBoxAscent+box.actualBoundingBoxDescent,offset:(box.fontBoundingBoxAscent-box.fontBoundingBoxDescent-box.actualBoundingBoxAscent+box.actualBoundingBoxDescent)/2};
  },{font,size});
  for(const lines of [1,3]){
    const text=Array(lines).fill('Hola mundo').join('\n');
    const actual=frame(await exportVideo(project,'phrase',[{id:'lines',start:0,end:3,text}],font.id,style),0.4,width,height);
    const detail=lines+' '+JSON.stringify({actual,expected});
    assert(Math.abs(actual.right-actual.left-expected.width)<4+expected.width*.03,name+'width '+detail);
    assert(Math.abs(actual.bottom-actual.top-expected.height-(lines-1)*size*1.1)<4,name+'line spacing '+detail);
    assert(Math.abs(actual.centerY-height*style.y/100-expected.offset)<3,name+'position '+detail);
  }
}
async function main(){
  await ready;
  browser=await chromium.launch(browserOptions);
  const page=await browser.newPage({viewport:{width:1440,height:1000}});
  await page.context().tracing.start({screenshots:true,snapshots:true});
  page.on('pageerror',error=>errors.push(error.message));
  await page.goto(origin);await page.waitForFunction(()=>Boolean(document.getElementById('save-status').dataset.projectId)); await page.locator('#caption-overlay').waitFor({state:'visible'});
  await page.evaluate(captions=>localStorage.setItem('subtexto-project-v1',JSON.stringify({id:'demo',name:'Prueba',captions,current:0.4,style:{mode:'karaoke',font:'georgia',x:50,y:60},language:'es'})),sample);
  await page.reload();await page.waitForFunction(()=>Boolean(document.getElementById('save-status').dataset.projectId)); await page.locator('.caption-word.active').waitFor();
  await page.locator('#style-tab').click();
  assert.equal(await page.locator('.caption-word.active').innerText(),'Hola');
  assert.equal(await page.locator('#caption-font').inputValue(),'georgia');
  assert.equal(await page.locator('#caption-font option').count(),22);
  assert(await page.locator('#word-timing-hint').isHidden());
  const stored=()=>page.evaluate(()=>JSON.parse(localStorage.getItem('subtexto-project-v1')));
  const before=(await stored()).style;
  const box=await page.locator('#caption-overlay').boundingBox();
  await page.mouse.move(box.x+box.width/2,box.y+box.height/2);await page.mouse.down();await page.mouse.move(box.x+box.width/2+70,box.y+box.height/2-50,{steps:8});await page.mouse.up();
  const moved=(await stored()).style;assert(moved.x>before.x+5);assert(moved.y<before.y-5);
  await page.locator('#style-tab').focus();await page.keyboard.press('Control+z');
  assert.equal((await stored()).style.x,before.x);await page.keyboard.press('Control+Shift+z');assert.equal((await stored()).style.x,moved.x);
  await page.reload();await page.waitForFunction(()=>Boolean(document.getElementById('save-status').dataset.projectId));await page.locator('#caption-overlay').waitFor({state:'visible'});assert.equal((await stored()).style.x,moved.x);
  const cancelledBefore=(await stored()).style;
  const cancelledBox=await page.locator('#caption-overlay').boundingBox();
  await page.mouse.move(cancelledBox.x+cancelledBox.width/2,cancelledBox.y+cancelledBox.height/2);await page.mouse.down();await page.mouse.move(cancelledBox.x+cancelledBox.width/2+25,cancelledBox.y+cancelledBox.height/2);
  await page.locator('#caption-overlay').dispatchEvent('pointercancel',{pointerId:1});await page.mouse.up();
  assert.equal((await stored()).style.x,cancelledBefore.x);
  await page.locator('#caption-overlay').focus();await page.keyboard.press('ArrowRight');assert.equal((await stored()).style.x,cancelledBefore.x+0.5);
  await page.keyboard.press('Control+z');assert.equal((await stored()).style.x,cancelledBefore.x);
  console.log('PASS: arrastre libre, deshacer, rehacer y persistencia');
  await page.locator('#style-tab').click();
  await page.locator('#caption-highlight').fill('#00ff00');await page.locator('#caption-highlight').dispatchEvent('change');
  assert.equal(await page.locator('.caption-word.active').evaluate(node=>getComputedStyle(node).color),'rgb(0, 255, 0)');
  await page.evaluate(()=>{document.getElementById('video').currentTime=1;});await page.waitForTimeout(200);
  assert.equal(await page.locator('.caption-word.active').count(),0);assert.equal(await page.locator('#caption-overlay').innerText(),'Hola mundo');
  await page.locator('#caption-mode').selectOption('word');assert(await page.locator('#caption-overlay').isHidden());
  await page.evaluate(()=>{document.getElementById('video').currentTime=1.5;});await page.locator('#caption-overlay').waitFor({state:'visible'});
  assert.equal(await page.locator('#caption-overlay').innerText(),'mundo');
  await page.locator('#caption-mode').selectOption('phrase');assert.equal(await page.locator('#caption-overlay').innerText(),'Hola mundo');
  console.log('PASS: modos frase, palabra, resaltado y pausas reales');
  await page.locator('#caption-font').selectOption('impact');assert((await page.locator('#caption-overlay').evaluate(node=>getComputedStyle(node).fontFamily)).includes('Impact'));
  await page.locator('#transcript-tab').click();
  await page.getByLabel('Fin del subtítulo 1',{exact:true}).fill('00:04.00');await page.getByLabel('Fin del subtítulo 1',{exact:true}).dispatchEvent('change');
  const changed=(await stored()).captions[0];assert(Math.abs(changed.words[0].end-0.8)<1e-6);
  // Both edges trim the visible window while retaining original voice timing.
  let bounds=await page.locator('.timeline-clip [data-edge=start]').boundingBox();
  const laneWidth=await page.locator('#timeline-inner').evaluate(node=>node.clientWidth);
  const videoDuration=await page.locator('#video').evaluate(node=>node.duration);
  const dx=laneWidth/videoDuration;
  await page.mouse.move(bounds.x+bounds.width/2,bounds.y+bounds.height/2);await page.mouse.down();await page.mouse.move(bounds.x+bounds.width/2+dx,bounds.y+bounds.height/2,{steps:6});await page.mouse.up();
  const trimmed=(await stored()).captions[0];assert(trimmed.start>0.9&&trimmed.start<1.1);assert.equal(trimmed.end,changed.end);assert.deepEqual(trimmed.words,changed.words);
  await page.locator('#undo').click();assert.equal((await stored()).captions[0].start,changed.start);
  await page.locator('#redo').click();assert.equal((await stored()).captions[0].start,trimmed.start);
  await page.locator('#undo').click();
  await page.locator('#zoom').fill('3');await page.locator('#zoom').dispatchEvent('input');
  await page.locator('#timeline-scroll').evaluate(node=>{node.scrollLeft=200;});
  const endHandle=page.locator('.timeline-clip [data-edge=end]');await endHandle.scrollIntoViewIfNeeded();
  bounds=await endHandle.boundingBox();
  const zoomedWidth=await page.locator('#timeline-inner').evaluate(node=>node.clientWidth);
  await page.mouse.move(bounds.x+bounds.width/2,bounds.y+bounds.height/2);await page.mouse.down();await page.mouse.move(bounds.x+bounds.width/2-zoomedWidth/videoDuration,bounds.y+bounds.height/2,{steps:6});await page.mouse.up();
  const rightTrim=(await stored()).captions[0];assert(Math.abs(rightTrim.end-3)<.1);assert.equal(rightTrim.start,0);assert.deepEqual(rightTrim.words,changed.words);
  await page.locator('#undo').click();
  const startHandle=page.locator('.timeline-clip [data-edge=start]');await startHandle.scrollIntoViewIfNeeded();bounds=await startHandle.boundingBox();
  await page.mouse.move(bounds.x+bounds.width/2,bounds.y+bounds.height/2);await page.mouse.down();await page.mouse.move(bounds.x+bounds.width/2+50,bounds.y+bounds.height/2);
  await page.locator('.timeline-clip').dispatchEvent('pointercancel',{pointerId:1});await page.mouse.up();
  assert.deepEqual((await stored()).captions[0],changed);
  await page.locator('.timeline-clip [data-edge=start]').focus();await page.keyboard.press('ArrowRight');
  assert((await stored()).captions[0].start>0);assert.deepEqual((await stored()).captions[0].words,changed.words);
  await page.locator('#undo').click();await page.locator('#fit-timeline').click();
  await page.reload();await page.waitForFunction(()=>Boolean(document.getElementById('save-status').dataset.projectId));
  assert.deepEqual((await stored()).captions[0],changed);
  console.log('PASS: bordes izquierdo/derecho, zoom con scroll, teclado, cancelación y una entrada de deshacer por gesto');
  const clip=await page.locator('.timeline-clip').boundingBox();
  await page.mouse.move(clip.x+clip.width/2,clip.y+clip.height/2);await page.mouse.down();await page.mouse.move(clip.x+clip.width/2+30,clip.y+clip.height/2,{steps:5});await page.mouse.up();
  const shifted=(await stored()).captions[0];assert(shifted.start>changed.start);assert(Math.abs((shifted.words[0].start-changed.words[0].start)-(shifted.start-changed.start))<1e-6);
  const field=page.getByLabel('Texto del subtítulo 1',{exact:true});await field.fill('Hola de nuevo');await page.locator('#style-tab').click();
  assert.equal((await stored()).captions[0].words,undefined);
  await page.locator('#caption-mode').selectOption('karaoke');assert(await page.locator('#word-timing-hint').isVisible());
  await page.locator('#style-tab').focus();await page.keyboard.press('Control+z');await page.keyboard.press('Control+z');
  assert.equal((await stored()).captions[0].text,'Hola mundo');assert.equal((await stored()).captions[0].words.length,2);
  await page.locator('#caption-mode').selectOption('word');
  await page.locator('#export-button').click();await page.locator('input[name="format"][value="srt"]').check();
  const downloaded=page.waitForEvent('download');await page.locator('#export-confirm').click();
  const srt=await downloaded;await srt.saveAs(path.join(output,'words.srt'));
  const srtText=fs.readFileSync(path.join(output,'words.srt'),'utf8');assert.equal(srtText.match(/-->/g).length,2);assert(!srtText.includes('Hola mundo'));
  await page.locator('#caption-mode').selectOption('karaoke');
  await page.locator('#fullscreen').click();await page.waitForFunction(()=>Boolean(document.fullscreenElement));
  assert.equal((await stored()).style.x,moved.x);await page.evaluate(()=>document.exitFullscreen());
  await page.setViewportSize({width:900,height:900});await page.locator('#caption-overlay').waitFor({state:'visible'});
  await page.screenshot({path:path.join(output,'editor.png'),fullPage:true});assert.deepEqual(errors,[]);
  console.log('PASS: fuentes, tiempos al mover frases, edición, SRT por palabra y pantalla completa');
  execFileSync(ffmpeg,['-v','error','-nostdin','-y','-f','lavfi','-i','color=c=black:s=640x360:r=30:d=3','-an','-c:v','libx264','-pix_fmt','yuv420p',path.join(output,'black.mp4')],{windowsHide:true});
  const project=await json('/api/projects?name=prueba.mp4',{method:'POST',headers:{'Content-Type':'application/octet-stream'},body:fs.readFileSync(path.join(output,'black.mp4'))});
  const phrase=await exportVideo(project,'phrase');const word=await exportVideo(project,'word');const karaoke=await exportVideo(project,'karaoke');
  const full=frame(phrase,0.4);assert(full.count>100);assert(Math.abs(full.centerX-160)<10);assert(Math.abs(full.centerY-126)<12);
  assert.equal(frame(word,1).count,0);assert(frame(word,0.4).right-frame(word,0.4).left<full.right-full.left);
  const first=frame(karaoke,0.4),gap=frame(karaoke,1),second=frame(karaoke,1.5);
  assert(first.yellow>30,JSON.stringify(first));assert(second.yellow>30,JSON.stringify(second));assert(gap.yellow<5,JSON.stringify(gap));assert(first.highlightX<second.highlightX);
  assert(Math.abs(first.centerX-160)<10);
  console.log('PASS: MP4 real con posición libre, fuente, palabra aislada y color activo sincronizado');
  const trimmedSample=[{...sample[0],start:1.1,end:1.6}];
  const trimmedWord=await exportVideo(project,'word',trimmedSample);
  assert.equal(frame(trimmedWord,0.4).count,0);assert(frame(trimmedWord,1.4).count>30);assert.equal(frame(trimmedWord,1.8).count,0);
  const trimmedKaraoke=await exportVideo(project,'karaoke',trimmedSample);
  assert.equal(frame(trimmedKaraoke,0.4).count,0);assert(frame(trimmedKaraoke,1.4).yellow>30);assert.equal(frame(trimmedKaraoke,1.8).count,0);
  console.log('PASS: MP4 recortado respeta la ventana y conserva la sincronía de palabra y resaltado');
  const shapes=new Set();
  await page.locator('#style-tab').click();
  for(const font of fontCatalog){
    await page.locator('#caption-font').selectOption(font.id);
    const loaded=await page.evaluate(async font=>{
      const faces=await document.fonts.load(font.weight+' 24px "'+font.family+'"','¡Subtítulos en español!');
      return faces.length>0&&faces.every(face=>face.status==='loaded');
    },font);
    assert(loaded,'Web font did not load: '+font.family);
    const rendered=await exportVideo(project,'phrase',sample,font.id);
    assert(frame(rendered,0.4).count>100,font.family);
    if(font.matchPreview)await matchesPreview(page,font,project,{size:9,x:50,y:35},640,360);
    const pixels=execFileSync(ffmpeg,['-v','error','-ss','0.4','-i',rendered,'-frames:v','1','-f','rawvideo','-pix_fmt','rgb24','pipe:1'],{windowsHide:true,maxBuffer:1024*1024});
    shapes.add(createHash('sha256').update(pixels).digest('hex'));
    const folder=fs.readdirSync(path.join(output,'jobs')).map(id=>path.join(output,'jobs',id)).find(dir=>fs.existsSync(path.join(dir,'fonts',font.file)));
    assert(folder,'Export did not receive its font: '+font.family);
    const received=fs.readFileSync(path.join(folder,'fonts',font.file)),source=fs.readFileSync(path.join(root,'ui/assets/fonts',font.file));
    if(font.matchPreview){
      // Only the Windows ascent and descent may differ from the bundled file.
      const entry=Array.from({length:source.readUInt16BE(4)},(_,i)=>12+i*16).find(at=>source.toString('latin1',at,at+4)==='OS/2');
      source.copy(received,source.readUInt32BE(entry+8)+74,source.readUInt32BE(entry+8)+74,source.readUInt32BE(entry+8)+78);
    }
    assert.equal(createHash('sha256').update(received).digest('hex'),font.sha256);
  }
  assert.equal(shapes.size,fontCatalog.length,'Font exports fell back to the same face');
  console.log('PASS: las fuentes locales cargan en navegador y producen MP4 distintos usando sus mismos archivos');
  const pickerBefore=await stored();
  await page.setViewportSize({width:1440,height:1700});await page.locator('#browse-fonts').click();
  await page.evaluate(()=>document.fonts.ready);
  assert.equal(await page.locator('.font-card').count(),22);
  await page.locator('#font-sample-text').fill('¡Tu historia merece verse bien!');
  await page.locator('#font-dialog').screenshot({path:path.join(output,'font-comparison.png')});
  assert.deepEqual((await stored()).captions,pickerBefore.captions);
  await page.locator('#font-search').fill('lilita');assert.equal(await page.locator('.font-card').count(),1);
  await page.locator('.font-card[data-font=lilitaone]').click();
  const picked=await stored();assert.equal(picked.style.font,'lilitaone');
  assert.equal(picked.style.mode,pickerBefore.style.mode);assert.equal(picked.style.x,pickerBefore.style.x);assert.equal(picked.style.y,pickerBefore.style.y);
  for(const design of ['comic','urban','brush','retro','headline','podcast','social','minimal']){
    await page.locator('[data-design='+design+']').click();
    assert.equal(await page.locator('[data-design='+design+']').getAttribute('aria-pressed'),'true');
    const styled=await stored();assert.deepEqual(styled.captions,pickerBefore.captions);
    assert.equal(styled.style.mode,pickerBefore.style.mode);assert.equal(styled.style.x,pickerBefore.style.x);assert.equal(styled.style.y,pickerBefore.style.y);
  }
  await page.locator('#undo').click();assert.equal((await stored()).style.font,'patuaone');
  await page.locator('#redo').click();assert.equal((await stored()).style.font,'poppins');
  await page.waitForFunction(()=>!JSON.parse(localStorage.getItem('subtexto-project-v1')).dirty);
  await page.reload();await page.waitForFunction(()=>Boolean(document.getElementById('save-status').dataset.projectId));
  await page.locator('#style-tab').click();assert.equal(await page.locator('[data-design=minimal]').getAttribute('aria-pressed'),'true');
  console.log('PASS: selector agrupado con texto propio, búsqueda, diseños independientes de modo/posición/tiempos y persistencia');
  const portrait=path.join(output,'portrait.mp4');
  execFileSync(ffmpeg,['-v','error','-nostdin','-y','-f','lavfi','-i','color=c=black:s=360x640:r=30:d=3','-an','-c:v','libx264','-pix_fmt','yuv420p',portrait],{windowsHide:true});
  await page.locator('#video-input').setInputFiles(portrait);await page.waitForFunction(()=>document.getElementById('video-ratio').textContent==='9:16');
  await page.locator('#transcript-tab').click();await page.locator('#add-caption').click();await page.getByLabel('Texto del subtítulo 1',{exact:true}).fill('Subtítulo vertical');
  await page.locator('#style-tab').click();const vertical=await page.locator('#caption-overlay').boundingBox();
  await page.mouse.move(vertical.x+vertical.width/2,vertical.y+vertical.height/2);await page.mouse.down();await page.mouse.move(vertical.x+vertical.width/2-30,vertical.y+vertical.height/2-60,{steps:5});await page.mouse.up();
  const screen=await page.locator('#screen').boundingBox(),text=await page.locator('#caption-overlay').boundingBox();
  assert(text.x>=screen.x-1&&text.x+text.width<=screen.x+screen.width+1&&text.y>=screen.y-1);
  const verticalBefore=await stored();
  await page.locator('[data-design=podcast]').click();
  const verticalStyled=await stored();assert.deepEqual(verticalStyled.captions,verticalBefore.captions);
  assert.equal(verticalStyled.style.x,verticalBefore.style.x);assert.equal(verticalStyled.style.y,verticalBefore.style.y);
  const verticalOutput=await exportVideo({id:verticalStyled.id},'phrase',verticalStyled.captions,verticalStyled.style.font,verticalStyled.style);
  const verticalPixels=execFileSync(ffmpeg,['-v','error','-ss','0.5','-i',verticalOutput,'-frames:v','1','-f','rawvideo','-pix_fmt','rgb24','pipe:1'],{windowsHide:true,maxBuffer:1024*1024});
  assert.equal(verticalPixels.length,360*640*3);assert(verticalPixels.filter(channel=>channel>180).length>300);
  for(const font of fontCatalog.filter(font=>font.matchPreview))await matchesPreview(page,font,{id:verticalStyled.id},{size:5,x:50,y:88},360,640);
  // Each line keeps its text visible over the background of the next one.
  await page.locator('#transcript-tab').click();await page.getByLabel('Texto del subtítulo 1',{exact:true}).fill('Hola mundo\nHola mundo\nHola mundo');
  await page.locator('#style-tab').click();await page.mouse.move(5,5);
  for(const id of ['pacifico','sigmarone','anton']){
    const font=fontCatalog.find(font=>font.id===id);await page.locator('#caption-font').selectOption(id);
    await page.evaluate(font=>document.fonts.load(font.weight+' 24px "'+font.family+'"'),font);
    for(const mode of ['phrase','karaoke']){
      await page.locator('#caption-mode').selectOption(mode);await page.evaluate(()=>document.activeElement.blur());
      const shot=path.join(output,'lines-'+id+'-'+mode+'.png');
      const {width,height}=await page.locator('#caption-overlay').evaluate(node=>({width:node.offsetWidth,height:node.offsetHeight}));
      await page.locator('#caption-overlay').screenshot({path:shot});
      const pixels=execFileSync(ffmpeg,['-v','error','-i',shot,'-vf','scale='+width+':'+height,'-f','rawvideo','-pix_fmt','gray','pipe:1'],{windowsHide:true});
      const text=[0,0,0];pixels.forEach((value,i)=>{if(value>150)text[Math.min(2,Math.floor(Math.floor(i/width)*3/height))]++;});
      assert(text[2]>50&&text[1]>text[2]*.9,font.family+' '+mode+' hides its own lines: '+text);
    }
  }
  assert.deepEqual(errors,[]);console.log('PASS: arrastre dentro de un video vertical 9:16 y fuentes nuevas iguales en vista previa y MP4');
  console.log('Resultados: '+output);
}
main().catch(async error=>{await captureFailure(browser,output,error);console.error(error.stack);process.exitCode=1;}).finally(async()=>{
  if(browser)await browser.close();child.stdin.end();const fallback=setTimeout(()=>child.kill(),5000);fallback.unref();child.once('exit',()=>clearTimeout(fallback));
});
