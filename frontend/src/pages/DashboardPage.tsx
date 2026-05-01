import { useEffect, useState } from 'react'
import { Link } from 'react-router-dom'
import { api } from '../api/client'
import { Badge } from '../components/ui/Badge'
import type { DashboardStats } from '../types'
import { STATUS_LABELS, STATUS_COLORS, PRIORITY_LABELS, PRIORITY_COLORS } from '../types'
import './DashboardPage.css'

export function DashboardPage() {
  const [stats, setStats] = useState<DashboardStats | null>(null)
  const [loading, setLoading] = useState(true)

  useEffect(() => {
    api.getDashboardStats().then(setStats).finally(() => setLoading(false))
  }, [])

  if (loading) return <p>読み込み中...</p>
  if (!stats) return <p>データの取得に失敗しました</p>

  return (
    <div className="dashboard">
      <h1>ダッシュボード</h1>

      <div className="stat-cards">
        <div className="stat-card">
          <div className="stat-value">{stats.total_tickets}</div>
          <div className="stat-label">全チケット</div>
        </div>
        {(Object.keys(STATUS_LABELS) as Array<keyof typeof STATUS_LABELS>).map((status) => (
          <div key={status} className="stat-card">
            <div className="stat-value">{stats.by_status[status]}</div>
            <div className="stat-label">
              <Badge label={STATUS_LABELS[status]} color={STATUS_COLORS[status]} />
            </div>
          </div>
        ))}
      </div>

      <div className="dashboard-grid">
        <section className="dashboard-section">
          <h2>優先度別</h2>
          <table>
            <tbody>
              {(Object.keys(PRIORITY_LABELS) as Array<keyof typeof PRIORITY_LABELS>).map((p) => (
                <tr key={p}>
                  <td>
                    <Badge label={PRIORITY_LABELS[p]} color={PRIORITY_COLORS[p]} />
                  </td>
                  <td>{stats.by_priority[p]} 件</td>
                </tr>
              ))}
            </tbody>
          </table>
        </section>

        <section className="dashboard-section">
          <h2>カテゴリ別</h2>
          <table>
            <tbody>
              {stats.by_category.map((c) => (
                <tr key={c.category_id ?? 'none'}>
                  <td>{c.category_name}</td>
                  <td>{c.count} 件</td>
                </tr>
              ))}
            </tbody>
          </table>
        </section>
      </div>

      <section className="dashboard-section">
        <h2>最近のチケット</h2>
        <table>
          <thead>
            <tr>
              <th>タイトル</th>
              <th>ステータス</th>
              <th>優先度</th>
              <th>作成日時</th>
            </tr>
          </thead>
          <tbody>
            {stats.recent_tickets.map((t) => (
              <tr key={t.id}>
                <td>
                  <Link to={`/tickets/${t.id}`}>{t.title}</Link>
                </td>
                <td>
                  <Badge label={STATUS_LABELS[t.status]} color={STATUS_COLORS[t.status]} />
                </td>
                <td>
                  <Badge label={PRIORITY_LABELS[t.priority]} color={PRIORITY_COLORS[t.priority]} />
                </td>
                <td>{new Date(t.created_at).toLocaleString('ja-JP')}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </section>
    </div>
  )
}
