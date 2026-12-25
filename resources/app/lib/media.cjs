'use strict';

const os = require('node:os');
const path = require('node:path');
const fs = require('node:fs/promises');
const { spawn } = require('node:child_process');
const { existsSync } = require('node:fs');
const { readWhisper, toAss } = require('./captions.cjs');

const root = path.resolve(__dirname, '..');
const runtimePath = path.join(root, 'runtime', process.platform + '-' + process.arch);
const extension = process.platform === 'win32' ? '.exe' : '';
const ffmpeg = process.env.SUBTEXTO_FFMPEG || bundled('ffmpeg');
const ffprobe = process.env.SUBTEXTO_FFPROBE || bundled('ffprobe');
const whisper = process.env.SUBTEXTO_WHISPER || bundled('whisper-cli');
const model = process.env.SUBTEXTO_MODEL || path.join(root, 'runtime', 'models', 'ggml-base-q5_1.bin');
const threads = String(Math.min(6, Math.max(1, os.availableParallelism() - 1)));

function bundled(name) {
  const bin = path.join(runtimePath, name + extension);
  return existsSync(bin) ? bin : name + extension;
}

function run(command, args, options = {}) {
  return new Promise((resolve, reject) => {
    const child = spawn(command, args, { cwd: options.cwd, signal: options.signal, windowsHide: true });
    const output = [];
    let error = '';
    child.stdout.on('data', (chunk) => {
      if (options.stdout) options.stdout(chunk);
      else output.push(chunk);
    });
    child.stderr.setEncoding('utf8');
    child.stderr.on('data', (chunk) => {
      error = (error + chunk).slice(-6000);
      options.stderr?.(chunk);
    });
    child.once('error', (cause) => {
      if (cause.code === 'ENOENT') {
        reject(new Error('Falta el componente ' + path.basename(command) + '. Comprueba la instalación de Subtexto.'));
      } else {
        reject(cause);
      }
    });
    child.once('close', (code) => {
      if (code === 0) resolve(Buffer.concat(output));
      else reject(new Error(options.message || error.trim() || 'El procesamiento se interrumpió.'));
    });
  });
}

async function probe(file) {
  const args = ['-v', 'error', '-show_streams', '-show_format', '-of', 'json', file];
  const raw = await run(ffprobe, args, { message: 'No se pudo leer el video. Prueba con un archivo MP4, MOV o WebM válido.' });
  const { streams = [], format = {} } = JSON.parse(raw.toString('utf8'));
  const video = streams.find((stream) => stream.codec_type === 'video' && stream.disposition?.attached_pic !== 1);
  const audio = streams.find((stream) => stream.codec_type === 'audio');
  const duration = Number(format.duration || video?.duration);
  if (!video || !Number.isFinite(duration) || duration < 0.1 || !video.width || !video.height) {
    throw new Error('El archivo debe contener un video reproducible.');
  }
  const sideRotation = video.side_data_list?.find((data) => typeof data.rotation === 'number')?.rotation;
  const rotation = Math.abs(Number(sideRotation ?? video.tags?.rotate ?? 0)) % 180;
  const [sarX, sarY] = String(video.sample_aspect_ratio || '1:1').split(':').map(Number);
  const displayWidth = sarX > 0 && sarY > 0 ? Math.round(video.width * sarX / sarY) : video.width;
  return {
    duration, width: rotation === 90 ? video.height : displayWidth, height: rotation === 90 ? displayWidth : video.height,
    hasAudio: Boolean(audio), videoIndex: video.index, audioIndex: audio?.index,
    browserReady: (video.codec_name === 'h264' && video.pix_fmt === 'yuv420p' &&
      wrapIsMov(format) && (!audio || audio.codec_name === 'aac' || audio.codec_name === 'mp3')),
  };
}

function wrapIsMov(format) {
  return String(format.format_name).split(',').includes('mov');
}

const ffmpegArgs = ['-v', 'error', '-nostdin', '-y'];
const audioSync = 'aresample=async=1:first_pts=0';
const even = 'scale=ceil(iw/2)*2:ceil(ih/2)*2';
const audioMap = (media) => media.hasAudio ? ['-map', '0:' + media.audioIndex] : [];

async function createProxy(media, input, output) {
  const args = [
    ...ffmpegArgs, '-i', input, '-map', '0:' + media.videoIndex, ...audioMap(media),
    '-vf', 'scale=w=1280:h=720:force_original_aspect_ratio=decrease:force_divisible_by=2', '-c:v', 'libx264',
    '-crf', '23', '-preset', 'veryfast', '-pix_fmt', 'yuv420p', '-c:a', 'aac', '-movflags', '+faststart', output,
  ];
  return run(ffmpeg, args, { message: 'No se pudo preparar la vista previa de este video.' });
}

async function visualData(media, input, pathToSprite) {
  const { duration, videoIndex } = media;
  const spriteCount = 12;
  const spriteFilter = [
    'fps=fps=' + (spriteCount / duration) + ':start_time=0:round=up',
    'scale=160:90:force_original_aspect_ratio=increase', 'crop=160:90', 'setsar=1', 'tile=' + spriteCount + 'x1:nb_frames=' + spriteCount,
  ].join(',');
  const sampleCount = 1400;
  const peaks = new Float32Array(sampleCount);
  let index = 0;
  const rate = 2000;
  const expectedSamples = Math.max(1, Math.ceil(duration * rate));
  let wave = Promise.resolve();
  if (media.hasAudio) {
    wave = run(ffmpeg, [
      ...ffmpegArgs, '-i', input, '-map', '0:' + media.audioIndex, '-af', audioSync,
      '-ac', '1', '-ar', String(rate), '-f', 's16le', 'pipe:1'
    ], { stdout: (chunk) => {
      for (let offset = 0; offset + 1 < chunk.length; offset += 2) {
        const bucket = Math.min(sampleCount - 1, Math.floor(index++ * sampleCount / expectedSamples));
        peaks[bucket] = Math.max(peaks[bucket], Math.abs(chunk.readInt16LE(offset) / 32768));
      }
    }});
  }
  await Promise.allSettled([
    run(ffmpeg, [
      ...ffmpegArgs, '-i', input, '-map', '0:' + videoIndex, '-an', '-vf', spriteFilter,
      '-vframes', '1', '-q:v', '4', pathToSprite
    ]),
    wave,
  ]);
  const high = Math.max(...peaks, 0.12);
  return { waveform: Array.from(peaks, (peak) => Math.round(1000 * Math.sqrt(peak / high)) / 1000), hasSprite: existsSync(pathToSprite), spriteCount };
}

async function transcribe(media, source, folder, language, job) {
  if (!media.hasAudio) throw new Error('Este video no tiene una pista de audio.');
  if (!existsSync(model)) throw new Error('No se encontró el modelo de voz. Revisa la carpeta runtime/models de Subtexto.');
  const audio = path.join(folder, 'speech.wav');
  job.label = 'Preparando el audio…';
  await run(ffmpeg, [
    ...ffmpegArgs, '-i', source, '-map', '0:' + media.audioIndex, '-af', audioSync,
    '-ac', '1', '-ar', '16000', '-c:a', 'pcm_s16le', audio,
  ], { signal: job.signal, message: 'No se pudo extraer el audio del video.' });
  job.label = 'Reconociendo la voz…';
  job.progress = 2;
  const output = path.join(folder, 'transcript');
  await run(whisper, [
    '-m', model, '-l', language, '-ng', '-t', threads, '-sow', '-ml', '43', '-oj', '-pp', '-of', output, '-f', audio,
  ], {
    signal: job.signal, message: 'Whisper no pudo reconocer la voz de este video.',
    stderr: (chunk) => {
      const found = [...chunk.matchAll(/progress\s*=\s*(\d+)\s*%/g)].at(-1);
      if (found) job.progress = Math.max(2, Math.min(99, Number(found[1])));
    },
  });
  const data = JSON.parse(await fs.readFile(output + '.json', 'utf8'));
  return readWhisper(data, media.duration);
}

async function exportVideo(media, source, folder, captions, style, job) {
  const captionFile = path.join(folder, 'subtitles.ass');
  const output = path.join(folder, 'export.mp4');
  await fs.writeFile(captionFile, toAss(captions, style, media), 'utf8');
  job.label = 'Integrando subtítulos en el video…';
  await run(ffmpeg, [
    ...ffmpegArgs, '-progress', 'pipe:2', '-i', source, '-map', '0:' + media.videoIndex,
    ...audioMap(media), '-vf', even + ',ass=subtitles.ass', '-c:v', 'libx264', '-crf', '19',
    '-preset', 'veryfast', '-pix_fmt', 'yuv420p', '-c:a', 'aac', '-b:a', '192k',
    '-movflags', '+faststart', output,
  ], {
    cwd: folder, signal: job.signal, message: 'No se pudo crear el MP4. Comprueba que hay espacio disponible.',
    stderr: (chunk) => {
      const found = [...chunk.matchAll(/out_time_us=(\d+)/g)].at(-1);
      if (found) job.progress = Math.min(99, Math.round(Number(found[1]) / 10000 / media.duration));
    },
  });
  return output;
}

module.exports = { probe, createProxy, visualData, transcribe, exportVideo };
