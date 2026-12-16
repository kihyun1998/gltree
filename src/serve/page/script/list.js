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

const groupKey = group => group.value === null ? NO_VERSION : 'v:' + group.value;

const groupName = group => group.value === null ? 'No version' : group.value;

const isFolded = group =>
  page.folded.has(groupKey(group)) || group.released && page.folded.has(RELEASED);

const groupBar = group => progressBar({ closed: group.done, total: group.roots.length });

const inGroup = key => key === undefined ? '' : '" data-sg="' + escapeHtml(key);

function foldKeys() {
  const groups = page.data.versions;
  return groups.map(groupKey).concat(groups.some(group => group.released) ? [RELEASED] : []);
}

function pickRoots() {
  const every = page.data.tree.roots, groups = page.data.versions;
  const { state, kind } = page.axes;
  const byNumber = new Map(every.map(root => [root.number, root]));
  const inView = roots => roots
    .filter(root => root && matchesState(root, state) && matchesKind(root, kind))
    .sort(ORDERS[state][kind].compare);
  const narrowed = groups && groups.find(group => !group.released && groupKey(group) === page.version);
  if (!narrowed) page.version = null;
  const sections = !groups ? [{ roots: inView(every.slice()) }]
    : (narrowed ? [narrowed] : groups)
      .map(group => ({ group, roots: inView(group.roots.map(n => byNumber.get(n))) }));
  const listed = [...new Set(sections.flatMap(section => section.roots))];
  if (!listed.find(root => root.number === page.selected)) {
    const shown = sections.find(section => section.roots.length && !(groups && !narrowed && isFolded(section.group)));
    page.selected = shown ? shown.roots[0].number : listed.length ? listed[0].number : null;  }
  return { every, roots: listed, html: sectionsHtml(sections, groups, narrowed) };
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

const versionNumberHtml = (group, count, label, bar) => '<button data-vk="'
  + escapeHtml(groupKey(group)) + '" aria-pressed="' + (groupKey(group) === page.version) + '"><b>'
  + count + '</b><span>' + escapeHtml(label) + '</span>' + bar + '</button>';

function versionHeroHtml(groups) {
  const planned = groups.filter(group => !group.released && group.value !== null);
  const none = groups.find(group => group.value === null);
  const released = groups.filter(group => group.released).length;
  return '<div class="hero enter"><h2>Issue tree</h2><div class="kpi">'
    + planned.slice(0, 5).map(group => versionNumberHtml(group, '<span data-roll="' + group.done
      + '">0</span>/<span data-roll="' + group.roots.length + '">0</span>', group.value,
      groupBar(group))).join('')
    + (planned.length > 5 ? '<div><b>+' + (planned.length - 5) + '</b><span>more</span></div>' : '')
    + versionNumberHtml(none, '<span data-roll="' + none.roots.length + '">0</span>', 'no version', '')
    + (released ? '<div><b data-roll="' + released + '">0</b><span>released</span></div>' : '')
    + '<button id="vall"' + (page.version === null ? ' hidden' : '')
    + '><b aria-hidden="true">×</b><span>show all</span></button></div></div>';
}

function updateHero() {
  document.querySelectorAll('.hero [data-vk]').forEach(button =>
    button.setAttribute('aria-pressed', String(button.dataset.vk === page.version)));
  const all = query('#vall');
  if (all) all.hidden = page.version === null;
}

function chooseVersion(key) {
  page.version = page.version === key ? null : key;
  redrawList();
}

function showAllVersions() {
  const was = page.version, back = document.activeElement === query('#vall');
  page.version = null;
  redrawList();
  if (back) focusTarget(byKey('vk', was));
}

function toggleGroup(key) {
  if (!page.folded.delete(key)) page.folded.add(key);
  redrawList(true);
}

function foldAll() {
  const keys = foldKeys(), open = keys.every(key => !page.folded.has(key));
  keys.forEach(key => open ? page.folded.add(key) : page.folded.delete(key));
  redrawList(true);
}

function heroHtml(every) {
  if (page.data.versions) return versionHeroHtml(page.data.versions);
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
  + '<button class="fold-all" id="fa" hidden></button>'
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
  const foldButton = query('#fa');
  foldButton.hidden = !page.data.versions || page.version !== null;
  if (!foldButton.hidden) {
    foldButton.textContent = foldKeys().every(key => !page.folded.has(key)) ? 'Fold all' : 'Unfold all';
  }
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

const subRowHtml = ({ node, depth }, key) => '<button class="li sub" data-x="' + escapeHtml(node.number)
  + inGroup(key) + '" style="padding-left:' + (12 + depth * 18) + 'px">' + stateMark(node) + '<span>'
  + titleHtml(node, '<span aria-hidden="true">↳ </span>') + '<small>#' + escapeHtml(node.number)
  + ' · ' + node.children.length + (node.children.length === 1 ? ' child' : ' children')
  + progressBar(node) + '</small></span><span class="r">' + leftLabel(node) + '</span></button>';

function closedOnHtml(root) {
  const t = root.state === 'closed' ? closedTime(root) : null;
  return t === null ? '' : ' · closed ' + escapeHtml(formatDay(t));
}

const alsoInHtml = elsewhere => elsewhere.length
  ? '<span class="dup">also in ' + escapeHtml(elsewhere.map(groupName).join(', ')) + '</span>'
  : '';

const rootRowHtml = (root, elsewhere = [], key = undefined) => '<button class="li" data-s="'
  + escapeHtml(root.number) + inGroup(key) + '">' + stateMark(root) + '<span>' + titleHtml(root) + '<small>#' + escapeHtml(root.number)
  + closedOnHtml(root) + progressBar(root) + blockedByChip(root) + alsoInHtml(elsewhere)
  + '</small></span><span class="r">' + leftLabel(root) + badgesOf(root).map(badgeChip).join('')
  + '</span></button>' + subFamilies(root).map(sub => subRowHtml(sub, key)).join('');

function groupCountHtml(group, inView) {
  if (group.value === null) return escapeHtml(inView) + (inView === 1 ? ' root' : ' roots');
  const done = group.done + ' of ' + group.roots.length + ' done';
  if (!group.released) return groupBar(group) + done;
  return (group.open ? '<span class="dup">' + group.open + ' open</span>' : '') + done;
}

const groupHeadHtml = (group, inView) => '<button class="gh'
  + (group.value === null ? ' none' : '') + (group.released ? ' sub' : '') + '" data-vg="'
  + escapeHtml(groupKey(group)) + '" aria-expanded="' + !page.folded.has(groupKey(group))
  + '"><span class="tw" aria-hidden="true">▾</span><span class="v">' + escapeHtml(groupName(group))
  + '</span><span class="c">' + groupCountHtml(group, inView) + '</span></button>';

function releasedHeadHtml(groups) {
  const open = groups.reduce((sum, group) => sum + group.open, 0);
  const roots = groups.reduce((sum, group) => sum + group.roots.length, 0);
  return '<button class="gh none" data-vg="' + RELEASED + '" aria-expanded="'
    + !page.folded.has(RELEASED) + '"><span class="tw" aria-hidden="true">▾</span><span class="v">'
    + 'Released · ' + groups.length + '</span><span class="c">'
    + escapeHtml(groups.map(groupName).join(', '))
    + (open ? ' · <span class="dup">' + open + ' still open</span>' : ' · ' + roots + ' roots')
    + '</span></button>';
}

const allDoneHtml = group => '<div class="gh all"><span></span><span class="v">'
  + escapeHtml(groupName(group)) + '</span><span class="c">all ' + group.roots.length
  + ' done</span></div>';

function sectionsHtml(sections, groups, narrowed) {
  const holding = new Map();
  (groups || []).forEach(group => group.roots.forEach(n =>
    holding.set(n, (holding.get(n) || []).concat([group]))));
  const rowsOf = section => section.roots.map(root => rootRowHtml(root,
    (holding.get(root.number) || []).filter(group => group !== section.group),
    section.group && groupKey(section.group))).join('');
  const todo = page.axes.state === 'todo';
  if (!groups) return rowsOf(sections[0]) || '<div class="empty">None</div>';
  if (narrowed) {
    return rowsOf(sections[0]) || '<div class="empty">' + (todo ? 'Nothing left in ' : 'Nothing finished in ')
      + escapeHtml(groupName(narrowed)) + '</div>';
  }
  let html = '';
  sections.filter(section => !section.group.released).forEach(section => {
    const group = section.group;
    if (section.roots.length) {
      html += groupHeadHtml(group, section.roots.length) + (isFolded(group) ? '' : rowsOf(section));
    } else if (todo && group.value !== null && group.roots.length && !group.open) {
      html += allDoneHtml(group);
    }
  });
  const released = sections.filter(section => section.group.released);
  if (released.length) {
    html += releasedHeadHtml(released.map(section => section.group));
    if (!page.folded.has(RELEASED)) {
      released.forEach(section => {
        html += groupHeadHtml(section.group, section.roots.length) + (isFolded(section.group) ? ''
          : rowsOf(section) || '<div class="empty none-here">' + (todo ? 'Nothing left' : 'None') + '</div>');
      });
    }
  }
  return html || '<div class="empty">None</div>';
}

function scrollIntoList(list, row) {
  const top = row.offsetTop, bottom = top + row.offsetHeight;
  if (top < list.scrollTop) list.scrollTop = top;
  else if (bottom > list.scrollTop + list.clientHeight) list.scrollTop = bottom - list.clientHeight;
}

const listResize = new ResizeObserver(() => moveHighlight(true));

function moveHighlight(stay) {
  const list = query('#lst');
  if (!list) return;
  const zoomed = page.zoom && page.zoom.root === page.selected
    ? byKey('x', String(page.zoom.item), page.selectedGroup)
    : null;
  const row = zoomed || byKey('s', String(page.selected), page.selectedGroup);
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

function redrawList(inPlace = false) {
  if (!page.data) return;
  const was = page.selected, { html } = pickRoots();
  if (html !== page.listedRows) {
    page.listedRows = html;
    if (inPlace) {
      const restoreFocus = holdFocus(query('#rows'));
      query('#rows').innerHTML = html;
      restoreFocus();
    } else {
      crossfade(query('#rows'), '<div id="rows">' + html + '</div>');
    }
  }
  updateHero();
  updateListHead();
  moveHighlight(inPlace);
  if (page.selected !== was || page.selected === null && detailHtml(null) !== page.shownDetail) {
    chooseFamily();
  }
}
