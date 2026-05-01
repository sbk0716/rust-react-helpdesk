# 起動とライフサイクル

`backend/src/main.rs` でアプリケーションがどのように起動するかを解説します。

## 起動シーケンス

main.rs の `main()` 関数は 9 つのステップで構成されています。以下の図は各ステップの依存関係を示しています。

```mermaid
sequenceDiagram
    autonumber
    participant M as main()
    participant ENV as dotenvy
    participant LOG as tracing
    participant CFG as AppConfig
    participant DB as PgPool
    participant MIG as sqlx::migrate!
    participant BLOB as BlobStorageService
    participant AI as AiSummarizationService
    participant R as Router

    M->>ENV: .env ファイル読み込み
    M->>LOG: ログ初期化
    M->>CFG: 環境変数から設定読み込み
    M->>DB: コネクションプール作成
    M->>MIG: マイグレーション実行（リトライ付き）
    M->>BLOB: Blob Storage 初期化
    M->>AI: AI サービス初期化
    M->>R: ルーター構築 + State 注入
    M->>M: サーバー起動（listen）
```

### Step 1: .env ファイル読み込み

`dotenvy::dotenv().ok()` でプロジェクトルートの `.env` ファイルを読み込みます。`.ok()` を使うことで、ファイルが存在しない場合でもエラーにならず無視します（Docker 環境では `environment:` で直接注入するため）。

### Step 2: ログ初期化

`tracing_subscriber` でログ出力を設定します。`RUST_LOG` 環境変数でログレベルを制御でき、未設定時は `helpdesk_backend=info,tower_http=info` がデフォルトです。

### Step 3: 設定読み込み

`AppConfig::from_env()` で環境変数を読み込みます（`backend/src/config.rs`）。`DATABASE_URL` と `AZURE_STORAGE_CONNECTION_STRING` は必須で、未設定時はパニック（プロセス停止）します。AI 関連の設定は `Option<String>` で、未設定でもアプリケーションは起動します。

### Step 4: DB コネクションプール作成

`db::create_pool()` で sqlx の `PgPool` を作成します。`max_connections(10)` で同時接続数を制限しています。プールを使うことで、リクエストごとにコネクションを張り直すオーバーヘッドを回避できます。

### Step 5: マイグレーション実行

`sqlx::migrate!("./migrations")` マクロがコンパイル時にマイグレーションファイルを埋め込み、実行時に DB に適用します。

`run_migrations_with_retry()` 関数がリトライロジックを担います。

- 最大 **3 回**リトライ、**5 秒間隔**で再試行（`MIGRATION_MAX_RETRIES`, `MIGRATION_RETRY_INTERVAL_SECS` 定数）
- 全リトライが失敗した場合、以下のリカバリ手順をログに出力して `exit(1)` で終了:
  1. DB 接続確認: `docker compose exec db pg_isready`
  2. マイグレーション状況確認: `./scripts/db-manage.sh status`
  3. バックアップ: `./scripts/db-manage.sh backup`
  4. 失敗レコード削除: `./scripts/db-manage.sh reset-failed`
  5. 最終手段（データ消失）: `docker compose down -v`

> DB 管理スクリプトの詳細は [インフラストラクチャ](../infrastructure.md) を参照してください。

### Step 6: Blob Storage 初期化

Azure Blob Storage（ローカルでは Azurite エミュレータ）への接続を確立し、ファイル保存用コンテナの存在を確認します。

`parse_connection_string()` というヘルパー関数で、Azurite の接続文字列（`AccountName=...;AccountKey=...;BlobEndpoint=...`）をパースしています。Azure SDK の `CloudLocation::Custom` を使い、カスタムエンドポイント（Azurite）に接続します。

### Step 7: AI サービス初期化

`AiSummarizationService::new()` でサービスインスタンスを作成します。`is_available()` で必要な設定がすべて揃っているかをチェックし、結果をログに出力します。設定が不足していてもアプリケーションは正常に起動します。

### Step 8: ルーター構築

Axum の `Router` に全ルートを登録し、CORS ミドルウェアとトレーシングミドルウェアを設定します。`.with_state(state)` で `Arc<AppState>` を全ルートに注入します。

### Step 9: サーバー起動

`tokio::net::TcpListener` でポートをバインドし、`axum::serve()` でリクエストの受付を開始します。

## なぜ Arc\<AppState> が必要か

Axum は各リクエストを tokio のタスクとして非同期に処理します。複数のタスクが同時に `AppState` にアクセスするため、スレッドセーフな共有が必要です。

- `Arc` がないと、`AppState` の所有権を複数のタスクに渡せない
- `PgPool` 自体は内部的にスレッドセーフだが、`AppState` 構造体全体を共有するために `Arc` が必要

> `Arc` の詳細は [非同期処理・並行処理](./rust-async-and-concurrency.md#arc参照カウント付きスマートポインタ) を参照してください。

## 次に読むドキュメント

- [エラーハンドリング](./error-handling.md) — ハンドラが返すエラーの仕組み
- [ルーティングとハンドラ](./routing-and-handlers.md) — Step 8 で登録されるルートの詳細
