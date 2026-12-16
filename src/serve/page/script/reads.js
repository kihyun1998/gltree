function showBanner(message) {
  const banner = query('#err');
  banner.textContent = message;
  banner.hidden = false;
}

function updateStamp() {
  query('#at').textContent = page.data ? 'Read ' + formatClock(page.data.read_at) : '';
  query('#find').placeholder = page.data ? 'Search # or title' : 'Waiting for the full read…';
}

function syncSwitch() {
  const toggle = query('#sd');
  toggle.classList.toggle('on', page.showDone);
  toggle.setAttribute('aria-checked', String(page.showDone));
}

function toggleShowDone() {
  page.showDone = !page.showDone;
  syncSwitch();
  if (page.data) redrawDetail();
}

function paintPage() {
  if (!page.data) return;
  const was = page.selected, detail = query('#det'), top = detail ? detail.scrollTop : 0;
  const restoreFocus = holdFocus(query('#m')), { every, html } = pickRoots();
  page.listedRows = html;
  query('#m').innerHTML = heroHtml(every) + '<div class="split enter"><div>' + listHeadHtml()
    + '<div class="list" id="lst"><span class="hl"></span><div id="rows">' + page.listedRows
    + '</div></div></div><div id="det"></div></div>';
  syncSwitch();
  listResize.disconnect();
  listResize.observe(query('#lst'));
  updateListHead();
  rollCounts();
  moveHighlight();
  updateStamp();
  chooseFamily();
  if (page.selected === was) query('#det').scrollTop = top;
  restoreFocus();
  if (!query('#hits').hidden) runSearch();
}

async function walkFamily(number) {
  const ticket = ++page.treeRequest;
  let root;
  try {
    root = (await callApi('GET', '/api/tree/' + number + repoQuery())).roots[0];
  } catch (e) {
    if (ticket !== page.treeRequest) return;
    const walk = page.walks[number];
    const shown = walk
      ? 'Showing the read of this family at ' + formatClock(walk.at)
      : 'Showing the last full read';
    drawDetail(latestRoot(number), shown + ': ' + e.message);
    return;
  }
  if (ticket !== page.treeRequest || !root) return;
  page.walks[number] = { root, at: Date.now() };
  drawDetail(root);
}

const refreshBusy = () => query('#rf').classList.contains('busy');

function setRefreshButton(busy, label, ok = false) {
  clearTimeout(page.flashTimer);
  const button = query('#rf');
  button.classList.toggle('busy', busy);
  button.classList.toggle('ok', ok);
  button.querySelector('span').textContent = label;
}

function keepFirstRead(value) {
  if (!page.data && value.tree) {
    page.data = value;
    paintPage();
  }
}

function stopReading(message) {
  setRefreshButton(false, 'Refresh');
  if (!page.data) query('#m').innerHTML = '';
  showBanner(message);
}

function takeFamilies(value) {
  const wasBusy = refreshBusy();
  if (value.state === 'reading') {
    keepFirstRead(value);
    if (!wasBusy) setRefreshButton(true, 'Reading…');
    const generation = page.generation;
    setTimeout(() => {
      if (generation === page.generation) loadFamilies();
    }, 1000);
    return;
  }
  refreshTabs();
  if (value.state === 'failed') {
    keepFirstRead(value);
    stopReading((page.data ? 'The refresh failed: ' : 'The read failed: ') + value.error);
    return;
  }
  setRefreshButton(false, wasBusy ? 'Up to date' : 'Refresh', wasBusy);
  page.data = value;
  page.walks = {};
  query('#err').hidden = true;
  paintPage();
  if (wasBusy) page.flashTimer = setTimeout(() => setRefreshButton(false, 'Refresh'), 1400);
}

async function request(method, path, lead) {
  const generation = page.generation;
  let value;
  try {
    value = await callApi(method, path);
  } catch (e) {
    if (generation === page.generation) {
      stopReading(lead + e.message);
      refreshTabs();
    }
    return;
  }
  if (generation === page.generation) takeFamilies(value);
}

function loadFamilies() {
  request('GET', '/api/families' + repoQuery(), 'Cannot read the families: ');
}

function refresh() {
  if (refreshBusy()) return;
  setRefreshButton(true, 'Reading…');
  request('POST', '/api/refresh' + repoQuery(), 'The refresh failed: ');
}
