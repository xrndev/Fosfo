// Account from the website: the same as in the app. Read-only; a key is derived from the password on this device and it is the only thing sent.
{
const $ = s => document.querySelector(s), $$ = s => document.querySelectorAll(s);
const hex = b => [...new Uint8Array(b)].map(x => x.toString(16).padStart(2, '0')).join('');
const clean = s => s.trim().toLowerCase();
// Same as `keys` in lumbra-core/src/sync.rs. The part that decrypts the add-ons is not computed here.
const deriveKey = async (email, text) => {
  const u = new TextEncoder(), base = await crypto.subtle.importKey('raw', u.encode(text), 'PBKDF2', false, ['deriveBits']);
  const master = await crypto.subtle.deriveBits({ name: 'PBKDF2', hash: 'SHA-256', salt: u.encode('lumbra:' + clean(email)), iterations: 600000 }, base, 256);
  const h = await crypto.subtle.importKey('raw', master, { name: 'HMAC', hash: 'SHA-256' }, false, ['sign']);
  return hex(await crypto.subtle.sign('HMAC', h, u.encode('entrada')));
};
// The session lasts as long as the tab.
let plan = null, purchase = (location.hash.match(/^#buy-((?:plus|family)_(?:month|year))$/) || [])[1] || '';
let session = null, items = [], profile = '', email = '', reason = '', auth = '', last = null;
try { session = JSON.parse(sessionStorage.account || 'null') } catch { }
const keep = s => { session = s; try { s ? sessionStorage.account = JSON.stringify(s) : sessionStorage.removeItem('account') } catch { } };
const send = async (path, body, method = 'POST') => {
  let r;
  try { r = await fetch(CONFIG.server + '/v1/' + path, { method: method, headers: { 'content-type': 'application/json', ...(session && { authorization: 'Bearer ' + session.token }) }, body: JSON.stringify(body) }) } catch { throw 'network' }
  const j = r.status === 204 ? {} : await r.json().catch(() => ({}));
  if (!r.ok) throw j.error || 'server';
  return j;
};
const message = c => ({
  credenciales: t('Wrong email or password.', 'El correo o la contraseña no son correctos.'),
  codigo: t('That code is wrong or has expired.', 'Ese código no es correcto o ha caducado.'),
  correo: t('Check the email address.', 'Revisa el correo.'),
  espera: t('Too many attempts. Wait a while and try again.', 'Demasiados intentos. Espera un rato y prueba otra vez.'),
  network: t('Could not connect. Check your internet and try again.', 'No se ha podido conectar. Revisa tu internet y prueba otra vez.'),
  suscrito: t('You already have a plan. Use "Manage or cancel" to change it.', 'Ya tienes un plan. Usa «Gestionar o cancelar» para cambiarlo.'),
  plan: t('That plan is not available right now.', 'Ese plan no está disponible ahora.'),
  familia: t('Your family is full. Remove someone first.', 'Tu familia está completa. Quita antes a alguien.'),
  sesion: t('Your session has ended. Sign in again.', 'La sesión ha terminado. Vuelve a entrar.'),
}[c] || t('Something went wrong on our side. Try again in a while.', 'Algo ha fallado por nuestra parte. Prueba dentro de un rato.'));
const show = what => {
  for (const s of $$('main>section')) s.hidden = s.id !== what;
  for (const m of $$('.error')) m.textContent = '';
  last = null;
  if (what === 'code') { const n = reason === 'forgot'; $('#newpass').hidden = !n; $('#newpass input').required = n }
  $('#' + what + ' input')?.focus({ preventScroll: true });
};

// ---- Plan ----
const el = (kind, text, look = '') => { const e = document.createElement(kind); if (text) e.textContent = text; if (look) e.className = look; return e };
const action = (text, look, f) => { const b = el('button', text, look); b.type = 'button'; b.onclick = async () => { b.disabled = true; $('#notice').textContent = ''; try { await f() } catch (x) { if (x === 'sesion') { signOut(); last = [$('#signin .error'), x]; draw() } else $('#notice').textContent = message(x) } b.disabled = false }; return b };
const buyNow = async price => { const r = await send('checkout', { price: price, lang: L }); location.href = r.url };
const change = async (path, what) => { plan = await send(path, what); draw() };
const drawPlan = () => {
  const s = $('#plan'); s.replaceChildren(); s.hidden = !plan;
  if (!plan) return;
  const day = ms => new Date(ms).toLocaleDateString(L, { dateStyle: 'long' }), days = Math.max(1, Math.ceil((plan.until - Date.now()) / 864e5)), free = plan.level === 'free' || plan.level === 'trial';
  if (plan.on) {
    s.append(el('h2', { free: t('Your plan: Fosfo', 'Tu plan: Fosfo'), trial: t('Your plan: Plus, free trial', 'Tu plan: Plus, de prueba'), plus: t('Your plan: Plus', 'Tu plan: Plus'), family: t('Your plan: Family', 'Tu plan: Familia'), member: plan.of === 'plus' ? t('Your plan: Plus', 'Tu plan: Plus') : t('Your plan: Family', 'Tu plan: Familia') }[plan.level]));
    s.append(el('p', {
      free: t('Free. One profile and 2 devices in sync.', 'Gratis. Un perfil y 2 aparatos al día.'),
      trial: t(`${days} ${days === 1 ? 'day' : 'days'} left. Then it goes on as the free plan, and nothing is charged or deleted.`, `${days === 1 ? 'Queda 1 día' : `Quedan ${days} días`}. Después sigue con el plan gratis, sin cobrar ni borrar nada.`),
      member: t(`Included in the plan of ${plan.host}.`, `Incluido en el plan de ${plan.host}.`),
    }[plan.level] || (plan.forever ? t('Yours for life. Nothing to pay.', 'Tuyo para siempre. No hay nada que pagar.') : plan.cancels ? t(`Cancelled. You can use it until ${day(plan.until)}.`, `Cancelado. Puedes usarlo hasta el ${day(plan.until)}.`) : t(`It renews on ${day(plan.until)}.`, `Se renueva el ${day(plan.until)}.`)), 'soft'));
    for (const i of plan.invites) { const p = el('div', '', 'invite'); p.append(el('p', t(`${i.from} invited you to their plan. It is free for you. The people on it will see your email address, but not your library.`, `${i.from} te invita a su plan. Para ti es gratis. Las personas del plan verán tu correo, pero no tu biblioteca.`)), action(t('Accept', 'Aceptar'), 'btn', () => change('family', { accept: i.id }))); s.append(p) }
    const b = el('div', '', 'buttons');
    if (free) {
      const e = x => new Intl.NumberFormat(L, { style: 'currency', currency: 'EUR', minimumFractionDigits: x % 1 ? 2 : 0 }).format(x);
      const year = t('a year', 'al año'), month = t('a month', 'al mes'), family = t('Family', 'Familia');
      for (const [k, n, x, what] of [['plus_year', 'Plus', CONFIG.plus.year, year], ['plus_month', 'Plus', CONFIG.plus.month, month], ['family_year', family, CONFIG.family.year, year], ['family_month', family, CONFIG.family.month, month]]) b.append(action(`${n}, ${e(x)} ${what}`, k === 'plus_year' ? 'btn' : 'ghost', () => buyNow(k)));
    }
    if (plan.paid) b.append(action(t('Manage or cancel', 'Gestionar o cancelar'), 'ghost', async () => { location.href = (await send('portal', {})).url }));
    if (plan.level === 'member') b.append(action(t('Leave this plan', 'Salir de este plan'), 'ghost', () => change('family', { leave: true })));
    if (b.children.length) s.append(b);
    if (free && !CONFIG.released) s.append(el('p', t('The app is not open for download yet. Buy only if you already have it.', 'La aplicación aún no se puede descargar. Compra solo si ya la tienes.')));
    if (free) s.append(el('p', t('Prices include VAT. Plans renew until you cancel. Plus is for 2 people and Family for up to 5, each with their own account.', 'Precios con IVA incluido. Los planes se renuevan hasta que canceles. Plus es para 2 personas y Familia para hasta 5, cada una con su cuenta.'), 'soft'), Object.assign(el('a', t('Terms of sale', 'Condiciones de venta'), 'link'), { href: 'terms.html' }));
    if (plan.level === 'family' || plan.level === 'plus') {
      s.append(el('h3', t(`People on your plan: ${plan.people.length + 1} of ${plan.seats}`, `Personas en tu plan: ${plan.people.length + 1} de ${plan.seats}`)), el('p', t('Each one signs in with their own account and appears when the app opens on your devices.', 'Cada una entra con su cuenta y aparece al abrir la aplicación en tus aparatos.'), 'soft'));
      const ul = el('ul', '', 'list');
      for (const p of plan.people) { const li = el('li'), d = el('span', p.email); d.append(el('small', p.joined ? t('Joined', 'Ya está') : t('Invitation sent', 'Invitación enviada'))); li.append(d, action(t('Remove', 'Quitar'), 'link', () => change('family', { remove: p.email }))); ul.append(li) }
      s.append(ul);
      if (plan.people.length + 1 < plan.seats) {
        const f = el('form', '', 'inline'), i = el('input'); i.type = 'email'; i.required = true; i.placeholder = t('Email', 'Correo'); i.setAttribute('aria-label', t('Email of the person to invite', 'Correo de la persona a la que invitar'));
        const x = action(t('Invite', 'Invitar'), 'btn', () => i.reportValidity() ? change('family', { invite: i.value }) : null); f.onsubmit = e => { e.preventDefault(); x.click() }; f.append(i, x); s.append(f);
      }
    }
  }
  if (plan.devices.length) {
    s.append(el('h3', t('Your devices', 'Tus aparatos')));
    if (plan.devices.some(d => !d.syncs)) s.append(el('p', t(`Your plan keeps ${plan.limit} devices in sync, the ones that signed in first. Remove one to make room for another.`, `Tu plan mantiene al día ${plan.limit} aparatos, los que entraron antes. Quita uno para dejar sitio a otro.`), 'soft'));
    const ul = el('ul', '', 'list');
    for (const d of plan.devices) { const li = el('li'), n = el('span', d.name || t('Device', 'Aparato')); n.append(el('small', (d.syncs ? t('In sync', 'Al día') : t('Not syncing', 'Sin sincronizar')) + ' · ' + t('last used ', 'visto el ') + day(d.used))); li.append(n, action(t('Remove', 'Quitar'), 'link', () => change('device', { device: d.id }))); ul.append(li) }
    s.append(ul);
  }
};

// ---- What is stored ----
const load = async () => {
  const all = new Map();
  let cursor = 0, more = true;
  while (more) {
    const r = await send('sync', { cursor, changes: [] });
    for (const c of r.changes) if (['profile', 'library', 'list', 'list_item', 'progress'].includes(c.kind)) {
      let body = null; try { body = JSON.parse(c.body || 'null') } catch { }
      if (c.deleted || !body) all.delete(c.kind + ' ' + c.key); else all.set(c.kind + ' ' + c.key, { table: c.kind, id: c.key, ...body });
    }
    more = r.more && r.cursor > cursor; cursor = r.cursor;
  }
  items = [...all.values()];
};
const of = (kind, uid) => items.filter(d => d.table === kind && d.id.startsWith(uid + '/'));
const episode = id => { const p = id.slice(id.indexOf('/') + 1).split(':'); const [a, b] = p.slice(-2); return p.length > 2 && /^\d+$/.test(a) && /^\d+$/.test(b) ? t('S', 'T') + a + ' E' + b : '' };
const card = (d, extra = '', part = 0) => {
  const li = document.createElement('li'), poster = document.createElement('div'), b = document.createElement('b');
  poster.className = 'poster'; poster.textContent = d.name; b.textContent = d.name; poster.setAttribute('aria-hidden', 'true');
  if (/^https:\/\//.test(d.poster || '')) { const i = new Image(); i.alt = ''; i.loading = 'lazy'; i.onerror = () => i.remove(); i.src = d.poster; poster.append(i) }
  if (part) { const x = document.createElement('i'); x.style.width = Math.min(100, part * 100) + '%'; poster.append(x) }
  li.append(poster, b);
  if (extra) { const s = document.createElement('small'); s.textContent = extra; li.append(s) }
  return li;
};
const row = (title, cards) => {
  const h = document.createElement('h2'), ul = document.createElement('ul'), n = document.createElement('small');
  h.textContent = title + ' '; n.textContent = cards.length; h.append(n); ul.className = 'titles'; ul.append(...cards);
  $('#rows').append(h, ul);
};
const paragraph = x => { const p = document.createElement('p'); p.className = 'soft'; p.style.marginTop = '30px'; p.textContent = x; $('#rows').append(p) };
const draw = () => {
  if (last) last[0].textContent = message(last[1]);
  if (!session || $('#account').hidden) return;
  $('#who').textContent = session.email;
  drawPlan();
  const profiles = items.filter(d => d.table === 'profile').sort((a, b) => (b.id === 'main') - (a.id === 'main') || a.name.localeCompare(b.name));
  if (!profiles.some(p => p.id === profile)) profile = profiles[0]?.id || '';
  $('#profiles').replaceChildren(...profiles.map(p => { const b = document.createElement('button'); b.type = 'button'; b.textContent = p.name; b.setAttribute('aria-pressed', p.id === profile); b.onclick = () => { profile = p.id; draw() }; return b }));
  $('#rows').replaceChildren();
  const p = profiles.find(x => x.id === profile);
  if (!p) return paragraph(t('There is nothing here yet. Sign in to the app with this account and your library will appear.', 'Aún no hay nada. Entra en la aplicación con esta cuenta y aparecerá tu biblioteca.'));
  // A profile's PIN counts here too.
  if (p.pin) return paragraph(t('This profile has a PIN. You can only open it in the app.', 'Este perfil tiene PIN. Solo se puede abrir en la aplicación.'));
  const seen = new Map();
  for (const d of of('progress', p.id).sort((a, b) => (b.updated || 0) - (a.updated || 0))) if (!seen.has(d.meta)) seen.set(d.meta, d);
  const halfway = [...seen.values()].filter(d => !d.watched && d.position > 0 && d.duration > 0), watched = [...seen.values()].filter(d => d.watched);
  const newest = l => l.sort((a, b) => (b.added || 0) - (a.added || 0));
  if (halfway.length) row(t('Continue watching', 'Seguir viendo'), halfway.slice(0, 24).map(d => card(d, episode(d.id), d.position / d.duration)));
  const library = newest(of('library', p.id));
  if (library.length) row(t('Library', 'Biblioteca'), library.map(d => card(d)));
  for (const l of items.filter(d => d.table === 'list' && d.profile === p.id)) { const x = newest(of('list_item', l.id)); if (x.length) row(l.name, x.map(d => card(d))) }
  if (watched.length) row(t('Recently watched', 'Visto hace poco'), watched.slice(0, 24).map(d => card(d, episode(d.id))));
  if (!$('#rows').children.length) paragraph(t('This profile has nothing saved yet.', 'Este perfil aún no tiene nada guardado.'));
};
const open = async () => {
  try {
    const [, p] = await Promise.all([load(), send('plan', {})]);
    plan = p; show('account'); draw();
    if (purchase) { const k = purchase; purchase = ''; history.replaceState(null, '', '#plans'); if (plan.on && !['plus', 'family'].includes(plan.level)) await buyNow(k).catch(x => { $('#notice').textContent = message(x) }) }
    else if (location.hash === '#paid') await paid();
    else if (location.hash === '#plans') $('#plan').scrollIntoView();
  }
  catch (e) { if (e === 'sesion') keep(null); show('signin'); last = [$('#signin .error'), e]; draw() }
};
// Stripe takes a few seconds to notify the server.
const paid = async () => {
  history.replaceState(null, '', location.pathname);
  for (let i = 0; i < 15 && !['plus', 'family'].includes(plan.level); i++) { $('#notice').textContent = t('Payment received. Turning your plan on…', 'Pago recibido. Activando tu plan…'); await new Promise(r => setTimeout(r, 2000)); plan = await send('plan', {}) }
  draw();
  $('#notice').textContent = ['plus', 'family'].includes(plan.level) ? t('Thank you! Your plan is on.', '¡Gracias! Tu plan ya está activo.') : t('Your payment is taking longer than usual. Reload this page in a few minutes, or write to hello@fosfo.tv.', 'Tu pago tarda más de lo normal. Recarga esta página en unos minutos o escribe a hello@fosfo.tv.');
};
const signOut = () => { keep(null); plan = null; $('#notice').textContent = ''; items = []; profile = ''; $('#rows').replaceChildren(); $('#profiles').replaceChildren(); $('#account details').open = false; show('signin') };
const enter = async (r, who) => { keep({ token: r.token, email: who }); auth = ''; await open() };

const actions = {
  signin: async f => { const e = clean(f.email.value); await enter(await send('login', { email: e, auth: await deriveKey(e, f.password.value), device: 'Web' }), e) },
  signup: async f => { email = clean(f.email.value); auth = await deriveKey(email, f.password.value); await send('register', { email: email, auth, lang: L }); reason = 'signup'; show('code') },
  forgot: async f => { email = clean(f.email.value); await send('forgot', { email: email, lang: L }); reason = 'forgot'; show('code') },
  code: async f => {
    const code = f.code.value.trim();
    await enter(reason === 'signup' ? await send('confirm', { email: email, code, device: 'Web' }) : await send('reset', { email: email, code, auth: await deriveKey(email, f.password.value), device: 'Web' }), email);
  },
  delete: async f => { await send('account', { auth: await deriveKey(session.email, f.password.value) }, 'DELETE'); signOut() },
};
for (const f of $$('form')) f.onsubmit = async e => {
  e.preventDefault();
  const b = f.querySelector('button'), m = f.querySelector('.error');
  b.disabled = true; m.textContent = ''; last = null;
  try { await actions[f.dataset.f](f.elements); f.reset() }
  catch (x) { if (typeof x !== 'string') { console.error(x); x = 'server' } if (x === 'sesion') { signOut(); last = [$('#signin .error'), x] } else last = [m, x]; draw() }
  b.disabled = false;
};
document.addEventListener('click', e => { const i = e.target.dataset?.go; if (i) show(i) });
$('#signout').onclick = async () => { await send('logout', {}).catch(() => { }); signOut() };
$('#everywhere').onclick = async () => { try { await send('logout', { all: true }); signOut() } catch (x) { last = [$('#account .error'), x]; draw() } };

onChange.push(draw);
if (session) open(); else show(CONFIG.signup && location.hash === '#new' ? 'signup' : 'signin');
setLang(L);
}
