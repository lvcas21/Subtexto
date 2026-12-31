// The server rewrites the documents: only the content decides whether they are the same.
export function sameCaptions(first, second) {
  const content = list => JSON.stringify(list.map(({start, end, text, words}) => [start, end, text, (words ?? []).map(word => [word.start, word.end, word.text])]));
  return content(first) === content(second);
}

// Serializes durable saves and keeps each logical project's revision independent.
export class ProjectSaver {
  constructor({persist, cache, status, delay = 250}) {
    Object.assign(this, {persist, cache, status, delay});
    this.revisions = new Map();
    this.generations = new Map();
    this.pending = new Map();
    this.running = null;
    this.timer = null;
    this.writerId = crypto.randomUUID();
    this.sequence = 0;
  }
  register(document) {
    this.revisions.set(document.projectId, document.revision);
    this.generations.set(document.projectId, document.generation ?? 0);
  }
  enqueue(data) {
    const snapshot = structuredClone(data);
    snapshot.revision = this.revisions.get(data.projectId) ?? data.revision ?? 0;
    snapshot.generation = this.generations.get(data.projectId) ?? 0;
    snapshot.writerId = this.writerId;
    snapshot.sequence = ++this.sequence;
    this.pending.set(data.projectId, snapshot);
    this.cache({...snapshot, dirty:true});
    this.status(data.projectId, 'saving');
    clearTimeout(this.timer);
    this.timer = setTimeout(() => { this.flush().catch(() => {}); }, this.delay);
  }
  // The caller keeps the discarded draft.
  discard(projectId) {
    const draft = this.pending.get(projectId);
    this.pending.delete(projectId);
    return draft;
  }
  flush() {
    clearTimeout(this.timer);
    if (this.running) return this.running;
    this.running = this.drain().finally(() => { this.running = null; });
    return this.running;
  }
  async drain() {
    while (this.pending.size) {
      const [key, data] = this.pending.entries().next().value;
      this.pending.delete(key);
      data.revision = this.revisions.get(key) ?? data.revision;
      data.generation = this.generations.get(key) ?? data.generation;
      try {
        const document = await this.persist(data);
        this.revisions.set(key, document.revision);
        const latest = this.pending.get(key) || data;
        this.cache({...latest, revision:document.revision, dirty:this.pending.has(key)});
        this.status(key, this.pending.has(key) ? 'saving' : 'saved');
      } catch (error) {
        clearTimeout(this.timer);
        if (!this.pending.has(key)) this.pending.set(key, data);
        this.status(key, 'error', error);
        throw error;
      }
    }
    clearTimeout(this.timer);
  }
}
