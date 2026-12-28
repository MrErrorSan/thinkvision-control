// Shared by the round 3 mocks. Fills in the room and the app window, and joins the two.
const DAY = [90, 65, 93], NIGHT = [34, 22, 40], NAMES = ['hp', 'p32', 'lap'];
const room = document.querySelector('.room'), view = room.dataset.view;
room.innerHTML = ['day', 'night', 'hp', 'p32', 'p32b', 'lap'].map(k => `<img class="${k}" src="img/${view}-${k}.webp" alt="">`).join('');
const light = (k, v) => room.style.setProperty('--' + k, v);
const mean = a => (a[0] + a[1] + a[2]) / 3, clamp = x => Math.max(0, Math.min(100, x));
let base = DAY, mine = false;

const app = document.querySelector('.app');
if (app) app.innerHTML = `<header>All displays<small>3 connected</small></header><div class="in"><h3>Brightness</h3><div class="card">
${[['All displays', 'Keeps the difference'], ['HP E243', 'HDMI'], ['ThinkVision P32p-20', 'DisplayPort'], ['Built-in display', 'This laptop']].map(([n, s], i) =>
  `<div class="r"><label for="b${i}">${n}<small>${s}</small></label><input id="b${i}" type="range" min="0" max="100" autocomplete="off"><output for="b${i}"></output></div>`).join('')}</div>
<h3>Day and Night</h3><div class="dn"><button id="day">Day</button><button id="night">Night</button></div>
<h3>Input</h3><div class="card in2"><span>ThinkVision P32p-20<small id="src"></small></span><button id="sw"></button></div></div>`;
const at = i => document.getElementById('b' + i);
const paint = (i, v) => { const e = at(i); if (!e) return; e.value = v; e.style.setProperty('--p', v + '%'); e.nextElementSibling.value = Math.round(v); };

function show(all) {
  base.forEach((x, i) => { const v = clamp(x + all - mean(base)); paint(i + 1, v); light(NAMES[i], (.06 + v * .0094).toFixed(3)); });
  paint(0, all);
}
function time(night) {
  light('day', night ? 0 : 1); light('night', night ? 1 : 0);
  base = night ? NIGHT : DAY; show(mean(base));
  document.body.dataset.time = night ? 'night' : 'day';
  if (app) { day.setAttribute('aria-pressed', !night); window.night.setAttribute('aria-pressed', night); }
}
function input(m) {
  mine = m; light('mine', m ? 1 : 0);
  if (app) { sw.textContent = m ? 'Switch to the other PC' : 'Switch to this PC'; src.textContent = m ? 'Showing this PC' : 'Showing another PC'; }
}
const slowly = f => { room.classList.add('slow'); f(); clearTimeout(slowly.t); slowly.t = setTimeout(() => room.classList.remove('slow'), 1200); };
if (app) {
  at(0).oninput = e => show(+e.target.value);
  [1, 2, 3].forEach(i => at(i).oninput = () => { base = [1, 2, 3].map(k => +at(k).value); show(mean(base)); });
  day.onclick = () => slowly(() => time(false));
  window.night.onclick = () => slowly(() => time(true));
  sw.onclick = () => slowly(() => input(!mine));
}
document.querySelectorAll('.cmd button').forEach(b => b.onclick = () => navigator.clipboard.writeText(b.previousElementSibling.textContent).then(() => { b.textContent = 'Copied'; setTimeout(() => b.textContent = 'Copy', 1500); }));
time(location.search === '?night'); input(false);
