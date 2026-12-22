// PROTOTYPE for #64, throwaway: `node prototype/64-version-groups/build.mjs` puts the real page, a stubbed API
// and three ways to set the version groups apart into index.html, which opens in a browser as it is.
import { readFileSync, writeFileSync } from 'node:fs';
const here = new URL('.', import.meta.url), page = new URL('../../src/serve/page/', here);
const read = (name, base) => readFileSync(new URL(name, base), 'utf8');
const order = [...read('../routes.rs', page).matchAll(/page\/script\/(\w+\.js)/g)].map(m => m[1]);
const html = read('index.html', page)
  .replace('/* style.css */', () => read('style.css', page) + read('variants.css', here))
  .replace('// script.js', () => [read('stub.js', here), ...order.map(f => read('script/' + f, page)), read('variants.js', here)].join('\n'));
writeFileSync(new URL('index.html', here), html);
console.log('wrote index.html,', order.length, 'page scripts');
