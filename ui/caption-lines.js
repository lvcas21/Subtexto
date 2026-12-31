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

const COLLAPSIBLE = /[ \t\n\r]/u;

/**
 * Lines of the drawn caption: first character (code points) and distance from the
 * center, in hundredths of the font size. Chrome moves some lines with background.
 */
function drawnLines(node, overlay, { lineHeight, fontSize }) {
  const places = [];
  let count = 0;
  const walker = document.createTreeWalker(node, NodeFilter.SHOW_TEXT);
  while (walker.nextNode()) {
    let unit = 0;
    for (const letter of walker.currentNode.data) {
      if (!COLLAPSIBLE.test(letter)) places.push({ node: walker.currentNode, unit, size: letter.length, index: count });
      unit += letter.length; count++;
    }
  }
  const range = document.createRange();
  const rect = place => {
    range.setStart(place.node, place.unit); range.setEnd(place.node, place.unit + place.size);
    return range.getBoundingClientRect();
  };
  const box = overlay.getBoundingClientRect(), center = (box.left + box.right) / 2;
  const single = box.height < lineHeight * 1.5, lines = [];
  for (let first = 0; first < places.length;) {
    const from = rect(places[first]), limit = from.top + lineHeight / 2;
    let low = single ? places.length : first + 1, high = places.length;
    while (low < high) { const middle = (low + high) >> 1; if (rect(places[middle]).top > limit) high = middle; else low = middle + 1; }
    const to = rect(places[low - 1]);
    const middle = (Math.min(from.left, to.left) + Math.max(from.right, to.right)) / 2;
    lines.push({ at: places[first].index, shift: Math.round(100 * (middle - center) / fontSize) });
    first = low;
  }
  return lines;
}
/** One `characters[:shift]` for each line, the compact form that the server reads. */
export function encodeLines(lines, length) {
  return lines.map(({ at, shift }, index) => (lines[index + 1]?.at ?? length) - at + (shift ? ':' + shift : '')).join(' ');
}

/**
 * Adds to a copy of the captions the lines of the preview, so the MP4 does not
 * decide its own. They only travel with one export and are not saved. `size` is
 * that of the preview: rounding can move a word that barely fits.
 */
export async function withPreviewLines(captions, style, size) {
  const { family, weight } = FONTS[style.font];
  await document.fonts.load(weight + ' 24px "' + family + '"').catch(() => {});
  if (!(size.width > 0 && size.height > 0)) return captions;
  const screen = document.createElement('div');
  screen.className = 'screen';
  screen.setAttribute('aria-hidden', 'true');
  Object.assign(screen.style, { position: 'fixed', left: '0', top: '0', width: size.width + 'px', height: size.height + 'px', visibility: 'hidden', pointerEvents: 'none', zIndex: '-1' });
  const overlay = document.createElement('div'), line = document.createElement('span'), node = document.createElement('span');
  overlay.className = 'caption-overlay';
  applyCaptionStyle(overlay, style);
  line.append(node); overlay.append(line); screen.append(overlay); document.body.append(screen);
  try {
    const computed = getComputedStyle(overlay);
    const metrics = { lineHeight: parseFloat(computed.lineHeight), fontSize: parseFloat(computed.fontSize) };
    const known = new Map();
    const linesOf = text => {
      if (!known.has(text)) {
        fillCaption(node, text, style.mode);
        known.set(text, drawnLines(node, overlay, metrics));
      }
      return known.get(text);
    };
    const measure = caption => {
      const text = caption.text.trim();
      const encode = lines => ({ ...caption, text, lines: encodeLines(lines, [...text].length) });
      if (style.mode !== 'word') return encode(linesOf(text));
      // Each word is shown alone, on its own lines.
      const lines = [];
      let from = 0, start = 0;
      for (const { text: word } of captionWords(caption)) {
        const at = text.indexOf(word, from);
        start += [...text.slice(from, at)].length;
        lines.push(...linesOf(word).map(line => ({ ...line, at: start + line.at })));
        start += [...word].length; from = at + word.length;
      }
      return encode(lines);
    };
    const result = [];
    let pause = performance.now() + 50;
    for (const caption of captions) {
      result.push(measure(caption));
      // Very long projects take a while: let the window keep responding.
      if (performance.now() > pause) { await new Promise(resolve => setTimeout(resolve)); pause = performance.now() + 50; }
    }
    return result;
  } finally { screen.remove(); }
}
