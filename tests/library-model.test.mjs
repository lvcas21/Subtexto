import test from 'node:test';
import assert from 'node:assert/strict';
import { countSections, filterProjects, summary } from '../ui/library-model.js';
import { ProjectSaver, sameCaptions } from '../ui/project-save.js';

const rows = [{name:'Canción de cuna'}, {name:'Entrevista María', archived:true}, {name:'Cancion borrada', archived:true, deleted:true}];
const names = options => filterProjects(rows, options).map(row => row.name);
test('search ignores case, accents and word order inside each section', () => {
  assert.deepEqual(names(), ['Canción de cuna']);
  assert.deepEqual(names({query:' CUNA cancion '}), ['Canción de cuna']);
  assert.deepEqual(names({query:'maria'}), []);
  assert.deepEqual(names({filter:'archived', query:'maria'}), ['Entrevista María']);
  assert.deepEqual(names({filter:'trash'}), ['Cancion borrada']);
  assert.deepEqual(countSections(rows), {active:1, archived:1, trash:1});
});
test('summary counts projects and matches', () => {
  assert.equal(summary(1, 1, false), '1 proyecto');
  assert.equal(summary(3, 1, true), '1 de 3 proyectos coincide con la búsqueda');
  assert.equal(summary(3, 0, true), '0 de 3 proyectos coinciden con la búsqueda');
});
test('captions are compared by content, not by key order or identifiers', () => {
  const mine = [{id:'a', start:0, end:1, text:'Hola', words:[{text:'Hola', start:0, end:1}]}];
  assert(sameCaptions(mine, [{end:1, start:0, text:'Hola', words:[{start:0, end:1, text:'Hola'}]}]));
  assert(!sameCaptions(mine, [{...mine[0], text:'Adiós'}]));
  assert(!sameCaptions(mine, []));
});
test('a discarded draft is returned and does not block later saves', async () => {
  const saver = new ProjectSaver({delay:60000, status:() => {}, cache:() => {}, persist:async () => { throw new Error('409'); }});
  saver.enqueue({projectId:'A', name:'Borrador'});
  await assert.rejects(saver.flush());
  assert.equal(saver.discard('A').name, 'Borrador');
  await saver.flush();
});
