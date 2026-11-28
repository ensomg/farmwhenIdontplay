'use client';
import { useEffect, useRef, useState } from 'react';
import { motion, AnimatePresence } from 'motion/react';

/** Open/close state that closes on outside click and Escape. */
function usePop() {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const down = (e: MouseEvent) => { if (ref.current && !ref.current.contains(e.target as Node)) setOpen(false); };
    const key = (e: KeyboardEvent) => { if (e.key === 'Escape') setOpen(false); };
    document.addEventListener('mousedown', down);
    document.addEventListener('keydown', key);
    return () => { document.removeEventListener('mousedown', down); document.removeEventListener('keydown', key); };
  }, [open]);
  return { open, setOpen, ref };
}

const Chevron = () => <svg viewBox="0 0 24 24"><path d="M6 9l6 6 6-6" strokeLinecap="round" strokeLinejoin="round" /></svg>;
const Clock = () => <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9" /><path d="M12 7v5l3 2" strokeLinecap="round" strokeLinejoin="round" /></svg>;
const Check = () => <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" strokeWidth="3" strokeLinecap="round" strokeLinejoin="round"><path d="M5 12l5 5L20 7" /></svg>;

const pop = {
  initial: { opacity: 0, y: -6, scale: 0.98 },
  animate: { opacity: 1, y: 0, scale: 1 },
  exit: { opacity: 0, y: -6, scale: 0.98 },
  transition: { duration: 0.16, ease: [0.22, 1, 0.36, 1] as any },
};

export type Option<T extends string | number> = { value: T; label: string };

/** Themed replacement for <select>: dark glass list, no white native popup. */
export function Dropdown<T extends string | number>({ value, options, onChange, placeholder, width }: {
  value: T; options: Option<T>[]; onChange: (v: T) => void; placeholder?: string; width?: number | string;
}) {
  const { open, setOpen, ref } = usePop();
  const cur = options.find(o => o.value === value);
  return (
    <div className={'dd' + (open ? ' open' : '')} ref={ref} style={width ? { width } : undefined}>
      <button type="button" className="dd-btn" aria-haspopup="listbox" aria-expanded={open} onClick={() => setOpen(o => !o)}
        onKeyDown={e => { if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); setOpen(true); } }}>
        <span>{cur ? cur.label : placeholder ?? ''}</span><Chevron />
      </button>
      <AnimatePresence>
        {open && (
          <motion.div className="dd-pop" role="listbox" {...pop}>
            {options.length === 0 && <div className="dd-empty">—</div>}
            {options.map(o => (
              <button key={String(o.value)} type="button" role="option" aria-selected={o.value === value}
                className={'dd-opt' + (o.value === value ? ' on' : '')} onClick={() => { onChange(o.value); setOpen(false); }}>
                <span>{o.label}</span>{o.value === value && <Check />}
              </button>
            ))}
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

const two = (n: number) => String(n).padStart(2, '0');

/** Themed replacement for <input type="time">. Value is minutes since midnight. */
export function TimeField({ value, onChange }: { value: number; onChange: (minutes: number) => void }) {
  const { open, setOpen, ref } = usePop();
  // keep an optimistic local copy so picking hour then minute works before the host echoes the new value
  const [local, setLocal] = useState(value);
  useEffect(() => setLocal(value), [value]);
  const set = (v: number) => { setLocal(v); onChange(v); };
  const h = Math.floor(local / 60) % 24;
  const m = local % 60;
  const hRef = useRef<HTMLButtonElement>(null);
  const mRef = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (!open) return;
    hRef.current?.scrollIntoView({ block: 'center' });
    mRef.current?.scrollIntoView({ block: 'center' });
  }, [open]);
  return (
    <div className={'dd tf' + (open ? ' open' : '')} ref={ref}>
      <button type="button" className="dd-btn" aria-haspopup="dialog" aria-expanded={open} onClick={() => setOpen(o => !o)}>
        <span className="tf-val">{two(h)}:{two(m)}</span><Clock />
      </button>
      <AnimatePresence>
        {open && (
          <motion.div className="dd-pop tf-pop" role="dialog" {...pop}>
            <div className="tf-col" aria-label="hours">
              {Array.from({ length: 24 }, (_, i) => (
                <button key={i} type="button" ref={i === h ? hRef : undefined} className={'tf-item' + (i === h ? ' on' : '')} onClick={() => set(i * 60 + m)}>{two(i)}</button>
              ))}
            </div>
            <div className="tf-col" aria-label="minutes">
              {Array.from({ length: 60 }, (_, i) => (
                <button key={i} type="button" ref={i === m ? mRef : undefined} className={'tf-item' + (i === m ? ' on' : '')} onClick={() => set(h * 60 + i)}>{two(i)}</button>
              ))}
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
