import { DEFAULT_STYLE, FONTS, normalizeStyle, captionWords, hasWordTimings, retimeCaption, visibleWords, trimBounds } from './caption-model.js';
import { nextKeptTime } from './silence-model.js';
import { ProjectSaver, sameCaptions } from './project-save.js';
import { setupLibrary } from './project-library.js';
import { fillCaption, applyCaptionStyle, withPreviewLines } from './caption-lines.js';
import { setupFontPicker, DESIGNS } from './font-picker.js';
import { setupUpdates } from './updates.js';
import { setupActivity } from './activity.js';
import { setupModelPicker } from './model-picker.js';
import { knownModel, transcriptionRequest } from './transcription-model.js';

const icons = {
  folder: '<path d="M3 6a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
  edit: '<path d="m16 4 4 4M4 20l4.2-.9L20 7.3 16.7 4 4.9 15.8z"/>',
  upload: '<path d="M12 15V3m-4 4 4-4 4 4M4 13v6a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-6"/>',
  download: '<path d="M12 3v12m-4-4 4 4 4-4M4 16v3a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-3"/>',
  monitor: '<rect x="3" y="4" width="18" height="13" rx="2"/><path d="M8 21h8m-4-4v4"/>',
  maximize: '<path d="M8 4H4v4m12-4h4v4m0 8v4h-4M4 16v4h4"/>',
  minimize: '<path d="M4 8h4V4m12 4h-4V4m4 12h-4v4M4 16h4v4"/>',
  play: '<path d="M8 5.5v13l10-6.5z" fill="currentColor" stroke-linejoin="round"/>',
  pause: '<path d="M9 5v14m6-14v14" stroke-width="3"/>',
  rewind: '<path d="M4 9a8 8 0 1 1-1 6m1-6V4m0 5h5"/><path d="M14 9h-4v3h2.5a1.5 1.5 0 0 1 0 3H10" stroke-width="1.35"/>',
  forward: '<path d="M20 9a8 8 0 1 0 1 6m-1-6V4m0 5h-5"/><path d="M14 9h-4v3h2.5a1.5 1.5 0 0 1 0 3H10" stroke-width="1.35"/>',
  volume: '<path d="M3 9v6h4l5 4V5L7 9zM16 9a4 4 0 0 1 0 6m3-9a8 8 0 0 1 0 12"/>',
  muted: '<path d="M3 9v6h4l5 4V5L7 9zm13 1 5 5m0-5-5 5"/>',
  captions: '<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M7 10h4m3 0h3m-10 4h2m3 0h5"/>',
  text: '<path d="M4 6h16M4 10h12M4 14h16M4 18h10"/>',
  palette: '<path d="M12 3a9 9 0 1 0 0 18h1.5a2 2 0 0 0 1.5-3.3 1.6 1.6 0 0 1 1.3-2.7h2.2a2.5 2.5 0 0 0 2.5-2.5A9 9 0 0 0 12 3Z"/><path d="M7.5 12h.01m2-4h.01m4-.5h.01m3.5 3h.01" stroke-width="3"/>',
  sparkles: '<path d="M10 2l1.8 5.2L17 9l-5.2 1.8L10 16l-1.8-5.2L3 9l5.2-1.8L10 2Zm8 11 1.1 3.3L22 17.5l-2.9 1.2L18 22l-1.1-3.3-2.9-1.2 2.9-1.2L18 13Z"/>',
  globe: '<circle cx="12" cy="12" r="9"/><path d="M3 12h18m-9-9a16 16 0 0 1 0 18 16 16 0 0 1 0-18Z"/>',
  chevron: '<path d="m6 9 6 6 6-6"/>',
  arrow: '<path d="M4 12h15m-6-5 6 5-6 5"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  minus: '<path d="M5 12h14"/>',
  trash: '<path d="M4 7h16M9 7V4h6v3m3 0-1 13H7L6 7m4 4v5m4-5v5"/>',
  timeline: '<path d="M4 4v16h16M8 7h11M8 12h6m-6 5h9" stroke-linecap="round"/>',
  undo: '<path d="M9 5 4 10l5 5m-5-5h10a6 6 0 0 1 6 6v3"/>',
  redo: '<path d="m15 5 5 5-5 5m5-5H10a6 6 0 0 0-6 6v3"/>',
  fit: '<path d="M4 5v14M20 5v14m-6-3 4-4-4-4m-4 0-4 4 4 4"/>',
  film: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M8 4v16m8-16v16M3 9h5m8 0h5M3 15h5m8 0h5"/>',
  audio: '<path d="M4 10v4m4-7v10m4-14v18m4-14v10m4-7v4"/>',
  keyboard: '<rect x="3" y="6" width="18" height="12" rx="2"/><path d="M7 10h.01m3.3 0h.01m3.3 0h.01m3.3 0h.01M7 14h.01M10 14h7"/>',
  back: '<path d="M20 12H5m6-7-7 7 7 7"/>',
  swap: '<path d="M4 8h15m-4-4 4 4-4 4M20 16H5m4 4-4-4 4-4"/>',
  copy: '<rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2"/>',
  archive: '<rect x="3" y="4" width="18" height="5" rx="1"/><path d="M5 9v9a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V9m-9 4h4"/>',
  close: '<path d="m6 6 12 12M18 6 6 18"/>',
};

function icon(name) {
  return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' + icons[name] + '</svg>';
}

const $ = (id) => document.getElementById(id);
document.querySelectorAll('[data-icon]').forEach((node) => { node.innerHTML = icon(node.dataset.icon); });
const video = $('video');
const overlay = $('caption-overlay');
const overlayText = overlay.querySelector('span > span');
const captionList = $('caption-list');
const timeline = $('timeline-inner');
const timelineScroll = $('timeline-scroll');
const defaultStyle = DEFAULT_STYLE;
for (const [id,font] of Object.entries(FONTS).reverse()) {
  if (!font.file) continue;
  const option = new Option(font.family,id); $('caption-font').prepend(option);
}
const stateKey = 'subtexto-project-v1';
const history = { past: [], future: [] };
const state = {
  project: null, name: '', captions: [], style: { ...defaultStyle }, selected: null, updating:false,
  current: 0, showCaptions: true, language: 'es', model: undefined, zoom: 1, importing: false, replacing: null, outdated: false, generating: null, exporting: null, silencing: null,
};
const silence = { analysisId: null, plan: null, projectId: null };
const transcriptionTasks = new Map();
const transcriptionErrors = new Map(); // By video: replacing it discards its error.
const activity = setupActivity({closed:() => focusView()});
let view = 'projects';
let library = null;
let lastProject = null; // Offered as «Continuar».
let silenceAnimation;
let toastTimer, toastError;
let animation;
let editingText;
let resizingTimeline;
let idSequence = 0;
let overlayKey = '';
let overlayWordNodes = [];
let overlayActiveWord = -1;
let approximateWordTimings = false;
const newId = () => Date.now().toString(36) + '-' + (++idSequence).toString(36);
const clamp = (value, low, high) => Math.min(Math.max(low, value), high);
const duration = () => state.project?.duration || 0;
const sortCaptions = () => state.captions.sort((a, b) => a.start - b.start || a.end - b.end);
const percent = (value) => (duration() ? 100 * value / duration() : 0) + '%';

// `error` can be the failure itself, to withdraw the notice once it is solved.
function notify(message, error = false) {
  toastError = error;
  $('toast').textContent = message;
  $('toast').classList.toggle('error', Boolean(error));
  $('toast').hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { $('toast').hidden = true; }, error ? 6100 : 3300);
}

function timecode(time, decimals = 1) {
  const factor = 10 ** decimals;
  const units = Math.round(Math.max(0, time) * factor);
  const whole = Math.floor(units / factor);
  const base = [Math.floor(whole / 60), whole % 60].map((part) => String(part).padStart(2, '0')).join(':');
  return decimals ? base + '.' + String(units % factor).padStart(decimals, '0') : base;
}

function parseTimecode(value) {
  const text = value.trim().replace(',', '.');
  if (!/^\d+(?::\d{1,2}){0,2}(?:\.\d{1,3})?$/.test(text)) return NaN;
  return text.split(':').map(Number).reduce((total, part) => total * 60 + part, 0);
}

function snapshot() {
  return structuredClone({ captions: state.captions, style: state.style });
}

function editorSnapshot() {
  return {
    id: state.project.id, name: state.name, captions: state.captions, style: state.style,
    language: state.language, model: state.model ?? null, current: state.current, selected: state.selected,
    mediaId: state.project.id, projectId: state.project.projectId,
    storageVersion: 2,
  };
}

let cacheAvailable = true;
const draftKey = projectId => 'subtexto-draft-v2:' + projectId;
const editorUrl = id => '/api/projects/' + encodeURIComponent(id) + '/editor';
function readStored(key) {
  try { return JSON.parse(localStorage.getItem(key)); } catch { return null; }
}
function store(key, value) {
  try { localStorage.setItem(key, JSON.stringify(value)); return true; } catch { return false; }
}
const setApart = (kind, draft) => store('subtexto-' + kind + '-v2:' + draft.projectId + ':' + Date.now(), draft);
// The stored draft that saving this data does not confirm, for example the one of another tab.
function unconfirmedDraft(data) {
  const draft = readStored(draftKey(data.projectId));
  const confirmed = (draft?.writerId ?? null) === (data.writerId ?? null) && !(draft?.sequence > data.sequence);
  // Also when what was saved is exactly its content, for example after recovering it with Undo.
  return draft?.dirty && !confirmed && (data.dirty || !sameContent(draft, data)) ? draft : null;
}
function sameContent(draft, saved) {
  return draft.mediaId === saved.mediaId && draft.name === saved.name && draft.language === saved.language && (draft.model ?? null) === (saved.model ?? null)
    && sameCaptions(draft.captions ?? [], saved.captions ?? [])
    && JSON.stringify(normalizeStyle(draft.style)) === JSON.stringify(normalizeStyle(saved.style));
}
function cacheDraft(data) {
  const other = unconfirmedDraft(data);
  if (other && !(data.dirty && setApart('conflict', other))) {
    if (data.dirty && state.project?.projectId === data.projectId) cacheAvailable = false;
    return;
  }
  try {
    localStorage.setItem(draftKey(data.projectId), JSON.stringify(data));
    if (state.project?.projectId === data.projectId) {
      localStorage.setItem(stateKey, JSON.stringify(data));
      cacheAvailable = true;
    }
  } catch {
    // The disk already has it: without space, a shorter copy or none is better than one still pending.
    if (!data.dirty && !store(draftKey(data.projectId), {...data, writerId:undefined, sequence:undefined})) {
      localStorage.removeItem(draftKey(data.projectId));
      if (readStored(stateKey)?.projectId === data.projectId) localStorage.removeItem(stateKey);
    }
    if (state.project?.projectId === data.projectId) cacheAvailable = false;
  }
}

const saver = new ProjectSaver({
  persist: data => json('/api/projects/' + encodeURIComponent(data.mediaId) + '/editor', {
    method:'PUT', headers:{'Content-Type':'application/json'}, body:JSON.stringify(data),
  }),
  cache: cacheDraft,
  status: (id, status, error) => {
    const applied = appliedResults.get(id);
    if (status === 'saved' && appliedResults.delete(id)) forgetTranscription(id, applied);
    if (status === 'saved' && toastError?.unsaved === id) $('toast').hidden = true;
    if (error) error.unsaved = id;
    if (state.project?.projectId !== id) return;
    // Pressing the button of a notice leaves the field, which saves: until the result, the button stays.
    if (status === 'saving' && ['error', 'conflict'].includes($('save-status').dataset.status)) return;
    renderSaveStatus(error?.status === 409 ? 'conflict' : status);
    if (error) notify(error.message, error);
  },
});

function renderSaveStatus(status) {
  const node = $('save-status');
  // The same notice keeps its button, with its focus and any press already begun.
  if (node.dataset.status === status) return;
  node.dataset.status = status;
  node.classList.toggle('busy', status === 'saving');
  node.classList.toggle('error', status === 'error' || status === 'conflict');
  node.innerHTML = '<span></span> ' + ({saving:'Guardando en disco…',saved:'Cambios guardados',error:'No se pudo guardar. Cambios pendientes',conflict:'El proyecto cambió en el disco. Tu borrador sigue aquí'}[status]);
  if (!['error', 'conflict'].includes(status)) return;
  const retry = document.createElement('button');
  retry.type = 'button'; retry.className = 'button plain';
  if (status === 'conflict') {
    // Saving again would be rejected again: the way out is the version on disk.
    retry.textContent = 'Cargar la versión del disco';
    retry.disabled = loadingDisk;
    retry.addEventListener('click', loadDiskVersion);
    node.append(retry);
    return;
  }
  retry.textContent = 'Reintentar';
  retry.addEventListener('click', async () => {
    renderSaveStatus('saving');
    // The saver reports the result.
    await saver.flush().catch(() => {});
  });
  node.append(retry);
}

function replacingOpenVideo() {
  return state.outdated || Boolean(state.replacing && state.replacing === state.project?.projectId);
}

function save() {
  // While the open video is replaced, and until the new one opens, the old one must not be saved.
  // Outside the editor there is nothing left to save: leaving it already did.
  if (view === 'editor' && state.project && !state.updating && !replacingOpenVideo()) saver.enqueue(editorSnapshot());
}

window.addEventListener('beforeunload', event => {
  if (!cacheAvailable && (saver.pending.size || saver.running)) {
    event.preventDefault();
    event.returnValue = '';
  }
});

function renderButtons() {
  const working = !state.project || state.project.empty || state.importing || state.updating || state.outdated;
  const processing = Boolean(state.generating || state.exporting || state.silencing);
  // The video of the open project is being replaced, or was and is still to be opened: edits would be rejected.
  const replacing = replacingOpenVideo();
  const editor = document.querySelector('.editor-grid');
  editor.inert = replacing;
  editor.setAttribute('aria-busy', String(Boolean(state.importing)));
  $('project-name').disabled = $('rename-project').disabled = replacing;
  $('import-button').querySelector('span').textContent = state.importing === true ? 'Importando…' : 'Importar video';
  $('generate').disabled = working || processing || !state.project.hasAudio;
  $('generate').title = state.project && !state.project.hasAudio ? 'El video no tiene audio' : '';
  $('import-button').disabled = Boolean(state.importing) || processing;
  $('projects-button').disabled = Boolean(leaveBlocked());
  $('projects-button').title = leaveBlocked();
  library?.render();
  $('task-retry').disabled = $('generate').disabled;
  $('export-button').disabled = working || processing || !state.captions.some((caption) => caption.text.trim());
  $('silence-button').disabled = working || processing || !state.project.hasAudio;
  $('silence-button').title = state.project && !state.project.hasAudio ? 'El video no tiene una pista de audio' : 'Detectar y eliminar pausas';
  $('restore-cut').disabled = working || processing;
  $('add-caption').disabled = working || Boolean(state.silencing);
  $('undo').disabled = !history.past.length || Boolean(state.silencing);
  $('redo').disabled = !history.future.length || Boolean(state.silencing);
  $('zoom-out').disabled = state.zoom <= 1;
  $('zoom-in').disabled = state.zoom >= 5;
}

// Work that must finish, or be cancelled, where it started.
function leaveBlocked() {
  if (state.importing === 'restore') return 'Espera a que termine la restauración del video.';
  if (state.importing) return 'Espera a que termine la importación o cancélala para continuar.';
  if (state.exporting) return 'Espera a que termine la exportación o cancélala para continuar.';
  if (state.silencing) return 'Espera a que terminen los cortes o cancélalos para continuar.';
  return state.updating ? 'Subtexto se está actualizando.' : '';
}

function record(previous = snapshot()) {
  history.past.push(previous);
  if (history.past.length > 60) history.past.shift();
  history.future.length = 0;
  renderButtons();
}

// Only the entry of a recovered draft has a `choice`: undoing an edit keeps the language and the model.
function restoreHistory(from, to) {
  if (!from.length) return;
  const prior = from.pop();
  const {choice} = prior;
  to.push(choice ? {...snapshot(), choice:{language:state.language, model:state.model ?? null}} : snapshot());
  state.captions = prior.captions;
  state.style = prior.style;
  if (choice) {
    // As it was: a model of a later version, or none (null). A draft that never chose one has undefined.
    state.language = $('language').value = choice.language ?? state.language;
    if (choice.model !== undefined) state.model = choice.model;
    models.refresh();
  }
  if (!state.captions.some((item) => item.id === state.selected)) state.selected = null;
  renderEditor();
  save();
}

function projectTitle() {
  const title = $('project-name');
  title.value = state.name;
  title.style.setProperty('--project-width', (state.name.length + 1) + 'ch');
}

async function json(url, init) {
  const response = await fetch(url, init).catch(() => { throw new Error('No se pudo conectar con el editor local.'); });
  const body = await response.json().catch(() => ({}));
  if (!response.ok) throw Object.assign(new Error(body.error || 'El editor no pudo completar la solicitud.'), {status:response.status});
  return body;
}

const apiProject = (operation = '') => '/api/projects/' + state.project.id + (operation ? '/' + operation : '');
const post = (url, data) => json(url, {
  method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(data),
});

// Everything that opens or leaves a project runs in order, so that a slow answer
// cannot write the session or the editor after a later one.
let queue = Promise.resolve();
function serialize(task) {
  const result = queue.then(task);
  queue = result.catch(() => {});
  return result;
}

// The only way out of what is being edited: finish the edit, pause, save and wait for the disk.
async function settle() {
  const editing = () => document.activeElement?.matches('input,textarea,select') && document.activeElement.closest('#workspace,.project-top');
  // While the disk answers, the editor is still in use: another edit or playback starts over.
  do {
    if (editing()) document.activeElement.blur();
    // Every edit is already queued; only the playback position may be missing.
    if (!video.paused) { video.pause(); save(); }
    await saver.flush();
  } while (editing() || !video.paused);
}
const transition = enter => serialize(async () => { await settle(); return enter(); });

function focusView() {
  $(view === 'editor' ? 'editor-heading' : 'projects-heading').focus();
}
function showView(name) {
  const entered = view !== name;
  view = name;
  for (const node of document.querySelectorAll('[data-view]')) node.hidden = node.dataset.view !== name;
  document.title = name === 'editor' ? state.name + ' — Subtexto' : 'Proyectos — Subtexto';
  renderButtons();
  if (!entered) return;
  window.scrollTo(0, 0);
  // Hidden views have no size: the timeline is drawn again when it is shown.
  if (name === 'editor') { renderTimeline(); focusView(); models.enter(); }
}

async function goProjects() {
  if (view === 'projects') { window.scrollTo(0, 0); focusView(); return; }
  if (leaveBlocked()) { notify(leaveBlocked(), true); return; }
  try {
    await transition(() => {
      // Another operation may have started while saving.
      if (leaveBlocked()) throw new Error(leaveBlocked());
      if (view === 'projects') return;
      // Only the notice of a failure can remain, and retrying it belongs to the editor.
      activity.finish();
      // The replaced video opens from the list as any other project.
      if (state.outdated) closeProject();
      showView('projects');
      library.show(lastProject?.projectId);
    });
  } catch (error) {
    notify('Sigues en el editor y tus cambios se conservan. ' + error.message, error);
  }
}

function remember({projectId, name}) { lastProject = {projectId, name}; }

function closeProject() {
  video.pause();
  video.removeAttribute('src');
  video.load();
  resetSilenceAnalysis();
  Object.assign(state, {project:null, outdated:false, replacing:null, captions:[], selected:null, name:'', current:0});
  history.past.length = history.future.length = 0;
  delete $('save-status').dataset.projectId;
  renderTask();
  renderEditor();
}

// Whether the editor still holds exactly what this document has on disk. Its revision may
// only move forward from here: otherwise the next save would hide changes of another client.
function holds(document) {
  return !state.outdated && state.project?.id === document.mediaId
    && saver.revisions.get(document.projectId) === document.revision && saver.generations.get(document.projectId) === (document.generation ?? 0);
}

// Opens a project from any view. Must run inside a transition.
async function enterProject(id, options) {
  const {document, draft, kind, message} = await recoverDocument(id, {opening:true, ...options});
  let copied = true;
  if (document.archived || document.deleted) throw Object.assign(new Error('Restaura este proyecto desde Proyectos para abrirlo.'), {unavailable:true});
  // Coming back to the same project keeps its undo history.
  if (draft || !holds(document)) {
    await loadProject(await json('/api/projects/' + encodeURIComponent(document.mediaId)), {document, ready:() => {
      // Until here the draft is still the stored one, so a failed opening can be repeated.
      if (!draft) return;
      copied = setApart(kind, {...draft, projectId:document.projectId});
      if (copied) {
        if (!unconfirmedDraft({...draft, projectId:document.projectId})) localStorage.removeItem(draftKey(document.projectId));
      } else if (draft.mediaId !== document.mediaId || !draft.storageVersion) {
        throw new Error('No se pudo conservar una copia del borrador. Libera espacio e inténtalo de nuevo.');
      } else saver.writerId = crypto.randomUUID(); // Later saves must not pass for the draft that stays stored.
    }});
  }
  if (draft) {
    const undoable = draft.mediaId === document.mediaId;
    if (undoable) history.past.push({captions:structuredClone(draft.captions ?? []).map(caption => ({...caption, id:caption.id || newId()})), style:normalizeStyle(draft.style),
      choice:{language:draft.language, model:draft.model ?? undefined}});
    renderButtons();
    notify(message + (!copied ? ' Con Deshacer recuperas tu borrador. No hay espacio para copiarlo aparte: se conserva el original y se ofrecerá de nuevo al abrir.' : undoable ? ' Con Deshacer recuperas tu borrador.' : ' Se conserva una copia de tu borrador en este equipo.'), true);
  }
  showView('editor');
  offerTranscription();
}
// A retry left from an earlier failure would load an outdated video over later work.
const openProject = id => transition(async () => {
  await enterProject(id);
  if (!state.importing) activity.finish();
});

let loadingDisk = false;
// The draft is kept twice: a copy in the browser and one step of undo.
async function loadDiskVersion() {
  if (loadingDisk) return;
  loadingDisk = true;
  await serialize(async () => {
    const id = state.project?.projectId;
    if (!id || leaveBlocked()) return;
    save();
    if (saver.pending.has(id)) renderSaveStatus('saving');
    // A write on its way would return to the queue after discarding the draft.
    await saver.flush().catch(() => {});
    const draft = saver.discard(id);
    if (!draft) return;
    appliedResults.delete(id); // Not saved: it will be offered again.
    // Nothing else may be edited or saved until the version on disk is open.
    state.replacing = id;
    renderButtons();
    try { await enterProject(id, {conflict:draft}); }
    catch (error) {
      if (error.unavailable) {
        closeProject();
        showView('projects');
        library.show();
      } else {
        state.replacing = null;
        save();
        renderButtons();
      }
      notify(error.message, true);
    }
  }).finally(() => {
    loadingDisk = false;
    const button = $('save-status').querySelector('button');
    if (button) button.disabled = false;
  });
}

async function loadProject(project, {document = null, changes = null, ready = () => {}} = {}) {
  document ??= await json(editorUrl(project.id));
  if (document.archived || document.deleted) throw new Error('Restaura este proyecto desde Proyectos para abrirlo.');
  await post('/api/session', {id:project.id});
  ready();
  saver.register(document);
  const stored = changes ?? (document.mediaId === project.id ? document : null);
  video.pause();
  resetSilenceAnalysis();
  state.project = project;
  state.outdated = false;
  state.replacing = null;
  state.project.projectId = document.projectId;
  remember({projectId:document.projectId, name:document.name});
  renderTask();
  state.name = stored?.name || (project.id === 'demo' ? 'Proyecto de ejemplo' : project.name.replace(/\.[^.]+$/, ''));
  state.captions = (stored?.captions || project.captions || []).map(({ id, start, end, text, words }) => ({ id: id || newId(), start, end, text, ...(words ? { words } : {}) }));
  state.style = normalizeStyle(stored?.style);
  state.language = stored?.language || 'es';
  // As it was saved: a model of a later version is not replaced by Base just by editing here.
  state.model = (stored ?? document).model;
  state.current = clamp(stored?.current ?? project.initialTime ?? 0, 0, duration());
  state.selected = stored?.selected ?? activeCaption(state.current)?.id ?? state.captions[0]?.id ?? null;
  state.zoom = 1;
  state.showCaptions = true;
  history.past.length = 0;
  history.future.length = 0;
  $('language').value = state.language;
  models.reset();
  $('toggle-captions').setAttribute('aria-pressed', 'true');
  $('media-stage').style.setProperty('--ratio', project.width / project.height);
  $('video-ratio').textContent = displayRatio(project.width, project.height);
  $('duration').textContent = timecode(duration());
  $('seek').max = String(duration());
  $('zoom').value = '1';
  rangeFill($('zoom'));
  $('source-label').querySelector('span').textContent = project.id === 'demo' ? 'Clip de ejemplo' : project.name;
  $('film-name').textContent = project.name;
  $('cut-summary').hidden = !project.original || project.original.empty;
  $('cut-summary').querySelector('span').textContent = project.silenceCut ? 'Sin silencios · ' + timecode(project.silenceCut.removedDuration) + ' recortados' : '';
  projectTitle();
  video.poster = project.id === 'demo' ? '/assets/demo-poster.webp' : '';
  const initialTime = state.current;
  if (project.empty) { video.removeAttribute('src'); video.load(); }
  else {
    video.src = apiProject('video');
    video.addEventListener('loadedmetadata', () => seek(initialTime), { once: true });
  }
  timelineScroll.scrollLeft = 0;
  renderEditor();
  renderTimeline();
  updateTime(initialTime);
  if (changes) save();
  else {
    cacheDraft({...editorSnapshot(), revision:document.revision, generation:document.generation ?? 0, writerId:document.writerId, sequence:document.sequence, dirty:false});
    renderSaveStatus('saved');
  }
  $('save-status').dataset.projectId = project.id;
}

const unsavedResults = new Map(); // By project, when the browser cannot store them.
const resultKey = projectId => 'subtexto-transcription-result:' + projectId;
function keepTranscription(logicalId, result) {
  appliedResults.delete(logicalId);
  if (store(resultKey(logicalId), result)) {
    unsavedResults.delete(logicalId);
    knownResults.set(result.projectId, JSON.stringify(result));
  } else unsavedResults.set(logicalId, result);
}
// By video, the last stored result that this window wrote or offered. Any other one belongs to another window.
const knownResults = new Map();
const knownResult = projectId => ({projectId, stored:knownResults.get(projectId)});
function forgetTranscription(logicalId, {projectId, stored}) {
  if (unsavedResults.get(logicalId)?.projectId === projectId) unsavedResults.delete(logicalId);
  if (stored && JSON.stringify(readStored(resultKey(logicalId))) === stored) localStorage.removeItem(resultKey(logicalId));
}
// Applied results stay stored until the disk confirms them. By project, what was known when applying.
const appliedResults = new Map();
function offerTranscription() {
  const id = state.project.projectId;
  try {
    const unsaved = unsavedResults.get(id);
    const pending = unsaved ?? readStored(resultKey(id));
    if (pending?.projectId !== state.project.id) return;
    if (!unsaved) knownResults.set(pending.projectId, JSON.stringify(pending));
    // Already there, but the confirmation of the disk was missed.
    if (sameCaptions(pending.captions, state.captions)) { forgetTranscription(id, knownResult(pending.projectId)); return; }
    if (window.confirm('Hay una transcripción terminada de este proyecto. ¿Reemplazar los subtítulos actuales? Podrás recuperarlos con Deshacer.')) {
      record(); state.captions = pending.captions; state.selected = state.captions[0]?.id ?? null;
      renderEditor(); appliedResults.set(id, knownResult(pending.projectId)); save();
    }
  } catch (error) { notify('No se pudo recuperar la transcripción pendiente. ' + error.message,true); }
}

function displayRatio(width, height) {
  const common = [[16, 9], [9, 16], [1, 1], [4, 3], [3, 4], [4, 5], [21, 9]];
  return common.find(([x, y]) => Math.abs(x / y - width / height) < .018)?.join(':') || width + ' × ' + height;
}

function rangeFill(input) {
  const value = (Number(input.value) - Number(input.min)) / (Number(input.max) - Number(input.min));
  input.style.setProperty('--range', clamp(value || 0, 0, 1) * 100 + '%');
}

function activeCaption(time) {
  let result = null;
  for (const caption of state.captions) {
    if (caption.start > time) break;
    if (caption.text.trim() && time < caption.end) result = caption;
  }
  return result;
}

function renderOverlay(caption = activeCaption(state.current)) {
  const words = caption && state.style.mode !== 'phrase' ? captionWords(caption) : [];
  const activeWord = words.findIndex(word => state.current >= word.start && state.current < word.end);
  const hidden = !state.showCaptions || !caption || (state.style.mode === 'word' && activeWord < 0);
  if (overlay.hidden !== hidden) overlay.hidden = hidden;
  if (hidden) return;
  const text = state.style.mode === 'word' ? words[activeWord].text : caption.text.trim();
  const key = caption.id + ':' + state.style.mode + ':' + text;
  if (overlayKey !== key) {
    overlayKey = key;
    overlayWordNodes = [];
    overlayActiveWord = -1;
    overlayWordNodes = fillCaption(overlayText, text, state.style.mode);
  }
  if (state.style.mode === 'karaoke' && overlayActiveWord !== activeWord) {
    overlayWordNodes[overlayActiveWord]?.classList.remove('active');
    overlayWordNodes[activeWord]?.classList.add('active');
    overlayActiveWord = activeWord;
  }
}

function updateTime(time, track = false) {
  state.current = clamp(time, 0, duration());
  $('current-time').textContent = $('timeline-time').textContent = timecode(state.current);
  $('seek').value = String(state.current);
  rangeFill($('seek'));
  $('playhead').style.setProperty('--left', percent(state.current));
  const active = activeCaption(state.current);
  renderOverlay(active);
  if (track && active && state.selected !== active.id) selectCaption(active.id, false, true);
  if (track && state.zoom > 1) {
    const x = state.current / duration() * timeline.clientWidth;
    if (x > timelineScroll.scrollLeft + timelineScroll.clientWidth - 8 || x < timelineScroll.scrollLeft) {
      timelineScroll.scrollLeft = Math.max(0, x - timelineScroll.clientWidth * .17);
    }
  }
}

function seek(time, track = false) {
  const clamped = clamp(time, 0, duration());
  if (video.readyState >= HTMLMediaElement.HAVE_METADATA && Math.abs(video.currentTime - clamped) > .005) video.currentTime = clamped;
  updateTime(clamped, track);
}

function selectCaption(id, jump = false, scroll = false) {
  state.selected = id;
  [captionList, $('caption-lane')].forEach((container) => {
    const selected = container.querySelector('.selected');
    selected?.classList.remove('selected');
    const target = id && container.querySelector('[data-id="' + id + '"]');
    target?.classList.add('selected');
  });
  const entry = state.captions.find((item) => item.id === id);
  if (jump && entry) {
    const from = state.style.mode === 'word' ? visibleWords(entry)[0]?.start ?? entry.start : entry.start;
    // Media clocks round to microseconds; seek just inside the cue so a selected
    // phrase stays visible after moving it to a fractional timeline position.
    seek(Math.min(entry.end - 0.001, from + 0.001));
  }
  const row = scroll && id ? captionList.querySelector('[data-id="' + id + '"]') : null;
  if (row && !captionList.hidden && captionList.clientHeight) {
    if (row.offsetTop - captionList.offsetTop < captionList.scrollTop ||
        row.offsetTop - captionList.offsetTop + row.offsetHeight > captionList.scrollTop + captionList.clientHeight) {
      row.scrollIntoView({ block: 'nearest' });
    }
  }
}

function safeTiming(entry, field, newValue, input) {
  const value = parseTimecode(newValue);
  const bounds = trimBounds(entry,field,value,duration(),state.project.frameRate);
  const possible = Math.abs(bounds[field] - value) < .00001;
  if (!Number.isFinite(value) || !possible) {
    input.value = timecode(entry[field], 2);
    notify('Ingresa un tiempo válido dentro del video, en formato mm:ss.cc.', true);
    return;
  }
  const revised = clamp(value, 0, duration());
  if (Math.abs(revised - entry[field]) < .005) return;
  record();
  retimeCaption(entry, field === 'start' ? revised : entry.start, field === 'end' ? revised : entry.end);
  sortCaptions();
  renderEditor();
  selectCaption(entry.id, field === 'start', true);
  save();
}

function renderCaptionList() {
  const oldScroll = captionList.scrollTop;
  captionList.replaceChildren();
  $('caption-count').textContent = String(state.captions.length);
  if (!state.captions.length) {
    const placeholder = document.createElement('div');
    placeholder.className = 'empty-captions';
    placeholder.innerHTML = '<i>' + icon('captions') + '</i><strong>Aún no hay subtítulos</strong><p>Genera una transcripción automática o agrega el texto a mano.</p>';
    captionList.append(placeholder);
    return;
  }
  const fragment = document.createDocumentFragment();
  state.captions.forEach((entry, index) => {
    const row = document.createElement('div');
    row.setAttribute('role', 'listitem');
    row.dataset.id = entry.id;
    row.className = 'caption-row' + (state.selected === entry.id ? ' selected' : '');
    const indexLabel = document.createElement('span');
    indexLabel.className = 'caption-index';
    indexLabel.textContent = String(index + 1).padStart(2, '0');
    const fields = document.createElement('div');
    fields.className = 'caption-fields';
    const input = document.createElement('textarea');
    input.className = 'caption-text';
    input.placeholder = 'Escribe el subtítulo…';
    input.setAttribute('aria-label', 'Texto del subtítulo ' + (index + 1));
    input.maxLength = 500;
    input.rows = 1;
    input.value = entry.text;
    input.addEventListener('focus', () => {
      editingText = snapshot();
      if (state.selected !== entry.id) selectCaption(entry.id, true);
    });
    input.addEventListener('input', () => {
      if (entry.text !== input.value) delete entry.words;
      entry.text = input.value;
      resizeText(input);
      const clip = $('caption-lane').querySelector('[data-id="' + entry.id + '"]');
      if (clip) clip.textContent = clip.title = input.value.trim() || 'Subtítulo';
      renderOverlay();
      renderButtons();
      save();
    });
    input.addEventListener('blur', () => {
      const before = editingText?.captions.find((caption) => caption.id === entry.id);
      if (before && entry.text !== before.text) {
        record(editingText);
        save();
      }
      editingText = null;
      approximateWordTimings = state.captions.some(caption => caption.text.trim() && !hasWordTimings(caption));
      renderStyle();
    });
    const times = document.createElement('div');
    times.className = 'times';
    for (const field of ['start', 'end']) {
      if (field === 'end') {
        const arrow = document.createElement('i');
        arrow.innerHTML = icon('arrow');
        times.append(arrow);
      }
      const time = document.createElement('input');
      time.value = timecode(entry[field], 2);
      time.setAttribute('aria-label', (field === 'start' ? 'Inicio' : 'Fin') + ' del subtítulo ' + (index + 1));
      time.spellcheck = false;
      time.addEventListener('change', () => safeTiming(entry, field, time.value, time));
      time.addEventListener('keydown', (event) => { if (event.key === 'Enter') time.blur(); });
      times.append(time);
    }
    fields.append(input, times);
    const remove = document.createElement('button');
    remove.type = 'button';
    remove.className = 'icon-btn caption-delete';
    remove.title = 'Eliminar subtítulo';
    remove.setAttribute('aria-label', 'Eliminar subtítulo ' + (index + 1));
    remove.innerHTML = '<i>' + icon('trash') + '</i>';
    remove.addEventListener('click', () => {
      record();
      state.captions = state.captions.filter((caption) => caption.id !== entry.id);
      if (state.selected === entry.id) state.selected = state.captions[index]?.id ?? state.captions[index - 1]?.id ?? null;
      renderEditor();
      save();
    });
    row.addEventListener('click', (event) => {
      if (!event.target.closest('textarea,input,button')) {
        selectCaption(entry.id, true);
        save();
      }
    });
    row.append(indexLabel, fields, remove);
    fragment.append(row);
  });
  captionList.append(fragment);
  captionList.scrollTop = oldScroll;
}

function resizeText(input) {
  if (!input.clientWidth) return;
  input.style.height = '17px';
  input.style.height = Math.min(72, input.scrollHeight) + 'px';
}

function renderStyle() {
  const style = state.style;
  applyCaptionStyle(overlay, style);
  $('presets').querySelectorAll('[data-preset]').forEach((button) => button.setAttribute('aria-pressed', String(button.dataset.preset === style.preset)));
  $('presets').querySelectorAll('[data-design]').forEach(button => {
    const design=DESIGNS.find(item=>item.id===button.dataset.design);
    button.setAttribute('aria-pressed',String(Object.entries(design.style).every(([key,value])=>style[key]===value)));
  });
  $('caption-size').value = String(style.size);
  $('size-value').textContent = String(style.size) + '%';
  rangeFill($('caption-size'));
  $('caption-position').value = style.position;
  $('caption-x').value = String(Math.round(style.x * 10) / 10);
  $('caption-y').value = String(Math.round(style.y * 10) / 10);
  $('caption-font').value = style.font;
  $('caption-mode').value = style.mode;
  $('caption-highlight').value = style.highlight;
  $('highlight-setting').hidden = style.mode !== 'karaoke';
  $('word-timing-hint').hidden = style.mode === 'phrase' || !approximateWordTimings;
}

function renderEditor() {
  approximateWordTimings = state.captions.some(caption => caption.text.trim() && !hasWordTimings(caption));
  renderCaptionList();
  renderClips();
  renderStyle();
  renderOverlay();
  renderButtons();
}

function drawWave() {
  const canvas = $('waveform');
  const rect = canvas.getBoundingClientRect();
  const zoom = window.devicePixelRatio || 1;
  const width = Math.min(14000, Math.round(rect.width * zoom));
  const height = Math.round(rect.height * zoom);
  if (!width || !height) return;
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext('2d');
  const peaks = state.project?.waveform || [];
  const mid = height / 2;
  const step = Math.max(2, Math.round(2.5 * zoom));
  const bars = Math.floor(width / step);
  ctx.fillStyle = '#7260ad48';
  ctx.fillRect(0, mid, width, 1);
  ctx.fillStyle = '#a183e8';
  for (let bar = 0; bar < bars && peaks.length; bar++) {
    const start = Math.floor(peaks.length * bar / bars);
    const end = Math.max(start + 1, Math.floor(peaks.length * (bar + 1) / bars));
    let peak = 0;
    for (let i = start; i < end; i++) peak = Math.max(peak, peaks[i]);
    const value = Math.max(zoom * .65, peak * height * .93);
    ctx.fillRect(bar * step, mid - value / 2, Math.max(1, Math.floor(step * .48)), value);
  }
}

function renderRuler() {
  const ruler = $('ruler');
  ruler.replaceChildren();
  if (!duration()) return;
  const target = duration() / Math.max(1, Math.floor(timeline.clientWidth / 106));
  const scale = 10 ** Math.floor(Math.log10(target));
  const step = [1, 2, 2.5, 5, 10].map((item) => item * scale).find((item) => item >= target) || scale * 10;
  const subdivision = step / 5;
  $('caption-lane').style.setProperty('--grid', percent(step));
  for (let count = 0; count * subdivision < duration() - .009; count++) {
    const tick = document.createElement('div');
    const major = count % 5 === 0;
    const time = count * subdivision;
    tick.className = 'tick' + (major ? ' major' : '');
    tick.style.setProperty('--left', percent(time));
    if (major) {
      const label = document.createElement('span');
      label.textContent = timecode(time, step < 1 || step % 1 ? 1 : 0);
      tick.append(label);
    }
    ruler.append(tick);
  }
  const last = document.createElement('div');
  last.className = 'tick major end';
  last.style.setProperty('--left', '100%');
  const label = document.createElement('span');
  label.textContent = timecode(duration(), duration() % 1 ? 1 : 0);
  last.append(label);
  ruler.append(last);
}

function renderFilm() {
  const film = $('filmstrip');
  film.replaceChildren();
  if (!state.project) return;
  const count = state.project.spriteCount || 12;
  const repeats = Math.max(1, Math.round(timeline.clientWidth / 850));
  for (let index = 0; index < count * repeats; index++) {
    const frame = document.createElement('div');
    frame.className = 'film-frame';
    if (state.project.hasSprite) {
      frame.style.backgroundImage = 'url("' + apiProject('sprite') + '")';
      frame.style.backgroundSize = (count * 100) + '% auto';
      frame.style.backgroundPosition = (100 * Math.floor(index / repeats) / (count - 1)) + '% 47%';
    } else if (state.project.id === 'demo') {
      frame.style.backgroundImage = 'url("/assets/demo-poster.webp")';
      frame.style.backgroundSize = 'cover';
    }
    film.append(frame);
  }
}

function renderTimeline() {
  timeline.style.width = state.zoom * 100 + '%';
  renderRuler();
  renderFilm();
  drawWave();
  $('playhead').style.setProperty('--left', percent(state.current));
}

function renderClips() {
  const lane = $('caption-lane');
  lane.replaceChildren();
  for (const [index, entry] of state.captions.entries()) {
    const clip = document.createElement('div');
    clip.setAttribute('role','group');
    clip.dataset.id = entry.id;
    clip.className = 'timeline-clip' + (entry.id === state.selected ? ' selected' : '');
    clip.title = entry.text.trim() || 'Subtítulo';
    const label = document.createElement('button'); label.type = 'button'; label.className = 'clip-label'; label.textContent = clip.title;
    clip.append(label);
    clip.style.setProperty('--left', percent(entry.start));
    clip.style.setProperty('--width', percent(entry.end - entry.start));
    clip.setAttribute('aria-label', 'Ir al subtítulo ' + (index + 1) + ', ' + timecode(entry.start, 2));
    label.setAttribute('aria-label',clip.getAttribute('aria-label'));
    let suppressClick = false;
    clip.addEventListener('click', event => {
      if (suppressClick || event.target.closest('[data-edge]')) return;
      selectCaption(entry.id, true, true); save();
    });
    for (const edge of ['start','end']) {
      const handle = document.createElement('button'); handle.type = 'button'; handle.className = 'clip-edge'; handle.dataset.edge = edge;
      handle.setAttribute('aria-label',(edge === 'start' ? 'Inicio' : 'Final') + ' del subtítulo ' + (index + 1));
      handle.title = 'Arrastra para recortar. Flechas: un fotograma; Mayús: 0,1 segundos.';
      handle.addEventListener('keydown', event => {
        if (!['ArrowLeft','ArrowRight'].includes(event.key)) return;
        event.preventDefault(); event.stopPropagation();
        const step = event.shiftKey ? 0.1 : 1 / Math.max(1,state.project.frameRate || 30);
        const next = trimBounds(entry,edge,entry[edge] + (event.key === 'ArrowRight' ? step : -step),duration(),state.project.frameRate);
        if (Math.abs(next[edge] - entry[edge]) < .000001) return;
        record(); retimeCaption(entry,next.start,next.end); state.selected = entry.id; sortCaptions(); renderEditor(); seek(edge === 'start' ? entry.start + .001 : entry.end - .001); save();
        $('caption-lane').querySelector('[data-id="' + entry.id + '"] [data-edge="' + edge + '"]')?.focus({preventScroll:true});
      });
      clip.append(handle);
    }
    clip.addEventListener('pointerdown', (event) => {
      if (event.button !== 0) return;
      const pointer = event.pointerId;
      const initialX = event.clientX;
      const initialScroll = timelineScroll.scrollLeft;
      const edge = event.target.closest('[data-edge]')?.dataset.edge;
      const original = structuredClone(entry);
      const previous = snapshot();
      const initialTime = state.current;
      const length = entry.end - entry.start;
      video.pause();
      state.selected = entry.id;
      clip.classList.add('selected');
      let moved = false;
      clip.setPointerCapture(pointer);
      const move = (update) => {
        if (update.pointerId !== pointer) return;
        if (Math.abs(update.clientX - initialX) < 4 && !moved) return;
        moved = true;
        const delta = (update.clientX - initialX + timelineScroll.scrollLeft - initialScroll) / timeline.clientWidth * duration();
        const start = clamp(original.start + delta,0,duration() - length);
        const next = edge ? trimBounds(original,edge,original[edge] + delta,duration(),state.project.frameRate) : {start,end:start + length};
        Object.assign(entry,structuredClone(original));
        retimeCaption(entry,next.start,next.end);
        clip.style.setProperty('--left',percent(entry.start));
        clip.style.setProperty('--width',percent(entry.end - entry.start));
        clip.title = timecode(entry.start,2) + ' – ' + timecode(entry.end,2);
        label.textContent = clip.title;
        seek(edge === 'end' ? entry.end - .001 : entry.start + .001);
      };
      const finish = (done) => {
        if (done.pointerId !== pointer) return;
        clip.removeEventListener('pointermove', move);
        clip.removeEventListener('pointerup', finish);
        clip.removeEventListener('pointercancel', finish);
        clip.removeEventListener('lostpointercapture',finish);
        if (!moved) { selectCaption(entry.id,!edge,true); save(); return; }
        if (moved) { suppressClick = true; setTimeout(() => { suppressClick = false; },0); }
        const changed = Math.abs(original.start - entry.start) > .000001 || Math.abs(original.end - entry.end) > .000001;
        if (!moved || done.type !== 'pointerup' || !changed) {
          Object.assign(entry,original); renderEditor(); seek(initialTime);
          return;
        }
        record(previous);
        sortCaptions();
        state.selected = entry.id;
        renderEditor();
        selectCaption(entry.id, false, true);
        save();
      };
      clip.addEventListener('pointermove', move);
      clip.addEventListener('pointerup', finish);
      clip.addEventListener('pointercancel', finish);
      clip.addEventListener('lostpointercapture',finish);
    });
    lane.append(clip);
  }
}

function setZoom(value) {
  const oldZoom = state.zoom;
  state.zoom = clamp(Number(value), 1, 5);
  $('zoom').value = String(state.zoom);
  rangeFill($('zoom'));
  const position = (timelineScroll.scrollLeft + timelineScroll.clientWidth / 2) / Math.max(1, timeline.clientWidth);
  renderTimeline();
  if (oldZoom !== state.zoom) timelineScroll.scrollLeft = position * timeline.clientWidth - timelineScroll.clientWidth / 2;
  renderButtons();
}

function togglePlayback() {
  if (!state.project) return;
  if (video.paused) {
    if (video.ended) seek(0);
    video.play().catch(() => notify('No se pudo reproducir el video.', true));
  } else video.pause();
}

function playbackLoop() {
  updateTime(video.currentTime, true);
  if (!video.paused) animation = requestAnimationFrame(playbackLoop);
}

video.addEventListener('play', () => {
  $('play').innerHTML = '<i>' + icon('pause') + '</i>';
  $('play').setAttribute('aria-label', 'Pausar');
  $('play').title = 'Pausar (Espacio)';
  cancelAnimationFrame(animation);
  playbackLoop();
});
video.addEventListener('pause', () => {
  $('play').innerHTML = '<i>' + icon('play') + '</i>';
  $('play').setAttribute('aria-label', 'Reproducir');
  $('play').title = 'Reproducir (Espacio)';
  cancelAnimationFrame(animation);
  save();
});
video.addEventListener('error', () => notify('No se pudo cargar la vista previa del video.', true));
video.addEventListener('seeked', () => updateTime(video.currentTime));
video.addEventListener('ended', () => updateTime(duration()));
video.addEventListener('click', togglePlayback);
$('play').addEventListener('click', togglePlayback);
$('rewind').addEventListener('click', () => { seek(state.current - 5, true); save(); });
$('forward').addEventListener('click', () => { seek(state.current + 5, true); save(); });
$('seek').addEventListener('input', (event) => seek(Number(event.target.value), true));
$('seek').addEventListener('change', save);
$('mute').addEventListener('click', () => {
  video.muted = !video.muted;
  $('mute').innerHTML = '<i>' + icon(video.muted ? 'muted' : 'volume') + '</i>';
  $('mute').title = video.muted ? 'Activar sonido' : 'Silenciar';
  $('mute').setAttribute('aria-label', $('mute').title);
});
$('toggle-captions').addEventListener('click', () => {
  state.showCaptions = !state.showCaptions;
  $('toggle-captions').setAttribute('aria-pressed', String(state.showCaptions));
  renderOverlay();
});
$('fullscreen').addEventListener('click', async () => {
  try {
    if (document.fullscreenElement) await document.exitFullscreen();
    else await $('media-stage').requestFullscreen();
  } catch {
    notify('La pantalla completa no está disponible.', true);
  }
});

timeline.addEventListener('pointerdown', (event) => {
  if (event.button !== 0 || event.target.closest('button') || !duration()) return;
  const move = (position) => {
    const rect = timeline.getBoundingClientRect();
    seek((position.clientX - rect.left) / rect.width * duration(), true);
  };
  move(event);
  timeline.setPointerCapture(event.pointerId);
  timeline.addEventListener('pointermove', move);
  const finish = () => {
    timeline.removeEventListener('pointermove', move);
    timeline.removeEventListener('pointerup', finish);
    timeline.removeEventListener('pointercancel', finish);
    save();
  };
  timeline.addEventListener('pointerup', finish);
  timeline.addEventListener('pointercancel', finish);
});

const resizeObserver = new ResizeObserver(() => {
  cancelAnimationFrame(resizingTimeline);
  resizingTimeline = requestAnimationFrame(() => renderTimeline());
});
resizeObserver.observe(timelineScroll);
$('zoom').addEventListener('input', (event) => setZoom(event.target.value));
$('zoom-out').addEventListener('click', () => setZoom(state.zoom - .5));
$('zoom-in').addEventListener('click', () => setZoom(state.zoom + .5));
$('fit-timeline').addEventListener('click', () => setZoom(1));
$('undo').addEventListener('click', () => restoreHistory(history.past, history.future));
$('redo').addEventListener('click', () => restoreHistory(history.future, history.past));

function setTab(style) {
  $('transcript-tab').classList.toggle('active', !style);
  $('style-tab').classList.toggle('active', style);
  $('transcript-tab').setAttribute('aria-selected', String(!style));
  $('style-tab').setAttribute('aria-selected', String(style));
  $('transcript-panel').hidden = style;
  $('style-panel').hidden = !style;
  if (style) renderStyle();
}

$('transcript-tab').addEventListener('click', () => setTab(false));
$('style-tab').addEventListener('click', () => setTab(true));
$('rename-project').addEventListener('click', () => { $('project-name').focus(); $('project-name').select(); });
$('project-name').addEventListener('change', (event) => {
  state.name = event.target.value.trim() || 'Proyecto de subtítulos';
  projectTitle();
  remember({projectId:state.project.projectId, name:state.name});
  document.title = state.name + ' — Subtexto';
  save();
});
$('project-name').addEventListener('keydown', (event) => { if (event.key === 'Enter') event.target.blur(); });
$('language').addEventListener('change', (event) => { state.language = event.target.value; save(); });
const models = setupModelPicker({
  request:json, icon, notify,
  active:() => view === 'editor',
  getModel:() => state.model,
  setModel:id => { state.model = id; save(); },
});

function patchStyle(patch) {
  if (Object.entries(patch).every(([key, value]) => state.style[key] === value)) return;
  record();
  Object.assign(state.style, patch);
  renderStyle();
  renderOverlay();
  save();
}

$('presets').addEventListener('click', (event) => {
  const button = event.target.closest('[data-preset]');
  if (button) patchStyle({ preset: button.dataset.preset });
});
$('caption-position').addEventListener('change', (event) => {
  const position = event.target.value;
  if (position !== 'custom') patchStyle({ position, x: 50, y: { top: 12, middle: 50, bottom: 88 }[position] });
});
for (const field of ['x', 'y']) $('caption-' + field).addEventListener('change', event => {
  const value = event.target.valueAsNumber;
  if (Number.isFinite(value)) patchStyle({ [field]: clamp(value, 0, 100), position: 'custom' });
  else renderStyle();
});
$('caption-font').addEventListener('change', event => patchStyle({ font: event.target.value }));
$('caption-mode').addEventListener('change', event => patchStyle({ mode: event.target.value }));
$('caption-highlight').addEventListener('input', event => overlay.style.setProperty('--caption-highlight', event.target.value));
$('caption-highlight').addEventListener('change', event => patchStyle({ highlight: event.target.value }));
$('caption-size').addEventListener('input', (event) => {
  $('size-value').textContent = event.target.value + '%';
  rangeFill(event.target);
  overlay.style.setProperty('--caption-size', event.target.value);
});
$('caption-size').addEventListener('change', (event) => patchStyle({ size: Number(event.target.value) }));
$('reset-style').addEventListener('click', () => patchStyle(defaultStyle));

overlay.addEventListener('pointerdown', event => {
  if (event.button !== 0) return;
  event.preventDefault();
  event.stopPropagation();
  video.pause();
  overlay.focus({ preventScroll: true });
  const before = snapshot();
  const rect = $('screen').getBoundingClientRect();
  const box = overlay.getBoundingClientRect();
  const initial = { x: event.clientX, y: event.clientY };
  const halfWidth = Math.min(50, box.width / rect.width * 50);
  const halfHeight = Math.min(50, box.height / rect.height * 50);
  let moved = false;
  overlay.setPointerCapture(event.pointerId);
  overlay.classList.add('dragging');
  const move = update => {
    if (!moved && Math.hypot(update.clientX - initial.x, update.clientY - initial.y) < 3) return;
    moved = true;
    state.style.x = clamp(before.style.x + (update.clientX - initial.x) / rect.width * 100, halfWidth, 100 - halfWidth);
    state.style.y = clamp(before.style.y + (update.clientY - initial.y) / rect.height * 100, halfHeight, 100 - halfHeight);
    state.style.position = 'custom';
    renderStyle();
  };
  const finish = done => {
    overlay.removeEventListener('pointermove', move);
    overlay.removeEventListener('pointerup', finish);
    overlay.removeEventListener('pointercancel', finish);
    overlay.removeEventListener('lostpointercapture', finish);
    overlay.classList.remove('dragging');
    if (done.type === 'pointercancel' || done.type === 'lostpointercapture') state.style = before.style;
    else if (moved) record(before);
    renderStyle();
    save();
  };
  overlay.addEventListener('pointermove', move);
  overlay.addEventListener('pointerup', finish);
  overlay.addEventListener('pointercancel', finish);
  overlay.addEventListener('lostpointercapture', finish);
});
overlay.addEventListener('keydown', event => {
  const offset = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[event.key];
  if (!offset) return;
  event.preventDefault();
  event.stopPropagation();
  const step = event.shiftKey ? 5 : 0.5;
  patchStyle({ position: 'custom', x: clamp(state.style.x + offset[0] * step, 0, 100), y: clamp(state.style.y + offset[1] * step, 0, 100) });
});

$('add-caption').addEventListener('click', () => {
  if (!duration()) return;
  record();
  const start = Math.min(state.current, duration() - .12);
  const end = Math.min(start + 2, duration());
  const entry = { id: newId(), start, end, text: '' };
  state.captions.push(entry);
  sortCaptions();
  state.selected = entry.id;
  renderEditor();
  selectCaption(entry.id, true, true);
  captionList.querySelector('[data-id="' + entry.id + '"] textarea')?.focus({ preventScroll: true });
  save();
});

function upload(file, progress, target, operation) {
  return new Promise((resolve, reject) => {
    const request = new XMLHttpRequest();
    const query = new URLSearchParams({name:file.name, importId:operation.id});
    operation.request = request;
    request.addEventListener('loadend', () => { operation.request = null; });
    if (target) { query.set('projectId',target.projectId); query.set('revision',target.revision); query.set('mode',target.mode); }
    request.open('POST', '/api/projects?' + query);
    request.setRequestHeader('Content-Type', 'application/octet-stream');
    request.responseType = 'json';
    request.upload.addEventListener('progress', (event) => {
      if (event.lengthComputable) progress(event.loaded / event.total * 100);
    });
    request.upload.addEventListener('load', () => followImport(operation));
    request.addEventListener('load', () => {
      if (request.status >= 200 && request.status < 300 && request.response) resolve(request.response);
      else reject(new Error(request.response?.error || 'No se pudo importar el video.'));
    });
    request.addEventListener('error', () => reject(new Error('La transferencia del video se interrumpió.')));
    request.addEventListener('abort', () => reject(new Error('La importación se canceló.')));
    request.send(file);
  });
}

// After the transfer, the server reports each stage and its real progress.
async function followImport(operation) {
  while (operation.request) {
    const view = await json('/api/imports/' + operation.id).catch(() => null);
    if (view && operation.request && !operation.cancelled) {
      activity.update({stage:view.label, progress:view.progress, cancellable:view.state === 'running'});
    }
    await delay(420);
  }
}

async function cancelImport(operation) {
  operation.cancelled = true;
  while (operation.request) {
    const answer = await json('/api/imports/' + operation.id, {method:'DELETE'}).catch(() => null);
    if (answer?.cancelled) { operation.request?.abort(); return; }
    // Already being saved: it finishes and opens as usual.
    if (answer) { operation.cancelled = false; return; }
    await delay(200);
  }
}

let importTarget = null;
let showUnopened = null;
// Where the focus returns if an import started from this control is cancelled.
function focusReturn(node) {
  return ['import-button', 'library-import'].includes(node?.id) ? () => node.focus() : null;
}
async function importVideo(file, {target = null, imported = null, origin = null} = {}) {
  if (!file) return;
  if (state.importing || state.exporting || state.silencing || state.updating || library.working()) {
    notify('Espera a que termine la operación en curso antes de importar un video.', true);
    return;
  }
  if (target && transcriptionTasks.has(target.projectId)) {
    notify('Espera a que termine la transcripción de ese proyecto antes de cambiar su video.', true);
    return;
  }
  if (!file.size || file.size > 2_000_000_000) {
    notify('Selecciona un video de hasta 2 GB.', true);
    return;
  }
  document.querySelectorAll('dialog[open]').forEach(dialog => dialog.close());
  const operation = {id:crypto.randomUUID(), cancelled:false, request:null};
  let project = imported;
  state.importing = true;
  state.replacing = target?.projectId ?? null;
  video.pause();
  origin ??= focusReturn(document.activeElement);
  const focused = Boolean(origin) || $('activity').contains(document.activeElement);
  activity.start({title:file.name, stage:'Guardando los cambios pendientes…', cancel:project ? null : () => cancelImport(operation)});
  if (focused && !project) $('activity-cancel').focus();
  renderButtons();
  let restoreFocus = false;
  try {
    await transition(() => {});
    if (!project) {
      if (target) target.revision = (await serialize(() => prepareProject(target.projectId))).document.revision;
      if (operation.cancelled) throw new Error('La importación se canceló.');
      activity.update({stage:'Copiando el video…', progress:0});
      project = await upload(file, value => {
        if (!operation.cancelled) activity.update({stage:'Copiando el video…', progress:value});
      }, target, operation);
      operation.cancelled = false;
      if (target && target.projectId === state.project?.projectId) {
        // The editor explains why it stays locked; from Proyectos there is nothing to lock.
        if (view === 'editor') state.outdated = true;
        else closeProject();
      }
    }
    activity.update({stage:'Abriendo el proyecto…', cancellable:false});
    const from = view;
    await transition(() => enterProject(project.id));
    setTab(false);
    restoreFocus = activity.finish() && from === view;
    notify(project.hasAudio ? 'Video importado. Ya puedes generar subtítulos.' : 'Video importado. Puedes agregar subtítulos manualmente.');
  } catch (error) {
    if (operation.cancelled) {
      if (state.outdated) showUnopened();
      else restoreFocus = activity.finish();
      notify('Importación cancelada.');
    } else {
      const reason = (project ? 'El video se importó, pero no se pudo abrir. ' : '') + error.message;
      const show = () => activity.fail(reason + (state.outdated ? ' Reinténtalo o abre un proyecto desde Proyectos.' : ''), () => importVideo(file, {target, imported:project, origin}), {closable:!state.outdated});
      show();
      // Cancelling a later import must bring back the notice that explains the lock.
      if (state.outdated && target && target.projectId === state.project?.projectId) {
        showUnopened = () => { activity.start({title:file.name, stage:reason}); show(); };
      }
    }
  } finally {
    state.importing = false;
    state.replacing = null;
    save();
    renderButtons();
    if (restoreFocus) (origin ?? (view === 'editor' ? () => $('import-button').focus() : focusView))();
    if (view === 'projects') library.load();
  }
}

let importOrigin = null;
function chooseVideo(target, origin = null) {
  importTarget = target;
  importOrigin = origin;
  $('video-input').click();
}
$('import-button').addEventListener('click', () => chooseVideo(state.project?.empty ? {projectId:state.project.projectId, mode:'replace'} : null));
$('video-input').addEventListener('change', (event) => {
  const file = event.target.files[0];
  event.target.value = '';
  const target = importTarget, origin = importOrigin;
  importTarget = importOrigin = null;
  importVideo(file, {target, origin});
});
let dragDepth = 0;
document.addEventListener('dragenter', (event) => {
  if (!event.dataTransfer?.types.includes('Files')) return;
  event.preventDefault();
  dragDepth++;
  $('drop-overlay').hidden = false;
});
document.addEventListener('dragover', (event) => {
  if (!event.dataTransfer?.types.includes('Files')) return;
  event.preventDefault();
  event.dataTransfer.dropEffect = state.importing ? 'none' : 'copy';
});
document.addEventListener('dragleave', (event) => {
  if (!event.dataTransfer?.types.includes('Files')) return;
  dragDepth = Math.max(0, dragDepth - 1);
  if (!dragDepth) $('drop-overlay').hidden = true;
});
document.addEventListener('drop', (event) => {
  if (!event.dataTransfer?.types.includes('Files')) return;
  event.preventDefault();
  dragDepth = 0;
  $('drop-overlay').hidden = true;
  importVideo(event.dataTransfer.files[0]);
});

function delay(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function updateProgress(bar, progress) {
  if (typeof progress === 'number') bar.value = progress;
  else bar.removeAttribute('value');
}

async function waitForJob(id, onProgress) {
  for (;;) {
    const job = await json('/api/jobs/' + id);
    if (job.state === 'done') return job;
    if (job.state === 'cancelled') return null;
    if (job.state === 'failed') throw new Error(job.error || 'El proceso no pudo terminar.');
    onProgress(job);
    await delay(420);
  }
}

function setText(node, text) {
  if (node.textContent !== text) node.textContent = text;
}

// Shows the recognition of the open project, also after switching projects.
function renderTask() {
  const id = state.project?.projectId;
  const task = transcriptionTasks.get(id);
  const failure = task ? null : transcriptionErrors.get(state.project?.id);
  state.generating = task ? task.id ?? true : null;
  $('task-progress').hidden = !task && !failure;
  $('task-progress').classList.toggle('error', Boolean(failure));
  setText($('task-label'), task?.label ?? failure ?? '');
  $('task-bar').hidden = !task;
  updateProgress($('task-bar'), task?.progress);
  $('task-retry').hidden = !failure;
  const label = failure ? 'Cerrar aviso' : 'Cancelar reconocimiento';
  $('cancel-task').title = label;
  $('cancel-task').setAttribute('aria-label', label);
  $('cancel-task').disabled = Boolean(task && (!task.id || task.cancelling));
  captionList.setAttribute('aria-busy', String(Boolean(task)));
}

async function deliverTranscription({projectId, logicalId, captions, originalCaptions, originalGeneration}) {
  if (view === 'editor' && state.project?.id === projectId) {
    // A time still being typed counts as a correction too.
    if (captionList.contains(document.activeElement)) document.activeElement.blur();
    if (!sameCaptions(state.captions, originalCaptions)) {
      keepTranscription(logicalId, {projectId, captions});
      offerTranscription();
      if (!appliedResults.has(logicalId)) notify('Se conservan tus cambios. El resultado de la transcripción está disponible al abrir el proyecto.');
      return;
    }
    keepTranscription(logicalId, {projectId, captions});
    record();
    state.captions = captions;
    state.selected = captions[0].id;
    renderEditor();
    selectCaption(state.selected, true, true);
    appliedResults.set(logicalId, knownResult(projectId));
    save();
    notify('Subtítulos generados. Puedes corregir el texto y los tiempos.');
    return;
  }
  // Its project is not on screen: the result is saved only if nothing changed there.
  try {
    const {document, pending} = await recoverDocument(projectId);
    if (pending || document.mediaId !== projectId || document.deleted || document.archived
        || (document.generation ?? 0) !== originalGeneration || !sameCaptions(document.captions, originalCaptions)) throw new Error('El proyecto cambió.');
    // What is waiting now is older than this result, whoever left it. Another window may still write during the save.
    const earlier = readStored(resultKey(logicalId));
    const saved = await json(editorUrl(projectId), {method:'PUT', headers:{'Content-Type':'application/json'}, body:JSON.stringify({...document, captions, selected:captions[0].id})});
    cacheSaved(saved);
    // An earlier result of this video must not be offered over the one just saved.
    forgetTranscription(logicalId, {projectId, stored:earlier?.projectId === projectId && JSON.stringify(earlier)});
    if (state.project?.projectId === logicalId && !holds(document)) closeProject();
    else if (state.project?.projectId === logicalId) {
      saver.register(saved);
      record();
      state.captions = captions;
      state.selected = captions[0].id;
      renderEditor();
    }
    notify('Subtítulos guardados en «' + saved.name + '».');
  } catch {
    keepTranscription(logicalId, {projectId, captions});
    notify('La transcripción terminó. Su resultado está disponible al abrir el proyecto.');
  }
}

// What did not end with captions stays explained next to the button, or is said wherever the user is.
function explainTranscription(projectId, logicalId, reason, elsewhere) {
  transcriptionErrors.set(projectId, reason);
  if (view !== 'editor' || state.project?.projectId !== logicalId) notify(elsewhere, true);
  else if ($('style-tab').classList.contains('active')) notify(reason, true);
}

async function generate() {
  if (!state.project || state.generating || state.silencing) return;
  const projectId = state.project.id;
  const logicalId = state.project.projectId;
  const model = knownModel(state.model);
  const request = transcriptionRequest(model, state.language);
  const name = state.name;
  const originalCaptions = structuredClone(state.captions);
  const originalGeneration = saver.generations.get(logicalId);
  let failed = false;
  const task = {id:null, label:'Preparando reconocimiento…', progress:null, cancelling:false};
  transcriptionTasks.set(logicalId, task);
  transcriptionErrors.delete(projectId);
  renderTask();
  renderButtons();
  try {
    await saver.flush();
    const { id } = await post('/api/projects/' + projectId + '/transcribe', request);
    task.id = id;
    models.sync();
    renderTask();
    const job = await waitForJob(id, (update) => {
      task.progress = task.cancelling ? null : update.progress;
      if (!task.cancelling) task.label = update.label;
      renderTask();
    });
    if (!job) {
      notify('Se canceló el reconocimiento.');
    } else if (!job.result.length) {
      explainTranscription(projectId, logicalId, 'No se encontró voz en el audio. Los subtítulos no cambiaron.',
        'No se encontró voz en el audio de «' + name + '». Los subtítulos no cambiaron.');
    } else {
      const captions = job.result.map(caption => ({...caption, id:newId()}));
      // In turn with the navigation: the project may be opening or closing right now.
      await serialize(() => deliverTranscription({projectId, logicalId, captions, originalCaptions, originalGeneration}));
    }
  } catch (error) {
    failed = true;
    explainTranscription(projectId, logicalId, 'No se pudieron generar los subtítulos. ' + error.message,
      'No se pudieron generar los subtítulos de «' + name + '». ' + error.message);
  } finally {
    transcriptionTasks.delete(logicalId);
    renderTask();
    renderButtons();
    models.sync();
  }
  // The model may have been removed or found damaged: Base or another download solve it.
  if (failed && model !== 'base' && choosing(projectId, model) && !await models.check(model) && choosing(projectId, model)
      && !document.activeElement.matches('input,textarea,select')) models.reveal();
}

// Whether the editor still shows what a question about its model was asked for.
const choosing = (projectId, model) => view === 'editor' && state.project?.id === projectId && knownModel(state.model) === model
  && !state.generating && !document.querySelector('dialog[open]');

$('generate').addEventListener('click', async () => {
  const projectId = state.project.id, model = knownModel(state.model);
  if (model !== 'base') {
    const usable = await models.check(model);
    if (!choosing(projectId, model) || $('generate').disabled) return;
    if (!usable) { models.reveal(); return; }
  }
  if (state.captions.length) $('confirm-dialog').showModal();
  else generate();
});
for (const id of ['confirm-close', 'confirm-cancel']) $(id).addEventListener('click', () => $('confirm-dialog').close());
$('confirm-generate').addEventListener('click', () => { $('confirm-dialog').close(); generate(); });
$('task-retry').addEventListener('click', () => $('generate').click());
$('cancel-task').addEventListener('click', async () => {
  const task = transcriptionTasks.get(state.project?.projectId);
  if (!task) { transcriptionErrors.delete(state.project?.id); renderTask(); return; }
  if (!task.id || task.cancelling) return;
  Object.assign(task, {cancelling:true, label:'Cancelando…', progress:null});
  renderTask();
  try {
    await json('/api/jobs/' + task.id, { method: 'DELETE' });
  } catch (error) {
    task.cancelling = false;
    renderTask();
    notify(error.message, true);
  }
});

const silencePreview = $('silence-preview');

function silenceSettings() {
  const inputs = ['silence-threshold', 'silence-minimum', 'silence-padding'].map($);
  for (const input of inputs) if (!input.reportValidity()) return null;
  return { thresholdDb: inputs[0].valueAsNumber, minimumSilence: inputs[1].valueAsNumber, padding: inputs[2].valueAsNumber };
}

function silenceControls() {
  const busy = Boolean(state.silencing);
  $('silence-dialog').querySelectorAll('.silence-settings input').forEach(input => { input.disabled = busy; });
  $('silence-close').disabled = busy;
  $('silence-analyze').disabled = busy;
  $('silence-apply').disabled = busy || !silence.plan?.removed.length || !silence.plan?.kept.length || silence.plan.duration < 0.1;
  $('silence-cancel').textContent = busy ? 'Cancelar' : 'Cerrar';
  $('silence-cancel').disabled = state.silencing === true;
  $('silence-progress').hidden = !busy;
  renderButtons();
}

function resetSilenceAnalysis() {
  silence.analysisId = null;
  silence.plan = null;
  silence.projectId = null;
  silencePreview.pause();
  silencePreview.removeAttribute('src');
  silencePreview.load();
  $('silence-preview-panel').hidden = true;
  $('silence-ranges').replaceChildren();
  $('silence-ranges').hidden = true;
  $('silence-apply').disabled = true;
}

function showSilencePlan() {
  const plan = silence.plan;
  const count = plan.removed.length;
  if (!plan.kept.length || plan.duration < 0.1) $('silence-summary').textContent = 'Todo el audio se considera silencio. No se puede vaciar el video. Baja el umbral y vuelve a analizar.';
  else if (!count) $('silence-summary').textContent = 'No se encontraron silencios para eliminar con estos ajustes. El video no cambia.';
  else $('silence-summary').textContent = count + (count === 1 ? ' pausa para eliminar. ' : ' pausas para eliminar. ') + 'Duración: ' + timecode(plan.originalDuration) + ' → ' + timecode(plan.duration) + '. Se recortarán ' + timecode(plan.removedDuration) + '.';
  const ranges = $('silence-ranges');
  ranges.replaceChildren();
  for (const span of plan.removed.slice(0, 100)) {
    const row = document.createElement('li');
    row.textContent = timecode(span.start, 2) + ' — ' + timecode(span.end, 2) + ' (' + (span.end - span.start).toFixed(2) + ' s)';
    ranges.append(row);
  }
  if (count > 100) {
    const more = document.createElement('li'); more.textContent = 'Y ' + (count - 100) + ' pausas más.'; ranges.append(more);
  }
  ranges.hidden = !count;
  $('silence-preview-panel').hidden = !plan.kept.length || plan.duration < 0.1;
  $('silence-preview-skip').checked = true;
  if (plan.kept.length && plan.duration >= 0.1) silencePreview.src = apiProject('video');
  silenceControls();
}

$('silence-button').addEventListener('click', () => {
  if (!state.project || state.silencing || state.importing || state.generating || state.exporting || !state.project.hasAudio) return;
  video.pause();
  if (silence.projectId !== state.project.id) {
    resetSilenceAnalysis();
    $('silence-summary').textContent = 'Pulsa Analizar para revisar cuánto se recortará antes de aplicarlo.';
  }
  silenceControls();
  $('silence-dialog').showModal();
});
for (const id of ['silence-threshold', 'silence-minimum', 'silence-padding']) $(id).addEventListener('change', () => {
  resetSilenceAnalysis();
  $('silence-summary').textContent = 'Los ajustes cambiaron. Vuelve a analizar para actualizar los cortes.';
});

$('silence-analyze').addEventListener('click', async () => {
  if (state.silencing || !state.project) return;
  const settings = silenceSettings();
  if (!settings) return;
  const projectId = state.project.id;
  resetSilenceAnalysis();
  state.silencing = true;
  $('silence-status').textContent = 'Preparando análisis del audio…';
  updateProgress($('silence-bar'), null);
  silenceControls();
  try {
    const { id } = await post(apiProject('silences/analyze'), { settings });
    state.silencing = id;
    silenceControls();
    const job = await waitForJob(id, update => { $('silence-status').textContent = update.label; updateProgress($('silence-bar'), update.progress); });
    if (job && state.project.id === projectId) {
      silence.analysisId = id;
      silence.projectId = projectId;
      silence.plan = job.result;
      showSilencePlan();
    } else $('silence-summary').textContent = 'Análisis cancelado.';
  } catch (error) {
    $('silence-summary').textContent = error.message;
    notify(error.message, true);
  } finally { state.silencing = null; silenceControls(); }
});

$('silence-apply').addEventListener('click', async () => {
  if (state.silencing || !silence.analysisId || silence.projectId !== state.project?.id || !silence.plan?.removed.length || !silence.plan?.kept.length) return;
  silencePreview.pause();
  const projectId = state.project.id;
  const style = structuredClone(state.style), {language, model} = state;
  state.silencing = true;
  $('silence-status').textContent = 'Preparando los cortes…';
  updateProgress($('silence-bar'), null);
  silenceControls();
  try {
    const { id } = await post(apiProject('silences/cut'), { analysisId: silence.analysisId, captions: state.captions, name: state.name });
    state.silencing = id;
    silenceControls();
    const job = await waitForJob(id, update => { $('silence-status').textContent = update.label; updateProgress($('silence-bar'), update.progress); });
    if (state.project?.id !== projectId) return;
    if (job) {
      const project = job.result;
      $('silence-dialog').close();
      await transition(() => loadProject(project, {changes:{ captions: project.captions, name: project.name.replace(/\.mp4$/i, ''), style, language, model, current: 0 }}));
      setTab(false);
      notify('Silencios eliminados. El video y los subtítulos ya están sincronizados.');
    } else $('silence-summary').textContent = 'Corte cancelado. Se conserva la versión anterior.';
  } catch (error) {
    $('silence-summary').textContent = error.message;
    notify(error.message, true);
  } finally { state.silencing = null; silenceControls(); }
});

async function cancelSilence() {
  if (!state.silencing) { $('silence-dialog').close(); return; }
  if (typeof state.silencing !== 'string') return;
  $('silence-cancel').disabled = true;
  try { await json('/api/jobs/' + state.silencing, { method: 'DELETE' }); }
  catch (error) { notify(error.message, true); silenceControls(); }
}
$('silence-cancel').addEventListener('click', cancelSilence);
$('silence-close').addEventListener('click', () => { if (!state.silencing) $('silence-dialog').close(); });
$('silence-dialog').addEventListener('cancel', event => { if (state.silencing) event.preventDefault(); });
$('silence-dialog').addEventListener('close', () => silencePreview.pause());

function syncSilencePreview() {
  if (!silence.plan || !$('silence-preview-skip').checked) return;
  const target = nextKeptTime(silencePreview.currentTime, silence.plan.kept);
  if (target === null) { silencePreview.pause(); return; }
  if (target - silencePreview.currentTime > 0.001) silencePreview.currentTime = target;
}
function silencePreviewLoop() {
  syncSilencePreview();
  if (!silencePreview.paused) silenceAnimation = requestAnimationFrame(silencePreviewLoop);
}
silencePreview.addEventListener('play', () => {
  if (silence.plan?.kept.length && $('silence-preview-skip').checked && nextKeptTime(silencePreview.currentTime, silence.plan.kept) === null) silencePreview.currentTime = silence.plan.kept[0].start;
  cancelAnimationFrame(silenceAnimation); silencePreviewLoop();
});
silencePreview.addEventListener('pause', () => cancelAnimationFrame(silenceAnimation));
silencePreview.addEventListener('seeked', syncSilencePreview);
silencePreview.addEventListener('loadedmetadata', () => { if (silence.plan?.kept.length && $('silence-preview-skip').checked) silencePreview.currentTime = silence.plan.kept[0].start; });
$('silence-preview-skip').addEventListener('change', syncSilencePreview);

async function restoreOriginal() {
  if (state.importing || state.silencing || state.generating || state.exporting || !state.project?.original) return;
  const original = state.project.original, {style, language, model} = state;
  const cutId = state.project.id;
  const focused = document.activeElement === $('restore-cut');
  let restoreFocus = false;
  video.pause(); state.importing = 'restore'; state.replacing = state.project.projectId; renderButtons();
  activity.start({title:original.name, stage:'Restaurando el video original…', focused});
  try {
    const project = await json('/api/projects/' + encodeURIComponent(original.id));
    await transition(() => loadProject(project, {changes:{ name: original.name, captions: original.captions, style, language, model, current: 0 }}));
    setTab(false);
    restoreFocus = activity.finish();
    notify('Se restauraron el video y los subtítulos anteriores al corte.');
  } catch (error) {
    // Another project may be open by the time it is retried.
    activity.fail(error.message, () => { if (state.project?.id === cutId) restoreOriginal(); else activity.finish(); });
  } finally {
    state.importing = false; state.replacing = null; renderButtons();
    if (restoreFocus) $('import-button').focus();
  }
}
$('restore-cut').addEventListener('click', restoreOriginal);

function srtTime(time) {
  const ms = Math.round(time * 1000);
  const chunks = [
    Math.floor(ms / 3600000), Math.floor(ms / 60000) % 60, Math.floor(ms / 1000) % 60,
  ];
  return chunks.map((value) => String(value).padStart(2, '0')).join(':') + ',' + String(ms % 1000).padStart(3, '0');
}

function download(url, name) {
  const link = document.createElement('a');
  link.href = url;
  link.download = name;
  document.body.append(link);
  link.click();
  link.remove();
}

function exportSrt() {
  const captions = state.captions.filter((caption) => caption.text.trim()).flatMap(caption => state.style.mode === 'word' ? visibleWords(caption) : [caption]);
  const text = captions.map((caption, index) => [
    String(index + 1), srtTime(caption.start) + ' --> ' + srtTime(caption.end), caption.text.trim(),
  ].join('\r\n')).join('\r\n\r\n') + '\r\n';
  const uri = URL.createObjectURL(new Blob(['\uFEFF', text], { type: 'text/plain;charset=utf-8' }));
  const name = state.name.replace(/[<>:"/\\|?*]/g, '_').trim() || 'Subtexto';
  download(uri, name + '.srt');
  setTimeout(() => URL.revokeObjectURL(uri), 1200);
}

function exportError(message = '') {
  $('export-error').textContent = message;
  $('export-error').hidden = !message;
}

function exportBusy(active) {
  $('export-dialog').querySelectorAll('input').forEach((input) => { input.disabled = active; });
  $('export-confirm').disabled = active;
  $('export-progress').hidden = !active;
  $('export-dialog').querySelector('.dialog-header button').disabled = active;
  $('export-cancel').textContent = active ? 'Cancelar exportación' : 'Cancelar';
  renderButtons();
}

async function startExport() {
  if (state.exporting || state.silencing || !state.project) return;
  const exportName = state.name;
  const format = $('export-dialog').querySelector('input:checked').value;
  if (format === 'srt') {
    exportSrt();
    $('export-dialog').close();
    notify('Archivo SRT preparado.');
    return;
  }
  state.exporting = true;
  exportError();
  exportBusy(true);
  $('export-cancel').disabled = true;
  $('export-status').textContent = 'Preparando exportación…';
  updateProgress($('export-bar'), null);
  try {
    // Everything sent belongs to this project, even if another one opens meanwhile.
    const target = apiProject('export'), { captions, style } = snapshot();
    const lined = await withPreviewLines(captions, style, $('screen').getBoundingClientRect());
    const { id } = await post(target, { captions: lined, style, name: exportName });
    state.exporting = id;
    $('export-cancel').disabled = false;
    const job = await waitForJob(id, (update) => {
      $('export-status').textContent = update.label;
      updateProgress($('export-bar'), update.progress);
    });
    if (job) {
      download('/api/jobs/' + id + '/download', exportName + '.mp4');
      notify('Video listo para guardar.');
    } else {
      notify('Se canceló la exportación.');
    }
    $('export-dialog').close();
  } catch (error) {
    exportError('No se pudo exportar. ' + error.message + ' Puedes intentarlo de nuevo.');
  } finally {
    state.exporting = null;
    $('export-cancel').disabled = false;
    exportBusy(false);
  }
}

$('export-button').addEventListener('click', () => { exportError(); $('export-dialog').showModal(); });
$('export-confirm').addEventListener('click', startExport);
$('export-dialog').addEventListener('cancel', (event) => { if (state.exporting) event.preventDefault(); });
$('shortcuts').addEventListener('click', () => $('shortcut-dialog').showModal());
document.querySelectorAll('[data-close]').forEach((button) => button.addEventListener('click', async () => {
  if (button.id === 'export-cancel' && typeof state.exporting === 'string') {
    button.disabled = true;
    try {
      await json('/api/jobs/' + state.exporting, { method: 'DELETE' });
    } catch (error) {
      notify(error.message, true);
      button.disabled = false;
    }
    return;
  }
  if (!state.exporting || button.dataset.close !== 'export-dialog') $(button.dataset.close).close();
}));

document.addEventListener('keydown', (event) => {
  if (view !== 'editor') return;
  if (document.querySelector('.editor-grid').inert) return;
  if (event.target.closest('input,textarea,select') || document.querySelector('dialog[open]')) return;
  if (event.code === 'Space' && !event.target.closest('button,a')) {
    event.preventDefault();
    togglePlayback();
  }
  if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
    event.preventDefault();
    seek(state.current + (event.key === 'ArrowLeft' ? -1 : 1), true);
    save();
  }
  if (event.key.toLowerCase() === 'z' && (event.ctrlKey || event.metaKey)) {
    event.preventDefault();
    if (event.shiftKey) restoreHistory(history.future, history.past);
    else restoreHistory(history.past, history.future);
  }
});

setupFontPicker({
  getStyle:() => state.style,
  getText:() => state.captions.find(caption=>caption.id===state.selected)?.text || state.captions[0]?.text || 'Así se ve tu subtítulo',
  getFrame:() => {
    if (video.readyState < HTMLMediaElement.HAVE_CURRENT_DATA) return '';
    const canvas=document.createElement('canvas');canvas.width=480;canvas.height=Math.round(480*video.videoHeight/video.videoWidth);
    canvas.getContext('2d').drawImage(video,0,0,canvas.width,canvas.height);
    return canvas.toDataURL('image/jpeg',0.75);
  },
  apply:patchStyle,
});

library = setupLibrary({
  request:json, serialize, icon,
  prepare:prepareProject,
  open:openProject,
  openExample:() => openProject('demo'),
  importNew:origin => chooseVideo(null, origin),
  importInto:(row, mode, origin) => chooseVideo({projectId:row.projectId, mode}, origin),
  changed:(document, {document:base, pending}) => {
    // The draft of an archived project waits for its restoration.
    if (!pending) cacheSaved(document);
    const closed = document.archived || document.deleted;
    if (closed && lastProject?.projectId === document.projectId) lastProject = null;
    else if (lastProject?.projectId === document.projectId) remember(document);
    if (state.project?.projectId !== document.projectId) return;
    // Another client saved meanwhile: opening it again loads the whole document.
    if (closed || !holds(base)) { closeProject(); return; }
    // Only the name and the revision change: the undo history remains.
    saver.register(document);
    state.name = document.name;
    projectTitle();
  },
  last:() => lastProject,
  busy:id => transcriptionTasks.has(id),
  locked:leaveBlocked,
  visible:() => view === 'projects',
});
$('projects-button').addEventListener('click', goProjects);
document.querySelector('.brand').addEventListener('click', event => {
  if (event.ctrlKey || event.shiftKey || event.metaKey) return;
  event.preventDefault();
  goProjects();
});

setupUpdates({
  canInstall:() => ({allowed:!state.importing&&!state.generating&&!state.exporting&&!state.silencing&&!transcriptionTasks.size&&!library.working(),message:'Espera a que terminen las importaciones, transcripciones, cortes o exportaciones de tus proyectos.'}),
  flush:() => transition(() => {}),
  lockEditor:locked => {
    state.updating=locked;
    for (const node of [document.querySelector('main'),document.querySelector('.topbar'),$('update-banner')]) node.inert=locked;
    renderButtons();
  },
});

// The browser copy of a document that is already on disk.
function cacheSaved(document) {
  if (unconfirmedDraft(document)) return;
  const data = {...document, id:document.mediaId, storageVersion:2, dirty:false};
  store(draftKey(document.projectId), data);
  const active = readStored(stateKey);
  if (active?.storageVersion && active.projectId === document.projectId) store(stateKey, data);
}

const putEditor = (id, body) => json(editorUrl(id), {method:'PUT', headers:{'Content-Type':'application/json'}, body:JSON.stringify(body)});

// The draft of version 1.4 in this browser, if it was never migrated.
function legacyDraft(document = null) {
  const active = readStored(stateKey);
  const current = active?.id && !active.storageVersion ? active : null;
  if (!document) return current;
  const ids = [document.projectId, document.mediaId, ...document.mediaRevisions ?? []];
  if (ids.includes(current?.id)) return current;
  // Opening another project first replaces the active draft, but its copy remains.
  if (document.revision || document.generation) return null;
  return ids.map(id => readStored('subtexto-legacy-backup-v2:' + id)).find(Boolean) ?? null;
}
async function migrateLegacy(draft) {
  const id = draft.id;
  // Preserve the original browser draft before the one-time migration.
  if (!localStorage.getItem(stateKey + '-backup')) store(stateKey + '-backup', draft);
  store('subtexto-legacy-backup-v2:' + id, draft);
  const {revision} = await json(editorUrl(id));
  const document = await putEditor(id, {...draft, mediaId:id, revision, migration:true});
  if (legacyDraft()?.id === id) store(stateKey, {...document, id:document.mediaId, storageVersion:2, dirty:false});
  cacheSaved(document);
  return document;
}

// Before changing a project from the list. Its draft can only be resolved by opening it.
async function prepareProject(id) {
  const prepared = await recoverDocument(id);
  const {document, pending} = prepared;
  if (pending && !document.archived && !document.deleted) {
    throw new Error('«' + document.name + '» tiene cambios recuperados sin guardar. Ábrelo para resolverlos antes de continuar.');
  }
  return prepared;
}

// Brings to the disk what only the browser kept after an interruption. What cannot be saved
// is returned untouched: as pending, or, when opening, as the draft to keep apart.
async function recoverDocument(id, {opening = false, conflict = null} = {}) {
  let document = await json(editorUrl(id));
  const legacy = legacyDraft(document);
  if (legacy && !document.archived && !document.deleted) {
    try { return {document:await migrateLegacy(legacy)}; }
    catch (error) {
      if (!opening) return {document, pending:true};
      if (!error.status || !window.confirm('No se pudo recuperar el borrador anterior: ' + error.message + '\n¿Abrir la versión del disco? El borrador se conserva aparte.')) throw error;
      return {document, draft:{...legacy, mediaId:legacy.id}, kind:'recovery', message:'Se abrió la versión del disco.'};
    }
  }
  const active = readStored(stateKey);
  const draft = conflict ?? readStored(draftKey(document.projectId)) ?? (active?.projectId === document.projectId ? active : null);
  if (draft?.storageVersion !== 2 || draft.projectId !== document.projectId) return {document};
  const apart = (kind, message) => opening ? {document, draft, kind, message} : {document, pending:true};
  const closed = document.archived || document.deleted;
  if (conflict) return closed ? {document, pending:true} : apart('conflict', 'Se cargó la versión del disco.');
  const restored = (draft.generation ?? 0) !== (document.generation ?? 0);
  const own = draft.writerId && draft.writerId === document.writerId;
  if (!restored && (!draft.dirty || (own && document.sequence >= draft.sequence))) return {document};
  if (closed) return {document, pending:true};
  if (restored) return apart('recovery', 'Se recuperó un respaldo del disco.');
  if (draft.revision !== document.revision && !own) return apart('conflict', 'Se abrió el guardado más reciente del disco.');
  try {
    document = await putEditor(document.projectId, {...draft, revision:document.revision});
  } catch (error) {
    if (!opening) return {document, pending:true};
    // The write may have reached the disk even if its answer did not arrive.
    const latest = await json(editorUrl(id));
    if (!draft.writerId || latest.writerId !== draft.writerId || latest.sequence < draft.sequence) {
      if (!error.status || !window.confirm('No se pudo guardar el borrador recuperado: ' + error.message + '\n¿Abrir la última versión del disco? El borrador se conservará aparte.')) throw error;
      document = latest;
      return apart('recovery', 'Se abrió la última versión del disco.');
    }
    document = latest;
  }
  cacheSaved(document);
  return {document};
}

async function start() {
  json('/api/status').then(({ windowsDownload }) => {
    $('download-windows').hidden = !windowsDownload;
  }).catch(() => {});
  await serialize(async () => {
    // The last project, from the disk or from the browser if there is no session yet.
    const legacy = legacyDraft();
    const session = await json('/api/session').catch(() => ({persisted:false}));
    const previous = legacy?.id ?? (session.persisted === false ? readStored(stateKey)?.id : session.id);
    if (legacy) await migrateLegacy(legacy).catch(error => {
      // Its project no longer exists: the copies made before migrating remain.
      if (error.status === 404) localStorage.removeItem(stateKey);
      notify('No se pudo recuperar el borrador anterior; se conserva en este equipo. ' + error.message, true);
    });
    const drafts = Object.keys(localStorage).filter(key => key.startsWith(draftKey(''))).map(readStored).filter(draft => draft?.dirty);
    for (const draft of drafts) await recoverDocument(draft.projectId).catch(() => {});
    if (!previous) return;
    const document = await json(editorUrl(previous)).catch(() => null);
    if (document && !document.archived && !document.deleted) remember(document);
  }).catch(() => {});
  library.show();
}

showView('projects');
start();
