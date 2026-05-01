import { useEffect, useState } from 'react'
import { Link } from 'react-router-dom'
import { api } from '../api/client'
import { Badge } from '../components/ui/Badge'
import { Button } from '../components/ui/Button'
import { Modal } from '../components/ui/Modal'
import type { Category, PaginatedResponse, Ticket, TicketStatus, TicketPriority } from '../types'
import { STATUS_LABELS, STATUS_COLORS, PRIORITY_LABELS, PRIORITY_COLORS } from '../types'
import './TicketListPage.css'

export function TicketListPage() {
  const [data, setData] = useState<PaginatedResponse<Ticket> | null>(null)
  const [categories, setCategories] = useState<Category[]>([])
  const [loading, setLoading] = useState(true)
  const [page, setPage] = useState(1)
  const [statusFilter, setStatusFilter] = useState('')
  const [priorityFilter, setPriorityFilter] = useState('')
  const [categoryFilter, setCategoryFilter] = useState('')
  const [search, setSearch] = useState('')
  const [showCreate, setShowCreate] = useState(false)
  const [newTitle, setNewTitle] = useState('')
  const [newDesc, setNewDesc] = useState('')
  const [newPriority, setNewPriority] = useState<TicketPriority>('medium')
  const [newCategoryId, setNewCategoryId] = useState('')

  const fetchTickets = () => {
    setLoading(true)
    const params = new URLSearchParams()
    params.set('page', String(page))
    params.set('per_page', '20')
    if (statusFilter) params.set('status', statusFilter)
    if (priorityFilter) params.set('priority', priorityFilter)
    if (categoryFilter) params.set('category_id', categoryFilter)
    if (search) params.set('search', search)
    api.getTickets(params).then(setData).finally(() => setLoading(false))
  }

  useEffect(() => { fetchTickets() }, [page, statusFilter, priorityFilter, categoryFilter])
  useEffect(() => { api.getCategories().then(setCategories) }, [])

  const handleSearch = (e: React.FormEvent) => {
    e.preventDefault()
    setPage(1)
    fetchTickets()
  }

  const handleCreate = async () => {
    if (!newTitle.trim()) return
    await api.createTicket({
      title: newTitle,
      description: newDesc || undefined,
      priority: newPriority,
      category_id: newCategoryId || undefined,
    })
    setShowCreate(false)
    setNewTitle('')
    setNewDesc('')
    setNewPriority('medium')
    setNewCategoryId('')
    fetchTickets()
  }

  return (
    <div className="ticket-list-page">
      <div className="page-header">
        <h1>チケット一覧</h1>
        <Button onClick={() => setShowCreate(true)}>新規作成</Button>
      </div>

      <div className="filters">
        <select value={statusFilter} onChange={(e) => { setStatusFilter(e.target.value); setPage(1) }}>
          <option value="">全ステータス</option>
          {(Object.keys(STATUS_LABELS) as TicketStatus[]).map((s) => (
            <option key={s} value={s}>{STATUS_LABELS[s]}</option>
          ))}
        </select>
        <select value={priorityFilter} onChange={(e) => { setPriorityFilter(e.target.value); setPage(1) }}>
          <option value="">全優先度</option>
          {(Object.keys(PRIORITY_LABELS) as TicketPriority[]).map((p) => (
            <option key={p} value={p}>{PRIORITY_LABELS[p]}</option>
          ))}
        </select>
        <select value={categoryFilter} onChange={(e) => { setCategoryFilter(e.target.value); setPage(1) }}>
          <option value="">全カテゴリ</option>
          {categories.map((c) => (
            <option key={c.id} value={c.id}>{c.name}</option>
          ))}
        </select>
        <form onSubmit={handleSearch} className="search-form">
          <input
            type="text"
            placeholder="検索..."
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />
          <Button variant="secondary" type="submit">検索</Button>
        </form>
      </div>

      {loading ? (
        <p>読み込み中...</p>
      ) : data && data.data.length > 0 ? (
        <>
          <table>
            <thead>
              <tr>
                <th>タイトル</th>
                <th>ステータス</th>
                <th>優先度</th>
                <th>カテゴリ</th>
                <th>作成日時</th>
              </tr>
            </thead>
            <tbody>
              {data.data.map((t) => (
                <tr key={t.id}>
                  <td><Link to={`/tickets/${t.id}`}>{t.title}</Link></td>
                  <td><Badge label={STATUS_LABELS[t.status]} color={STATUS_COLORS[t.status]} /></td>
                  <td><Badge label={PRIORITY_LABELS[t.priority]} color={PRIORITY_COLORS[t.priority]} /></td>
                  <td>{t.category?.name ?? '—'}</td>
                  <td>{new Date(t.created_at).toLocaleString('ja-JP')}</td>
                </tr>
              ))}
            </tbody>
          </table>
          <div className="pagination">
            <Button variant="secondary" size="sm" disabled={page <= 1} onClick={() => setPage(page - 1)}>前へ</Button>
            <span>{page} / {data.total_pages} ページ（全 {data.total} 件）</span>
            <Button variant="secondary" size="sm" disabled={page >= data.total_pages} onClick={() => setPage(page + 1)}>次へ</Button>
          </div>
        </>
      ) : (
        <p className="empty">チケットがありません</p>
      )}

      <Modal open={showCreate} onClose={() => setShowCreate(false)} title="チケット作成">
        <div className="form-group">
          <label>タイトル *</label>
          <input type="text" value={newTitle} onChange={(e) => setNewTitle(e.target.value)} />
        </div>
        <div className="form-group">
          <label>説明</label>
          <textarea rows={3} value={newDesc} onChange={(e) => setNewDesc(e.target.value)} />
        </div>
        <div className="form-row">
          <div className="form-group">
            <label>優先度</label>
            <select value={newPriority} onChange={(e) => setNewPriority(e.target.value as TicketPriority)}>
              {(Object.keys(PRIORITY_LABELS) as TicketPriority[]).map((p) => (
                <option key={p} value={p}>{PRIORITY_LABELS[p]}</option>
              ))}
            </select>
          </div>
          <div className="form-group">
            <label>カテゴリ</label>
            <select value={newCategoryId} onChange={(e) => setNewCategoryId(e.target.value)}>
              <option value="">なし</option>
              {categories.map((c) => (
                <option key={c.id} value={c.id}>{c.name}</option>
              ))}
            </select>
          </div>
        </div>
        <div className="form-actions">
          <Button variant="secondary" onClick={() => setShowCreate(false)}>キャンセル</Button>
          <Button onClick={handleCreate} disabled={!newTitle.trim()}>作成</Button>
        </div>
      </Modal>
    </div>
  )
}
