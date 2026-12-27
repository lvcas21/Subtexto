// All project transitions flush the editor before modifying its durable document.
export function setupLibrary({element, request, flush, open, importNew, importInto, current, busy, notify, fallback}) {
  const $ = id => document.getElementById(id);
  let rows = [];
  let loading = false;
  async function refresh() {
    rows = await request('/api/library');
    render();
  }
  const post = (path, body) => request(path, {method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body ?? {})});
  function render() {
    const filter = $('library-filter').value;
    const visible = rows.filter(row => filter === 'trash' ? row.deleted : filter === 'archived' ? row.archived && !row.deleted : !row.deleted && !row.archived);
    const list = $('project-library');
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
        card.append(progress);
      }
      const actions = document.createElement('div'); actions.className = 'library-actions';
      function button(text, action) {
        const node = document.createElement('button'); node.type = 'button'; node.className = 'button secondary'; node.textContent = text;
        node.disabled = loading;
        node.addEventListener('click', () => run(action)); actions.append(node);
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
        button('Abrir', async () => { await flush(); await open(await request('/api/projects/' + row.projectId + '/editor')); element.close(); });
        button('Renombrar', async () => { const name = window.prompt('Nombre del proyecto',row.name); if (name?.trim()) await manage({name}); });
        button('Duplicar', async () => { await flush(); await post('/api/library/' + row.projectId + '/duplicate'); });
        button(row.empty ? 'Añadir video' : row.available ? 'Reemplazar video' : 'Revincular video', async () => {
          if (!row.empty && row.available && !window.confirm('Se reemplazará el video y se vaciarán los subtítulos. El video anterior se conservará para volver al original. ¿Continuar?')) return;
          await flush(); importInto(row, !row.empty && !row.available ? 'relink' : 'replace'); element.close();
        });
        button('Archivar', () => manage({state:'archived'}));
      } else button('Restaurar', () => manage({state:'active'}));
      if (!row.deleted) button('A la papelera', async () => { if (window.confirm('¿Mover «' + row.name + '» a la papelera? Podrás restaurarlo.')) await manage({state:'trash'}); });
      card.append(actions); list.append(card);
    }
  }
  async function run(action) {
    if (loading) return;
    loading = true; render();
    try { await action(); await refresh(); } catch (error) { notify(error.message,true); }
    finally { loading = false; render(); }
  }
  $('projects-button').addEventListener('click', () => run(async () => { await flush(); await refresh(); element.showModal(); }));
  $('library-filter').addEventListener('change',render);
  $('new-project').addEventListener('click', () => run(async () => {
    const name = window.prompt('Nombre del proyecto','Nuevo proyecto'); if (!name?.trim()) return;
    await flush(); await open(await post('/api/library',{name})); element.close();
  }));
  $('library-import').addEventListener('click', () => { element.close(); importNew(); });
  const timer = setInterval(() => { if (element.open && !loading) refresh().catch(error => notify(error.message,true)); },5000);
  window.addEventListener('pagehide',() => clearInterval(timer),{once:true});
}
