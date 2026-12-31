// The language, and the demonstration. Without this file the page still says everything.
const pick = document.getElementById('language');
const saved = { get: () => { try { return localStorage.getItem('language'); } catch { return null; } }, set: (v) => { try { localStorage.setItem('language', v); } catch {} } };
const home = new URL(document.documentElement.lang === 'en' ? './' : '../', location.href);
const page = (code) => new URL(code === 'en' ? './' : code + '/', home).href;
pick.addEventListener('change', () => { saved.set(pick.value); location.href = page(pick.value); });

// The first page is English; who reads something else goes there once.
if (document.documentElement.lang === 'en') {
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

const [stage, live, typed, keys] = ['stage', 'live', 'typed', 'keys'].map((id) => document.getElementById(id));
const bars = [...document.querySelectorAll('#pill i')];
const text = typed.textContent;
// Chinese, Japanese and Thai have no spaces between words.
const words = text.includes(' ') && !/^(th|lo|km|my)/.test(document.documentElement.lang) || !window.Intl?.Segmenter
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

let theirs = false;
const hold = () => { theirs = true; if (!stage.classList.contains('on')) begin(); };
keys.addEventListener('pointerdown', (e) => { keys.setPointerCapture(e.pointerId); hold(); });
for (const e of ['pointerup', 'pointercancel', 'blur']) keys.addEventListener(e, end);
keys.addEventListener('contextmenu', (e) => e.preventDefault());
// The real shortcut works on the page too, and so does Space on the button.
addEventListener('keydown', (e) => { if (e.code === 'Space' && (e.ctrlKey && e.shiftKey || e.target === keys)) { e.preventDefault(); if (!e.repeat) hold(); } });
addEventListener('keyup', (e) => { if (['Space', 'ControlLeft', 'ControlRight', 'ShiftLeft', 'ShiftRight'].includes(e.code)) end(); });
addEventListener('blur', end);

// By itself it plays twice, when it can be seen, and then rests with the text typed.
if (!calm) {
  let plays = 0;
  const play = () => { if (theirs || plays++ >= 2) return; begin(); const wait = () => { if (theirs) return; if (said < words.length) return after(200, wait); after(900, () => { end(); after(4200, play); }); }; after(400, wait); };
  new IntersectionObserver((seen, o) => { if (seen.some((s) => s.isIntersecting)) { o.disconnect(); setTimeout(play, 700); } }, { threshold: 0.5 }).observe(stage);
}
