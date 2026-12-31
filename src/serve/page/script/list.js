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

const kindOrder = () => ORDERS[page.axes.state][page.axes.kind];

const prioritiesInView = () => page.axes.state === 'todo' ? page.data.priorities : null;

function byPriorityFirst(compare, priorities) {
  const place = new Map(priorities.flatMap((group, at) => group.roots.map(n => [n, at])));
  return (a, b) => place.get(a.number) - place.get(b.number) || compare(a, b);
}

function orderInView() {
  const { compare } = kindOrder(), priorities = prioritiesInView();
  return priorities ? byPriorityFirst(compare, priorities) : compare;
}

function orderWords(undated) {
  const { words } = kindOrder();
  if (!prioritiesInView()) return words(undated);
  const then = words();
  return 'By priority, then ' + then[0].toLowerCase() + then.slice(1);
}

const COUNTED = {
  state: matchesState,
  kind: (root, value) => matchesState(root, page.axes.state) && matchesKind(root, value),
};

const groupName = group => group.dropped ? 'Dropped'
  : group.value === null ? 'No version' : group.value;

const groupBar = group => progressBar({ closed: group.done, total: group.roots.length });

const inGroup = key => key === undefined ? '' : '" data-sg="' + escapeHtml(key);

function foldKeys() {
  const groups = page.data.versions;
  return groups.map(groupKey).concat(groups.some(group => group.released) ? [RELEASED] : []);
}

const everyHeadUnfolded = () => [...document.querySelectorAll('#rows [data-vg]')]
  .every(head => head.getAttribute('aria-expanded') === 'true');

function pickRoots(stay = false) {
  const every = page.data.tree.roots, groups = page.data.versions;
  const { state, kind } = page.axes;
  const byNumber = new Map(every.map(root => [root.number, root])), compare = orderInView();
  const inView = roots => roots
    .filter(root => root && matchesState(root, state) && matchesKind(root, kind))
    .sort(compare);
  const narrowed = groups && groups.find(group => !group.released && groupKey(group) === page.version);
  if (!narrowed) narrowTo(null);
  const sections = !groups ? [{ roots: inView(every.slice()) }]
    : (narrowed ? [narrowed] : groups)
      .map(group => ({ group, roots: inView(group.roots.map(n => byNumber.get(n))) }));
  const listed = [...new Set(sections.flatMap(section => section.roots))];
  const kept = listed.find(root => root.number === page.selected)
    || stay && page.selected !== null && keptRoot(page.selected);
  if (!kept) {
    const shown = sections.find(section => section.roots.length && !(groups && !narrowed && isFolded(section.group)));
    selectFamily(shown ? shown.roots[0].number : listed.length ? listed[0].number : null);
  }
  return { every, roots: listed, html: sectionsHtml(sections, groups, narrowed) };
}

const versionNumberHtml = (group, count, label, bar) => '<button data-vk="'
  + escapeHtml(groupKey(group)) + '" aria-pressed="' + (groupKey(group) === page.version) + '"><b>'
  + count + '</b><span>' + escapeHtml(label) + '</span>' + bar + '</button>';

const rolled = count => '<span data-roll="' + count + '">' + count + '</span>';

const versionButtonHtml = group => group.value === null
  ? versionNumberHtml(group, rolled(group.roots.length), groupName(group).toLowerCase(), '')
  : versionNumberHtml(group, rolled(group.done) + '/' + rolled(group.roots.length), group.value,
    groupBar(group));

const menuItemHtml = group => '<button role="menuitemradio" tabindex="-1" data-vm="'
  + escapeHtml(groupKey(group)) + '" aria-checked="' + (groupKey(group) === page.version)
  + '"><span class="v">' + escapeHtml(groupName(group)) + '</span>'
  + (group.value === null
    ? '<span></span><span class="c">' + groupCountHtml(group, group.roots.length)
    : groupBar(group) + '<span class="c">' + group.done + '/' + group.roots.length)
  + '</span></button>';

function versionsHtml(groups) {
  const listed = groups.filter(group => !group.released);
  const planned = listed.filter(group => group.value !== null);
  const next = planned.slice(0, 2);
  const chosen = listed.find(group => groupKey(group) === page.version);
  const open = page.versionMenu;
  return next.concat(chosen && !next.includes(chosen) ? [chosen] : []).map(versionButtonHtml).join('')
    + '<div class="vmenu"><button id="vmenu" aria-haspopup="menu" aria-expanded="' + open + '"'
    + (open ? ' aria-controls="vpop"' : '') + '><b>' + planned.length
    + ' <span aria-hidden="true">▾</span></b><span>all versions</span></button>'
    + (open ? '<div class="pop" id="vpop" role="menu" aria-label="Versions">'
      + listed.map(menuItemHtml).join('') + '</div>' : '')
    + '</div>' + (page.version === null ? ''
      : '<button id="vall"><b aria-hidden="true">×</b><span>show all</span></button>');
}

function updateHero() {
  const versions = query('.hero .vers');
  if (!versions) return;
  const restoreFocus = holdFocus(versions);
  versions.innerHTML = versionsHtml(page.data.versions);
  restoreFocus();
}

function chooseVersion(key) {
  narrowTo(page.version === key ? null : key);
  redrawList();
}

function showAllVersions() {
  const was = page.version, back = document.activeElement === query('#vall');
  narrowTo(null);
  redrawList();
  if (back) focusTarget(byKey('vk', was));
}

function toggleVersionMenu() {
  openVersionMenu(!page.versionMenu);
  updateHero();
  if (page.versionMenu) focusTarget(query('#vpop [data-vm]'));
}

function chooseFromMenu(key) {
  narrowFromMenu(key);
  redrawList();
}

function closeVersionMenu() {
  if (!page.versionMenu) return;
  openVersionMenu(false);
  updateHero();
}

function leaveVersionMenu() {
  const menu = query('.hero .vmenu');
  if (!menu || !menu.contains(document.activeElement)) closeVersionMenu();
}

const MENU_STEPS = { ArrowDown: 1, ArrowUp: -1 };

function onVersionMenuKey(e) {
  const onButton = e.target.id === 'vmenu', item = e.target.closest('#vpop [data-vm]');
  if (onButton && MENU_STEPS[e.key]) {
    e.preventDefault();
    openVersionMenu(true);
    updateHero();
    const items = document.querySelectorAll('#vpop [data-vm]');
    items[MENU_STEPS[e.key] > 0 ? 0 : items.length - 1].focus();
    return;
  }
  if (!onButton && !item) return;
  if (e.key === 'Escape' || item && e.key === 'Tab' && e.shiftKey) {
    e.preventDefault();
    closeVersionMenu();
    focusTarget(query('#vmenu'));
    return;
  }
  if (!item) return;
  const to = stepTo(item, e.key, MENU_STEPS);
  if (!to) return;
  e.preventDefault();
  to.focus();
}

function toggleGroup(key) {
  flipFold(key);
  redrawList(true);
}

function foldAll() {
  foldGroups(foldKeys(), everyHeadUnfolded());
  redrawList(true);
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
    + (page.data.versions ? '<span class="sep"></span><div class="vers">'
      + versionsHtml(page.data.versions) + '</div>' : '')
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

function markRadio(button, on) {
  button.setAttribute('aria-checked', String(on));
  button.tabIndex = on ? 0 : -1;
}

function updateListHead() {
  const head = query('#lh');
  if (!head || !page.data) return;
  const every = page.data.tree.roots;
  head.querySelectorAll('[role=radio]').forEach(button => {
    const axis = axisOf(button), value = button.dataset[axis];
    markRadio(button, value === page.axes[axis]);
    button.querySelector('b').textContent = every.filter(root => COUNTED[axis](root, value)).length;
  });
  const undated = every.filter(root => matchesState(root, 'done')
    && matchesKind(root, page.axes.kind) && closedTime(root) === null).length;
  query('#order').textContent = orderWords(undated);
  const foldButton = query('#fa');
  foldButton.hidden = !page.data.versions || page.version !== null;
  if (!foldButton.hidden) {
    foldButton.textContent = everyHeadUnfolded() ? 'Fold all' : 'Unfold all';
  }
}

function chooseAxisValue(button) {
  const axis = axisOf(button), value = button.dataset[axis];
  if (value === page.axes[axis]) return;
  setAxis(axis, value);
  redrawList();
}

const ARROW_STEPS = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 };

function stepTo(from, key, steps) {
  const items = [...from.parentNode.children], at = items.indexOf(from), step = steps[key];
  return step ? items[(at + step + items.length) % items.length]
    : key === 'Home' ? items[0]
    : key === 'End' ? items[items.length - 1]
    : null;
}

function onRadioKey(e, choose) {
  const button = e.target.closest('.seg [role=radio]');
  const to = button && stepTo(button, e.key, ARROW_STEPS);
  if (!to) return;
  e.preventDefault();
  to.focus();
  choose(to);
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

function rootRowHtml(root, elsewhere = [], group = null) {
  const key = group ? groupKey(group) : undefined;
  return '<button class="li" data-s="' + escapeHtml(root.number) + inGroup(key) + '">'
    + stateMark(root) + '<span>' + titleHtml(root) + '<small>#' + escapeHtml(root.number)
    + closedOnHtml(root) + progressBar(root) + blockedByChip(root) + alsoInHtml(elsewhere)
    + '</small></span><span class="r">' + leftLabel(root)
    + badgesOf(root, group && group.value).map(badgeChip).join('')
    + '</span></button>' + subFamilies(root).map(sub => subRowHtml(sub, key)).join('');
}

function groupCountHtml(group, inView) {
  if (group.value === null) return escapeHtml(inView) + (inView === 1 ? ' root' : ' roots');
  const done = group.done + ' of ' + group.roots.length + ' done';
  if (!group.released) return groupBar(group) + done;
  return (group.open ? '<span class="dup">' + group.open + ' open</span>' : '') + done;
}

const groupHeadHtml = (group, inView) => '<button class="gh'
  + (group.value === null ? ' none' : '') + '" data-vg="'
  + escapeHtml(groupKey(group)) + '" aria-expanded="' + !page.folded.has(groupKey(group))
  + '"><span class="tw" aria-hidden="true">▾</span><span class="v">' + escapeHtml(groupName(group))
  + '</span><span class="c">' + groupCountHtml(group, inView) + '</span></button>';

function releasedHeadHtml(groups) {
  const open = groups.reduce((sum, group) => sum + group.open, 0);
  const roots = groups.reduce((sum, group) => sum + group.roots.length, 0);
  return '<button class="gh none" data-vg="' + RELEASED + '" aria-expanded="'
    + !page.folded.has(RELEASED) + '"><span class="tw" aria-hidden="true">▾</span><span class="v">'
    + 'Released · ' + groups.length + '</span><span class="c">'
    + (open ? '<span class="dup">' + open + ' still open</span>' : roots + (roots === 1 ? ' root' : ' roots'))
    + '</span></button>';
}

const allDoneHtml = group => '<div class="gh all"><span></span><span class="v">'
  + escapeHtml(groupName(group)) + '</span><span class="c">all ' + group.roots.length
  + ' done</span></div>';

const versionCardHtml = (head, rows = '', under = false) => '<div class="g' + (rows ? ' open' : '')
  + (under ? ' under' : '') + '">' + head + rows + '</div>';

function sectionsHtml(sections, groups, narrowed) {
  const holding = new Map();
  (groups || []).forEach(group => group.roots.forEach(n =>
    holding.set(n, (holding.get(n) || []).concat([group]))));
  const rowsOf = section => section.roots.map(root => rootRowHtml(root,
    (holding.get(root.number) || []).filter(group => group !== section.group),
    section.group)).join('');
  const todo = page.axes.state === 'todo';
  const cardOf = section => versionCardHtml(groupHeadHtml(section.group, section.roots.length),
    isFolded(section.group) ? '' : rowsOf(section)
      || '<div class="empty none-here">' + (todo ? 'Nothing left' : 'None') + '</div>',
    section.group.released);
  if (!groups) return rowsOf(sections[0]) || '<div class="empty">None</div>';
  if (narrowed) {
    return rowsOf(sections[0]) || '<div class="empty">' + (todo ? 'Nothing left in ' : 'Nothing finished in ')
      + escapeHtml(groupName(narrowed)) + '</div>';
  }
  let html = '';
  sections.filter(({ group }) => !group.released && !group.dropped).forEach(section => {
    const group = section.group;
    if (section.roots.length) {
      html += cardOf(section);
    } else if (todo && group.value !== null && group.roots.length && !group.open) {
      html += versionCardHtml(allDoneHtml(group));
    }
  });
  const released = sections.filter(section => section.group.released);
  if (released.length) {
    html += versionCardHtml(releasedHeadHtml(released.map(section => section.group)));
    if (!page.folded.has(RELEASED)) {
      html += released.map(cardOf).join('');
    }
  }
  html += sections.filter(section => section.group.dropped && section.roots.length).map(cardOf).join('');
  return html || '<div class="empty">None</div>';
}

function scrollIntoList(list, row) {
  const head = row.closest('.g')?.querySelector('.gh');
  const covered = head && head !== row ? head.offsetHeight : 0;
  const top = row.offsetTop - covered, bottom = row.offsetTop + row.offsetHeight;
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
  highlight.hidden = !row;
  if (!row) return;
  row.setAttribute('aria-current', 'true');
  highlight.style.top = row.offsetTop + 'px';
  highlight.style.left = row.offsetLeft + 'px';
  highlight.style.height = row.offsetHeight + 'px';
  if (!stay) scrollIntoList(list, row);
}

function redrawList(inPlace = false) {
  if (!page.data) return;
  const was = page.selected, { html } = pickRoots();
  if (html !== page.listedRows) {
    keepListedRows(html);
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
