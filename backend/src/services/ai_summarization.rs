// =============================================================================
// services/ai_summarization.rs — AI 文書要約サービス
// =============================================================================
//
// Azure Document Intelligence と Azure OpenAI を組み合わせて、
// 添付ファイルの内容をテキスト抽出 → 要約する 2 段階の処理を行います。
//
// 処理フロー:
//   1. Document Intelligence: PDF/画像等のバイナリ → テキスト抽出（OCR）
//   2. Azure OpenAI: 抽出テキスト → 日本語の要約文生成
//
// このサービスはオプショナルです。AI 関連の環境変数が未設定でもアプリは動作します。
// is_available() で設定の有無を確認し、未設定なら 503 を返します。
//
// → 詳しくは docs/backend/services.md 参照
// =============================================================================

// reqwest::Client: HTTP クライアント。外部 API の呼び出しに使用。
// reqwest は内部で接続プールを持つため、Client を使い回すのが効率的です。
use reqwest::Client;
// tokio::time: 非同期タイマー。ポーリング時のスリープに使用。
use tokio::time::{sleep, Duration};
use tracing::info;

use crate::config::AppConfig;
use crate::error::AppError;

// ---------------------------------------------------------------------------
// AiSummarizationService — AI 要約サービスの構造体
// ---------------------------------------------------------------------------
// AppState に保持され、Arc<AppState> 経由で全ハンドラから共有されます。
// config と http_client はどちらも Send + Sync なので、スレッド安全に共有できます。
pub struct AiSummarizationService {
    /// アプリケーション設定。AI 関連のエンドポイントや API キーを保持。
    config: AppConfig,

    /// HTTP クライアント。Azure API の呼び出しに使用。
    /// Client は内部で接続プールを持つため、リクエストごとに new() せず使い回します。
    http_client: Client,
}

impl AiSummarizationService {
    /// 新しい AiSummarizationService を作成します。
    ///
    /// config の所有権がこの構造体に移動します。
    /// main.rs で config.clone() してから渡しているのはこのためです。
    /// → 詳しくは docs/backend/rust-patterns-for-beginners.md「Clone vs Copy」参照
    pub fn new(config: AppConfig) -> Self {
        Self {
            config,
            // Client::new() で新しい HTTP クライアントを作成。
            // TLS 証明書やコネクションプールの初期化が行われます。
            http_client: Client::new(),
        }
    }

    // -----------------------------------------------------------------------
    // is_available — AI 機能が利用可能かチェック
    // -----------------------------------------------------------------------
    // 5 つの環境変数がすべて設定されていれば true を返します。
    //
    // &self: 不変参照で呼び出し（self の所有権は移動しない）。
    // → bool を返す。非同期ではない（fn、async fn ではない）。
    //
    // .is_some() は Option が Some かどうかを判定するメソッド。
    // && は短絡評価: 左辺が false なら右辺は評価しません。
    pub fn is_available(&self) -> bool {
        self.config.azure_doc_intelligence_endpoint.is_some()
            && self.config.azure_doc_intelligence_key.is_some()
            && self.config.azure_openai_endpoint.is_some()
            && self.config.azure_openai_api_key.is_some()
            && self.config.azure_openai_deployment_name.is_some()
    }

    // -----------------------------------------------------------------------
    // summarize — メインの要約処理（公開メソッド）
    // -----------------------------------------------------------------------
    // ハンドラから呼ばれるエントリポイント。
    //
    // 引数:
    //   file_data: Vec<u8> — ファイルのバイナリデータ（所有権を受け取る）
    //
    // 処理:
    //   1. extract_text(): Document Intelligence でテキスト抽出
    //   2. generate_summary(): OpenAI で要約生成
    pub async fn summarize(&self, file_data: Vec<u8>) -> Result<String, AppError> {
        // 利用可能かチェック（二重チェック。ハンドラ側でもチェックしているが安全のため）
        if !self.is_available() {
            return Err(AppError::AiServiceUnavailable);
        }

        // &file_data: Vec<u8> の参照（&[u8] スライス）を extract_text に渡す。
        // extract_text はデータを読むだけなので、所有権は不要です。
        let extracted_text = self.extract_text(&file_data).await?;
        // &extracted_text: String の参照（&str）を generate_summary に渡す。
        let summary = self.generate_summary(&extracted_text).await?;

        Ok(summary)
    }

    // -----------------------------------------------------------------------
    // extract_text — Document Intelligence によるテキスト抽出（プライベート）
    // -----------------------------------------------------------------------
    // Azure Document Intelligence の REST API を直接呼び出します。
    //
    // 処理フロー:
    //   1. POST でバイナリデータを送信 → 非同期ジョブが開始される
    //   2. Operation-Location ヘッダーから結果取得 URL を取得
    //   3. ポーリングで結果が "succeeded" になるまで待機
    //   4. 抽出されたテキストを返す
    //
    // &[u8] はバイトスライス。Vec<u8> の参照として渡されます。
    // &[u8] は配列のサイズを持たない「動的サイズ型（DST）」の参照です。
    async fn extract_text(&self, file_data: &[u8]) -> Result<String, AppError> {
        // .as_ref() で Option<String> → Option<&String> に変換。
        // .unwrap() で Some の中身を取り出す。
        // is_available() で事前チェック済みなので unwrap() は安全。
        // ただし、一般的には unwrap() より ? や expect() が推奨されます。
        // → 詳しくは docs/backend/rust-patterns-for-beginners.md「unwrap() を使ってはいけない場面」参照
        let endpoint = self.config.azure_doc_intelligence_endpoint.as_ref().unwrap();
        // .trim_end_matches('/') で末尾のスラッシュを除去（URL 構築時の二重スラッシュ防止）
        let endpoint = endpoint.trim_end_matches('/');
        let key = self.config.azure_doc_intelligence_key.as_ref().unwrap();

        // API バージョン（config.rs でデフォルト値を設定済み）
        let api_version = &self.config.azure_doc_intelligence_api_version;
        // REST API の URL を構築
        let url = format!(
            "{}/documentintelligence/documentModels/prebuilt-read:analyze?api-version={}",
            endpoint, api_version
        );

        // 1. POST リクエストでバイナリデータを送信
        let response = self
            .http_client
            .post(&url)
            // Azure API の認証ヘッダー
            .header("Ocp-Apim-Subscription-Key", key)
            // バイナリデータとして送信
            .header("Content-Type", "application/octet-stream")
            // .to_vec() で &[u8] → Vec<u8> にコピー。reqwest::Body は所有権を必要とします。
            .body(file_data.to_vec())
            .send()
            .await?;

        // HTTP ステータスのチェック。202 Accepted は「処理開始」を意味するので正常。
        if !response.status().is_success() && response.status().as_u16() != 202 {
            let status = response.status();
            // .unwrap_or_default() は Err の場合にデフォルト値（空文字列）を返す。
            let body = response.text().await.unwrap_or_default();
            return Err(AppError::Internal(format!(
                "Document Intelligence returned status {}: {}",
                status, body
            )));
        }

        // 2. Operation-Location ヘッダーから結果取得 URL を取得
        // .headers() でレスポンスヘッダーの参照を取得。
        // .get("名前") は Option<&HeaderValue> を返す。
        // .ok_or_else() で Option → Result に変換（None ならエラー）。
        // .to_str() で HeaderValue → &str に変換（非 ASCII 文字が含まれるとエラー）。
        // .map_err() でエラー型を変換。
        // .to_string() で &str → String にコピー（所有権を得る）。
        let operation_location = response
            .headers()
            .get("Operation-Location")
            .ok_or_else(|| {
                AppError::Internal("Operation-Location header not found".to_string())
            })?
            .to_str()
            .map_err(|e| AppError::Internal(format!("Invalid Operation-Location header: {e}")))?
            .to_string();

        // 3. ポーリングで結果を待機
        // 最大 30 回（= 60 秒）ポーリングして結果を取得。
        // 0..30 は「0 から 29 まで」の範囲（30 回ループ）。
        // _ はループ変数を使わないことを示す。
        for _ in 0..30 {
            // 2 秒待機。非同期スリープなので他のタスクをブロックしません。
            // → 詳しくは docs/backend/axum-patterns-guide.md「async/await 注意点」参照
            sleep(Duration::from_secs(2)).await;

            // GET リクエストで処理状況を確認
            let poll_response = self
                .http_client
                .get(&operation_location)
                .header("Ocp-Apim-Subscription-Key", key)
                .send()
                .await?;

            // .json() でレスポンスボディを serde_json::Value にデシリアライズ
            let result: serde_json::Value = poll_response.json().await?;

            // result["status"] で JSON の status フィールドにアクセス。
            // .as_str() で Value → Option<&str> に変換。
            if let Some(status) = result["status"].as_str() {
                match status {
                    "succeeded" => {
                        // 抽出結果からテキストコンテンツを取得
                        // result["analyzeResult"]["content"] でネストされたフィールドにアクセス
                        let content = result["analyzeResult"]["content"]
                            .as_str()
                            .unwrap_or("")
                            .to_string();
                        return Ok(content);
                    }
                    "failed" => {
                        return Err(AppError::Internal(
                            "Document Intelligence の解析に失敗しました".to_string(),
                        ));
                    }
                    // "running" 等のステータス → 次のポーリングへ
                    _ => continue,
                }
            }
        }

        // 30 回ポーリングしても完了しなかった場合
        Err(AppError::Internal(
            "Document Intelligence の解析がタイムアウトしました".to_string(),
        ))
    }

    // -----------------------------------------------------------------------
    // generate_summary — Azure OpenAI による要約生成（プライベート）
    // -----------------------------------------------------------------------
    // Document Intelligence で抽出されたテキストを Azure OpenAI に送って要約します。
    //
    // text: &str — テキストの参照（所有権は不要）
    async fn generate_summary(&self, text: &str) -> Result<String, AppError> {
        let endpoint = self.config.azure_openai_endpoint.as_ref().unwrap();
        let endpoint = endpoint.trim_end_matches('/');
        let key = self.config.azure_openai_api_key.as_ref().unwrap();
        let deployment = self.config.azure_openai_deployment_name.as_ref().unwrap();

        let api_version = &self.config.azure_openai_api_version;
        // Azure OpenAI の Chat Completions API の URL
        let url = format!(
            "{}/openai/deployments/{}/chat/completions?api-version={}",
            endpoint, deployment, api_version
        );

        // serde_json::json! マクロで JSON リクエストボディを構築
        // Chat Completions API のフォーマット:
        //   - system メッセージ: AI の役割（要約指示）
        //   - user メッセージ: 要約対象のテキスト
        //   - max_tokens: 生成するトークン数の上限
        //   - temperature: ランダム性（0 = 確定的、1 = ランダム）。0.3 は低め。
        let body = serde_json::json!({
            "messages": [
                {
                    "role": "system",
                    "content": "以下のドキュメント内容を日本語で簡潔に要約してください。"
                },
                {
                    "role": "user",
                    "content": text
                }
            ],
            "max_tokens": 1000,
            "temperature": 0.3
        });

        // POST リクエストを送信
        let response = self
            .http_client
            .post(&url)
            // Azure OpenAI は "api-key" ヘッダーで認証
            .header("api-key", key)
            // .json(&body) は Content-Type: application/json を自動設定し、
            // body を JSON にシリアライズしてリクエストボディに設定
            .json(&body)
            .send()
            .await?;

        // レスポンスを JSON としてパース
        let result: serde_json::Value = response.json().await?;

        // レスポンスから要約テキストを抽出
        // result["choices"][0]["message"]["content"] でネストされたフィールドにアクセス
        // .as_str() → Option<&str>
        // .ok_or_else() → None なら AppError を返す
        // .to_string() → &str を String にコピー
        let summary = result["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| AppError::Internal("AI の応答を解析できませんでした".to_string()))?
            .to_string();

        info!("AI summary generated successfully");

        Ok(summary)
    }
}
