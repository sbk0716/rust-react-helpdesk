import type { ReactNode } from 'react'
import { Header } from './Header'
import './Layout.css'

export function Layout({ children }: { children: ReactNode }) {
  return (
    <div className="layout">
      <Header />
      <main className="layout-main">{children}</main>
    </div>
  )
}
