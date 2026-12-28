// Copy buttons on every page, and the desk on the landing page.
document.querySelectorAll('.cmd button').forEach(b => b.onclick = async () => {
  try { await navigator.clipboard.writeText(b.previousElementSibling.textContent); b.textContent = 'Copied'; }
  catch { b.textContent = 'Press Ctrl+C'; getSelection().selectAllChildren(b.previousElementSibling); }
  setTimeout(() => b.textContent = 'Copy', 1800);
});

const $ = id => document.getElementById(id);
const room = document.querySelector('.room');
if (room) {
  const DAY = [90, 65, 93], NIGHT = [34, 22, 40], SCREENS = ['hp', 'p32', 'lap'];
  const each = [0, 1, 2].map(i => $('r' + i));
  const mean = a => a.reduce((s, x) => s + x) / a.length;
  const light = (name, value) => room.style.setProperty('--' + name, value);
  // The values the shared slider starts from, so the difference survives a trip to 0 or 100, as in the app.
  let base = DAY, mine = false;

  const paint = (input, value) => {
    input.value = value;
    input.style.setProperty('--p', value + '%');
    input.nextElementSibling.value = Math.round(value);
  };
  const show = shared => {
    base.forEach((x, i) => {
      const value = Math.max(0, Math.min(100, x + shared - mean(base)));
      paint(each[i], value);
      light(SCREENS[i], .06 + value * .0094);
    });
    paint($('all'), shared);
  };
  // Buttons fade the light; sliders move it at once.
  let timer;
  const slowly = change => {
    room.classList.add('slow');
    change();
    clearTimeout(timer);
    timer = setTimeout(() => room.classList.remove('slow'), 1200);
  };
  const time = night => slowly(() => {
    light('day', night ? 0 : 1);
    light('night', night ? 1 : 0);
    $('night').setAttribute('aria-pressed', night);
    $('day').setAttribute('aria-pressed', !night);
    base = night ? NIGHT : DAY;
    show(mean(base));
  });

  $('all').oninput = e => show(+e.target.value);
  // The knob pulses until any slider or button in the window is used.
  $('all').classList.add('ask');
  const answered = () => $('all').classList.remove('ask');
  ['pointerdown', 'keydown'].forEach(type => document.querySelector('.app .in').addEventListener(type, answered, { once: true }));
  each.forEach(r => r.oninput = () => { base = each.map(x => +x.value); show(mean(base)); });
  $('day').onclick = () => time(false);
  $('night').onclick = () => time(true);
  $('input').onclick = () => slowly(() => {
    mine = !mine;
    light('mine', mine ? 1 : 0);
    $('input').textContent = mine ? 'Switch to the other PC' : 'Switch to this PC';
    $('showing').textContent = mine ? 'Showing this PC' : 'Showing another PC';
  });

  const bar = document.querySelector('.bar');
  const head = () => bar.classList.toggle('on', scrollY > 40);
  addEventListener('scroll', head, { passive: true });
  head();

  // After a download starts, show where to click if Windows warns.
  document.querySelectorAll('a[href$=".exe"]').forEach(a =>
    a.addEventListener('click', () => setTimeout(() => $('install').scrollIntoView(), 300)));

  // Pressing the keys swaps which computer the big monitor shows. The pictures come in pairs: keys up, keys down.
  const pics = document.querySelectorAll('.pic img');
  const pic = n => pics.forEach((p, i) => p.classList.toggle('show', i === n));
  let computer = 0, wanted = 0;
  const press = () => {
    pic(computer * 2 + 1);
    computer = 1 - computer;
    setTimeout(() => pic(computer * 2 + 1), 160);
    setTimeout(() => pic(computer * 2), 420);
  };
  $('press').onclick = press;

  // Scrolling tells the story: the day passes, the keys go down, the signal runs along the cables.
  if (document.documentElement.classList.contains('move')) {
    const sunset = document.querySelector('.sunset'), desk = sunset.querySelector('.room'), clock = sunset.querySelector('.clock');
    const rows = sunset.querySelectorAll('.mini .r'), [dayTab, nightTab] = sunset.querySelectorAll('.mini .dn span');
    const keys = document.querySelector('.keys'), cables = document.querySelectorAll('.two figure');
    const part = x => Math.max(0, Math.min(1, x));
    const ease = (from, to, x) => { const t = part((x - from) / (to - from)); return t * t * (3 - 2 * t); };
    // How far a section taller than the window has been scrolled, 0 to 1
    const through = el => { const r = el.getBoundingClientRect(); return part(-r.top / (r.height - innerHeight)); };
    const glow = (name, value) => desk.style.setProperty('--' + name, value.toFixed(3));

    const tell = () => {
      const hour = 9 + 14 * part((through(sunset) - .05) / .85);
      const minutes = Math.round(hour * 12) * 5;
      clock.textContent = Math.floor(minutes / 60) + ':' + String(minutes % 60).padStart(2, '0');
      glow('day', .66 * (1 - ease(14, 18, hour)));
      glow('dusk', .72 * ease(14, 17, hour) * (1 - ease(17.8, 19.6, hour)));
      glow('night', ease(17.5, 20, hour));
      const set = ease(17.9, 18.7, hour);
      rows.forEach((row, i) => {
        const value = DAY[i] + (NIGHT[i] - DAY[i]) * set;
        row.children[1].style.setProperty('--p', value + '%');
        row.children[2].value = Math.round(value);
        glow(SCREENS[i], .06 + value * .0094);
      });
      dayTab.classList.toggle('now', set < .1);
      nightTab.classList.toggle('now', set >= .1);

      const now = through(keys) > .45 ? 1 : 0;
      if (now !== wanted) { wanted = now; if (computer !== now) press(); }

      cables.forEach(f => {
        const r = f.getBoundingClientRect();
        f.style.setProperty('--wait', 100 * (1 - part((innerHeight * .8 - r.top) / (innerHeight * .55))) + '%');
      });
    };
    let waiting;
    const soon = () => { if (!waiting) waiting = requestAnimationFrame(() => { waiting = 0; tell(); }); };
    addEventListener('scroll', soon, { passive: true });
    addEventListener('resize', soon);
    tell();

    const watch = new IntersectionObserver(seen => seen.forEach(w => { if (w.isIntersecting) w.target.classList.add('seen'); }), { threshold: .6 });
    document.querySelectorAll('.warn').forEach(w => watch.observe(w));
  }
}
