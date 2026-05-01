import type {
  Attachment,
  Category,
  Comment,
  CreateCategoryRequest,
  CreateCommentRequest,
  CreateTicketRequest,
  DashboardStats,
  PaginatedResponse,
  Ticket,
  TicketDetail,
  UpdateCategoryRequest,
  UpdateTicketRequest,
} from '../types'

const BASE_URL = '/api'

export class ApiError extends Error {
  status: number
  code: string

  constructor(status: number, code: string, message: string) {
    super(message)
    this.name = 'ApiError'
    this.status = status
    this.code = code
  }
}

async function request<T>(path: string, options?: RequestInit): Promise<T> {
  const res = await fetch(`${BASE_URL}${path}`, {
    headers: { 'Content-Type': 'application/json' },
    ...options,
  })
  if (!res.ok) {
    const error = await res.json().catch(() => ({ error: { code: 'UNKNOWN', message: res.statusText } }))
    throw new ApiError(res.status, error.error?.code ?? 'UNKNOWN', error.error?.message ?? res.statusText)
  }
  if (res.status === 204) {
    return undefined as T
  }
  return res.json()
}

export const api = {
  // チケット
  getTickets: (params?: URLSearchParams) =>
    request<PaginatedResponse<Ticket>>(`/tickets${params ? `?${params}` : ''}`),
  getTicket: (id: string) => request<TicketDetail>(`/tickets/${id}`),
  createTicket: (body: CreateTicketRequest) =>
    request<TicketDetail>('/tickets', { method: 'POST', body: JSON.stringify(body) }),
  updateTicket: (id: string, body: UpdateTicketRequest) =>
    request<TicketDetail>(`/tickets/${id}`, { method: 'PUT', body: JSON.stringify(body) }),
  deleteTicket: (id: string) =>
    fetch(`${BASE_URL}/tickets/${id}`, { method: 'DELETE' }),

  // カテゴリ
  getCategories: () => request<Category[]>('/categories'),
  getCategory: (id: string) => request<Category>(`/categories/${id}`),
  createCategory: (body: CreateCategoryRequest) =>
    request<Category>('/categories', { method: 'POST', body: JSON.stringify(body) }),
  updateCategory: (id: string, body: UpdateCategoryRequest) =>
    request<Category>(`/categories/${id}`, { method: 'PUT', body: JSON.stringify(body) }),
  deleteCategory: (id: string) =>
    fetch(`${BASE_URL}/categories/${id}`, { method: 'DELETE' }),

  // コメント
  getComments: (ticketId: string) =>
    request<Comment[]>(`/tickets/${ticketId}/comments`),
  createComment: (ticketId: string, body: CreateCommentRequest) =>
    request<Comment>(`/tickets/${ticketId}/comments`, { method: 'POST', body: JSON.stringify(body) }),
  deleteComment: (ticketId: string, commentId: string) =>
    fetch(`${BASE_URL}/tickets/${ticketId}/comments/${commentId}`, { method: 'DELETE' }),

  // 添付ファイル
  uploadAttachment: (ticketId: string, file: File) => {
    const formData = new FormData()
    formData.append('file', file)
    return request<Attachment>(`/tickets/${ticketId}/attachments`, {
      method: 'POST',
      body: formData,
      headers: undefined as unknown as HeadersInit,
    })
  },
  uploadCommentAttachment: (ticketId: string, commentId: string, file: File) => {
    const formData = new FormData()
    formData.append('file', file)
    return request<Attachment>(`/tickets/${ticketId}/comments/${commentId}/attachments`, {
      method: 'POST',
      body: formData,
      headers: undefined as unknown as HeadersInit,
    })
  },
  getDownloadUrl: (id: string) => `${BASE_URL}/attachments/${id}/download`,
  deleteAttachment: (id: string) =>
    fetch(`${BASE_URL}/attachments/${id}`, { method: 'DELETE' }),
  summarizeAttachment: (id: string) =>
    request<{ id: string; ai_summary: string }>(`/attachments/${id}/summarize`, { method: 'POST' }),

  // ダッシュボード
  getDashboardStats: () => request<DashboardStats>('/dashboard/stats'),
}
