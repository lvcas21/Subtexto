'use strict';

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { spawn } = require('node:child_process');
const root = path.resolve(__dirname, '..');
const storage = path.join(root, 'test-output', 'media-' + Date.now());
const binary = path.join(root, 'target', 'debug', process.platform === 'win32' ? 'subtexto-core.exe' : 'subtexto-core');
const demo = JSON.parse(fs.readFileSync(path.join(root, 'ui/assets/demo.json'), 'utf8'));
const video = fs.readFileSync(path.join(root, 'ui/assets/demo.mp4'));
const child = spawn(binary, [], { cwd: root, windowsHide: true, env: { ...process.env, PORT:'0', SUBTEXTO_DATA:storage, SUBTEXTO_EXIT_ON_STDIN_CLOSE:'1' }, stdio:['pipe','pipe','pipe'] });
let origin;
let diagnostics = '';
child.stderr.on('data', chunk => { diagnostics += chunk; });
const ready = new Promise((resolve,reject) => {
  const timer = setTimeout(() => reject(new Error('El servidor no inició: ' + diagnostics)), 15000);
  child.on('error', reject);
  child.on('exit', code => { if (!origin) { clearTimeout(timer); reject(new Error('El servidor terminó: ' + code + ' ' + diagnostics)); } });
  child.stdout.on('data', chunk => {
    const found = chunk.toString().match(/http:\/\/127\.0\.0\.1:\d+/);
    if (found) { origin = found[0]; clearTimeout(timer); resolve(); }
  });
});
async function json(url, init) {
  const response = await fetch(origin + url, init);
  const value = await response.json();
  assert(response.ok, JSON.stringify(value));
  return value;
}
const post = body => ({ method:'POST', headers:{'Content-Type':'application/json'}, body:JSON.stringify(body) });
async function wait(id) {
  const deadline = Date.now()+180000;
  while (Date.now()<deadline) {
    const job = await json('/api/jobs/'+id);
    if (job.state !== 'running') return job;
    await new Promise(resolve=>setTimeout(resolve,300));
  }
  throw new Error('El trabajo excedió tres minutos.');
}
async function main() {
  await ready;
  const project = await json('/api/projects?name=prueba%20espa%C3%B1ol.mp4', { method:'POST',headers:{'Content-Type':'application/octet-stream'},body:video });
  assert(project.id && project.hasAudio && project.duration>16);
  assert.equal(project.source, undefined);
  assert.equal(project.waveform.length,1400);
  assert(project.hasSprite);
  console.log('PASS: importación, análisis, forma de onda y miniaturas');
  const preview = await fetch(origin+'/api/projects/'+project.id+'/video',{headers:{Range:'bytes=0-127'}});
  assert.equal(preview.status,206);assert.equal((await preview.arrayBuffer()).byteLength,128);
  console.log('PASS: reproducción con HTTP Range');
  const exportJob = await json('/api/projects/'+project.id+'/export',post({captions:demo.captions,style:{},name:'prueba español'}));
  const exported = await wait(exportJob.id);
  assert.equal(exported.projectId,project.id);
  assert.equal(exported.state,'done',exported.error);
  const download = await fetch(origin+'/api/jobs/'+exportJob.id+'/download');
  assert(download.ok);assert(download.headers.get('content-disposition').includes("filename*=UTF-8''"));
  fs.writeFileSync(path.join(storage,'export-check.mp4'),Buffer.from(await download.arrayBuffer()));
  console.log('PASS: exportación MP4 y descarga con nombre Unicode');
  const transcription = await json('/api/projects/'+project.id+'/transcribe',post({language:'es'}));
  const recognized = await wait(transcription.id);
  assert.equal(recognized.projectId,project.id);
  assert.equal(recognized.state,'done',recognized.error);
  assert.equal(recognized.model,'base');
  assert(Array.isArray(recognized.result) && recognized.result.length>0);
  assert(recognized.result.every(c=>c.start>=0 && c.end>c.start && c.end<=project.duration && c.text));
  assert(recognized.result.some(c=>Array.isArray(c.words) && c.words.length>0),'Whisper debe entregar tiempos de palabras');
  fs.writeFileSync(path.join(storage,'transcription.json'),JSON.stringify(recognized.result,null,2));
  console.log('PASS: reconocimiento Whisper local ('+recognized.result.length+' frases, '+recognized.result.reduce((sum,c)=>sum+(c.words?.length||0),0)+' palabras sincronizadas)');
  const cancelled = await json('/api/projects/'+project.id+'/transcribe',post({language:'es'}));
  await json('/api/jobs/'+cancelled.id,{method:'DELETE'});
  const stopped = await wait(cancelled.id);
  assert.equal(stopped.state,'cancelled');
  console.log('PASS: cancelación de procesos');
  console.log('Resultados: '+storage);
}
main().catch(error=>{console.error(error.message);process.exitCode=1;}).finally(()=>{
  child.stdin.end();
  const fallback = setTimeout(()=>child.kill('SIGTERM'),5000);
  fallback.unref();
  child.once('exit',()=>clearTimeout(fallback));
});
