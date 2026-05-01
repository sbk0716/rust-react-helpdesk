# エラーを適切に返したい — AppError・IntoResponse

**目的**: AppError の設計と IntoResponse によるエラー→HTTPレスポンス変換の仕組みを理解する

---

> 第 5 章で `State` パターンによる依存注入を学びました。本章では、ハンドラーが返すエラーがどのように HTTP レスポンスに変換されるかを解説します。`backend/src/error.rs` で定義されている `AppError` が中心です。

## 全体像

以下の図は、エラーがどのように発生し、最終的に HTTP レスポンスに変換されるかを示しています。

```mermaid
graph TD
    subgraph エラーソース
        SQL[sqlx::Error]
        AZURE[azure_storage::Error]
        REQ[reqwest::Error]
        MANUAL[ハンドラーで明示的に生成]
    end

    SQL -->|"From トレイト"| DB_ERR[AppError::Database]
    AZURE -->|"From impl"| INT1[AppError::Internal]
    REQ -->|"From impl"| INT2[AppError::Internal]
    MANUAL -->|"直接生成"| NF[AppError::NotFound]
    MANUAL -->|"直接生成"| BR[AppError::BadRequest]
    MANUAL -->|"直接生成"| CF[AppError::Conflict]
    MANUAL -->|"直接生成"| AI[AppError::AiServiceUnavailable]

    DB_ERR -->|"IntoResponse"| H500[HTTP 500]
    INT1 -->|"IntoResponse"| H500
    INT2 -->|"IntoResponse"| H500
    NF -->|"IntoResponse"| H404[HTTP 404]
    BR -->|"IntoResponse"| H400[HTTP 400]
    CF -->|"IntoResponse"| H409[HTTP 409]
    AI -->|"IntoResponse"| H503[HTTP 503]
```

## AppError

`AppError` は `thiserror` クレートの `#[derive(Error)]` を使って定義された enum です。各バリアント（列挙子）が異なるエラーの種類を表します。

| バリアント | HTTP ステータス | 用途 |
|---|---|---|
| `NotFound(String)` | 404 | リソースが見つからない |
| `BadRequest(String)` | 400 | リクエストが不正（バリデーションエラー等） |
| `Conflict(String)` | 409 | 重複（カテゴリ名の重複等） |
| `AiServiceUnavailable` | 503 | AI 機能が未設定 |
| `Internal(String)` | 500 | 内部エラー |
| `Database(sqlx::Error)` | 500 | DB エラー |

`thiserror` の `#[error("...")]` 属性がユーザー向けのエラーメッセージを定義し、`Display` トレイトを自動実装します。

## IntoResponse — エラーを HTTP レスポンスに変換

Axum ではハンドラーの戻り値の型が `IntoResponse` トレイトを実装していれば、自動的に HTTP レスポンスに変換されます。

`AppError` の `IntoResponse` 実装では、バリアントに応じた HTTP ステータスコードと JSON ボディを返します。JSON ボディは以下の形式です：

```json
{
  "error": {
    "code": "NOT_FOUND",
    "message": "リソースが見つかりません: チケット"
  }
}
```

以下が `backend/src/error.rs` での実装です。

```rust
impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        // match でエラーの種類に応じた HTTP ステータスコードとエラーコード文字列を決定。
        // &self で参照マッチしているため、self の所有権はまだ使えます（後で self.to_string() に必要）。
        let (status, code) = match &self {
            AppError::NotFound(_) => (StatusCode::NOT_FOUND, "NOT_FOUND"),
            AppError::BadRequest(_) => (StatusCode::BAD_REQUEST, "BAD_REQUEST"),
            AppError::Conflict(_) => (StatusCode::CONFLICT, "CONFLICT"),
            AppError::AiServiceUnavailable => {
                (StatusCode::SERVICE_UNAVAILABLE, "AI_SERVICE_UNAVAILABLE")
            }
            // | はパターンの OR。Internal と Database は同じ 500 にまとめています。
            AppError::Internal(_) | AppError::Database(_) => {
                (StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL_SERVER_ERROR")
            }
        };

        // serde_json::json! マクロで JSON 値をインラインで構築します。
        // self.to_string() は #[error("...")] で自動生成された Display の出力を使います。
        let body = serde_json::json!({
            "error": {
                "code": code,
                "message": self.to_string()
            }
        });

        // (StatusCode, Json<T>) のタプルは Axum が IntoResponse を実装しています。
        // このタプル形式でステータスコード付きの JSON レスポンスを簡潔に返せます。
        (status, Json(body)).into_response()
    }
}
```

## From トレイト — 自動エラー変換

`From` トレイトを実装すると、`?` 演算子で自動的にエラー型を変換できます。

| 変換元 | 変換先 | 方法 |
|---|---|---|
| `sqlx::Error` | `AppError::Database` | `#[from]` 属性（thiserror が自動生成） |
| `azure_storage::Error` | `AppError::Internal` | 手動の `From` impl |
| `reqwest::Error` | `AppError::Internal` | 手動の `From` impl |

これにより、ハンドラー内で `?` を使うだけで、DB エラーや HTTP クライアントエラーが自動的に適切な `AppError` バリアントに変換されます。

## ? 演算子のエラー伝播チェーン

典型的なハンドラーの処理フロー:

1. ハンドラーの戻り値は `Result<Json<...>, AppError>`
2. sqlx の `.fetch_optional()` が `Result<Option<T>, sqlx::Error>` を返す
3. `?` で `sqlx::Error` → `AppError::Database` に変換
4. `.ok_or_else()` で `None` → `AppError::NotFound` に変換
5. 最終的に Axum が `AppError` の `IntoResponse` を呼んで HTTP レスポンスを生成

この仕組みにより、ハンドラーの本体は正常系のロジックに集中でき、エラー処理は型システムが自動的に行います。

## DB 制約違反の検出

カテゴリ作成時の名前重複など、DB の制約違反は `sqlx::Error::Database` として返されます。ハンドラー内で `.constraint()` メソッドにより違反した制約名を取得し、`AppError::Conflict` に変換します。

```rust
// handlers/categories.rs での実装パターン
pub async fn create(
    State(state): State<SharedState>,
    Json(body): Json<CreateCategoryRequest>,
) -> Result<(StatusCode, Json<Category>), AppError> {
    let result = sqlx::query_as::<_, Category>(
        "INSERT INTO helpdesk.category (name) VALUES ($1) RETURNING *"
    )
    .bind(&body.name)
    .fetch_one(&state.db)
    .await;

    match result {
        Ok(category) => Ok((StatusCode::CREATED, Json(category))),
        Err(e) => {
            // sqlx::Error::Database の中身を参照で取得
            if let sqlx::Error::Database(ref db_err) = e {
                // .constraint() で違反した制約名を取得
                if db_err.constraint() == Some("category_name_key") {
                    return Err(AppError::Conflict(format!(
                        "カテゴリ名 '{}' は既に存在します", body.name
                    )));
                }
            }
            Err(AppError::Database(e))
        }
    }
}
```

## エラーフロー実例 — 外部 API からのエラー伝播

Azure AI サービスの呼び出しが失敗した場合のエラーフローを例に、`?` 演算子によるエラー伝播を追います。

```
reqwest::Error（HTTPタイムアウト）
  ↓ From<reqwest::Error> for AppError（自動変換）
AppError::Internal("HTTP error: request timed out")
  ↓ IntoResponse（自動変換）
HTTP 500 { "error": { "code": "INTERNAL_SERVER_ERROR", "message": "HTTP error: ..." } }
```

```rust
// services/ai_summarization.rs
let response = self.client
    .post(&url)
    .header("Ocp-Apim-Subscription-Key", &key)
    .json(&request_body)
    .send()        // → Result<Response, reqwest::Error>
    .await?;       // reqwest::Error → AppError::Internal（From トレイトで自動変換）
```

この `?` の裏側で起きていること:

1. `.send().await` が `Err(reqwest::Error)` を返す
2. `?` が `From<reqwest::Error> for AppError` を呼び出す
3. `AppError::Internal(format!("HTTP error: {}", e))` が生成される
4. ハンドラーの戻り値 `Result<..., AppError>` の `Err` として返される
5. Axum が `AppError` の `IntoResponse` 実装を呼んで HTTP 500 を返す

> 第10章「Result / Option / ? を使いこなしたい」で `?` 演算子と From トレイトの基礎を解説しています。

---

## Evidence（参考公式ドキュメント）

> **axum::response::IntoResponse** — "Trait for generating responses. Types that implement IntoResponse can be returned from handlers."
> https://docs.rs/axum/latest/axum/response/trait.IntoResponse.html

> **thiserror** — "This library provides a convenient derive macro for the standard library's std::error::Error trait."
> https://docs.rs/thiserror/latest/thiserror/

> **std::convert::From** — "Used to do value-to-value conversions while consuming the input value. It is the reciprocal of Into."
> https://doc.rust-lang.org/std/convert/trait.From.html
