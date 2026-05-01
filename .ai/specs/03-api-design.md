# REST API 設計

## 共通規約

- **ベースパス**: `/api`
- **Content-Type**: `application/json`（ファイルアップロードのみ `multipart/form-data`）
- **ID 形式**: UUID v4
- **タイムスタンプ**: ISO 8601（タイムゾーン付き） 例: `2026-02-11T10:30:00+09:00`

### エラーレスポンス形式

全エンドポイント共通:

```json
{
  "error": {
    "code": "NOT_FOUND",
    "message": "指定されたチケットが見つかりません"
  }
}
```

| HTTP ステータス | code | 用途 |
|---------------|------|------|
| 400 | `BAD_REQUEST` | リクエスト不正（バリデーションエラー等） |
| 404 | `NOT_FOUND` | リソースが見つからない |
| 409 | `CONFLICT` | 重複（カテゴリ名の重複等） |
| 500 | `INTERNAL_SERVER_ERROR` | サーバー内部エラー |
| 503 | `AI_SERVICE_UNAVAILABLE` | AI サービス未設定 |

### ページネーション

チケット一覧など件数が多くなるエンドポイントで使用する。

**クエリパラメータ**:
- `page`: ページ番号（デフォルト: 1）
- `per_page`: 1ページあたりの件数（デフォルト: 20、最大: 100）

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

### `GET /api/health`

サーバーの稼働状態を返す。

**レスポンス** `200 OK`:
```json
{
  "status": "ok"
}
```

---

## チケット

### `GET /api/tickets`

チケット一覧を取得する。

**クエリパラメータ**:

| パラメータ | 型 | 必須 | 説明 |
|-----------|-----|------|------|
| status | string | No | ステータスでフィルタ（`open`, `in_progress`, `resolved`, `closed`） |
| priority | string | No | 優先度でフィルタ（`low`, `medium`, `high`, `critical`） |
| category_id | UUID | No | カテゴリ ID でフィルタ |
| search | string | No | タイトル・説明のキーワード検索 |
| page | integer | No | ページ番号（デフォルト: 1） |
| per_page | integer | No | 件数（デフォルト: 20） |

**レスポンス** `200 OK`:

```json
{
  "data": [
    {
      "id": "550e8400-e29b-41d4-a716-446655440000",
      "title": "VPN に接続できない",
      "description": "自宅から VPN 接続するとタイムアウトになる",
      "status": "open",
      "priority": "high",
      "category_id": "660e8400-e29b-41d4-a716-446655440000",
      "category": {
        "id": "660e8400-e29b-41d4-a716-446655440000",
        "name": "ネットワーク"
      },
      "created_at": "2026-02-11T10:00:00+09:00",
      "updated_at": "2026-02-11T10:00:00+09:00"
    }
  ],
  "total": 42,
  "page": 1,
  "per_page": 20,
  "total_pages": 3
}
```

### `GET /api/tickets/:id`

チケット詳細を取得する。コメントと添付ファイルを含む。

**レスポンス** `200 OK`:

```json
{
  "id": "550e8400-e29b-41d4-a716-446655440000",
  "title": "VPN に接続できない",
  "description": "自宅から VPN 接続するとタイムアウトになる",
  "status": "open",
  "priority": "high",
  "category_id": "660e8400-e29b-41d4-a716-446655440000",
  "category": {
    "id": "660e8400-e29b-41d4-a716-446655440000",
    "name": "ネットワーク"
  },
  "comments": [
    {
      "id": "770e8400-e29b-41d4-a716-446655440000",
      "ticket_id": "550e8400-e29b-41d4-a716-446655440000",
      "body": "VPN クライアントのバージョンを確認してください",
      "created_at": "2026-02-11T11:00:00+09:00",
      "attachments": []
    }
  ],
  "attachments": [
    {
      "id": "880e8400-e29b-41d4-a716-446655440000",
      "ticket_id": "550e8400-e29b-41d4-a716-446655440000",
      "comment_id": null,
      "file_name": "error_log.txt",
      "file_size": 2048,
      "content_type": "text/plain",
      "ai_summary": null,
      "created_at": "2026-02-11T10:05:00+09:00"
    }
  ],
  "created_at": "2026-02-11T10:00:00+09:00",
  "updated_at": "2026-02-11T10:00:00+09:00"
}
```

**エラー** `404 Not Found`: チケットが存在しない場合

### `POST /api/tickets`

チケットを作成する。

**リクエストボディ**:

```json
{
  "title": "VPN に接続できない",
  "description": "自宅から VPN 接続するとタイムアウトになる",
  "priority": "high",
  "category_id": "660e8400-e29b-41d4-a716-446655440000"
}
```

| フィールド | 型 | 必須 | 説明 |
|-----------|-----|------|------|
| title | string | Yes | チケットタイトル（最大200文字） |
| description | string | No | 詳細説明 |
| priority | string | No | 優先度（デフォルト: `medium`） |
| category_id | UUID | No | カテゴリ ID |

**レスポンス** `201 Created`: 作成されたチケット（GET /api/tickets/:id と同じ形式、comments と attachments は空配列）

### `PUT /api/tickets/:id`

チケットを更新する。

**リクエストボディ**:

```json
{
  "title": "VPN に接続できない（解決済み）",
  "description": "VPN クライアントを更新したら解決した",
  "status": "resolved",
  "priority": "high",
  "category_id": "660e8400-e29b-41d4-a716-446655440000"
}
```

| フィールド | 型 | 必須 | 説明 |
|-----------|-----|------|------|
| title | string | No | チケットタイトル |
| description | string | No | 詳細説明 |
| status | string | No | ステータス |
| priority | string | No | 優先度 |
| category_id | UUID / null | No | カテゴリ ID（null で紐付け解除） |

**レスポンス** `200 OK`: 更新後のチケット

**エラー** `404 Not Found`: チケットが存在しない場合

### `DELETE /api/tickets/:id`

チケットを削除する。関連するコメント・添付ファイルも CASCADE 削除される。添付ファイルの Blob も削除する。

**レスポンス** `204 No Content`

**エラー** `404 Not Found`: チケットが存在しない場合

---

## カテゴリ

### `GET /api/categories`

カテゴリ一覧を取得する。

**レスポンス** `200 OK`:

```json
[
  {
    "id": "660e8400-e29b-41d4-a716-446655440000",
    "name": "ネットワーク",
    "description": "VPN、Wi-Fi、インターネット接続に関する問い合わせ",
    "created_at": "2026-02-11T09:00:00+09:00",
    "updated_at": "2026-02-11T09:00:00+09:00"
  }
]
```

### `GET /api/categories/:id`

カテゴリ詳細を取得する。

**レスポンス** `200 OK`: 単一のカテゴリオブジェクト

**エラー** `404 Not Found`

### `POST /api/categories`

カテゴリを作成する。

**リクエストボディ**:

```json
{
  "name": "ネットワーク",
  "description": "VPN、Wi-Fi、インターネット接続に関する問い合わせ"
}
```

| フィールド | 型 | 必須 | 説明 |
|-----------|-----|------|------|
| name | string | Yes | カテゴリ名（最大100文字、一意） |
| description | string | No | 説明 |

**レスポンス** `201 Created`: 作成されたカテゴリ

**エラー** `409 Conflict`: 同名のカテゴリが既に存在する場合

### `PUT /api/categories/:id`

カテゴリを更新する。

**リクエストボディ**:

```json
{
  "name": "ネットワーク・通信",
  "description": "VPN、Wi-Fi、インターネット接続に関する問い合わせ"
}
```

**レスポンス** `200 OK`: 更新後のカテゴリ

**エラー**: `404 Not Found`, `409 Conflict`

### `DELETE /api/categories/:id`

カテゴリを削除する。紐付いたチケットの `category_id` は NULL になる（SET NULL）。

**レスポンス** `204 No Content`

**エラー** `404 Not Found`

---

## コメント

### `GET /api/tickets/:ticket_id/comments`

指定チケットのコメント一覧を取得する（作成日時の昇順）。

**レスポンス** `200 OK`:

```json
[
  {
    "id": "770e8400-e29b-41d4-a716-446655440000",
    "ticket_id": "550e8400-e29b-41d4-a716-446655440000",
    "body": "VPN クライアントのバージョンを確認してください",
    "created_at": "2026-02-11T11:00:00+09:00",
    "attachments": [
      {
        "id": "990e8400-e29b-41d4-a716-446655440000",
        "comment_id": "770e8400-e29b-41d4-a716-446655440000",
        "file_name": "screenshot.png",
        "file_size": 102400,
        "content_type": "image/png",
        "ai_summary": null,
        "created_at": "2026-02-11T11:01:00+09:00"
      }
    ]
  }
]
```

**エラー** `404 Not Found`: チケットが存在しない場合

### `POST /api/tickets/:ticket_id/comments`

コメントを作成する。

**リクエストボディ**:

```json
{
  "body": "VPN クライアントのバージョンを確認してください"
}
```

| フィールド | 型 | 必須 | 説明 |
|-----------|-----|------|------|
| body | string | Yes | コメント本文 |

**レスポンス** `201 Created`: 作成されたコメント（attachments は空配列）

**エラー** `404 Not Found`: チケットが存在しない場合

### `DELETE /api/tickets/:ticket_id/comments/:id`

コメントを削除する。関連する添付ファイルも CASCADE 削除される。

**レスポンス** `204 No Content`

**エラー** `404 Not Found`

---

## 添付ファイル

### `POST /api/tickets/:ticket_id/attachments`

チケットにファイルを添付する。

**Content-Type**: `multipart/form-data`

| フィールド | 型 | 必須 | 説明 |
|-----------|-----|------|------|
| file | binary | Yes | アップロードするファイル |

**レスポンス** `201 Created`:

```json
{
  "id": "880e8400-e29b-41d4-a716-446655440000",
  "ticket_id": "550e8400-e29b-41d4-a716-446655440000",
  "comment_id": null,
  "file_name": "error_log.txt",
  "file_size": 2048,
  "content_type": "text/plain",
  "ai_summary": null,
  "created_at": "2026-02-11T10:05:00+09:00"
}
```

### `POST /api/tickets/:ticket_id/comments/:comment_id/attachments`

コメントにファイルを添付する。仕様はチケット添付と同じ（`comment_id` が設定される）。

### `GET /api/attachments/:id/download`

ファイルをダウンロードする。Azurite から Blob をストリーミングで返す。

**レスポンスヘッダー**:
- `Content-Type`: ファイルの MIME タイプ
- `Content-Disposition`: `attachment; filename="<ファイル名>"`

**レスポンス** `200 OK`: ファイルのバイナリデータ

**エラー** `404 Not Found`

### `DELETE /api/attachments/:id`

添付ファイルを削除する。DB レコードと Azurite の Blob の両方を削除する。

**レスポンス** `204 No Content`

**エラー** `404 Not Found`

### `POST /api/attachments/:id/summarize`

添付ファイルの内容を AI で要約する。Azure Document Intelligence でテキスト抽出し、Azure OpenAI で要約を生成する。結果は `attachment.ai_summary` カラムに保存される。

AI サービスが未設定の場合は `503` を返す。

**レスポンス** `200 OK`:

```json
{
  "id": "880e8400-e29b-41d4-a716-446655440000",
  "ai_summary": "このドキュメントは VPN 接続のトラブルシューティング手順を記載しています。主な手順は..."
}
```

**エラー**:
- `404 Not Found`: 添付ファイルが存在しない場合
- `503 Service Unavailable`: AI サービスが未設定の場合（`"AI機能が設定されていません"`）

---

## ダッシュボード

### `GET /api/dashboard/stats`

チケットの統計情報を返す。

**レスポンス** `200 OK`:

```json
{
  "total_tickets": 42,
  "by_status": {
    "open": 15,
    "in_progress": 10,
    "resolved": 12,
    "closed": 5
  },
  "by_priority": {
    "low": 8,
    "medium": 20,
    "high": 10,
    "critical": 4
  },
  "by_category": [
    {
      "category_id": "660e8400-e29b-41d4-a716-446655440000",
      "category_name": "ネットワーク",
      "count": 12
    },
    {
      "category_id": null,
      "category_name": "未分類",
      "count": 5
    }
  ],
  "recent_tickets": [
    {
      "id": "550e8400-e29b-41d4-a716-446655440000",
      "title": "VPN に接続できない",
      "status": "open",
      "priority": "high",
      "created_at": "2026-02-11T10:00:00+09:00"
    }
  ]
}
```

`recent_tickets` は作成日時の降順で最新5件を返す。
