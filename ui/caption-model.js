import bundledFonts from './assets/fonts/catalog.json' with {type:'json'};
export const FONTS = Object.freeze({
  ...Object.fromEntries(bundledFonts.map(font => [font.id,font])),
  arial: { family: 'Arial', weight: 700 },
  verdana: { family: 'Verdana', weight: 700 },
  georgia: { family: 'Georgia', weight: 700 },
  trebuchet: { family: 'Trebuchet MS', weight: 700 },
  courier: { family: 'Courier New', weight: 700 },
  impact: { family: 'Impact', weight: 400 },
});

export const DEFAULT_STYLE = Object.freeze({ preset: 'classic', size: 5.5, position: 'bottom', x: 50, y: 88, font: 'arial', mode: 'phrase', highlight: '#ffd54f' });
const clamp = (value, low, high) => Math.min(high, Math.max(low, value));
const number = (value, fallback, low, high) => Number.isFinite(value) ? clamp(value, low, high) : fallback;

export function normalizeStyle(value = {}) {
  if (!value || typeof value !== 'object') value = {};
  return {
    preset: value.preset === 'box' ? 'box' : 'classic',
    size: number(value.size, 5.5, 3, 9),
    position: ['top', 'middle', 'bottom', 'custom'].includes(value.position) ? value.position : 'bottom',
    x: number(value.x, 50, 0, 100),
    y: number(value.y, { top: 12, middle: 50, bottom: 88 }[value.position] ?? 88, 0, 100),
    font: Object.hasOwn(FONTS, value.font) ? value.font : 'arial',
    mode: ['phrase', 'word', 'karaoke'].includes(value.mode) ? value.mode : 'phrase',
    highlight: /^#[0-9a-f]{6}$/i.test(value.highlight) ? value.highlight.toLowerCase() : '#ffd54f',
  };
}

export function hasWordTimings(caption) {
  const tokens = caption.text.trim().split(/\s+/u).filter(Boolean);
  const words = caption.words;
  if (!Array.isArray(words) || words.length !== tokens.length || !tokens.length) return false;
  let end = -Infinity;
  return words.every((word, index) => {
    const valid = word.text === tokens[index] && Number.isFinite(word.start) && Number.isFinite(word.end)
      && word.start >= end - 1e-6 && word.end > word.start;
    end = word.end;
    return valid;
  });
}

export function captionWords(caption) {
  if (hasWordTimings(caption)) return caption.words;
  const tokens = caption.text.trim().split(/\s+/u).filter(Boolean);
  const total = tokens.reduce((sum, text) => sum + [...text].length, 0);
  let used = 0;
  return tokens.map(text => {
    const start = caption.start + (caption.end - caption.start) * used / total;
    used += [...text].length;
    return { text, start, end: caption.start + (caption.end - caption.start) * used / total };
  });
}

export function retimeCaption(caption, start, end) {
  const previousStart = caption.start;
  const previousDuration = caption.end - previousStart;
  if (hasWordTimings(caption) && previousDuration > 0 && Math.abs((end - start) - previousDuration) < 1e-6) {
    caption.words = caption.words.map(word => ({
      ...word,
      start: word.start + start - previousStart,
      end: word.end + start - previousStart,
    }));
  } else if (!hasWordTimings(caption)) delete caption.words;
  caption.start = start;
  caption.end = end;
}

export function visibleWords(caption) {
  return captionWords(caption).map(word => ({...word,start:Math.max(word.start,caption.start),end:Math.min(word.end,caption.end)})).filter(word => word.end > word.start);
}

export function trimBounds(caption, edge, time, duration, frameRate = 30) {
  const minimum = Math.min(duration, Math.max(0.05, 1 / Math.max(1, frameRate)));
  // Very short legacy cues can have no valid range for one edge. Keep that edge
  // until the opposite one is extended, instead of returning a negative start.
  if ((edge === 'start' && caption.end < minimum) || (edge === 'end' && caption.start + minimum > duration)) {
    return {start:caption.start,end:caption.end};
  }
  return edge === 'start'
    ? {start:clamp(time,0,caption.end - minimum),end:caption.end}
    : {start:caption.start,end:clamp(time,caption.start + minimum,duration)};
}
