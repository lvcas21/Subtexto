'use strict';

const path = require('node:path');
const os = require('node:os');
const fs = require('node:fs/promises');
const { createReadStream, createWriteStream } = require('node:fs');
const { createServer } = require('node:http');
const { randomUUID } = require('node:crypto');
const { Transform } = require('node:stream');
const { pipeline } = require('node:stream/promises');
const { probe, createProxy, visualData, transcribe, exportVideo } = require('./lib/media.cjs');
const { LANGUAGES, normalizeCaptions, normalizeStyle } = require('./lib/captions.cjs');
const { version } = require('./package.json');

const publicFolder = path.join(__dirname, 'public');
const demoFolder = path.join(publicFolder, 'assets');
const UUID = '[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}';
const projectPattern = new RegExp('^/api/projects/(' + UUID + '|demo)(?:/(video|sprite|transcribe|export))?$');
const jobPattern = new RegExp('^/api/jobs/(' + UUID + ')(?:/(download))?$');
const byteLimit = 2_000_000_000;
const jsonLimit = 6_000_000;
const types = {
  '.html': 'text/html; charset=utf-8', '.css': 'text/css; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8', '.png': 'image/png', '.jpg': 'image/jpeg',
  '.svg': 'image/svg+xml', '.webp': 'image/webp', '.mp4': 'video/mp4', '.woff2': 'font/woff2',
  '.json': 'application/json; charset=utf-8', '.txt': 'text/plain; charset=utf-8', '.zip': 'application/zip',
};

class RequestError extends Error {
  constructor(statusCode, message) {
    super(message);
    this.statusCode = statusCode;
  }
}

function cleanName(name) {
  return typeof name === 'string'
    ? name.replace(/[\x00-\x1f<>:"/\\|?*]/g, '_').trim().slice(0, 110)
    : '';
}

function sendJson(response, data, status = 200) {
  response.writeHead(status, { 'Content-Type': types['.json'], 'Cache-Control': 'no-store' });
  response.end(JSON.stringify(data));
}

async function sendFile(request, response, file, type, download) {
  let stats;
  try {
    stats = await fs.stat(file);
  } catch {
    throw new RequestError(404, 'Archivo no disponible.');
  }
  if (!stats.isFile()) throw new RequestError(404, 'Archivo no disponible.');
  const headers = {
    'Content-Type': type || types[path.extname(file)] || 'application/octet-stream',
    'Content-Length': stats.size, 'Accept-Ranges': 'bytes', 'X-Content-Type-Options': 'nosniff',
    'Cache-Control': file.startsWith(demoFolder + path.sep) && !download ? 'public, max-age=3600' : 'no-store',
  };
  if (download) {
    const ascii = download.replace(/[^\x20-\x7e]|["\\]/g, '_');
    const unicode = encodeURIComponent(download).replace(/['()*]/g, (character) => '%' + character.charCodeAt(0).toString(16));
    headers['Content-Disposition'] = 'attachment; filename="' + ascii + '"; filename*=UTF-8\'\'' + unicode;
  }
  let start = 0;
  let end = stats.size - 1;
  let code = 200;
  if (request.headers.range) {
    const match = /^bytes=(\d*)-(\d*)$/.exec(request.headers.range);
    if (match && (match[1] || match[2])) {
      if (match[1]) {
        start = Number(match[1]);
        if (match[2]) end = Math.min(end, Number(match[2]));
      } else {
        start = Math.max(0, stats.size - Number(match[2]));
      }
    }
    if (!match || (!match[1] && !match[2]) || start > end || start >= stats.size) {
      response.writeHead(416, { 'Content-Range': 'bytes */' + stats.size });
      response.end();
      return;
    }
    code = 206;
    headers['Content-Range'] = 'bytes ' + start + '-' + end + '/' + stats.size;
    headers['Content-Length'] = end - start + 1;
  }
  response.writeHead(code, headers);
  if (request.method === 'HEAD' || stats.size === 0) {
    response.end();
    return;
  }
  await pipeline(createReadStream(file, { start, end }), response);
}

function guardSize(length, limit) {
  if (Number(length) > limit) throw new RequestError(413, 'El archivo supera el tamaño admitido.');
}

async function readJson(request) {
  guardSize(request.headers['content-length'], jsonLimit);
  let length = 0;
  const chunks = [];
  for await (const chunk of request) {
    length += chunk.length;
    guardSize(length, jsonLimit);
    chunks.push(chunk);
  }
  try {
    return JSON.parse(Buffer.concat(chunks).toString('utf8'));
  } catch {
    throw new RequestError(400, 'La solicitud no es válida.');
  }
}

async function createStudioServer(options = {}) {
  const storage = options.storage || process.env.SUBTEXTO_DATA || path.join(os.homedir(), '.subtexto');
  const projects = path.join(storage, 'projects');
  const files = path.join(storage, 'jobs');
  await Promise.all([fs.mkdir(projects, { recursive: true }), fs.mkdir(files, { recursive: true })]);
  const jobs = new Map();
  let imports = 0;
  const cleanup = async (folder, age) => {
    const directories = await fs.readdir(folder, { withFileTypes: true });
    await Promise.all(directories.filter((item) => item.isDirectory()).map(async (item) => {
      const directory = path.join(folder, item.name);
      const stats = await fs.stat(directory).catch(() => null);
      if (stats && Date.now() - stats.mtimeMs > age) await fs.rm(directory, { recursive: true, force: true });
    }));
  };
  const sweep = async () => {
    const hour = 60 * 60 * 1000;
    await cleanup(files, 24 * hour);
    for (const [id, job] of jobs) {
      if (job.state !== 'running' && Date.now() - job.created > 24 * hour) jobs.delete(id);
    }
    if (options.preview) await cleanup(projects, 7 * 24 * hour);
  };
  sweep().catch((error) => console.warn(error.message));
  const sweeper = setInterval(() => sweep().catch((error) => console.warn(error.message)), 60 * 60 * 1000).unref();

  async function getProject(id) {
    const directory = id === 'demo' ? demoFolder : path.join(projects, id);
    const manifest = path.join(directory, id === 'demo' ? 'demo.json' : 'project.json');
    const data = await fs.readFile(manifest, 'utf8').then(JSON.parse).catch(() => null);
    if (!data) throw new RequestError(404, 'El video de este proyecto ya no está disponible.');
    return { ...data, directory };
  }

  function publicProject(project) {
    const { directory, source, preview, ...safe } = project;
    return safe;
  }

  async function importProject(request, url) {
    guardSize(request.headers['content-length'], byteLimit);
    if (imports >= 2) throw new RequestError(429, 'Hay videos en proceso. Inténtalo de nuevo en un momento.');
    imports++;
    const id = randomUUID();
    const directory = path.join(projects, id);
    const source = 'source.media';
    const absoluteSource = path.join(directory, source);
    let uploaded = 0;
    try {
      await fs.mkdir(directory);
      await pipeline(request, new Transform({
        transform(chunk, encoding, callback) {
          uploaded += chunk.length;
          if (uploaded > byteLimit) callback(new RequestError(413, 'El tamaño máximo por video es de 2 GB.'));
          else callback(null, chunk);
        },
      }), createWriteStream(absoluteSource));
      const media = await probe(absoluteSource);
      const preview = media.browserReady ? source : 'preview.mp4';
      if (!media.browserReady) await createProxy(media, absoluteSource, path.join(directory, preview));
      const visuals = await visualData(media, absoluteSource, path.join(directory, 'sprite.jpg'));
      const project = { id, name: cleanName(url.searchParams.get('name')) || 'Video', source, preview, ...media, ...visuals };
      await fs.writeFile(path.join(directory, 'project.json'), JSON.stringify(project), 'utf8');
      return project;
    } catch (error) {
      await fs.rm(directory, { recursive: true, force: true });
      throw error;
    } finally {
      imports--;
    }
  }

  async function queueJob(operation, project, body) {
    if ([...jobs.values()].filter((job) => job.state === 'running').length >= 2) {
      throw new RequestError(429, 'El editor está procesando otros archivos. Inténtalo en un momento.');
    }
    if (operation === 'transcribe' && !project.hasAudio) {
      throw new RequestError(400, 'Este video no tiene una pista de audio.');
    }
    const captions = operation === 'export' ? normalizeCaptions(body.captions, project.duration) : null;
    if (operation === 'export' && !captions.length) throw new RequestError(400, 'Agrega al menos un subtítulo antes de exportar.');
    const id = randomUUID();
    const directory = path.join(files, id);
    const controller = new AbortController();
    const job = {
      id, directory, created: Date.now(), controller, signal: controller.signal,
      operation, state: 'running', label: 'Preparando…', progress: null, result: null,
    };
    jobs.set(id, job);
    const source = path.join(project.directory, project.source);
    (async () => {
      try {
        await fs.mkdir(directory);
        if (operation === 'transcribe') {
          const language = LANGUAGES.has(body.language) ? body.language : 'auto';
          job.result = await transcribe(project, source, directory, language, job);
        } else {
          job.output = await exportVideo(project, source, directory, captions, normalizeStyle(body.style), job);
          const base = (cleanName(body.name) || 'Video').replace(/\.[a-z0-9]{2,5}$/i, '');
          job.download = base + ' - subtitulado.mp4';
        }
        job.state = 'done';
        job.progress = 100;
      } catch (error) {
        job.state = controller.signal.aborted ? 'cancelled' : 'failed';
        job.error = controller.signal.aborted ? 'El proceso se canceló.' : error.message;
      } finally {
        if (operation === 'transcribe' || job.state !== 'done') {
          await fs.rm(directory, { recursive: true, force: true }).catch(() => {});
        }
      }
    })();
    return job;
  }

  const server = createServer(async (request, response) => {
    try {
      const url = new URL(request.url, 'http://localhost');
      const method = request.method;
      if (method !== 'GET' && method !== 'HEAD' && request.headers['sec-fetch-site'] === 'cross-site') {
        throw new RequestError(403, 'El editor no acepta esta solicitud externa.');
      }
      if (method === 'GET' && url.pathname === '/api/status') {
        sendJson(response, { ready: true, local: !options.preview, windowsDownload: Boolean(options.download) });
        return;
      }
      if ((method === 'GET' || method === 'HEAD') && url.pathname === '/descargar/windows' && options.download) {
        await sendFile(request, response, options.download, 'application/zip', 'Subtexto-Windows-x64-' + version + '.zip');
        return;
      }
      if (method === 'POST' && url.pathname === '/api/projects') {
        if (request.headers['content-type'] !== 'application/octet-stream') {
          throw new RequestError(415, 'Selecciona un archivo de video.');
        }
        sendJson(response, publicProject(await importProject(request, url)), 201);
        return;
      }
      const projectMatch = url.pathname.match(projectPattern);
      if (projectMatch) {
        const [, id, operation] = projectMatch;
        const project = await getProject(id);
        if (method === 'GET' && !operation) {
          sendJson(response, publicProject(project));
          return;
        }
        if (method === 'GET' || method === 'HEAD') {
          if (operation === 'video') {
            await sendFile(request, response, path.join(project.directory, project.preview), 'video/mp4');
            return;
          }
          if (operation === 'sprite') {
            await sendFile(request, response, path.join(project.directory, id === 'demo' ? 'demo-sprite.jpg' : 'sprite.jpg'), 'image/jpeg');
            return;
          }
        }
        if (method === 'POST' && (operation === 'transcribe' || operation === 'export')) {
          const body = await readJson(request);
          if (!body || typeof body !== 'object') throw new RequestError(400, 'La solicitud no es válida.');
          const job = await queueJob(operation, project, body);
          sendJson(response, { id: job.id }, 202);
          return;
        }
      }
      const jobMatch = url.pathname.match(jobPattern);
      if (jobMatch) {
        const [, id, operation] = jobMatch;
        const job = jobs.get(id);
        if (!job) throw new RequestError(404, 'Este proceso ya no está disponible.');
        if (method === 'DELETE' && !operation) {
          if (job.state === 'running') job.controller.abort();
          sendJson(response, { state: job.state });
          return;
        }
        if (method === 'GET' && !operation) {
          const { state, label, progress, result, error, download } = job;
          sendJson(response, { state, label, progress, result, error, download: Boolean(download) });
          return;
        }
        if ((method === 'GET' || method === 'HEAD') && operation === 'download' && job.state === 'done' && job.output) {
          await sendFile(request, response, job.output, 'video/mp4', job.download);
          return;
        }
      }
      if ((method === 'GET' || method === 'HEAD') && (url.pathname === '/' || /^\/(?:[a-z][\w-]*\.(?:css|js)|assets\/[\w.-]+)$/.test(url.pathname))) {
        const file = path.join(publicFolder, url.pathname === '/' ? 'index.html' : url.pathname.slice(1));
        response.setHeader('Content-Security-Policy', "default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; media-src 'self' blob:; object-src 'none'; base-uri 'none'");
        await sendFile(request, response, file);
        return;
      }
      throw new RequestError(404, 'Ruta no disponible.');
    } catch (error) {
      if (!response.headersSent && !response.destroyed) {
        sendJson(response, { error: error.message || 'Ocurrió un error al procesar el archivo.' }, error.statusCode || 422);
      }
    }
  });
  server.requestTimeout = 0;
  server.on('close', () => {
    clearInterval(sweeper);
    for (const job of jobs.values()) {
      if (job.state === 'running') job.controller.abort();
    }
  });
  return server;
}

module.exports = { createStudioServer };

if (require.main === module) {
  const port = Number(process.env.PORT || 3000);
  const host = process.env.HOST || '127.0.0.1';
  createStudioServer({ preview: host === '0.0.0.0', download: process.env.SUBTEXTO_DOWNLOAD })
    .then((server) => server.listen(port, host, () => console.log('Subtexto listo en el puerto ' + port)))
    .catch((error) => { console.error(error.message); process.exitCode = 1; });
}
