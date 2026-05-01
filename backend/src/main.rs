// =============================================================================
// main.rs — アプリケーションのエントリポイント（起動シーケンス）
// =============================================================================
//
// このファイルはバイナリクレートのエントリポイントです。
// アプリケーション全体の初期化と起動を担当します。
//
// 起動シーケンス:
//   1. .env ファイル読み込み
//   2. ログ（tracing）初期化
//   3. 設定読み込み（環境変数 → AppConfig）
//   4. DB コネクションプール作成 & マイグレーション実行
//   5. Azure Blob Storage クライアント初期化
//   6. AI サービス初期化
//   7. AppState 構築（Arc で包んで共有可能にする）
//   8. Axum Router 構築（ルーティング + ミドルウェア）
//   9. TCP リスナーにバインドしてサーバー起動
//
// → 詳しくは docs/backend/startup-and-lifecycle.md 参照
// =============================================================================

// Arc: スレッド安全な参照カウント付きスマートポインタ。
// AppState を複数の非同期タスク間で共有するために使用します。
use std::sync::Arc;

// Axum の主要な型をインポート
use axum::routing::get; // GET メソッド用のルーティングヘルパー
use axum::Router; // ルーター構造体（ルーティングの定義に使用）

// tower-http ミドルウェア
// CorsLayer: ブラウザのCORS（Cross-Origin Resource Sharing）制御
// TraceLayer: HTTP リクエスト/レスポンスのトレーシング（ログ出力）
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

// tracing マクロ: 構造化ログ出力用
// error!: エラーレベル, warn!: 警告レベル, info!: 情報レベル
use tracing::{error, info, warn};

// 自クレート（helpdesk_backend = lib.rs）からの型インポート。
// Cargo.toml の [package] name = "helpdesk-backend" がクレート名になります。
// Rust ではハイフンがアンダースコアに変換されるため helpdesk_backend:: でアクセスします。
use helpdesk_backend::config::AppConfig;
use helpdesk_backend::db;
use helpdesk_backend::handlers;
use helpdesk_backend::routes;
use helpdesk_backend::services::ai_summarization::AiSummarizationService;
use helpdesk_backend::services::blob_storage::BlobStorageService;
use helpdesk_backend::AppState;

// ---------------------------------------------------------------------------
// 定数定義
// ---------------------------------------------------------------------------
// const はコンパイル時定数。プログラム全体でこの値は変わりません。
// 大文字スネークケース（SCREAMING_SNAKE_CASE）が Rust の命名規約です。

/// マイグレーション実行の最大リトライ回数
const MIGRATION_MAX_RETRIES: u32 = 3;

/// マイグレーションリトライ間隔（秒）
const MIGRATION_RETRY_INTERVAL_SECS: u64 = 5;

// ---------------------------------------------------------------------------
// main 関数 — アプリケーションのエントリポイント
// ---------------------------------------------------------------------------
// #[tokio::main] は async fn main() を tokio ランタイム上で実行するマクロです。
// Rust の main 関数はデフォルトでは同期関数ですが、このマクロにより
// async/await が使えるようになります。
//
// 内部的には以下のように展開されます:
//   fn main() {
//       tokio::runtime::Builder::new_multi_thread()
//           .enable_all()
//           .build()
//           .unwrap()
//           .block_on(async { /* この中身が実行される */ })
//   }
#[tokio::main]
async fn main() {
    // -----------------------------------------------------------------------
    // 1. .env ファイル読み込み
    // -----------------------------------------------------------------------
    // dotenvy::dotenv() は .env ファイルを読み込んで環境変数に設定します。
    // .ok() で Result を Option に変換し、.env が存在しなくてもエラーにしません。
    // 本番環境では .env ファイルではなくコンテナの環境変数を直接使うため、
    // ファイルがなくても正常に動作する必要があります。
    dotenvy::dotenv().ok();

    // -----------------------------------------------------------------------
    // 2. tracing（構造化ログ）初期化
    // -----------------------------------------------------------------------
    // tracing_subscriber は tracing ログの出力先や書式を設定するクレートです。
    // EnvFilter は RUST_LOG 環境変数でログレベルを制御できるフィルターです。
    //
    // try_from_default_env(): RUST_LOG 環境変数があればそのフィルターを使用
    // unwrap_or_else(): RUST_LOG が未設定の場合のデフォルトフィルター
    //   - "helpdesk_backend=info": 自クレートは info レベル以上を出力
    //   - "tower_http=info": HTTP トレーシングも info レベル以上を出力
    //
    // .into() は &str → EnvFilter への型変換です（From トレイトの利用）。
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "helpdesk_backend=info,tower_http=info".into()),
        )
        .init();

    // -----------------------------------------------------------------------
    // 3. 設定読み込み
    // -----------------------------------------------------------------------
    // AppConfig::from_env() は config.rs で定義した関連関数（静的メソッド）です。
    // 環境変数を読み込んで AppConfig 構造体を返します。
    let config = AppConfig::from_env();
    // info! マクロは構造化ログを info レベルで出力します。
    // {} はフォーマット指定子（Display トレイトによる表示）。
    info!("Starting server on {}:{}", config.server_host, config.server_port);

    // -----------------------------------------------------------------------
    // 4. DB コネクションプール作成 & マイグレーション実行
    // -----------------------------------------------------------------------
    // db::create_pool() は db.rs で定義した非同期関数。PgPool を返します。
    // &config.database_url: String の参照（&str）を渡しています。
    //   String は自動的に &str に変換可能です（Deref コアーション）。
    let pool = db::create_pool(&config.database_url).await;
    // マイグレーション（DB スキーマの更新）をリトライ付きで実行
    run_migrations_with_retry(&pool).await;

    // -----------------------------------------------------------------------
    // 5. Azure Blob Storage クライアント初期化
    // -----------------------------------------------------------------------
    // 接続文字列をパースして認証情報とエンドポイントを取得
    let (account_name, account_key, blob_endpoint) =
        parse_connection_string(&config.azure_storage_connection_string);

    // Azure SDK の認証情報オブジェクトを作成
    // &account_name は String から &str への暗黙変換（Deref コアーション）
    let storage_credentials =
        azure_storage::StorageCredentials::access_key(&account_name, account_key);

    // Blob Storage クライアントを作成
    // CloudLocation::Custom はローカル開発環境（Azurite エミュレータ）用の設定です。
    // 本番では CloudLocation::Public を使いますが、この構成ならローカル・本番
    // どちらでも接続文字列の切り替えだけで対応できます。
    let container_client = azure_storage_blobs::prelude::ClientBuilder::with_location(
        azure_storage::CloudLocation::Custom {
            account: account_name,
            uri: blob_endpoint,
        },
        storage_credentials,
    )
    .container_client(&config.azure_storage_container_name);

    // BlobStorageService を作成し、コンテナの存在を確認（なければ作成）
    let blob_service = BlobStorageService::new(container_client);
    blob_service
        .ensure_container_exists()
        .await
        // expect(): コンテナが作成できなければアプリは動作できないので panic
        .expect("Failed to ensure blob container exists");
    info!("Blob storage initialized");

    // -----------------------------------------------------------------------
    // 6. AI サービス初期化
    // -----------------------------------------------------------------------
    // config.clone() で AppConfig のコピーを作って渡します。
    // clone() が必要な理由: AiSummarizationService::new() が AppConfig の所有権を
    // 要求するため。config はこの後も使うので、コピーを渡す必要があります。
    // → 詳しくは docs/backend/rust-patterns-for-beginners.md「Clone vs Copy」参照
    let ai_service = AiSummarizationService::new(config.clone());
    // is_available() で AI 設定の有無をチェック（オプショナル機能）
    if ai_service.is_available() {
        info!("AI summarization service is available");
    } else {
        info!("AI summarization service is not configured (optional)");
    }

    // -----------------------------------------------------------------------
    // 7. AppState 構築
    // -----------------------------------------------------------------------
    // Arc::new() で AppState を Arc（スレッド安全な参照カウント）で包みます。
    // これにより、複数の非同期タスク（リクエストハンドラ）から同じ AppState を
    // 安全に共有できるようになります。
    //
    // Arc::new() に渡した時点で pool, blob_service, ai_service の所有権は
    // AppState に移動（move）します。この後はこれらの変数は直接使えません。
    //
    // config.clone() をもう一度呼んでいるのは、config の所有権を AppState に渡すためです。
    // この後の addr 構築で config を使うため、ここでも clone が必要です。
    let state = Arc::new(AppState {
        db: pool,
        blob_service,
        ai_service,
        config: config.clone(),
    });

    // -----------------------------------------------------------------------
    // 8. Axum Router 構築
    // -----------------------------------------------------------------------
    // Router::new() で空のルーターを作成し、メソッドチェーンでルートを追加します。
    //
    // .route(): 単一のパスにハンドラを登録
    //   "/api/health" への GET リクエストを health_check ハンドラで処理
    //
    // .nest(): プレフィックス付きでサブルーターをマウント
    //   "/api/tickets" 配下の全ルートを routes::tickets::router() が担当
    //   例: "/api/tickets" (一覧), "/api/tickets/{id}" (詳細) など
    //
    // .layer(): ミドルウェアを追加
    //   CorsLayer::permissive(): 全オリジンからのリクエストを許可（開発用設定）
    //   TraceLayer: HTTP リクエスト/レスポンスをログ出力
    //   ※ layer は下から順に適用されます（TraceLayer → CorsLayer の順で実行）
    //
    // .with_state(): 全ハンドラから参照できる共有状態を設定
    //   ハンドラでは State(state): State<SharedState> で取り出します。
    // → 詳しくは docs/backend/axum-patterns-guide.md「State エクストラクタと DI パターン」参照
    let app = Router::new()
        .route("/api/health", get(handlers::health::health_check))
        .nest("/api/tickets", routes::tickets::router())
        .nest("/api/categories", routes::categories::router())
        .nest("/api/attachments", routes::attachments::router())
        .nest("/api/dashboard", routes::dashboard::router())
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    // -----------------------------------------------------------------------
    // 9. TCP リスナーにバインドしてサーバー起動
    // -----------------------------------------------------------------------
    // format! マクロで "ホスト:ポート" 形式の文字列を構築
    let addr = format!("{}:{}", config.server_host, config.server_port);

    // TcpListener::bind() で指定アドレスにバインド（ポートを確保）
    // .await で非同期にバインド完了を待つ
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .expect("Failed to bind address");
    info!("Listening on {}", addr);

    // axum::serve() でリスナー上でアプリを起動し、リクエストの受付を開始
    // .await でサーバーが終了するまで（通常は Ctrl+C まで）ブロック
    axum::serve(listener, app)
        .await
        .expect("Server error");
}

// ---------------------------------------------------------------------------
// run_migrations_with_retry — リトライ付きマイグレーション実行
// ---------------------------------------------------------------------------
// DB の起動が遅れる場合（Docker Compose での同時起動等）を考慮して、
// マイグレーション失敗時にリトライするロジックです。
//
// 引数の &sqlx::PgPool は PgPool の参照（借用）です。
// この関数は pool を読むだけで所有権は不要なので参照で受け取ります。
async fn run_migrations_with_retry(pool: &sqlx::PgPool) {
    // 1..=N は「1 から N まで（N を含む）」の範囲式です。
    for attempt in 1..=MIGRATION_MAX_RETRIES {
        // sqlx::migrate!("./migrations") はコンパイル時にマイグレーションファイルを
        // バイナリに埋め込むマクロです。.run(pool) で実際に DB にマイグレーションを適用します。
        match sqlx::migrate!("./migrations").run(pool).await {
            // Ok(_) は成功を表します。_ は値を使わないことを示す。
            Ok(_) => {
                info!("Database migrations completed successfully");
                return; // 成功したら関数を抜ける
            }
            // Err(e) は失敗を表します。e にエラー値がバインドされます。
            Err(e) => {
                if attempt < MIGRATION_MAX_RETRIES {
                    warn!(
                        "Migration attempt {}/{} failed: {}. Retrying in {}s...",
                        attempt, MIGRATION_MAX_RETRIES, e, MIGRATION_RETRY_INTERVAL_SECS
                    );
                    // tokio::time::sleep() は非同期のスリープです。
                    // std::thread::sleep() は同期的にスレッドをブロックしてしまうため、
                    // 非同期コードでは tokio::time::sleep() を使う必要があります。
                    // → 詳しくは docs/backend/axum-patterns-guide.md「async/await 注意点」参照
                    tokio::time::sleep(std::time::Duration::from_secs(
                        MIGRATION_RETRY_INTERVAL_SECS,
                    ))
                    .await;
                } else {
                    // 全リトライ失敗 → エラーメッセージを出力して終了
                    error!("Migration failed after {} attempts: {}", MIGRATION_MAX_RETRIES, e);
                    error!("Recovery options:");
                    error!("  1. Check DB connectivity: docker compose exec db pg_isready");
                    error!("  2. View migration status: ./scripts/db-manage.sh status");
                    error!("  3. Backup before retry:   ./scripts/db-manage.sh backup");
                    error!("  4. Reset failed record:   ./scripts/db-manage.sh reset-failed");
                    error!("  5. Last resort (DATA LOSS): docker compose down -v");
                    // std::process::exit(1) はプロセスを終了コード 1 で終了します。
                    // panic! と違いスタックトレースは出力されません。
                    std::process::exit(1);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// parse_connection_string — Azure Storage 接続文字列のパース
// ---------------------------------------------------------------------------
// Azure Storage の接続文字列はセミコロン区切りのキーバリュー形式です:
//   "AccountName=devstoreaccount1;AccountKey=...;BlobEndpoint=http://..."
//
// 戻り値は (String, String, String) のタプル。
// タプルは複数の値をまとめて返すための型です。
fn parse_connection_string(conn_str: &str) -> (String, String, String) {
    // let mut で可変変数を宣言。Rust の変数はデフォルトで不変（immutable）です。
    // 後から値を変更するには mut が必要です。
    let mut account_name = String::new();
    let mut account_key = String::new();
    let mut blob_endpoint = String::new();

    // .split(';') は文字列をセミコロンで分割するイテレータを返します。
    // for ... in ... でイテレータの各要素を順に処理します。
    for part in conn_str.split(';') {
        // .trim() は前後の空白を除去した &str を返します。
        let part = part.trim();

        // strip_prefix() は文字列の先頭から指定プレフィックスを除去し、
        // 残りの部分を Some(&str) で返します。プレフィックスがなければ None。
        // if let Some(val) = ... は Option のパターンマッチの略記法です。
        // → 詳しくは docs/backend/rust-patterns-for-beginners.md「Option」参照
        if let Some(val) = part.strip_prefix("AccountName=") {
            // .to_string() は &str を所有権付きの String に変換します。
            account_name = val.to_string();
        } else if let Some(val) = part.strip_prefix("AccountKey=") {
            account_key = val.to_string();
        } else if let Some(val) = part.strip_prefix("BlobEndpoint=") {
            blob_endpoint = val.to_string();
        }
    }

    // .is_empty() は文字列が空かどうかをチェックします。
    // 必須パラメータが一つでも欠けていたら panic で起動を中止します。
    if account_name.is_empty() || account_key.is_empty() || blob_endpoint.is_empty() {
        panic!(
            "Invalid connection string: AccountName, AccountKey, and BlobEndpoint are required"
        );
    }

    // 3 つの値をタプルで返します。return キーワードは省略可能で、
    // 関数の最後の式（セミコロンなし）が戻り値になります。
    (account_name, account_key, blob_endpoint)
}
