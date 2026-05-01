# モデルとデータベース

`backend/src/models/` 配下の構造体と、sqlx を使った DB アクセスのパターンを解説します。

## DB 行から JSON レスポンスへの変換

DB の行と API レスポンスでは構造が異なるため、複数の構造体を経由してデータを変換しています。以下の図はチケットの場合の変換フローです。

```mermaid
graph LR
    DB[(PostgreSQL の行)] -->|"sqlx::FromRow"| ROW[TicketWithCategoryRow]
    ROW -->|"From トレイト"| API[TicketWithCategory]
    API -->|"Serialize"| JSON[JSON レスポンス]
```

### なぜ 2 つの構造体が必要か

DB のクエリ結果と API レスポンスの形が異なるためです。

- **TicketWithCategoryRow**: DB の結果行をそのまま受ける。カテゴリ名は `category_name: Option<String>` というフラットなフィールド
- **TicketWithCategory**: API レスポンス用。カテゴリは `category: Option<CategoryRef>` というネストされたオブジェクト

`From<TicketWithCategoryRow> for TicketWithCategory` を実装し、`.into()` で変換しています。実装は `backend/src/models/ticket.rs` を参照してください。

## PostgreSQL Enum の扱い

DB 上の `helpdesk.ticket_status` 等の Enum 型は、SQL で `::text` にキャストして `String` として受け取っています。

```sql
SELECT t.status::text, t.priority::text FROM helpdesk.ticket t
```

Rust 側の構造体では `String` 型のフィールドとして定義し、sqlx の Enum マッピングは使用していません。これにより DB の Enum 値追加時にバックエンドの再コンパイルが不要になります。

## 主要な構造体パターン

### リクエスト構造体（Deserialize）

クライアントから受け取る JSON を表します。`Option<T>` のフィールドは JSON で省略可能です。

- `CreateTicketRequest` — `title` は必須、他はオプション
- `UpdateTicketRequest` — 全フィールドがオプション（部分更新）
- `ListTicketsParams` — クエリパラメータ（フィルタ・ページネーション）

### レスポンス構造体（Serialize）

API が返す JSON を表します。

- `TicketWithCategory` — チケット + ネストされたカテゴリ参照
- `TicketDetail` — チケット + コメント一覧 + 添付ファイル一覧
- `CommentWithAttachments` — コメント + 添付ファイル一覧

### DB 行構造体（FromRow）

sqlx の `query_as` で DB の結果行を受ける構造体です。`#[derive(sqlx::FromRow)]` によりカラム名とフィールド名が自動マッピングされます。

## PaginatedResponse\<T>

ページネーション付きのレスポンスを表すジェネリック構造体です（`backend/src/models/mod.rs`）。

`T: Serialize` というトレイト境界により、`Serialize` を実装した任意の型をデータとして持てます。チケット一覧で使用しています。

## Option\<Option\<Uuid>> パターン

`UpdateTicketRequest` の `category_id` フィールドで使われている二重 Option パターンです。

| JSON | Rust | 意味 |
|---|---|---|
| フィールドなし | `None` | 変更しない |
| `"category_id": null` | `Some(None)` | NULL にセット |
| `"category_id": "uuid..."` | `Some(Some(uuid))` | 新しい値にセット |

ハンドラでは `.is_some()` と `.flatten()` を組み合わせて SQL に渡しています。

```sql
-- $6: category_id が送信されたか（bool）
-- $7: 新しい category_id（null 可）
category_id = CASE WHEN $6 THEN $7 ELSE category_id END
```

## sqlx の主要パターン

### query_as — 型付きクエリ

```rust
sqlx::query_as::<_, TicketWithCategoryRow>("SELECT ...")
    .bind(id)
    .fetch_optional(&state.db)  // Option<TicketWithCategoryRow>
    .await?;
```

| メソッド | 戻り値 | 用途 |
|---|---|---|
| `.fetch_one()` | `T` | 1 行取得（0 行ならエラー） |
| `.fetch_optional()` | `Option<T>` | 0〜1 行取得 |
| `.fetch_all()` | `Vec<T>` | 全行取得 |
| `.execute()` | `QueryResult` | INSERT/UPDATE/DELETE |

### query_scalar — 単一値

```rust
sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM ...")
    .fetch_one(&state.db)
    .await?;
```

COUNT や EXISTS のような単一値を取得する場合に使います。

### bind — パラメータバインド

`.bind()` を SQL 内の `$1`, `$2`, ... に順番に対応させます。バインド順は `.bind()` の呼び出し順です。

## 次に読むドキュメント

- [ルーティングとハンドラ](./routing-and-handlers.md) — これらのモデルが実際に使われるハンドラの実装
- [データモデル](../data-model.md) — DB テーブルの定義
