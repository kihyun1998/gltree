
const flatSections = sectionsHtml;
sectionsHtml = (...args) => {
  const html = flatSections(...args);
  if (VARIANT === 'now' || !html.includes('class="gh')) return html;
  const from = document.createElement('template'), to = document.createElement('div');
  from.innerHTML = html;
  let rows = null;
  [...from.content.childNodes].forEach(node => {
    if (node.classList && node.classList.contains('gh')) {
      const open = node.getAttribute('aria-expanded') === 'true', heads = node.dataset.vg === RELEASED;
      const group = document.createElement('div');
      group.className = 'g ' + (open && !heads ? 'open' : 'closed') + (heads ? ' heads' : '') + (node.classList.contains('sub') ? ' under' : '');
      rows = document.createElement('div');
      rows.className = 'rows';
      group.append(node, rows);
      to.append(group);
    } else rows.append(node);
  });
  to.querySelectorAll('.rows:empty').forEach(e => e.remove());
  return to.innerHTML;
};
const placeHighlight = moveHighlight;
moveHighlight = stay => {
  const list = query('#lst');
  if (list) list.classList.toggle('has-g', !!list.querySelector('.g'));
  placeHighlight(stay);
};
const KEYS = Object.keys(NAMES);
const go = change => { location.search = '?' + new URLSearchParams({ variant: VARIANT, scene: SCENE, theme: params.get('theme') || 'system', ...change }); };
const step = by => go({ variant: KEYS[(KEYS.indexOf(VARIANT) + by + KEYS.length) % KEYS.length] });
if (['light', 'dark'].includes(params.get('theme'))) document.documentElement.dataset.theme = params.get('theme');
const options = (all, chosen) => Object.entries(all).map(([k, v]) => '<option value="' + k + '"' + (k === chosen ? ' selected' : '') + '>' + v + '</option>').join('');
const proto = document.createElement('div');
proto.className = 'proto';
proto.innerHTML = '<button data-p="-1" aria-label="Previous variant">←</button><b>' + (VARIANT === 'now' ? '' : VARIANT + ': ') + NAMES[VARIANT] + '</b><button data-p="1" aria-label="Next variant">→</button><select data-q="scene" aria-label="Amount">'
  + options(SCENES, SCENE) + '</select><select data-q="theme" aria-label="Theme">' + options({ system: 'System theme', light: 'Light', dark: 'Dark' }, params.get('theme')) + '</select><span>prototype</span>';
proto.onclick = e => { if (e.target.dataset.p) step(+e.target.dataset.p); };
proto.onchange = e => go({ [e.target.dataset.q]: e.target.value });
document.body.append(proto);
document.addEventListener('keydown', e => {
  if ((e.key === 'ArrowLeft' || e.key === 'ArrowRight') && !e.target.closest('input,select,[role=radio],[role=menuitemradio],[role=menu],#vmenu')) step(e.key === 'ArrowLeft' ? -1 : 1);
});
