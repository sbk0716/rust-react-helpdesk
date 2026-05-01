# バックエンド

Rust / Axum で構築された REST API バックエンドです。PostgreSQL へのデータ永続化、Azure Blob Storage へのファイル保存、Azure AI サービスによるドキュメント要約機能を提供します。

## ディレクトリ構成

```
backend/
├── Cargo.toml              # 依存クレートの定義
├── migrations/             # sqlx マイグレーション（6 ファイル）
└── src/
    ├── main.rs             # エントリポイント（起動シーケンス）
    ├── lib.rs              # AppState 定義、モジュールのエクスポート
    ├── config.rs           # 環境変数からの設定読み込み
    ├── db.rs               # PgPool 作成
    ├── error.rs            # AppError 定義（エラー → HTTP レスポンス変換）
    ├── handlers/           # HTTP リクエストハンドラ
    │   ├── health.rs       #   ヘルスチェック
    │   ├── tickets.rs      #   チケット CRUD + 一覧検索
    │   ├── categories.rs   #   カテゴリ CRUD
    │   ├── comments.rs     #   コメント一覧・作成・削除
    │   ├── attachments.rs  #   添付ファイルアップロード・ダウンロード・AI要約
    │   └── dashboard.rs    #   ダッシュボード統計
    ├── routes/             # Axum ルーティング定義
    │   ├── tickets.rs      #   /api/tickets 配下のルート
    │   ├── categories.rs   #   /api/categories 配下のルート
    │   ├── attachments.rs  #   /api/attachments 配下のルート
    │   └── dashboard.rs    #   /api/dashboard 配下のルート
    ├── models/             # データモデル（リクエスト/レスポンス構造体）
    │   ├── ticket.rs       #   チケット関連の構造体群
    │   ├── category.rs     #   カテゴリ関連
    │   ├── comment.rs      #   コメント関連
    │   └── attachment.rs   #   添付ファイル関連
    └── services/           # 外部サービス連携
        ├── blob_storage.rs #   Azure Blob Storage 操作
        └── ai_summarization.rs  # AI 要約（Document Intelligence + OpenAI）
```

## モジュール依存関係

以下の図はモジュール間の依存方向を示しています。`main.rs` が全体を組み立て、`handlers` がリクエスト処理の中心です。

```mermaid
graph TD
    subgraph main.rs
        MAIN[main]
    end
    subgraph lib.rs
        LIB[AppState / SharedState]
    end
    MAIN -->|"初期化"| LIB
    LIB -->|"保持"| CONFIG[config]
    LIB -->|"保持"| DB[db]
    LIB -->|"保持"| SERVICES[services]
    MAIN -->|"組み立て"| ROUTES[routes]
    ROUTES -->|"呼び出し"| HANDLERS[handlers]
    HANDLERS -->|"使用"| MODELS[models]
    HANDLERS -->|"使用"| SERVICES
    HANDLERS -->|"返却"| ERR[error]
```

## 主要な依存クレート

| クレート | 用途 |
|---|---|
| `axum` 0.8 | Web フレームワーク（ルーティング、Extractor、ミドルウェア） |
| `tokio` 1 | 非同期ランタイム |
| `sqlx` 0.8 | PostgreSQL ドライバ（コネクションプール、マイグレーション） |
| `serde` / `serde_json` | JSON シリアライズ/デシリアライズ |
| `uuid` 1 | UUID v4 生成 |
| `chrono` 0.4 | 日時型（`DateTime<Utc>`） |
| `tower-http` 0.6 | CORS、HTTP トレーシングミドルウェア |
| `tracing` / `tracing-subscriber` | 構造化ログ |
| `azure_storage_blobs` 0.21 | Azure Blob Storage SDK |
| `reqwest` 0.12 | HTTP クライアント（Azure AI サービス呼び出し） |
| `dotenvy` 0.15 | `.env` ファイル読み込み |
| `thiserror` 2 | エラー型の derive マクロ |

## AppState

全ハンドラから共有されるアプリケーション状態です。`lib.rs` で定義されています。

`AppState` は DB コネクションプール、Blob Storage サービス、AI サービス、設定情報を保持し、`Arc` で包んでスレッド間で安全に共有します（`pub type SharedState = Arc<AppState>`）。

各ハンドラは Axum の `State` エクストラクタ経由でこの共有状態を受け取ります。

> `Arc` や `State` エクストラクタの仕組みは [Rust パターン集](./rust-patterns-for-beginners.md) で、Axum 固有の実践パターンは [Axum 実践パターンガイド](./axum-patterns-guide.md) で解説しています。

## 詳細ドキュメント

以下の順で読むことをお勧めします。

1. **[Rust パターン集（初心者向け）](./rust-patterns-for-beginners.md)** — Rust 固有の概念（所有権、Arc、ライフタイム、Turbofish 等）を先に理解する
2. **[Axum 実践パターンガイド](./axum-patterns-guide.md)** — Axum 開発で初心者がつまづくポイント総まとめ（所有権・Arc・State の使い分け、Send/Sync、エラーハンドリング、Multipart 等）
3. **[Rust / Axum 実践チートシート](./rust-tips-cheatsheet.md)** — Rust 言語パターン＋ Axum API 開発パターンの逆引きチートシート
4. **[起動とライフサイクル](./startup-and-lifecycle.md)** — main.rs で何が起きるか
5. **[エラーハンドリング](./error-handling.md)** — AppError の仕組み
6. **[モデルとデータベース](./models-and-database.md)** — 構造体と DB の対応
7. **[ルーティングとハンドラ](./routing-and-handlers.md)** — API リクエスト処理の本体
8. **[サービス層](./services.md)** — Blob Storage と AI 要約
