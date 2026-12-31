// Sections, search and texts of the Proyectos view, without DOM.
const plain = text => text.normalize('NFD').replace(/\p{M}/gu, '').toLocaleLowerCase('es').trim();

export function section(row) {
  return row.deleted ? 'trash' : row.archived ? 'archived' : 'active';
}

export function countSections(rows) {
  const counts = {active:0, archived:0, trash:0};
  for (const row of rows) counts[section(row)]++;
  return counts;
}

// Every word must appear in the name, ignoring case and accents.
export function filterProjects(rows, {filter = 'active', query = ''} = {}) {
  const words = plain(query).split(/\s+/).filter(Boolean);
  return rows.filter(row => section(row) === filter && words.every(word => plain(row.name).includes(word)));
}

export function summary(total, visible, searching) {
  const projects = total === 1 ? '1 proyecto' : total + ' proyectos';
  if (!searching) return projects;
  return visible + ' de ' + projects + (visible === 1 ? ' coincide' : ' coinciden') + ' con la búsqueda';
}
