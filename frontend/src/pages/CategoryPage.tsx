import { useEffect, useState } from 'react'
import { api } from '../api/client'
import { Button } from '../components/ui/Button'
import { Modal } from '../components/ui/Modal'
import type { Category } from '../types'
import './CategoryPage.css'

export function CategoryPage() {
  const [categories, setCategories] = useState<Category[]>([])
  const [loading, setLoading] = useState(true)
  const [showForm, setShowForm] = useState(false)
  const [editId, setEditId] = useState<string | null>(null)
  const [formName, setFormName] = useState('')
  const [formDesc, setFormDesc] = useState('')

  const fetchCategories = () => {
    setLoading(true)
    api.getCategories().then(setCategories).finally(() => setLoading(false))
  }

  useEffect(() => { fetchCategories() }, [])

  const openCreate = () => {
    setEditId(null)
    setFormName('')
    setFormDesc('')
    setShowForm(true)
  }

  const openEdit = (cat: Category) => {
    setEditId(cat.id)
    setFormName(cat.name)
    setFormDesc(cat.description ?? '')
    setShowForm(true)
  }

  const handleSubmit = async () => {
    if (!formName.trim()) return
    if (editId) {
      await api.updateCategory(editId, { name: formName, description: formDesc || undefined })
    } else {
      await api.createCategory({ name: formName, description: formDesc || undefined })
    }
    setShowForm(false)
    fetchCategories()
  }

  const handleDelete = async (id: string) => {
    if (!confirm('このカテゴリを削除しますか？紐付いたチケットのカテゴリは「未分類」になります。')) return
    await api.deleteCategory(id)
    fetchCategories()
  }

  return (
    <div className="category-page">
      <div className="page-header">
        <h1>カテゴリ管理</h1>
        <Button onClick={openCreate}>新規作成</Button>
      </div>

      {loading ? (
        <p>読み込み中...</p>
      ) : categories.length > 0 ? (
        <table>
          <thead>
            <tr>
              <th>カテゴリ名</th>
              <th>説明</th>
              <th>作成日時</th>
              <th>操作</th>
            </tr>
          </thead>
          <tbody>
            {categories.map((c) => (
              <tr key={c.id}>
                <td>{c.name}</td>
                <td>{c.description ?? '—'}</td>
                <td>{new Date(c.created_at).toLocaleString('ja-JP')}</td>
                <td className="actions">
                  <Button variant="secondary" size="sm" onClick={() => openEdit(c)}>編集</Button>
                  <Button variant="danger" size="sm" onClick={() => handleDelete(c.id)}>削除</Button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      ) : (
        <p className="empty">カテゴリがありません</p>
      )}

      <Modal open={showForm} onClose={() => setShowForm(false)} title={editId ? 'カテゴリ編集' : 'カテゴリ作成'}>
        <div className="form-group">
          <label>カテゴリ名 *</label>
          <input type="text" value={formName} onChange={(e) => setFormName(e.target.value)} />
        </div>
        <div className="form-group">
          <label>説明</label>
          <textarea rows={3} value={formDesc} onChange={(e) => setFormDesc(e.target.value)} />
        </div>
        <div className="form-actions">
          <Button variant="secondary" onClick={() => setShowForm(false)}>キャンセル</Button>
          <Button onClick={handleSubmit} disabled={!formName.trim()}>
            {editId ? '更新' : '作成'}
          </Button>
        </div>
      </Modal>
    </div>
  )
}
