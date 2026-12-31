// The language, the film and the demonstration. Without this file the page still says everything.
const pick = document.getElementById('language');
const saved = { get: () => { try { return localStorage.getItem('language'); } catch { return null; } }, set: (v) => { try { localStorage.setItem('language', v); } catch {} } };
const home = new URL(document.documentElement.lang === 'en' ? './' : '../', location.href);
const page = (code) => new URL(code === 'en' ? './' : code + '/', home).href;
pick.addEventListener('change', () => { saved.set(pick.value); location.href = page(pick.value); });

// The first page is English; who reads something else goes there once.
if (document.documentElement.lang === 'en' && !document.referrer.startsWith(home.href)) {
  const all = [...pick.options].map((o) => o.value);
  const like = (l) => {
    const [first, ...rest] = l.split('-');
    if (first === 'zh') return /Hant|TW|HK|MO/.test(l) ? 'zh-Hant' : 'zh-Hans';
    if (first === 'nb') return 'no';
    if (first === 'ku' && rest.includes('Arab')) return 'ckb';
    return all.find((c) => c === `${first}-${rest[0]}`) || all.find((c) => c === first);
  };
  const want = saved.get() || (navigator.languages || []).map(like).find(Boolean);
  if (want && want !== 'en' && all.includes(want)) location.replace(page(want));
}
// Back from another language, the choice shows this page's again.
addEventListener('pageshow', () => { pick.value = document.documentElement.lang; });

// One large button on the film until it starts; then its own controls.
const film = document.querySelector('.film video');
const start = document.createElement('button');
start.className = 'play'; start.type = 'button'; start.setAttribute('aria-label', '▶ ' + film.getAttribute('aria-label'));
start.innerHTML = '<svg viewBox="0 0 24 24"><path d="M9 7.2v9.6c0 .8.9 1.3 1.6.8l7-4.8a1 1 0 0 0 0-1.6l-7-4.8c-.7-.5-1.6 0-1.6.8z"/></svg>';
start.addEventListener('click', () => { film.controls = true; film.focus(); film.play(); start.remove(); });
film.controls = false; film.after(start);

const [stage, live, typed, keys] = ['stage', 'live', 'typed', 'keys'].map((id) => document.getElementById(id));
const bars = [...document.querySelectorAll('#pill i')];
const text = typed.textContent;
// Chinese, Japanese and Thai have no spaces between words.
const words = text.includes(' ') && !/^(th|lo|km|my|ja|zh)/.test(document.documentElement.lang) || !window.Intl?.Segmenter
  ? text.match(/\S+\s*/g) : [...new Intl.Segmenter(document.documentElement.lang, { granularity: 'word' }).segment(text)].map((s) => s.segment);
const calm = matchMedia('(prefers-reduced-motion: reduce)').matches;
let said = 0, turn = 0, timers = [];
const after = (ms, f) => { const mine = turn; timers.push(setTimeout(() => mine === turn && f(), ms)); };

function begin() {
  turn++; timers.forEach(clearTimeout); timers = [];
  said = 0; live.replaceChildren(); typed.textContent = '';
  stage.classList.remove('ends'); stage.classList.add('on');
  after(350, say); hear();
}
function say() {
  if (said >= words.length) return;
  const s = document.createElement('span');
  s.textContent = words[said++]; s.className = 'unsure';
  live.append(s);
  // A word is pale until the next two have come.
  [...live.children].slice(0, -2).forEach((w) => { w.className = ''; });
  after(110 + Math.min(words[said - 1].length, 9) * 26, say);
}
function hear() {
  const speaks = said < words.length;
  bars.forEach((b, i) => { b.style.height = (speaks ? 4 + 20 * Math.random() * (1 - Math.abs(i - 4.5) / 6.5) : 3) + 'px'; });
  after(105, hear);
}
function end() {
  if (!stage.classList.contains('on')) return;
  turn++;
  stage.classList.remove('on'); stage.classList.add('ends');
  bars.forEach((b) => { b.style.height = '3px'; });
  after(260, () => { typed.textContent = words.slice(0, said).join('').trimEnd(); });
  after(520, () => stage.classList.remove('ends'));
}

// As in the program: hold and let go, or tap once to start and once to end.
let theirs = false, held = 0, running = false;
function press() {
  theirs = true;
  if (running) return finish();
  begin(); running = true; held = performance.now();
}
function release() {
  if (!held) return;
  const tapped = performance.now() - held < 300;
  held = 0;
  if (tapped) alone(); else finish();
}
function finish() { held = 0; running = false; end(); }
/** Ends by itself after the last word. */
function alone() { if (said < words.length) return after(200, alone); after(900, finish); }
keys.addEventListener('pointerdown', (e) => { if (e.button) return; keys.setPointerCapture(e.pointerId); press(); });
for (const e of ['pointerup', 'pointercancel']) keys.addEventListener(e, release);
// Enter, a screen reader or a voice command press it without a pointer.
keys.addEventListener('click', (e) => { if (!e.detail) { press(); if (running) { held = 0; alone(); } } });
keys.addEventListener('contextmenu', (e) => e.preventDefault());
// The real shortcut works on the page too, and so does Space on the button.
addEventListener('keydown', (e) => { if (e.code === 'Space' && (e.ctrlKey && e.shiftKey || e.target === keys)) { e.preventDefault(); if (!e.repeat) press(); } });
addEventListener('keyup', (e) => { if (e.code === 'Space' && e.target === keys) e.preventDefault(); if (/^(Space|Control|Shift)/.test(e.code)) release(); });
addEventListener('blur', () => { if (held) finish(); });

// By itself it plays twice, when it can be seen, and then rests with the text typed.
if (!calm) {
  let plays = 0;
  const play = () => { if (theirs || plays++ >= 2) return; begin(); const wait = () => { if (theirs) return; if (said < words.length) return after(200, wait); after(900, () => { end(); after(4200, play); }); }; after(400, wait); };
  new IntersectionObserver((seen, o) => { if (seen.some((s) => s.isIntersecting)) { o.disconnect(); setTimeout(play, 700); } }, { threshold: 0.5 }).observe(stage);
}
