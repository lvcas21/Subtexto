// All project transitions flush the editor before modifying its durable document.
export function setupLibrary({element, request, flush, open, importNew, importInto, current, busy, notify, fallback}) {
  const $ = id => document.getElementById(id);
  let rows = null;
  let loading = false;
  let focus = null;
  let unreachable = false;
  function status(text = '', error = false) {
    $('library-status').textContent = text;
    $('library-status').classList.toggle('error', error);
  }
  async function refresh() {
    try { rows = await request('/api/library'); }
    catch (error) { unreachable = true; throw error; }
    // Only the error of an earlier load is solved by loading again.
    if (unreachable) status();
    unreachable = false;
    render();
  }
  const post = (path, body) => request(path, {method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body ?? {})});
  function render() {
    const list = $('project-library');
    // Rebuilding the list must not drop the keyboard focus.
    const focused = list.contains(document.activeElement) ? document.activeElement : null;
    if (focused) focus = {id:focused.closest('.library-project')?.dataset.projectId, text:focused.textContent};
    list.setAttribute('aria-busy', String(loading));
    $('new-project').disabled = $('library-import').disabled = loading;
    if (!rows) {
      list.replaceChildren();
      if (!loading) {
        const retry = document.createElement('button');
        retry.type = 'button'; retry.className = 'button secondary'; retry.textContent = 'Reintentar';
        retry.addEventListener('click', load); list.append(retry);
      }
      return;
    }
    const filter = $('library-filter').value;
    const visible = rows.filter(row => filter === 'trash' ? row.deleted : filter === 'archived' ? row.archived && !row.deleted : !row.deleted && !row.archived);
    list.replaceChildren();
    if (!visible.length) { list.textContent = 'No hay proyectos en esta sección.'; return; }
    for (const row of visible) {
      const card = document.createElement('article');
      card.className = 'library-project';
      card.dataset.projectId = row.projectId;
      const info = document.createElement('div');
      if (row.hasSprite && row.available) {
        const thumbnail = document.createElement('div'); thumbnail.className = 'library-thumbnail';
        thumbnail.style.backgroundImage = 'url(/api/projects/' + encodeURIComponent(row.mediaId) + '/sprite)';
        thumbnail.setAttribute('role','img'); thumbnail.setAttribute('aria-label','Vista previa de ' + row.name); info.append(thumbnail);
      }
      const title = document.createElement('h3'); title.textContent = row.name;
      const detail = document.createElement('p');
      detail.textContent = (row.empty ? 'Sin video' : !row.available ? 'Video no disponible' : Math.round(row.duration) + ' s') + ' · ' + new Date(row.updatedAt).toLocaleString() + (row.projectId === current() ? ' · Actual' : '') + (busy(row.projectId) ? ' · Procesando' : '');
      info.append(title, detail); card.append(info);
      for (const task of row.tasks ?? []) {
        const progress = document.createElement('p');
        progress.textContent = task.label + (task.progress === null ? '' : ' · ' + Math.round(task.progress) + '%');
        const bar = document.createElement('progress');
        bar.max = 100; bar.setAttribute('aria-label', task.label);
        if (task.progress !== null) bar.value = task.progress;
        card.append(progress, bar);
      }
      const actions = document.createElement('div'); actions.className = 'library-actions';
      function button(text, action, activity) {
        const node = document.createElement('button'); node.type = 'button'; node.className = 'button secondary'; node.textContent = text;
        node.disabled = loading;
        node.addEventListener('click', () => run(action, activity)); actions.append(node);
      }
      async function manage(body) {
        await flush();
        // Fetch a fresh revision after flushing a possible autosave.
        const doc = await request('/api/projects/' + row.projectId + '/editor');
        const result = await request('/api/library/' + row.projectId, {method:'PATCH',headers:{'Content-Type':'application/json'},body:JSON.stringify({...body,revision:doc.revision,generation:doc.generation ?? 0})});
        if (row.projectId === current()) {
          if (result.archived || result.deleted) await fallback();
          else await open(result);
        }
      }
      if (!row.deleted && !row.archived) {
        button('Abrir', async () => { await flush(); await open(await request('/api/projects/' + row.projectId + '/editor')); element.close(); }, 'Abriendo «' + row.name + '»…');
        button('Renombrar', async () => { const name = window.prompt('Nombre del proyecto',row.name); if (name?.trim()) await manage({name}); });
        button('Duplicar', async () => { await flush(); await post('/api/library/' + row.projectId + '/duplicate'); }, 'Duplicando «' + row.name + '»…');
        button(row.empty ? 'Añadir video' : row.available ? 'Reemplazar video' : 'Revincular video', async () => {
          if (!row.empty && row.available && !window.confirm('Se reemplazará el video y se vaciarán los subtítulos. El video anterior se conservará para volver al original. ¿Continuar?')) return;
          await flush(); importInto(row, !row.empty && !row.available ? 'relink' : 'replace'); element.close();
        });
        button('Archivar', () => manage({state:'archived'}));
      } else button('Restaurar', () => manage({state:'active'}));
      if (!row.deleted) button('A la papelera', async () => { if (window.confirm('¿Mover «' + row.name + '» a la papelera? Podrás restaurarlo.')) await manage({state:'trash'}); });
      card.append(actions); list.append(card);
    }
    if (focus && !loading) {
      const card = Array.from(list.children).find(node => node.dataset.projectId === focus.id);
      if (element.open && (document.activeElement === document.body || document.activeElement === element)) {
        Array.from(card?.querySelectorAll('button') ?? []).find(node => node.textContent === focus.text)?.focus();
      }
      focus = null;
    }
  }
  async function run(action, activity = 'Actualizando la biblioteca…') {
    if (loading) return;
    loading = true; status(activity); render();
    try { await action(); await refresh(); status(); }
    catch (error) { status(error.message, true); if (!element.open) notify(error.message,true); }
    finally { loading = false; render(); }
  }
  function load() { return run(flush, 'Cargando proyectos…'); }
  $('projects-button').addEventListener('click', () => { if (!element.open) element.showModal(); load(); });
  $('library-filter').addEventListener('change',render);
  $('new-project').addEventListener('click', () => run(async () => {
    const name = window.prompt('Nombre del proyecto','Nuevo proyecto'); if (!name?.trim()) return;
    await flush(); await open(await post('/api/library',{name})); element.close();
  }));
  $('library-import').addEventListener('click', () => { element.close(); importNew(); });
  const timer = setInterval(() => { if (element.open && !loading) refresh().catch(error => notify(error.message,true)); },5000);
  window.addEventListener('pagehide',() => clearInterval(timer),{once:true});
}
