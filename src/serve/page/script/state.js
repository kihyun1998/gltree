const NO_VERSION = 'none';
const RELEASED = 'released';
const DROPPED = 'dropped';

const foldedAtFirst = () => new Set([NO_VERSION, RELEASED, DROPPED]);

const resetOnSwitch = () => ({
  data: null,
  version: null,
  versionMenu: false,
  selectedGroup: null,
  folded: foldedAtFirst(),
  unfolded: new Set(),
  moreRelations: new Set(),
  aim: null,
  index: { tree: null, byNumber: null, entries: [] },
  foldsOf: null,
  selected: null,
  last: { root: null, note: null },
  shownDetail: null,
  listedRows: null,
  walks: {},
  view: null,
  results: [],
  resultAt: -1,
  zoom: null,
  fallback: null,
  triedAt: 0,
  quiet: 0,
});

const page = {
  listing: null,
  listTicket: 0,
  changingList: false,
  repos: [],
  repo: null,
  generation: 0,
  watchTimer: 0,
  quietReads: 0,
  settings: null,
  settingsLine: Promise.resolve(),
  confirming: null,
  repoRows: null,
  axes: { state: 'todo', kind: 'all' },
  showDone: false,
  treeRequest: 0,
  flashTimer: 0,
  itemRequest: 0,
  ...resetOnSwitch(),
};

const groupKey = group => group.dropped ? DROPPED
  : group.value === null ? NO_VERSION : 'v:' + group.value;

const isFolded = group =>
  page.folded.has(groupKey(group)) || group.released && page.folded.has(RELEASED);

const keptRoot = number => page.data.tree.roots.find(root => root.number === number);

function insideZoom(target) {
  const path = page.last.root && pathTo(page.last.root, page.zoom.item);
  return !!(path && pathTo(path[path.length - 1], target));
}

function keepListing(value) {
  page.listing = value;
  page.repos = value.repos.map(repo => repo.name);
  if (!page.repos.includes(page.confirming)) page.confirming = null;
}

function takeListTicket() {
  return ++page.listTicket;
}

function beginListChange() {
  page.changingList = true;
  page.listTicket++;
}

function endListChange() {
  page.changingList = false;
}

function askToRemove(name) {
  page.confirming = name;
}

function keepRepoRows(html) {
  page.repoRows = html;
}

function keepSettings(value) {
  page.settings = value;
}

function lineUpSettings(change) {
  page.settingsLine = page.settingsLine.then(change);
}

function beginQuietRead() {
  page.quiet = ++page.quietReads;
  return page.quiet;
}

function endQuietRead() {
  page.quiet = 0;
}

function keepTry() {
  page.triedAt = Date.now();
}

function switchRepo(name) {
  page.generation++;
  page.treeRequest++;
  page.itemRequest++;
  Object.assign(page, resetOnSwitch(), { repo: name });
}

function keepRead(value) {
  page.data = value;
  page.walks = {};
}

function chooseRoot(number, group) {
  const earlier = { family: page.selected, zoom: page.zoom, view: closeIssue() };
  page.aim = null;
  page.zoom = null;
  page.selectedGroup = group;
  page.selected = number;
  return earlier;
}

function goToItem(target, family) {
  closeIssue();
  const earlier = { family: page.selected, zoom: page.zoom, aim: page.aim };
  if (family !== page.selected) {
    const root = keptRoot(family);
    if (!root) return null;
    page.axes.state = isFinished(root) ? 'done' : 'todo';
    if (!matchesKind(root, page.axes.kind)) page.axes.kind = 'all';
    page.selected = family;
    revealRoot(family);
  } else if (page.zoom && !insideZoom(target)) {
    page.zoom = null;
  }
  const drawnItem = page.zoom && page.zoom.root === family ? page.zoom.item : family;
  page.aim = { number: target, family, heading: target === drawnItem, since: Date.now() };
  return earlier;
}

function goToResult(target, family) {
  const zoom = page.zoom;
  page.zoom = null;
  keepResults([]);
  const earlier = goToItem(target, family);
  return earlier && { ...earlier, zoom };
}

function zoomOn(family, item, group = page.selectedGroup) {
  closeIssue();
  const earlier = { family: page.selected };
  page.aim = null;
  page.selectedGroup = group;
  if (family !== page.selected && !keptRoot(family)) return null;
  page.selected = family;
  page.zoom = item === family ? null : { root: family, item };
  return earlier;
}

function clearZoom() {
  page.zoom = null;
}

function enterFamily() {
  page.treeRequest++;
  if (page.selected !== page.foldsOf) {
    page.unfolded.clear();
    page.moreRelations.clear();
    page.foldsOf = page.selected;
  }
  if (page.view && page.view.family !== page.selected) closeIssue();
}

function selectFamily(number) {
  page.selected = number;
}

function unfoldParent(number) {
  page.unfolded.add(number);
}

function unfoldRelations(kind) {
  page.moreRelations.add(kind);
}

function flipShowDone() {
  page.showDone = !page.showDone;
}

function markAimDrawn(timer) {
  page.aim.timer = timer;
  page.aim.done = true;
}

function viewIssue(number, from, top, path) {
  page.view = {
    number,
    family: page.selected,
    top,
    from,
    node: path[path.length - 1],
    above: path.slice(0, -1).map(node => node.number),
    got: null,
    error: null,
  };
  return ++page.itemRequest;
}

function keepIssue(item) {
  page.view.got = item;
}

function keepIssueError(message) {
  page.view.error = message;
}

function closeIssue() {
  if (!page.view) return null;
  const view = page.view;
  page.view = null;
  page.itemRequest++;
  page.shownDetail = null;
  return view;
}

function setAxis(axis, value) {
  page.axes[axis] = value;
}

function narrowTo(key) {
  page.version = key;
}

function narrowFromMenu(key) {
  page.versionMenu = false;
  page.version = key;
}

function openVersionMenu(open) {
  page.versionMenu = open;
}

function revealRoot(number) {
  const groups = page.data.versions;
  if (!groups) return;
  const holding = groups.filter(group => group.roots.includes(number));
  if (page.version !== null && !holding.some(group => groupKey(group) === page.version)) {
    page.version = null;
  }
  if (page.version !== null || !holding.length || holding.some(group => !isFolded(group))) return;
  page.folded.delete(groupKey(holding[0]));
  if (holding[0].released) page.folded.delete(RELEASED);
}

function flipFold(key) {
  if (!page.folded.delete(key)) page.folded.add(key);
}

function foldGroups(keys, fold) {
  keys.forEach(key => fold ? page.folded.add(key) : page.folded.delete(key));
}

function keepIndex(index) {
  page.index = index;
}

function keepListedRows(html) {
  page.listedRows = html;
}

function keepLast(root, note) {
  page.last = { root, note };
}

function keepShownDetail(html) {
  page.shownDetail = html;
}

function takeTreeTicket() {
  return ++page.treeRequest;
}

function keepWalk(number, root) {
  page.walks[number] = { root, at: Date.now() };
}

function keepResults(results) {
  page.results = results;
  page.resultAt = -1;
}

function pointAtResult(k) {
  page.resultAt = k;
}

const isFallback = element => page.fallback?.container === element;

function keepFallback(container, spot) {
  page.fallback = { container, spot };
}

function dropFallback(container) {
  if (isFallback(container)) page.fallback = null;
}

function keepWatchTimer(timer) {
  page.watchTimer = timer;
}

function keepFlashTimer(timer) {
  page.flashTimer = timer;
}
