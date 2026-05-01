import { useTheme } from '../../hooks/useTheme'
import './ThemeToggle.css'

export function ThemeToggle() {
  const { theme, toggleTheme } = useTheme()

  return (
    <button className="theme-toggle" onClick={toggleTheme} title="テーマ切り替え">
      {theme === 'light' ? '🌙' : '☀️'}
    </button>
  )
}
