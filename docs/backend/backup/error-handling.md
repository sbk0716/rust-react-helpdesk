# エラーハンドリング

`backend/src/error.rs` で定義されている `AppError` を中心に、バックエンドのエラー処理の仕組みを解説します。

## 全体像

以下の図は、エラーがどのように発生し、最終的に HTTP レスポンスに変換されるかを示しています。

```mermaid
graph TD
    subgraph エラーソース
        SQL[sqlx::Error]
        AZURE[azure_storage::Error]
        REQ[reqwest::Error]
        MANUAL[ハンドラで明示的に生成]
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

Axum ではハンドラの戻り値の型が `IntoResponse` トレイトを実装していれば、自動的に HTTP レスポンスに変換されます。

`AppError` の `IntoResponse` 実装では、バリアントに応じた HTTP ステータスコードと JSON ボディを返します。JSON ボディは以下の形式です：

```json
{
  "error": {
    "code": "NOT_FOUND",
    "message": "リソースが見つかりません: チケット"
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

これにより、ハンドラ内で `?` を使うだけで、DB エラーや HTTP クライアントエラーが自動的に適切な `AppError` バリアントに変換されます。

## ? 演算子のエラー伝播チェーン

典型的なハンドラの処理フロー:

1. ハンドラの戻り値は `Result<Json<...>, AppError>`
2. sqlx の `.fetch_optional()` が `Result<Option<T>, sqlx::Error>` を返す
3. `?` で `sqlx::Error` → `AppError::Database` に変換
4. `.ok_or_else()` で `None` → `AppError::NotFound` に変換
5. 最終的に Axum が `AppError` の `IntoResponse` を呼んで HTTP レスポンスを生成

この仕組みにより、ハンドラの本体は正常系のロジックに集中でき、エラー処理は型システムが自動的に行います。

## DB 制約違反の検出

カテゴリ作成時の名前重複など、DB の制約違反は `sqlx::Error::Database` として返されます。ハンドラ内でエラーメッセージに特定の文字列が含まれるかチェックし、`AppError::Conflict` に変換する場合があります。

実装は `backend/src/handlers/categories.rs` を参照してください。

## 次に読むドキュメント

- [モデルとデータベース](./models-and-database.md) — ハンドラが使う構造体の定義
- [ルーティングとハンドラ](./routing-and-handlers.md) — エラー処理が実際に使われるハンドラの実装
