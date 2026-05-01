# ドキュメント

ヘルプデスクアプリケーションの技術ドキュメントです。バックエンド（Rust / Axum）の実装の仕組みにフォーカスしています。

## ドキュメント一覧

| #   | ドキュメント                                     | 内容                                                    |
| --- | ------------------------------------------------ | ------------------------------------------------------- |
| 1   | [アーキテクチャ概要](./architecture-overview.md) | システム全体構成、サービス間の接続、設計判断            |
| 2   | [データモデル](./data-model.md)                  | ER図、テーブル定義、Enum、マイグレーション戦略          |
| 3   | [バックエンド](./backend/README.md)              | Rust バックエンドの全体像、モジュール構成、依存クレート |
| 4   | [API リファレンス](./api-reference.md)           | 全 REST API エンドポイントの仕様                        |
| 5   | [インフラストラクチャ](./infrastructure.md)      | Docker Compose、Dockerfile、nginx、起動順序             |
| 6   | [フロントエンド概要](./frontend-overview.md)     | React / TypeScript フロントエンドの構成                 |
| 7   | [テスト](./testing.md)                           | bash + curl テストフレームワークの仕組み                |

### バックエンド詳細ドキュメント — Rust 基礎

| #   | ドキュメント                                                     | 内容                                                  |
| --- | ---------------------------------------------------------------- | ----------------------------------------------------- |
| 3-1 | [Rust 基礎概念](./backend/rust-basics.md)                        | 所有権、トレイト、Clone/Copy、String/&str、モジュール |
| 3-2 | [非同期処理・並行処理](./backend/rust-async-and-concurrency.md)  | Arc、async/await、Send/Sync、クロージャと move        |
| 3-3 | [エラーハンドリング（Rust）](./backend/rust-error-handling.md)   | Result、Option、unwrap、AppError、? 演算子            |
| 3-4 | [ライフタイムと型システム](./backend/rust-lifetime-and-types.md) | ライフタイム、Turbofish 構文                          |

### バックエンド詳細ドキュメント — Axum 実践

| #   | ドキュメント                                         | 内容                                                       |
| --- | ---------------------------------------------------- | ---------------------------------------------------------- |
| 3-5 | [State・DI パターン](./backend/axum-state-and-di.md) | 所有権実践ルール、Arc 判断、State パターン、PgPool         |
| 3-6 | [ハンドラー実装](./backend/axum-handlers.md)         | Extractor、async/await 注意点、JSON、Multipart、レスポンス |

### バックエンド詳細ドキュメント — チートシート・アーキテクチャ

| #    | ドキュメント                                                 | 内容                                           |
| ---- | ------------------------------------------------------------ | ---------------------------------------------- |
| 3-7  | [Rust 変換パターン](./backend/rust-conversion-cheatsheet.md) | Iterator、Option/Result 変換、文字列、小技     |
| 3-8  | [Axum 周辺ライブラリ](./backend/axum-libs-cheatsheet.md)     | serde、sqlx、reqwest、環境変数、chrono/UUID    |
| 3-9  | [起動とライフサイクル](./backend/startup-and-lifecycle.md)   | main.rs の起動シーケンス                       |
| 3-10 | [エラーハンドリング（Axum）](./backend/error-handling.md)    | AppError、IntoResponse                         |
| 3-11 | [モデルとデータベース](./backend/models-and-database.md)     | sqlx モデル、型変換パターン                    |
| 3-12 | [ルーティングとハンドラ](./backend/routing-and-handlers.md)  | Axum ルーティング、Extractor、ハンドラパターン |
| 3-13 | [サービス層](./backend/services.md)                          | BlobStorage、AI 要約サービス                   |

## 推奨読み順

以下の図はドキュメント間の依存関係を示しています。矢印の先を読む前に、矢印の元を先に読むことをお勧めします。

```mermaid
graph TD
    A[アーキテクチャ概要] -->|"全体像を把握してから"| B[データモデル]
    A -->|"全体像を把握してから"| C[バックエンド README]
    B -->|"DB設計を理解してから"| D[モデルとデータベース]
    C -->|"概要を把握してから"| E[Rust 基礎概念]
    C -->|"概要を把握してから"| F[起動とライフサイクル]
    E -->|"基礎を理解してから"| G[エラーハンドリング]
    E -->|"基礎を理解してから"| K[非同期処理・並行処理]
    K -->|"Arc/async を理解してから"| J[State・DI パターン]
    G -->|"エラー処理を理解してから"| L[ハンドラー実装]
    J -->|"State を理解してから"| L
    F -->|"起動を理解してから"| H[ルーティングとハンドラ]
    D -->|"モデルを理解してから"| H
    L -->|"ハンドラを理解してから"| H
    H -->|"ハンドラを理解してから"| I[サービス層]
```

## 対象読者

- Rust 初心者でバックエンドの実装パターンを学びたい方
- このプロジェクトのコードリーディングを始める方
- Axum / sqlx を使った Web アプリケーションの構成を知りたい方
