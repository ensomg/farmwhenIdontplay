'use client';
import { ReactNode, useEffect, useState } from 'react';
import { motion } from 'motion/react';
import { LANGS } from './i18n';
import { PinSettings } from './Lock';
import { Dropdown, TimeField } from './ui';

export type Stats = { games: Record<string, number>; today: number; week: number; days?: number[]; todayNum?: number };
export type Inv = { total: number; games: { id: number; count: number }[] } | null;
type T = (s: string, p?: Record<string, string | number>) => string;

const art = (id: number) => `https://cdn.cloudflare.steamstatic.com/steam/apps/${id}/header.jpg`;
const loop = 'M17 2l4 4-4 4M3 11V9a3 3 0 013-3h15M7 22l-4-4 4-4M21 13v2a3 3 0 01-3 3H3';
const ACCENTS = ['#66c0f4', '#a78bfa', '#34d399', '#f472b6', '#fbbf24', '#fb7185'];
const STOPS = [0, 60, 120, 240, 480, 720, 1440];

const toT = (m: number) => `${String(Math.floor(m / 60)).padStart(2, '0')}:${String(m % 60).padStart(2, '0')}`;
const fromT = (s: string) => { const [h, m] = s.split(':').map(Number); return (h || 0) * 60 + (m || 0); };

function Opt({ title, desc, on, onChange }: { title: string; desc: string; on: boolean; onChange: (b: boolean) => void }) {
  return (
    <div className="opt" onClick={() => onChange(!on)}>
      <div><div className="ot">{title}</div><div className="sub">{desc}</div></div>
      <div className={'sw' + (on ? ' on' : '')} />
    </div>
  );
}

function Section({ title, children, narrow }: { title: string; children: ReactNode; narrow?: boolean }) {
  return (
    <div style={{ maxWidth: 760, marginBottom: 16 }}>
      <div className="lbl" style={{ marginInlineStart: 4 }}>{title}</div>
      <div className={'card' + (narrow ? '' : ' opts')}>{children}</div>
    </div>
  );
}

export function SettingsPage({ st, send, quit, stats, inv, accent, setAccent, lang, setLang, t, onTour, onMini, onAddAccount }: {
  st: any; send: (o: any) => void; quit: () => void; stats: Stats; inv: Inv; accent: string; setAccent: (c: string) => void;
  lang: string; setLang: (l: string) => void; t: T; onTour: () => void; onMini: () => void; onAddAccount: () => void;
}) {
  const set = (v: any) => send({ c: 'settings', v });
  const [pname, setPname] = useState('');
  const [lim, setLim] = useState(String(st.friendLimit ?? 30));
  useEffect(() => setLim(String(st.friendLimit ?? 30)), [st.friendLimit]);
  const hrs = (s: number) => (s / 3600).toFixed(1);

  return (
    <>
      <div className="ph"><div><h1><b>{t('Settings')}</b></h1><p>{t('Choose how the app runs.')}</p></div></div>

      <div className="card alwayscard" style={{ maxWidth: 760, marginBottom: 16 }}>
        <div className="row">
          <div style={{ flex: 1 }}>
            <div className="ot" style={{ fontSize: 16 }}>{t('Always on')}</div>
            <div className="sub">{t('Starts with Windows, farms automatically on launch, keeps farming even when the Steam window is open, stays in the tray when closed and keeps the PC awake.')}</div>
          </div>
          <button className={'btn always big' + (st.always ? ' on' : '')} onClick={() => set({ always: !st.always })}>
            <svg viewBox="0 0 24 24"><path d={loop} /></svg>{st.always ? t('ON') : t('OFF')}
          </button>
        </div>
      </div>

      <Section title={t('Startup and background')}>
        <Opt title={t('Start with Windows')} desc={t('The app opens automatically when the PC starts.')} on={!!st.autostart} onChange={b => set({ autostart: b })} />
        <Opt title={t('Show window on startup')} desc={t('When off, it starts hidden in the tray at boot.')} on={!!st.bootVisible} onChange={b => set({ bootVisible: b })} />
        <Opt title={t('Auto-start farming on launch')} desc={t('Begins farming your selected games automatically.')} on={!!st.resumeLaunch} onChange={b => set({ resumeLaunch: b })} />
        <Opt title={t('Prevent sleep')} desc={t('The PC will not go to sleep while farming.')} on={!!st.keepAwake} onChange={b => set({ keepAwake: b })} />
        <Opt title={t('Minimize to tray on close')} desc={t('When off, closing the window quits the app completely.')} on={st.closeToTray !== false} onChange={b => set({ closeToTray: b })} />
        <Opt title={t('Notifications')} desc={t('Windows notifications for disconnects, finished cards and package results.')} on={st.notify !== false} onChange={b => set({ notify: b })} />
        <Opt title={t('Hotkey: Ctrl + Alt + F')} desc={t('Start/stop from anywhere.')} on={st.hotkey !== false} onChange={b => set({ hotkey: b })} />
      </Section>

      <Section title={t('Scheduler')} narrow>
        <div className="opt" style={{ borderBottom: 0, paddingTop: 0 }} onClick={() => set({ schedOn: !st.schedOn })}>
          <div><div className="ot">{t('Only run during set hours')}</div><div className="sub">{t('Pauses automatically outside the time range.')}</div></div>
          <div className={'sw' + (st.schedOn ? ' on' : '')} />
        </div>
        <div className="row" style={{ opacity: st.schedOn ? 1 : 0.4, pointerEvents: st.schedOn ? 'auto' : 'none', marginBottom: 14 }}>
          <TimeField value={st.schedStart ?? 0} onChange={m => set({ schedStart: m })} />
          <span className="sub">→</span>
          <TimeField value={st.schedEnd ?? 0} onChange={m => set({ schedEnd: m })} />
        </div>
        <div className="row">
          <div style={{ flex: 1 }}><div className="ot">{t('Stop after a set time')}</div><div className="sub">{t('Stops once the chosen time has passed since starting.')}</div></div>
          <Dropdown value={st.stopAfter ?? 0} onChange={v => set({ stopAfter: Number(v) })} options={STOPS.map(v => ({ value: v, label: v === 0 ? t('Off') : t('{n} h', { n: v / 60 }) }))} />
        </div>
      </Section>

      <Section title={t('Cards and packages')}>
        <Opt title={t('Card farming mode')} desc={t('Automatically picks games with card drops left.')} on={!!st.cards} onChange={b => set({ cards: b })} />
        <Opt title={t('Switch to hours when cards finish')} desc={t('Adds a game to the hours list once its cards are done.')} on={!!st.cardsThenHours} onChange={b => set({ cardsThenHours: b })} />
        <Opt title={t('Add free packages on sign-in')} desc={t('Tries to add free packages to your account each time you sign in.')} on={!!st.autoPackages} onChange={b => set({ autoPackages: b })} />
      </Section>

      <Section title={t('Friends')}>
        <Opt title={t('Auto-accept incoming requests')} desc={t('Accepts friend requests sent to you.')} on={!!st.autoAccept} onChange={b => set({ autoAccept: b })} />
        <div className="opt" style={{ cursor: 'default' }}>
          <div><div className="ot">{t('Daily request limit')}</div><div className="sub">{t('Caps how many requests are sent per day to avoid spam limits.')}</div></div>
          <input className="tin" type="text" style={{ width: 80, textAlign: 'center' }} value={lim} onChange={e => setLim(e.target.value.replace(/\D/g, ''))} onBlur={() => lim && set({ friendLimit: +lim })} />
        </div>
      </Section>

      <Section title={t('Privacy and automation')}>
        <Opt title={t('Appear offline while farming')} desc={t('Your friends see you as offline. Farming still works, but the in-game check is unavailable.')} on={!!st.invisible} onChange={b => set({ invisible: b })} />
        <Opt title={t('Watch for new free promotions')} desc={t('Checks hourly and notifies you (and adds them if automatic adding is on).')} on={!!st.promoWatch} onChange={b => set({ promoWatch: b })} />
        <Opt title={t('Auto-reply to messages')} desc={t('Replies once per hour to each friend who writes to you.')} on={!!st.autoReply} onChange={b => set({ autoReply: b })} />
        <div className="opt" style={{ cursor: 'default' }}>
          <input className="tin" type="text" style={{ width: '100%' }} defaultValue={st.replyText || ''} key={st.replyText || ''} placeholder={t('Reply message')} onBlur={e => e.target.value !== (st.replyText || '') && set({ replyText: e.target.value })} />
        </div>
      </Section>

      <Section title={t('Security')} narrow>
        <PinSettings t={t} hasPin={!!st.hasPin} send={send} />
      </Section>

      <Section title={t('Tools')} narrow>
        <div className="row">
          <button className="btn" onClick={onMini}>{t('Mini widget')}</button>
          <button className="btn" onClick={onTour}>{t('Show tour again')}</button>
          <button className="btn" onClick={() => send({ c: 'verify' })}>{t('Verify farming')}</button>
        </div>
        <div className="row" style={{ marginTop: 10 }}>
          <button className="btn" onClick={() => send({ c: 'backup', op: 'export' })}>{t('Export settings')}</button>
          <button className="btn" onClick={() => send({ c: 'backup', op: 'import' })}>{t('Import settings')}</button>
          <button className="btn" onClick={() => send({ c: 'diag' })}>{t('Copy diagnostics')}</button>
        </div>
        <div className="sub" style={{ marginTop: 10 }}>{t('Settings are saved to your Documents folder without passwords or login data.')}</div>
      </Section>

      <Section title={t('Accounts')} narrow>
        <div className="sub" style={{ marginBottom: 12 }}>{t('Every account farms at the same time with its own game list. Add as many as you like.')}</div>
        <div className="col">
          {(st.accounts || []).length === 0 && <div className="sub">{t('No saved accounts. Sign in with QR and it will appear here.')}</div>}
          {(st.accounts || []).map((a: any) => (
            <div key={a.account} className="accrow">
              <div style={{ flex: 1, minWidth: 0 }}>
                <div style={{ color: '#fff' }}>{a.account} {a.active && <span className="pillst2">{t('active')}</span>}</div>
                <div className="sub"><span className={'dot ' + a.status} />{a.status === 'playing' ? t('Playing') : a.status === 'ready' ? t('Ready') : a.status === 'connecting' ? t('Connecting…') : t('Offline')} · {t('{n} games', { n: a.games })}</div>
              </div>
              <div className="check" onClick={() => send({ c: 'accountFarm', name: a.account, on: !a.farm })}><div className={'sw' + (a.farm ? ' on' : '')} /><span>{t('Farm')}</span></div>
              {!a.active && <button className="btn" onClick={() => send({ c: 'switch', name: a.account })}>{t('Switch')}</button>}
              <button className="btn" style={{ color: '#ff8a80' }} onClick={() => send({ c: 'removeAccount', name: a.account })}>{t('Remove')}</button>
            </div>
          ))}
          <div className="row" style={{ marginBottom: 0 }}>
            <button className="btn blue" onClick={onAddAccount}>{t('Add account')}</button>
          </div>
        </div>
      </Section>

      <Section title={t('Game profiles')} narrow>
        <div className="sub" style={{ marginBottom: 10 }}>{t('Save the current selection under a name, then load it with one click (e.g. “Night”, “Cards”).')}</div>
        <div className="row">
          <input type="text" style={{ flex: 1, width: 'auto' }} placeholder={t('Profile name')} value={pname} onChange={e => setPname(e.target.value)} />
          <button className="btn blue" disabled={!pname.trim()} onClick={() => { send({ c: 'profile', op: 'save', name: pname }); setPname(''); }}>{t('Save')}</button>
        </div>
        <div className="col">
          {(st.profiles || []).map((p: any) => (
            <div key={p.name} className="row" style={{ marginBottom: 0 }}>
              <div style={{ flex: 1, color: '#fff' }}>{p.name} <span className="sub">· {t('{n} games', { n: p.games.length })}</span></div>
              <button className="btn" onClick={() => send({ c: 'profile', op: 'load', name: p.name })}>{t('Load')}</button>
              <button className="btn" style={{ color: '#ff8a80' }} onClick={() => send({ c: 'profile', op: 'del', name: p.name })}>{t('Delete')}</button>
            </div>
          ))}
        </div>
      </Section>

      <Section title={t('Statistics and card inventory')} narrow>
        <div className="row">
          <div><div className="sub">{t('Today')}</div><div className="ot" style={{ fontSize: 20 }}>{hrs(stats.today)} {t('game-hours')}</div></div>
          <div><div className="sub">{t('Last 7 days')}</div><div className="ot" style={{ fontSize: 20 }}>{hrs(stats.week)} {t('game-hours')}</div></div>
          <div style={{ flex: 1 }} />
          <button className="btn" onClick={() => send({ c: 'inventory' })}>{t('Scan card inventory')}</button>
        </div>
        {inv && (
          <div style={{ marginTop: 6 }}>
            <div className="ot" style={{ marginBottom: 8 }}>{t('{n} cards in inventory', { n: inv.total })}</div>
            <div className="invgrid">
              {inv.games.slice(0, 12).map(g => (
                <motion.div key={g.id} className="invi" initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }}>
                  <img src={art(g.id)} alt="" /><span>{t('{n} cards', { n: g.count })}</span>
                </motion.div>
              ))}
            </div>
          </div>
        )}
      </Section>

      <Section title={t('Appearance and language')} narrow>
        <div className="row">
          <div className="sub">{t('Accent color')}</div>
          {ACCENTS.map(c => (
            <button key={c} className={'sw-c' + (accent === c ? ' on' : '')} style={{ background: c }} onClick={() => setAccent(c)} aria-label={c} />
          ))}
        </div>
        <div className="sub" style={{ margin: '6px 0 10px' }}>{t('Language')}</div>
        <div className="langs">
          {LANGS.map(l => (
            <button key={l.code} className={'lang' + (lang === l.code ? ' on' : '')} onClick={() => setLang(l.code)}>{l.name}</button>
          ))}
        </div>
      </Section>

      <div style={{ maxWidth: 760 }}>
        <button className="btn" style={{ color: '#ff8a80' }} onClick={quit}>{t('Quit app')}</button>
      </div>
    </>
  );
}
