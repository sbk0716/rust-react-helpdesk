// =============================================================================
// services/blob_storage.rs — Azure Blob Storage 操作サービス
// =============================================================================
//
// Azure Blob Storage（またはローカル開発用の Azurite エミュレータ）に対して
// ファイルのアップロード・ダウンロード・削除を行うサービスです。
//
// Blob Storage の構造:
//   コンテナ（≒フォルダ）の中に Blob（≒ファイル）が格納されます。
//   このアプリでは "attachments" コンテナに、
//   "{ticket_id}/{uuid}__{file_name}" のパスで Blob を保存します。
//
// BlobStorageService は AppState に保持され、Arc<AppState> 経由で
// 全ハンドラから共有されます。内部の ContainerClient はスレッドセーフなので、
// Arc で包むだけで安全に共有できます（Mutex は不要）。
//
// → 詳しくは docs/backend/services.md 参照
// =============================================================================

// Azure Blob Storage SDK のプレリュードをインポート。
// prelude::* で ContainerClient, BlobClient 等の主要な型が使えるようになります。
use azure_storage_blobs::prelude::*;
use tracing::info;
use uuid::Uuid;

use crate::error::AppError;

// ---------------------------------------------------------------------------
// BlobStorageService — Blob Storage 操作を担当する構造体
// ---------------------------------------------------------------------------
// ContainerClient は Azure SDK が提供する、特定コンテナに対する操作クライアントです。
// main.rs で作成され、BlobStorageService::new() に渡されます。
pub struct BlobStorageService {
    /// 操作対象のコンテナクライアント。
    /// コンテナ名は main.rs で設定（デフォルト: "attachments"）。
    container_client: ContainerClient,
}

impl BlobStorageService {
    /// 新しい BlobStorageService を作成します。
    ///
    /// container_client の所有権がこの構造体に移動（move）します。
    /// 構造体のフィールド名と引数名が同じ場合、
    /// `container_client: container_client` の省略形として `container_client` と書けます
    /// （フィールドの省略初期化構文）。
    pub fn new(container_client: ContainerClient) -> Self {
        Self { container_client }
    }

    // -----------------------------------------------------------------------
    // ensure_container_exists — コンテナの存在確認・作成
    // -----------------------------------------------------------------------
    // アプリ起動時に 1 回だけ呼ばれます。コンテナが存在しなければ作成し、
    // 既に存在する場合は何もしません。
    //
    // &self: この構造体の不変参照（借用）。self の所有権は移動しません。
    // → 詳しくは docs/backend/rust-patterns-for-beginners.md「所有権と借用」参照
    pub async fn ensure_container_exists(&self) -> Result<(), AppError> {
        // コンテナの作成を試みます。
        match self.container_client.create().await {
            Ok(_) => {
                info!("Blob container created");
                Ok(())
            }
            Err(e) => {
                // エラーメッセージで「既に存在する」ケースを判別。
                // Azure SDK はコンテナ重複を通常のエラーとして返すため、
                // エラー文字列で判定しています。
                let err_str = e.to_string();
                if err_str.contains("ContainerAlreadyExists") || err_str.contains("409") {
                    info!("Blob container already exists");
                    Ok(())
                } else {
                    // コンテナ作成の実際のエラー → AppError::Internal に変換
                    Err(AppError::Internal(format!(
                        "Failed to create blob container: {e}"
                    )))
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // upload — ファイルを Blob Storage にアップロード
    // -----------------------------------------------------------------------
    // 引数:
    //   &self: 不変参照（Blob クライアントを使うだけなので &self で十分）
    //   ticket_id: Uuid — Blob パスの構築に使用（チケット単位でディレクトリを分ける）
    //   file_name: &str — 元のファイル名（参照で受け取る。所有権は不要）
    //   data: Vec<u8> — ファイルのバイナリデータ（所有権を受け取る。Blob SDK に渡すため）
    //   content_type: &str — MIME タイプ（参照で受け取る）
    //
    // 戻り値: Result<String, AppError>
    //   成功時: Blob パス（DB に保存して後でダウンロード・削除に使用）
    //   失敗時: AppError（? 演算子で azure_storage::Error → AppError に自動変換）
    pub async fn upload(
        &self,
        ticket_id: Uuid,
        file_name: &str,
        data: Vec<u8>,
        content_type: &str,
    ) -> Result<String, AppError> {
        // Blob パスの構築: "{ticket_id}/{uuid}__{file_name}"
        // Uuid::new_v4() でランダムな UUID を生成し、ファイル名の重複を防ぎます。
        // format! マクロで文字列を組み立て。{} は Display トレイトの出力を埋め込みます。
        let blob_path = format!("{}/{}__{}", ticket_id, Uuid::new_v4(), file_name);

        // コンテナクライアントから特定の Blob を操作するクライアントを取得
        let blob_client = self.container_client.blob_client(&blob_path);

        // .to_string() で &str → String に変換。
        // Azure SDK の content_type() メソッドが所有権付き String を要求するためです。
        let content_type_owned = content_type.to_string();

        // put_block_blob() でファイルをアップロード
        // data の所有権が SDK に移動します（move）。
        // .content_type() で MIME タイプを設定（ダウンロード時に正しいタイプを返すため）。
        // ? で azure_storage::Error → AppError::Internal に自動変換（From 実装により）。
        blob_client
            .put_block_blob(data)
            .content_type(content_type_owned)
            .await?;

        // アップロードしたパスを返す。DB に保存してダウンロード・削除時に使います。
        Ok(blob_path)
    }

    // -----------------------------------------------------------------------
    // download — Blob Storage からファイルをダウンロード
    // -----------------------------------------------------------------------
    // blob_path: &str — upload() で返されたパス（DB から取得）
    // 戻り値: Vec<u8> — ファイルのバイナリデータ
    pub async fn download(&self, blob_path: &str) -> Result<Vec<u8>, AppError> {
        let blob_client = self.container_client.blob_client(blob_path);
        // .get_content() で Blob の全内容をバイト列として取得
        let response = blob_client.get_content().await?;
        Ok(response)
    }

    // -----------------------------------------------------------------------
    // delete — Blob Storage からファイルを削除
    // -----------------------------------------------------------------------
    // blob_path: &str — 削除対象の Blob パス
    // 呼び出し元で let _ = ... として結果を無視する場合があります
    // （DB からの削除は成功してもBlob削除は失敗を許容するケース）。
    pub async fn delete(&self, blob_path: &str) -> Result<(), AppError> {
        let blob_client = self.container_client.blob_client(blob_path);
        // .delete() で Blob を削除。? でエラーを AppError に変換。
        blob_client.delete().await?;
        Ok(())
    }
}
