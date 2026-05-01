# バックエンド実装（Rust + Axum）

## Cargo.toml

```toml
[package]
name = "helpdesk-backend"
version = "0.1.0"
edition = "2021"

[dependencies]
axum = { version = "0.8", features = ["multipart"] }
tokio = { version = "1", features = ["full"] }
sqlx = { version = "0.8", features = [
    "runtime-tokio",
    "tls-rustls",
    "postgres",
    "uuid",
    "chrono",
    "migrate",
] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
uuid = { version = "1", features = ["v4", "serde"] }
chrono = { version = "0.4", features = ["serde"] }
tower-http = { version = "0.6", features = ["cors", "trace"] }
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter"] }
azure_storage_blobs = "0.21"
azure_storage = "0.21"
reqwest = { version = "0.12", features = ["json", "rustls-tls"], default-features = false }
dotenvy = "0.15"
thiserror = "2"
```

> **注意**: クレートのバージョンは実装時点の最新安定版に合わせて調整すること。特に `azure_storage_blobs` / `azure_storage` は API の変更が多いため、互換性を確認する。

## 環境変数

| 変数名 | 必須 | デフォルト | 説明 |
|--------|------|-----------|------|
| `DATABASE_URL` | Yes | — | PostgreSQL 接続文字列 |
| `SERVER_HOST` | No | `0.0.0.0` | バインドホスト |
| `SERVER_PORT` | No | `8080` | バインドポート |
| `AZURE_STORAGE_CONNECTION_STRING` | Yes | — | Azurite 接続文字列 |
| `AZURE_STORAGE_CONTAINER_NAME` | No | `attachments` | Blob コンテナ名 |
| `AZURE_DOCUMENT_INTELLIGENCE_ENDPOINT` | No | — | Document Intelligence エンドポイント |
| `AZURE_DOCUMENT_INTELLIGENCE_KEY` | No | — | Document Intelligence キー |
| `AZURE_OPENAI_ENDPOINT` | No | — | Azure OpenAI エンドポイント |
| `AZURE_OPENAI_API_KEY` | No | — | Azure OpenAI キー |
| `AZURE_OPENAI_DEPLOYMENT_NAME` | No | — | Azure OpenAI デプロイメント名 |

`DATABASE_URL` の例:

```
postgres://helpdesk:helpdesk@db:5432/helpdesk?options=-c search_path%3Dhelpdesk
```

Azurite のデフォルト接続文字列:

```
DefaultEndpointsProtocol=http;AccountName=devstoreaccount1;AccountKey=Eby8vdM02xNOcqFlqUwJPLlmEtlCDXJ1OUzFT50uSRZ6IFsuFq2UVErCz4I6tq/K1SZFPTOtr/KBHBeksoGMGw==;BlobEndpoint=http://azurite:10000/devstoreaccount1;
```

## 設定構造体 (`config.rs`)

```rust
pub struct AppConfig {
    pub database_url: String,
    pub server_host: String,
    pub server_port: u16,
    pub azure_storage_connection_string: String,
    pub azure_storage_container_name: String,
    // AI 関連（全て Option — 未設定でも起動可能）
    pub azure_doc_intelligence_endpoint: Option<String>,
    pub azure_doc_intelligence_key: Option<String>,
    pub azure_openai_endpoint: Option<String>,
    pub azure_openai_key: Option<String>,
    pub azure_openai_deployment_name: Option<String>,
}
```

環境変数から読み込み、AI 関連は `Option` として扱う。`dotenvy::dotenv().ok()` で `.env` ファイルがあれば読み込む。

## アプリケーション状態 (`AppState`)

```rust
use std::sync::Arc;

pub struct AppState {
    pub db: sqlx::PgPool,
    pub blob_client: azure_storage_blobs::prelude::ContainerClient,
    pub config: AppConfig,
}

pub type SharedState = Arc<AppState>;
```

Axum の `State` エクストラクタで各ハンドラーに渡す。

## エラーハンドリング (`error.rs`)

```rust
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json};

#[derive(thiserror::Error, Debug)]
pub enum AppError {
    #[error("リソースが見つかりません: {0}")]
    NotFound(String),

    #[error("リクエストが不正です: {0}")]
    BadRequest(String),

    #[error("リソースが競合しています: {0}")]
    Conflict(String),

    #[error("AI機能が設定されていません")]
    AiServiceUnavailable,

    #[error("内部エラー: {0}")]
    Internal(#[from] anyhow::Error),

    #[error("データベースエラー: {0}")]
    Database(#[from] sqlx::Error),
}

impl IntoResponse for AppError {
    fn into_response(self) -> axum::response::Response {
        let (status, code) = match &self {
            AppError::NotFound(_) => (StatusCode::NOT_FOUND, "NOT_FOUND"),
            AppError::BadRequest(_) => (StatusCode::BAD_REQUEST, "BAD_REQUEST"),
            AppError::Conflict(_) => (StatusCode::CONFLICT, "CONFLICT"),
            AppError::AiServiceUnavailable => (StatusCode::SERVICE_UNAVAILABLE, "AI_SERVICE_UNAVAILABLE"),
            AppError::Internal(_) | AppError::Database(_) => (StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL_SERVER_ERROR"),
        };
        let body = serde_json::json!({
            "error": {
                "code": code,
                "message": self.to_string()
            }
        });
        (status, Json(body)).into_response()
    }
}
```

`sqlx::Error` のうちユニーク制約違反は `Conflict` にマッピングする。

## ルーター構成 (`main.rs`)

```rust
#[tokio::main]
async fn main() {
    // 1. 設定読み込み
    // 2. tracing 初期化
    // 3. DB プール作成 & マイグレーション実行
    // 4. Blob コンテナクライアント作成 & コンテナ存在確認（なければ作成）
    // 5. AppState 構築
    // 6. ルーター構築
    // 7. サーバー起動

    let app = Router::new()
        .route("/api/health", get(handlers::health::health_check))
        .nest("/api/tickets", routes::tickets::router())
        .nest("/api/categories", routes::categories::router())
        .nest("/api/attachments", routes::attachments::router())
        .nest("/api/dashboard", routes::dashboard::router())
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state);
}
```

### tickets ルーター (`routes/tickets.rs`)

```rust
pub fn router() -> Router<SharedState> {
    Router::new()
        .route("/", get(handlers::tickets::list).post(handlers::tickets::create))
        .route("/{id}", get(handlers::tickets::get).put(handlers::tickets::update).delete(handlers::tickets::delete))
        .route("/{ticket_id}/comments", get(handlers::comments::list).post(handlers::comments::create))
        .route("/{ticket_id}/comments/{id}", delete(handlers::comments::delete))
        .route("/{ticket_id}/attachments", post(handlers::attachments::upload_to_ticket))
        .route("/{ticket_id}/comments/{comment_id}/attachments", post(handlers::attachments::upload_to_comment))
}
```

### categories ルーター (`routes/categories.rs`)

```rust
pub fn router() -> Router<SharedState> {
    Router::new()
        .route("/", get(handlers::categories::list).post(handlers::categories::create))
        .route("/{id}", get(handlers::categories::get).put(handlers::categories::update).delete(handlers::categories::delete))
}
```

### attachments ルーター (`routes/attachments.rs`)

```rust
pub fn router() -> Router<SharedState> {
    Router::new()
        .route("/{id}/download", get(handlers::attachments::download))
        .route("/{id}", delete(handlers::attachments::delete))
        .route("/{id}/summarize", post(handlers::attachments::summarize))
}
```

### dashboard ルーター (`routes/dashboard.rs`)

```rust
pub fn router() -> Router<SharedState> {
    Router::new()
        .route("/stats", get(handlers::dashboard::stats))
}
```

## モデル (`models/`)

各テーブルに対応する構造体を定義する。`sqlx::FromRow` と `serde::Serialize` を derive する。

```rust
// models/ticket.rs
#[derive(Debug, sqlx::FromRow, serde::Serialize)]
pub struct Ticket {
    pub id: uuid::Uuid,
    pub title: String,
    pub description: Option<String>,
    pub status: String,        // DB の Enum は文字列として取得
    pub priority: String,
    pub category_id: Option<uuid::Uuid>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}
```

リクエストボディ用の構造体は `serde::Deserialize` を derive する。

```rust
#[derive(Debug, serde::Deserialize)]
pub struct CreateTicketRequest {
    pub title: String,
    pub description: Option<String>,
    pub priority: Option<String>,
    pub category_id: Option<uuid::Uuid>,
}

#[derive(Debug, serde::Deserialize)]
pub struct UpdateTicketRequest {
    pub title: Option<String>,
    pub description: Option<String>,
    pub status: Option<String>,
    pub priority: Option<String>,
    pub category_id: Option<Option<uuid::Uuid>>,  // null で紐付け解除
}
```

## ハンドラー実装パターン

### 一覧取得（ページネーション + フィルタ）

```rust
pub async fn list(
    State(state): State<SharedState>,
    Query(params): Query<ListTicketsParams>,
) -> Result<Json<PaginatedResponse<TicketWithCategory>>, AppError> {
    // 1. クエリパラメータのバリデーション（per_page 上限など）
    // 2. COUNT クエリで総件数取得
    // 3. SELECT クエリで該当ページのデータ取得（JOIN で category 名も取得）
    // 4. PaginatedResponse を構築して返す
}
```

### 作成

```rust
pub async fn create(
    State(state): State<SharedState>,
    Json(body): Json<CreateTicketRequest>,
) -> Result<(StatusCode, Json<TicketDetail>), AppError> {
    // 1. バリデーション（title 必須など）
    // 2. INSERT ... RETURNING で挿入
    // 3. (StatusCode::CREATED, Json(ticket)) を返す
}
```

### 更新

```rust
pub async fn update(
    State(state): State<SharedState>,
    Path(id): Path<uuid::Uuid>,
    Json(body): Json<UpdateTicketRequest>,
) -> Result<Json<TicketDetail>, AppError> {
    // 1. 既存レコードの存在確認（なければ NotFound）
    // 2. 送信されたフィールドのみ更新（COALESCE パターンまたは動的クエリ構築）
    // 3. 更新後のレコードを返す
}
```

## Blob Storage サービス (`services/blob_storage.rs`)

```rust
pub struct BlobStorageService {
    container_client: ContainerClient,
}

impl BlobStorageService {
    /// コンテナが存在しなければ作成する（起動時に呼ぶ）
    pub async fn ensure_container_exists(&self) -> Result<()>;

    /// ファイルをアップロードし、blob_path を返す
    /// blob_path 形式: "{ticket_id}/{uuid}_{original_filename}"
    pub async fn upload(&self, ticket_id: Uuid, file_name: &str, data: Vec<u8>, content_type: &str) -> Result<String>;

    /// Blob をダウンロードしてバイト列を返す
    pub async fn download(&self, blob_path: &str) -> Result<Vec<u8>>;

    /// Blob を削除する
    pub async fn delete(&self, blob_path: &str) -> Result<()>;
}
```

## AI 要約サービス (`services/ai_summarization.rs`)

2段階の処理:

1. **Azure Document Intelligence**: 添付ファイルからテキストを抽出
   - `POST {endpoint}/documentintelligence/documentModels/prebuilt-read:analyze?api-version=2024-11-30`
   - ヘッダー: `Ocp-Apim-Subscription-Key: {key}`
   - ボディ: ファイルのバイナリ（`application/octet-stream`）
   - レスポンスの `Operation-Location` をポーリングして結果を取得

2. **Azure OpenAI**: 抽出テキストを要約
   - `POST {endpoint}/openai/deployments/{deployment}/chat/completions?api-version=2024-10-21`
   - ヘッダー: `api-key: {key}`
   - システムプロンプト: 「以下のドキュメント内容を日本語で簡潔に要約してください」
   - ユーザーメッセージ: 抽出されたテキスト

```rust
pub struct AiSummarizationService {
    config: AppConfig,
    http_client: reqwest::Client,
}

impl AiSummarizationService {
    /// AI サービスが利用可能かどうかを返す
    pub fn is_available(&self) -> bool;

    /// ファイルの内容を要約する
    pub async fn summarize(&self, file_data: Vec<u8>) -> Result<String, AppError>;
}
```

`is_available()` が `false` の場合、ハンドラーは `AppError::AiServiceUnavailable` を返す。

## 起動時の処理 (`main.rs`)

```rust
// 1. dotenvy::dotenv().ok();
// 2. tracing_subscriber の初期化
// 3. AppConfig の読み込み
// 4. sqlx::PgPool の作成
// 5. sqlx::migrate!("./migrations").run(&pool).await — マイグレーション実行
// 6. BlobStorageService の初期化 & コンテナ作成
// 7. AppState の構築
// 8. Router の構築
// 9. axum::serve で起動
```

マイグレーションは起動時に自動実行される。別途マイグレーションコマンドを実行する必要はない。
