function updateTab(repo) {
  const tab = [...query('#tabs').children].find(b => b.dataset.r === repo.name);
  if (!tab) return;
  tab.querySelector('.n').outerHTML = repo.open == null
    ? '<span class="n"></span>'
    : '<span class="n' + (repo.open ? '' : ' none') + '">' + escapeHtml(repo.open) + ' left</span>';
  const dot = tab.querySelector('.dot'), state = repo.state === 'ready' ? '' : repo.state;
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

async function refreshTabs() {
  if (!page.repos.length) return;
  clearTimeout(page.tabTimer);
  let value;
  try {
    value = await callApi('GET', '/api/repos');
  } catch (e) {
    return;
  }
  value.repos.forEach(updateTab);
  clearTimeout(page.tabTimer);
  if (value.repos.some(repo => repo.state === 'reading')) {
    page.tabTimer = setTimeout(refreshTabs, 1500);
  }
}

function repoFromHash() {
  let hash = '';
  try {
    hash = decodeURIComponent(location.hash.slice(1));
  } catch (e) {}
  return page.repos.includes(hash) ? hash : null;
}

function showRepo(name) {
  page.repo = name;
  page.generation++;
  page.treeRequest++;
  page.data = null;
  page.selected = null;
  page.selectedGroup = null;
  page.zoom = null;
  page.version = null;
  page.versionMenu = false;
  page.folded = foldedAtFirst();
  page.walks = {};
  resetFolds(null);
  page.aim = null;
  page.last = { root: null, note: null };
  closeIssue();
  page.shownDetail = null;
  page.listedRows = null;
  hideResults();
  query('#err').hidden = true;
  query('#m').innerHTML = '<div class="empty">Reading…</div>';
  setRefreshButton(false, 'Refresh');
  updateStamp();
  markCurrentTab();
  loadFamilies();
}

const tabHtml = name => '<button class="tab" data-r="' + escapeHtml(name)
  + '"><span class="dot" role="img" hidden></span><span>' + escapeHtml(name)
  + '</span><span class="n"></span></button>';

async function boot() {
  let value = null;
  try {
    value = await callApi('GET', '/api/repos');
  } catch (e) {}
  const listed = value && Array.isArray(value.repos);
  page.repos = listed ? value.repos.map(repo => String(repo.name)) : [];
  if (!page.repos.length) {
    loadFamilies();
    return;
  }
  const tabs = query('#tabs');
  tabs.innerHTML = page.repos.map(tabHtml).join('');
  tabs.hidden = false;
  value.repos.forEach(updateTab);
  if (value.repos.some(repo => repo.state === 'reading')) {
    page.tabTimer = setTimeout(refreshTabs, 1500);
  }
  tabs.onclick = e => {
    const tab = e.target.closest('[data-r]');
    if (tab) location.hash = encodeURIComponent(tab.dataset.r);
  };
  addEventListener('hashchange', () => {
    const name = repoFromHash();
    if (name !== null && name !== page.repo) showRepo(name);
  });
  const name = repoFromHash() ?? page.repos[0];
  if (repoFromHash() === null) history.replaceState(null, '', '#' + encodeURIComponent(name));
  showRepo(name);
}
