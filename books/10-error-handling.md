# Result / Option / ? を使いこなしたい

**目的**: Rust のエラーハンドリングの基本（Result・Option・? 演算子・From トレイト）を Axum の AppError 実装に必要な範囲で理解する

---

> 第9章で所有権と借用の基本を学びました。本章では、Rust のエラーハンドリング（Result・Option・? 演算子）を理解し、Axum の AppError 実装に繋げます。第6章で実践的に扱った AppError を、ここでは Rust の基礎概念の視点から再整理します。

## Result<T, E> と ? 演算子

Rust には例外（try/catch）がなく、代わりに `Result<T, E>` 型でエラーを表現します。

- `Ok(value)` — 成功
- `Err(error)` — 失敗

`?` 演算子は「エラーなら即 return、成功なら値を取り出す」ショートカットです。

```rust
// ? がなければ match で書く必要がある
let row = sqlx::query_as::<_, Ticket>("SELECT ...")
    .fetch_optional(&state.db)
    .await?;  // sqlx::Error が発生したら AppError に変換して return
```

`?` が機能するためには、返り値の `Err` 型に変換できる `From` トレイトが実装されている必要があります。このプロジェクトでは `AppError` に `From<sqlx::Error>` 等が実装されています。詳しくは [エラーハンドリング — IntoResponse 実装](#エラーハンドリング--intoresponse-実装) を参照してください（本章後半）。

## Option<T>

値があるかないかを表す型です。`null` の代わりに使います。

- `Some(value)` — 値がある
- `None` — 値がない

よく使うメソッド:

| メソッド                    | 動作                                                    |
| --------------------------- | ------------------------------------------------------- |
| `.is_some()` / `.is_none()` | 値の有無を bool で返す                                  |
| `.unwrap()`                 | 値を取り出す（None ならパニック。テスト以外では避ける） |
| `.unwrap_or(default)`       | 値がなければデフォルト値                                |
| `.ok_or_else(\|\| error)`   | None を Err に変換（`?` と組み合わせて使う）            |

### Option<Option\<T>> パターン

チケット更新で `category_id` フィールドに使われている特殊なパターンです。

| JSON                       | Rust の値          | 意味                          |
| -------------------------- | ------------------ | ----------------------------- |
| フィールドなし             | `None`             | 変更しない                    |
| `"category_id": null`      | `Some(None)`       | NULL にセット（カテゴリ解除） |
| `"category_id": "uuid..."` | `Some(Some(uuid))` | 新しい値にセット              |

これにより「送信されなかった」と「明示的に null を送った」を区別できます。実装は `backend/src/models/ticket.rs` の `UpdateTicketRequest` を参照してください。

## unwrap() を使ってはいけない場面

### `unwrap()` の危険性

`unwrap()` は `Option` の `None` や `Result` の `Err` に対して呼ぶと **パニック（プログラムのクラッシュ）** します。Web サーバーではパニックが発生すると **そのリクエストの処理が中断** されます。

```rust
// ❌ 危険: データがなければサーバーがパニック
let ticket = sqlx::query_as::<_, Ticket>(...)
    .fetch_optional(&state.db)
    .await?
    .unwrap();  // ← None ならパニック！

// ✅ 安全: エラーを返して適切に処理
let ticket = sqlx::query_as::<_, Ticket>(...)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("チケット".to_string()))?;
    //           ^^ || はクロージャ（引数0個の無名関数）。論理ORではない
    // ↑ None なら AppError::NotFound を返す（パニックしない）
    // ok_or_else はクロージャを使うことで、None のときだけエラー値を生成する（遅延評価）
```

### unwrap の代替手段

| メソッド                   | 動作                        | 使うべき場面                                                           |
| -------------------------- | --------------------------- | ---------------------------------------------------------------------- |
| `.unwrap()`                | None/Err でパニック         | **テストコードのみ**                                                   |
| `.expect("メッセージ")`    | パニック + エラーメッセージ | 「ここで None/Err は論理的にありえない」場合（理由をメッセージに記載） |
| `.unwrap_or(デフォルト値)` | None ならデフォルト値       | フォールバック値がある場合                                             |
| `.unwrap_or_else(\|\| 式)` | None なら式を評価           | デフォルト値の計算が重い場合                                           |
| `.unwrap_or_default()`     | None なら型のデフォルト値   | `Default` トレイト実装済みの型                                         |
| `?` 演算子                 | Err/None を即 return        | 関数の戻り値が Result/Option の場合                                    |
| `if let Some(x)`           | パターンマッチ              | None の場合に別の処理をする場合                                        |

### このプロジェクトでの安全なパターン

```rust
// handlers/attachments.rs — unwrap_or でフォールバック
let file_name = field
    .file_name()
    .unwrap_or("unknown")       // ← ファイル名がなければ "unknown"
    .to_string();

let content_type = field
    .content_type()
    .unwrap_or("application/octet-stream")  // ← Content-Type がなければデフォルト
    .to_string();

// handlers/tickets.rs — unwrap_or でデフォルト値
let priority = body.priority.as_deref().unwrap_or("medium");
//                                      ↑ priority が None なら "medium"

let page = params.page.unwrap_or(1).max(1);
//                     ↑ page が None なら 1、0以下なら1に補正
```

### `expect()` が許容される場面

```rust
// 起動時の設定読み込み — ここで失敗したらサーバーを起動する意味がない
let database_url = std::env::var("DATABASE_URL")
    .expect("DATABASE_URL 環境変数が設定されていません");
// ↑ サーバー起動時の失敗はパニックで即終了してOK
// ↑ expect のメッセージで「何が問題か」を明確にする
```

## エラーハンドリング — IntoResponse 実装

> **基礎概念**: `Result<T, E>` と `?` 演算子の基本は [Result<T, E> と ? 演算子](#resultte-と--演算子) を参照してください。

### Axum のエラーハンドリングの仕組み

Axum のハンドラーが `Result<T, E>` を返す場合、`T` と `E` の両方が `IntoResponse` を実装している必要があります。このプロジェクトでは `AppError` が `IntoResponse` を実装しています。

### エラーの変換チェーン — `?` 演算子の裏側

ハンドラー内で `?` を使うと、以下の2段階でエラーが処理されます。

1. **From トレイトによる変換** — 各ライブラリのエラーが `AppError` に自動変換される（`#[from]` 属性または手動実装）
2. **IntoResponse による応答変換** — `AppError` が HTTP レスポンス（500 + JSON）に変換される

```mermaid
flowchart LR
    subgraph from ["① From 変換"]
        SqlxErr["sqlx::Error"] -->|"#[from]"| AppErr["AppError::Database"]
        AzureErr["azure_storage::Error"] -->|"手動 impl"| AppInt["AppError::Internal"]
        ReqwestErr["reqwest::Error"] -->|"手動 impl"| AppInt2["AppError::Internal"]
    end

    subgraph into ["② IntoResponse"]
        AppErr -->|"IntoResponse"| Resp1["500 + JSON"]
        AppInt -->|"IntoResponse"| Resp2["500 + JSON"]
        AppInt2 -->|"IntoResponse"| Resp3["500 + JSON"]
    end
```

### このプロジェクトの `AppError`（error.rs）— 完全解説

```rust
// ===== error.rs =====

// thiserror クレートが Display トレイトと Error トレイトを自動実装
#[derive(thiserror::Error, Debug)]
pub enum AppError {
    // #[error("...")] → Display トレイトの出力を定義
    // {0} → 1番目のフィールドの値を埋め込む
    #[error("リソースが見つかりません: {0}")]
    NotFound(String),                    // → 404 Not Found

    #[error("リクエストが不正です: {0}")]
    BadRequest(String),                  // → 400 Bad Request

    #[error("リソースが競合しています: {0}")]
    Conflict(String),                    // → 409 Conflict

    #[error("AI機能が設定されていません")]
    AiServiceUnavailable,                // → 503 Service Unavailable

    #[error("内部エラー: {0}")]
    Internal(String),                    // → 500 Internal Server Error

    // #[from] → From<sqlx::Error> for AppError を自動実装
    // これにより sqlx のエラーで ? を使うと自動的に AppError::Database に変換される
    #[error("データベースエラー: {0}")]
    Database(#[from] sqlx::Error),       // → 500 Internal Server Error
}

// Axum がエラーをHTTPレスポンスに変換するためのトレイト実装
impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        // パターンマッチでエラー種別 → (ステータスコード, エラーコード) に変換
        let (status, code) = match &self {
            AppError::NotFound(_) => (StatusCode::NOT_FOUND, "NOT_FOUND"),
            AppError::BadRequest(_) => (StatusCode::BAD_REQUEST, "BAD_REQUEST"),
            AppError::Conflict(_) => (StatusCode::CONFLICT, "CONFLICT"),
            AppError::AiServiceUnavailable => {
                (StatusCode::SERVICE_UNAVAILABLE, "AI_SERVICE_UNAVAILABLE")
            }
            AppError::Internal(_) | AppError::Database(_) => {
                (StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL_SERVER_ERROR")
            }
        };

        // JSON 形式のエラーレスポンスを構築
        let body = serde_json::json!({
            "error": {
                "code": code,
                "message": self.to_string()  // ← thiserror が生成した Display を利用
            }
        });

        // タプル (StatusCode, Json) も IntoResponse を実装している
        (status, Json(body)).into_response()
    }
}

// azure_storage::Error → AppError の手動変換
// #[from] は Database(sqlx::Error) に付与済み。azure_storage::Error は
// AppError::Internal(String) に変換したいが、フィールド型が String のため
// #[from] では自動変換できない → format!() で文字列に変換して手動実装
impl From<azure_storage::Error> for AppError {
    fn from(e: azure_storage::Error) -> Self {
        AppError::Internal(format!("Blob Storage エラー: {e}"))
    }
}

// reqwest::Error → AppError の手動変換
impl From<reqwest::Error> for AppError {
    fn from(e: reqwest::Error) -> Self {
        AppError::Internal(format!("HTTP リクエストエラー: {e}"))
    }
}
```

### `?` 演算子が行う変換の具体例

```rust
// handlers/attachments.rs の download ハンドラーより
pub async fn download(
    State(state): State<SharedState>,
    Path(id): Path<Uuid>,
) -> Result<Response, AppError> {
    // ① sqlx::Error → AppError::Database（#[from] で自動変換）
    let attachment = sqlx::query_as::<_, Attachment>(...)
        .fetch_optional(&state.db)
        .await?;  // ← sqlx::Error が発生 → ? が From::from() を呼ぶ → AppError::Database

    // ② Option → AppError（ok_or_else で手動変換）
    let attachment = attachment
        .ok_or_else(|| AppError::NotFound("添付ファイル".to_string()))?;
    //  ↑ None なら AppError::NotFound を返す

    // ③ azure_storage::Error → AppError::Internal（From impl で変換）
    let data = state.blob_service.download(&attachment.blob_path).await?;
    //  ↑ azure_storage::Error が発生 → ? が From::from() を呼ぶ → AppError::Internal

    // ...
}
```

## クイックリファレンス — エラーハンドリング

**エラーの流れ:**

```mermaid
flowchart LR
    A["ライブラリエラー<br/>（sqlx::Error 等）"] -->|"From 変換<br/>（? 演算子が自動呼出）"| B["AppError"]
    B -->|"IntoResponse"| C["HTTP レスポンス<br/>（JSON）"]
```

- `?` 演算子は `From::from()` を呼ぶ
- `#[from]` は 1 型につき 1 つ、残りは手動 `From` impl

**Handler トレイトエラーが出たら？**
1. `async fn` か確認
2. 引数順序を確認（`Json` / `Multipart` は最後）
3. 戻り値が `IntoResponse` を実装しているか確認
4. `#[debug_handler]` を付けて原因を特定

---

## Evidence（参考公式ドキュメント）

> **Rust Book: Result によるリカバリ可能なエラー** — "Most errors aren't serious enough to require the program to stop entirely."
> https://doc.rust-lang.org/book/ch09-02-recoverable-errors-with-result.html

> **std::option::Option** — "Type Option represents an optional value: every Option is either Some and contains a value, or None, and does not."
> https://doc.rust-lang.org/std/option/enum.Option.html

> **std::result::Result** — "Result is a type that represents either success (Ok) or failure (Err)."
> https://doc.rust-lang.org/std/result/enum.Result.html

> **thiserror** — "This library provides a convenient derive macro for the standard library's std::error::Error trait."
> https://docs.rs/thiserror/latest/thiserror/
