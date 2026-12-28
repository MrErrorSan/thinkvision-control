// Copy buttons on every page, and the desk demo on the landing page.
document.querySelectorAll('.cmd button').forEach(b => b.onclick = async () => {
  try { await navigator.clipboard.writeText(b.previousElementSibling.textContent); b.textContent = 'Copied'; }
  catch { b.textContent = 'Press Ctrl+C'; getSelection().selectAllChildren(b.previousElementSibling); }
  setTimeout(() => b.textContent = 'Copy', 1800);
});

const $ = id => document.getElementById(id);
if ($('all')) {
  const DAY = [90, 65, 93], NIGHT = [34, 22, 40];
  const each = [0, 1, 2].map(i => $('r' + i));
  const mean = a => a.reduce((s, x) => s + x) / a.length;
  // The values the shared slider starts from, so the difference survives a trip to 0 or 100, as in the app.
  let base = DAY;

  const paint = (input, value) => {
    input.value = value;
    input.style.setProperty('--p', value + '%');
    input.nextElementSibling.value = Math.round(value);
  };
  const show = shared => {
    base.forEach((x, i) => {
      const value = Math.max(0, Math.min(100, x + shared - mean(base)));
      paint(each[i], value);
      $('s' + i).style.setProperty('--b', .28 + value * .0078);
    });
    paint($('all'), shared);
  };
  const time = night => {
    document.documentElement.dataset.time = night ? 'night' : 'day';
    $('night').setAttribute('aria-pressed', night);
    $('day').setAttribute('aria-pressed', !night);
    base = night ? NIGHT : DAY;
    show(mean(base));
  };

  $('all').oninput = e => show(+e.target.value);
  each.forEach(r => r.oninput = () => { base = each.map(x => +x.value); show(mean(base)); });
  $('day').onclick = () => time(false);
  $('night').onclick = () => time(true);
  $('input').onclick = () => {
    const screen = document.querySelector('#s1 use'), mine = screen.getAttribute('href') === '#pic';
    screen.setAttribute('href', mine ? '#other' : '#pic');
    $('input').textContent = mine ? 'Switch the 32 inch to this PC' : 'Give it back to the other PC';
  };
  time(document.documentElement.dataset.time === 'night');
}
