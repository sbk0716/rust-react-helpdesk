import { useEffect, useState } from 'react'
import { useParams, useNavigate } from 'react-router-dom'
import { api } from '../api/client'
import { Badge } from '../components/ui/Badge'
import { Button } from '../components/ui/Button'
import { FileUpload } from '../components/ui/FileUpload'
import { Modal } from '../components/ui/Modal'
import type { Category, TicketDetail, TicketStatus, TicketPriority } from '../types'
import { STATUS_LABELS, STATUS_COLORS, PRIORITY_LABELS, PRIORITY_COLORS } from '../types'
import './TicketDetailPage.css'

export function TicketDetailPage() {
  const { id } = useParams<{ id: string }>()
  const navigate = useNavigate()
  const [ticket, setTicket] = useState<TicketDetail | null>(null)
  const [categories, setCategories] = useState<Category[]>([])
  const [loading, setLoading] = useState(true)
  const [commentBody, setCommentBody] = useState('')
  const [showEdit, setShowEdit] = useState(false)
  const [editTitle, setEditTitle] = useState('')
  const [editDesc, setEditDesc] = useState('')
  const [editStatus, setEditStatus] = useState<TicketStatus>('open')
  const [editPriority, setEditPriority] = useState<TicketPriority>('medium')
  const [editCategoryId, setEditCategoryId] = useState('')
  const [uploading, setUploading] = useState(false)

  const fetchTicket = () => {
    if (!id) return
    setLoading(true)
    api.getTicket(id).then(setTicket).finally(() => setLoading(false))
  }

  useEffect(() => { fetchTicket() }, [id])
  useEffect(() => { api.getCategories().then(setCategories) }, [])

  const openEdit = () => {
    if (!ticket) return
    setEditTitle(ticket.title)
    setEditDesc(ticket.description ?? '')
    setEditStatus(ticket.status)
    setEditPriority(ticket.priority)
    setEditCategoryId(ticket.category_id ?? '')
    setShowEdit(true)
  }

  const handleUpdate = async () => {
    if (!id) return
    await api.updateTicket(id, {
      title: editTitle,
      description: editDesc || undefined,
      status: editStatus,
      priority: editPriority,
      category_id: editCategoryId || null,
    })
    setShowEdit(false)
    fetchTicket()
  }

  const handleDelete = async () => {
    if (!id || !confirm('このチケットを削除しますか？')) return
    await api.deleteTicket(id)
    navigate('/tickets')
  }

  const handleAddComment = async () => {
    if (!id || !commentBody.trim()) return
    await api.createComment(id, { body: commentBody })
    setCommentBody('')
    fetchTicket()
  }

  const handleDeleteComment = async (commentId: string) => {
    if (!id || !confirm('このコメントを削除しますか？')) return
    await api.deleteComment(id, commentId)
    fetchTicket()
  }

  const handleUpload = async (file: File) => {
    if (!id) return
    setUploading(true)
    try {
      await api.uploadAttachment(id, file)
      fetchTicket()
    } finally {
      setUploading(false)
    }
  }

  const handleDeleteAttachment = async (attachmentId: string) => {
    if (!confirm('この添付ファイルを削除しますか？')) return
    await api.deleteAttachment(attachmentId)
    fetchTicket()
  }

  const handleSummarize = async (attachmentId: string) => {
    try {
      await api.summarizeAttachment(attachmentId)
      fetchTicket()
    } catch (e: unknown) {
      const msg = e instanceof Error ? e.message : 'AI要約に失敗しました'
      alert(msg)
    }
  }

  if (loading) return <p>読み込み中...</p>
  if (!ticket) return <p>チケットが見つかりません</p>

  return (
    <div className="ticket-detail">
      <div className="detail-header">
        <div>
          <h1>{ticket.title}</h1>
          <div className="detail-meta">
            <Badge label={STATUS_LABELS[ticket.status]} color={STATUS_COLORS[ticket.status]} />
            <Badge label={PRIORITY_LABELS[ticket.priority]} color={PRIORITY_COLORS[ticket.priority]} />
            {ticket.category && <span className="category-tag">{ticket.category.name}</span>}
            <span className="meta-date">作成: {new Date(ticket.created_at).toLocaleString('ja-JP')}</span>
          </div>
        </div>
        <div className="detail-actions">
          <Button variant="secondary" onClick={openEdit}>編集</Button>
          <Button variant="danger" onClick={handleDelete}>削除</Button>
        </div>
      </div>

      {ticket.description && (
        <section className="detail-section">
          <p className="description">{ticket.description}</p>
        </section>
      )}

      {/* 添付ファイル */}
      <section className="detail-section">
        <h2>添付ファイル</h2>
        <FileUpload onFileSelect={handleUpload} uploading={uploading} />
        {ticket.attachments.length > 0 && (
          <ul className="attachment-list">
            {ticket.attachments.map((a) => (
              <li key={a.id} className="attachment-item">
                <a href={api.getDownloadUrl(a.id)} target="_blank" rel="noreferrer">{a.file_name}</a>
                <span className="file-size">({(a.file_size / 1024).toFixed(1)} KB)</span>
                <Button variant="secondary" size="sm" onClick={() => handleSummarize(a.id)}>要約</Button>
                <Button variant="danger" size="sm" onClick={() => handleDeleteAttachment(a.id)}>削除</Button>
                {a.ai_summary && <div className="ai-summary">{a.ai_summary}</div>}
              </li>
            ))}
          </ul>
        )}
      </section>

      {/* コメント */}
      <section className="detail-section">
        <h2>コメント ({ticket.comments.length})</h2>
        <div className="comment-form">
          <textarea
            rows={3}
            placeholder="コメントを入力..."
            value={commentBody}
            onChange={(e) => setCommentBody(e.target.value)}
          />
          <Button onClick={handleAddComment} disabled={!commentBody.trim()}>コメント追加</Button>
        </div>
        <div className="comment-list">
          {ticket.comments.map((c) => (
            <div key={c.id} className="comment-item">
              <div className="comment-header">
                <span className="comment-date">{new Date(c.created_at).toLocaleString('ja-JP')}</span>
                <Button variant="danger" size="sm" onClick={() => handleDeleteComment(c.id)}>削除</Button>
              </div>
              <p className="comment-body">{c.body}</p>
              {c.attachments.length > 0 && (
                <ul className="attachment-list">
                  {c.attachments.map((a) => (
                    <li key={a.id} className="attachment-item">
                      <a href={api.getDownloadUrl(a.id)} target="_blank" rel="noreferrer">{a.file_name}</a>
                      <span className="file-size">({(a.file_size / 1024).toFixed(1)} KB)</span>
                      {a.ai_summary && <div className="ai-summary">{a.ai_summary}</div>}
                    </li>
                  ))}
                </ul>
              )}
            </div>
          ))}
        </div>
      </section>

      <Modal open={showEdit} onClose={() => setShowEdit(false)} title="チケット編集">
        <div className="form-group">
          <label>タイトル</label>
          <input type="text" value={editTitle} onChange={(e) => setEditTitle(e.target.value)} />
        </div>
        <div className="form-group">
          <label>説明</label>
          <textarea rows={3} value={editDesc} onChange={(e) => setEditDesc(e.target.value)} />
        </div>
        <div className="form-row">
          <div className="form-group">
            <label>ステータス</label>
            <select value={editStatus} onChange={(e) => setEditStatus(e.target.value as TicketStatus)}>
              {(Object.keys(STATUS_LABELS) as TicketStatus[]).map((s) => (
                <option key={s} value={s}>{STATUS_LABELS[s]}</option>
              ))}
            </select>
          </div>
          <div className="form-group">
            <label>優先度</label>
            <select value={editPriority} onChange={(e) => setEditPriority(e.target.value as TicketPriority)}>
              {(Object.keys(PRIORITY_LABELS) as TicketPriority[]).map((p) => (
                <option key={p} value={p}>{PRIORITY_LABELS[p]}</option>
              ))}
            </select>
          </div>
        </div>
        <div className="form-group">
          <label>カテゴリ</label>
          <select value={editCategoryId} onChange={(e) => setEditCategoryId(e.target.value)}>
            <option value="">なし</option>
            {categories.map((c) => (
              <option key={c.id} value={c.id}>{c.name}</option>
            ))}
          </select>
        </div>
        <div className="form-actions">
          <Button variant="secondary" onClick={() => setShowEdit(false)}>キャンセル</Button>
          <Button onClick={handleUpdate}>更新</Button>
        </div>
      </Modal>
    </div>
  )
}
