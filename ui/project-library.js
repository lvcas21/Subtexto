import { countSections, filterProjects, summary } from './library-model.js';

// Proyectos view: the list, its search and the actions on each project.
export function setupLibrary({request, serialize, prepare, open, openExample, importNew, importInto, changed, last, busy, locked, visible, icon}) {
  const $ = id => document.getElementById(id);
  const list = $('project-library');
  const heading = $('projects-heading');
  const filters = Array.from(document.querySelectorAll('[data-filter]'));
  const cards = new Map();
  let rows = null;
  let working = false;
  let failed = false;
  let filter = 'active';
  let focus = null;
  let latest = 0;
  let message = {text:'', error:false};

  function setText(node, text) {
    if (node.textContent !== text) node.textContent = text;
  }
  function status(text = '', error = false) {
    message = {text, error};
    const lock = locked();
    setText($('library-status'), text || lock);
    $('library-status').classList.toggle('error', error);
  }
  async function refresh() {
    const request_ = ++latest;
    let next;
    try { next = await request('/api/library'); }
    catch (error) {
      if (request_ !== latest) return;
      failed = true;
      throw error;
    }
    // An action started later: this answer would undo what is already shown.
    if (request_ !== latest) return;
    rows = next;
    // Only the error of an earlier load is solved by loading again.
    if (failed) status();
    failed = false;
    render();
  }
  const send = (path, method, body) => request(path, {method, headers:{'Content-Type':'application/json'}, body:JSON.stringify(body ?? {})});

  function action(text, run, {name, primary = false} = {}) {
    const node = document.createElement('button');
    node.type = 'button';
    node.dataset.action = text;
    if (name) {
      node.className = 'icon-btn';
      node.innerHTML = '<i>' + icon(name) + '</i>';
      node.title = text;
      node.setAttribute('aria-label', text);
    } else {
      node.className = 'button ' + (primary ? 'primary' : 'secondary');
      node.textContent = text;
    }
    node.addEventListener('click', run);
    return node;
  }

  function detail(row) {
    const parts = [row.empty ? 'Sin video' : row.available ? duration(row.duration) : 'Video no disponible',
      new Date(row.updatedAt).toLocaleString([], {dateStyle:'medium', timeStyle:'short'})];
    if (busy(row.projectId) && !row.tasks?.length) parts.push('Procesando');
    return parts.join(' · ');
  }
  function duration(seconds) {
    const whole = Math.round(seconds);
    return whole < 60 ? whole + ' s' : Math.floor(whole / 60) + ' min ' + String(whole % 60).padStart(2, '0') + ' s';
  }

  function thumbnail(row) {
    const node = document.createElement('div');
    node.className = 'library-thumbnail';
    if (row.hasSprite && row.available) {
      node.style.backgroundImage = 'url("/api/projects/' + encodeURIComponent(row.mediaId) + '/sprite")';
      node.setAttribute('role', 'img');
      node.setAttribute('aria-label', 'Vista previa de ' + row.name);
    } else node.innerHTML = '<i aria-hidden="true">' + icon('film') + '</i>';
    return node;
  }

  function buildCard(row) {
    const node = document.createElement('article');
    node.className = 'library-project';
    node.dataset.projectId = row.projectId;
    const title = document.createElement('h2');
    title.textContent = title.title = row.name;
    title.id = 'project-' + row.projectId;
    node.setAttribute('aria-labelledby', title.id);
    const info = document.createElement('p');
    info.className = 'library-detail';
    const tasks = document.createElement('div');
    tasks.className = 'library-tasks';
    const body = document.createElement('div');
    body.className = 'library-body';
    const actions = document.createElement('div');
    actions.className = 'library-actions';
    const more = document.createElement('div');
    more.className = 'library-more';
    const manage = body => run(() => serialize(async () => {
      // A fresh revision, after recovering what the browser still kept.
      const prepared = await prepare(row.projectId);
      const {revision, generation = 0} = prepared.document;
      changed(await send('/api/library/' + row.projectId, 'PATCH', {...body, revision, generation}), prepared);
    }));
    if (!row.deleted && !row.archived) {
      actions.append(action('Abrir', () => run(() => open(row.projectId), 'Abriendo «' + row.name + '»…')));
      const attach = row.empty ? 'Añadir video' : row.available ? 'Reemplazar video' : 'Revincular video';
      const attachButton = action(attach, () => {
        if (!row.empty && row.available && !window.confirm('Se reemplazará el video y se vaciarán los subtítulos. El video anterior se conservará para volver al original. ¿Continuar?')) return;
        importInto(row, !row.empty && !row.available ? 'relink' : 'replace', () => { if (!focusCard(row.projectId, attach)) heading.focus(); });
      }, attach === 'Reemplazar video' ? {name:'swap'} : {});
      if (attach !== 'Reemplazar video') actions.append(attachButton);
      more.append(action('Renombrar', () => {
        const name = window.prompt('Nombre del proyecto', row.name)?.trim();
        if (name && name !== row.name) manage({name});
      }, {name:'edit'}), action('Duplicar', () => run(() => serialize(async () => {
        await prepare(row.projectId);
        await send('/api/library/' + row.projectId + '/duplicate', 'POST');
      }), 'Duplicando «' + row.name + '»…'), {name:'copy'}));
      if (attach === 'Reemplazar video') more.append(attachButton);
      more.append(action('Archivar', () => manage({state:'archived'}), {name:'archive'}));
    } else actions.append(action('Restaurar', () => manage({state:'active'})));
    if (!row.deleted) more.append(action('A la papelera', () => {
      if (window.confirm('¿Mover «' + row.name + '» a la papelera? Podrás restaurarlo.')) manage({state:'trash'});
    }, {name:'trash'}));
    actions.append(more);
    body.append(title, info, tasks, actions);
    const preview = thumbnail(row);
    // A larger target for the pointer; the keyboard has the button.
    if (!row.deleted && !row.archived) {
      preview.classList.add('opens');
      preview.addEventListener('click', () => run(() => open(row.projectId), 'Abriendo «' + row.name + '»…'));
    }
    node.append(preview, body);
    return node;
  }

  // Progress changes often: it is updated in place, without rebuilding the card.
  function renderTasks(card, tasks) {
    const container = card.querySelector('.library-tasks');
    while (container.children.length > tasks.length) container.lastElementChild.remove();
    tasks.forEach((task, index) => {
      let node = container.children[index];
      if (!node) {
        node = document.createElement('div');
        node.append(document.createElement('p'), document.createElement('progress'));
        node.lastElementChild.max = 100;
        container.append(node);
      }
      const known = typeof task.progress === 'number';
      setText(node.firstElementChild, task.label + (known ? ' · ' + Math.round(task.progress) + '%' : ''));
      const bar = node.lastElementChild;
      bar.setAttribute('aria-label', task.label);
      if (known) bar.value = task.progress;
      else bar.removeAttribute('value');
    });
  }

  function note(title, text, ...actions) {
    const node = document.createElement('div');
    node.className = 'library-note';
    const strong = document.createElement('h2');
    strong.textContent = title;
    const paragraph = document.createElement('p');
    paragraph.textContent = text;
    const buttons = document.createElement('div');
    buttons.className = 'library-note-actions';
    buttons.append(...actions);
    node.append(strong, paragraph, buttons);
    return node;
  }

  let noteKey = '';
  function showNote(key, build) {
    if (noteKey === key && list.firstElementChild?.classList.contains('library-note')) return;
    noteKey = key;
    list.replaceChildren(build());
  }

  // Disabling or replacing the focused control drops the focus to the page.
  function holdFocus() {
    const active = document.activeElement;
    if (active?.id && active.closest('#projects-view')) focus = {element:active};
    else if (list.contains(active)) focus = {id:active.closest('.library-project')?.dataset.projectId, action:active.dataset.action};
  }
  function releaseFocus() {
    if (!focus || working || locked()) return;
    if (visible() && document.activeElement === document.body && !document.querySelector('dialog[open]')) {
      if (focus.element) focus.element.focus();
      else if (!focusCard(focus.id, focus.action)) heading.focus();
    }
    focus = null;
  }
  function focusCard(id, name = 'Abrir') {
    const button = Array.from(cards.get(id)?.node.querySelectorAll('[data-action]') ?? []).find(node => node.dataset.action === name);
    if (!button?.isConnected || button.disabled) return false;
    button.focus();
    return true;
  }

  function renderContinue() {
    const project = last();
    const row = rows?.find(row => row.projectId === project?.projectId);
    $('continue-project').hidden = !project || Boolean(row?.archived || row?.deleted);
    if (project) setText($('continue-name'), 'Continuar «' + (row?.name ?? project.name) + '»');
  }

  function renderList() {
    const query = $('library-search').value;
    const counts = countSections(rows ?? []);
    const none = Boolean(rows) && !rows.length;
    // The empty state offers the same ways to start.
    $('library-create').hidden = none;
    $('library-toolbar').hidden = !rows || none;
    for (const button of filters) {
      button.setAttribute('aria-pressed', String(button.dataset.filter === filter));
      setText(button.querySelector('span'), String(counts[button.dataset.filter]));
    }
    if (!rows) {
      setText($('library-summary'), '');
      if (!failed) list.replaceChildren();
      else showNote('error', () => note('No se pudieron cargar los proyectos', 'Tus proyectos siguen en este equipo.', action('Reintentar', load, {primary:true})));
      return;
    }
    if (none) {
      setText($('library-summary'), '');
      showNote('none', () => note('Aún no tienes proyectos', 'Crea uno vacío, importa un video o prueba el editor con el ejemplo.',
        action('Nuevo proyecto', create, {primary:true}), action('Importar video', chooseNew), action('Abrir ejemplo', () => run(openExample, 'Abriendo el ejemplo…'))));
      return;
    }
    const shown = filterProjects(rows, {filter, query});
    setText($('library-summary'), summary(counts[filter], shown.length, Boolean(query.trim())));
    if (!shown.length) {
      if (query.trim() && counts[filter]) showNote('search:' + query, () => note('Sin resultados', 'Ningún proyecto de esta sección coincide con «' + query.trim() + '».', action('Borrar búsqueda', () => {
        $('library-search').value = '';
        render();
        $('library-search').focus();
      })));
      else showNote(filter, () => note({active:'No hay proyectos activos', archived:'No hay proyectos archivados', trash:'La papelera está vacía'}[filter],
        {active:'Crea uno, importa un video o restaura uno archivado.', archived:'Archiva los proyectos terminados para despejar la lista.', trash:'Los proyectos que envíes aquí conservan sus archivos y se pueden restaurar.'}[filter]));
      return;
    }
    const nodes = shown.map(row => {
      const key = JSON.stringify([row.name, row.mediaId, row.empty, row.available, row.hasSprite, row.duration, row.archived, row.deleted]);
      let card = cards.get(row.projectId);
      if (card?.key !== key) {
        card = {key, node:buildCard(row)};
        cards.set(row.projectId, card);
      }
      setText(card.node.querySelector('.library-detail'), detail(row));
      renderTasks(card.node, row.tasks ?? []);
      return card.node;
    });
    if (nodes.length !== list.children.length || nodes.some((node, index) => node !== list.children[index])) list.replaceChildren(...nodes);
  }

  function render() {
    if (!visible()) return;
    holdFocus();
    renderContinue();
    renderList();
    const lock = working || Boolean(locked());
    list.setAttribute('aria-busy', String(working || (!rows && !failed)));
    for (const button of [$('new-project'), $('library-import'), $('continue-project'), ...list.querySelectorAll('button')]) {
      button.disabled = lock && button.dataset.action !== 'Borrar búsqueda';
    }
    // Stages are announced once; the percentage stays in the card.
    setText($('library-announcement'), (rows ?? []).flatMap(row => (row.tasks ?? []).map(task => row.name + ': ' + task.label)).join('. '));
    status(message.text, message.error);
    releaseFocus();
  }

  async function run(task, activity = 'Actualizando el proyecto…') {
    if (working || locked()) return;
    holdFocus();
    working = true;
    latest++; // Answers already on their way are older than this action.
    status(activity);
    render();
    try {
      await task();
      status();
      if (visible()) await refresh();
    } catch (error) {
      if (visible()) await refresh().catch(() => {});
      status(error.message, true);
    } finally { working = false; render(); }
  }
  async function load() {
    if (!rows) { failed = false; status('Cargando proyectos…'); render(); }
    try {
      await refresh();
      if (message.text === 'Cargando proyectos…') status();
    } catch (error) { status(error.message, true); }
    render();
  }
  function create() {
    const name = window.prompt('Nombre del proyecto', 'Nuevo proyecto')?.trim();
    if (name) run(async () => open((await send('/api/library', 'POST', {name})).projectId), 'Creando «' + name + '»…');
  }
  function chooseNew(event) {
    const id = event.currentTarget.id;
    importNew(() => { ((id && $(id)) || list.querySelector('[data-action="Importar video"]') || heading).focus(); });
  }

  // Shows the list, with the focus on the project the user comes from.
  async function show(projectId) {
    status();
    render();
    heading.focus();
    let placed = Boolean(projectId) && focusCard(projectId);
    await load();
    if (projectId && !placed && document.activeElement === heading) focusCard(projectId);
  }

  $('new-project').addEventListener('click', create);
  $('library-import').addEventListener('click', chooseNew);
  $('continue-project').addEventListener('click', () => run(() => open(last().projectId), 'Abriendo el proyecto…'));
  $('library-search').addEventListener('input', render);
  for (const button of filters) button.addEventListener('click', () => { filter = button.dataset.filter; render(); });
  const timer = setInterval(() => { if (visible() && !working) refresh().catch(error => status(error.message, true)).then(render); }, 5000);
  window.addEventListener('pagehide', () => clearInterval(timer), {once:true});
  return {show, render, load, working:() => working};
}
