const WATCH_READING = 1500;
const WATCH = 3000;

function watchLater() {
  clearTimeout(page.watchTimer);
  if (document.hidden) return;
  const reading = page.listing && page.listing.repos.some(repo => repo.state === 'reading');
  keepWatchTimer(setTimeout(watchList, reading ? WATCH_READING : WATCH));
}

async function watchList() {
  if (page.changingList) return;
  clearTimeout(page.watchTimer);
  const ticket = takeListTicket();
  let value = null;
  try {
    value = await callApi('GET', '/api/repos');
  } catch (e) {}
  if (ticket !== page.listTicket) return;
  if (value) takeListing(value);
  if (value && !page.settings) loadSettings();
  drawNextRead();
  readIfDue();
  watchLater();
}

function onVisibility() {
  if (document.hidden) {
    clearTimeout(page.watchTimer);
    return;
  }
  loadSettings();
  watchList();
}

const pageReadAt = () => page.data ? Date.parse(page.data.read_at) || 0 : 0;

function serverReadAt() {
  const shown = page.repo === null ? page.listing : shownRepo(page.listing);
  return shown && Date.parse(shown.read_at) || 0;
}

function nextReadAt() {
  const from = Math.max(pageReadAt(), serverReadAt(), page.triedAt);
  return from ? from + page.settings.refresh_minutes * 60000 : null;
}

function readIfDue() {
  if (!page.settings || !page.settings.auto_refresh || document.hidden) return;
  if (refreshBusy() || page.quiet || !page.data && !page.triedAt) return;
  if (serverReadAt() > pageReadAt()) return takeNewerRead();
  const at = nextReadAt();
  if (at !== null && at <= Date.now()) refreshQuietly();
}

const pause = ms => new Promise(done => setTimeout(done, ms));

const fetchFamilies = () => callApi('GET', '/api/families' + repoQuery());

async function readQuietly(ticket) {
  let value = await callApi('POST', '/api/refresh' + repoQuery());
  while (value.state === 'reading') {
    await pause(1000);
    if (ticket !== page.quiet) return null;
    value = await fetchFamilies();
  }
  if (value.state === 'failed') throw new Error(value.error);
  return value;
}

function showQuietRead(value) {
  const first = !page.data;
  keepRead(value);
  query('#err').hidden = true;
  if (first) paintPage();
  else settlePage();
}

async function takeNewerRead() {
  const ticket = beginQuietRead();
  let value = null;
  try {
    value = await fetchFamilies();
  } catch (e) {}
  if (ticket !== page.quiet) return;
  endQuietRead();
  if (value?.tree) showQuietRead(value);
  drawNextRead();
}

async function refreshQuietly() {
  const ticket = beginQuietRead();
  drawNextRead();
  let value = null, failure = null;
  try {
    value = await readQuietly(ticket);
  } catch (e) {
    failure = e;
  }
  if (ticket !== page.quiet) return;
  endQuietRead();
  keepTry();
  if (failure) showBanner('The refresh failed: ' + failure.message);
  else showQuietRead(value);
  drawNextRead();
  watchList();
}
