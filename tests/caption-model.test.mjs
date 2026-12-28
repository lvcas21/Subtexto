import test from 'node:test';
import assert from 'node:assert/strict';
import { normalizeStyle, captionWords, hasWordTimings, retimeCaption, visibleWords, trimBounds } from '../ui/caption-model.js';

const caption = () => ({ start: 1, end: 3, text: 'Hola mundo', words: [{ start: 1.1, end: 1.7, text: 'Hola' }, { start: 2, end: 2.8, text: 'mundo' }] });
test('old styles retain their placement and untrusted styles use safe defaults', () => {
  assert.equal(normalizeStyle({ position: 'top' }).y, 12);
  assert.equal(normalizeStyle({ position: 'middle' }).y, 50);
  assert.equal(normalizeStyle(null).font, 'arial');
  const style = normalizeStyle({ x: -10, y: 500, font: '__proto__', highlight: 'red', mode: 'other' });
  assert.equal(style.x, 0); assert.equal(style.y, 100);
  assert.equal(style.font, 'arial'); assert.equal(style.highlight, '#ffd54f'); assert.equal(style.mode, 'phrase');
});
test('recognized words retain gaps and reject stale or overlapping timings', () => {
  const input = caption();
  assert(hasWordTimings(input)); assert.equal(captionWords(input)[1].start, 2);
  input.text = 'Texto cambiado'; assert(!hasWordTimings(input));
  const overlap = caption(); overlap.words[1].start = 1.5; assert(!hasWordTimings(overlap));
});
test('moving translates voice timing while trimming preserves it for later extension', () => {
  const input = caption(); retimeCaption(input, 3, 5);
  assert(Math.abs(input.words[0].start - 3.1) < 1e-9);
  retimeCaption(input, 3, 7);
  assert(Math.abs(input.words[0].end - 3.7) < 1e-9); assert(hasWordTimings(input));
  retimeCaption(input,4,7);
  assert(hasWordTimings(input)); assert.equal(visibleWords(input).length,1);
  retimeCaption(input,3,7); assert.equal(visibleWords(input).length,2);
  retimeCaption(input,3.5,4.5);
  assert(Math.abs(visibleWords(input)[0].start - 3.5) < 1e-9);
  assert(Math.abs(visibleWords(input)[1].end - 4.5) < 1e-9);
});
test('trim limits respect video bounds, minimum length and slow frame rates', () => {
  const input = caption();
  assert.deepEqual(trimBounds(input,'start',-20,10),{start:0,end:3});
  assert.deepEqual(trimBounds(input,'end',50,10),{start:1,end:10});
  assert.deepEqual(trimBounds(input,'end',0,10,10),{start:1,end:1.1});
  assert.deepEqual(trimBounds(input,'start',50,10,60),{start:2.95,end:3});
  assert.deepEqual(trimBounds({start:0,end:0.02},'start',1,10),{start:0,end:0.02});
  assert.deepEqual(trimBounds({start:9.98,end:10},'end',0,10),{start:9.98,end:10});
  assert.deepEqual(trimBounds({start:0,end:0.02},'end',0,10),{start:0,end:0.05});
});
test('manual words use bounded character-weighted timings, including Unicode', () => {
  const input = { start: 0, end: 3, text: '😀 hola' };
  const words = captionWords(input);
  assert.equal(words[0].start, 0); assert.equal(words[0].end, 0.6); assert.equal(words[1].end, 3);
  assert.deepEqual(captionWords({ start: 0, end: 1, text: '  ' }), []);
});
