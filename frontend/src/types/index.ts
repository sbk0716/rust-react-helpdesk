export type TicketStatus = 'open' | 'in_progress' | 'resolved' | 'closed'
export type TicketPriority = 'low' | 'medium' | 'high' | 'critical'

export interface Category {
  id: string
  name: string
  description: string | null
  created_at: string
  updated_at: string
}

export interface Ticket {
  id: string
  title: string
  description: string | null
  status: TicketStatus
  priority: TicketPriority
  category_id: string | null
  category: { id: string; name: string } | null
  created_at: string
  updated_at: string
}

export interface TicketDetail extends Ticket {
  comments: Comment[]
  attachments: Attachment[]
}

export interface Comment {
  id: string
  ticket_id: string
  body: string
  created_at: string
  attachments: Attachment[]
}

export interface Attachment {
  id: string
  ticket_id: string | null
  comment_id: string | null
  file_name: string
  file_size: number
  content_type: string
  ai_summary: string | null
  created_at: string
}

export interface DashboardStats {
  total_tickets: number
  by_status: Record<TicketStatus, number>
  by_priority: Record<TicketPriority, number>
  by_category: { category_id: string | null; category_name: string; count: number }[]
  recent_tickets: {
    id: string
    title: string
    status: TicketStatus
    priority: TicketPriority
    created_at: string
  }[]
}

export interface PaginatedResponse<T> {
  data: T[]
  total: number
  page: number
  per_page: number
  total_pages: number
}

export interface CreateTicketRequest {
  title: string
  description?: string
  priority?: TicketPriority
  category_id?: string
}

export interface UpdateTicketRequest {
  title?: string
  description?: string
  status?: TicketStatus
  priority?: TicketPriority
  category_id?: string | null
}

export interface CreateCategoryRequest {
  name: string
  description?: string
}

export interface UpdateCategoryRequest {
  name?: string
  description?: string
}

export interface CreateCommentRequest {
  body: string
}

export const STATUS_LABELS: Record<TicketStatus, string> = {
  open: '未対応',
  in_progress: '対応中',
  resolved: '解決済み',
  closed: 'クローズ',
}

export const PRIORITY_LABELS: Record<TicketPriority, string> = {
  low: '低',
  medium: '中',
  high: '高',
  critical: '緊急',
}

export const STATUS_COLORS: Record<TicketStatus, string> = {
  open: '#dc2626',
  in_progress: '#f59e0b',
  resolved: '#16a34a',
  closed: '#6b7280',
}

export const PRIORITY_COLORS: Record<TicketPriority, string> = {
  low: '#6b7280',
  medium: '#2563eb',
  high: '#f59e0b',
  critical: '#dc2626',
}
