function searchByNumber(digits) {
  const number = +digits;
  return itemIndex()
    .filter(e => e.node.number === number || String(e.node.number).startsWith(digits))
    .sort((a, b) => (b.node.number === number) - (a.node.number === number)
      || a.node.number - b.node.number)
    .slice(0, 10);
}

function searchByWords(words) {
  return itemIndex()
    .filter(e => {
      const title = String(e.node.title).toLowerCase();
      return words.every(word => title.includes(word));
    })
    .sort((a, b) => (a.node.state === 'closed') - (b.node.state === 'closed')
      || b.node.number - a.node.number)
    .slice(0, 30);
}

function searchItems(text) {
  const number = /^#?(\d+)$/.exec(text);
  if (number) return { words: null, hits: searchByNumber(number[1]) };
  const words = text.toLowerCase().split(/\s+/);
  return { words, hits: searchByWords(words) };
}

function highlightWords(title, words) {
  const s = String(title), lower = s.toLowerCase();
  if (!words || lower.length !== s.length) return escapeHtml(s);
  const marked = [];
  words.forEach(word => {
    for (let i = lower.indexOf(word); i >= 0; i = lower.indexOf(word, i + word.length)) {
      for (let k = i; k < i + word.length; k++) marked[k] = true;
    }
  });
  let out = '', open = false;
  for (let i = 0; i < s.length; i++) {
    const on = !!marked[i];
    if (on !== open) {
      out += on ? '<mark>' : '</mark>';
      open = on;
    }
    out += escapeHtml(s[i]);
  }
  return out + (open ? '</mark>' : '');
}

function resultRowHtml(entry, k, words) {
  const node = entry.node;
  const place = node.number === entry.root.number
    ? 'family'
    : 'in ' + numberPath(entry.above);
  return '<div class="res" role="option" id="res' + k + '" data-k="' + k
    + '" aria-selected="false">' + stateMark(node) + '<span class="num">#'
    + escapeHtml(node.number) + '</span><span class="title ' + closedClass(node) + '">'
    + highlightWords(node.title, words) + '</span><small>' + place + '</small></div>';
}

function runSearch() {
  const input = query('#find'), box = query('#hits'), text = input.value.trim();
  if (!text) {
    hideResults();
    return;
  }
  if (!page.data) {
    page.results = [];
    box.innerHTML = '<div class="none">Waiting for the full read…</div>';
  } else {
    const { hits, words } = searchItems(text);
    page.results = hits;
    box.innerHTML = hits.length
      ? hits.map((entry, k) => resultRowHtml(entry, k, words)).join('')
      : '<div class="none">No item matches</div>';
  }
  box.hidden = false;
  input.setAttribute('aria-expanded', 'true');
  highlightResult(page.results.length ? 0 : -1);
}

function highlightResult(k) {
  page.resultAt = k;
  const input = query('#find');
  [...query('#hits').children].forEach((row, j) => {
    if (row.dataset.k == null) return;
    const on = j === k;
    row.setAttribute('aria-selected', String(on));
    if (on) {
      input.setAttribute('aria-activedescendant', row.id);
      row.scrollIntoView({ block: 'nearest' });
    }
  });
  if (k < 0) input.removeAttribute('aria-activedescendant');
}

function hideResults() {
  const input = query('#find');
  query('#hits').hidden = true;
  input.setAttribute('aria-expanded', 'false');
  input.removeAttribute('aria-activedescendant');
  page.results = [];
  page.resultAt = -1;
}

function chooseResult(k) {
  const entry = page.results[k];
  if (!entry) return;
  hideResults();
  if (page.zoom) {
    page.zoom = null;
    moveHighlight(true);
  }
  goTo(entry.node.number);
}

function onSearchKey(e) {
  const open = !query('#hits').hidden;
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    if (!open) {
      runSearch();
      e.preventDefault();
      return;
    }
    const count = page.results.length;
    if (count) {
      e.preventDefault();
      highlightResult((page.resultAt + (e.key === 'ArrowDown' ? 1 : count - 1)) % count);
    }
    return;
  }
  if (e.key === 'Enter') {
    if (open && page.resultAt >= 0) {
      e.preventDefault();
      chooseResult(page.resultAt);
    }
    return;
  }
  if (e.key === 'Escape' && open) {
    e.preventDefault();
    hideResults();
  }
}
