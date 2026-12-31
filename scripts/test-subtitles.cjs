'use strict';
// Compares the real preview with the exported MP4: size, position, line spacing,
// automatic line breaks and background of every font, in landscape and portrait.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { spawn, execFileSync } = require('node:child_process');
const { chromium } = require('playwright');
const { root, serverBinary, browserOptions, mediaBinary, captureFailure, enterEditor } = require('./test-runtime.cjs');
const output = path.join(root, 'test-output', 'subtitles-' + Date.now());
fs.mkdirSync(output, { recursive: true });
const ffmpeg = mediaBinary('ffmpeg');
const bundled = require('../ui/assets/fonts/catalog.json').map(font => font.id);
const system = ['arial', 'verdana', 'georgia', 'trebuchet', 'courier', 'impact'];
// Linux replaces the Windows fonts with others, so comparing them there proves nothing.
const windows = process.platform === 'win32', fonts = windows ? [...bundled, ...system] : bundled;
const TEXT = 'Así cortamos los subtítulos: primero bien-y-después mejor, incluso electroencefalografista.';
// Distance, in pixels of the video, allowed for browser rounding and antialiasing.
const NEAR = 4;
const VIDEOS = [{ name: 'horizontal', width: 1280, height: 720, size: 6 }, { name: 'vertical', width: 720, height: 1280, size: 5 }];

const child = spawn(serverBinary, [], { cwd: root, windowsHide: true, env: { ...process.env, PORT: '0', SUBTEXTO_DATA: output, SUBTEXTO_EXIT_ON_STDIN_CLOSE: '1' }, stdio: ['pipe', 'pipe', 'inherit'] });
const ready = new Promise((resolve, reject) => {
  child.on('error', reject); child.on('exit', code => reject(new Error('Servidor: ' + code)));
  child.stdout.on('data', chunk => { const found = chunk.toString().match(/http:\/\/127\.0\.0\.1:\d+/); if (found) resolve(found[0]); });
});

function pixels(file, video, input = []) {
  return execFileSync(ffmpeg, ['-v', 'error', ...input, '-i', file, '-frames:v', '1', '-vf', 'scale=' + video.width + ':' + video.height + ':flags=area', '-f', 'rawvideo', '-pix_fmt', 'gray', 'pipe:1'], { windowsHide: true, maxBuffer: 4 * 1024 * 1024 });
}
const TEXT_COLOR = value => value > 190, BOX_COLOR = value => value < 75;
// Marks the pixels of one color. The screenshot can include a dark edge around the video.
function mask(data, { width, height }, match) {
  const marked = new Uint8Array(data.length);
  for (let y = 5; y < height - 5; y++) for (let x = 5; x < width - 5; x++) marked[y * width + x] = match(data[y * width + x]) ? 1 : 0;
  return marked;
}
function bounds(marked, { width }) {
  let left = Infinity, right = -Infinity, top = Infinity, bottom = -Infinity;
  marked.forEach((value, i) => {
    if (!value) return;
    const x = i % width, y = (i - x) / width;
    left = Math.min(left, x); right = Math.max(right, x); top = Math.min(top, y); bottom = Math.max(bottom, y);
  });
  return { left, right, top, bottom };
}
function grow(marked, { width }, radius) {
  let result = marked;
  for (const step of [1, width]) {
    const source = result; result = new Uint8Array(source.length);
    source.forEach((value, i) => { if (value) for (let d = -radius; d <= radius; d++) result[i + d * step] = 1; });
  }
  return result;
}
// Percentage of pixels of one image without a counterpart nearby in the other. A
// different size, position or line break leaves whole letters unmatched.
function mismatch(a, b, video) {
  const missing = (from, to) => {
    const near = grow(to, video, NEAR);
    let total = 0, alone = 0;
    from.forEach((value, i) => { if (value) { total++; if (!near[i]) alone++; } });
    return total ? 100 * alone / total : 100;
  };
  return Math.max(missing(a, b), missing(b, a));
}

// Largest difference between the sides of the background of one line. It reads the
// middle of each line, away from rounded corners and from the neighboring lines.
function backgroundGap(a, b, { width }, centers) {
  const sides = (marked, y) => {
    const row = marked.subarray(y * width, (y + 1) * width);
    return [row.indexOf(1), row.lastIndexOf(1)];
  };
  return Math.max(...centers.map(y => {
    const [left, right] = sides(a, y), [from, to] = sides(b, y);
    return Math.max(Math.abs(left - from), Math.abs(right - to));
  }));
}

async function open(origin, browser, video) {
  const page = await (await browser.newContext({ viewport: { width: 1440 + video.width, height: 1300 } })).newPage();
  page.on('pageerror', error => { throw error; });
  const file = path.join(output, video.name + '.mp4');
  execFileSync(ffmpeg, ['-v', 'error', '-nostdin', '-y', '-f', 'lavfi', '-i', `color=c=0x808080:s=${video.width}x${video.height}:r=5:d=2`, '-c:v', 'libx264', '-pix_fmt', 'yuv420p', file], { windowsHide: true });
  await page.goto(origin); await enterEditor(page); await page.waitForFunction(() => Boolean(document.getElementById('save-status').dataset.projectId));
  await page.locator('#video-input').setInputFiles(file);
  await page.waitForFunction(ratio => document.getElementById('video-ratio').textContent === ratio, video.width > video.height ? '16:9' : '9:16');
  await page.locator('#transcript-tab').click(); await page.locator('#add-caption').click();
  await page.getByLabel('Texto del subtítulo 1', { exact: true }).fill(TEXT);
  await page.locator('#style-tab').click();
  await page.locator('#caption-size').fill(String(video.size)); await page.locator('#caption-size').dispatchEvent('change');
  await page.locator('#caption-position').selectOption('middle');
  // Shows the preview at the size of the video and on whole pixels. Otherwise the
  // screenshot crops a fraction of a pixel and browser rounding grows with the scale.
  await page.addStyleTag({ content: `body{width:1440px}.media-stage{position:fixed!important;left:1440px;top:0;width:${video.width}px;height:${video.height}px}.ratio,.toast{display:none}.caption-overlay{outline:0!important}` });
  assert.deepEqual(await page.locator('#screen').boundingBox(), { x: 1440, y: 0, width: video.width, height: video.height });
  return page;
}
async function compare(page, video, font, { preset = 'box', mode = 'phrase', name = font, text = TEXT } = {}) {
  if (await page.locator('.caption-text').inputValue() !== text) {
    await page.locator('#transcript-tab').click(); await page.getByLabel('Texto del subtítulo 1', { exact: true }).fill(text);
    await page.locator('#style-tab').click();
  }
  await page.locator('#caption-font').selectOption(font);
  await page.locator('#caption-mode').selectOption(mode);
  await page.locator('#presets [data-preset=' + preset + ']').click();
  const shot = path.join(output, `${video.name}-${name}.png`), movie = shot.replace('.png', '.mp4');
  await page.mouse.move(5, 5);
  const lines = await page.evaluate(async () => {
    const overlay = document.getElementById('caption-overlay'), style = getComputedStyle(overlay);
    await document.fonts.load(style.fontWeight + ' 24px ' + style.fontFamily); await document.fonts.ready;
    const box = overlay.getBoundingClientRect(), count = Math.round(box.height / parseFloat(style.lineHeight));
    return Array.from({ length: count }, (_, index) => Math.round(box.top - document.getElementById('screen').getBoundingClientRect().top + box.height * (index + .5) / count));
  });
  await page.locator('#screen').screenshot({ path: shot });
  await page.locator('#export-button').click();
  const downloaded = page.waitForEvent('download');
  await page.locator('#export-confirm').click();
  await (await downloaded).saveAs(movie);
  await page.locator('#export-dialog').waitFor({ state: 'hidden' });
  return { líneas: lines.length, ...report(shot, movie, video, name, preset === 'box' && lines) };
}
function report(shot, movie, video, name, box) {
  const images = [shot, movie].map(file => pixels(file, video));
  const [seen, exported] = images.map(data => mask(data, video, TEXT_COLOR)), [a, b] = [bounds(seen, video), bounds(exported, video)];
  const round = value => Math.round(value * 10) / 10, side = (from, to) => Math.max(Math.abs(a[from] - b[from]), Math.abs(a[to] - b[to]));
  const row = {
    video: video.name, caso: name,
    'ancho MP4/vista %': round(100 * (b.right - b.left) / (a.right - a.left)), 'alto MP4/vista': (b.bottom - b.top) + '/' + (a.bottom - a.top),
    'borde x px': side('left', 'right'), 'borde y px': side('top', 'bottom'), 'texto distinto %': round(mismatch(seen, exported, video)),
  };
  if (box) {
    const [back, other] = images.map(data => mask(data, video, BOX_COLOR)), [c, d] = [bounds(back, video), bounds(other, video)];
    row['fondo x px'] = Math.max(Math.abs(c.left - d.left), Math.abs(c.right - d.right));
    row['fondo y px'] = Math.max(Math.abs(c.top - d.top), Math.abs(c.bottom - d.bottom));
    row['fondo distinto %'] = round(mismatch(back, other, video));
    row['fondo por línea px'] = backgroundGap(back, other, video, box);
  }
  return row;
}

let browser;
async function main() {
  const origin = await ready;
  browser = await chromium.launch(browserOptions);
  // One after the other: the second page finds the project of the first one to continue.
  const pages = [];
  for (const video of VIDEOS) pages.push(await open(origin, browser, video));
  const rows = (await Promise.all(VIDEOS.map(async (video, index) => {
    const page = pages[index], rows = [];
    for (const font of fonts) rows.push(await compare(page, video, font));
    for (const [preset, mode] of [['classic', 'phrase'], ['classic', 'karaoke'], ['box', 'karaoke'], ['box', 'word']]) rows.push(await compare(page, video, 'poppins', { preset, mode, name: `poppins-${preset}-${mode}` }));
    rows.push(await compare(page, video, 'poppins', { text: 'Primera línea\n\n  Tercera   línea', name: 'poppins-línea-vacía' }));
    // Bebas Neue is bundled and has the glyphs of both spaces, U+00A0 and U+2003.
    rows.push(await compare(page, video, 'bebasneue', { text: 'Uno\u00a0\u00a0\u00a0\u00a0dos \u2003tres', name: 'espacios-visibles' }));
    return rows;
  }))).flat();
  console.table(rows);
  const wrong = rows.filter(row => Math.abs(row['ancho MP4/vista %'] - 100) > 2 || row['borde x px'] > 5 || row['borde y px'] > 5 || row['texto distinto %'] > 1
    || row['fondo x px'] > 5 || row['fondo y px'] > 5 || row['fondo distinto %'] > 1 || row['fondo por línea px'] > 4);
  assert.deepEqual(wrong, [], 'La vista previa y el MP4 no coinciden');
  assert(rows.some(row => row.líneas > 3), 'El texto de prueba no llegó a partirse en varias líneas');
  console.log(`PASS: vista previa y MP4 iguales en horizontal y vertical con ${fonts.length} fuentes, saltos automáticos, fondo, resaltado y palabra a palabra`);
  if (!windows) console.log('OMITIDO: ' + system.join(', ') + '. Son fuentes de Windows y solo se comprueban en Windows.');
  console.log('Resultados: ' + output);
}
// Copies of the Windows fonts cannot reach the files that CI publishes.
function systemCopies() {
  const names = new Set(require('../ui/assets/fonts/catalog.json').map(font => font.file));
  return fs.readdirSync(output, { recursive: true, withFileTypes: true }).filter(file => /\.tt[cf]$/i.test(file.name) && !names.has(file.name)).map(file => path.join(file.parentPath, file.name));
}
main().then(() => assert.deepEqual(systemCopies(), [], 'Quedaron copias de fuentes del sistema')).catch(async error => { await captureFailure(browser, output, error); console.error(error.stack); process.exitCode = 1; }).finally(async () => {
  if (browser) await browser.close();
  child.once('exit', () => systemCopies().forEach(file => fs.rmSync(file)));
  child.stdin.end(); setTimeout(() => child.kill(), 5000).unref();
});
