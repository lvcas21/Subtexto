import test from 'node:test';
import assert from 'node:assert/strict';
import { nextKeptTime } from '../resources/app/public/silence-model.js';

test('preview skips leading, internal and trailing silence and supports backwards seeking', () => {
  const kept = [{ start: 1, end: 2 }, { start: 4, end: 5 }];
  assert.equal(nextKeptTime(0, kept), 1);
  assert.equal(nextKeptTime(1.5, kept), 1.5);
  assert.equal(nextKeptTime(2, kept), 4);
  assert.equal(nextKeptTime(4.5, kept), 4.5);
  assert.equal(nextKeptTime(5, kept), null);
  assert.equal(nextKeptTime(1.2, kept), 1.2);
  assert.equal(nextKeptTime(0, []), null);
});
