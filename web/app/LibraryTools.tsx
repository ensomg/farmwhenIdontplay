'use client'
import './LibraryTools.css'
import { Dropdown } from './ui';

export type Game = { id: number; name: string; min: number }
export type View = { filter: 'all' | 'sel' | 'unplayed' | 'cards'; sort: 'name' | 'most' | 'least' }
export const defaultView: View = { filter: 'all', sort: 'name' }

export function viewGames(games: Game[], view: View, sel: Set<number>, cardIds: number[], q: string): Game[] {
  const needle = q.trim().toLowerCase()
  const cards = new Set(cardIds)
  const out = games.filter(g => {
    if (needle && !g.name.toLowerCase().includes(needle)) return false
    if (view.filter === 'sel') return sel.has(g.id)
    if (view.filter === 'unplayed') return g.min === 0
    if (view.filter === 'cards') return cards.has(g.id)
    return true
  })
  if (view.sort === 'most') out.sort((a, b) => b.min - a.min)
  else if (view.sort === 'least') out.sort((a, b) => a.min - b.min)
  else out.sort((a, b) => a.name.localeCompare(b.name))
  return out
}

export function LibraryTools(props: {
  view: View
  setView: (v: View) => void
  shown: Game[]
  sel: Set<number>
  cap: number
  onSelect: (ids: number[]) => void
  t: (s: string, p?: Record<string, string | number>) => string
}) {
  const { view, setView, shown, sel, cap, onSelect, t } = props

  const filters: { k: View['filter']; label: string }[] = [
    { k: 'all', label: t('All') },
    { k: 'sel', label: t('Selected') },
    { k: 'unplayed', label: t('Never played') },
    { k: 'cards', label: t('Has card drops') },
  ]

  const firstIds = shown.slice(0, cap).map(g => g.id)
  const addIds = (() => {
    const next = new Set(sel)
    for (const g of shown) {
      if (next.size >= cap) break
      next.add(g.id)
    }
    return [...next]
  })()
  const sameAsSel = (ids: number[]) => ids.length === sel.size && ids.every(i => sel.has(i))

  return (
    <div className="lt">
      <div className="seg" role="group">
        {filters.map(f => (
          <button
            key={f.k}
            type="button"
            className={view.filter === f.k ? 'on' : ''}
            aria-pressed={view.filter === f.k}
            onClick={() => setView({ ...view, filter: f.k })}
          >
            {f.label}
          </button>
        ))}
      </div>
      <Dropdown
        value={view.sort}
        onChange={v => setView({ ...view, sort: v as View['sort'] })}
        options={[
          { value: 'name', label: t('Name') },
          { value: 'most', label: t('Most played') },
          { value: 'least', label: t('Least played') },
        ]}
      />
      <div className="lt-act">
        <button type="button" className="btn" disabled={!firstIds.length || sameAsSel(firstIds)} onClick={() => onSelect(firstIds)}>
          {t('Select first {n}', { n: cap })}
        </button>
        <button type="button" className="btn" disabled={sameAsSel(addIds)} onClick={() => onSelect(addIds)}>
          {t('Add all shown')}
        </button>
        <button type="button" className="btn" disabled={sel.size === 0} onClick={() => onSelect([])}>
          {t('Clear selection')}
        </button>
      </div>
    </div>
  )
}
