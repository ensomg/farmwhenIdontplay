'use client';
import { useEffect, useRef, useState } from 'react';
import { motion, AnimatePresence } from 'motion/react';
import './Lock.css';

type T = (s: string, p?: Record<string, string | number>) => string;
const MAX = 8;

export function LockScreen(props: { t: T; onSubmit: (pin: string) => void; error: boolean; busy?: boolean }) {
  const { t, onSubmit, error, busy } = props;
  const [pin, setPin] = useState('');
  const [shake, setShake] = useState(0);
  const [showErr, setShowErr] = useState(false);
  const ref = useRef({ pin, busy, onSubmit });
  ref.current = { pin, busy, onSubmit };

  useEffect(() => {
    if (error) {
      setShake((n) => n + 1);
      setShowErr(true);
      setPin('');
    }
  }, [error]);

  const add = (d: string) => {
    if (ref.current.busy) return;
    setShowErr(false);
    setPin((p) => (p.length < MAX ? p + d : p));
  };
  const back = () => { if (!ref.current.busy) setPin((p) => p.slice(0, -1)); };
  const go = () => {
    const { pin: p, busy: b, onSubmit: s } = ref.current;
    if (!b && p.length >= 4) s(p);
  };

  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      if (/^[0-9]$/.test(e.key)) add(e.key);
      else if (e.key === 'Backspace') back();
      else if (e.key === 'Enter') go();
      else return;
      e.preventDefault();
    };
    window.addEventListener('keydown', h);
    return () => window.removeEventListener('keydown', h);
  }, []);

  const slots = Math.max(4, pin.length);
  const keys = ['1', '2', '3', '4', '5', '6', '7', '8', '9'];
  return (
    <motion.div className="lk" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }}>
      <div className="card lk-box">
        <div className="lk-title">{t('Enter your PIN')}</div>
        <motion.div
          key={shake}
          className="lk-dots"
          animate={shake ? { x: [0, -12, 12, -8, 8, -4, 4, 0] } : { x: 0 }}
          transition={{ duration: 0.45 }}
        >
          {Array.from({ length: slots }, (_, i) => (
            <span key={i} className={'lk-dot' + (i < pin.length ? ' on' : '')} />
          ))}
        </motion.div>
        <div className="lk-err">
          <AnimatePresence>
            {showErr && (
              <motion.span initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }}>
                {t('Wrong PIN')}
              </motion.span>
            )}
          </AnimatePresence>
        </div>
        <div className="lk-pad">
          {keys.map((k) => (
            <button key={k} className="lk-k" disabled={busy} onClick={() => add(k)}>{k}</button>
          ))}
          <button className="lk-k" disabled={busy} onClick={back} aria-label={t('Backspace')}>⌫</button>
          <button className="lk-k" disabled={busy} onClick={() => add('0')}>0</button>
          <button className="lk-k ok" disabled={busy || pin.length < 4} onClick={go} aria-label={t('Unlock')}>✓</button>
        </div>
      </div>
    </motion.div>
  );
}

export function PinSettings(props: { t: T; hasPin: boolean; send: (o: any) => void }) {
  const { t, hasPin, send } = props;
  const [old, setOld] = useState('');
  const [pin, setPin] = useState('');
  const [rep, setRep] = useState('');
  const [touched, setTouched] = useState(false);
  const d = (v: string) => v.replace(/\D/g, '').slice(0, MAX);
  const lenOk = pin.length >= 4 && pin.length <= MAX;
  const match = pin === rep;
  const reset = () => { setOld(''); setPin(''); setRep(''); setTouched(false); };
  const msg = !touched ? '' : !lenOk ? t('PIN must be 4–8 digits') : !match ? t('PINs do not match') : '';

  const set = () => {
    setTouched(true);
    if (!lenOk || !match) return;
    if (hasPin) {
      if (old.length < 4) return;
      send({ c: 'pin', op: 'set', old, pin });
    } else send({ c: 'pin', op: 'set', pin });
    reset();
  };
  const remove = () => {
    if (old.length < 4) { setTouched(true); return; }
    send({ c: 'pin', op: 'remove', old });
    reset();
  };

  return (
    <div className="card ps">
      {hasPin && (
        <input className="tin" type="password" inputMode="numeric" autoComplete="off" value={old}
          placeholder={t('Current PIN')} onChange={(e) => setOld(d(e.target.value))} />
      )}
      <input className="tin" type="password" inputMode="numeric" autoComplete="off" value={pin}
        placeholder={t('New PIN')} onChange={(e) => setPin(d(e.target.value))} />
      <input className="tin" type="password" inputMode="numeric" autoComplete="off" value={rep}
        placeholder={t('Repeat PIN')} onChange={(e) => setRep(d(e.target.value))}
        onKeyDown={(e) => { if (e.key === 'Enter') set(); }} />
      <div className="ps-msg">{msg}</div>
      <div className="ps-row">
        <button className="btn blue" onClick={set}>{hasPin ? t('Change PIN') : t('Set PIN')}</button>
        {hasPin && <button className="btn" onClick={remove}>{t('Remove PIN')}</button>}
      </div>
    </div>
  );
}
