const NO_VERSION = 'none';
const RELEASED = 'released';

const foldedAtFirst = () => new Set([NO_VERSION, RELEASED]);

const page = {
  repos: [],
  repo: null,
  generation: 0,
  tabTimer: 0,
  data: null,
  axes: { state: 'todo', kind: 'all' },
  version: null,
  versionMenu: false,
  selectedGroup: null,
  folded: foldedAtFirst(),
  showDone: false,
  unfolded: new Set(),
  moreRelations: new Set(),
  aim: null,
  index: { tree: null, byNumber: null, entries: [] },
  foldsOf: null,
  selected: null,
  last: { root: null, note: null },
  shownDetail: null,
  listedRows: null,
  treeRequest: 0,
  walks: {},
  flashTimer: 0,
  view: null,
  itemRequest: 0,
  results: [],
  resultAt: -1,
  zoom: null,
  fallback: null,
};
