// What can be changed without touching the pages.
const CONFIG = {
  // false: there are no downloads or public code yet, and the website says so.
  released: true,
  // The account server is running: shows its part of the privacy page.
  accounts: true,
  // Creating accounts from the website. With false it is only possible to sign in.
  signup: true,
  server: 'https://account.fosfo.tv',
  download: 'https://github.com/xrndev/Fosfo/releases/latest',
  // Always the latest version: scripts/release.sh gives the files these names. The short addresses in _redirects point to the same files.
  files: 'https://github.com/xrndev/Fosfo/releases/latest/download/',
  testers: 'https://github.com/xrndev/Fosfo/issues/new?template=tester.yml',
  code: 'https://github.com/xrndev/Fosfo',
  licence: 'https://www.gnu.org/licenses/gpl-3.0.html',
  email: 'hello@fosfo.tv',
  legal: 'legal@fosfo.tv',
  telegram: 'https://t.me/+e7Mlw0tESHMzNTU0',
  // Empty: the donate button is not shown.
  donate: 'https://buymeacoffee.com/xrndev',
  // Stripe prices are created separately, in apps/server/stripe-setup.sh. With `payments: false` the plans are shown as "in preparation".
  payments: true,
  plus: { month: 2.99, year: 24 },
  family: { month: 4.99, year: 39 },
  // Details for the legal notice, in owner.js, which is not in the repository. Whatever is empty is not shown.
  owner: typeof OWNER === 'undefined' ? { name: '', taxId: '', address: '' } : OWNER,
  updated: '2027-01-01',
};
// It always starts in English; the button remembers the chosen language. English is written in the page and Spanish in data-es; data-es-label is the same for screen readers.
let L = 'en';
try { L = localStorage.lang === 'es' ? 'es' : 'en' } catch { }
const t = (en, es) => L === 'es' ? es : en;
const english = new Map(), onChange = [];
// Before the launch: data-before="English|Spanish|link" changes a text (without a link, it stops being one) and data-after hides it.
if (!CONFIG.released) {
  for (const e of document.querySelectorAll('[data-after]')) e.remove();
  for (const e of document.querySelectorAll('[data-before]')) {
    const [en, es, link] = e.dataset.before.split('|');
    e.innerHTML = en; e.dataset.es = es;
    if (link) e.setAttribute('href', link); else { e.removeAttribute('href'); e.removeAttribute('data-url') }
  }
}
if (!CONFIG.signup) for (const e of document.querySelectorAll('[data-signup]')) e.remove();
for (const e of document.querySelectorAll(CONFIG.accounts ? '[data-no-accounts]' : '[data-accounts]')) e.remove();
if (CONFIG.payments) for (const e of document.querySelectorAll('[data-no-payments]')) e.remove();
if (CONFIG.owner.name) for (const e of document.querySelectorAll('[data-pending]')) e.remove();
const setLang = next => {
  L = next;
  document.documentElement.lang = L;
  for (const e of document.querySelectorAll('[data-es],[data-es-label]')) {
    if (!english.has(e)) english.set(e, [e.innerHTML, e.getAttribute('aria-label')]);
    const [html, label] = english.get(e);
    if (e.dataset.es !== undefined) e.innerHTML = t(html, e.dataset.es);
    if (e.dataset.esLabel !== undefined) e.setAttribute('aria-label', t(label, e.dataset.esLabel));
  }
  for (const e of document.querySelectorAll('[data-only]')) e.hidden = e.dataset.only !== L;
  for (const a of document.querySelectorAll('[data-url]')) a.href = CONFIG[a.dataset.url];
  for (const a of document.querySelectorAll('[data-email]')) { a.href = 'mailto:' + CONFIG[a.dataset.email]; a.textContent = CONFIG[a.dataset.email] }
  for (const e of document.querySelectorAll('[data-owner]')) {
    const v = CONFIG.owner[e.dataset.owner];
    if (e.tagName === 'DD') e.hidden = e.previousElementSibling.hidden = !v;
    e.textContent = v || t('The Fosfo project', 'El proyecto Fosfo');
  }
  for (const e of document.querySelectorAll('[data-price]')) { const [p, k] = e.dataset.price.split('.'); e.textContent = new Intl.NumberFormat(L, { style: 'currency', currency: 'EUR', minimumFractionDigits: CONFIG[p][k] % 1 ? 2 : 0 }).format(CONFIG[p][k]) }
  for (const e of document.querySelectorAll('[data-date]')) e.textContent = new Date(CONFIG.updated + 'T12:00').toLocaleDateString(L, { dateStyle: 'long' });
  const b = document.querySelector('#lang');
  b.textContent = t('Español', 'English');
  b.lang = t('es', 'en');
  onChange.forEach(f => f());
};
document.querySelector('#lang').onclick = () => { const n = t('es', 'en'); try { localStorage.lang = n } catch { } setLang(n) };
