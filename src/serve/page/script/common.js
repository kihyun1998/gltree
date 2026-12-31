const query = selector => document.querySelector(selector);

const ESCAPES = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };
const escapeHtml = s => String(s).replace(/[&<>"']/g, c => ESCAPES[c]);

function safeUrl(url, base) {
  if (typeof url !== 'string') return null;
  try {
    const parsed = new URL(url, base || undefined);
    return parsed.protocol === 'http:' || parsed.protocol === 'https:' ? parsed.href : null;
  } catch (e) {
    return null;
  }
}

const asText = value => typeof value === 'string' ? value : JSON.stringify(value);

const reducedMotion = () =>
  typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;

const formatClock = t =>
  new Date(t).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' });

const formatMinute = t =>
  new Date(t).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });

const formatDay = t =>
  new Date(t).toLocaleDateString([], { year: 'numeric', month: 'short', day: 'numeric' });

function formatWhen(t) {
  const date = new Date(t);
  if (isNaN(date)) return String(t);
  return date.toLocaleString([], {
    year: 'numeric', month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit',
  });
}

async function callApi(method, path, sent) {
  const response = await fetch(path, sent === undefined ? { method } : {
    method,
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(sent),
  });
  let value = null;
  try {
    value = await response.json();
  } catch (e) {}
  if (!response.ok) {
    throw new Error(
      value && typeof value.error === 'string' ? value.error : 'HTTP ' + response.status);
  }
  return value;
}

const repoQuery = () => page.repo === null ? '' : '?repo=' + encodeURIComponent(page.repo);

const isFinished = root => root.state === 'closed' && root.closed === root.total;

const percentDone = node =>
  node.total ? Math.round(node.closed / node.total * 100) : (node.state === 'closed' ? 100 : 0);

const itemsLeft = node => node.total ? node.total - node.closed : node.state === 'open' ? 1 : 0;

const openCountHtml = (open, name) => '<span class="' + name + (open ? '' : ' none') + '">'
  + escapeHtml(open) + ' left</span>';

function flatten(node, depth = 0, out = []) {
  out.push({ node, depth });
  node.children.forEach(child => flatten(child, depth + 1, out));
  return out;
}

function pathTo(node, target, path = []) {
  path.push(node);
  if (node.number === target || node.children.some(child => pathTo(child, target, path))) {
    return path;
  }
  path.pop();
  return null;
}

function itemIndex() {
  const tree = page.data.tree;
  if (page.index.tree !== tree) {
    const byNumber = new Map(), entries = [];
    const walk = (node, root, above) => {
      if (!byNumber.has(node.number)) {
        const entry = { node, root, above };
        byNumber.set(node.number, entry);
        entries.push(entry);
      }
      node.children.forEach(child => walk(child, root, above.concat(node.number)));
    };
    tree.roots.forEach(root => walk(root, root, []));
    keepIndex({ tree, byNumber, entries });
  }
  return page.index.entries;
}

function locate(number) {
  itemIndex();
  return page.index.byNumber.get(number);
}

const closedClass = node => node.state === 'closed' ? 'closed' : '';

const MARK_LABELS = { done: 'done', blocked: 'blocked', open: 'to do' };

function stateMark(node) {
  const kind = node.state === 'closed' ? 'done' : node.blocked_by_open.length ? 'blocked' : 'open';
  return '<span class="st ' + kind + '" role="img" aria-label="' + MARK_LABELS[kind] + '"></span>';
}

const titleHtml = (node, before = '') =>
  '<span class="title ' + closedClass(node) + '">' + before + escapeHtml(node.title) + '</span>';

const numberList = numbers => numbers.map(n => '#' + escapeHtml(n)).join(', ');

const numberPath = numbers => numbers.map(n => '#' + escapeHtml(n)).join(' › ');

const blockedByChip = node => node.blocked_by_open.length
  ? '<span class="blk">blocked by ' + numberList(node.blocked_by_open) + '</span>'
  : '';

const blocksChip = node => node.blocks && node.blocks.length
  ? '<span class="bks">blocks ' + numberList(node.blocks) + '</span>'
  : '';

const labelChipsHtml = labels => labels.length
  ? '<div class="chips">'
    + labels.map(label => '<span class="chip">' + escapeHtml(label) + '</span>').join('')
    + '</div>'
  : '';

const gitlabLinkHtml = href => href
  ? '<a class="open-gl" href="' + escapeHtml(href) + '" target="_blank" rel="noopener noreferrer">'
    + 'Open in GitLab ↗</a>'
  : '';

const hasDroppedLabel = (root, badge) =>
  (badge.dropped || []).some(label => root.labels.includes(label));

const mostUrgent = (values, order) =>
  order.find(value => values.includes(value)) ?? values.sort()[0];

function valueShown(root, badge, listedIn) {
  const values = root.labels.filter(label => label.startsWith(badge.prefix))
    .map(label => label.slice(badge.prefix.length));
  if (badge.version && values.includes(listedIn)) return listedIn;
  return badge.order ? mostUrgent(values, badge.order) : values[0];
}

function badgesOf(root, listedIn = null) {
  return page.data.badges.map(badge => {
    const value = valueShown(root, badge, listedIn);
    if (value !== undefined) return { badge, value };
    if (root.state === 'closed' && badge.missing != null && !hasDroppedLabel(root, badge)) {
      return { badge, missing: true };
    }
    return null;
  }).filter(Boolean);
}

const badgeChip = shown => shown.missing
  ? '<span class="badge todo">' + escapeHtml(shown.badge.name) + ': '
    + escapeHtml(shown.badge.missing) + '</span>'
  : '<span class="badge val">' + escapeHtml(shown.badge.name) + ': '
    + escapeHtml(shown.value) + '</span>';

function crossfade(old, html) {
  const template = document.createElement('template');
  template.innerHTML = html;
  const fresh = template.content.firstElementChild;
  fresh.classList.add('enter');
  if (!old.firstChild || reducedMotion()) return old.replaceWith(fresh);
  const place = {
    top: old.offsetTop + 'px',
    left: old.offsetLeft + 'px',
    right: old.parentNode.clientWidth - old.offsetLeft - old.offsetWidth + 'px',
    height: old.offsetHeight + 'px',
    opacity: getComputedStyle(old).opacity,
  };
  const end = e => {
    if (e.target === old && e.animationName === 'out') old.remove();
  };
  old.before(fresh);
  old.removeAttribute('id');
  old.classList.add('ghost');
  old.inert = true;
  Object.assign(old.style, place);
  old.addEventListener('animationend', end);
  old.addEventListener('animationcancel', end);
}

function fillRing() {
  const ring = query('.ring .fg');
  if (ring) {
    requestAnimationFrame(() => requestAnimationFrame(() => {
      ring.style.strokeDashoffset = ring.dataset.off;
    }));
  }
}
