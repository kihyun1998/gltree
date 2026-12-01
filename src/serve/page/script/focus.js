const FOCUS_KEYS = ['s', 'x', 'n', 'u', 'j', 'g', 'z', 'p', 'ik'];

function byKey(key, value) {
  const within = query(key === 's' || key === 'x' ? '#rows' : '#det');
  if (!within) return within;
  return [...within.querySelectorAll('[data-' + key + ']')].find(e => e.dataset[key] === value);
}

function focusTarget(target) {
  if (!target) return;
  target.focus({ preventScroll: true });
  if (document.activeElement !== target) {
    target.tabIndex = -1;
    target.addEventListener('blur', () => target.removeAttribute('tabindex'), { once: true });
    target.focus({ preventScroll: true });
  }
  const list = query('#lst');
  if (list && target.parentNode === query('#rows')) scrollIntoList(list, target);
}

const rowLink = child => child.matches('.zrow') ? child.firstElementChild : child;

function holdFocus(root) {
  const active = document.activeElement;
  if (!active || !root.contains(active)) return () => {};
  const key = FOCUS_KEYS.find(k => k in active.dataset);
  const value = key && active.dataset[key];
  const onGitlabLink = active.matches('.open-gl');
  const onViewIssue = active.matches('.view-it');
  const onHeading = active.matches('#det h3');
  const id = active.id;
  const inList = !!active.closest('#lst');
  const family = page.selected;
  const treeRow = active.closest('#det .tree>*');
  const position = treeRow ? [...treeRow.parentNode.children].indexOf(treeRow) : -1;
  return () => {
    const tree = query('#det .tree');
    const counterpart = key ? byKey(key, value)
      : onGitlabLink ? query('#det .open-gl')
      : onViewIssue ? query('#det .view-it')
      : onHeading ? query('#det h3')
      : id ? document.getElementById(id)
      : null;
    if (counterpart) return focusTarget(counterpart);
    if (inList) return focusTarget(byKey('s', String(page.selected)) || query('#lst'));
    const rowsLeft = page.selected === family && position >= 0 && tree && tree.children.length;
    focusTarget(rowsLeft
      ? rowLink(tree.children[Math.min(position, tree.children.length - 1)])
      : query('#det'));
  };
}
