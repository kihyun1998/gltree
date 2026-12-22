
const EVERY = [[15, '15 min'], [30, '30 min'], [60, '1 hour'], [180, '3 hours'], [720, '12 hours']];
const THEMES = [['system', 'System'], ['light', 'Light'], ['dark', 'Dark']];
const NAMES = { A: 'A page of its own', B: 'A side panel', C: 'In place, no settings page' };
const SNAP = 'Not used now: this server was started with --snapshot and shows that file only.';
const h = escapeHtml, clock = t => new Date(t).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
const everyName = () => EVERY.find(e => e[0] === S.every)[1];
const lastRead = () => page.data && page.data.read_at ? +new Date(page.data.read_at) : null;
function nextText(form) {
  if (!S.on) return form === 'short' ? 'auto off' : 'Off. Press Refresh to read again.';
  const last = lastRead();
  if (!last) return form === 'short' ? 'auto on' : 'On, every ' + everyName() + '.';
  const at = last + S.every * 60000, left = Math.max(0, Math.round((at - Date.now()) / 60000));
  if (form === 'short') return left ? 'next ' + clock(at) : 'next now';
  return left ? 'Next read at ' + clock(at) + ', in ' + (left < 60 ? left + ' min' : Math.floor(left / 60) + ' h ' + left % 60 + ' min') : 'Next read is due now';
}
const next = form => '<span data-next="' + form + '">' + h(nextText(form)) + '</span>';
const switchHtml = label => '<button class="switch' + (S.on ? ' on' : '') + '" role="switch" aria-checked="' + S.on + '" data-act="on" data-k="on" aria-label="Automatic refresh"><i></i>' + label + '</button>';
const segHtml = (act, label, options, chosen, off) => '<div class="seg" role="radiogroup" aria-label="' + label + '"' + (off ? ' style="opacity:.45"' : '') + '>'
  + options.map(([v, t]) => '<button role="radio" data-act="' + act + '" data-v="' + v + '" data-k="' + act + v + '" aria-checked="' + (v === chosen) + '" tabindex="' + (v === chosen ? 0 : -1) + '"' + (off ? ' disabled' : '') + '>' + t + '</button>').join('') + '</div>';
const everySeg = () => segHtml('every', 'Read again every', EVERY, S.every, !S.on);
const themeSeg = () => segHtml('theme', 'Theme', THEMES, S.theme);
const pathIn = () => '<div><label class="p-lab" for="p-path">Path of a clone</label><input class="p-in' + (S.add.error ? ' bad' : '') + '" id="p-path" data-k="path" data-f="path" placeholder="D:\\work\\my-project" value="' + h(S.add.path) + '"' + (S.add.error ? ' aria-invalid="true" aria-describedby="p-err"' : '') + '></div>';
const nameIn = () => '<div><label class="p-lab" for="p-name">Name (optional)</label><input class="p-in" id="p-name" data-k="name" data-f="name" placeholder="from the project" value="' + h(S.add.name) + '"></div>';
const addBtn = () => '<button class="p-btn main" data-act="add" data-k="add"' + (S.add.busy ? ' disabled' : '') + '>' + (S.add.busy ? 'Adding…' : 'Add') + '</button>';
const errHtml = () => '<div class="p-err" id="p-err" role="alert">' + h(S.add.error) + '</div>';
const firstNote = () => S.repos.length ? '' : '<div class="p-note">No repo is registered, so this page shows the clone gltree was started in. Once you add one, it shows registered repos only.<label><input type="checkbox" data-act="also" data-k="also"' + (S.alsoClone ? ' checked' : '') + '> Also register this clone (' + h(CLONE) + ')</label></div>';
const stateText = r => r.state === 'failed' ? 'Read failed: ' + r.error : r.state === 'reading' ? 'Reading…' : r.open + ' left';
const askHtml = r => '<div class="p-ask" role="group" aria-label="Remove ' + h(r.name) + '"><span>Take it off the list? The clone stays on disk.</span><button class="p-btn warn" data-act="remove" data-v="' + h(r.name) + '" data-k="remove">Remove</button><button class="p-btn" data-act="keep" data-k="keep">Keep</button></div>';
const repoRow = r => '<div class="p-repo"><div class="w"><b>' + h(r.name) + '</b> <span class="s ' + r.state + '">' + h(stateText(r)) + '</span><div class="p-path">' + h(r.path) + '</div>' + (S.confirm === r.name ? askHtml(r) : '') + '</div>'
  + (S.confirm === r.name ? '' : '<button class="p-btn" data-act="ask" data-v="' + h(r.name) + '" data-k="ask' + h(r.name) + '" aria-label="Remove ' + h(r.name) + '">Remove</button>') + '</div>';
const gear = () => '<button class="gear" data-act="open" data-k="gear" aria-expanded="' + S.open + '">⚙ Settings</button>';

function drawA() {
  bar.innerHTML = gear();
  document.querySelector('main').style.display = S.open ? 'none' : '';
  host.className = S.open ? 'a-main' : '';
  host.innerHTML = !S.open ? '' : '<div class="a-in"><button class="back" data-act="open" data-k="back">← Back to the tree</button><h2>Settings</h2><p class="p-sub">Changes apply at once.</p>'
    + '<section class="a-sec"><div><h3>Automatic refresh</h3><div class="p-sub">Reads the repo shown, while this page is visible.</div></div><div><p class="a-now">' + next('long') + '</p><div class="a-row">' + switchHtml(S.on ? 'On' : 'Off') + everySeg() + '</div></div></section>'
    + '<section class="a-sec"><div><h3>Repos</h3><div class="p-sub">Each is a clone on this computer, shown as a tab.</div></div><div>' + (SCENE === 'snapshot' ? '<div class="p-note">' + SNAP + '</div>'
      : firstNote() + '<div class="a-add"' + (S.repos.length ? '' : ' style="margin-top:14px"') + '>' + pathIn() + nameIn() + addBtn() + '</div>' + errHtml() + (S.repos.length ? '<div class="a-list">' + S.repos.map(repoRow).join('') + '</div>' : '')) + '</div></section>'
    + '<section class="a-sec"><div><h3>Theme</h3></div><div>' + themeSeg() + '</div></section></div>';
}

function drawB() {
  bar.innerHTML = gear();
  document.body.classList.toggle('b-open', S.open);
  host.innerHTML = !S.open ? '' : '<aside class="b-panel" role="dialog" aria-label="Settings"><div class="b-head"><h2>Settings</h2><button class="p-btn" data-act="open" data-k="close">Close</button></div><div class="b-body">'
    + '<section class="b-sec"><h3>Automatic refresh ' + switchHtml('') + '</h3><div class="p-sub">' + next('long') + '</div><div style="margin-top:12px">' + everySeg() + '</div></section>'
    + '<section class="b-sec"><h3>Theme ' + themeSeg() + '</h3></section>'
    + '<section class="b-sec"><h3>Repos ' + (SCENE === 'snapshot' || S.adding ? '' : '<button class="p-btn" data-act="adding" data-k="adding">Add a repo</button>') + '</h3>'
    + (SCENE === 'snapshot' ? '<div class="p-note">' + SNAP + '</div>'
      : (S.adding ? '<div class="p-form">' + firstNote() + pathIn() + nameIn() + errHtml() + '<div class="p-ask" style="margin:0">' + addBtn() + '<button class="p-btn" data-act="adding" data-k="cancel">Cancel</button></div></div>' : '')
        + '<div>' + (S.repos.length ? S.repos.map(repoRow).join('') : S.adding ? '' : '<div class="p-sub">None registered. This page shows the clone gltree was started in.</div>') + '</div>') + '</section></div></aside>';
}

function popHtml() {
  if (S.pop === 'refresh') return '<h3>Automatic refresh ' + switchHtml('') + '</h3><div class="p-sub">' + next('long') + '</div>' + everySeg() + '<div class="p-sub">Reads the repo shown, while this page is visible.</div>';
  if (S.pop === 'theme') return '<h3>Theme</h3>' + themeSeg();
  if (S.pop === 'add') return '<h3>Add a repo</h3>' + firstNote() + pathIn() + nameIn() + errHtml() + '<div>' + addBtn() + '</div>';
  const r = S.repos.find(x => 'repo:' + x.name === S.pop);
  return r ? '<h3>' + h(r.name) + '</h3><div class="p-sub">' + h(stateText(r)) + '</div><div class="p-path">' + h(r.path) + '</div>' + (S.confirm === r.name ? askHtml(r) : '<div><button class="p-btn" data-act="ask" data-v="' + h(r.name) + '" data-k="ask">Remove from the list</button></div>') : '';
}
const popBtn = (pop, cls, text, label) => '<button class="' + cls + '" data-act="pop" data-v="' + h(pop) + '" data-k="pop' + h(pop) + '" aria-haspopup="dialog" aria-expanded="' + (S.pop === pop) + '"' + (label ? ' aria-label="' + h(label) + '"' : '') + '>' + text + '</button>';
function decorateTabs() {
  const tabs = document.querySelector('#tabs');
  tabs.querySelectorAll('.c-x').forEach(e => e.remove());
  tabs.hidden = false;
  tabs.querySelectorAll('.tab').forEach(tab => tab.insertAdjacentHTML('afterend', popBtn('repo:' + tab.dataset.r, 'c-dots c-x', '⋯', 'About ' + tab.dataset.r)));
  if (!S.repos.length) tabs.insertAdjacentHTML('beforeend', '<span class="c-strip c-x">' + (SCENE === 'snapshot' ? 'tracker.json. Registered repos are not used with --snapshot.' : 'This clone: ' + h(CLONE)) + '</span>');
  if (SCENE !== 'snapshot') tabs.insertAdjacentHTML('beforeend', popBtn('add', 'tab c-x', '+ Add a repo'));
}
function drawC() {
  document.querySelector('#at').style.display = 'none';
  const last = lastRead();
  bar.innerHTML = popBtn('refresh', 'c-stamp', (last ? 'Read ' + clock(last) + ' · ' : '') + next('short') + ' ▾') + popBtn('theme', 'gear', '◐', 'Theme');
  decorateTabs();
  const body = S.pop ? popHtml() : '';
  host.innerHTML = body ? '<div class="c-pop" role="dialog" aria-label="' + h(S.pop) + '">' + body + '</div>' : '';
  const anchor = body && document.querySelector('[data-act=pop][aria-expanded=true]');
  if (anchor) {
    const box = anchor.getBoundingClientRect(), pop = host.firstChild;
    pop.style.top = box.bottom + 8 + 'px';
    pop.style.left = Math.max(12, Math.min(box.left, innerWidth - pop.offsetWidth - 12)) + 'px';
  }
}

const bar = document.createElement('span'), host = document.createElement('div');
bar.style.cssText = 'display:inline-flex;gap:8px;align-items:center';
document.querySelector('.top .in').append(bar);
document.querySelector('main').before(host);

function draw(focus) {
  const active = document.activeElement, k = focus || active && active.dataset.k, at = active && active.selectionStart;
  const scroller = host.querySelector('.b-body') || host, top = scroller.scrollTop;
  ({ A: drawA, B: drawB, C: drawC })[VARIANT]();
  (host.querySelector('.b-body') || host).scrollTop = top;
  const to = k && [...document.querySelectorAll('[data-k]')].find(e => e.dataset.k === k);
  if (to) {
    to.focus({ preventScroll: !focus });
    if (at != null && to.setSelectionRange && !focus) to.setSelectionRange(at, at);
  }
}
function retab(show) {
  const tabs = document.querySelector('#tabs');
  listRepos(S.repos.map(r => r.name));
  tabs.innerHTML = page.repos.map(tabHtml).join('');
  tabs.hidden = !page.repos.length;
  tabs.onclick = e => {
    const tab = e.target.closest('[data-r]');
    if (tab) location.hash = encodeURIComponent(tab.dataset.r);
  };
  refreshTabs();
  if (show !== undefined) {
    history.replaceState(null, '', show === null ? '#' : '#' + encodeURIComponent(show));
    showRepo(show);
  } else markCurrentTab();
}
async function addRepo() {
  const path = S.add.path.trim(), name = S.add.name.trim() || path.split(/[\\/]/).filter(Boolean).pop() || '';
  const refuse = why => { Object.assign(S.add, { busy: false, error: why }); draw('path'); };
  if (!path) return refuse('Give the path of a clone.');
  S.add.busy = true;
  S.add.error = '';
  draw();
  await wait(700);
  if (/not-git/.test(path)) return refuse('`' + path + '` is not a git clone');
  if (S.repos.some(r => r.name === name)) return refuse('a repo is already registered as `' + name + '`; give another name');
  const first = !S.repos.length;
  if (first && S.alsoClone && path !== CLONE) S.repos.push(repo('notes-app', CLONE, 14));
  const added = { ...repo(name, path, 31), state: 'reading' };
  S.repos.push(added);
  S.add = { path: '', name: '', busy: false, error: '' };
  S.adding = false;
  S.pop = null;
  retab(first ? S.repos[0].name : undefined);
  draw(VARIANT === 'A' ? 'path' : VARIANT === 'B' ? 'adding' : 'popadd');
  await wait(3500);
  Object.assign(added, { state: 'ready', at: Date.now() });
  refreshTabs();
  draw();
}
function removeRepo(name) {
  S.repos = S.repos.filter(r => r.name !== name);
  S.confirm = S.pop = null;
  retab(page.repo === name ? (S.repos[0] ? S.repos[0].name : null) : undefined);
  draw(VARIANT === 'A' ? 'path' : VARIANT === 'B' ? 'adding' : 'popadd');
}
const readIfDue = () => { if (S.on && lastRead() && lastRead() + S.every * 60000 <= Date.now()) refresh(); };
const ACTS = {
  open() { S.open = !S.open; S.confirm = null; draw(S.open ? (VARIANT === 'A' ? 'back' : 'close') : 'gear'); },
  on() { S.on = !S.on; draw(); readIfDue(); },
  every(v) { S.every = +v; draw('every' + v); readIfDue(); },
  theme(v) {
    S.theme = v;
    if (v === 'system') delete document.documentElement.dataset.theme;
    else document.documentElement.dataset.theme = v;
    draw('theme' + v);
  },
  add: addRepo,
  adding() { S.adding = !S.adding; S.add.error = ''; draw(S.adding ? 'path' : 'adding'); },
  also() { S.alsoClone = !S.alsoClone; },
  ask(v) { S.confirm = v; draw('keep'); },
  keep() { const was = S.confirm; S.confirm = null; draw(VARIANT === 'C' ? 'ask' : 'ask' + was); },
  remove: removeRepo,
  pop(v) { S.pop = S.pop === v ? null : v; S.confirm = null; S.add.error = ''; draw(S.pop === 'add' ? 'path' : 'pop' + v); },
};
document.addEventListener('click', e => {
  const act = e.target.closest('[data-act]');
  if (act) {
    e.stopPropagation();
    return ACTS[act.dataset.act](act.dataset.v);
  }
  if (S.pop && !e.target.closest('.c-pop')) { S.pop = null; draw(); }
}, true);
document.addEventListener('input', e => { if (e.target.dataset.f) S.add[e.target.dataset.f] = e.target.value; });
document.addEventListener('keydown', e => {
  if (e.key === 'Enter' && e.target.dataset.f) addRepo();
  if (e.key === 'Escape' && (S.pop || S.open)) {
    const was = S.pop;
    if (was) { S.pop = null; draw('pop' + was); } else ACTS.open();
  }
  const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
  const radio = e.target.closest && e.target.closest('[role=radio][data-act]');
  if (radio && step) {
    const all = [...radio.parentNode.children], to = all[(all.indexOf(radio) + step + all.length) % all.length];
    e.preventDefault();
    ACTS[to.dataset.act](to.dataset.v);
  } else if ((e.key === 'ArrowLeft' || e.key === 'ArrowRight') && !e.target.closest('input,select,[role=radio],[role=menuitemradio]')) go({ variant: 'ABC'[('ABC'.indexOf(VARIANT) + step + 3) % 3] });
});
const go = change => { location.search = '?' + new URLSearchParams({ variant: VARIANT, scene: SCENE, ...change }); };
const proto = document.createElement('div');
proto.className = 'proto';
proto.innerHTML = '<button data-p="-1" aria-label="Previous variant">←</button><b>' + VARIANT + ': ' + NAMES[VARIANT] + '</b><button data-p="1" aria-label="Next variant">→</button><select aria-label="State">' + Object.entries(SCENES).map(([k, v]) => '<option value="' + k + '"' + (k === SCENE ? ' selected' : '') + '>' + v + '</option>').join('') + '</select><span>prototype</span>';
proto.onclick = e => { if (e.target.dataset.p) go({ variant: 'ABC'[('ABC'.indexOf(VARIANT) + +e.target.dataset.p + 3) % 3] }); };
proto.querySelector('select').onchange = e => go({ scene: e.target.value });
document.body.append(proto);
const stamp = updateStamp;
updateStamp = () => { stamp(); draw(); };
if (VARIANT === 'C') new MutationObserver(() => { if (document.querySelectorAll('#tabs .tab[data-r]').length !== document.querySelectorAll('#tabs .c-dots').length) decorateTabs(); }).observe(document.querySelector('#tabs'), { childList: true });
setInterval(() => document.querySelectorAll('[data-next]').forEach(e => { e.textContent = nextText(e.dataset.next); }), 5000);
draw();
