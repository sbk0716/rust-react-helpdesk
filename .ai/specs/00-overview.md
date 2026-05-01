# helpdesk-app プロジェクト概要

## プロジェクト概要

社内向けヘルプデスクチケット管理システム。チケットの作成・ステータス管理・カテゴリ分類・コメント・ファイル添付・AI要約・ダッシュボードを備える。

- **UI言語**: 日本語のみ
- **認証・認可**: なし（全エンドポイントオープン）
- **デプロイ**: ローカル完結（Docker Compose）

## スコープ

### やること

- チケットの作成・一覧・詳細・更新・削除（ステータス・優先度の変更）
- カテゴリの CRUD とチケットへの紐付け
- チケットへのコメント（対応履歴）
- チケット・コメントへのファイル添付
- 添付ファイルの AI 要約（Azure Document Intelligence + Azure OpenAI）
- ダッシュボード（チケット数の統計表示）
- ダークモード切り替え

### やらないこと

- 認証・認可（ログイン、ユーザー管理、権限制御）
- メール通知やチャット連携
- 多言語対応（日本語のみ）
- 本番環境へのデプロイ

## 技術スタック

| レイヤー | 技術 | 備考 |
|---------|------|------|
| バックエンド | Rust + Axum | |
| DB アクセス | sqlx | マイグレーション機能も利用 |
| Blob ストレージ | azure_storage_blobs | Azurite 接続 |
| AI 連携 | reqwest（REST API 直接呼び出し） | Azure SDK が不安定な場合の代替 |
| フロントエンド | React 19 + TypeScript | |
| ビルドツール | Vite 7 | |
| データベース | PostgreSQL 16 | `helpdesk` スキーマ使用 |
| ファイルストレージ | Azurite | Azure Blob Storage エミュレータ |
| AI | Azure Document Intelligence + Azure OpenAI | オプション（未設定でも動作） |
| テスト | bash + curl | API 打鍵テスト |
| インフラ | Docker Compose | ローカル完結 |

## ドキュメント読み順

```
01-prerequisites.md  ← 最初に読む（環境・ディレクトリ構成）
02-data-model.md     ← DB スキーマ定義
03-api-design.md     ← API 仕様（02 に依存）
04-backend.md        ← バックエンド実装（02, 03 に依存）
05-frontend.md       ← フロントエンド実装（03 に依存、04 と並行可）
06-infrastructure.md ← Docker / デプロイ構成（04, 05 に依存）
07-testing.md        ← テスト（03, 06 に依存）
```

## 命名規則

| 対象 | ルール | 例 |
|------|--------|-----|
| Rust ファイル・関数・変数 | snake_case | `create_ticket`, `ticket_id` |
| Rust 型・構造体 | PascalCase | `Ticket`, `AppState` |
| TypeScript ファイル | kebab-case | `ticket-list.tsx` は使わず、PascalCase でコンポーネント名と一致させる |
| React コンポーネント | PascalCase | `TicketList`, `Dashboard` |
| TypeScript 変数・関数 | camelCase | `createTicket`, `ticketId` |
| DB テーブル・カラム | snake_case・単数形 | `ticket`, `category_id` |
| API URL パス | 複数形 | `/api/tickets`, `/api/categories` |
