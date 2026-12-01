const indentStyle = depth => ' style="padding-left:' + (8 + (depth - 1) * 22) + 'px"';

function treeRowMetaHtml(node) {
  const hidden = node.labels.slice(3);
  return blockedByChip(node) + blocksChip(node)
    + node.labels.slice(0, 3).map(label => '<span class="chip">' + escapeHtml(label) + '</span>')
      .join('')
    + (hidden.length
      ? '<span class="chip" title="' + escapeHtml(hidden.join(', ')) + '">+' + hidden.length
        + '</span>'
      : '');
}

function treeRowHtml(node, depth) {
  const meta = treeRowMetaHtml(node), href = safeUrl(node.url), number = escapeHtml(node.number);
  const attributes = ' data-n="' + number + '"' + indentStyle(depth);
  const inner = stateMark(node) + '<span class="num">#' + number + '</span>' + titleHtml(node)
    + '<span class="go" aria-hidden="true">›</span>'
    + (meta ? '<span class="meta">' + meta + '</span>' : '');
  const row = href
    ? '<a class="node" href="' + escapeHtml(href) + '" target="_blank" rel="noopener noreferrer"'
      + attributes + '>' + inner + '</a>'
    : '<button class="node"' + attributes + '>' + inner + '</button>';
  if (!node.children.length) return row;
  return '<div class="zrow">' + row + '<button class="zchip" data-z="' + number
    + '" aria-label="Zoom into #' + number + '" title="Zoom into #' + number + '">▸ '
    + node.children.length + '</button></div>';
}

function branchRows(parent, depth, out, all) {
  const fold = !(all || page.showDone || page.unfolded.has(parent.number));
  let foldShown = false;
  parent.children.forEach(child => {
    if (fold && isFinished(child)) {
      if (!foldShown) {
        foldShown = true;
        out.push('<button class="node fold" data-u="' + escapeHtml(parent.number) + '"'
          + indentStyle(depth) + '><span>✓ ' + parent.children.filter(isFinished).length
          + ' done — show</span></button>');
      }
      return;
    }
    out.push(treeRowHtml(child, depth));
    branchRows(child, depth + 1, out, all || isFinished(child));
  });
  return out;
}

function unfold(button) {
  page.unfolded.add(+button.dataset.u);
  redrawDetail();
}
