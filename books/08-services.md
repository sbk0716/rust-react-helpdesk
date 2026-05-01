# 外部サービスと連携したい — Blob Storage・AI

**目的**: Azure Blob Storage と AI 要約サービスの連携パターン、およびグレースフルデグラデーションの設計を理解する

> 第 7 章で DB モデルと型変換を学びました。本章では、ハンドラーから呼び出す外部サービス連携のパターンを解説します。

---

`backend/src/services/` 配下のサービスモジュールは、Azure Blob Storage や AI サービスとの通信ロジックをハンドラーから分離してカプセル化しています。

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

**冪等（べきとう）** とは、何度実行しても同じ結果になる性質のことです。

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

AI サービスの利用に必要な以下の 5 つの環境変数のいずれかが未設定の場合:

| # | 環境変数名 | 用途 |
|---|---|---|
| 1 | `AZURE_DOCUMENT_INTELLIGENCE_ENDPOINT` | Document Intelligence エンドポイント |
| 2 | `AZURE_DOCUMENT_INTELLIGENCE_KEY` | Document Intelligence API キー |
| 3 | `AZURE_OPENAI_ENDPOINT` | Azure OpenAI エンドポイント |
| 4 | `AZURE_OPENAI_API_KEY` | Azure OpenAI API キー |
| 5 | `AZURE_OPENAI_DEPLOYMENT_NAME` | デプロイメント名（モデル） |

- `is_available()` が `false` を返す
- ハンドラーは `AppError::AiServiceUnavailable`（HTTP 503）を返す
- アプリケーション全体は正常に動作し続ける

これにより、AI サービスの契約がなくてもアプリケーションの他の機能は問題なく使用できます。

> ここまでで Axum API 開発の実践パターン（第 1〜8 章）を一通り解説しました。続く第 4 部（第 9〜12 章）では、これらのパターンを支える Rust の基礎知識を Axum の文脈で整理します。

---

## Evidence（参考公式ドキュメント）

> **azure_storage_blobs** — "Azure Blob Storage crate for Rust."
> https://docs.rs/azure_storage_blobs/latest/azure_storage_blobs/

> **Azure Document Intelligence** — "Azure AI Document Intelligence is a cloud-based Azure AI service that uses machine learning models to automate your data processing."
> https://learn.microsoft.com/ja-jp/azure/ai-services/document-intelligence/overview

> **Azure OpenAI Service** — "Azure OpenAI Service provides REST API access to OpenAI's powerful language models."
> https://learn.microsoft.com/ja-jp/azure/ai-services/openai/overview

> **reqwest::Client** — "An asynchronous Client to make Requests with. The Client has various configuration values to tweak, but the defaults are set to what is usually the most commonly desired value."
> https://docs.rs/reqwest/latest/reqwest/struct.Client.html
