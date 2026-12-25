'use strict';

const MAX_CAPTIONS = 12000;
const LANGUAGES = new Set(['auto', 'es', 'en', 'pt', 'fr', 'it', 'de']);
const DEFAULT_STYLE = { preset: 'classic', size: 5.5, position: 'bottom' };
const clamp = (value, min, max) => Math.min(max, Math.max(min, value));

function normalizeStyle(style = {}) {
  return {
    preset: style?.preset === 'box' ? 'box' : DEFAULT_STYLE.preset,
    size: Number.isFinite(style?.size) ? clamp(style.size, 3, 9) : DEFAULT_STYLE.size,
    position: ['top', 'middle', 'bottom'].includes(style?.position) ? style.position : DEFAULT_STYLE.position,
  };
}

function normalizeCaptions(captions, duration) {
  if (!Array.isArray(captions) || captions.length > MAX_CAPTIONS) {
    throw new Error('La lista de subtítulos supera el límite del proyecto.');
  }
  return captions.flatMap((entry) => {
    const { start, end, text } = entry || {};
    if (!Number.isFinite(start) || !Number.isFinite(end) || typeof text !== 'string') return [];
    const from = clamp(start, 0, duration);
    const to = clamp(end, from, duration);
    const cue = text.trim().slice(0, 500);
    if (!cue || to - from < 0.01) return [];
    return [{ start: from, end: to, text: cue }];
  }).sort((a, b) => a.start - b.start || a.end - b.end);
}

function readWhisper(data, duration) {
  const entries = data.transcription.flatMap((segment) => {
    const start = clamp(segment.offsets.from / 1000, 0, duration);
    const end = clamp(segment.offsets.to / 1000, start, duration);
    const text = segment.text.trim();
    if (!text || /^\s*[[(].*[\])]\s*$/.test(text)) return [];
    return [{ start, end, text }];
  });
  return normalizeCaptions(entries, duration);
}

function assClock(time) {
  const value = Math.max(0, Math.round(time * 100));
  const seconds = Math.floor(value / 100);
  return [
    Math.floor(seconds / 3600),
    String(Math.floor(seconds / 60) % 60).padStart(2, '0'),
    String(seconds % 60).padStart(2, '0'),
  ].join(':') + '.' + String(value % 100).padStart(2, '0');
}

function assText(text) {
  return text.replace(/\\/g, '＼').replace(/{/g, '｛').replace(/}/g, '｝').replace(/\r?\n/g, '\\N');
}

function toAss(captions, style, media) {
  const height = 720;
  const width = Math.round(media.width / media.height * height);
  const alignment = { top: 8, middle: 5, bottom: 2 }[style.position];
  const outline = style.preset === 'box' ? 6 : 2.25;
  const border = style.preset === 'box' ? 3 : 1;
  const header = [
    '[Script Info]', 'ScriptType: v4.00+', 'WrapStyle: 0', 'ScaledBorderAndShadow: yes',
    'PlayResX: ' + width, 'PlayResY: ' + height, '', '[V4+ Styles]',
    'Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding',
    'Style: Caption,Arial,' + (height * style.size / 100).toFixed(2) + ',&H00FFFFFF,&H00FFFFFF,&H20141017,&H30141017,-1,0,0,0,100,100,0,0,' + border + ',' + outline + ',0,' + alignment + ',' + Math.round(width * 0.055) + ',' + Math.round(width * 0.055) + ',57,1',
    '', '[Events]', 'Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text',
  ];
  const events = captions.flatMap(({ start, end, text }, layer) => {
    const from = assClock(start);
    const to = assClock(end);
    if (from === to) return [];
    return ['Dialogue: ' + layer + ',' + from + ',' + to + ',Caption,,0,0,0,,' + assText(text)];
  });
  return header.concat(events, '').join('\n');
}

module.exports = { LANGUAGES, normalizeStyle, normalizeCaptions, readWhisper, toAss };
