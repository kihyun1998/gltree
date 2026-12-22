
const params = new URLSearchParams(location.search);
const VARIANT = ['A', 'B', 'C'].includes(params.get('variant')) ? params.get('variant') : 'A';
const SCENES = { two: '2 repos', twelve: '12 repos', none: 'No repo yet', failed: 'A read failed', snapshot: '--snapshot' };
const SCENE = SCENES[params.get('scene')] ? params.get('scene') : 'two';
const CLONE = 'D:\\work\\notes-app';
const repo = (name, path, open, error) => ({ name, path, open, error, state: error ? 'failed' : 'ready', at: Date.now() - 18 * 60000 });
const TWO = () => [repo('storefront', 'D:\\work\\storefront', 23), repo('design-kit', 'C:\\Users\\me\\code\\design-kit', 7)];
const S = {
  on: true, every: 60, theme: 'system', open: false, pop: null, confirm: null, adding: false, alsoClone: true,
  add: { path: '', name: '', busy: false, error: '' }, cloneAt: Date.now() - 18 * 60000,
  repos: { two: TWO, none: () => [], snapshot: () => [],
    failed: () => [repo('storefront', 'D:\\work\\storefront', 23), repo('old-site', 'D:\\archive\\old-site', null, 'the clone D:\\archive\\old-site is gone')],
    twelve: () => TWO().concat(['billing', 'mobile-app', 'docs-site', 'search-service', 'auth-gateway', 'data-pipeline', 'admin-console', 'release-tools', 'localisation-and-translation-workbench'].map((n, i) => repo(n, 'D:\\work\\' + n, i * 9 % 41)),
      [repo('customer-portal', 'C:\\Users\\me\\Documents\\Projects\\2026\\client-work\\frontend\\applications\\customer-portal-and-self-service-console', 112)]),
  }[SCENE](),
};
const treeOf = seed => {
  const words = ['Search finds an item by its number', 'Export keeps the column order', 'The menu closes on Escape', 'A slow answer never replaces a newer one', 'Dates follow the reader\'s locale', 'Sign-in survives a restart', 'The list says why it is empty', 'Keyboard focus stays on the row'];
  let n = 10 + seed;
  const node = (title, closed, children) => {
    const all = children.flatMap(c => [c].concat(c.under));
    return { number: ++n, title, state: closed ? 'closed' : 'open', children, under: all, total: all.length, closed: all.filter(c => c.state === 'closed').length,
      labels: closed ? [] : ['feature'], extra: {}, url: null, blocked_by_open: [], blocks: [], from: null, related: [], closed_at: closed ? '2026-12-1' + n % 9 + 'T09:00:00Z' : null };
  };
  return { version: 5, roots: words.map((w, i) => node(w, i > 5, i % 2 ? [] : words.slice(0, 3 + i % 4).map((x, k) => node(x, i > 5 || k < i % 3 + 1, [])))) };
};
const TREES = {};
const wait = ms => new Promise(done => setTimeout(done, ms));
window.fetch = async (path, { method = 'GET' } = {}) => {
  const url = new URL(path, 'http://stub.example'), name = url.searchParams.get('repo');
  const at = S.repos.find(r => r.name === name);
  const answer = value => ({ ok: true, status: 200, json: async () => value });
  await wait(url.pathname === '/api/refresh' ? 900 : 60);
  if (url.pathname === '/api/repos') return answer({ version: 6, repos: S.repos.map(r => ({ name: r.name, state: r.state, error: r.error || null, read_at: null, families: 8, open: r.state === 'ready' ? r.open : null })) });
  const seed = name ? name.length : 3, tree = TREES[seed] ||= treeOf(seed);
  if (url.pathname.startsWith('/api/tree/')) return answer({ roots: tree.roots.filter(r => r.number === +url.pathname.split('/').pop()) });
  if (url.pathname.startsWith('/api/item/')) return { ok: false, status: 502, json: async () => ({ error: 'the prototype has no issue text' }) };
  if (url.pathname === '/api/refresh' && !(at && at.error)) at ? at.at = Date.now() : S.cloneAt = Date.now();
  if (at && at.error) return answer({ version: 6, repo: name, state: 'failed', error: at.error, read_at: null, badges: [], versions: null, tree: null });
  if (at && at.state === 'reading') return answer({ version: 6, repo: name, state: 'reading', error: null, read_at: null, badges: [], versions: null, tree: null });
  return answer({ version: 6, repo: name, state: 'ready', error: null, read_at: new Date(at ? at.at : S.cloneAt).toISOString(), badges: [], versions: null, tree });
};
