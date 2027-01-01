{
const $ = s => document.querySelector(s), $$ = s => document.querySelectorAll(s);
const still = matchMedia('(prefers-reduced-motion:reduce)').matches;
const NAMES = [['North Light', 'Faro Norte'], ['Low Orbit', 'Órbita baja'], ['Chairlift 14', 'Telesilla 14'], ['Winter Swim', 'Invierno a nado']];
const PLOTS = [
  ['A lighthouse keeper finds out her lamp has spent years guiding a ship that does not exist.', 'Una farera descubre que la luz lleva años guiando a un barco que no existe.'],
  ['A mechanic is left alone on the station the day Earth stops answering.', 'Una mecánica se queda sola en la estación el día que deja de contestar la Tierra.'],
  ['Two strangers, one chair stuck twenty metres up and the whole night ahead.', 'Dos desconocidos, una silla parada a veinte metros y toda la noche por delante.'],
  ['At sixty, Vera decides to cross the frozen lake where she learned to swim.', 'A los sesenta, Vera decide cruzar el lago helado donde aprendió a nadar.'],
];
const name = i => t(...NAMES[i]);

// Living room
$('#scene').innerHTML = ROOM;
const frame = () => { const m = innerWidth <= 820; $('#scene').setAttribute('viewBox', m ? '500 60 1100 840' : '0 0 1600 900'); $('#scene').setAttribute('preserveAspectRatio', m ? 'xMidYMax slice' : 'xMaxYMax slice') };
frame(); addEventListener('resize', frame);
let n = 0, night = true;
const tv = () => $('#tv').innerHTML = art(n, 704, 210, 612, 344);
const light = () => { $('#room').classList.toggle('night', night); $('#light').textContent = night ? t('Turn the light on', 'Encender la luz') : t('Turn the light off', 'Apagar la luz') };
$('#lamp').removeAttribute('role');
$('#light').onclick = $('#lamp').onclick = () => { night = !night; light() };
tv();
if (!still) setInterval(() => { if (!document.hidden && scrollY < innerHeight) { n = (n + 1) % 4; tv() } }, 9000);

// One night
const fig = (f, x = '') => `<div class="fig">${FILMS[f].draw()}${x}</div>`;
const evening = () => {
  const typed = t('Winter Sw', 'Invierno a na');
  const versions = [['4K', t('English', 'Castellano'), t('Home server', 'Servidor de casa')], ['1080p', t('English', 'Castellano'), t('This computer', 'Este ordenador')], ['1080p', t('Language not stated', 'Español sin aclarar'), t('External drive', 'Disco externo')], ['4K', t('French', 'Inglés'), t('Home server', 'Servidor de casa')]];
  $('#evening').innerHTML = [
    ['21:40', t('Your phone is the remote', 'El móvil hace de mando'), t('Type the title from the sofa and the TV searches for it. No more going letter by letter with the arrows.', 'Escribe el título desde el sofá y se busca en la tele. Nada de ir letra por letra con las flechas.'),
      `<div class="fig"><svg viewBox="0 0 640 344" aria-hidden="true"><path fill="#17553a" d="M0 0h640v344H0z"/><path fill="#0f3d29" d="M0 262h640v82H0z"/><rect x="250" y="36" width="350" height="206" rx="8" fill="#03100a"/>${art(3, 260, 46, 330, 186)}<rect x="284" y="66" width="190" height="34" rx="17" fill="#04110bd9"/><text x="304" y="89" fill="#e8f6ec" font-size="18">${typed}|</text><path fill="#03100a" d="M380 242h90v20h-90z"/><rect x="58" y="76" width="146" height="288" rx="20" fill="#03100a" stroke="#5fae83" stroke-width="4"/><circle cx="131" cy="164" r="50" fill="#1d6a47"/><circle cx="131" cy="164" r="18" fill="#93f5b5"/><rect x="78" y="236" width="106" height="30" rx="15" fill="#eafff1"/><text x="90" y="257" font-size="15" fill="#052013">${typed}</text><g fill="#93f5b5">${Array.from({ length: 15 }, (_, k) => `<rect x="${78 + k % 5 * 22}" y="${278 + (k / 5 | 0) * 20}" width="18" height="15" rx="4"/>`).join('')}</g></svg></div>`],
    ['21:42', t('The right version comes first', 'Sale la versión buena'), t('Fosfo works out the language and quality of each version and puts the one that suits you on top. If the language is not clear, it says so.', 'Fosfo reconoce el idioma y la calidad de cada versión y pone arriba la que mejor te va. El castellano y el latino nunca se mezclan.'),
      `<div class="fig"><ul class="src">${versions.map(([q, l, d]) => `<li><b>${q}</b><span>${l}</span>${d}</li>`).join('')}</ul></div>`],
    ['22:15', t('Two subtitles at once', 'Dos subtítulos a la vez'), t('One in your language and one in the language you are learning. If they are late, Fosfo lines them up with the sound.', 'Uno en tu idioma y otro en el que estás aprendiendo. Si van tarde, Fosfo los ajusta al audio.'),
      fig(3, `<div class="sub"><i>${t(FILMS[3].es, FILMS[3].en)}</i>${t(FILMS[3].en, FILMS[3].es)}</div>`)],
    ['23:05', t('Carry on in bed', 'Sigues en la cama'), t('Move the film to your phone at the same second and leave the TV free.', 'Pasa la película al móvil por el mismo segundo y deja la tele libre.'),
      `<div class="fig"><svg viewBox="0 0 640 344" aria-hidden="true"><path fill="#0a2b1c" d="M0 0h640v344H0z"/><circle cx="330" cy="150" r="250" fill="#1d6a47" opacity=".5"/><path fill="#e3f9ea" d="M20 180q120-60 210 10v110H20z"/><path fill="#a9d6ba" d="M150 172q50 0 80 18v110h-60z"/><path fill="#17553a" d="M0 262q180-46 330-10t310-16v108H0z"/><path fill="#0f3d29" d="M0 306q220-40 640-20v58H0z"/><rect x="226" y="54" width="330" height="164" rx="20" fill="#020906" stroke="#5fae83" stroke-width="4"/>${art(3, 240, 66, 302, 140)}<rect x="262" y="186" width="258" height="5" rx="2" fill="#ffffff55"/><rect x="262" y="186" width="150" height="5" rx="2" fill="#93f5b5"/><path fill="#c98f6d" d="M526 246q-8-66 16-92 24-8 28 14v90z"/></svg></div>`],
  ].map(([h, a, p, f]) => `<div class="h"><time>${h}</time><div><h3>${a}</h3><p>${p}</p></div>${f}</div>`).join('');
};

// Devices and prices
const D = '<svg viewBox="0 0 100 74" fill="none" stroke="#052013" stroke-width="5" stroke-linejoin="round" stroke-linecap="round" aria-hidden="true">';
const devices = () => $('#device-list').innerHTML = [
  ['Android TV', t('Or type <b>fosfo.tv/tv</b> in the TV browser', 'O escribe <b>fosfo.tv/tv</b> en el navegador de la tele'), [['Fosfo-tv-armeabi-v7a.apk', t('Download', 'Descargar')]], '<path fill="#052013" d="M6 6h88v50H6z"/><path d="M34 69h32"/><path stroke="#93f5b5" d="M20 42 38 24"/>'],
  ['Fire TV', t('For the Fire TV Stick and TVs. Type <b>fosfo.tv/tv</b> in the Downloader app', 'Para el Fire TV Stick y las teles. Escribe <b>fosfo.tv/tv</b> en la app Downloader'), [['Fosfo-tv-armeabi-v7a.apk', t('Download', 'Descargar')]], '<path fill="#052013" d="M6 22h60v28H6z"/><path d="M66 28h24v16H66"/>'],
  ['Android', t('Android 8 or later, with downloads', 'Android 8 o posterior, con descargas'), [['Fosfo-android-arm64-v8a.apk', t('Download', 'Descargar')]], '<path fill="#052013" d="M28 4h40v66H28z"/><path stroke="#93f5b5" d="M42 60h12"/>'],
  ['Windows', t('One installer with everything inside', 'Un instalador con todo dentro'), [['Fosfo-windows-x64.exe', t('Download', 'Descargar')]], '<path fill="#052013" d="M16 8h68v44H16z"/><path d="M4 66h92"/>'],
  [t('Linux and Mac', 'Linux y Mac'), t('<b>We need testers.</b> They work on virtual machines, but nobody has tried them on a real computer', '<b>Buscamos testers.</b> Funcionan en máquinas virtuales, pero nadie las ha probado en un ordenador real'), [['Fosfo-linux-amd64.deb', 'Linux'], ['Fosfo-macos-arm64.zip', 'Mac'], [CONFIG.testers, t('Tell us how it went', 'Cuéntanos qué tal')]], '<path fill="#052013" d="M8 8h84v58H8z"/><path stroke="#93f5b5" d="m24 26 12 11-12 11M46 50h22"/>'],
].map(([a, b, files, s]) => `<div>${D}${s}</svg><h3>${a}</h3><p>${b}</p><p class="get">${files.map(([f, n]) => `<a href="${f.startsWith('https:') ? f : CONFIG.files + f}" aria-label="${n} · ${a}">${n}</a>`).join('')}</p></div>`).join('');
const euros = x => new Intl.NumberFormat(L, { style: 'currency', currency: 'EUR', minimumFractionDigits: x % 1 ? 2 : 0 }).format(x);
const plans = () => {
  const yes = `<svg viewBox="0 0 24 24" role="img" aria-label="${t('Yes', 'Sí')}"><path fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round" d="m5 13 4.5 4.5L19 7"/></svg>`, no = `<span class="no">${t('No', 'No')}</span>`, all = t('No limit', 'Sin límite');
  const col = [['Fosfo', null], ['Plus', CONFIG.plus, 'plus'], [t('Family', 'Familia'), CONFIG.family, 'family']];
  const saving = p => Math.round((1 - p.year / p.month / 12) * 100);
  const rows = [
    [t('Full player, with no ads', 'Reproductor completo, sin anuncios'), yes, yes, yes],
    [t('Add-ons, M3U lists and TV guide', 'Addons, listas M3U y guía de TV'), all, all, all],
    [t('Downloads and subtitles', 'Descargas y subtítulos'), yes, yes, yes],
    [t('Profiles', 'Perfiles'), 1, 2, 5],
    [t('Remote, and moving a film to another device at home', 'Mando y pasar la película a otro aparato en casa'), yes, yes, yes],
    [t('Devices in sync', 'Aparatos sincronizados'), '2', all, all],
    [t('Watching together from afar', 'Ver a la vez con otra persona, a distancia'), no, yes, yes],
    [t('People you can share it with, each in one of those profiles', 'Personas con las que compartirlo, cada una en uno de esos perfiles'), no, '1', '4'],
  ];
  const price = p => p ? `<b>${euros(p.month)}<small>${t('a month', 'al mes')}</small></b><span>${t(`or ${euros(p.year)} a year, ${saving(p)}% less`, `o ${euros(p.year)} al año, un ${saving(p)} % menos`)}</span>` : `<b>${euros(0)}<small>${t('for good', 'para siempre')}</small></b><span>${t('with a free account', 'con una cuenta gratis')}</span>`;
  const button = (n, p, k) => !p ? `<a class="btn" href="#devices">${t('Get Fosfo', 'Descargar')}</a>` : CONFIG.payments ? `<a class="btn" href="account.html#buy-${k}_year">${t('Yearly', 'Anual')}</a><a class="monthly" href="account.html#buy-${k}_month">${t('Monthly', 'Mensual')}</a>` : `<span class="soon">${t('In preparation', 'En preparación')}</span>`;
  $('#plans').innerHTML = `<table><thead><tr><td></td>${col.map(([n, p]) => `<th scope="col"><h3>${n}</h3>${price(p)}</th>`).join('')}</tr></thead><tbody>${rows.map(([f, ...v]) => `<tr><th scope="row">${f}</th>${v.map((x, i) => `<td data-plan="${col[i][0]}">${x}</td>`).join('')}</tr>`).join('')}</tbody><tfoot><tr><td></td>${col.map(([n, p, k]) => `<td>${button(n, p, k)}</td>`).join('')}</tr></tfoot></table>`
    + `<p class="soft">${CONFIG.payments ? t('Every new account starts with 14 days of Plus, with no card.', 'Cada cuenta nueva empieza con 14 días de Plus, sin tarjeta.') : t('When plans open, every account will get 14 days of Plus, with no card.', 'Cuando abran los planes, cada cuenta tendrá 14 días de Plus, sin tarjeta.')} ${t('After that it stays on Fosfo, and nothing is deleted. Prices include VAT. You can cancel at any time, and people you invite to watch together do not pay.', 'Después se queda en Fosfo y no se borra nada. Los precios llevan el IVA incluido. Puedes cancelar cuando quieras, y quien invites a ver algo a la vez no paga.')}${CONFIG.payments ? '' : ' ' + t('Plus and Family cannot be bought yet, and prices may change.', 'Plus y Familia aún no se pueden comprar, y los precios pueden cambiar.')}${CONFIG.payments && !CONFIG.released ? ` <b>${t('The app is not open for download yet.', 'La aplicación aún no se puede descargar.')}</b>` : ''} <a class="coffee" href="terms.html">${t('Terms of sale', 'Condiciones de venta')}</a></p>`
    + (CONFIG.donate ? `<p><a class="coffee" href="${CONFIG.donate}">${t('Buy me a coffee', 'Invítame a un café')}</a></p>` : '');
};

// Mock-up
const VB = ['880 60 580 840', '880 60 580 840', '900 60 580 840', '890 60 580 840'];
const ROWS = [[['Continue watching', 'Seguir viendo'], [3, 0]], [['For you', 'Para ti'], [0, 1, 2, 3]], [['Back this week', 'De vuelta esta semana'], [2, 1, 3]]];
const VERSIONS = [['4K', ['English', 'Castellano'], ['Home server', 'Servidor de casa'], 'HDR'], ['1080p', ['English', 'Castellano'], ['This device', 'Este aparato'], ''], ['1080p', ['Language not stated', 'Español sin aclarar'], ['External drive', 'Disco externo'], ''], ['4K', ['French', 'Inglés'], ['Home server', 'Servidor de casa'], '']];
const MENU = [['Home', 'Inicio'], ['Explore', 'Explorar'], ['Search', 'Buscar'], ['Library', 'Biblioteca']];
const GROUPS = { 1: [[['All', 'Todo'], [0, 1, 2, 3]], [['Drama', 'Drama'], [3, 0]], [['Science fiction', 'Ciencia ficción'], [1]], [['Mystery', 'Misterio'], [0, 2]]], 3: [[['Saved', 'Guardadas']], [['Half-watched', 'A medias'], [3, 0]]] };
const LETTERS = [...'abcdefghijklmnopqrstuvwxyz', ' ', '<'];
const ICONS = ['M12 3 2 11.5h3V20h5.5v-6h3v6H19v-8.5h3z', 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zm4 5-2 6-6 2 2-6z', 'M10 4a6 6 0 1 0 3.7 10.7L19 20l1-1-5.3-5.3A6 6 0 0 0 10 4zm0 2a4 4 0 1 1 0 8 4 4 0 0 1 0-8z', 'M6 4h12v16l-6-4-6 4z'];
// tab: menu section. zone: which part has the focus (menu, groups, letters or list).
let v = 'tab', tab = 0, zone = 'list', m = 0, g = 0, k = 0, q = '', opened = 0, r = 1, c = 0, b = 0, s = 0, pos = .31, playing = true;
const saved = new Set([1]);
const plain = x => x.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase();
const list = () => tab === 0 ? ROWS[r][1] : tab === 2 ? [0, 1, 2, 3].filter(i => NAMES[i].some(x => plain(x).includes(q.trim()))) : GROUPS[tab][g][1] ?? [...saved];
const film = () => v === 'tab' ? list()[c] ?? 3 : opened, onPhone = () => $('#demo').classList.contains('phone');
const hms = x => `${x / 3600 | 0}:${String((x / 60 | 0) % 60).padStart(2, '0')}:${String(x % 60 | 0).padStart(2, '0')}`;
const draw = () => {
  if (v === 'tab') { c = Math.max(0, Math.min(c, list().length - 1)); if (zone === 'list' && !list().length) zone = tab === 2 ? 'letters' : 'groups' }
  const f = FILMS[film()], backdrop = `<div class="fo">${f.draw()}</div>`;
  const menu = `<div class="mn"><span class="logo"><svg aria-hidden="true"><use href="#mark"/></svg>fosfo</span>${MENU.map((x, i) => `<button class="${i === tab ? 'a' : ''}${zone === 'menu' && i === m && v === 'tab' ? ' f' : ''}" type="button" tabindex="-1" data-t="${i}">${t(...x)}</button>`).join('')}</div>`;
  const tabs = `<div class="tb">${ICONS.map((d, i) => `<button type="button" tabindex="-1" data-t="${i}" aria-label="${t(...MENU[i])}" class="${i === tab ? 'a' : ''}${zone === 'menu' && i === m && v === 'tab' ? ' f' : ''}">${i === tab ? t(...MENU[i]) : `<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path fill-rule="evenodd" d="${d}"/></svg>`}</button>`).join('')}</div>`;
  const poster = (x, i) => `<button type="button" tabindex="-1" class="po${i === c && zone === 'list' ? ' f' : ''}" data-c="${i}">${FILMS[x].draw().replace('0 0 1600 900', VB[x])}<span>${name(x)}</span></button>`;
  const groups = () => `<div class="gu">${GROUPS[tab].map(([n], i) => `<button type="button" tabindex="-1" class="${i === g ? 'a' : ''}${zone === 'groups' && i === g ? ' f' : ''}" data-g="${i}">${t(...n)}</button>`).join('')}</div>`;
  const letters = () => `<div class="te"><p class="q">${q || `<i>${t('Type a title', 'Escribe un título')}</i>`}</p><div>${LETTERS.map((x, i) => `<button type="button" tabindex="-1" class="${zone === 'letters' && i === k ? 'f' : ''}" data-l="${i}"${x === ' ' ? ` aria-label="${t('Space', 'Espacio')}"` : x === '<' ? ` aria-label="${t('Delete', 'Borrar')}"` : ''}>${x === ' ' ? '␣' : x === '<' ? '⌫' : x}</button>`).join('')}</div></div>`;
  const nothing = () => `<p class="na">${tab === 2 ? t('Nothing with that title.', 'No hay nada con ese título.') : t('Nothing saved yet. Open a film and press Save.', 'Aún no hay nada. Abre una película y pulsa Guardar.')}</p>`;
  const screens = {
    tab: () => tab ? `<div class="os2">${backdrop}${menu}<div class="ex${tab === 2 ? ' bu' : ''}"><h4>${t(...MENU[tab])}</h4>${tab === 2 ? letters() : groups()}<div class="gd">${list().map(poster).join('') || nothing()}</div></div>${tabs}</div>` : `<div>${backdrop}${menu}<div class="tx"><h4>${name(film())}</h4><p>${t(...PLOTS[film()])}</p></div><div class="fi"><b>${t(...ROWS[r][0])}</b><div>${ROWS[r][1].map(poster).join('')}</div></div>${tabs}</div>`,
    detail: () => `<div>${backdrop}${menu}<div class="tx detail" ${onPhone() ? '' : 'style="bottom:6em"'}><h4>${name(film())}</h4><p>2026, ${f.d / 3600 | 0} h ${(f.d / 60 | 0) % 60} min</p><p>${t(...PLOTS[film()])}</p><div class="bo">${[t('Play', 'Reproducir'), t('Choose version', 'Elegir versión'), saved.has(film()) ? t('Saved', 'Guardada') : t('Save', 'Guardar')].map((x, i) => `<button type="button" tabindex="-1" class="${i === b ? 'f' : ''}" data-b="${i}">${x}</button>`).join('')}</div></div>${tabs}</div>`,
    sources: () => `<div>${backdrop}${menu}<div class="fu"><h4>${name(film())}</h4>${VERSIONS.map(([q, l, d, x], i) => `<button type="button" tabindex="-1" class="${i === s ? 'f' : ''}" data-s="${i}"><b>${q}</b><span>${t(...l)}<small>${t(...d)}</small></span><em>${x}</em></button>`).join('')}</div></div>`,
    play: () => `<div class="re">${backdrop}<div class="co"><p><i>${t(f.es, f.en)}</i>${t(f.en, f.es)}</p><div class="li"><i style="width:${pos * 100}%"></i></div><div><span>${hms(pos * f.d)}</span><button type="button" tabindex="-1" data-p>${playing ? t('Pause', 'Pausar') : t('Resume', 'Seguir')}</button><span>${hms(f.d)}</span></div></div></div>`,
  };
  $('#screen').innerHTML = screens[v]();
};
const go = i => { v = 'tab'; tab = i; m = i; g = 0; c = 0; q = ''; k = 0; r = 1; zone = i === 2 ? 'letters' : i ? 'groups' : 'list' };
const open = () => { opened = list()[c]; v = 'detail'; b = 0 };
const type = x => { q = x === '<' ? q.slice(0, -1) : (q + x).trimStart().slice(0, 18); c = 0 };
const menuKey = x => {
  const dx = x === 'ArrowRight' ? 1 : x === 'ArrowLeft' ? -1 : 0, dy = x === 'ArrowDown' ? 1 : x === 'ArrowUp' ? -1 : 0, lim = (n, max) => Math.max(0, Math.min(max, n)), ok = x === 'Enter';
  const inside = tab === 0 ? 'list' : tab === 2 ? 'letters' : 'groups', toMenu = () => { zone = 'menu'; m = tab }, n = list().length;
  if (x === 'Backspace' && tab === 2 && q) return type('<');
  if (x === 'Escape' || x === 'Backspace') { if (tab) go(0); return }
  if (zone === 'menu') { m = lim(m + dx, 3); if (ok) go(m); else if (dy > 0) zone = inside }
  else if (zone === 'groups') { const before = g; g = lim(g + dx, GROUPS[tab].length - 1); if (g !== before) c = 0; if (dy < 0) toMenu(); else if ((dy > 0 || ok) && n) zone = 'list' }
  else if (zone === 'letters') {
    if (ok) type(LETTERS[k]);
    else if (dx > 0 && k % 7 === 6 || dy > 0 && k > 20) { if (n) { zone = 'list'; c = 0 } }
    else if (dy < 0 && k < 7) toMenu();
    else if (dx && (k + dx + 7) % 7 === k % 7 + dx || dy) k += dx + dy * 7;
  }
  else if (ok) { if (n) open() }
  else if (tab === 0) { if (dy < 0 && r === 0) return toMenu(); c = lim(c + dx, n - 1); r = lim(r + dy, 2); c = Math.min(c, list().length - 1) }
  else {
    const col = onPhone() ? tab === 2 ? 4 : 2 : tab === 2 ? 3 : 4;
    if (dy < 0 && c < col || dx < 0 && c === 0 && tab === 2) zone = inside;
    else if (dy > 0) { if (c + col < n) c += col }
    else c = lim(c + dx + dy * col, n - 1);
  }
};
const press = x => {
  if (v === 'tab') return menuKey(x);
  if (x === 'Escape' || x === 'Backspace') { v = v === 'play' || v === 'sources' ? 'detail' : 'tab'; return }
  const dx = x === 'ArrowRight' ? 1 : x === 'ArrowLeft' ? -1 : 0, dy = x === 'ArrowDown' ? 1 : x === 'ArrowUp' ? -1 : 0, lim = (n, max) => Math.max(0, Math.min(max, n)), ok = x === 'Enter';
  if (v === 'detail') { b = lim(b + dx, 2); if (ok && b === 0) { v = 'play'; playing = true } if (ok && b === 1) { v = 'sources'; s = 0 } if (ok && b === 2 && !saved.delete(film())) saved.add(film()) }
  else if (v === 'sources') { s = lim(s + dy, 3); if (ok) { v = 'play'; playing = true } }
  else { pos = lim(pos + dx * .02, .98); if (ok) playing = !playing }
};
const tap = k => { press(k); draw() };
$('#app').onkeydown = e => { if (/^(Arrow|Enter$|Escape$|Backspace$)/.test(e.key)) { e.preventDefault(); tap(e.key) } else if (v === 'tab' && tab === 2 && !e.ctrlKey && !e.metaKey && !e.altKey && /^[\p{L}\d ]$/u.test(e.key)) { e.preventDefault(); type(plain(e.key)); draw() } };
$('#pad').onclick = e => { const k = e.target.dataset.k; if (k) tap(k) };
$('#screen').onclick = e => {
  const x = e.target.closest('button'); if (!x) return; const d = x.dataset;
  if (d.t !== undefined) go(+d.t);
  else if (d.g !== undefined) { g = +d.g; c = 0; zone = 'groups' }
  else if (d.l !== undefined) { k = +d.l; zone = 'letters'; type(LETTERS[k]) }
  else if (d.c !== undefined) { const already = tab || +d.c === c && zone === 'list'; c = +d.c; zone = 'list'; if (already) open() }
  else if (d.b !== undefined) { b = +d.b; press('Enter') } else if (d.s !== undefined) { s = +d.s; press('Enter') }
  else if ('p' in d) playing = !playing;
  draw(); $('#app').focus({ preventScroll: true });
};
const setDevice = m => { $('#demo').classList.toggle('phone', m === 'phone'); $$('.mode button').forEach(y => y.setAttribute('aria-pressed', y.dataset.m === m)); draw() };
$$('.mode button').forEach(x => x.onclick = () => setDevice(x.dataset.m));
setInterval(() => { if (v === 'play' && playing && !document.hidden) { const d = FILMS[film()].d; pos = Math.min(.98, pos + 1 / d); const l = $('.li i'); if (l) { l.style.width = pos * 100 + '%'; $('.co div:last-child span').textContent = hms(pos * d) } } }, 1000);

onChange.push(light, evening, devices, plans, draw);
if (innerWidth < 600) setDevice('phone');
setLang(L);
}
