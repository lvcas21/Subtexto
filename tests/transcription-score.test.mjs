import assert from 'node:assert/strict';
import test from 'node:test';
import scoring from '../scripts/score-transcription.cjs';

test('separates text errors and measures only matched real word timings', () => {
  const reference = [{ text: '¡Hola, café! Adiós.', start: 0, end: 2, words: [
    { text: '¡Hola,', start: 0, end: 0.5 },
    { text: 'café!', start: 0.5, end: 1 },
    { text: 'Adiós.', start: 1, end: 2 },
  ] }];
  const actual = [{ text: 'hola té extra adiós', start: 0, end: 2, words: [
    { text: 'hola', start: 0.1, end: 0.6 },
    { text: 'té', start: 0.6, end: 0.8 },
    { text: 'extra', start: 0.8, end: 1.2 },
    { text: 'adiós', start: 1.2, end: 2.3 },
  ] }];
  const result = scoring.score(reference, actual);
  assert.deepEqual(result.words, {
    reference: 3, actual: 4, matched: 2, substitutions: 1, deletions: 0, insertions: 1, wer: 2 / 3,
  });
  assert.deepEqual(result.wordTiming, {
    samples: 2, start: { medianMs: 100, p95Ms: 200 }, end: { medianMs: 100, p95Ms: 300 },
  });
  assert.equal(result.phraseTiming.samples, 0);
  const withoutWords = scoring.score(reference, [{ text: 'hola café adiós', start: 0.2, end: 2.1 }]);
  assert.equal(withoutWords.words.wer, 0);
  assert.equal(withoutWords.cer, 0);
  assert.equal(withoutWords.wordTiming.samples, 0);
  assert.equal(withoutWords.phraseTiming.samples, 1);
});
