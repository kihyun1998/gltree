function onPageClick(e) {
  if (e.target.closest('#to-set')) return openSettings();
  const radio = e.target.closest('.seg [role=radio]');
  if (radio) return chooseAxisValue(radio);
  if (e.target.closest('#vall')) return showAllVersions();
  if (e.target.closest('#vmenu')) return toggleVersionMenu();
  const fromMenu = e.target.closest('[data-vm]');
  if (fromMenu) return chooseFromMenu(fromMenu.dataset.vm);
  const version = e.target.closest('[data-vk]');
  if (version) return chooseVersion(version.dataset.vk);
  const group = e.target.closest('[data-vg]');
  if (group) return toggleGroup(group.dataset.vg);
  if (e.target.closest('#fa')) return foldAll();
  if (e.target.closest('#vb')) return leaveIssue();
  const viewButton = e.target.closest('[data-v]');
  if (viewButton) return openIssue(+viewButton.dataset.v, 'head');
  const treeRow = e.target.closest('#det .tree [data-n]');
  if (treeRow) {
    if (e.button || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return;
    e.preventDefault();
    return openIssue(+treeRow.dataset.n, 'row');
  }
  const fold = e.target.closest('[data-u]');
  if (fold) return unfold(fold);
  const zoomButton = e.target.closest('[data-z],[data-p]');
  if (zoomButton) {
    return zoomTo(page.selected, +(zoomButton.dataset.z ?? zoomButton.dataset.p), true);
  }
  const subRow = e.target.closest('[data-x]');
  if (subRow) {
    const item = +subRow.dataset.x, found = locate(item);
    if (found) zoomTo(found.root.number, item, false, subRow.dataset.sg ?? null);
    return;
  }
  const ownRelation = e.target.closest('[data-iv]');
  if (ownRelation) {
    const target = +ownRelation.dataset.iv;
    if (page.last.root && pathTo(page.last.root, target)) {
      openIssue(target, 'row', page.view && page.view.top);
    } else {
      goTo(target);
    }
    return;
  }
  const relation = e.target.closest('[data-t]');
  if (relation) return goTo(+relation.dataset.t);
  const more = e.target.closest('[data-g]');
  if (more) return showMoreRelations(more.dataset.g);
  const rootRow = e.target.closest('[data-s]');
  if (rootRow) chooseRootRow(+rootRow.dataset.s, rootRow.dataset.sg ?? null);
}

function chooseRootRow(number, group) {
  const earlier = chooseRoot(number, group);
  if (number === earlier.family) {
    if (earlier.view) {
      restoreTree(earlier.view, false);
    } else if (earlier.zoom) {
      redrawDetail();
      query('#det').scrollTop = 0;
    }
    moveHighlight();
    walkFamily(number);
    return;
  }
  moveHighlight();
  chooseFamily();
}

query('#sd').onclick = toggleShowDone;
query('#sd').onkeydown = e => {
  if (e.key === ' ' || e.key === 'Enter') {
    e.preventDefault();
    toggleShowDone();
  }
};
query('#rf').onclick = refresh;
query('#gear').onclick = () => settingsShown() ? closeSettings() : openSettings();
query('#set').onclick = onSettingsClick;
query('#set').onkeydown = onSettingsKey;
query('#set-add').onsubmit = addRepo;
query('#m').onkeydown = e => {
  onRadioKey(e, chooseAxisValue);
  onVersionMenuKey(e);
};
query('#m').addEventListener('mousedown', e => {
  if (e.target.closest('#vpop')) e.preventDefault();
});
query('#m').addEventListener('focusout', e => {
  if (page.versionMenu && e.target.closest('.vmenu')) setTimeout(leaveVersionMenu);
});
query('#m').onclick = onPageClick;
query('#find').oninput = runSearch;
query('#find').onkeydown = onSearchKey;
query('#hits').onmousedown = e => e.preventDefault();
query('#hits').onclick = e => {
  const row = e.target.closest('[data-k]');
  if (row) chooseResult(+row.dataset.k);
};
query('.find').addEventListener('focusout', e => {
  if (!query('.find').contains(e.relatedTarget)) hideResults();
});
boot();
