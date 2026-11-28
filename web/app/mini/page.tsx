'use client';
import { useEffect, useRef, useState } from 'react';
import { tr } from '../i18n';
import './mini.css';

type St = { loggedIn: boolean; active: boolean; running: boolean; pause: string; games: number[]; got: boolean };

const post = (o: object) => {
  try { (window as any).ipc?.postMessage(JSON.stringify(o)); } catch { /* ignore */ }
};
const pad = (n: number) => String(n).padStart(2, '0');
const fmt = (s: number) => `${pad(Math.floor(s / 3600))}:${pad(Math.floor(s / 60) % 60)}:${pad(s % 60)}`;

export default function Mini() {
  const [lang, setLang] = useState('en');
  const [st, setSt] = useState<St>({ loggedIn: false, active: false, running: false, pause: '', games: [], got: false });
  const [secs, setSecs] = useState(0);
  const prevActive = useRef(false);
  const t = (s: string, p?: Record<string, string | number>) => tr(lang, s, p);

  useEffect(() => {
    let l = 'en';
    try { l = localStorage.getItem('lang') || 'en'; } catch { /* ignore */ }
    setLang(l);
    document.documentElement.dir = l === 'ar' ? 'rtl' : 'ltr';
    document.body.classList.add('mini-body');
    (window as any).onCore = (m: any) => {
      if (m && m.t === 'state') {
        setSt({
          loggedIn: !!m.loggedIn, active: !!m.active, running: !!m.running,
          pause: m.pause || '', games: Array.isArray(m.games) ? m.games : [], got: true,
        });
      }
    };
    post({ c: 'ready' });
    return () => { document.body.classList.remove('mini-body'); (window as any).onCore = undefined; };
  }, []);

  useEffect(() => {
    if (st.active && !prevActive.current) setSecs(0);
    prevActive.current = st.active;
    if (!st.active) return;
    const id = setInterval(() => setSecs((x) => x + 1), 1000);
    return () => clearInterval(id);
  }, [st.active]);

  const status = !st.got ? t('Connecting…')
    : st.active ? t('Farming hours')
    : st.pause === 'focus' ? t('Steam is open — paused')
    : st.pause === 'blocked' ? t('Game running — paused')
    : st.pause === 'schedule' ? t('Outside schedule — paused')
    : t('Standby');
  const dot = st.active ? 'on' : st.running ? 'wait' : '';

  return (
    <div className="mini-root">
      <div className="mini-head" onMouseDown={(e) => { if (e.button === 0 && !(e.target as HTMLElement).closest('button')) post({ c: 'win', a: 'drag' }); }}>
        <span className={'mini-dot ' + dot} />
        <span className="mini-title">farmwhenIdontplay</span>
        <button className="mini-ib" title={t('Open')} onClick={() => post({ c: 'win', a: 'open' })}>⤢</button>
        <button className="mini-ib" title={t('Close')} onClick={() => post({ c: 'win', a: 'miniclose' })}>✕</button>
      </div>
      <div className="mini-body-row">
        <div className="mini-info">
          <div className={'mini-time' + (st.active ? ' on' : '')}>{fmt(secs)}</div>
          <div className="mini-status">{status}</div>
          <div className="mini-games">{t('{n} games', { n: st.games.length })}</div>
        </div>
        <button
          className={'mini-btn' + (st.running ? ' stop' : '')}
          disabled={!st.loggedIn}
          onClick={() => post({ c: 'start', on: !st.running })}
        >
          {st.running ? t('Stop') : t('Start')}
        </button>
      </div>
    </div>
  );
}
