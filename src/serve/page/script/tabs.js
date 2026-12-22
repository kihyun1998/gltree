function updateTab(repo) {
  const tab = [...query('#tabs').children].find(b => b.dataset.r === repo.name);
  if (!tab) return;
  tab.querySelector('.n').outerHTML = repo.open == null
    ? '<span class="n"></span>' : openCountHtml(repo.open, 'n');
  const dot = tab.querySelector('.dot'), quiet = page.quiet && repo.name === page.repo;
  const state = repo.state === 'ready' || quiet && repo.state === 'reading' ? '' : repo.state;
  dot.className = 'dot ' + state;
  dot.hidden = !state;
  dot.setAttribute('aria-label', state === 'failed' ? 'read failed' : 'reading');
  tab.title = state === 'failed' ? String(repo.error) : '';
}

function markCurrentTab() {
  [...query('#tabs').children].forEach(tab => {
    const on = tab.dataset.r === page.repo;
    tab.classList.toggle('on', on);
    if (on) tab.setAttribute('aria-current', 'page');
    else tab.removeAttribute('aria-current');
  });
}

function repoFromHash() {
  let hash = '';
  try {
    hash = decodeURIComponent(location.hash.slice(1));
  } catch (e) {}
  return page.repos.includes(hash) ? hash : null;
}

function clearTree(html) {
  hideResults();
  query('#err').hidden = true;
  query('#m').innerHTML = html;
  setRefreshButton(false, 'Refresh');
  updateStamp();
  markCurrentTab();
}

function showRepo(name) {
  switchRepo(name);
  query('#rf').disabled = query('#find').disabled = false;
  clearTree('<div class="empty">Reading…</div>');
  loadFamilies();
}

function showNothing() {
  switchRepo(null);
  query('#rf').disabled = query('#find').disabled = true;
  clearTree('<div class="empty">No repo is registered, and gltree was started outside a clone.'
    + '<button class="btn" id="to-set">Add a repo in Settings</button></div>');
  query('#find').placeholder = 'Nothing to search';
}

const tabHtml = name => '<button class="tab" data-r="' + escapeHtml(name)
  + '"><span class="dot" role="img" hidden></span><span>' + escapeHtml(name)
  + '</span><span class="n"></span></button>';

function drawTabs() {
  const tabs = query('#tabs'), active = document.activeElement;
  const held = tabs.contains(active) ? active.dataset.r : null;
  tabs.innerHTML = page.repos.map(tabHtml).join('');
  tabs.hidden = !page.repos.length;
  if (held !== null) {
    const tab = [...tabs.children].find(e => e.dataset.r === held) || tabs.firstElementChild;
    if (tab) focusTarget(tab);
  }
}

const shownRepo = listing => listing && listing.repos.find(repo => repo.name === page.repo);

const reposShown = listing =>
  JSON.stringify([listing.showing, listing.repos.map(repo => [repo.name, repo.path])]);

function takeListing(value) {
  const before = page.listing, path = shownRepo(before)?.path;
  const moved = !before || reposShown(before) !== reposShown(value);
  keepListing(value);
  if (moved) drawTabs();
  value.repos.forEach(updateTab);
  if (moved) showListed(before, path);
  drawRepoList();
}

function showListed(before, path) {
  const { showing } = page.listing;
  if (showing !== 'registered') {
    if (before && before.showing === showing) return;
    history.replaceState(null, '', location.pathname + location.search);
    if (showing === 'nothing') showNothing();
    else showRepo(null);
    return;
  }
  if (path !== undefined && shownRepo(page.listing)?.path === path) return markCurrentTab();
  const named = repoFromHash(), name = named ?? page.repos[0];
  if (named === null) history.replaceState(null, '', '#' + encodeURIComponent(name));
  showRepo(name);
}

async function boot() {
  query('#tabs').onclick = e => {
    const tab = e.target.closest('[data-r]');
    if (tab) location.hash = encodeURIComponent(tab.dataset.r);
  };
  addEventListener('hashchange', () => {
    const name = repoFromHash();
    if (name === null || name === page.repo) return;
    closeSettings(false);
    showRepo(name);
  });
  document.addEventListener('visibilitychange', onVisibility);
  loadSettings();
  await watchList();
  if (!page.listing) loadFamilies();
}
