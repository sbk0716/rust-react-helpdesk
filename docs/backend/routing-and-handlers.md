# ルーティングとハンドラ

Axum のルーティングの仕組みと、各ハンドラの実装パターンを解説します。

## ルートツリー

main.rs で `Router::new()` に `.route()` と `.nest()` を使ってルートを登録しています。`.nest()` はプレフィックスを付けてサブルーターを組み込みます。

以下の図は全 API エンドポイントの構成です。

```mermaid
graph TD
    subgraph /api
        H[GET /health]
    end
    subgraph /api/tickets
        TL[GET / -- 一覧]
        TC[POST / -- 作成]
        TG[GET /:id -- 詳細]
        TU[PUT /:id -- 更新]
        TD[DELETE /:id -- 削除]
    end
    subgraph /api/tickets/:id/comments
        CL[GET / -- 一覧]
        CC[POST / -- 作成]
        CD[DELETE /:id -- 削除]
    end
    subgraph /api/tickets/:id/attachments
        AU[POST / -- アップロード]
        ACU[POST /:cid/attachments -- コメントへ添付]
    end
    subgraph /api/categories
        CAL[GET / -- 一覧]
        CAC[POST / -- 作成]
        CAG[GET /:id -- 詳細]
        CAU[PUT /:id -- 更新]
        CAD[DELETE /:id -- 削除]
    end
    subgraph /api/attachments
        ADL[GET /:id/download -- DL]
        ADE[DELETE /:id -- 削除]
        ASM[POST /:id/summarize -- AI要約]
    end
    subgraph /api/dashboard
        DS[GET /stats -- 統計]
    end
```

ルート定義は `backend/src/routes/` 配下のファイルを参照してください。

## Extractor パターン

Axum のハンドラは引数の型でリクエストから値を自動抽出します。以下はこのプロジェクトで使われている Extractor の組み合わせです。

| ハンドラ例 | Extractor | 取り出すもの |
|---|---|---|
| `tickets::list` | `State`, `Query` | 共有状態、クエリパラメータ |
| `tickets::get` | `State`, `Path` | 共有状態、パスパラメータ（UUID） |
| `tickets::create` | `State`, `Json` | 共有状態、JSON リクエストボディ |
| `tickets::update` | `State`, `Path`, `Json` | 共有状態、UUID、JSON ボディ |
| `attachments::upload` | `State`, `Path`, `Multipart` | 共有状態、UUID、マルチパートフォーム |

> Extractor の基本は [非同期処理・並行処理 — State エクストラクタ](./rust-async-and-concurrency.md#state-エクストラクタ) を参照してください。

## ハンドラパターン

### List パターン — 一覧取得 + フィルタ + ページネーション

`tickets::list` が最も複雑な実装です。動的に WHERE 条件を構築し、COUNT と SELECT の 2 クエリを実行します。

**ポイント:**

- `params.status.is_some()` のチェックで動的に条件を追加
- `bind_index` を手動でインクリメントして `$1`, `$2`, ... を管理
- COUNT クエリと DATA クエリの両方に同じ bind パラメータを適用
- `LIMIT` / `OFFSET` で DB レベルのページネーション

実装は `backend/src/handlers/tickets.rs` の `list` 関数を参照してください。

### Get パターン — 単一リソース取得

```
fetch_optional → .ok_or_else(|| AppError::NotFound) → Json
```

`fetch_optional` が `None` を返した場合、`.ok_or_else()` で `AppError::NotFound` に変換します。

### Create パターン — リソース作成

1. バリデーション（タイトル空チェック等）
2. `INSERT ... RETURNING *` で挿入と取得を 1 クエリで実行
3. `StatusCode::CREATED` (201) と Json を返す

### Update パターン — 部分更新

1. 存在確認（`fetch_optional` + NotFound チェック）
2. `COALESCE($2, title)` で送信されたフィールドのみ更新
3. `category_id` は `Option<Option<Uuid>>` パターンで「変更しない / NULL にする / 新しい値」を区別

### Delete パターン — リソース削除

1. 関連する Blob ファイルを先に削除（DB の CASCADE では Blob は消えないため）
2. `DELETE` を実行
3. `rows_affected() == 0` なら NotFound
4. `StatusCode::NO_CONTENT` (204) を返す

## チケット詳細取得（fetch_ticket_detail）

チケット詳細は単一クエリでは取得できず、3 つのクエリを組み合わせてネストされた JSON を構築しています。

```mermaid
sequenceDiagram
    autonumber
    participant H as Handler
    participant DB as PostgreSQL

    H->>DB: SELECT ticket + category（LEFT JOIN）
    DB-->>H: TicketWithCategoryRow
    H->>DB: SELECT comments WHERE ticket_id
    DB-->>H: Vec of Comment
    H->>DB: SELECT attachments WHERE ticket_id OR comment_id IN (...)
    DB-->>H: Vec of Attachment
    H->>H: Attachment を ticket 直属とコメント別に振り分け
    H->>H: TicketDetail を組み立て
```

**振り分けロジック:**

- `ticket_id == Some(id) && comment_id.is_none()` → チケット直属の添付ファイル
- `comment_id == Some(c.id)` → そのコメントの添付ファイル

1 回のクエリで全添付ファイルを取得し、Rust 側で振り分けることで、N+1 問題を回避しています。

実装は `backend/src/handlers/tickets.rs` の `fetch_ticket_detail` 関数を参照してください。

## 次に読むドキュメント

- [サービス層](./services.md) — ハンドラから呼ばれる Blob Storage と AI 要約サービス
- [API リファレンス](../api-reference.md) — 各エンドポイントの仕様（リクエスト/レスポンス形式）
