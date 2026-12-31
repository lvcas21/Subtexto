'use strict';

const fs = require('node:fs');

function normalize(text) {
  return text.normalize('NFC').toLowerCase().match(/[\p{L}\p{M}\p{N}]+/gu) ?? [];
}

function align(reference, actual) {
  const width = actual.length + 1;
  const cells = (reference.length + 1) * width;
  if (cells > 4_000_000) throw new Error('Divide el material en muestras más cortas para evaluarlo.');
  const costs = new Uint32Array(cells);
  for (let j = 0; j < width; j++) costs[j] = j;
  for (let i = 1; i <= reference.length; i++) {
    costs[i * width] = i;
    for (let j = 1; j < width; j++) {
      const index = i * width + j;
      const edit = Number(reference[i - 1] !== actual[j - 1]);
      costs[index] = Math.min(costs[index - width] + 1, costs[index - 1] + 1,
        costs[index - width - 1] + edit);
    }
  }
  let i = reference.length;
  let j = actual.length;
  let substitutions = 0;
  let deletions = 0;
  let insertions = 0;
  const matches = [];
  while (i || j) {
    const index = i * width + j;
    if (i && j && reference[i - 1] === actual[j - 1] && costs[index] === costs[index - width - 1]) {
      matches.push([--i, --j]);
    } else if (i && j && costs[index] === costs[index - width - 1] + 1) {
      substitutions++;
      i--;
      j--;
    } else if (i && costs[index] === costs[index - width] + 1) {
      deletions++;
      i--;
    } else {
      insertions++;
      j--;
    }
  }
  return { distance: costs[cells - 1], substitutions, deletions, insertions, matches };
}

function flatten(captions) {
  return captions.flatMap(caption => {
    const text = normalize(caption.text);
    const timed = (caption.words ?? []).flatMap(word => normalize(word.text)
      .map(token => ({ token, start: word.start, end: word.end })));
    return text.map((token, index) => ({ token, caption, timing: text.length === timed.length &&
      timed[index].token === token ? timed[index] : null }));
  });
}

function validTiming(value) {
  return value && Number.isFinite(value.start) && Number.isFinite(value.end) &&
    value.start >= 0 && value.end > value.start;
}

function boundaryErrors(pairs) {
  const start = [];
  const end = [];
  for (const [reference, actual] of pairs) {
    if (!validTiming(reference) || !validTiming(actual)) continue;
    start.push(Math.abs(reference.start - actual.start) * 1000);
    end.push(Math.abs(reference.end - actual.end) * 1000);
  }
  function percentiles(values) {
    values.sort((a, b) => a - b);
    const at = percentile => values.length ? Math.round(values[Math.ceil(percentile * values.length) - 1]) : null;
    return { medianMs: at(0.5), p95Ms: at(0.95) };
  }
  return { samples: start.length, start: percentiles(start), end: percentiles(end) };
}

function score(referenceCaptions, actualCaptions) {
  const reference = flatten(referenceCaptions);
  const actual = flatten(actualCaptions);
  if (!reference.length) throw new Error('La referencia debe contener texto.');
  const referenceText = reference.map(word => word.token);
  const actualText = actual.map(word => word.token);
  const { matches, distance, substitutions, deletions, insertions } = align(referenceText, actualText);
  const characters = Array.from(referenceText.join(' '));
  const characterEdits = align(characters, Array.from(actualText.join(' '))).distance;
  const exactPhrases = [];
  const matchesByWord = new Map(matches);
  let index = 0;
  for (const caption of referenceCaptions) {
    const length = normalize(caption.text).length;
    const first = matchesByWord.get(index);
    if (length && first !== undefined) {
      const other = actual[first].caption;
      const sameWords = normalize(other.text).length === length &&
        Array.from({ length }, (_, offset) => matchesByWord.get(index + offset) === first + offset &&
          actual[first + offset].caption === other).every(Boolean);
      if (sameWords) exactPhrases.push([caption, other]);
    }
    index += length;
  }
  return {
    words: { reference: reference.length, actual: actual.length, matched: matches.length,
      substitutions, deletions, insertions, wer: distance / reference.length },
    cer: characterEdits / characters.length,
    wordTiming: boundaryErrors(matches.map(([i, j]) => [reference[i].timing, actual[j].timing])),
    phraseTiming: boundaryErrors(exactPhrases),
    recognizedWordTimings: actual.filter(word => validTiming(word.timing)).length,
  };
}

if (require.main === module) {
  try {
    const [reference, ...attempts] = process.argv.slice(2);
    if (!reference || !attempts.length) {
      throw new Error('Uso: node scripts/score-transcription.cjs referencia.json transcripcion.json [otra.json]');
    }
    const read = file => JSON.parse(fs.readFileSync(file, 'utf8').replace(/^\uFEFF/, ''));
    const captions = read(reference);
    const results = attempts.map(file => ({ file, ...score(captions, read(file)) }));
    console.log(JSON.stringify(results, null, 2));
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}

module.exports = { score };
