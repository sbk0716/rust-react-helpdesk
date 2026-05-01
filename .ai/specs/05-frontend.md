# フロントエンド実装（React + TypeScript）

## 追加依存パッケージ

```bash
npm install react-router-dom
```

CSS フレームワークは使用しない。CSS Custom Properties（変数）でテーマを管理する。

## Vite 設定の更新

`vite.config.ts` にバックエンドへのプロキシを追加する。

```typescript
import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'

export default defineConfig({
  plugins: [react()],
  server: {
    proxy: {
      '/api': {
        target: 'http://localhost:8080',
        changeOrigin: true,
      },
    },
  },
})
```

## index.html の変更

```html
<html lang="ja">
  <head>
    <title>ヘルプデスク</title>
  </head>
</html>
```

## ルーティング

| パス | ページ | 説明 |
|------|--------|------|
| `/` | DashboardPage | ダッシュボード |
| `/tickets` | TicketListPage | チケット一覧 |
| `/tickets/:id` | TicketDetailPage | チケット詳細 |
| `/categories` | CategoryPage | カテゴリ管理 |

`App.tsx` で `react-router-dom` の `BrowserRouter` と `Routes` を設定する。

```tsx
import { BrowserRouter, Routes, Route } from 'react-router-dom'
import { Layout } from './components/layout/Layout'
import { DashboardPage } from './pages/DashboardPage'
import { TicketListPage } from './pages/TicketListPage'
import { TicketDetailPage } from './pages/TicketDetailPage'
import { CategoryPage } from './pages/CategoryPage'

function App() {
  return (
    <BrowserRouter>
      <Layout>
        <Routes>
          <Route path="/" element={<DashboardPage />} />
          <Route path="/tickets" element={<TicketListPage />} />
          <Route path="/tickets/:id" element={<TicketDetailPage />} />
          <Route path="/categories" element={<CategoryPage />} />
        </Routes>
      </Layout>
    </BrowserRouter>
  )
}
```

## ダークモード（テーマシステム）

### CSS Custom Properties (`styles/variables.css`)

```css
:root {
  /* ライトテーマ（デフォルト） */
  --color-bg-primary: #ffffff;
  --color-bg-secondary: #f5f5f5;
  --color-bg-tertiary: #e8e8e8;
  --color-text-primary: #1a1a1a;
  --color-text-secondary: #666666;
  --color-border: #d0d0d0;
  --color-accent: #2563eb;
  --color-accent-hover: #1d4ed8;
  --color-danger: #dc2626;
  --color-success: #16a34a;
  --color-warning: #f59e0b;
}

[data-theme="dark"] {
  --color-bg-primary: #1a1a2e;
  --color-bg-secondary: #16213e;
  --color-bg-tertiary: #0f3460;
  --color-text-primary: #e0e0e0;
  --color-text-secondary: #a0a0a0;
  --color-border: #3a3a5a;
  --color-accent: #60a5fa;
  --color-accent-hover: #93c5fd;
  --color-danger: #f87171;
  --color-success: #4ade80;
  --color-warning: #fbbf24;
}
```

### useTheme フック (`hooks/useTheme.ts`)

```typescript
import { useState, useEffect } from 'react'

export function useTheme() {
  const [theme, setTheme] = useState<'light' | 'dark'>(() => {
    return (localStorage.getItem('theme') as 'light' | 'dark') || 'light'
  })

  useEffect(() => {
    document.documentElement.setAttribute('data-theme', theme)
    localStorage.setItem('theme', theme)
  }, [theme])

  const toggleTheme = () => setTheme(prev => prev === 'light' ? 'dark' : 'light')

  return { theme, toggleTheme }
}
```

### ThemeToggle コンポーネント (`components/ui/ThemeToggle.tsx`)

ヘッダーに配置する。クリックで `toggleTheme()` を呼ぶ。ライトモード時は月アイコン、ダークモード時は太陽アイコンを表示する。

## API クライアント (`api/client.ts`)

`fetch` ベースのヘルパー関数を提供する。

```typescript
const BASE_URL = '/api'

async function request<T>(path: string, options?: RequestInit): Promise<T> {
  const res = await fetch(`${BASE_URL}${path}`, {
    headers: { 'Content-Type': 'application/json' },
    ...options,
  })
  if (!res.ok) {
    const error = await res.json()
    throw new ApiError(res.status, error.error.code, error.error.message)
  }
  return res.json()
}

export const api = {
  // チケット
  getTickets: (params?: URLSearchParams) => request<PaginatedResponse<Ticket>>(`/tickets?${params || ''}`),
  getTicket: (id: string) => request<TicketDetail>(`/tickets/${id}`),
  createTicket: (body: CreateTicketRequest) => request<TicketDetail>('/tickets', { method: 'POST', body: JSON.stringify(body) }),
  updateTicket: (id: string, body: UpdateTicketRequest) => request<TicketDetail>(`/tickets/${id}`, { method: 'PUT', body: JSON.stringify(body) }),
  deleteTicket: (id: string) => fetch(`${BASE_URL}/tickets/${id}`, { method: 'DELETE' }),

  // カテゴリ
  getCategories: () => request<Category[]>('/categories'),
  createCategory: (body: CreateCategoryRequest) => request<Category>('/categories', { method: 'POST', body: JSON.stringify(body) }),
  updateCategory: (id: string, body: UpdateCategoryRequest) => request<Category>(`/categories/${id}`, { method: 'PUT', body: JSON.stringify(body) }),
  deleteCategory: (id: string) => fetch(`${BASE_URL}/categories/${id}`, { method: 'DELETE' }),

  // コメント
  getComments: (ticketId: string) => request<Comment[]>(`/tickets/${ticketId}/comments`),
  createComment: (ticketId: string, body: CreateCommentRequest) => request<Comment>(`/tickets/${ticketId}/comments`, { method: 'POST', body: JSON.stringify(body) }),
  deleteComment: (ticketId: string, commentId: string) => fetch(`${BASE_URL}/tickets/${ticketId}/comments/${commentId}`, { method: 'DELETE' }),

  // 添付ファイル
  uploadAttachment: (ticketId: string, file: File) => {
    const formData = new FormData()
    formData.append('file', file)
    return request<Attachment>(`/tickets/${ticketId}/attachments`, { method: 'POST', body: formData, headers: undefined })
  },
  uploadCommentAttachment: (ticketId: string, commentId: string, file: File) => {
    const formData = new FormData()
    formData.append('file', file)
    return request<Attachment>(`/tickets/${ticketId}/comments/${commentId}/attachments`, { method: 'POST', body: formData, headers: undefined })
  },
  downloadAttachment: (id: string) => `${BASE_URL}/attachments/${id}/download`,
  deleteAttachment: (id: string) => fetch(`${BASE_URL}/attachments/${id}`, { method: 'DELETE' }),
  summarizeAttachment: (id: string) => request<{ id: string; ai_summary: string }>(`/attachments/${id}/summarize`, { method: 'POST' }),

  // ダッシュボード
  getDashboardStats: () => request<DashboardStats>('/dashboard/stats'),
}
```

> ファイルアップロード時は `Content-Type` ヘッダーを設定しない（ブラウザが `multipart/form-data` と boundary を自動設定する）。

## TypeScript 型定義 (`types/index.ts`)

```typescript
// ステータス・優先度
export type TicketStatus = 'open' | 'in_progress' | 'resolved' | 'closed'
export type TicketPriority = 'low' | 'medium' | 'high' | 'critical'

// カテゴリ
export interface Category {
  id: string
  name: string
  description: string | null
  created_at: string
  updated_at: string
}

// チケット（一覧用）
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

// チケット詳細（コメント・添付ファイル含む）
export interface TicketDetail extends Ticket {
  comments: Comment[]
  attachments: Attachment[]
}

// コメント
export interface Comment {
  id: string
  ticket_id: string
  body: string
  created_at: string
  attachments: Attachment[]
}

// 添付ファイル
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

// ダッシュボード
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

// ページネーション
export interface PaginatedResponse<T> {
  data: T[]
  total: number
  page: number
  per_page: number
  total_pages: number
}

// リクエスト型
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
```

## 日本語ラベルマッピング

定数として定義し、UI 全体で使用する。

```typescript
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
```

## ページコンポーネント

### DashboardPage

- `GET /api/dashboard/stats` で統計情報を取得
- StatCard コンポーネントでステータス別・優先度別のカウントを表示
- カテゴリ別のチケット数を棒グラフまたはリストで表示
- 最近のチケット5件をリストで表示（クリックでチケット詳細に遷移）

### TicketListPage

- `GET /api/tickets` でチケット一覧を取得
- フィルタ: ステータス、優先度、カテゴリのドロップダウン
- 検索: タイトル・説明のキーワード検索バー
- テーブル表示: タイトル、ステータスバッジ、優先度バッジ、カテゴリ、作成日時
- ページネーション: ページ切り替え UI
- 「新規作成」ボタン → モーダルで TicketForm を表示

### TicketDetailPage

- `GET /api/tickets/:id` でチケット詳細を取得
- チケット情報の表示と編集（インライン編集またはモーダル）
- ステータス・優先度の変更ボタン
- コメント一覧（CommentList）と新規コメント入力（CommentForm）
- チケット直接の添付ファイル一覧（AttachmentList）
- 各コメントの添付ファイル一覧
- ファイルアップロード（FileUpload）
- AI 要約表示（AiSummary）と「要約する」ボタン

### CategoryPage

- `GET /api/categories` でカテゴリ一覧を取得
- テーブル表示: カテゴリ名、説明、作成日時
- 「新規作成」ボタン → CategoryForm（インラインまたはモーダル）
- 各行に「編集」「削除」ボタン
- 削除時は確認モーダルを表示

## UI コンポーネント

### Layout (`components/layout/`)

- **Header**: アプリタイトル「ヘルプデスク」、ナビゲーションリンク（ダッシュボード、チケット、カテゴリ）、ThemeToggle
- **Layout**: Header + メインコンテンツエリア

### 共通 UI (`components/ui/`)

- **Badge**: ステータス・優先度のカラーバッジ（色は `STATUS_COLORS` / `PRIORITY_COLORS` を使用）
- **Button**: プライマリ、セカンダリ、デンジャーの3バリアント
- **Modal**: オーバーレイ付きモーダルダイアログ（タイトル、本文、フッターボタン）
- **FileUpload**: ファイル選択ボタン（ドラッグ&ドロップ対応）
- **ThemeToggle**: ダークモード切り替えボタン

### チケット関連 (`components/tickets/`)

- **TicketList**: チケットのテーブル表示
- **TicketDetail**: チケット詳細の全体表示
- **TicketForm**: チケット作成・編集フォーム（タイトル、説明、優先度、カテゴリ）
- **TicketStatusBadge**: ステータスバッジ

### カテゴリ関連 (`components/categories/`)

- **CategoryList**: カテゴリのテーブル表示
- **CategoryForm**: カテゴリ作成・編集フォーム

### コメント関連 (`components/comments/`)

- **CommentList**: コメントの時系列表示
- **CommentForm**: コメント入力フォーム（テキストエリア + 送信ボタン）

### 添付ファイル関連 (`components/attachments/`)

- **AttachmentList**: 添付ファイル一覧（ファイル名、サイズ、ダウンロードリンク、削除ボタン）
- **AiSummary**: AI 要約表示エリア（要約済みの場合は表示、未要約の場合は「要約する」ボタン）

## スタイル (`styles/`)

- **variables.css**: CSS Custom Properties（テーマカラー定義）
- **global.css**: リセット CSS、フォント設定、基本レイアウト

`main.tsx` で以下の順序でインポートする:

```tsx
import './styles/variables.css'
import './styles/global.css'
```

各コンポーネントのスタイルは同じディレクトリに `.css` ファイルを配置し、コンポーネントファイルからインポートする。
