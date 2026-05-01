# サービス層

`backend/src/services/` 配下のサービスモジュールを解説します。ハンドラから呼ばれる外部サービス連携のロジックをカプセル化しています。

## BlobStorageService

Azure Blob Storage（ローカルでは Azurite エミュレータ）へのファイル操作を担当します。

実装: `backend/src/services/blob_storage.rs`

### メソッド一覧

| メソッド | 動作 |
|---|---|
| `ensure_container_exists()` | コンテナを作成。既に存在する場合は 409 エラーを無視 |
| `upload(ticket_id, file_name, data, content_type)` | Blob をアップロードし、パスを返す |
| `download(blob_path)` | Blob のバイナリデータを取得 |
| `delete(blob_path)` | Blob を削除 |

### Blob パスの命名規則

アップロード時に生成されるパス: `{ticket_id}/{uuid}__{file_name}`

- `ticket_id` でフォルダを分けることで、チケットごとにファイルがグルーピングされる
- `uuid` を先頭に付けることで、同名ファイルの衝突を防ぐ
- `__`（アンダースコア 2 つ）で UUID と元ファイル名を区切る

### コンテナの冪等作成

`ensure_container_exists()` は起動時に毎回呼ばれます。コンテナが既に存在する場合の 409 エラーは、エラー文字列に `"ContainerAlreadyExists"` または `"409"` が含まれるかで判定し、正常として扱います。

## AiSummarizationService

添付ファイルの内容を AI で要約する 2 段階パイプラインです。

実装: `backend/src/services/ai_summarization.rs`

### パイプライン全体像

以下の図は、AI 要約が実行される際のシステム間のやりとりを示しています。

```mermaid
sequenceDiagram
    autonumber
    participant H as Handler
    participant BLOB as BlobStorage
    participant AI as AiService
    participant DI as Document Intelligence
    participant OAI as Azure OpenAI
    participant DB as PostgreSQL

    H->>BLOB: download(blob_path)
    BLOB-->>H: ファイルバイナリ
    H->>AI: summarize(file_data)
    AI->>DI: POST analyze（バイナリ送信）
    DI-->>AI: 202 Accepted + Operation-Location
    loop ポーリング（2秒間隔、最大30回）
        AI->>DI: GET Operation-Location
        DI-->>AI: status: running / succeeded / failed
    end
    AI->>AI: analyzeResult.content からテキスト抽出
    AI->>OAI: POST chat/completions（テキスト送信）
    OAI-->>AI: 要約テキスト
    AI-->>H: 要約文字列
    H->>DB: UPDATE attachment SET ai_summary
    H-->>H: JSON レスポンス返却
```

### Stage 1: テキスト抽出（Azure Document Intelligence）

`extract_text()` メソッドが担当します。

1. `POST /documentintelligence/documentModels/prebuilt-read:analyze` にファイルバイナリを送信
2. レスポンスの `Operation-Location` ヘッダーから非同期操作 URL を取得
3. 2 秒間隔でポーリング（最大 30 回 = 60 秒タイムアウト）
4. `status: "succeeded"` になったら `analyzeResult.content` からテキストを取得

**対応ファイル形式**: PDF, JPEG, PNG, BMP, TIFF, DOCX, XLSX, PPTX（プレーンテキスト `.txt` は非対応）

### Stage 2: 要約生成（Azure OpenAI）

`generate_summary()` メソッドが担当します。

1. Azure OpenAI の `chat/completions` エンドポイントに抽出テキストを送信
2. システムプロンプト: 「以下のドキュメント内容を日本語で簡潔に要約してください。」
3. `max_tokens: 1000`, `temperature: 0.3` で生成
4. レスポンスから `choices[0].message.content` を取得

### グレースフルデグラデーション

AI サービスの利用に必要な 5 つの環境変数（Document Intelligence のエンドポイント・キー、OpenAI のエンドポイント・キー・デプロイメント名）のいずれかが未設定の場合:

- `is_available()` が `false` を返す
- ハンドラは `AppError::AiServiceUnavailable`（HTTP 503）を返す
- アプリケーション全体は正常に動作し続ける

これにより、AI サービスの契約がなくてもアプリケーションの他の機能は問題なく使用できます。

## 次に読むドキュメント

- [API リファレンス](../api-reference.md) — `/api/attachments/:id/summarize` エンドポイントの仕様
- [アーキテクチャ概要](../architecture-overview.md) — システム全体の中でのサービスの位置づけ
