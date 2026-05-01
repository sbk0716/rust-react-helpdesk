import { Link, useLocation } from 'react-router-dom'
import { ThemeToggle } from '../ui/ThemeToggle'
import './Header.css'

export function Header() {
  const location = useLocation()

  const navItems = [
    { path: '/', label: 'ダッシュボード' },
    { path: '/tickets', label: 'チケット' },
    { path: '/categories', label: 'カテゴリ' },
  ]

  return (
    <header className="header">
      <div className="header-left">
        <Link to="/" className="header-title">
          ヘルプデスク
        </Link>
        <nav className="header-nav">
          {navItems.map((item) => (
            <Link
              key={item.path}
              to={item.path}
              className={`nav-link ${location.pathname === item.path ? 'active' : ''}`}
            >
              {item.label}
            </Link>
          ))}
        </nav>
      </div>
      <ThemeToggle />
    </header>
  )
}
