# アプリを起動して動かしたい

**目的**: `main.rs` の起動シーケンスを理解し、各ステップが何をしているか把握する

> 第 1 章でアプリの全体像を確認しました。本章では、`main.rs` の起動シーケンスを追い、各初期化ステップが何をしているか把握します。

---

## 起動シーケンス

`main.rs` の `main()` 関数は 9 つのステップで構成されています。以下のシーケンス図は各ステップの実行順序を示しています。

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

## Step 1: .env ファイル読み込み（ローカル開発用）

`dotenvy::dotenv().ok()` でプロジェクトルートの `.env` ファイルを読み込み、中身をプロセスの環境変数にセットします。`.ok()` を使うことで、ファイルが存在しない場合でもエラーにならず無視します。

この仕組みは**ローカル開発を楽にするためのヘルパー**です。Step 3 の `AppConfig::from_env()` は `std::env::var()` で環境変数を読み取るだけなので、環境変数がどのように設定されたかは問いません。

| 環境 | 環境変数の設定方法 | `.env` ファイル |
|---|---|---|
| ローカル開発（cargo run） | `dotenvy` が `.env` から読み込み | 使用する |
| Docker Compose | `compose.yaml` の `environment:` で注入 | 不要 |
| 本番（ECS, Kubernetes 等） | タスク定義・マニフェスト、またはクラウドのシークレット管理サービス（例: AWS SSM Parameter Store / Secrets Manager）から注入 | 不要 |

> **ポイント**: アプリケーションコード（`config.rs`）は環境変数の**読み取り**だけを担い、環境変数の**供給方法**はデプロイ環境ごとに異なります。この分離により、コードを変更せず任意の環境で動作できます。

## Step 2: ログ初期化

`tracing_subscriber` でログ出力を設定します。`RUST_LOG` 環境変数でログレベルを制御でき、未設定時は `helpdesk_backend=info,tower_http=info` がデフォルトです。

## Step 3: 設定読み込み

`AppConfig::from_env()` で環境変数を読み込みます（`backend/src/config.rs`）。`DATABASE_URL` と `AZURE_STORAGE_CONNECTION_STRING` は必須で、未設定時はパニック（プロセス停止）します。AI 関連の設定は `Option<String>` で、未設定でもアプリケーションは起動します。

## Step 4: DB コネクションプール作成

`db::create_pool()` で sqlx の `PgPool` を作成します。`max_connections(10)` で同時接続数を制限しています。プールを使うことで、リクエストごとにコネクションを張り直すオーバーヘッドを回避できます。

> この `10` はローカル開発向けの値です。本番環境では PostgreSQL の `max_connections`（デフォルト 100）やアプリのレプリカ数に応じて調整してください。

## Step 5: マイグレーション実行

`sqlx::migrate!("./migrations")` マクロは、コンパイル時にマイグレーションファイルをバイナリに埋め込みます。実行時に、埋め込まれたマイグレーションを DB に適用します。

### マクロの展開結果

> この小セクションはマクロの内部動作の詳細です。初回は読み飛ばしても問題ありません。

「コンパイル時に埋め込む」とは具体的にどういうことでしょうか。`sqlx::migrate!("./migrations")` は、コンパイル時に `migrations/` ディレクトリを走査し、**`Migrator` 構造体リテラル**に展開されます。本プロジェクトの場合、概ね以下のようなコードになります。

```rust
// sqlx::migrate!("./migrations") の展開イメージ
::sqlx::migrate::Migrator {
    migrations: ::std::borrow::Cow::Borrowed(const { &[
        ::sqlx::migrate::Migration {
            version: 20260211000001,
            description: ::std::borrow::Cow::Borrowed("create schema"),
            migration_type: ::sqlx::migrate::MigrationType::Simple,
            // include_str!() で SQL の内容がバイナリに埋め込まれる
            sql: ::sqlx::SqlStr::from_static(
                include_str!(".../migrations/20260211000001_create_schema.sql")
            ),
            no_tx: false,
            // コンパイル時に計算した SHA-256 チェックサム
            checksum: ::std::borrow::Cow::Borrowed(&[0xa1, 0x2b, ...]),
        },
        // ... 残り 5 ファイル分の Migration が続く ...
    ] }),
    table_name: ::std::borrow::Cow::Borrowed("_sqlx_migrations"),
    ..::sqlx::migrate::Migrator::DEFAULT
}
```

ポイントは 3 つです。

- **`include_str!()`** で SQL ファイルの内容を `&'static str` としてバイナリに焼き込む。実行時にファイルを読む必要がない
- **チェックサム**もコンパイル時に計算済み。実行時に DB 側の `_sqlx_migrations` テーブルと照合し、改ざんや不整合を検知する
- **`Cow::Borrowed`** のみ使用しているため、ヒープ確保はゼロ

> マクロの展開結果を実際に確認するには `cargo expand` コマンドが使えます（`cargo install cargo-expand` + nightly ツールチェインが必要）。

### リトライロジック

`run_migrations_with_retry()` 関数がリトライロジックを担います。

- 最大 **3 回**リトライ、**5 秒間隔**で再試行
- 全リトライが失敗した場合、リカバリ手順をログに出力して `exit(1)` で終了

## Step 6: Blob Storage 初期化

Azure Blob Storage（ローカルでは Azurite エミュレータ）への接続を確立し、ファイル保存用コンテナの存在を確認します。

`parse_connection_string()` というヘルパー関数で、Azurite の接続文字列をパースしています。Azure SDK の `CloudLocation::Custom` を使い、カスタムエンドポイント（Azurite）に接続します。

## Step 7: AI サービス初期化

`AiSummarizationService::new()` でサービスインスタンスを作成します。`is_available()` で必要な設定がすべて揃っているかをチェックし、結果をログに出力します。設定が不足していてもアプリケーションは正常に起動します。

## Step 8: ルーター構築

Axum の `Router` に全ルートを登録し、CORS ミドルウェアとトレーシングミドルウェアを設定します。`.with_state(state)` で `Arc<AppState>` を全ルートに注入します。

> ルーティングの詳細は第 3 章、State の仕組みは第 5 章で解説します。

## Step 9: サーバー起動

`tokio::net::TcpListener` でポートをバインドし、`axum::serve()` でリクエストの受付を開始します。

> サーバー起動後、リクエストは Step 8 で登録したルートに従って処理されます。次の第 3 章でルーティングの全体像を解説します。

## なぜ AppState の共有に Arc が必要か

Axum は各リクエストを tokio のタスクとして非同期に処理します。複数のタスクが同時に `AppState` にアクセスするため、スレッドセーフな共有が必要です。本プロジェクトでは `Arc<AppState>` で全体をラップする方式を採用しています。

```rust
pub type SharedState = Arc<AppState>;
let state = Arc::new(AppState { db, blob_service, ai_service, config });
let app = Router::new().with_state(state);
```

`Arc<T>` は `Clone` を実装しているため、Axum がリクエストごとに clone しても参照カウントが増えるだけで安価です。

> **補足**: Axum 0.8 公式ドキュメントでは、フィールドごとに `Arc` で包み `#[derive(Clone)]` を付けるパターンも紹介されています。両パターンの詳細な比較・使い分けは第 5 章で解説しています。

> `Arc` の詳細は第 11 章「async/await・Arc・Send を理解したい」で解説します。

---

## Evidence（参考公式ドキュメント）

> **axum::serve** — "Serve the service with the supplied listener."
> https://docs.rs/axum/latest/axum/serve/fn.serve.html

> **sqlx::migrate!** — "Embeds migrations into the binary by expanding to a static instance of Migrator." マクロは `Migrator` 構造体リテラルに展開され、各 SQL ファイルは `include_str!()` でバイナリに埋め込まれる。
> https://docs.rs/sqlx/latest/sqlx/macro.migrate.html
>
> マクロの実装ソース（`expand_with_path` 関数）:
> https://github.com/launchbadge/sqlx/blob/main/sqlx-macros-core/src/migrate.rs

> **dotenvy** — "A well-maintained fork of the dotenv crate."
> https://docs.rs/dotenvy/latest/dotenvy/

> **tracing_subscriber** — "Utilities for implementing and composing tracing subscribers."
> https://docs.rs/tracing-subscriber/latest/tracing_subscriber/

> **tokio::net::TcpListener** — "A TCP socket server, listening for connections."
> https://docs.rs/tokio/latest/tokio/net/struct.TcpListener.html

> **axum::extract::State** — State パターンの詳細は第 5 章で解説。公式ドキュメント:
> https://docs.rs/axum/latest/axum/extract/struct.State.html
