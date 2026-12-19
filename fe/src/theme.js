import { useEffect, useState } from 'preact/hooks'

export function useTheme () {
  const [theme, setTheme] = useState(() => {
    try { return localStorage.getItem('zsa-vote-theme') === 'dark' ? 'dark' : 'light' } catch { return 'light' }
  })
  useEffect(() => {
    document.documentElement.dataset.theme = theme
    try { localStorage.setItem('zsa-vote-theme', theme) } catch {}
  }, [theme])
  return { theme, toggleTheme: () => setTheme(value => value === 'light' ? 'dark' : 'light') }
}
