const FOCUS_KEYS = ['s', 'x', 'vg', 'vk', 'vm', 'n', 'u', 'j', 'g', 'z', 'p', 'ik'];

const KEY_HOMES = { s: '#rows', x: '#rows', vg: '#rows', vk: '.hero', vm: '.hero' };

function byKey(key, value, group) {
  const within = query(KEY_HOMES[key] || '#det');
  if (!within) return within;
  const found = [...within.querySelectorAll('[data-' + key + ']')].filter(e => e.dataset[key] === value);
  return found.find(e => e.dataset.sg === group) || found[0];
}

function whenFocusLeaves(element, undo) {
  const done = new AbortController();
  const check = () => {
    if (document.activeElement === element) return;
    done.abort();
    undo();
  };
  element.addEventListener('blur', check, { signal: done.signal });
  addEventListener('focus', check, { signal: done.signal });
  return done.signal;
}

function lendTabIndex(target) {
  if (target.hasAttribute('tabindex')) return;
  target.tabIndex = -1;
  whenFocusLeaves(target, () => target.removeAttribute('tabindex'));
}

function focusTarget(target) {
  if (!target) return false;
  target.focus({ preventScroll: true });
  if (document.activeElement !== target) {
    lendTabIndex(target);
    target.focus({ preventScroll: true });
  }
  const list = query('#lst');
  if (list && target.closest('#rows')) scrollIntoList(list, target);
  return document.activeElement === target;
}

const rowLink = child => child.matches('.zrow') ? child.firstElementChild : child;

function spotOf(active) {
  const key = FOCUS_KEYS.find(k => k in active.dataset);
  const treeRow = active.closest('#det .tree>*');
  return {
    key,
    value: key && active.dataset[key],
    group: active.dataset.sg,
    onGitlabLink: active.matches('.open-gl'),
    onViewIssue: active.matches('.view-it'),
    onHeading: active.matches('#det h3'),
    id: active.id,
    inList: !!active.closest('#lst'),
    inHero: !!active.closest('.hero'),
    family: page.selected,
    position: treeRow ? [...treeRow.parentNode.children].indexOf(treeRow) : -1,
  };
}

function counterpartOf(spot) {
  if (spot.key) return byKey(spot.key, spot.value, spot.group);
  if (spot.onGitlabLink) return query('#det .open-gl');
  if (spot.onViewIssue) return query('#det .view-it');
  if (spot.onHeading) return query('#det h3');
  return spot.id ? document.getElementById(spot.id) : null;
}

function standIn(container, spot) {
  if (!focusTarget(container)) return;
  lendTabIndex(container);
  const marked = isFallback(container);
  keepFallback(container, spot);
  if (marked) return;
  const drop = () => dropFallback(container);
  const focusLeft = whenFocusLeaves(container, drop);
  container.addEventListener('pointerdown', drop, { signal: focusLeft });
}

function holdFocus(root) {
  const active = document.activeElement;
  if (!active || !root.contains(active)) return () => {};
  const spot = isFallback(active) ? page.fallback.spot : spotOf(active);
  return () => {
    const counterpart = counterpartOf(spot);
    if (counterpart) return focusTarget(counterpart);
    if (spot.inHero && focusTarget(query('#vmenu'))) return;
    if (spot.inList) {
      const row = byKey('s', String(page.selected), page.selectedGroup);
      return row ? focusTarget(row) : standIn(query('#lst'), { inList: true });
    }
    const tree = query('#det .tree');
    if (page.selected === spot.family && spot.position >= 0 && tree && tree.children.length) {
      return focusTarget(rowLink(tree.children[Math.min(spot.position, tree.children.length - 1)]));
    }
    standIn(query('#det'), spot);
  };
}
