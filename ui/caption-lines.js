import { FONTS, captionWords } from './caption-model.js';

/** Draws one caption as the preview does and returns the nodes of its words. */
export function fillCaption(node, text, mode) {
  if (mode !== 'karaoke') { node.textContent = text; return []; }
  const words = [];
  node.replaceChildren(...text.split(/(\s+)/u).filter(Boolean).map(part => {
    if (/^\s+$/u.test(part)) return document.createTextNode(part);
    const word = document.createElement('span');
    word.className = 'caption-word';
    word.textContent = part;
    words.push(word);
    return word;
  }));
  return words;
}

export function applyCaptionStyle(overlay, style) {
  overlay.dataset.preset = style.preset;
  overlay.style.setProperty('--caption-size', style.size);
  overlay.style.setProperty('--caption-x', style.x + '%');
  overlay.style.setProperty('--caption-y', style.y + '%');
  overlay.style.setProperty('--caption-font', '"' + FONTS[style.font].family + '"');
  overlay.style.setProperty('--caption-weight', FONTS[style.font].weight);
  overlay.style.setProperty('--caption-highlight', style.highlight);
}

/** Characters (code points) that start an automatic line in the drawn caption. */
function automaticBreaks(node, lineHeight) {
  const places = [];
  let count = 0, newline = false;
  const walker = document.createTreeWalker(node, NodeFilter.SHOW_TEXT);
  while (walker.nextNode()) {
    let unit = 0;
    for (const letter of walker.currentNode.data) {
      if (/\s/u.test(letter)) newline ||= letter === '\n';
      else { places.push({ node: walker.currentNode, unit, size: letter.length, index: count, newline }); newline = false; }
      unit += letter.length; count++;
    }
  }
  const range = document.createRange();
  const top = place => {
    range.setStart(place.node, place.unit); range.setEnd(place.node, place.unit + place.size);
    return range.getBoundingClientRect().top;
  };
  const breaks = [];
  for (let first = 0; first < places.length;) {
    const limit = top(places[first]) + lineHeight / 2;
    let low = first + 1, high = places.length;
    while (low < high) { const middle = (low + high) >> 1; if (top(places[middle]) > limit) high = middle; else low = middle + 1; }
    if (low < places.length && !places[low].newline) breaks.push(places[low].index);
    first = low;
  }
  return breaks;
}

/**
 * Adds to a copy of the captions the automatic line breaks of the preview, so the
 * MP4 does not decide its own. They only travel with one export and are not saved.
 * `size` is that of the preview: rounding can move a word that barely fits.
 */
export async function withPreviewLines(captions, style, size) {
  const { family, weight } = FONTS[style.font];
  await document.fonts.load(weight + ' 24px "' + family + '"').catch(() => {});
  const screen = document.createElement('div');
  screen.className = 'screen';
  screen.setAttribute('aria-hidden', 'true');
  Object.assign(screen.style, { position: 'fixed', left: '0', top: '0', width: size.width + 'px', height: size.height + 'px', visibility: 'hidden', pointerEvents: 'none', zIndex: '-1' });
  const overlay = document.createElement('div'), line = document.createElement('span'), node = document.createElement('span');
  overlay.className = 'caption-overlay';
  applyCaptionStyle(overlay, style);
  line.append(node); overlay.append(line); screen.append(overlay); document.body.append(screen);
  try {
    const lineHeight = parseFloat(getComputedStyle(overlay).lineHeight);
    const known = new Map();
    const breaksOf = text => {
      if (!known.has(text)) {
        fillCaption(node, text, style.mode);
        known.set(text, overlay.offsetHeight < lineHeight * 1.5 ? [] : automaticBreaks(node, lineHeight));
      }
      return known.get(text);
    };
    return captions.map(caption => {
      const text = caption.text.trim();
      if (style.mode !== 'word') return { ...caption, text, breaks: breaksOf(text) };
      // Each word is shown alone: only its own breaks count.
      const breaks = [];
      let from = 0;
      for (const word of captionWords(caption)) {
        const at = text.indexOf(word.text, from), start = [...text.slice(0, at)].length;
        breaks.push(...breaksOf(word.text).map(index => start + index));
        from = at + word.text.length;
      }
      return { ...caption, text, breaks };
    });
  } finally { screen.remove(); }
}
