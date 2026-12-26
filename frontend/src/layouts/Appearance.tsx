import { useEffect, useRef, useState } from 'react'

export function Theme() {
  const panel = useRef<HTMLDetailsElement>(null)
  const [theme, setTheme] = useState(() => localStorage.getItem('theme') ?? 'system')
  const [clarity, setClarity] = useState(() => Number(localStorage.getItem('clarity') ?? 54))
  const [solid, setSolid] = useState(() => localStorage.getItem('solid') === 'true')

  useEffect(() => {
    const media = matchMedia('(prefers-color-scheme: dark)')
    const apply = () => {
      const dark = theme === 'system' ? media.matches : theme === 'dark'
      document.documentElement.classList.toggle('dark', dark)
      document.documentElement.classList.toggle('light', !dark)
    }
    apply()
    localStorage.setItem('theme', theme)
    media.addEventListener('change', apply)
    return () => media.removeEventListener('change', apply)
  }, [theme])

  useEffect(() => {
    const root = document.documentElement
    root.dataset.solid = String(solid)
    root.style.setProperty('--glass-fill', (100 - clarity) + '%')
    localStorage.setItem('clarity', String(clarity))
    localStorage.setItem('solid', String(solid))
  }, [solid, clarity])

  useEffect(() => {
    const outside = (event: Event) => {
      const menu = panel.current
      if (menu?.open && event.target instanceof Node && !menu.contains(event.target)) menu.open = false
    }
    document.addEventListener('pointerdown', outside)
    document.addEventListener('focusin', outside)
    return () => {
      document.removeEventListener('pointerdown', outside)
      document.removeEventListener('focusin', outside)
    }
  }, [])

  return <details className="appearance" ref={panel} onKeyDown={event => {
    if (event.key === 'Escape') {
      event.currentTarget.open = false
      event.currentTarget.querySelector('summary')?.focus()
    }
  }}>
    <summary aria-label="显示设置" title="显示设置">
      <svg width="20" height="20" viewBox="0 0 24 24" stroke="currentColor" fill="none" strokeWidth="1.7" aria-hidden="true">
        <circle cx="12" cy="12" r="9"/><path fill="currentColor" d="M12 3a9 9 0 0 0 0 18Z"/>
      </svg>
    </summary>
    <div className="preferences">
      <label>外观<select aria-label="外观" value={theme} onChange={e => setTheme(e.target.value)}>
        <option value="system">跟随系统</option><option value="light">浅色</option><option value="dark">深色</option>
      </select></label>
      <label>通透度<input type="range" min="0" max="80" disabled={solid} value={clarity}
        onChange={e => setClarity(e.target.valueAsNumber)}/></label>
      <label>降低透明度<input type="checkbox" checked={solid} onChange={e => setSolid(e.target.checked)}/></label>
    </div>
  </details>
}

export function Daylight() {
  useEffect(() => {
    const reduced = matchMedia('(prefers-reduced-motion: reduce)')
    function illuminate(event: PointerEvent) {
      if (reduced.matches || !(event.target instanceof Element)) return
      const control = event.target.closest<HTMLElement>('.button:not(:disabled),nav a,.appearance summary')
      if (!control) return
      const rect = control.getBoundingClientRect()
      control.style.setProperty('--mx', (event.clientX - rect.left) + 'px')
      control.style.setProperty('--my', (event.clientY - rect.top) + 'px')
    }
    document.addEventListener('pointermove', illuminate)
    document.addEventListener('pointerdown', illuminate)
    return () => {
      document.removeEventListener('pointermove', illuminate)
      document.removeEventListener('pointerdown', illuminate)
    }
  }, [])
  return <svg className="grain" aria-hidden="true" width="100%" height="100%">
    <defs>
      <filter id="paper"><feTurbulence type="fractalNoise" baseFrequency=".86" stitchTiles="stitch"/></filter>
      <pattern id="tile" patternUnits="userSpaceOnUse" width="128" height="128">
        <rect width="128" height="128" filter="url(#paper)"/>
      </pattern>
    </defs>
    <rect width="100%" height="100%" fill="url(#tile)"/>
  </svg>
}
