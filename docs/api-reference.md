# API リファレンス

## 共通規約

| 項目 | 値 |
|---|---|
| ベースパス | `/api` |
| Content-Type | `application/json`（ファイルアップロードのみ `multipart/form-data`） |
| ID 形式 | UUID v4 |
| タイムスタンプ | ISO 8601（タイムゾーン付き） |

## API リソース関係

以下の図は API リソース間の関係を示しています。チケットが中心で、コメントと添付ファイルがネストされています。

```mermaid
graph TD
    subgraph リソース
        T["/api/tickets"]
        C["/api/categories"]
    end
    subgraph チケット配下
        CM["/api/tickets/:id/comments"]
        TA["/api/tickets/:id/attachments"]
        CA["/api/tickets/:id/comments/:cid/attachments"]
    end
    subgraph 添付ファイル操作
        A["/api/attachments/:id"]
        AS["/api/attachments/:id/summarize"]
    end
    subgraph ダッシュボード
        D["/api/dashboard/stats"]
    end
    C -->|"参照される"| T
    T -->|"配下に持つ"| CM
    T -->|"配下に持つ"| TA
    CM -->|"配下に持つ"| CA
    TA -->|"作成した添付を操作"| A
    CA -->|"作成した添付を操作"| A
    A -->|"AI 要約"| AS
    T -->|"統計を集約"| D
```

## エラーレスポンス

全エンドポイント共通のエラー形式:

```json
{
  "error": {
    "code": "NOT_FOUND",
    "message": "リソースが見つかりません: チケット"
  }
}
```

| HTTP ステータス | code | 用途 |
|---|---|---|
| 400 | `BAD_REQUEST` | バリデーションエラー |
| 404 | `NOT_FOUND` | リソースが存在しない |
| 409 | `CONFLICT` | 重複（カテゴリ名等） |
| 500 | `INTERNAL_SERVER_ERROR` | サーバー内部エラー |
| 503 | `AI_SERVICE_UNAVAILABLE` | AI サービス未設定 |

## ページネーション

チケット一覧で使用します。

**クエリパラメータ**: `page`（デフォルト: 1）、`per_page`（デフォルト: 20、最大: 100）

**レスポンス形式**:

```json
{
  "data": [...],
  "total": 42,
  "page": 1,
  "per_page": 20,
  "total_pages": 3
}
```

---

## ヘルスチェック

### GET /api/health

サーバーの稼働状態を確認します。

**レスポンス** `200 OK`:

```json
{"status": "ok"}
```

---

## チケット

### GET /api/tickets

チケット一覧を取得します。フィルタとページネーションに対応しています。

**クエリパラメータ**:

| パラメータ | 型 | 説明 |
|---|---|---|
| status | string | `open` / `in_progress` / `resolved` / `closed` |
| priority | string | `low` / `medium` / `high` / `critical` |
| category_id | UUID | カテゴリ ID |
| search | string | タイトル・説明のキーワード検索（ILIKE） |
| page | integer | ページ番号 |
| per_page | integer | 1 ページあたりの件数 |

**レスポンス** `200 OK`: `PaginatedResponse<TicketWithCategory>`

各チケットには `category` フィールド（`{id, name}` または `null`）が含まれます。

### GET /api/tickets/:id

チケット詳細をコメント・添付ファイル付きで取得します。

**レスポンス** `200 OK`: `TicketDetail`（comments と attachments がネストされた構造）

### POST /api/tickets

チケットを作成します。

**リクエストボディ**:

| フィールド | 型 | 必須 | 説明 |
|---|---|---|---|
| title | string | Yes | チケットタイトル |
| description | string | No | 詳細説明 |
| priority | string | No | デフォルト: `medium` |
| category_id | UUID | No | カテゴリ ID |

**レスポンス** `201 Created`: `TicketDetail`

### PUT /api/tickets/:id

チケットを部分更新します。送信されたフィールドのみ更新されます。

**リクエストボディ**:

| フィールド | 型 | 説明 |
|---|---|---|
| title | string | チケットタイトル |
| description | string | 詳細説明 |
| status | string | ステータス |
| priority | string | 優先度 |
| category_id | UUID / null | null でカテゴリ解除 |

**レスポンス** `200 OK`: `TicketDetail`

### DELETE /api/tickets/:id

チケットを削除します。コメント・添付ファイル・Blob も連動削除されます。

**レスポンス** `204 No Content`

---

## カテゴリ

### GET /api/categories

カテゴリ一覧を取得します。

**レスポンス** `200 OK`: `Category[]`

### GET /api/categories/:id

カテゴリ詳細を取得します。

**レスポンス** `200 OK`: `Category`

### POST /api/categories

カテゴリを作成します。

**リクエストボディ**:

| フィールド | 型 | 必須 | 説明 |
|---|---|---|---|
| name | string | Yes | カテゴリ名（一意） |
| description | string | No | 説明 |

**レスポンス** `201 Created`: `Category`

**エラー** `409 Conflict`: 同名カテゴリが既に存在

### PUT /api/categories/:id

カテゴリを更新します。

**レスポンス** `200 OK`: `Category`

### DELETE /api/categories/:id

カテゴリを削除します。紐づくチケットの `category_id` は NULL になります。

**レスポンス** `204 No Content`

---

## コメント

### GET /api/tickets/:ticket_id/comments

指定チケットのコメント一覧を取得します（作成日時の昇順）。各コメントに添付ファイルが含まれます。

**レスポンス** `200 OK`: `CommentWithAttachments[]`

### POST /api/tickets/:ticket_id/comments

コメントを作成します。

**リクエストボディ**:

| フィールド | 型 | 必須 | 説明 |
|---|---|---|---|
| body | string | Yes | コメント本文 |

**レスポンス** `201 Created`: `CommentWithAttachments`

### DELETE /api/tickets/:ticket_id/comments/:id

コメントを削除します。添付ファイル・Blob も連動削除されます。

**レスポンス** `204 No Content`

---

## 添付ファイル

### POST /api/tickets/:ticket_id/attachments

チケットにファイルを添付します。

**Content-Type**: `multipart/form-data`（フィールド名: `file`）

**レスポンス** `201 Created`: `Attachment`

### POST /api/tickets/:ticket_id/comments/:comment_id/attachments

コメントにファイルを添付します。仕様はチケット添付と同じです。

### GET /api/attachments/:id/download

添付ファイルをダウンロードします。

**レスポンスヘッダー**: `Content-Type` と `Content-Disposition: attachment; filename="..."` が設定されます。

**レスポンス** `200 OK`: ファイルのバイナリデータ

### DELETE /api/attachments/:id

添付ファイルを削除します（DB レコードと Blob の両方）。

**レスポンス** `204 No Content`

### POST /api/attachments/:id/summarize

添付ファイルの内容を AI で要約します。Azure Document Intelligence でテキスト抽出後、Azure OpenAI で要約を生成します。

**レスポンス** `200 OK`:

```json
{
  "id": "uuid...",
  "ai_summary": "要約テキスト..."
}
```

**エラー** `503 Service Unavailable`: AI サービスが未設定

---

## ダッシュボード

### GET /api/dashboard/stats

チケットの統計情報を取得します。

**レスポンス** `200 OK`:

```json
{
  "total_tickets": 42,
  "by_status": {"open": 15, "in_progress": 10, "resolved": 12, "closed": 5},
  "by_priority": {"low": 8, "medium": 20, "high": 10, "critical": 4},
  "by_category": [
    {"category_id": "uuid...", "category_name": "ネットワーク", "count": 12},
    {"category_id": null, "category_name": "未分類", "count": 5}
  ],
  "recent_tickets": [
    {"id": "uuid...", "title": "VPN に接続できない", "status": "open", "priority": "high", "created_at": "..."}
  ]
}
```

`recent_tickets` は作成日時の降順で最新 5 件を返します。
