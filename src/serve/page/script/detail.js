const keptRoot = number => page.data.tree.roots.find(root => root.number === number);

const latestRoot = number => page.walks[number] ? page.walks[number].root : keptRoot(number);

const zoomPath = root =>
  page.zoom && root && page.zoom.root === root.number ? pathTo(root, page.zoom.item) : null;

function detailHtml(root, note) {
  if (!root) {
    const all = page.axes.state === 'todo' && page.axes.kind === 'all' && page.version === null;
    return '<div class="detail" id="det"><div class="empty">'
      + (all ? 'Nothing left to do' : 'Nothing in this view') + '</div></div>';
  }
  const path = zoomPath(root);
  return cardHtml(path ? path[path.length - 1] : root, note, path);
}

const pathHtml = path => '<nav class="crumb" aria-label="Path">'
  + path.slice(0, -1).map(node => '<button data-p="' + escapeHtml(node.number) + '"><span>#'
    + escapeHtml(node.number) + '</span><span>' + escapeHtml(node.title)
    + '</span></button><span aria-hidden="true">›</span>').join('')
  + '<b aria-current="location">#' + escapeHtml(path[path.length - 1].number) + '</b></nav>';

function ringHtml(item) {
  const circumference = 2 * Math.PI * 27;
  return '<svg class="ring" viewBox="0 0 64 64"><circle class="bg" cx="32" cy="32" r="27"/>'
    + '<circle class="fg" cx="32" cy="32" r="27" stroke-dasharray="' + circumference
    + '" stroke-dashoffset="' + circumference + '" data-off="'
    + (circumference * (1 - percentDone(item) / 100)) + '"/></svg>';
}

function fieldBoxHtml(item, shown) {
  const extra = shown.badge.extra, value = extra != null ? item.extra[extra] : undefined;
  return '<div class="fieldbox">' + badgeChip(shown)
    + (value != null
      ? '<div><div class="k">extra.' + escapeHtml(extra) + '</div><code>'
        + escapeHtml(asText(value)) + '</code></div>'
      : shown.missing
        ? '<div class="num">Closed with no ' + escapeHtml(shown.badge.prefix) + ' label</div>'
        : '')
    + '</div>';
}

function cardHtml(item, note, path) {
  const descendants = item.total
    ? escapeHtml(item.closed) + ' / ' + escapeHtml(item.total) + ' descendants closed'
    : 'no descendants';
  return '<div class="detail" id="det">' + (path ? pathHtml(path) : '')
    + '<div style="display:flex;gap:18px;align-items:center">' + ringHtml(item)
    + '<div style="flex:1"><div class="head">' + stateMark(item) + '<span class="num">#'
    + escapeHtml(item.number) + ' · ' + escapeHtml(item.state) + '</span></div><h3>'
    + escapeHtml(item.title) + '</h3><span class="num">' + descendants + '</span>'
    + blockedByChip(item) + '</div><button class="view-it" data-v="' + escapeHtml(item.number)
    + '">View issue</button>' + gitlabLinkHtml(safeUrl(item.url)) + '</div>'
    + relationsBoxHtml(item)
    + labelChipsHtml(item.labels)
    + badgesOf(item).map(shown => fieldBoxHtml(item, shown)).join('')
    + (note ? '<div class="stale">' + escapeHtml(note) + '</div>' : '')
    + '<div class="tree">' + branchRows(item, 1, []).join('') + '</div></div>';
}

function relationGroupHtml(item, members, { kind, name, out }) {
  const all = page.moreRelations.has(kind);
  return '<div data-k="' + escapeHtml(kind) + '"><div class="k">' + escapeHtml(name) + '</div>'
    + (all ? out : out.slice(0, 5)).map(({ source, target }) => relationRowHtml(target,
      relationTarget(members, target, item.number),
      source !== item.number ? '<span class="src">#' + escapeHtml(source) + ' →</span>' : '',
      ' data-j="' + escapeHtml(kind + ':' + source + ':' + target) + '"',
      ' data-t="' + escapeHtml(target) + '"')).join('')
    + (!all && out.length > 5
      ? '<button class="more" data-g="' + escapeHtml(kind) + '">' + escapeHtml(out.length - 5)
        + ' more</button>'
      : '')
    + '</div>';
}

function relationsBoxHtml(item) {
  const family = flatten(item), members = familyMembers(item);
  const groups = RELATION_KINDS.map(([kind, name]) => ({
    kind,
    name,
    out: family.flatMap(({ node }) =>
      relationEnds(node, kind).map(target => ({ source: node.number, target }))),
  })).filter(group => group.out.length);
  if (!groups.length) return '';
  return '<div class="rels">'
    + groups.map(group => relationGroupHtml(item, members, group)).join('') + '</div>';
}

function showMoreRelations(kind) {
  page.moreRelations.add(kind);
  redrawDetail();
  const group = [...query('#det').querySelectorAll('[data-k]')].find(e => e.dataset.k === kind);
  const first = group && group.querySelectorAll('[data-j]')[5];
  if (first) focusTarget(first);
}

function resetFolds(family) {
  page.unfolded.clear();
  page.moreRelations.clear();
  page.foldsOf = family;
}

function keepZoom(root) {
  if (page.zoom && (!root || page.zoom.root !== root.number || !pathTo(root, page.zoom.item))) {
    page.zoom = null;
    moveHighlight(true);
  }
}

function revealAim(root) {
  const aim = page.aim;
  if (!aim || !root || root.number !== aim.family) return;
  const zoomed = zoomPath(root);
  const path = pathTo(zoomed ? zoomed[zoomed.length - 1] : root, aim.number) || [];
  for (let i = 1; i < path.length; i++) {
    if (isFinished(path[i])) {
      page.unfolded.add(path[i - 1].number);
      break;
    }
  }
}

function markAim() {
  const aim = page.aim;
  if (!aim || page.selected !== aim.family || page.view) return;
  const gone = Date.now() - aim.since;
  if (gone > 1600) return;
  const target = aim.heading ? query('#det h3') : byKey('n', String(aim.number));
  if (!target) return;
  target.classList.add('hit');
  clearTimeout(aim.timer);
  aim.timer = setTimeout(() => target.classList.remove('hit'), 1600 - gone);
  if (!aim.done) {
    aim.done = true;
    focusTarget(target);
    target.scrollIntoView({ block: 'nearest' });
  }
}

function chooseFamily() {
  page.treeRequest++;
  if (page.selected !== page.foldsOf) resetFolds(page.selected);
  if (page.view && page.view.family !== page.selected) closeIssue();
  const root = page.selected === null ? null : keptRoot(page.selected);
  keepZoom(root);
  revealAim(root);
  page.last = { root, note: null };
  page.shownDetail = detailHtml(root, null);
  if (page.view) {
    crossfade(query('#det'), '<div class="detail" id="det">' + issueViewHtml() + '</div>');
  } else {
    crossfade(query('#det'), page.shownDetail);
    fillRing();
    markAim();
  }
  if (page.selected !== null) walkFamily(page.selected);
}

function fillDetail(detail, html) {
  const template = document.createElement('template');
  template.innerHTML = html;
  detail.replaceChildren(...template.content.firstElementChild.childNodes);
}

function drawDetail(root, note) {
  revealAim(root);
  page.last = { root, note };
  keepZoom(root);
  if (page.view) return;
  const html = detailHtml(root, note);
  if (html === page.shownDetail) return markAim();
  page.shownDetail = html;
  const detail = query('#det'), restoreFocus = holdFocus(detail);
  const oldRing = detail.querySelector('.ring .fg');
  const from = oldRing && getComputedStyle(oldRing).strokeDashoffset;
  fillDetail(detail, html);
  restoreFocus();
  const ring = detail.querySelector('.ring .fg');
  if (ring && from) ring.style.strokeDashoffset = from;
  fillRing();
  markAim();
}

const redrawDetail = () => drawDetail(page.last.root, page.last.note);

function insideZoom(target) {
  const path = page.last.root && pathTo(page.last.root, page.zoom.item);
  return !!(path && pathTo(path[path.length - 1], target));
}

function landOn(target, family) {
  const away = family !== page.selected;
  if (away) {
    const root = keptRoot(family);
    if (!root) return;
    page.axes.state = isFinished(root) ? 'done' : 'todo';
    if (!matchesKind(root, page.axes.kind)) page.axes.kind = 'all';
    page.selected = family;
    revealRoot(family);
    resetFolds(family);
  } else if (page.zoom && !insideZoom(target)) {
    page.zoom = null;
    moveHighlight(true);
  }
  clearTimeout(page.aim && page.aim.timer);
  const drawnItem = page.zoom && page.zoom.root === family ? page.zoom.item : family;
  page.aim = { number: target, family, heading: target === drawnItem, since: Date.now() };
  if (away) {
    redrawList();
    chooseFamily();
  } else {
    redrawDetail();
  }
}

function goTo(target) {
  const root = page.last.root;
  const found = root && pathTo(root, target) ? null : locate(target);
  if (!found && !root) return;
  closeIssue();
  landOn(target, found ? found.root.number : root.number);
}

function zoomTo(family, item, inDetail) {
  const closed = closeIssue(), zoom = item === family ? null : { root: family, item };
  page.aim = null;
  if (family !== page.selected) {
    if (!keptRoot(family)) return;
    page.selected = family;
    page.zoom = zoom;
    redrawList();
    chooseFamily();
    moveHighlight();
    return;
  }
  page.zoom = zoom;
  if (closed) page.shownDetail = null;
  moveHighlight(inDetail);
  redrawDetail();
  const detail = query('#det');
  if (detail) detail.scrollTop = 0;
  if (inDetail) focusTarget(query('#det h3'));
}
