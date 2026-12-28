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
  flipShowDone();
  syncSwitch();
  if (page.data) redrawDetail();
}

function paintPage() {
  if (!page.data) return;
  const was = page.selected, detail = query('#det'), top = detail ? detail.scrollTop : 0;
  const restoreFocus = holdFocus(query('#m')), { every, html } = pickRoots();
  keepListedRows(html);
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

function rowsInSight(list) {
  return [...list.querySelectorAll('#rows [data-s],#rows [data-x]')]
    .filter(row => row.offsetTop + row.offsetHeight > list.scrollTop)
    .map(row => {
      const key = 's' in row.dataset ? 's' : 'x';
      return { key, value: row.dataset[key], group: row.dataset.sg, from: row.offsetTop - list.scrollTop };
    });
}

function holdListScroll(list) {
  const top = list.scrollTop, rows = top ? rowsInSight(list) : [];
  return () => {
    for (const { key, value, group, from } of rows) {
      const row = byKey(key, value, group);
      if (row) {
        list.scrollTop = row.offsetTop - from;
        return;
      }
    }
    list.scrollTop = top;
  };
}

function settleHero(every) {
  const template = document.createElement('template');
  template.innerHTML = heroHtml(every);
  const fresh = template.content.firstElementChild, hero = query('.hero');
  fresh.querySelectorAll('[data-roll]').forEach(e => { e.textContent = e.dataset.roll; });
  if (fresh.innerHTML === hero.innerHTML) return;
  const top = query('#vpop')?.scrollTop;
  hero.replaceChildren(...fresh.childNodes);
  const menu = query('#vpop');
  if (menu && top) menu.scrollTop = top;
}

function settleHighlight() {
  const highlight = query('#lst .hl');
  highlight.style.transition = 'none';
  moveHighlight(true);
  highlight.getBoundingClientRect();
  highlight.style.transition = '';
}

function settleSearch() {
  const box = query('#hits');
  if (box.hidden) return;
  const pointed = page.results[page.resultAt]?.node.number, top = box.scrollTop;
  runSearch();
  const at = page.results.findIndex(entry => entry.node.number === pointed);
  if (at > 0) highlightResult(at);
  box.scrollTop = top;
}

function settlePage() {
  const active = document.activeElement, stoodIn = isFallback(active);
  const was = page.selected, top = query('#det').scrollTop;
  const restoreFocus = holdFocus(query('#m')), restoreScroll = holdListScroll(query('#lst'));
  const { every, html } = pickRoots(true);
  settleHero(every);
  if (html !== page.listedRows) {
    keepListedRows(html);
    query('#rows').innerHTML = html;
  }
  updateListHead();
  enterFamily();
  drawDetail(page.selected === null ? null : keptRoot(page.selected), null);
  if (!active.isConnected || isFallback(document.activeElement)) restoreFocus();
  settleHighlight();
  restoreScroll();
  const row = document.activeElement.closest('#rows [data-s]');
  if (stoodIn && row) scrollIntoList(query('#lst'), row);
  query('#det').scrollTop = page.selected === was ? top : 0;
  updateStamp();
  settleSearch();
  if (page.selected !== null) walkFamily(page.selected);
}

async function walkFamily(number) {
  const ticket = takeTreeTicket();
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
  keepWalk(number, root);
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
    keepRead(value);
    paintPage();
  }
}

function stopReading(message) {
  setRefreshButton(false, 'Refresh');
  if (!page.data) query('#m').innerHTML = '';
  showBanner(message);
  drawNextRead();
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
  watchList();
  const failed = value.state === 'failed';
  if (failed) keepFirstRead(value);
  if (wasBusy || failed && !page.data) keepTry();
  if (failed) {
    stopReading((page.data ? 'The refresh failed: ' : 'The read failed: ') + value.error);
    return;
  }
  setRefreshButton(false, wasBusy ? 'Up to date' : 'Refresh', wasBusy);
  keepRead(value);
  query('#err').hidden = true;
  paintPage();
  if (wasBusy) keepFlashTimer(setTimeout(() => setRefreshButton(false, 'Refresh'), 1400));
  drawNextRead();
}

async function request(method, path, lead) {
  const generation = page.generation;
  let value;
  try {
    value = await callApi(method, path);
  } catch (e) {
    if (generation === page.generation) {
      keepTry();
      stopReading(lead + e.message);
      watchList();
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
  endQuietRead();
  setRefreshButton(true, 'Reading…');
  drawNextRead();
  request('POST', '/api/refresh' + repoQuery(), 'The refresh failed: ');
}
