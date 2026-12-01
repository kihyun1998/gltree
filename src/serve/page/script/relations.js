const RELATION_KINDS = [
  ['blocked_by_open', 'Blocked by'], ['blocks', 'Blocks'], ['from', 'From'], ['related', 'Related'],
];

const relationEnds = (node, kind) =>
  kind === 'from' ? (node.from == null ? [] : [node.from]) : node[kind] || [];

const familyMembers = root => new Map(flatten(root).map(({ node }) => [node.number, node]));

function relationTarget(members, target, drawn) {
  const node = members.get(target), found = node ? null : locate(target);
  const elsewhere = found && found.root.number !== drawn && found.root.number !== target;
  return { node: node || (found && found.node), inRoot: elsewhere ? found.root.number : null };
}

function relationRowHtml(target, { node, inRoot }, before, key, go) {
  const inner = before + (node ? stateMark(node) : '<span class="st"></span>')
    + '<span class="num">#' + escapeHtml(target) + '</span>' + (node ? titleHtml(node) : '')
    + (inRoot != null ? '<span class="in">in #' + escapeHtml(inRoot) + '</span>' : '');
  return node
    ? '<button class="rel"' + key + go + '>' + inner + '</button>'
    : '<div class="rel"' + key + '>' + inner + '</div>';
}
