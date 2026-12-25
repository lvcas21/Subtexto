import test from 'node:test';
import assert from 'node:assert/strict';
import { normalizeStyle, captionWords, hasWordTimings, retimeCaption } from '../resources/app/public/caption-model.js';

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
test('moving and resizing phrases keeps word timings aligned', () => {
  const input = caption(); retimeCaption(input, 3, 5);
  assert(Math.abs(input.words[0].start - 3.1) < 1e-9);
  retimeCaption(input, 3, 7);
  assert(Math.abs(input.words[0].end - 4.4) < 1e-9); assert(hasWordTimings(input));
});
test('manual words use bounded character-weighted timings, including Unicode', () => {
  const input = { start: 0, end: 3, text: '😀 hola' };
  const words = captionWords(input);
  assert.equal(words[0].start, 0); assert.equal(words[0].end, 0.6); assert.equal(words[1].end, 3);
  assert.deepEqual(captionWords({ start: 0, end: 1, text: '  ' }), []);
});
