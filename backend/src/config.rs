// =============================================================================
// config.rs — 環境変数からのアプリケーション設定読み込み
// =============================================================================
//
// このモジュールは、環境変数（.env ファイルまたはシステム環境変数）から
// アプリケーションの設定値を読み込み、型安全な構造体として提供します。
//
// 設計方針:
//   - 必須の環境変数が未設定の場合は起動時に即 panic（expect）して早期発見
//   - オプショナルな設定（AI サービス等）は Option<String> で表現
//   - from_env() で一箇所にまとめることで、設定の管理が散らばらない
// =============================================================================

// env モジュールは環境変数を読み取るための標準ライブラリです。
// env::var("KEY") で環境変数の値を Result<String, VarError> として取得します。
use std::env;

// ---------------------------------------------------------------------------
// AppConfig 構造体
// ---------------------------------------------------------------------------
// #[derive(Debug, Clone)] はコンパイラにトレイトの実装を自動生成させるマクロです。
//   - Debug: {:?} でデバッグ出力可能にする（ログ出力等に便利）
//   - Clone: .clone() でディープコピーを作成可能にする
//     → AppConfig を AppState に渡した後も main.rs 側で使い続けるため Clone が必要
//     → 詳しくは docs/backend/rust-patterns-for-beginners.md「Clone vs Copy」参照
#[derive(Debug, Clone)]
pub struct AppConfig {
    // -----------------------------------------------------------------------
    // 必須設定（未設定なら起動時に panic）
    // -----------------------------------------------------------------------

    /// PostgreSQL の接続URL。例: "postgres://user:pass@localhost:5432/helpdesk"
    pub database_url: String,

    /// サーバーがバインドするホスト。デフォルト: "0.0.0.0"（全インターフェース）
    pub server_host: String,

    /// サーバーがバインドするポート番号。デフォルト: 8080
    /// u16 型なので 0〜65535 の範囲。String から .parse() で変換します。
    pub server_port: u16,

    /// Azure Blob Storage の接続文字列。
    /// 形式: "AccountName=...;AccountKey=...;BlobEndpoint=..."
    pub azure_storage_connection_string: String,

    /// Blob Storage のコンテナ名。デフォルト: "attachments"
    pub azure_storage_container_name: String,

    // -----------------------------------------------------------------------
    // オプショナル設定（AI 機能用 — 未設定でもアプリは動作する）
    // -----------------------------------------------------------------------
    // Option<String> は「値があるかもしれないし、ないかもしれない」を表す型です。
    //   - Some("値") → 値がある
    //   - None → 値がない
    // env::var("KEY").ok() は Result を Option に変換します。
    //   - Ok(val) → Some(val)
    //   - Err(_)  → None（環境変数が未設定）
    // → 詳しくは docs/backend/rust-patterns-for-beginners.md「Option」セクション参照

    /// Azure Document Intelligence のエンドポイント URL
    pub azure_doc_intelligence_endpoint: Option<String>,

    /// Azure Document Intelligence の API キー
    pub azure_doc_intelligence_key: Option<String>,

    /// Azure OpenAI のエンドポイント URL
    pub azure_openai_endpoint: Option<String>,

    /// Azure OpenAI の API キー
    pub azure_openai_api_key: Option<String>,

    /// Azure OpenAI のデプロイメント名（モデル名）
    pub azure_openai_deployment_name: Option<String>,

    /// Document Intelligence の API バージョン。デフォルト: "2024-11-30"
    pub azure_doc_intelligence_api_version: String,

    /// Azure OpenAI の API バージョン。デフォルト: "2025-04-01-preview"
    pub azure_openai_api_version: String,
}

impl AppConfig {
    // -----------------------------------------------------------------------
    // from_env() — 環境変数から設定を構築するファクトリメソッド
    // -----------------------------------------------------------------------
    // Self は「この impl ブロックの対象型」、つまり AppConfig のことです。
    // 関数の第一引数に &self / self がないため、これは「関連関数」（≒静的メソッド）です。
    // AppConfig::from_env() のように :: を使って呼び出します。
    pub fn from_env() -> Self {
        Self {
            // env::var() は Result<String, VarError> を返します。
            // .expect("メッセージ") は Ok なら中の値を取り出し、Err なら panic します。
            // 必須の環境変数には expect を使い、起動時に早期に問題を検出します。
            // → 詳しくは docs/backend/rust-patterns-for-beginners.md「unwrap() を使ってはいけない場面」参照
            database_url: env::var("DATABASE_URL").expect("DATABASE_URL must be set"),

            // .unwrap_or_else(|_| ...) は Err の場合にクロージャを実行してデフォルト値を返します。
            // |_| はクロージャの引数（エラー値）を使わないことを示す「_」パターンです。
            // "0.0.0.0".to_string() は文字列リテラル（&str）を所有権付き String に変換します。
            // → 詳しくは docs/backend/rust-patterns-for-beginners.md「String と &str」参照
            server_host: env::var("SERVER_HOST").unwrap_or_else(|_| "0.0.0.0".to_string()),

            // parse() は文字列を別の型に変換します。ここでは String → u16。
            // parse::<u16>() と Turbofish で明示することもできますが、
            // フィールドの型が u16 なのでコンパイラが推論してくれます。
            // → 詳しくは docs/backend/rust-patterns-for-beginners.md「Turbofish 構文」参照
            server_port: env::var("SERVER_PORT")
                .unwrap_or_else(|_| "8080".to_string())
                .parse()
                .expect("SERVER_PORT must be a valid port number"),

            azure_storage_connection_string: env::var("AZURE_STORAGE_CONNECTION_STRING")
                .expect("AZURE_STORAGE_CONNECTION_STRING must be set"),

            azure_storage_container_name: env::var("AZURE_STORAGE_CONTAINER_NAME")
                .unwrap_or_else(|_| "attachments".to_string()),

            // .ok() は Result<T, E> を Option<T> に変換します。
            // Ok(val) → Some(val), Err(_) → None
            // AI 関連の設定は任意なので、未設定でも None として扱います。
            azure_doc_intelligence_endpoint: env::var("AZURE_DOCUMENT_INTELLIGENCE_ENDPOINT").ok(),
            azure_doc_intelligence_key: env::var("AZURE_DOCUMENT_INTELLIGENCE_KEY").ok(),
            azure_openai_endpoint: env::var("AZURE_OPENAI_ENDPOINT").ok(),
            azure_openai_api_key: env::var("AZURE_OPENAI_API_KEY").ok(),
            azure_openai_deployment_name: env::var("AZURE_OPENAI_DEPLOYMENT_NAME").ok(),

            azure_doc_intelligence_api_version: env::var("AZURE_DOCUMENT_INTELLIGENCE_API_VERSION")
                .unwrap_or_else(|_| "2024-11-30".to_string()),

            azure_openai_api_version: env::var("AZURE_OPENAI_API_VERSION")
                .unwrap_or_else(|_| "2025-04-01-preview".to_string()),
        }
    }
}
