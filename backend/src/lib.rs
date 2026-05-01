// =============================================================================
// lib.rs — クレートのルートモジュール（ライブラリエントリポイント）
// =============================================================================
//
// Rust のプロジェクトは「バイナリクレート (main.rs)」と「ライブラリクレート (lib.rs)」
// の 2 つに分かれます。lib.rs はライブラリクレートのルートで、ここで宣言した
// pub mod は他のモジュール（main.rs を含む）から `helpdesk_backend::xxx` として
// アクセスできるようになります。
//
// このファイルの役割:
//   1. 全サブモジュールの宣言（pub mod）
//   2. AppState 構造体の定義（アプリ全体で共有する状態）
//   3. SharedState 型エイリアスの定義（Arc<AppState>）
// =============================================================================

// ---------------------------------------------------------------------------
// サブモジュール宣言
// ---------------------------------------------------------------------------
// `pub mod xxx;` は「src/xxx.rs」または「src/xxx/mod.rs」を公開モジュールとして
// 登録します。pub を付けることで、このクレートを利用する側（main.rs 等）からも
// `helpdesk_backend::config` のようにアクセスできます。
// pub を付けなければクレート内部でのみ使えるプライベートモジュールになります。
pub mod config;
pub mod db;
pub mod error;
pub mod handlers;
pub mod models;
pub mod routes;
pub mod services;

// ---------------------------------------------------------------------------
// 外部クレートからの型のインポート
// ---------------------------------------------------------------------------
// Arc（Atomic Reference Counted）は、複数スレッドから安全にデータを共有するための
// スマートポインタです。内部に参照カウンタを持ち、最後の参照が破棄されたときに
// 中身のデータも破棄されます。
// → 詳しくは docs/backend/rust-patterns-for-beginners.md「Arc<T>」セクション参照
use std::sync::Arc;

// 自クレート内のモジュールから必要な型をインポート
use config::AppConfig;
use services::ai_summarization::AiSummarizationService;
use services::blob_storage::BlobStorageService;

// ---------------------------------------------------------------------------
// AppState — アプリケーション全体で共有する状態
// ---------------------------------------------------------------------------
// Axum では、全ハンドラから共通で使いたいデータ（DBプール、外部サービスクライアント等）を
// 「State」として Router に渡します。この構造体がそのデータの実体です。
//
// 重要ポイント:
//   - PgPool は内部で Arc を使っているため、AppState を Arc で包んでも二重 Arc にはなりません。
//     clone しても接続プール自体はコピーされず、同じプールへの参照が増えるだけです。
//   - BlobStorageService / AiSummarizationService も内部で HTTP クライアントを保持しており、
//     Arc<AppState> 経由で共有しても安全です。
// → 詳しくは docs/backend/axum-patterns-guide.md「State エクストラクタと DI パターン」参照
pub struct AppState {
    /// PostgreSQL コネクションプール。sqlx::PgPool は内部で Arc<SharedPool> を持つため、
    /// clone してもプールは共有されます（二重 Arc 不要）。
    pub db: sqlx::PgPool,

    /// Azure Blob Storage への操作を担当するサービス。
    /// ファイルのアップロード・ダウンロード・削除を行います。
    pub blob_service: BlobStorageService,

    /// AI 要約サービス。Azure Document Intelligence + OpenAI を使って
    /// 添付ファイルの内容を要約します（オプショナル機能）。
    pub ai_service: AiSummarizationService,

    /// アプリケーション設定。環境変数から読み込んだ値を保持します。
    pub config: AppConfig,
}

// ---------------------------------------------------------------------------
// SharedState — Arc で包んだ AppState の型エイリアス
// ---------------------------------------------------------------------------
// `type` キーワードで型エイリアス（別名）を定義します。
// Arc<AppState> と毎回書く代わりに SharedState と書けるようになります。
//
// なぜ Arc が必要か:
//   Axum は各リクエストを別々の非同期タスク（≒スレッド）で処理します。
//   複数タスクから AppState にアクセスするには、スレッド安全な共有が必要です。
//   Arc はスレッド安全な参照カウント付きスマートポインタなので、
//   clone するだけで各タスクが同じデータを安全に参照できます。
//
// なぜ Mutex は不要か:
//   AppState のフィールドはすべて「読み取り専用」または「内部で排他制御済み」です。
//   PgPool は内部でコネクションの排他制御を行い、HTTP クライアントも Send + Sync です。
//   もし実行時に書き換えたいフィールドがあれば Arc<Mutex<T>> が必要になります。
// → 詳しくは docs/backend/axum-patterns-guide.md「Arc 判断フローチャート」参照
pub type SharedState = Arc<AppState>;
