
const params = new URLSearchParams(location.search);
const NAMES = { A: 'Header band', B: 'A card per version', C: 'Version beside its rows', now: 'As it is today' };
const VARIANT = NAMES[params.get('variant')] ? params.get('variant') : 'A';
const SCENES = { three: '3 versions', eight: '8 versions', one: '1 version' };
const SCENE = SCENES[params.get('scene')] ? params.get('scene') : 'three';
document.documentElement.dataset.v = VARIANT;
const STARTS = ['Export', 'The search box', 'A saved filter', 'The sign-in page', 'Import', 'The audit log', 'A long table', 'Keyboard focus', 'The invoice list', 'A failed upload'];
const ENDS = ['keeps the column order the reader chose', 'says why it is empty instead of showing nothing', 'remembers the last choice after a restart', 'answers within a second on a large account',
  'shows the reader\'s own time zone', 'no longer loses a line when two people edit at once',
  'names the file and the line it stopped at, offers to go on from there, and keeps what was read before it stopped, so that a long run is not started over'];
let count = 100, seed = 7;
const rand = n => (seed = seed * 1103515245 + 12345 & 0x7fffffff) % n;
const item = (title, closed, labels, children = []) => {
  const under = children.flatMap(c => [c, ...c.children]);
  return { number: ++count, title, state: closed ? 'closed' : 'open', children, total: under.length, closed: under.filter(c => c.state === 'closed').length, labels, extra: {},
    url: null, blocked_by_open: [], blocks: [], from: null, related: [], closed_at: closed ? '2026-12-' + (10 + count % 9) + 'T09:00:00Z' : null };
};
const title = () => STARTS[rand(10)] + ' ' + ENDS[rand(12) ? rand(6) : 6];
const root = (closed, label) => item(title(), closed, label ? ['target::' + label] : [],
  rand(3) ? [] : Array.from({ length: 2 + rand(4) }, () => item(title(), closed || rand(2) === 0, [], rand(5) ? [] : [item(title(), closed, [])])));
const PLAN = {
  three: [['0.13', 46, 8], ['0.14', 2, 36], ['0.15', 0, 4]],
  eight: [['0.13', 12, 4], ['0.14', 9, 0], ['0.15', 3, 9], ['0.16', 1, 6], ['0.17', 0, 3], ['0.18', 0, 12], ['1.0', 0, 5], ['someday', 0, 7]],
  one: [['0.13', 6, 14]],
}[SCENE];
const roots = [], groups = [];
const fill = (value, done, open, released) => {
  const made = Array.from({ length: done + open }, (_, i) => root(i < done, value));
  roots.push(...made);
  groups.push({ value, roots: made.map(r => r.number), done, open, released });
};
PLAN.forEach(([value, done, open]) => fill(value, done, open, false));
if (groups[1]) {
  const both = roots.find(r => r.number === groups[1].roots.at(-1));
  both.labels.push('target::' + groups[0].value);
  groups[0].roots.push(both.number);
  groups[0].open++;
}
fill(null, 60, 5, false);
fill('0.12', 9, 1, true);
fill('0.11', 14, 0, true);
window.fetch = async path => {
  const url = new URL(path, 'http://stub.example');
  await new Promise(done => setTimeout(done, 40));
  const answer = value => ({ ok: true, status: 200, json: async () => value });
  if (url.pathname === '/api/repos') return answer({ version: 6, repos: [] });
  if (url.pathname.startsWith('/api/tree/')) return answer({ roots: roots.filter(r => r.number === +url.pathname.split('/').pop()) });
  if (url.pathname.startsWith('/api/item/')) return { ok: false, status: 502, json: async () => ({ error: 'the prototype has no issue text' }) };
  return answer({ version: 6, repo: null, state: 'ready', error: null, read_at: new Date().toISOString(), badges: [{ prefix: 'target::', name: 'Target', extra: null, missing: null, version: true }], versions: groups, tree: { version: 5, roots } });
};
