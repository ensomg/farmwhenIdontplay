const io = new IntersectionObserver(es => es.forEach(e => {
  if (e.isIntersecting) { e.target.classList.add('in'); io.unobserve(e.target); }
}), { threshold: 0.12 });
document.querySelectorAll('.rv').forEach((el, i) => {
  el.style.transitionDelay = (i % 3) * 80 + 'ms';
  io.observe(el);
});

(() => {
  const p = document.getElementById('player'); if (!p) return;
  const v = p.querySelector('video'), pp = p.querySelector('.pp'), seek = p.querySelector('.seek');
  const t = p.querySelector('.t'), d = p.querySelector('.d'), mu = p.querySelector('.mu');
  const f = s => isFinite(s) ? Math.floor(s / 60) + ':' + String(Math.floor(s % 60)).padStart(2, '0') : '0:00';
  const toggle = () => v.paused ? v.play() : v.pause();
  v.addEventListener('play', () => { p.classList.add('playing'); pp.textContent = '❚❚'; });
  v.addEventListener('pause', () => { p.classList.remove('playing'); pp.textContent = '▶'; });
  v.addEventListener('loadedmetadata', () => d.textContent = f(v.duration));
  v.addEventListener('timeupdate', () => { t.textContent = f(v.currentTime); if (v.duration) seek.value = v.currentTime / v.duration * 1000; });
  seek.addEventListener('input', () => { if (v.duration) v.currentTime = seek.value / 1000 * v.duration; });
  v.addEventListener('click', toggle); pp.addEventListener('click', toggle); p.querySelector('.big').addEventListener('click', toggle);
  mu.addEventListener('click', () => { v.muted = !v.muted; mu.textContent = v.muted ? '🔇' : '🔊'; });
  p.querySelector('.fs').addEventListener('click', () => document.fullscreenElement ? document.exitFullscreen() : p.requestFullscreen());
  new IntersectionObserver(e => { if (!e[0].isIntersecting) v.pause(); }, { threshold: .1 }).observe(p);
})();
