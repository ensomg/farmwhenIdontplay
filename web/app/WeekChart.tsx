'use client';
import { useState } from 'react';
import { motion } from 'motion/react';
import './WeekChart.css';

export type DayPoint = { label: string; secs: number };

export function WeekChart(props: {
  days: DayPoint[];
  t: (s: string, p?: Record<string, string | number>) => string;
}) {
  const { days, t } = props;
  const [hover, setHover] = useState<number | null>(null);
  const hours = days.map((d) => Math.max(0, d.secs) / 3600);
  const total = hours.reduce((a, b) => a + b, 0);
  const max = Math.max(...hours, 0);
  const empty = max <= 0;
  const last = days.length - 1;
  // headroom so the tallest bar does not touch the top
  const scale = empty ? 1 : max * 1.1;

  return (
    <div className="wc" style={{ direction: 'ltr' }}>
      <div className="wc-head">
        <span className="wc-title">{t('Last 7 days')}</span>
        <span className="wc-total">{t('{n} game-hours', { n: total.toFixed(1) })}</span>
      </div>
      <div className="wc-plot">
        {[0.25, 0.5, 0.75].map((f) => (
          <div key={f} className="wc-grid" style={{ bottom: `${f * 100}%` }} />
        ))}
        <div className="wc-base" />
        {empty ? (
          <div className="wc-empty">{t('No data yet')}</div>
        ) : (
          <div className="wc-cols">
            {hours.map((h, i) => (
              <div
                key={i}
                className="wc-col"
                onMouseEnter={() => setHover(i)}
                onMouseLeave={() => setHover(null)}
              >
                {hover === i && (
                  <div className="wc-tip" style={{ bottom: `calc(${(h / scale) * 100}% + 4px)` }}>
                    {t('{h} game-hours', { h: h.toFixed(1) })}
                  </div>
                )}
                <motion.div
                  className={'wc-bar' + (i === last ? ' hi' : '')}
                  initial={{ height: 0 }}
                  animate={{ height: `${Math.max(h > 0 ? 2 : 0, (h / scale) * 100)}%` }}
                  transition={{ type: 'spring', stiffness: 170, damping: 20, delay: i * 0.03 }}
                />
              </div>
            ))}
          </div>
        )}
      </div>
      <div className="wc-labels">
        {days.map((d, i) => (
          <span key={i} className={i === last ? 'hi' : ''}>
            {d.label}
          </span>
        ))}
      </div>
    </div>
  );
}
