import test from 'node:test';
import assert from 'node:assert/strict';
import { ProjectSaver } from '../ui/project-save.js';

const draft=(projectId,text)=>({projectId,mediaId:projectId,captions:[{text}],name:text});
test('queued edits keep the latest snapshot and per-project revisions during delayed writes', async()=>{
  let release;
  const gate=new Promise(resolve=>{release=resolve;});
  const writes=[],cache=[],states=[];
  const saver=new ProjectSaver({delay:60000,cache:v=>cache.push(v),status:(id,state)=>states.push([id,state]),persist:async data=>{
    writes.push(structuredClone(data));if(writes.length===1)await gate;
    return {projectId:data.projectId,revision:data.revision+1};
  }});
  saver.register({projectId:'A',revision:2,generation:4});saver.register({projectId:'B',revision:0});
  saver.enqueue(draft('A','first'));const flushed=saver.flush();
  const newer=draft('A','latest');saver.enqueue(newer);newer.captions[0].text='mutated outside';
  saver.enqueue(draft('B','other'));release();await flushed;
  assert.deepEqual(writes.map(x=>[x.projectId,x.revision,x.captions[0].text]),[['A',2,'first'],['A',3,'latest'],['B',0,'other']]);
  assert.deepEqual(writes.map(x=>x.generation),[4,4,0]);
  assert.equal(cache.filter(x=>x.projectId==='A').at(-1).captions[0].text,'latest');
  assert.equal(cache.at(-1).dirty,false);
  assert(states.some(([id,status])=>id==='A'&&status==='saved'));
  assert(states.some(([id,status])=>id==='B'&&status==='saved'));
});
test('a failed write retains the newest pending edit and can be retried',async()=>{
  const cache=[];let reject,fail=true;
  const first=new Promise((_,r)=>{reject=r;});
  const saver=new ProjectSaver({delay:60000,status:()=>{},cache:v=>cache.push(v),persist:async data=>{
    if(fail)return first;return {projectId:data.projectId,revision:data.revision+1};
  }});
  saver.register({projectId:'A',revision:4});saver.enqueue(draft('A','first'));const flushed=saver.flush();
  saver.enqueue(draft('A','latest'));reject(new Error('Disk unavailable'));
  await assert.rejects(flushed,/Disk unavailable/);
  assert.equal(saver.pending.get('A').name,'latest');assert.equal(cache.at(-1).dirty,true);
  fail=false;await saver.flush();assert.equal(cache.at(-1).name,'latest');assert.equal(cache.at(-1).revision,5);assert.equal(cache.at(-1).dirty,false);
});
