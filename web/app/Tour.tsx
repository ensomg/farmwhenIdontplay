'use client';
import { useEffect, useState } from 'react';
import { motion, AnimatePresence } from 'motion/react';
import './Tour.css';

type T = (s: string, p?: Record<string, string | number>) => string;

export function Tour({ t, onDone }: { t: T; onDone: () => void }) {
  const [i, setI] = useState(0);
  const [dir, setDir] = useState(1);
  const steps = [
    { title: t('Welcome to farmwhenIdontplay'), body: t('Farm Steam playtime hours and trading cards in the background while you do something else.') },
    { title: t('Pick your games'), body: t('In Library, choose up to {max} games. They all run at once and nothing is actually launched.', { max: 32 }) },
    { title: t('Start and Always on'), body: t('Start begins farming. Always on runs with Windows in the tray so farming never stops.') },
    { title: t('Pauses automatically'), body: t('Farming pauses when a real game starts. In Always on it keeps farming even when the Steam window is in focus.') },
    { title: t('Make it yours'), body: t('In Settings you can set a schedule, notifications, languages and a PIN lock.') },
  ];
  const last = i === steps.length - 1;
  const go = (d: number) => {
    const n = i + d;
    if (n < 0) return;
    if (n >= steps.length) { onDone(); return; }
    setDir(d); setI(n);
  };

  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onDone();
      else if (e.key === 'ArrowRight') go(document.dir === 'rtl' ? -1 : 1);
      else if (e.key === 'ArrowLeft') go(document.dir === 'rtl' ? 1 : -1);
    };
    window.addEventListener('keydown', h);
    return () => window.removeEventListener('keydown', h);
  });

  const s = steps[i];
  return (
    <div className="tour-back" role="dialog" aria-modal="true">
      <div className="card tour-card">
        <div className="lbl">{i + 1} / {steps.length}</div>
        <div className="tour-body">
          <AnimatePresence mode="wait" initial={false} custom={dir}>
            <motion.div
              key={i}
              custom={dir}
              initial={{ opacity: 0, x: dir * 32 }}
              animate={{ opacity: 1, x: 0 }}
              exit={{ opacity: 0, x: dir * -32 }}
              transition={{ duration: 0.22 }}
            >
              <h2>{s.title}</h2>
              <p>{s.body}</p>
            </motion.div>
          </AnimatePresence>
        </div>
        <div className="tour-dots">
          {steps.map((_, k) => <span key={k} className={'tour-dot' + (k === i ? ' on' : '')} />)}
        </div>
        <div className="tour-actions">
          {!last && <button className="btn" onClick={onDone}>{t('Skip')}</button>}
          <span className="grow" />
          {i > 0 && <button className="btn" onClick={() => go(-1)}>{t('Back')}</button>}
          <button className="btn blue" onClick={() => go(1)}>{last ? t('Done') : t('Next')}</button>
        </div>
      </div>
    </div>
  );
}
