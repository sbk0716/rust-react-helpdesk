# ルーティングを定義したい

**目的**: Axum のルーティングの仕組みを理解し、REST API のエンドポイントを設計・実装できるようになる

> 第 2 章で起動シーケンスを確認しました。本章では、Step 8 で登録されたルーティングの全体像を解説します。

---

## ルートツリー

`main.rs` で `Router::new()` に `.route()` と `.nest()` を使ってルートを登録しています。`.nest()` はプレフィックスを付けてサブルーターを組み込みます。

以下は全 API エンドポイントの一覧です。

| リソース | メソッド | パス | 説明 |
|---|---|---|---|
| **ヘルスチェック** | GET | `/api/health` | サーバー稼働確認 |
| **チケット** | GET | `/api/tickets` | 一覧（検索・フィルタ・ページネーション） |
| | POST | `/api/tickets` | 作成 |
| | GET | `/api/tickets/:id` | 詳細取得 |
| | PUT | `/api/tickets/:id` | 更新 |
| | DELETE | `/api/tickets/:id` | 削除 |
| **コメント** | GET | `/api/tickets/:id/comments` | 一覧 |
| | POST | `/api/tickets/:id/comments` | 作成 |
| | DELETE | `/api/tickets/:id/comments/:comment_id` | 削除 |
| **添付ファイル** | POST | `/api/tickets/:id/attachments` | チケットへアップロード |
| | POST | `/api/tickets/:id/comments/:cid/attachments` | コメントへアップロード |
| | GET | `/api/attachments/:id/download` | ダウンロード |
| | DELETE | `/api/attachments/:id` | 削除 |
| | POST | `/api/attachments/:id/summarize` | AI 要約 |
| **カテゴリ** | GET | `/api/categories` | 一覧 |
| | POST | `/api/categories` | 作成 |
| | GET | `/api/categories/:id` | 詳細取得 |
| | PUT | `/api/categories/:id` | 更新 |
| | DELETE | `/api/categories/:id` | 削除 |
| **ダッシュボード** | GET | `/api/dashboard/stats` | 統計情報 |

ルート定義は `backend/src/routes/` 配下のファイルを参照してください。

## Extractor パターン

Axum のハンドラーは引数の型でリクエストから値を自動抽出します。以下はこのプロジェクトで使われている Extractor の組み合わせです。

| ハンドラー例 | Extractor | 取り出すもの |
|---|---|---|
| `tickets::list` | `State`, `Query` | 共有状態、クエリパラメータ |
| `tickets::get` | `State`, `Path` | 共有状態、パスパラメータ（UUID） |
| `tickets::create` | `State`, `Json` | 共有状態、JSON リクエストボディ |
| `tickets::update` | `State`, `Path`, `Json` | 共有状態、UUID、JSON ボディ |
| `attachments::upload` | `State`, `Path`, `Multipart` | 共有状態、UUID、マルチパートフォーム |

> Extractor の基本は第 4 章「ハンドラーを実装したい」で詳しく解説します。

## ハンドラーパターン

### List パターン — 一覧取得 + フィルタ + ページネーション

`tickets::list` が最も複雑な実装です。動的に WHERE 条件を構築し、COUNT と SELECT の 2 クエリを実行します。

**ポイント:**

- `params.status.is_some()` のチェックで動的に条件を追加
- `bind_index` を手動でインクリメントして `$1`, `$2`, ... を管理
- COUNT クエリと DATA クエリの両方に同じ bind パラメータを適用
- `LIMIT` / `OFFSET` で DB レベルのページネーション

```rust
// 条件文字列を格納する可変ベクタを用意
let mut conditions = Vec::new();
// SQLのプレースホルダ番号（$1, $2, ...）を手動管理するカウンタ
// 条件追加時に先にインクリメントするため初期値は 0（$1 は bind_index += 1 で作る）
// 0u32 はリテラルに型サフィックスを付ける構文。let bind_index: u32 = 0; と同じ意味。
let mut bind_index = 0u32;

// クエリパラメータに status が含まれている場合のみ条件を追加
if params.status.is_some() {
    // カウンタをインクリメントして次のプレースホルダ番号を確保
    bind_index += 1;
    // PostgreSQL のキャスト構文（::型名）でENUM型に変換
    // format! マクロ内の {bind_index} は変数名を直接埋め込む構文（Rust 1.58+）
    conditions.push(format!("t.status = ${bind_index}::helpdesk.ticket_status"));
}
// ... priority, search など他のフィルタ条件も同じパターンで追加

// Rust では if は「式」なので値を返せる。結果を直接 let で束縛できる。
let where_clause = if conditions.is_empty() {
    String::new()
} else {
    format!("WHERE {}", conditions.join(" AND "))
};
```

実装の詳細は `backend/src/handlers/tickets.rs` の `list` 関数を参照してください。

### Get パターン — 単一リソース取得

`fetch_optional` が `None` を返した場合、`.ok_or_else()` で `AppError::NotFound` に変換します。

```rust
// ::<DB, T> は Turbofish 構文。query_as は 2 つの型パラメータを取る。
// DB（1つ目の _）= データベースドライバ型。PgPool から Postgres と推論されるので _ で省略。
// T（TicketDetailRow）= SQL の結果行をマッピングする先の型。推論できないので明示指定。
let row = sqlx::query_as::<_, TicketDetailRow>(...)
    .bind(id)                  // パスパラメータの UUID を $1 にバインド
    .fetch_optional(&state.db) // 0件なら None、1件なら Some(row) を返す
    .await?                    // ネットワークエラー等は ? で早期リターン
    // ok_or_else(|| ...) の || はクロージャ（無名関数）。引数なしなので || で始まる。
    // None → AppError::NotFound に変換し、末尾の ? で早期リターン
    .ok_or_else(|| AppError::NotFound("チケット".to_string()))?;
```

### Create パターン — リソース作成

バリデーション → `INSERT ... RETURNING *` → `StatusCode::CREATED` の流れです。

```rust
// 1. バリデーション — タイトルが空なら 400 Bad Request で早期リターン
if body.title.is_empty() {
    return Err(AppError::BadRequest("タイトルは必須です".to_string()));
}

// 2. CTE（Common Table Expression — WITH句で定義する名前付き一時テーブル）で
//    INSERT と SELECT を 1 クエリにまとめる
//    RETURNING * で挿入した行をそのまま CTE の結果として使える
// r#"..."# は raw string リテラル。エスケープ不要で複数行の SQL を書ける。
let row = sqlx::query_as::<_, TicketWithCategoryRow>(
    r#"WITH inserted AS (
        INSERT INTO helpdesk.ticket (title, description, priority, category_id)
        VALUES ($1, $2, $3::helpdesk.ticket_priority, $4)
        RETURNING *
    )
    SELECT i.id, i.title, ... FROM inserted i
    LEFT JOIN helpdesk.category c ON c.id = i.category_id"#,
)
.bind(&body.title)       // $1: タイトル（必須）
.bind(&body.description) // $2: 説明（Option<String> — None なら NULL）
.bind(priority)          // $3: 優先度（デフォルト "medium"）
.bind(body.category_id)  // $4: カテゴリID（Option<Uuid> — None なら NULL）
.fetch_one(&state.db)    // INSERT は必ず 1 行返るので fetch_one を使用
.await?;

// 3. タプル (StatusCode, Json<T>) を返すと Axum が 201 + JSON レスポンスにする
Ok((StatusCode::CREATED, Json(detail)))
```

### Update パターン — 部分更新

存在確認 → `COALESCE` で送信フィールドのみ更新。`category_id` は `Option<Option<Uuid>>` パターンで「変更しない / NULL にする / 新しい値」を区別します。

```rust
// COALESCE($N, column): $N が NULL なら column（既存値）を使う
// → Option<String> が None のフィールドはそのまま変更されない
sqlx::query(
    r#"UPDATE helpdesk.ticket SET
        title       = COALESCE($2, title),
        description = COALESCE($3, description),
        status      = COALESCE($4::helpdesk.ticket_status, status),
        priority    = COALESCE($5::helpdesk.ticket_priority, priority),
        -- $6: category_id が送信されたか（bool）
        -- $7: 送信された値（NULL なら「カテゴリを外す」意味）
        category_id = CASE WHEN $6 THEN $7 ELSE category_id END
    WHERE id = $1"#,
)
.bind(id)                // $1: 更新対象チケットの UUID
.bind(&body.title)       // $2: Option<String> — None なら SQL 上 NULL → COALESCE で既存値維持
.bind(&body.description) // $3: 同上
.bind(&body.status)      // $4: 同上（ENUM キャスト付き）
.bind(&body.priority)    // $5: 同上（ENUM キャスト付き）
// --- Option<Option<Uuid>> の二重 Option パターン ---
// 外側 None  = フィールド未送信 → is_some() が false → CASE WHEN で既存値維持
// Some(None) = null を明示送信 → is_some() が true, flatten() が None → NULL に更新
// Some(Some(uuid)) = 新しい値  → is_some() が true, flatten() が Some(uuid) → 値を更新
.bind(body.category_id.is_some())  // $6: bool — category_id フィールドが送信されたか
.bind(body.category_id.flatten())  // $7: Option<Uuid> — 二重 Option を1段階アンラップ
.execute(&state.db)      // 戻り値の型情報が不要なので query（query_as ではなく）を使用
.await?;
```

### Delete パターン — リソース削除

関連する Blob ファイルを先に削除し、`rows_affected()` で存在確認します。

```rust
// DB の ON DELETE CASCADE はテーブル間の参照整合性のみ。
// Blob Storage 上の実ファイルは CASCADE では消えないため、先に削除する。
for blob_path in &blob_paths {
    // let _ = ... で戻り値（Result）を明示的に無視。
    // Blob 削除の失敗はチケット削除をブロックしない設計。
    let _ = state.blob_service.delete(blob_path).await;
}

// チケット本体を削除。関連する comment, attachment は ON DELETE CASCADE で自動削除。
let result = sqlx::query("DELETE FROM helpdesk.ticket WHERE id = $1")
    .bind(id)            // パスパラメータの UUID を $1 にバインド
    .execute(&state.db)  // DELETE は行を返さないので execute を使用
    .await?;

// rows_affected() が 0 = 該当レコードなし → 404 Not Found
if result.rows_affected() == 0 {
    return Err(AppError::NotFound("チケット".to_string()));
}

// 204 No Content — 削除成功時はレスポンスボディなし
Ok(StatusCode::NO_CONTENT)
```

## チケット詳細取得（fetch_ticket_detail）

チケット詳細はコメントや添付ファイルを含むネスト構造のため、単一の SQL クエリでは表現しにくく、3 つのクエリを組み合わせて JSON を構築しています。

### レスポンスの構造

最終的に返したい JSON はこのようなネスト構造です:

```json
{
  "id": "uuid...",
  "title": "ログインできない",
  "category": { "id": "uuid...", "name": "認証" },
  "attachments": [ { "id": "uuid...", "file_name": "screenshot.png" } ],
  "comments": [
    {
      "id": "uuid...",
      "body": "再現手順を確認しました",
      "attachments": [ { "id": "uuid...", "file_name": "log.txt" } ]
    }
  ]
}
```

### 3 クエリ + アプリケーション側で振り分け

以下のシーケンス図は、3 つのクエリで全データを取得し、ハンドラー内で添付ファイルをチケット用・コメント用に振り分ける流れを示しています。

```mermaid
sequenceDiagram
    autonumber
    participant Client as クライアント
    participant H as Handler
    participant DB as PostgreSQL

    Client->>H: GET /api/tickets/:id

    Note over H,DB: ① チケット本体 + カテゴリ
    H->>DB: SELECT t.*, c.name<br/>FROM ticket t<br/>LEFT JOIN category c ON t.category_id = c.id<br/>WHERE t.id = $1
    DB-->>H: TicketWithCategoryRow（1行）

    Note over H,DB: ② コメント一覧
    H->>DB: SELECT * FROM comment<br/>WHERE ticket_id = $1<br/>ORDER BY created_at
    DB-->>H: Vec of CommentRow（N行）

    Note over H,DB: ③ 添付ファイル（チケット直属 + コメント分を一括取得）
    H->>DB: SELECT * FROM attachment<br/>WHERE ticket_id = $1<br/>OR comment_id IN ($2, $3, ...)
    DB-->>H: Vec of AttachmentRow（M行）

    Note over H: ④ 添付ファイルを振り分け
    H->>H: ticket_id あり & comment_id なし<br/>→ チケット直属の添付ファイル
    H->>H: comment_id あり<br/>→ 該当コメントの添付ファイル

    Note over H: ⑤ TicketDetail を組み立て
    H-->>Client: 200 OK + JSON
```

### なぜ 3 クエリ構成なのか（N+1 問題の回避）

**N+1 問題**とは、一覧取得の 1 クエリに加えて、各行の関連データ取得に N 回のクエリが発生するパフォーマンス問題です。データ件数が増えるほどクエリ数が線形に増加します。

コメントごとに添付ファイルを取得する方式と、本プロジェクトの方式を比較します。

| 方法 | クエリ数 | 問題 |
|---|---|---|
| コメントごとに添付を取得 | 1 + 1 + **N**（コメント数） | N+1 問題。コメントが増えるとクエリ数が増加 |
| **本プロジェクトの方式** | **3（固定）** | コメント数に関係なくクエリ数が一定 |

### 振り分けロジック（Rust 側）

```rust
// チケット直属の添付ファイル
let ticket_attachments: Vec<Attachment> = all_attachments
    .iter()
    .filter(|a| a.ticket_id == Some(ticket_id) && a.comment_id.is_none())
    .cloned()
    .collect();

// 各コメントの添付ファイル
for comment in &mut comments {
    comment.attachments = all_attachments
        .iter()
        .filter(|a| a.comment_id == Some(comment.id))
        .cloned()
        .collect();
}
```

> 実装の詳細は `backend/src/handlers/tickets.rs` の `fetch_ticket_detail` 関数を参照してください。

---

## Evidence（参考公式ドキュメント）

> **axum::Router** — "The router type for composing handlers and services."
> https://docs.rs/axum/latest/axum/struct.Router.html

> **axum::routing** — "Utilities for defining routes."
> https://docs.rs/axum/latest/axum/routing/index.html

> **axum::extract::Path** — "Extractor that will get captures from the URL."
> https://docs.rs/axum/latest/axum/extract/struct.Path.html

> **axum::extract::Query** — "Extractor that deserializes query strings into some type."
> https://docs.rs/axum/latest/axum/extract/struct.Query.html
