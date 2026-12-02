const KEPT_TAGS = new Set([
  'p br hr h1 h2 h3 h4 h5 h6 ul ol li table thead tbody tfoot tr th td caption pre',
  'code blockquote strong b em i s del ins sub sup span div a input details summary',
  'kbd dl dt dd mark small',
].join(' ').split(' '));

const DROPPED_TAGS = new Set([
  'script style template iframe frame frameset object embed noscript noembed',
  'textarea select button form svg math video audio canvas link meta base title',
  'head',
].join(' ').split(' '));

function makeOutwardLink(link, href) {
  link.href = href;
  link.target = '_blank';
  link.rel = 'noopener noreferrer';
}

function rebuildImage(image, target, base, insideLink) {
  const href = safeUrl(image.getAttribute('data-src') || image.getAttribute('src'), base);
  const alt = image.getAttribute('alt'), label = alt ? 'Image: ' + alt : 'Image';
  if (href && !insideLink) {
    const link = document.createElement('a');
    makeOutwardLink(link, href);
    link.textContent = label;
    target.append(link);
  } else {
    target.append(label);
  }
}

function rebuildCheckbox(input, target) {
  if (String(input.getAttribute('type')).toLowerCase() !== 'checkbox') return;
  const box = document.createElement('input');
  box.type = 'checkbox';
  box.disabled = true;
  box.defaultChecked = input.hasAttribute('checked');
  target.append(box);
}

function rebuildLink(source, target, base, insideLink) {
  const href = safeUrl(source.getAttribute('href'), base);
  if (!href || insideLink) return rebuildNodes(source, target, base, insideLink);
  const link = document.createElement('a');
  makeOutwardLink(link, href);
  const title = source.getAttribute('title');
  if (title) link.title = title;
  rebuildNodes(source, link, base, true);
  if (link.textContent.trim()) target.append(link);
}

function copyCellAttributes(source, copy) {
  ['colspan', 'rowspan'].forEach(name => {
    const value = source.getAttribute(name);
    if (value && /^\d{1,3}$/.test(value)) copy.setAttribute(name, value);
  });
  const align = String(source.getAttribute('align') || source.style.textAlign).toLowerCase();
  if (['left', 'center', 'right'].includes(align)) copy.style.textAlign = align;
}

function rebuildNodes(source, target, base, insideLink) {
  for (const child of source.childNodes) {
    if (child.nodeType === 3) {
      target.append(child.data);
      continue;
    }
    if (child.nodeType !== 1) continue;
    const tag = child.localName;
    if (DROPPED_TAGS.has(tag)) continue;
    if (tag === 'img') {
      rebuildImage(child, target, base, insideLink);
      continue;
    }
    if (!KEPT_TAGS.has(tag)) {
      rebuildNodes(child, target, base, insideLink);
      continue;
    }
    if (tag === 'input') {
      rebuildCheckbox(child, target);
      continue;
    }
    if (tag === 'a') {
      rebuildLink(child, target, base, insideLink);
      continue;
    }
    const copy = document.createElement(tag);
    if (tag === 'td' || tag === 'th') copyCellAttributes(child, copy);
    if (tag === 'ol') {
      const start = child.getAttribute('start');
      if (start && /^\d{1,9}$/.test(start)) copy.setAttribute('start', start);
    }
    if (tag === 'details' && child.hasAttribute('open')) copy.setAttribute('open', '');
    rebuildNodes(child, copy, base, insideLink);
    target.append(copy);
  }
}

const FRONT_MATTER = 'pre[data-lang-params="frontmatter"]';

function cleanHtml(html, base, withHeader) {
  const body = new DOMParser().parseFromString(String(html), 'text/html').body;
  if (withHeader) {
    const first = body.firstElementChild;
    if (first && (first.matches(FRONT_MATTER)
      || first.classList.contains('markdown-code-block') && first.querySelector(FRONT_MATTER))) {
      first.remove();
    }
  }
  const out = document.createElement('div');
  rebuildNodes(body, out, base, false);
  return out.innerHTML;
}

function stripHeader(text) {
  const s = String(text ?? '');
  const fence = /^\+\+\+\r?\n/.exec(s);
  if (!fence) return s;
  let at = fence[0].length;
  for (const line of s.slice(at).split(/(?<=\n)/)) {
    at += line.length;
    if (line.replace(/\r?\n$/, '') === '+++') return s.slice(at).replace(/^(\r?\n)+/, '');
  }
  return s;
}

function proseHtml(text, html, base, withHeader, empty) {
  if (typeof html === 'string') {
    const cleaned = cleanHtml(html, base, withHeader);
    if (cleaned.trim()) return '<div class="md">' + cleaned + '</div>';
  }
  const plain = withHeader ? stripHeader(text) : String(text ?? '');
  if (plain.trim()) return '<div class="md plain">' + escapeHtml(plain) + '</div>';
  return empty ? '<div class="md none">' + escapeHtml(empty) + '</div>' : '';
}

function commentHtml(comment, base) {
  return '<div class="cmt"><div class="who"><b>' + escapeHtml(comment.author ?? 'unknown')
    + '</b><span>' + escapeHtml(formatWhen(comment.created_at)) + '</span>'
    + (comment.internal ? '<span class="int">internal</span>' : '') + '</div>'
    + proseHtml(comment.body, comment.body_html, base, false, '') + '</div>';
}

function commentsHtml(comments, base) {
  const heading = label => '<div class="cmts"><div class="k">' + escapeHtml(label) + '</div>';
  if (!Array.isArray(comments)) {
    return heading('Comments')
      + '<div class="wait">Comments not recorded; take a fresh snapshot</div></div>';
  }
  if (!comments.length) return heading('Comments') + '<div class="wait">No comments</div></div>';
  return heading(comments.length + (comments.length === 1 ? ' comment' : ' comments'))
    + comments.map(comment => commentHtml(comment, base)).join('') + '</div>';
}

function ownRelationsHtml(node) {
  const groups = RELATION_KINDS
    .map(([kind, name]) => ({ kind, name, targets: relationEnds(node, kind) }))
    .filter(group => group.targets.length);
  if (!groups.length) return '';
  const members = page.last.root ? familyMembers(page.last.root) : new Map();
  return '<div class="rels own">' + groups.map(({ kind, name, targets }) => '<div><div class="k">'
    + escapeHtml(name) + ' · ' + targets.length + '</div>'
    + targets.map(target => relationRowHtml(target, relationTarget(members, target, null), '', '',
      ' data-iv="' + escapeHtml(target) + '" data-ik="' + escapeHtml(kind + ':' + target) + '"'))
      .join('')
    + '</div>').join('') + '</div>';
}

function issueBodyHtml(view, href) {
  const got = view.got;
  if (got) {
    return proseHtml(got.body, got.body_html, href, true, 'No description')
      + commentsHtml(got.comments, href);
  }
  if (view.error != null) {
    return '<div class="bad">Cannot read #' + escapeHtml(view.number) + ': '
      + escapeHtml(view.error) + '</div>';
  }
  return '<div class="wait">Reading #' + escapeHtml(view.number) + ' from GitLab…</div>';
}

function issueViewHtml() {
  const view = page.view, node = view.node || {};
  const item = view.got || {
    number: view.number,
    title: node.title,
    state: node.state,
    labels: node.labels || [],
    url: node.url,
  };
  const href = safeUrl(item.url);
  const mark = stateMark({ state: item.state, blocked_by_open: node.blocked_by_open || [] });
  return '<div class="iv-top"><button class="back" id="vb">← Back to the tree</button>'
    + gitlabLinkHtml(href) + '</div>'
    + '<div class="head">' + mark + '<span class="num">#' + escapeHtml(item.number)
    + (item.state ? ' · ' + escapeHtml(item.state) : '')
    + (view.above.length ? ' · ' + numberPath(view.above) + ' ›' : '')
    + '</span></div><h3>' + escapeHtml(item.title ?? '') + '</h3>'
    + (view.node ? ownRelationsHtml(view.node) : '')
    + labelChipsHtml(Array.isArray(item.labels) ? item.labels : [])
    + issueBodyHtml(view, href);
}

function drawIssueView(opening) {
  const detail = query('#det');
  if (!detail || !page.view) return;
  const restoreFocus = opening ? null : holdFocus(detail);
  fillDetail(detail, '<div>' + issueViewHtml() + '</div>');
  if (opening) {
    detail.scrollTop = 0;
    focusTarget(query('#vb'));
  } else {
    restoreFocus();
  }
}

function openIssue(number, from, top) {
  const root = page.last.root;
  if (!root) return;
  const path = pathTo(root, number);
  if (!path) return;
  const ticket = ++page.itemRequest;
  page.view = {
    number,
    family: page.selected,
    top: top ?? query('#det').scrollTop,
    from,
    node: path[path.length - 1],
    above: path.slice(0, -1).map(node => node.number),
    got: null,
    error: null,
  };
  drawIssueView(true);
  const current = () => page.view && ticket === page.itemRequest;
  callApi('GET', '/api/item/' + number + repoQuery()).then(value => {
    if (!current()) return;
    page.view.got = value;
    drawIssueView(false);
  }, e => {
    if (!current()) return;
    page.view.error = e.message;
    drawIssueView(false);
  });
}

function closeIssue() {
  if (!page.view) return null;
  const view = page.view;
  page.view = null;
  page.itemRequest++;
  page.shownDetail = null;
  return view;
}

function restoreTree(view, focus) {
  const detail = query('#det');
  page.shownDetail = detailHtml(page.last.root, page.last.note);
  fillDetail(detail, page.shownDetail);
  const ring = detail.querySelector('.ring .fg');
  if (ring) ring.style.strokeDashoffset = ring.dataset.off;
  detail.scrollTop = view.top;
  if (!focus) return;
  if (view.from === 'head') return focusTarget(query('#det .view-it'));
  const number = String(view.number);
  const row = byKey('n', number);
  if (row) return focusTarget(row);
  standIn(detail, { key: 'n', value: number, position: -1 });
}

function leaveIssue() {
  const view = closeIssue();
  if (view) restoreTree(view, true);
}
