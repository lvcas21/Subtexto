// What the model selector says for each state of a speech model. See docs/MODELS.md.
export const MODELS = {
  base: {name:'Whisper Base', trait:'Ligero'},
  parakeet: {name:'Parakeet', trait:'Rápido'},
  turbo: {name:'Whisper Large v3 Turbo', trait:'Calidad'},
};
// Projects of earlier versions have no model, and those of a later one may have another.
export const knownModel = value => Object.hasOwn(MODELS, value ?? '') ? value : 'base';

const DOWNLOADING = ['downloading', 'extracting', 'activating', 'cancelling'];
export const working = view => [...DOWNLOADING, 'removing'].includes(view?.state);
export const usable = view => ['installed', 'verifying'].includes(view?.state);

// Parakeet recognizes the language by itself and the server refuses any other value.
export const transcriptionRequest = (model, language) => ({model, language: model === 'parakeet' ? 'auto' : language});

const number = (value, digits) => value.toLocaleString('es', {maximumFractionDigits:digits, useGrouping:false});
// Decimal units, like the sites that offer the files.
export function formatBytes(bytes, round = Math.round) {
  const whole = bytes >= 1e9;
  const scale = whole ? 100 : 10;
  return number(round(bytes / (whole ? 1e9 : 1e6) * scale) / scale, 2) + (whole ? ' GB' : ' MB');
}
const roughBytes = bytes => bytes >= 1e9 ? formatBytes(bytes) : Math.ceil(bytes / 1e6) + ' MB';

// The server explains each failure; the ones of the network share a single advice.
const reason = message => /conexión/i.test(message) ? 'Comprueba tu conexión y vuelve a intentarlo.' : message;

// The failure to show, if any: the answer to a request or the end of a download.
const failure = (view, outcome) => outcome ?? (view.error ? {kind:'error', message:view.error} : null);

export function optionStatus(id, view, {selected, outcome = null}) {
  if (id === 'base') return id === selected ? 'Elegido' : 'Incluido';
  if (!view?.state) return id === selected ? 'Elegido' : '';
  if (usable(view)) return id === selected ? 'Elegido' : 'Descargado';
  if (view.state === 'cancelling') return 'Cancelando';
  if (view.state === 'removing') return 'Retirando';
  if (working(view)) return view.state === 'downloading' ? 'Descargando' : 'Instalando';
  const failed = failure(view, outcome);
  if (failed?.kind === 'space') return 'Sin espacio';
  if (failed?.kind === 'error') return 'Error';
  if (view.state === 'damaged') return 'Dañado';
  return id === selected ? 'No disponible' : formatBytes(view.downloadBytes);
}

function progressOf(done, total) {
  return total > 0
    ? {value:Math.min(100, 100 * done / total), text:number(Math.floor(done / 1e5) / 10, 1) + ' de ' + formatBytes(total)}
    : {value:null, text:''};
}

const SLOW = 'Incluso un clip corto puede tardar varios minutos.';
const HINT = 'Elegir el idioma del video acorta la espera.';

// Title, texts, progress and actions of a model. `failed`: its state could not be read.
export function modelDetail(id, view, {selected, freeBytes = null, outcome = null, failed = false}) {
  const {name} = MODELS[id];
  const detail = (title, texts, actions = [], extra = {}) => ({kind:'', progress:null, ...extra, title, texts:texts.filter(Boolean), actions});
  const use = id === selected ? [] : [['use', 'Usar en este proyecto']];
  if (id === 'base') return detail('Incluido con Subtexto', ['Disponible sin conexión.'], use);
  if (!view?.state) {
    return failed ? detail('No se pudo consultar ' + name, ['Whisper Base sigue disponible.'], [['refresh', 'Reintentar']], {kind:'error'})
      : detail('Consultando ' + name + '…', []);
  }
  // Why a request was refused, when the state itself does not say it.
  const note = outcome?.message ?? '';
  const remove = view.inUse ? [] : [['ask-remove', 'Retirar modelo']];
  switch (view.state) {
    case 'installed':
    case 'verifying': {
      const blocked = view.inUse ? 'Este modelo se está usando. Espera a que termine la transcripción.' : '';
      return detail('Descargado', [
        id === 'turbo' ? SLOW + ' ' + HINT + ' Disponible sin conexión.' : 'Disponible sin conexión. Detecta el idioma automáticamente.',
        blocked, note === blocked ? '' : note,
      ], [...use, ...remove], {kind:id === 'turbo' ? 'warning' : ''});
    }
    case 'downloading':
      return detail('Descargando ' + name + '…', [note], [['cancel', 'Cancelar']], {progress:progressOf(view.downloadedBytes, view.downloadBytes)});
    case 'extracting':
      return detail('Preparando la instalación…', [note], [['cancel', 'Cancelar']], {progress:progressOf(view.unpackedBytes, view.unpackBytes)});
    case 'activating': return detail('Instalando el modelo…', [note], [], {progress:progressOf(0, 0)});
    case 'cancelling': return detail('Cancelando…', []);
    case 'removing': return detail('Retirando el modelo…', []);
  }
  // Nothing usable is installed. Base is always offered instead of a preference that is missing.
  const base = id === selected ? [['use-base', 'Usar Whisper Base']] : [];
  const damaged = view.state === 'damaged';
  const actions = label => [['download', label], ...base, ...(damaged ? remove : [])];
  const error = failure(view, outcome);
  if (error?.kind === 'cancelled') return detail('Descarga cancelada', ['Si reintentas, la descarga empieza desde el principio.'], actions('Reintentar'));
  if (error?.kind === 'space') {
    return detail('Espacio insuficiente', [[
      view.requiredBytes ? 'Se necesitan ' + formatBytes(view.requiredBytes, Math.ceil) + ' libres para instalar ' + name + '.' : '',
      typeof freeBytes === 'number' ? 'Hay ' + formatBytes(freeBytes, Math.floor) + ' disponibles.' : '',
      'Libera espacio y vuelve a intentarlo.',
    ].filter(Boolean).join(' ')], actions('Reintentar'), {kind:'error'});
  }
  if (error?.kind === 'error') return detail('No se pudo descargar ' + name, [reason(error.message)], actions('Reintentar'), {kind:'error'});
  if (damaged) return detail('Modelo dañado', ['Descárgalo de nuevo para poder usarlo.', note], actions('Volver a descargar'), {kind:'error'});
  const size = 'Descarga de ' + formatBytes(view.downloadBytes) + '. ';
  const facts = id === 'turbo' ? SLOW + ' ' + HINT + ' ' + size + 'Una vez instalado, funciona sin conexión.'
    : size + 'Ocupa unos ' + roughBytes(view.unpackBytes) + ' en disco y funciona sin conexión una vez instalado. Detecta el idioma automáticamente.';
  if (id === selected) {
    return detail('No disponible', ['Este proyecto usa ' + name + ', que no está en este equipo.', facts, note], actions('Volver a descargar'), {kind:'warning'});
  }
  return id === 'turbo' ? detail('Muy lento en la mayoría de los equipos', [facts, note], actions('Descargar'), {kind:'warning'})
    : detail('Disponible para descargar', [facts, note], actions('Descargar'));
}

const STAGES = {
  extracting:'Preparando la instalación…', activating:'Instalando el modelo…',
  cancelling:'Cancelando…', removing:'Retirando el modelo…',
};
// Compares two consecutive states: what to announce and the outcome that remains.
// `final` marks the end of an operation, also worth saying outside the selector.
export function modelChange(id, before, after, outcome = null, freeBytes = null) {
  const {name} = MODELS[id];
  if (!before?.state || before.state === after.state) {
    const solved = outcome?.kind === 'space' && freeBytes >= after.requiredBytes;
    return {outcome:solved ? null : outcome, message:''};
  }
  if (after.state === 'downloading') return {outcome:null, message:'Descargando ' + name + '…'};
  if (STAGES[after.state]) return {outcome:null, message:STAGES[after.state]};
  if (before.state === 'removing') {
    return outcome ? {outcome, message:outcome.message, final:true, error:true}
      : {outcome, message:usable(after) ? '' : 'Modelo retirado', final:true};
  }
  if (!DOWNLOADING.includes(before.state)) return {outcome:null, message:''};
  if (usable(after)) {
    // Another window finished first: the refusal is information, not a failure.
    return outcome?.status === 409 ? {outcome, message:outcome.message, final:true}
      : {outcome:null, message:name + ' descargado', final:true};
  }
  // Without a reason, it was cancelled: here or in another window.
  outcome ??= after.error ? null : {kind:'cancelled'};
  if (outcome?.kind === 'cancelled') return {outcome, message:'Descarga cancelada', final:true};
  const {title, texts} = modelDetail(id, after, {selected:null, freeBytes, outcome});
  return {outcome, message:title + '. ' + texts.join(' '), final:true, error:true};
}
