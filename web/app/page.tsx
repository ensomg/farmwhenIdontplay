'use client';
import { useCallback, useEffect, useMemo, useRef, useState, ReactNode } from 'react';
import { motion, AnimatePresence, animate } from 'motion/react';
import QRCode from 'qrcode';
import { SettingsPage, Stats, Inv } from './panels';
import { LANGS, RUST_KEYS, tr } from './i18n';
import { LibraryTools, viewGames, defaultView, View } from './LibraryTools';
import { Tour } from './Tour';
import { LockScreen } from './Lock';
import { WeekChart } from './WeekChart';
import { Dropdown } from './ui';

type Game = { id: number; name: string; min: number };
type Card = { id: number; name: string; drops: number };
type St = {
  loggedIn: boolean; account: string; running: boolean; pause: string; games: number[]; name: string;
  cards: boolean; autoPackages: boolean; remember: boolean; active: boolean; connecting?: boolean; steamid?: string | null;
  profiles?: { name: string; games: number[] }[]; accounts?: { account: string; active: boolean }[];
  always?: boolean; autostart?: boolean; keepAwake?: boolean; closeToTray?: boolean; resumeLaunch?: boolean;
  [k: string]: any;
};
const art = (id: number) => `https://cdn.cloudflare.steamstatic.com/steam/apps/${id}/header.jpg`;
const hero = (id: number) => `https://cdn.cloudflare.steamstatic.com/steam/apps/${id}/library_hero.jpg`;
const empty: St = { loggedIn: false, account: '', running: false, pause: '', games: [], name: '', cards: false, autoPackages: false, remember: true, active: false };

const I = {
  home: 'M3 11l9-8 9 8M5 10v10h14V10M10 20v-6h4v6',
  lib: 'M4 4h4v16H4zM10 4h4v16h-4zM16.5 5l3.5 1-4 14-3.5-1z',
  cards: 'M3 7h14v12H3zM7 7V4h14v12h-4',
  free: 'M20 12v9H4v-9M2 7h20v5H2zM12 21V7M12 7H8a2.5 2.5 0 110-5c3 0 4 5 4 5zM12 7h4a2.5 2.5 0 100-5c-3 0-4 5-4 5z',
  users: 'M16 21v-2a4 4 0 00-4-4H6a4 4 0 00-4 4v2M9 11a4 4 0 100-8 4 4 0 000 8zM22 21v-2a4 4 0 00-3-3.9M16 3.1a4 4 0 010 7.8',
  search: 'M11 19a8 8 0 100-16 8 8 0 000 16zM21 21l-4.3-4.3',
  gear: 'M12 15a3 3 0 100-6 3 3 0 000 6zM19.4 15a1.7 1.7 0 00.3 1.8l.1.1a2 2 0 11-2.8 2.8l-.1-.1a1.7 1.7 0 00-1.8-.3 1.7 1.7 0 00-1 1.5V21a2 2 0 01-4 0v-.1a1.7 1.7 0 00-1.1-1.5 1.7 1.7 0 00-1.8.3l-.1.1a2 2 0 11-2.8-2.8l.1-.1a1.7 1.7 0 00.3-1.8 1.7 1.7 0 00-1.5-1H3a2 2 0 010-4h.1a1.7 1.7 0 001.5-1.1 1.7 1.7 0 00-.3-1.8l-.1-.1a2 2 0 112.8-2.8l.1.1a1.7 1.7 0 001.8.3H9a1.7 1.7 0 001-1.5V3a2 2 0 014 0v.1a1.7 1.7 0 001 1.5 1.7 1.7 0 001.8-.3l.1-.1a2 2 0 112.8 2.8l-.1.1a1.7 1.7 0 00-.3 1.8V9a1.7 1.7 0 001.5 1H21a2 2 0 010 4h-.1a1.7 1.7 0 00-1.5 1z',
  loop: 'M17 2l4 4-4 4M3 11V9a3 3 0 013-3h15M7 22l-4-4 4-4M21 13v2a3 3 0 01-3 3H3',
  globe: 'M12 21a9 9 0 100-18 9 9 0 000 18zM3 12h18M12 3a14 14 0 010 18M12 3a14 14 0 000 18',
};
const Ic = ({ d }: { d: string }) => <svg viewBox="0 0 24 24"><path d={d} /></svg>;

/** Minimal mark: clock ring + play triangle + live dot. */
const Logo = ({ size = 22, spin = false }: { size?: number; spin?: boolean }) => (
  <svg width={size} height={size} viewBox="0 0 64 64" fill="none" style={{ flex: 'none' }}>
    <defs><linearGradient id="lg" x1="0" y1="0" x2="1" y2="1"><stop stopColor="#2aa8ff" /><stop offset="1" stopColor="#66c0f4" /></linearGradient></defs>
    <g className={spin ? 'lspin' : ''} style={{ transformOrigin: '32px 32px' }}>
      <path d="M52.4 17.2A24 24 0 1 1 41.6 9" stroke="url(#lg)" strokeWidth="5.2" strokeLinecap="round" />
    </g>
    <path d="M28.5 23.5v17l14-8.5z" fill="url(#lg)" stroke="url(#lg)" strokeWidth="5" strokeLinejoin="round" />
    <circle cx="47.5" cy="13.5" r="3.3" fill="#a4d007" />
  </svg>
);

const TABS = [['home', 'Home', I.home], ['lib', 'Library', I.lib], ['cards', 'Cards', I.cards], ['free', 'Packages', I.free], ['friends', 'Friends', I.users], ['settings', 'Settings', I.gear]] as const;

function send(o: any) {
  const w: any = window;
  if (w.ipc) w.ipc.postMessage(JSON.stringify(o));
  else console.log('ipc', o);
}
const fmt = (s: number) => [Math.floor(s / 3600), Math.floor(s / 60) % 60, s % 60].map(n => String(n).padStart(2, '0')).join(':');

function Count({ v, d = 0 }: { v: number; d?: number }) {
  const [t, setT] = useState(v);
  const prev = useRef(v);
  useEffect(() => {
    const c = animate(prev.current, v, { duration: 0.8, ease: [0.22, 1, 0.36, 1], onUpdate: x => setT(x) });
    prev.current = v;
    return () => c.stop();
  }, [v]);
  return <>{t.toFixed(d)}</>;
}

const Toggle = ({ on, onChange, children }: { on: boolean; onChange: (b: boolean) => void; children: ReactNode }) => (
  <div className="check" onClick={() => onChange(!on)}><div className={'sw' + (on ? ' on' : '')} /><span>{children}</span></div>
);

const Header = ({ t, b, p, children }: { t: string; b: string; p?: string; children?: ReactNode }) => (
  <div className="ph">
    <div><h1>{t} <b>{b}</b></h1>{p && <p>{p}</p>}</div><div className="sp" />{children}
  </div>
);

const pageAnim = { initial: { opacity: 0, y: 18 }, animate: { opacity: 1, y: 0 }, exit: { opacity: 0, y: -10 }, transition: { duration: 0.4, ease: [0.22, 1, 0.36, 1] as any } };

export default function Page() {
  const [tab, setTab] = useState('home');
  const [st, setSt] = useState<St>(empty);
  const [lib, setLib] = useState<Game[] | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [free, setFree] = useState<number[]>([]);
  const [sel, setSel] = useState<Set<number>>(new Set());
  const [feed, setFeed] = useState<{ id: number; t: string; m: string }[]>([]);
  const [toast, setToast] = useState<{ id: number; m: string }[]>([]);
  const [q, setQ] = useState('');
  const [filter, setFilter] = useState<'all' | 'sel'>('all');
  const [bg, setBg] = useState<number | null>(null);
  const [name, setName] = useState('');
  const [f, setF] = useState({ acc: '', pw: '', code: '', rem: true, busy: false });
  const [man, setMan] = useState('');
  const [fr, setFr] = useState('');
  const [secs, setSecs] = useState(0);
  const [slide, setSlide] = useState(0);
  const [maxed, setMaxed] = useState(false);
  const [ready, setReady] = useState(false);
  const [stats, setStats] = useState<Stats>({ games: {}, today: 0, week: 0 });
  const [inv, setInv] = useState<Inv>(null);
  const [accent, setAccentS] = useState('#66c0f4');
  const [lang, setLangS] = useState('en');
  const [langOpen, setLangOpen] = useState(false);
  const [mode, setMode] = useState<'qr' | 'pw'>('qr');
  const [view, setView] = useState<View>(defaultView);
  const [unlocked, setUnlocked] = useState(false);
  const [lockErr, setLockErr] = useState(false);
  const [tour, setTour] = useState(false);
  const [adding, setAdding] = useState(false);
  const [verified, setVerified] = useState<boolean | null>(null);
  const [qr, setQr] = useState<{ svg: string; state: 'wait' | 'scanned' | 'err'; msg?: string }>({ svg: '', state: 'wait' });
  const init = useRef(false);
  const nid = useRef(0);

  const t = useCallback((s: string, p?: Record<string, string | number>) => tr(lang, s, p), [lang]);
  const langRef = useRef(lang);
  langRef.current = lang;

  // language: persist, direction, and hand the tray/notification strings to the native side
  const setLang = (l: string) => { setLangS(l); localStorage.setItem('lang', l); };
  useEffect(() => {
    const meta = LANGS.find(x => x.code === lang);
    document.documentElement.lang = lang;
    document.documentElement.dir = meta?.rtl ? 'rtl' : 'ltr';
    const map: Record<string, string> = {};
    RUST_KEYS.forEach(k => { map[k] = tr(lang, k); });
    send({ c: 'i18n', lang, map });
  }, [lang]);

  const note = useCallback((m: string, p?: Record<string, string | number>, toastIt = true) => {
    const id = ++nid.current;
    const text = tr(langRef.current, m, p);
    setFeed(l => [{ id, t: new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' }), m: text }, ...l].slice(0, 80));
    if (toastIt) {
      setToast(x => [...x.slice(-2), { id, m: text }]);
      setTimeout(() => setToast(x => x.filter(y => y.id !== id)), 4200);
    }
  }, []);

  useEffect(() => {
    const saved = localStorage.getItem('lang');
    if (saved) setLangS(saved);
    (window as any).onCore = (m: any) => {
      if (m.t === 'log') note(m.msg, m.p);
      else if (m.t === 'win') setMaxed(m.max);
      else if (m.t === 'stats') setStats(m);
      else if (m.t === 'unlock') { if (m.ok) setUnlocked(true); else setLockErr(true); }
      else if (m.t === 'verify') setVerified(m.ok);
      else if (m.t === 'diag') { navigator.clipboard?.writeText(m.text).then(() => note('Diagnostics copied to clipboard'), () => note('Could not copy diagnostics')); }
      else if (m.t === 'inventory') { setInv(m); note('{n} cards in inventory', { n: m.total }); }
      else if (m.t === 'qr') QRCode.toString(m.url, { type: 'svg', margin: 1, color: { dark: '#0b1118', light: '#ffffff' } }).then(svg => setQr(x => ({ svg, state: x.state === 'scanned' ? 'scanned' : 'wait' })));
      else if (m.t === 'qrScanned') setQr(x => ({ ...x, state: 'scanned' }));
      else if (m.t === 'qrError') setQr({ svg: '', state: 'err', msg: m.msg });
      else if (m.t === 'loginFailed') setF(x => ({ ...x, busy: false }));
      else if (m.t === 'state') {
        setReady(true);
        setSt(m);
        setF(x => ({ ...x, busy: false, acc: x.acc || m.account || '' }));
        if (!init.current) { init.current = true; setSel(new Set(m.games)); setName(m.name || ''); }
        else setSel(new Set(m.games));
      } else if (m.t === 'library') setLib(m.games);
      else if (m.t === 'cards') { setCards(m.list); note('{n} games have card drops', { n: m.list.length }); }
      else if (m.t === 'free') { setFree(m.ids); note('{n} free packages found', { n: m.ids.length }); }
    };
    send({ c: 'ready' });
    if (!(window as any).ipc) {
      const ids = [730, 570, 440, 252490, 578080, 1172470, 271590, 1091500, 322330, 105600, 413150, 292030];
      setLib(ids.map((id, i) => ({ id, name: 'Demo Game ' + (i + 1), min: i * 340 })));
      setSel(new Set(ids.slice(0, 5)));
      setReady(true);
      setSt({ ...empty, loggedIn: true, account: 'demo', running: true, active: true, games: ids.slice(0, 5) });
    }
  }, [note]);

  useEffect(() => {
    const c = localStorage.getItem('accent');
    if (c) { setAccentS(c); document.documentElement.style.setProperty('--blue', c); }
  }, []);
  const setAccent = (c: string) => { setAccentS(c); localStorage.setItem('accent', c); document.documentElement.style.setProperty('--blue', c); };

  useEffect(() => { if (ready && !localStorage.getItem('tour')) setTour(true); }, [ready]);

  const needLogin = ready && !st.loggedIn && !st.connecting;
  const wasIn = useRef(false);
  useEffect(() => {
    if (wasIn.current && !st.loggedIn && !st.connecting) setTab('home'); // signed out / switching account: show the login screen
    wasIn.current = !!st.loggedIn;
  }, [st.loggedIn, st.connecting]);
  const [qrTry, setQrTry] = useState(0);
  useEffect(() => {
    if (!(needLogin || adding) || mode !== 'qr') return;
    setQr({ svg: '', state: 'wait' });
    send({ c: 'qrStart' });
    return () => send({ c: 'qrCancel' });
  }, [needLogin, adding, mode, qrTry]);
  useEffect(() => { setAdding(false); }, [st.account]);

  useEffect(() => {
    if (!st.active) return;
    const i = setInterval(() => setSecs(s => s + 1), 1000);
    return () => clearInterval(i);
  }, [st.active]);

  const selArr = useMemo(() => [...sel], [sel]);
  useEffect(() => {
    if (selArr.length < 2) return;
    const i = setInterval(() => setSlide(s => (s + 1) % selArr.length), 6000);
    return () => clearInterval(i);
  }, [selArr.length]);
  const slideId = selArr[slide % Math.max(selArr.length, 1)];

  useEffect(() => { if (tab === 'lib' && lib === null && st.loggedIn) send({ c: 'library' }); }, [tab, st.loggedIn, lib]);

  const cap = name.trim() ? 31 : 32;
  const toggle = (id: number) => {
    setSel(prev => {
      const n = new Set(prev);
      if (n.has(id)) n.delete(id);
      else if (n.size >= cap) { note('Selection limit: {n}', { n: cap }); return prev; }
      else n.add(id);
      send({ c: 'settings', v: { games: [...n] } });
      return n;
    });
  };
  const shown = useMemo(() => viewGames(lib || [], view, sel, cards.map(c => c.id), q), [lib, view, sel, cards, q]);
  const label = !st.running ? t('Standby') : st.pause === 'focus' ? t('Steam is open — paused') : st.pause === 'blocked' ? t('Game running — paused') : st.pause === 'schedule' ? t('Outside schedule — paused') : st.active ? t('Farming hours') : t('Connecting…');
  const tagCls = st.active ? 'on' : st.running ? 'pa' : '';
  const win = (a: string) => send({ c: 'win', a });
  const bgId = bg ?? (tab === 'home' ? slideId : null);
  const hSuffix = t('h');
  const weekDays = (stats.days || [0, 0, 0, 0, 0, 0, 0]).map((s, i, a) => ({
    label: new Date(Date.UTC(1970, 0, 1 + (stats.todayNum ?? 0) - (a.length - 1 - i))).toLocaleDateString(lang, { weekday: 'short', timeZone: 'UTC' }),
    secs: s,
  }));

  return (
    <div id="app">
      <div className="amb">
        <AnimatePresence>
          {bgId && <motion.div key={bgId} className="art" style={{ backgroundImage: `url(${art(bgId)})` }} initial={{ opacity: 0 }} animate={{ opacity: 0.34 }} exit={{ opacity: 0 }} transition={{ duration: 1 }} />}
        </AnimatePresence>
        <div className="orb o1" /><div className="orb o2" />
      </div>

      {/* custom titlebar */}
      <div className="tb" onMouseDown={e => { if (e.button === 0 && !(e.target as HTMLElement).closest('button,.langpop')) send({ c: 'win', a: 'drag' }); }} onDoubleClick={e => { if (!(e.target as HTMLElement).closest('button,.langpop')) win('max'); }}>
        <div className="brand">
          <Logo size={18} />
          FARMWHENIDONTPLAY
          {st.loggedIn && <span className="st">· {label}</span>}
        </div>
        <div className="langwrap">
          <button className="langbtn" title={t('Language')} onClick={() => setLangOpen(o => !o)}><Ic d={I.globe} />{lang.toUpperCase()}</button>
          <AnimatePresence>
            {langOpen && (
              <motion.div className="langpop" initial={{ opacity: 0, y: -6, scale: 0.97 }} animate={{ opacity: 1, y: 0, scale: 1 }} exit={{ opacity: 0, y: -6 }} transition={{ duration: 0.18 }}>
                {LANGS.map(l => <button key={l.code} className={lang === l.code ? 'on' : ''} onClick={() => { setLang(l.code); setLangOpen(false); }}>{l.name}</button>)}
              </motion.div>
            )}
          </AnimatePresence>
        </div>
        <div className="winctl">
          <button title={t('Minimize')} onClick={() => win('min')}><svg viewBox="0 0 10 10"><path d="M0 5h10" /></svg></button>
          <button title={maxed ? t('Restore') : t('Maximize')} onClick={() => win('max')}>
            {maxed ? <svg viewBox="0 0 10 10"><path d="M2.5 2.5h7v7h-7zM0.5 7.5V0.5h7" /></svg> : <svg viewBox="0 0 10 10"><path d="M.5.5h9v9h-9z" /></svg>}
          </button>
          <button className="x" title={t('Close (to tray)')} onClick={() => win('close')}><svg viewBox="0 0 10 10"><path d="M0 0l10 10M10 0L0 10" /></svg></button>
        </div>
      </div>

      <div className="shell">
        <nav className="rail">
          {TABS.map(([k, l, d]) => (
            <button key={k} className={'nb' + (tab === k ? ' on' : '')} onClick={() => { setTab(k); setBg(null); }}>
              {tab === k && <motion.div layoutId="pill" className="pill" transition={{ type: 'spring', stiffness: 420, damping: 34 }} />}
              {tab === k && <motion.div layoutId="bar" className="bar" transition={{ type: 'spring', stiffness: 420, damping: 34 }} />}
              <Ic d={d} /><span>{t(l)}</span>
            </button>
          ))}
        </nav>

        <div className="page" key={tab === 'lib' ? 'lib' : 'p'}>
          <AnimatePresence mode="wait">
            {((!st.loggedIn && tab !== 'lib' && tab !== 'settings') || adding) ? (
              <motion.div key="login" className="login" {...pageAnim}>
                <div className="card">
                  <div style={{ marginBottom: 16 }}><Logo size={44} /></div>
                  <h1 style={{ fontSize: 26, fontWeight: 300, color: '#fff', marginBottom: 4 }}>{t('Connect your Steam account')}</h1>
                  <p className="sub" style={{ marginBottom: 16 }}>{t('Session data is stored encrypted on this PC only (Windows DPAPI).')}</p>
                  {adding && <button className="btn" style={{ marginBottom: 16 }} onClick={() => setAdding(false)}>{t('Cancel')}</button>}
                  <div className="seg" style={{ marginBottom: 18, width: 'max-content' }}>
                    {([['qr', 'QR code'], ['pw', 'Password']] as const).map(([k, l]) => (
                      <button key={k} className={mode === k ? 'on' : ''} onClick={() => setMode(k)}>
                        {mode === k && <motion.div layoutId="lseg" className="thumb" transition={{ type: 'spring', stiffness: 500, damping: 36 }} />}
                        <span style={{ position: 'relative' }}>{t(l)}</span>
                      </button>
                    ))}
                  </div>
                  {mode === 'qr' ? (
                    <div className="qrbox">
                      <div className={'qr' + (qr.state === 'scanned' ? ' done' : '')}>
                        {qr.svg ? <div dangerouslySetInnerHTML={{ __html: qr.svg }} /> : qr.state === 'err' ? <div className="qrmsg">{t(qr.msg || 'Error')}</div> : <div className="qrsk" />}
                        {qr.state === 'scanned' && <div className="qrov"><svg viewBox="0 0 24 24"><path d="M5 12l5 5L20 7" /></svg></div>}
                      </div>
                      <div>
                        <div style={{ color: '#fff', fontWeight: 600, marginBottom: 6 }}>{qr.state === 'scanned' ? t('Confirm on your phone') : t('Scan with Steam Mobile')}</div>
                        <p className="sub" style={{ marginBottom: 12 }}>{t('Steam app → Steam Guard → “Scan a QR code”. No password needed.')}</p>
                        {qr.state === 'err' && <button className="btn blue" onClick={() => setQrTry(n => n + 1)}>{t('New QR')}</button>}
                      </div>
                    </div>
                  ) : (
                    <div className="col">
                      <input type="text" placeholder={t('Username')} value={f.acc} onChange={e => setF({ ...f, acc: e.target.value })} />
                      <input type="password" placeholder={t('Password')} value={f.pw} onChange={e => setF({ ...f, pw: e.target.value })} />
                      <input type="text" placeholder={t('Steam Guard code (empty = mobile approval)')} value={f.code} onChange={e => setF({ ...f, code: e.target.value })} />
                      <Toggle on={f.rem} onChange={b => setF({ ...f, rem: b })}>{t('Remember me')}</Toggle>
                      <button className="btn blue" style={{ padding: 13 }} disabled={f.busy || !f.acc || !f.pw}
                        onClick={() => { setF({ ...f, busy: true }); send({ c: 'login', account: f.acc.trim(), password: f.pw, code: f.code, remember: f.rem }); }}>
                        {f.busy ? t('Connecting…') : t('Sign in')}
                      </button>
                    </div>
                  )}
                </div>
              </motion.div>
            ) : tab === 'home' ? (
              <motion.div key="home" {...pageAnim}>
                <div className="hero">
                  <AnimatePresence>
                    <motion.div key={slideId ?? 0} className="bgimg" style={{ backgroundImage: slideId ? `url(${hero(slideId)}), url(${art(slideId)})` : undefined, background: slideId ? undefined : 'linear-gradient(135deg,#17324a,#0e1a26)' }}
                      initial={{ opacity: 0, scale: 1.08 }} animate={{ opacity: 1, scale: 1 }} exit={{ opacity: 0 }} transition={{ duration: 1.2 }} />
                  </AnimatePresence>
                  <div className="in">
                    <span className={'tag ' + tagCls}><i />{label}</span>
                    {(st.farming ?? 0) > 1 && <span className="sub">{t('{n} accounts farming', { n: st.farming })}</span>}
                    <h2>{t('Welcome, {name}', { name: st.account })}</h2>
                    {st.active ? <div className="timer">{fmt(secs)}</div> : <p className="sub" style={{ maxWidth: 440 }}>{t('Pauses when the Steam window is focused or a real game starts, resumes afterwards.')}</p>}
                    <div className="stack">
                      {selArr.slice(0, 7).map(id => <img key={id} src={art(id)} alt="" />)}
                      {selArr.length > 7 && <b>+{selArr.length - 7}</b>}
                    </div>
                    <div className="row" style={{ marginTop: 14 }}>
                      <button className={'btn go' + (st.running ? ' stop' : '')} disabled={!sel.size && !st.cards && !st.running}
                        onClick={() => { setSecs(0); send({ c: 'start', on: !st.running }); }}>{st.running ? t('Stop') : t('Start')}</button>
                      <button className={'btn always' + (st.always ? ' on' : '')} title={t('Starts with Windows, farms automatically on launch, keeps farming even when the Steam window is open, stays in the tray when closed and keeps the PC awake.')}
                        onClick={() => send({ c: 'settings', v: { always: !st.always } })}>
                        <svg viewBox="0 0 24 24"><path d={I.loop} /></svg>{t('Always on')}<span className="pillst">{st.always ? t('ON') : t('OFF')}</span>
                      </button>
                      <button className="btn" onClick={() => send({ c: 'verify' })}>{verified === true ? t('Verified ✓') : verified === false ? t('Not confirmed') : t('Verify farming')}</button>
                      <button className="btn" onClick={() => win('mini')}>{t('Mini widget')}</button>
                      <button className="btn" onClick={() => send({ c: 'logout' })}>{t('Sign out')}</button>
                    </div>
                  </div>
                  {selArr.length > 1 && <div className="dots">{selArr.slice(0, 12).map((_, i) => <i key={i} className={i === slide % selArr.length ? 'on' : ''} />)}</div>}
                </div>

                <div className="tiles">
                  <div className="card tile"><div className="lbl">{t('Selected games')}</div><div className="n"><Count v={sel.size} /><small>/ {cap}</small></div></div>
                  <div className="card tile"><div className="lbl">{t('Today')}</div><div className="n"><Count v={stats.today / 3600} d={1} /><small>{t('game-hours')}</small></div></div>
                  <div className="card tile"><div className="lbl">{t('Last 7 days')}</div><div className="n"><Count v={stats.week / 3600} d={1} /><small>{t('game-hours')}</small></div></div>
                  <div className="card tile"><div className="lbl">{t('Games with cards')}</div><div className="n"><Count v={cards.length} /></div></div>
                </div>

                <div className="card" style={{ marginBottom: 14 }}><WeekChart days={weekDays} t={t} /></div>

                <div className="two">
                  <div className="card">
                    <div className="lbl">{t('Custom game name')}</div>
                    <p className="sub" style={{ marginBottom: 12 }}>{t('Shown on your profile as “In non-Steam game: …”. Leave empty to hide.')}</p>
                    <div className="row"><input type="text" style={{ flex: 1, width: 'auto' }} value={name} placeholder={t('e.g. Server maintenance')} onChange={e => setName(e.target.value)} />
                      <button className="btn blue" onClick={() => { send({ c: 'settings', v: { name } }); note('Custom name saved'); }}>{t('Save')}</button></div>
                    <p className="sub" style={{ marginTop: 14 }}>{t('Warning: hour boosting and bulk free packages may violate the Steam Subscriber Agreement. Use at your own risk.')}</p>
                  </div>
                  <div className="card">
                    <div className="lbl">{t('Activity')}</div>
                    <div className="feed">
                      <AnimatePresence initial={false}>
                        {feed.length === 0 && <div className="sub">{t('Nothing yet.')}</div>}
                        {feed.map(x => (
                          <motion.div key={x.id} className="fi" layout initial={{ opacity: 0, x: -14 }} animate={{ opacity: 1, x: 0 }} transition={{ duration: 0.3 }}>
                            <time>{x.t}</time><i /><span>{x.m}</span>
                          </motion.div>
                        ))}
                      </AnimatePresence>
                    </div>
                  </div>
                </div>
              </motion.div>
            ) : tab === 'lib' ? (
              <motion.div key="lib" {...pageAnim}>
                <Header t={t('Game')} b={t('Library')} p={lib ? t('{n} games · {s} selected', { n: lib.length, s: sel.size }) : t('Loading…')}>
                  <button className="btn" onClick={() => { setLib(null); send({ c: 'library' }); }}>{t('Refresh')}</button>
                </Header>
                <div className="tools">
                  <div className="search"><svg viewBox="0 0 24 24"><path d={I.search} /></svg><input type="text" placeholder={t('Search games…')} value={q} onChange={e => setQ(e.target.value)} /></div>
                  {(st.profiles || []).length > 0 && (
                    <Dropdown value={''} placeholder={t('Load profile…')} options={(st.profiles || []).map(p => ({ value: p.name, label: p.name }))} onChange={v => send({ c: 'profile', op: 'load', name: String(v) })} />
                  )}
                  <LibraryTools view={view} setView={setView} shown={shown} sel={sel} cap={cap} onSelect={ids => { setSel(new Set(ids)); send({ c: 'settings', v: { games: ids } }); }} t={t} />
                </div>
                {lib === null ? (
                  <div className="grid">{Array.from({ length: 12 }).map((_, i) => <div key={i} className="sk" />)}</div>
                ) : (
                  <div className="grid">
                    {shown.map((g, i) => (
                      <motion.div key={g.id} className={'g' + (sel.has(g.id) ? ' sel' : '')} onClick={() => toggle(g.id)} onMouseEnter={() => setBg(g.id)} onMouseLeave={() => setBg(null)}
                        initial={{ opacity: 0, y: 16 }} animate={{ opacity: 1, y: 0 }} transition={{ delay: Math.min(i, 20) * 0.02, duration: 0.4 }}>
                        <img loading="lazy" decoding="async" src={art(g.id)} alt="" />
                        <span className="badge">{(g.min / 60).toFixed(1)} {hSuffix}{stats.games[g.id] ? ` · +${(stats.games[g.id] / 3600).toFixed(1)}` : ''}</span>
                        <AnimatePresence>{sel.has(g.id) && <motion.span className="chk" initial={{ scale: 0 }} animate={{ scale: 1 }} exit={{ scale: 0 }} transition={{ type: 'spring', stiffness: 600, damping: 22 }}><svg viewBox="0 0 24 24"><path d="M5 12l5 5L20 7" /></svg></motion.span>}</AnimatePresence>
                        <div className="t">{g.name}</div>
                      </motion.div>
                    ))}
                  </div>
                )}
                {lib !== null && !shown.length && <p className="sub">{t('No results.')}</p>}
              </motion.div>
            ) : tab === 'cards' ? (
              <motion.div key="cards" {...pageAnim}>
                <Header t={t('Card')} b={t('Farming')} p={t('Games with card drops left are picked automatically and refreshed every 30 minutes.')}>
                  <button className="btn blue" onClick={() => send({ c: 'scanCards' })}>{t('Scan now')}</button>
                </Header>
                <div className="card" style={{ marginBottom: 18 }}>
                  <Toggle on={st.cards} onChange={b => send({ c: 'settings', v: { cards: b } })}>{t('Card farming mode on')}</Toggle>
                </div>
                <div className="grid">
                  {cards.map((g, i) => (
                    <motion.div key={g.id} className="g" onMouseEnter={() => setBg(g.id)} onMouseLeave={() => setBg(null)} initial={{ opacity: 0, y: 16 }} animate={{ opacity: 1, y: 0 }} transition={{ delay: Math.min(i, 20) * 0.02 }}>
                      <img loading="lazy" src={art(g.id)} alt="" /><span className="badge">{t('{n} cards', { n: g.drops })}</span><div className="t">{g.name}</div>
                    </motion.div>
                  ))}
                </div>
                {!cards.length && <p className="sub">{t('No scan yet, or no games with card drops.')}</p>}
              </motion.div>
            ) : tab === 'free' ? (
              <motion.div key="free" {...pageAnim}>
                <Header t={t('Free')} b={t('Packages')} p={t('Adds free packages to your account, with a delay between each.')} />
                <div className="card col" style={{ maxWidth: 680 }}>
                  <Toggle on={st.autoPackages} onChange={b => send({ c: 'settings', v: { autoPackages: b } })}>{t('Add automatically on sign-in (optional)')}</Toggle>
                  <div className="row">
                    <button className="btn" onClick={() => send({ c: 'fetchFree' })}>{t('Get list')}</button>
                    <button className="btn go" style={{ padding: '10px 24px', fontSize: 13 }} disabled={!free.length} onClick={() => send({ c: 'activate', ids: free })}>{t('Add all ({n})', { n: free.length })}</button>
                  </div>
                  <div><div className="lbl">{t('Manual AppIDs')}</div>
                    <div className="row"><textarea rows={2} style={{ flex: 1, width: 'auto' }} value={man} onChange={e => setMan(e.target.value)} placeholder="730 570 …" />
                      <button className="btn blue" onClick={() => { const ids = man.split(/[\s,]+/).map(Number).filter(n => n > 0); if (ids.length) send({ c: 'activate', ids }); }}>{t('Add')}</button></div></div>
                </div>
              </motion.div>
            ) : tab === 'settings' ? (
              <motion.div key="settings" {...pageAnim}>
                <SettingsPage st={st} send={send} quit={() => win('quit')} stats={stats} inv={inv} accent={accent} setAccent={setAccent} lang={lang} setLang={setLang} t={t} onTour={() => setTour(true)} onMini={() => win('mini')} onAddAccount={() => { setAdding(true); setMode('qr'); setTab('home'); }} />
              </motion.div>
            ) : (
              <motion.div key="friends" {...pageAnim}>
                <Header t={t('Add')} b={t('Friends')} p={t('SteamID64 or account name — one per line, sent 5 s apart.')} />
                <div className="card col" style={{ maxWidth: 680 }}>
                  <textarea rows={8} value={fr} onChange={e => setFr(e.target.value)} placeholder="76561198000000000" />
                  <div><button className="btn blue" onClick={() => { const ids = fr.split(/\n+/).map(s => s.trim()).filter(Boolean); if (ids.length) { send({ c: 'friends', ids }); note('{n} requests queued', { n: ids.length }); } }}>{t('Send requests')}</button></div>
                </div>
              </motion.div>
            )}
          </AnimatePresence>
        </div>
      </div>

      <AnimatePresence>
        {tab === 'lib' && sel.size > 0 && (
          <motion.div className="float" style={{ x: '-50%' }} initial={{ y: 80, opacity: 0 }} animate={{ y: 0, opacity: 1 }} exit={{ y: 80, opacity: 0 }} transition={{ type: 'spring', stiffness: 380, damping: 30 }}>
            <div><b style={{ color: '#fff' }}>{sel.size}</b> <span className="sub">{t('/ {c} games selected', { c: cap })}</span></div>
            <div className="meter"><motion.i animate={{ width: (sel.size / cap) * 100 + '%' }} /></div>
            <button className="btn" onClick={() => { setSel(new Set()); send({ c: 'settings', v: { games: [] } }); }}>{t('Clear')}</button>
            <button className={'btn go' + (st.running ? ' stop' : '')} style={{ padding: '10px 22px', fontSize: 12 }} onClick={() => { setSecs(0); send({ c: 'start', on: !st.running }); }}>{st.running ? t('Stop') : t('Start')}</button>
          </motion.div>
        )}
      </AnimatePresence>

      <AnimatePresence>
        {(!ready || st.connecting) && (
          <motion.div key="loader" className="loader" initial={{ opacity: 1 }} exit={{ opacity: 0, scale: 1.04 }} transition={{ duration: 0.45 }}>
            <motion.div initial={{ scale: 0.8, opacity: 0 }} animate={{ scale: 1, opacity: 1 }} transition={{ duration: 0.5, ease: [0.22, 1, 0.36, 1] }}><Logo size={84} spin /></motion.div>
            <div className="lt">{ready ? t('Connecting to Steam') : t('Starting')}<span className="ld"><i /><i /><i /></span></div>
          </motion.div>
        )}
      </AnimatePresence>

      {ready && st.hasPin && !unlocked && <LockScreen t={t} error={lockErr} onSubmit={pin => { setLockErr(false); send({ c: 'unlock', pin }); }} />}
      {ready && tour && !(st.hasPin && !unlocked) && <Tour t={t} onDone={() => { localStorage.setItem('tour', '1'); setTour(false); }} />}

      <div className="toasts">
        <AnimatePresence>
          {toast.map(x => (
            <motion.div key={x.id} className="toast" initial={{ opacity: 0, x: 60, scale: 0.95 }} animate={{ opacity: 1, x: 0, scale: 1 }} exit={{ opacity: 0, x: 60 }} transition={{ type: 'spring', stiffness: 420, damping: 32 }}>
              <i />{x.m}
            </motion.div>
          ))}
        </AnimatePresence>
      </div>
    </div>
  );
}
