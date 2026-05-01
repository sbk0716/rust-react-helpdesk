// =============================================================================
// error.rs — アプリケーション共通のエラー型定義
// =============================================================================
//
// このモジュールは、アプリケーション全体で使うエラー型 `AppError` を定義します。
//
// Axum でエラーをレスポンスとして返すには、エラー型に `IntoResponse` トレイトを
// 実装する必要があります。これにより、ハンドラが Result<T, AppError> を返すと、
// Err(AppError::...) が自動的に適切な HTTP レスポンスに変換されます。
//
// エラー変換の流れ:
//   sqlx::Error → AppError::Database （#[from] 属性で自動変換）
//   azure_storage::Error → AppError::Internal （From トレイトの手動実装）
//   reqwest::Error → AppError::Internal （From トレイトの手動実装）
//   AppError → HTTP Response （IntoResponse トレイトの実装）
//
// → 詳しくは docs/backend/axum-patterns-guide.md「エラーハンドリング — IntoResponse 実装」参照
// → 詳しくは docs/backend/rust-patterns-for-beginners.md「Result と ? 演算子」参照
// =============================================================================

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

// ---------------------------------------------------------------------------
// AppError 列挙型（enum）
// ---------------------------------------------------------------------------
// #[derive(thiserror::Error, Debug)] は 2 つのトレイトを自動実装します:
//   - thiserror::Error: std::error::Error トレイトを自動実装し、
//     #[error("...")] 属性で Display トレイトのフォーマットも自動生成
//   - Debug: {:?} でのデバッグ出力を可能にする
//
// thiserror を使う理由:
//   std::error::Error を手動実装するには Display + Debug の両方を実装する必要があり、
//   ボイラープレートが多くなります。thiserror はこれを derive マクロ一行で解決します。
// → 詳しくは docs/backend/axum-patterns-guide.md「エラーハンドリング — IntoResponse 実装」参照
#[derive(thiserror::Error, Debug)]
pub enum AppError {
    // 各バリアント（列挙子）が異なるエラー種別を表します。
    // #[error("...")] は Display トレイトの出力フォーマットを指定します。
    // {0} はタプル構造体の最初のフィールドを埋め込みます。

    /// リソースが見つからない場合（HTTP 404）
    /// 例: AppError::NotFound("チケット".to_string())
    #[error("リソースが見つかりません: {0}")]
    NotFound(String),

    /// リクエスト内容が不正な場合（HTTP 400）
    /// 例: AppError::BadRequest("タイトルは必須です".to_string())
    #[error("リクエストが不正です: {0}")]
    BadRequest(String),

    /// リソースの競合（HTTP 409）
    /// 例: 同名カテゴリの重複作成時
    #[error("リソースが競合しています: {0}")]
    Conflict(String),

    /// AI サービスが設定されていない場合（HTTP 503）
    /// フィールドを持たないユニットバリアント。
    #[error("AI機能が設定されていません")]
    AiServiceUnavailable,

    /// 内部エラー（HTTP 500）。外部サービスの呼び出し失敗等。
    #[error("内部エラー: {0}")]
    Internal(String),

    /// データベースエラー（HTTP 500）
    /// #[from] 属性により、sqlx::Error → AppError の From 変換が自動生成されます。
    /// これにより、sqlx の操作で ? 演算子を使うと自動的にこのバリアントに変換されます。
    ///
    /// 例:
    ///   sqlx::query(...).fetch_one(&pool).await?
    ///   // ↑ Err(sqlx::Error) が自動的に Err(AppError::Database(sqlx::Error)) に変換される
    ///
    /// → 詳しくは docs/backend/rust-patterns-for-beginners.md「Result と ? 演算子」参照
    #[error("データベースエラー: {0}")]
    Database(#[from] sqlx::Error),
}

// ---------------------------------------------------------------------------
// IntoResponse トレイトの実装
// ---------------------------------------------------------------------------
// Axum のハンドラは「IntoResponse を実装した型」を返す必要があります。
// Result<T, E> の場合、T と E の両方が IntoResponse を実装していれば
// Result 自体も IntoResponse を実装します。
//
// この実装により:
//   ハンドラが Err(AppError::NotFound(...)) を返す
//   → into_response() が呼ばれる
//   → StatusCode::NOT_FOUND + JSON エラーボディ のレスポンスが生成される
// → 詳しくは docs/backend/axum-patterns-guide.md「エラーハンドリング — IntoResponse 実装」参照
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
        // .into_response() で最終的な Response 型に変換します。
        // → 詳しくは docs/backend/axum-patterns-guide.md「レスポンス型の使い分け」参照
        (status, Json(body)).into_response()
    }
}

// ---------------------------------------------------------------------------
// From トレイトの手動実装 — 外部サービスのエラーを AppError に変換
// ---------------------------------------------------------------------------
// #[from] 属性が使えるのは enum の 1 バリアントにつき 1 つの型だけです。
// sqlx::Error は #[from] で自動変換していますが、azure_storage::Error や
// reqwest::Error は手動で From を実装して AppError::Internal に変換します。
//
// From<X> for Y を実装すると:
//   1. let app_err: AppError = azure_error.into(); が使える
//   2. ? 演算子による自動変換が使える（ハンドラ内で直接 ? を使える）
//
// → 詳しくは docs/backend/rust-patterns-for-beginners.md「From トレイト」参照

/// Azure Blob Storage SDK のエラーを AppError に変換
impl From<azure_storage::Error> for AppError {
    fn from(e: azure_storage::Error) -> Self {
        // format! マクロで文字列を構築し、Internal バリアントで包みます。
        // {e} は Display トレイトによる表示（e.to_string() と同等）。
        AppError::Internal(format!("Blob Storage エラー: {e}"))
    }
}

/// HTTP クライアント (reqwest) のエラーを AppError に変換
impl From<reqwest::Error> for AppError {
    fn from(e: reqwest::Error) -> Self {
        AppError::Internal(format!("HTTP リクエストエラー: {e}"))
    }
}
