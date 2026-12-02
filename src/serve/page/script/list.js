const AXES = {
  state: [['todo', 'To do'], ['done', 'Finished']],
  kind: [['single', 'Single'], ['family', 'Family'], ['all', 'All']],
};

const AXIS_LABELS = { state: 'State', kind: 'Kind' };

const axisOf = button => Object.keys(AXES).find(axis => axis in button.dataset);

const matchesState = (root, state) => isFinished(root) === (state === 'done');

const matchesKind = (root, kind) => kind === 'all' || !root.children.length === (kind === 'single');

function closedTime(root) {
  const t = Date.parse(root.closed_at);
  return isNaN(t) ? null : t;
}

const newest = (a, b) => b.number - a.number;

const NEWEST_FIRST = {
  compare: newest,
  words: () => 'Newest first',
};

const MOST_DONE_FIRST = {
  compare: (a, b) => percentDone(b) - percentDone(a) || newest(a, b),
  words: () => 'Most done first, then newest',
};

const RECENTLY_CLOSED_FIRST = {
  compare: (a, b) => (closedTime(b) ?? 0) - (closedTime(a) ?? 0) || newest(a, b),
  words: undated => 'Most recently closed first'
    + (undated ? '; ' + undated + ' with no closing date recorded last' : ''),
};

const ORDERS = {
  todo: { single: NEWEST_FIRST, family: MOST_DONE_FIRST, all: NEWEST_FIRST },
  done: { single: RECENTLY_CLOSED_FIRST, family: RECENTLY_CLOSED_FIRST, all: RECENTLY_CLOSED_FIRST },
};

const COUNTED = {
  state: matchesState,
  kind: (root, value) => matchesState(root, page.axes.state) && matchesKind(root, value),
};

function pickRoots() {
  const every = page.data.tree.roots;
  const { state, kind } = page.axes;
  const roots = every
    .filter(root => matchesState(root, state) && matchesKind(root, kind))
    .sort(ORDERS[state][kind].compare);
  if (!roots.find(root => root.number === page.selected)) {
    page.selected = roots.length ? roots[0].number : null;
  }
  return { every, roots };
}

function heroHtml(every) {
  const open = every.flatMap(root => flatten(root)).filter(x => x.node.state === 'open').length;
  const counts = [[every.length, 'families'], [open, 'open items']].concat(
    page.data.badges.filter(badge => badge.missing != null).map(badge => [
      every.filter(root => badgesOf(root).some(m => m.badge === badge && m.missing)).length,
      badge.name + ': ' + badge.missing,
    ]));
  return '<div class="hero enter"><h2>Issue tree</h2><div class="kpi">'
    + counts.map(([count, label]) => '<div><b data-roll="' + count + '">0</b><span>'
      + escapeHtml(label) + '</span></div>').join('')
    + '</div></div>';
}

function rollCounts() {
  const calm = reducedMotion();
  document.querySelectorAll('[data-roll]').forEach(el => {
    const to = +el.dataset.roll, start = performance.now();
    if (calm) {
      el.textContent = to;
      return;
    }
    const step = t => {
      const k = Math.min(1, (t - start) / 300);
      el.textContent = Math.round(to * (1 - Math.pow(1 - k, 3)));
      if (k < 1) requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  });
}

const listHeadHtml = () => '<div class="lhead" id="lh">'
  + Object.entries(AXIS_LABELS).map(([axis, name]) =>
    '<div class="seg" role="radiogroup" aria-label="' + name + '">'
    + AXES[axis].map(([value, label]) => '<button role="radio" id="' + axis + '-' + value
      + '" data-' + axis + '="' + value + '">' + label + ' <b></b></button>').join('')
    + '</div>').join('')
  + '<span class="order" id="order" aria-live="polite"></span></div>';

function updateListHead() {
  const head = query('#lh');
  if (!head || !page.data) return;
  const every = page.data.tree.roots;
  head.querySelectorAll('[role=radio]').forEach(button => {
    const axis = axisOf(button), value = button.dataset[axis], on = value === page.axes[axis];
    button.setAttribute('aria-checked', String(on));
    button.tabIndex = on ? 0 : -1;
    button.querySelector('b').textContent = every.filter(root => COUNTED[axis](root, value)).length;
  });
  const undated = every.filter(root => matchesState(root, 'done')
    && matchesKind(root, page.axes.kind) && closedTime(root) === null).length;
  query('#order').textContent = ORDERS[page.axes.state][page.axes.kind].words(undated);
}

function chooseAxisValue(button) {
  const axis = axisOf(button), value = button.dataset[axis];
  if (value === page.axes[axis]) return;
  page.axes[axis] = value;
  redrawList();
}

const ARROW_STEPS = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 };

function onRadioKey(e) {
  const button = e.target.closest('.seg [role=radio]');
  if (!button) return;
  const group = [...button.parentNode.children], at = group.indexOf(button);
  const step = ARROW_STEPS[e.key];
  const to = step ? group[(at + step + group.length) % group.length]
    : e.key === 'Home' ? group[0]
    : e.key === 'End' ? group[group.length - 1]
    : null;
  if (!to) return;
  e.preventDefault();
  to.focus();
  chooseAxisValue(to);
}

const subFamilies = root => flatten(root).filter(({ node, depth }) =>
  depth > 0 && node.children.length && matchesState(node, page.axes.state));

const progressBar = node =>
  '<span class="pg"><i style="width:' + percentDone(node) + '%"></i></span>';

function leftLabel(node) {
  const left = itemsLeft(node);
  if (!left) return '<span class="left none">done</span>';
  return '<span class="left">' + left + ' left</span>';
}

const subRowHtml = ({ node, depth }) => '<button class="li sub" data-x="' + escapeHtml(node.number)
  + '" style="padding-left:' + (12 + depth * 18) + 'px">' + stateMark(node) + '<span>'
  + titleHtml(node, '<span aria-hidden="true">↳ </span>') + '<small>#' + escapeHtml(node.number)
  + ' · ' + node.children.length + (node.children.length === 1 ? ' child' : ' children')
  + progressBar(node) + '</small></span><span class="r">' + leftLabel(node) + '</span></button>';

function closedOnHtml(root) {
  const t = root.state === 'closed' ? closedTime(root) : null;
  return t === null ? '' : ' · closed ' + escapeHtml(formatDay(t));
}

const rootRowHtml = root => '<button class="li" data-s="' + escapeHtml(root.number) + '">'
  + stateMark(root) + '<span>' + titleHtml(root) + '<small>#' + escapeHtml(root.number)
  + closedOnHtml(root) + progressBar(root) + blockedByChip(root) + '</small></span><span class="r">'
  + leftLabel(root) + badgesOf(root).map(badgeChip).join('') + '</span></button>'
  + subFamilies(root).map(subRowHtml).join('');

const rootRowsHtml = roots =>
  roots.length ? roots.map(rootRowHtml).join('') : '<div class="empty">None</div>';

function scrollIntoList(list, row) {
  const top = row.offsetTop, bottom = top + row.offsetHeight;
  if (top < list.scrollTop) list.scrollTop = top;
  else if (bottom > list.scrollTop + list.clientHeight) list.scrollTop = bottom - list.clientHeight;
}

function moveHighlight(stay) {
  const list = query('#lst');
  if (!list) return;
  const zoomed = page.zoom && page.zoom.root === page.selected
    ? byKey('x', String(page.zoom.item))
    : null;
  const row = zoomed || list.querySelector('[data-s="' + page.selected + '"]');
  const highlight = list.querySelector('.hl');
  list.querySelectorAll('[aria-current]').forEach(e => {
    if (e !== row) e.removeAttribute('aria-current');
  });
  if (!row) {
    highlight.style.opacity = 0;
    return;
  }
  row.setAttribute('aria-current', 'true');
  highlight.style.opacity = 1;
  highlight.style.top = row.offsetTop + 'px';
  highlight.style.height = row.offsetHeight + 'px';
  if (!stay) scrollIntoList(list, row);
}

function redrawList() {
  if (!page.data) return;
  const was = page.selected, { roots } = pickRoots(), html = rootRowsHtml(roots);
  if (html !== page.listedRows) {
    page.listedRows = html;
    crossfade(query('#rows'), '<div id="rows">' + html + '</div>');
  }
  updateListHead();
  moveHighlight();
  if (page.selected !== was || page.selected === null && detailHtml(null) !== page.shownDetail) {
    chooseFamily();
  }
}
