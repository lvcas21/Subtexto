import { MODELS, knownModel, modelChange, modelDetail, optionStatus, usable, working } from './transcription-model.js';

const POLL = 500;
const PATIENCE = 5000; // An answer that takes longer is given up, so that another request can be made.

// Selector of the speech model: the choice of the open project and the downloads of this computer.
export function setupModelPicker({request, icon, notify, active, getModel, setModel}) {
  const $ = id => document.getElementById(id);
  const toggle = $('model-toggle'), picker = $('model-picker'), panel = $('model-detail');
  const options = new Map();
  let open = false, inspected = 'base', asking = false;
  let list = null, freeBytes = null, failed = false;
  let shown = new Map(); // What the screen says of each model.
  const outcomes = new Map(); // How each download ended.
  const notes = new Map(); // Why the last action on a model was refused, until the next one.
  const pending = new Map(); // Requests on their way, until a later list confirms their result.
  const own = new Set(); // Operations started in this window: followed also with the selector closed.
  let current = null, next = null, timer = null, drawn = '';
  const selected = () => knownModel(getModel());
  const visible = () => picker.offsetParent !== null;

  for (const [id, {name, trait}] of Object.entries(MODELS)) {
    const node = document.createElement('button');
    node.type = 'button';
    node.className = 'model-option';
    node.dataset.model = id;
    node.setAttribute('aria-controls', 'model-detail');
    for (const [tag, className, text] of [['strong', '', name], ['span', 'model-trait', trait], ['span', 'model-meta', '']]) {
      const part = document.createElement(tag);
      part.className = className;
      part.textContent = text;
      // Separates the parts in the accessible name.
      node.append(part, ' ');
    }
    node.addEventListener('click', () => { inspect(id); focusDetail(); });
    $('model-options').append(node);
    options.set(id, node);
  }

  function setText(node, text) {
    if (node.textContent !== text) node.textContent = text;
  }
  const focusDetail = () => $('model-detail-title').focus();
  function inspect(id) {
    if (id !== inspected) notes.delete(inspected);
    inspected = id;
    asking = false;
    render();
  }

  function render() {
    const choice = selected(), view = shown.get(choice);
    const missing = choice !== 'base' && Boolean(view) && !usable(view);
    toggle.setAttribute('aria-expanded', String(open));
    setText($('model-value'), MODELS[choice].name + (missing ? ' · No disponible' : ''));
    if (missing) $('generate').setAttribute('aria-describedby', 'model-value');
    else $('generate').removeAttribute('aria-describedby');
    const automatic = choice === 'parakeet';
    $('language').parentElement.hidden = automatic;
    $('automatic-language').hidden = $('language-note').hidden = !automatic;
    $('language-label').htmlFor = automatic ? 'automatic-language' : 'language';
    picker.hidden = !open;
    if (!open) return;
    for (const [id, node] of options) {
      setText(node.querySelector('.model-meta'), optionStatus(id, shown.get(id), {selected:choice, outcome:outcomes.get(id)}));
      node.setAttribute('aria-expanded', String(id === inspected));
    }
    renderDetail(choice);
  }

  function renderDetail(choice) {
    const {name} = MODELS[inspected];
    if (shown.get(inspected)?.inUse || !['installed', 'damaged'].includes(shown.get(inspected)?.state)) asking = false;
    const {title, texts, actions, kind, progress} = asking
      ? {title:'¿Retirar ' + name + '?', texts:['Se quitará de este equipo. Puedes descargarlo de nuevo.'], actions:[['keep', 'Conservar'], ['remove', 'Retirar modelo']], kind:''}
      : modelDetail(inspected, shown.get(inspected), {selected:choice, freeBytes, outcome:outcomes.get(inspected), note:notes.get(inspected), failed});
    // Progress changes often: only another content replaces the controls, which may have the focus.
    const content = JSON.stringify([inspected, title, texts, actions, kind, Boolean(progress)]);
    if (content !== drawn) {
      const focused = panel.contains(document.activeElement);
      drawn = content;
      panel.dataset.kind = kind;
      const heading = document.createElement('strong');
      heading.id = 'model-detail-title';
      heading.tabIndex = -1;
      heading.textContent = title;
      panel.replaceChildren(heading);
      if (progress) {
        const meter = document.createElement('div');
        meter.className = 'model-meter';
        const bar = document.createElement('progress');
        bar.max = 100;
        bar.setAttribute('aria-labelledby', heading.id);
        meter.append(document.createElement('p'), bar, document.createElement('span'));
        meter.lastElementChild.setAttribute('aria-hidden', 'true');
        panel.append(meter);
      }
      for (const text of texts) {
        const paragraph = document.createElement('p');
        paragraph.textContent = text;
        panel.append(paragraph);
      }
      if (actions.length) {
        const row = document.createElement('div');
        row.className = 'model-actions';
        row.append(...actions.map(button));
        panel.append(row);
      }
      if (focused) heading.focus();
    }
    if (!progress) return;
    const [amount, bar, percent] = panel.querySelector('.model-meter').children;
    setText(amount, progress.text);
    if (progress.value === null) bar.removeAttribute('value');
    else bar.value = progress.value;
    setText(percent, progress.value === null ? '' : Math.floor(progress.value) + ' %');
  }

  function button([action, label]) {
    const node = document.createElement('button');
    node.type = 'button';
    node.dataset.action = action;
    node.className = 'button ' + (['use', 'download', 'remove'].includes(action) ? 'primary' : action === 'ask-remove' ? 'plain' : 'secondary');
    if (action === 'download') {
      const mark = document.createElement('i');
      mark.innerHTML = icon('download');
      node.append(mark);
    }
    node.append(label);
    node.addEventListener('click', () => { notes.delete(inspected); ACTIONS[action](inspected); });
    return node;
  }

  // Applies the last list, corrected with the requests that it may not include yet.
  function update() {
    const before = shown;
    shown = new Map((list ?? []).map(view => [view.id, pending.has(view.id) ? {...view, state:pending.get(view.id).state} : view]));
    for (const [id, view] of shown) {
      if (!Object.hasOwn(MODELS, id)) { shown.delete(id); continue; }
      const {outcome, message, final, error} = modelChange(id, before.get(id), view, outcomes.get(id), freeBytes);
      if (outcome) outcomes.set(id, outcome);
      else outcomes.delete(id);
      if (message && visible()) setText($('model-status'), message);
      else if (message && final && own.has(id)) notify(message, error);
      if (!working(view)) own.delete(id);
    }
    render();
    follow();
  }

  // Only while something is happening, and someone here is looking at it or started it.
  // Outside the editor nothing is asked: coming back tells how it ended.
  function follow() {
    clearTimeout(timer);
    if (!active()) return;
    const pendingWork = [...shown.values()].some(view => own.has(view.id) || (open && (working(view) || view.inUse || view.state === 'verifying')));
    if (pendingWork) timer = setTimeout(() => { if (active()) refresh(); }, POLL);
  }

  // One request at a time. Those that arrive meanwhile share a later one, with news of what they did.
  function refresh() {
    clearTimeout(timer);
    if (!current) return current = load().finally(() => { current = null; });
    return next ??= current.then(() => { next = null; return refresh(); });
  }

  async function load() {
    const answered = [...pending].filter(([, operation]) => operation.answered);
    const patience = new AbortController(), limit = setTimeout(() => patience.abort(), PATIENCE);
    let answer = null;
    try { answer = await request('/api/models', {signal:patience.signal}); } catch { /* Shown in the detail. */ }
    clearTimeout(limit);
    // An answer cut halfway has no list.
    failed = !answer?.models;
    if (failed) {
      render();
      follow();
      return false;
    }
    ({models:list, freeBytes} = answer);
    for (const [id, operation] of answered) if (pending.get(id) === operation) pending.delete(id);
    update();
    return true;
  }

  async function operate(id, state, method, path, failure = () => null) {
    const operation = {state, answered:false};
    pending.set(id, operation);
    own.add(id);
    outcomes.delete(id);
    notes.delete(id);
    asking = false;
    let note = '';
    update();
    try { await request('/api/models/' + id + path, {method}); }
    catch (error) {
      // Cancelling also ends the request that was starting the download.
      if (pending.get(id) === operation) {
        note = error.message;
        notes.set(id, note);
        const outcome = failure(error);
        if (outcome) outcomes.set(id, outcome);
      }
      // Without an answer there may not be a later list either.
      if (!error.status) { pending.delete(id); update(); }
    }
    operation.answered = true;
    // Others continue the refused download: its reason does not explain how that one ends.
    if (await refresh() && note && working(shown.get(id))) outcomes.delete(id);
    // A download that failed was announced with its reason.
    if (!note || outcomes.get(id)?.message === note) return;
    if (visible()) setText($('model-status'), id === inspected ? note + ' ' + $('model-detail-title').textContent : MODELS[id].name + ': ' + note);
    else notify(note, true);
  }

  const ACTIONS = {
    use(id) {
      setModel(id);
      close();
      setText($('model-status'), 'Modelo elegido: ' + MODELS[id].name);
    },
    'use-base':() => ACTIONS.use('base'),
    download:id => operate(id, 'downloading', 'POST', '/download', error => error.status === 507 ? {kind:'space', message:error.message} : {kind:'error', message:error.message}),
    cancel:id => operate(id, 'cancelling', 'DELETE', '/download'),
    remove:id => operate(id, 'removing', 'DELETE', ''),
    'ask-remove'() { asking = true; render(); },
    keep() { asking = false; render(); },
    refresh,
  };

  function show(id) {
    open = true;
    inspect(id);
  }
  function close() {
    open = false;
    notes.clear();
    render();
    toggle.focus();
  }
  toggle.addEventListener('click', () => {
    if (open) { close(); return; }
    show(selected());
    refresh();
  });
  $('transcription-settings').addEventListener('keydown', event => {
    if (event.key !== 'Escape' || !open) return;
    event.stopPropagation();
    close();
  });

  return {
    // Another project is on screen: its choice, without the selector of the previous one.
    reset() {
      open = asking = false;
      notes.clear();
      inspected = selected();
      setText($('model-status'), '');
      render();
      follow();
      if (inspected !== 'base' && active()) refresh();
    },
    // The editor is on screen again: what is known may be old.
    enter() { if (open || own.size || selected() !== 'base') refresh(); },
    // The choice changed outside the selector.
    refresh() {
      render();
      if (selected() !== 'base') refresh();
    },
    sync() { if (open && active()) refresh(); },
    // If the state cannot be read, the server decides when transcribing.
    async check(id) { return !await refresh() || usable(shown.get(id)); },
    // The preference is kept: the user downloads it again or chooses another one.
    reveal() {
      const id = selected();
      show(id);
      focusDetail();
      setText($('model-status'), working(shown.get(id)) ? 'Espera a que termine la operación o elige Whisper Base.' : 'Elige Whisper Base o vuelve a descargar el modelo.');
      follow();
    },
  };
}
