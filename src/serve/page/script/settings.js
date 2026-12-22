const THEMES = [['system', 'System'], ['light', 'Light'], ['dark', 'Dark']];

const everyLabel = minutes => minutes < 60 ? minutes + ' min'
  : minutes === 60 ? '1 hour' : minutes / 60 + ' hours';

function timeLeft(ms) {
  const minutes = Math.ceil(ms / 60000), hours = Math.floor(minutes / 60), rest = minutes % 60;
  return [hours && hours + ' h', rest && rest + ' min'].filter(Boolean).join(' ');
}

function nextReadText() {
  if (!page.settings) return '';
  if (!page.settings.auto_refresh) return 'Off. Press Refresh to read again.';
  if (page.quiet || refreshBusy()) return 'Reading now…';
  const at = nextReadAt(), now = Date.now();
  if (at === null) return 'On, every ' + everyLabel(page.settings.refresh_minutes) + '.';
  return at > now ? 'Next read at ' + formatMinute(at) + ', in ' + timeLeft(at - now)
    : 'Next read is due now';
}

function setText(selector, text) {
  const element = query(selector);
  if (element.textContent !== text) element.textContent = text;
}

const drawNextRead = () => setText('#set-next', nextReadText());

function drawChoice(selector, choices, chosen, disabled) {
  const group = query(selector);
  if (group.children.length !== choices.length) {
    group.innerHTML = choices.map(([value, label]) => '<button role="radio" data-c="'
      + escapeHtml(value) + '">' + escapeHtml(label) + '</button>').join('');
  }
  [...group.children].forEach(button => {
    markRadio(button, button.dataset.c === String(chosen));
    button.disabled = disabled;
  });
}

function drawSettings() {
  const { auto_refresh, refresh_minutes, refresh_choices, theme } = page.settings;
  const toggle = query('#set-auto');
  toggle.classList.toggle('on', auto_refresh);
  toggle.setAttribute('aria-checked', String(auto_refresh));
  setText('#set-auto span', auto_refresh ? 'On' : 'Off');
  drawChoice('#set-every', refresh_choices.map(minutes => [minutes, everyLabel(minutes)]),
    refresh_minutes, !auto_refresh);
  drawChoice('#set-theme', THEMES, theme, false);
  drawNextRead();
}

function takeSettings(value) {
  keepSettings(value);
  const root = document.documentElement;
  if (value.theme === 'system') root.removeAttribute('data-theme');
  else root.setAttribute('data-theme', value.theme);
  setText('#set-err', value.error ? 'The defaults are in use: ' + value.error : '');
  drawSettings();
  if (page.listing) watchList();
}

function loadSettings() {
  lineUpSettings(async () => {
    try {
      takeSettings(await callApi('GET', '/api/settings'));
    } catch (e) {}
  });
}

function changeSettings(change) {
  lineUpSettings(async () => {
    try {
      takeSettings(await callApi('POST', '/api/settings', change));
    } catch (e) {
      setText('#set-err', 'Not saved: ' + e.message);
    }
  });
}

const settingsShown = () => !query('#set').hidden;

function openSettings() {
  hideResults();
  query('#set').hidden = false;
  query('#stage').classList.add('set-open');
  query('#gear').setAttribute('aria-expanded', 'true');
  query('#set').scrollTop = 0;
  focusTarget(query('#set-back'));
  loadSettings();
  watchList();
}

function closeSettings(focus = true) {
  if (!settingsShown()) return;
  askToRemove(null);
  ['#set-said', '#set-add-err', '#set-gone-err'].forEach(selector => setText(selector, ''));
  query('#set').hidden = true;
  query('#stage').classList.remove('set-open');
  query('#gear').setAttribute('aria-expanded', 'false');
  drawRepoList();
  if (focus) focusTarget(query('#gear'));
}

const REPO_KEYS = ['ask', 'gone', 'keep'];

function repoButton(key, name) {
  return [...document.querySelectorAll('#set-rows [data-' + key + ']')]
    .find(button => button.dataset[key] === name);
}

function repoStateHtml(repo) {
  if (repo.state === 'failed') return '<span class="s failed">Read failed: ' + escapeHtml(repo.error) + '</span>';
  if (repo.state === 'reading') return '<span class="s">Reading…</span>';
  return openCountHtml(repo.open, 's');
}

function repoRowHtml(repo) {
  const name = escapeHtml(repo.name), asked = page.confirming === repo.name;
  return '<li><div class="w"><b>' + name + '</b> ' + repoStateHtml(repo) + '<div class="path">'
    + escapeHtml(repo.path) + '</div>'
    + (asked ? '<div class="ask" role="group" aria-label="Remove ' + name
      + '"><span>Take it off the list? The clone stays on disk.</span><button class="btn warn" data-gone="'
      + name + '">Remove</button><button class="btn" data-keep="' + name + '">Keep</button></div>' : '')
    + '</div>' + (asked ? '' : '<button class="btn" data-ask="' + name + '" aria-label="Remove ' + name
      + '">Remove</button>') + '</li>';
}

function firstRepoText({ showing }) {
  return showing === 'clone'
    ? 'No repo is registered, so this page shows the clone gltree was started in. '
      + 'Once you add one, it shows registered repos only.'
    : 'No repo is registered, and gltree was started outside a clone, so there is nothing to show yet.';
}

function drawRepoList() {
  const listing = page.listing;
  if (!listing) return;
  const snapshot = listing.showing === 'snapshot', none = !listing.repos.length;
  query('#set-snap').hidden = !snapshot;
  query('#set-repos').hidden = snapshot;
  query('#set-first').hidden = !none;
  setText('#set-first>span', none ? firstRepoText(listing) : '');
  query('#set-too-row').hidden = !listing.clone;
  setText('#set-too-row span', listing.clone ? 'Also register this clone (' + listing.clone.path + ')' : '');
  setText('#set-list-err', listing.error ? 'The list cannot be read: ' + listing.error : '');
  drawRepoRows(listing.repos.map(repoRowHtml).join(''));
}

function drawRepoRows(html) {
  if (html === page.repoRows) return;
  const rows = query('#set-rows'), active = document.activeElement;
  const key = rows.contains(active) && REPO_KEYS.find(k => k in active.dataset);
  const name = key && active.dataset[key];
  keepRepoRows(html);
  rows.innerHTML = html;
  if (key) focusTarget(repoButton(key, name) || query('#set-path'));
}

async function changeList(method, path, sent) {
  beginListChange();
  try {
    takeListing(await callApi(method, path, sent));
  } finally {
    endListChange();
    watchLater();
  }
}

async function addRepo(e) {
  e.preventDefault();
  if (page.changingList) return;
  const path = query('#set-path'), name = query('#set-name'), before = page.repos;
  const sent = { path: path.value, name: name.value };
  if (!before.length && page.listing?.clone) sent.clone_too = query('#set-too').checked;
  setText('#set-said', '');
  setText('#set-add-err', '');
  setText('#set-go', 'Adding…');
  try {
    await changeList('POST', '/api/repos', sent);
    path.value = name.value = '';
    setText('#set-said', 'Added ' + page.repos.filter(n => !before.includes(n)).join(' and ') + '.');
    focusTarget(path);
  } catch (error) {
    setText('#set-add-err', error.message);
  }
  setText('#set-go', 'Add');
}

async function removeRepo(name) {
  if (page.changingList) return;
  const at = page.repos.indexOf(name);
  setText('#set-said', '');
  setText('#set-gone-err', '');
  try {
    await changeList('DELETE', '/api/repos?repo=' + encodeURIComponent(name));
    setText('#set-said', 'Removed ' + name + '.');
    const next = page.repos[Math.min(at, page.repos.length - 1)];
    focusTarget(repoButton('ask', next) || query('#set-path'));
  } catch (error) {
    setText('#set-gone-err', 'Not removed: ' + error.message);
  }
}

function confirmRemoval(name) {
  askToRemove(name);
  drawRepoList();
  focusTarget(repoButton('keep', name));
}

function keepRepo() {
  const name = page.confirming;
  askToRemove(null);
  drawRepoList();
  focusTarget(repoButton('ask', name));
}

function chooseSetting(button) {
  if (button.getAttribute('aria-checked') === 'true') return;
  if (button.closest('#set-theme')) changeSettings({ theme: button.dataset.c });
  else changeSettings({ refresh_minutes: +button.dataset.c });
}

function onSettingsClick(e) {
  if (e.target.closest('#set-back')) return closeSettings();
  if (e.target.closest('#set-auto')) return changeSettings({ auto_refresh: !page.settings.auto_refresh });
  const choice = e.target.closest('[data-c]');
  if (choice) return chooseSetting(choice);
  const ask = e.target.closest('[data-ask]');
  if (ask) return confirmRemoval(ask.dataset.ask);
  const gone = e.target.closest('[data-gone]');
  if (gone) return removeRepo(gone.dataset.gone);
  if (e.target.closest('[data-keep]')) keepRepo();
}

function onSettingsKey(e) {
  if (e.key === 'Escape') {
    e.preventDefault();
    if (page.confirming === null) closeSettings();
    else keepRepo();
    return;
  }
  onRadioKey(e, chooseSetting);
}
