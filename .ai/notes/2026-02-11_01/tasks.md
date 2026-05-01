# タスク一覧・進捗管理 — 2026-02-11

## プロジェクト概要

**ヘルプデスクアプリケーション** — 社内 IT サポート向けチケット管理システム

| 項目 | 技術スタック |
|---|---|
| バックエンド | Rust 1.93 / Axum 0.8 / sqlx 0.8 / PostgreSQL 16 |
| フロントエンド | React 19 / TypeScript 5.9 / Vite 7.3 / react-router-dom 7 |
| インフラ | Docker Compose / nginx / Azurite |
| AI 機能 | Azure Document Intelligence / Azure OpenAI |

---

## 完了タスク

### フェーズ 1: 設計

- [x] プロジェクト概要・技術スタック定義（`.instructions/00-overview.md`）
- [x] 前提条件・ディレクトリ構造設計（`.instructions/01-prerequisites.md`）
- [x] データモデル・DB スキーマ設計（`.instructions/02-data-model.md`）
- [x] REST API 設計（`.instructions/03-api-design.md`）
- [x] バックエンド実装仕様（`.instructions/04-backend.md`）
- [x] フロントエンド実装仕様（`.instructions/05-frontend.md`）
- [x] インフラ構成仕様（`.instructions/06-infrastructure.md`）
- [x] テスト戦略（`.instructions/07-testing.md`）

### フェーズ 2: バックエンド実装

- [x] プロジェクト初期化（Cargo.toml、依存関係）
- [x] DB マイグレーション（6 ファイル: スキーマ、Enum、テーブル 4 つ）
- [x] 設定管理（`config.rs` — 環境変数読み込み）
- [x] エラーハンドリング（`error.rs` — AppError 型）
- [x] DB 接続プール（`db.rs`）
- [x] モデル定義（`models/` — Category, Ticket, Comment, Attachment）
- [x] API ハンドラ（`handlers/` — 6 モジュール）
- [x] ルーティング（`routes/` — 5 モジュール）
- [x] Blob Storage サービス（`services/blob_storage.rs`）
- [x] AI 要約サービス（`services/ai_summarization.rs`）
- [x] メインエントリポイント（`main.rs` — CORS、ミドルウェア、起動処理）

### フェーズ 3: フロントエンド実装

- [x] プロジェクト初期化（Vite + React + TypeScript）
- [x] ルーティング設定（`App.tsx` — react-router-dom）
- [x] API クライアント（`api/client.ts`）
- [x] 型定義（`types/index.ts`）
- [x] レイアウトコンポーネント（Header, Layout）
- [x] UI コンポーネント（Button, Modal, Badge, FileUpload, ThemeToggle）
- [x] ダッシュボードページ
- [x] チケット一覧ページ
- [x] チケット詳細ページ（コメント・添付ファイル含む）
- [x] カテゴリ管理ページ
- [x] CSS スタイル（CSS 変数、グローバルスタイル、ダークモード）
- [x] カスタムフック（useTheme）

### フェーズ 4: インフラ構築

- [x] `Dockerfile.backend`（マルチステージビルド、Rust 1.93）
- [x] `Dockerfile.frontend`（マルチステージビルド、Node 22 + nginx）
- [x] `compose.yaml`（PostgreSQL、Azurite、バックエンド、フロントエンド）
- [x] `nginx.conf`（SPA ルーティング、API リバースプロキシ）
- [x] `.env.example`（環境変数テンプレート）
- [x] CA 証明書対応（Netskope 企業プロキシ）

### フェーズ 5: テスト・検証

- [x] テストスクリプト作成（`tests/` — 6 ファイル）
- [x] テスト用ドキュメント作成（`test_document.md` → PDF）
- [x] 全 57 テスト PASS 確認
- [x] フロントエンド HTML レスポンス確認

### フェーズ 6: 環境整備

- [x] `.env` ファイルの変数名をヘルプデスク用に更新
- [x] `.gitignore` 整理（ルート / backend / frontend の役割分担）
- [x] セキュリティ対応（`.env` を .gitignore に追加、実認証情報の保護）

### フェーズ 7: マイグレーション・インフラ改善

- [x] マイグレーション SQL の冪等化（全 6 ファイルに `IF NOT EXISTS` / `DO $$ ... $$` ガード追加）
- [x] `main.rs` のマイグレーションリトライ機構（3 回リトライ、5 秒間隔、リカバリ手順ログ出力）
- [x] DB 管理スクリプト（`scripts/db-manage.sh` — status / backup / restore / reset-failed）
- [x] テスト添付ファイルを PDF に統一（Azure Document Intelligence が `.txt` 非対応のため）
- [x] Azurite テレメトリ無効化（`--disableTelemetry` で SSL エラー解消）
- [x] `docker compose down`（`-v` なし）→ `docker compose up` での冪等性検証完了

---

## 残タスク / 今後の改善候補

### 優先度: 高

- [ ] **UI/UX ブラウザ実機確認** — レイアウト、レスポンシブデザイン、ダークモード切替
- [ ] **フロントエンドのエラーハンドリング強化** — API エラー時のユーザーフレンドリーな表示
- [ ] **バリデーション改善** — フロント・バック両方で入力値の検証を強化

### 優先度: 中

- [ ] **ページネーション対応** — チケット一覧が増えた場合の対応
- [ ] **検索・フィルタ機能の UI** — バックエンド API は対応済み、フロントの UI が必要
- [ ] **ファイルアップロードの進捗表示** — 大きなファイルのアップロード UX 改善
- [ ] **AI 要約結果の表示改善** — 要約テキストの整形・ハイライト

### 優先度: 低（将来的な改善）

- [ ] **認証・認可** — ユーザー管理、ログイン機能、権限制御
- [ ] **CI/CD パイプライン** — GitHub Actions 等による自動テスト・デプロイ
- [ ] **E2E テスト** — Playwright / Cypress による画面操作テスト
- [ ] **通知機能** — チケット更新時のメール / Slack 通知
- [ ] **監査ログ** — 操作履歴の記録
- [ ] **パフォーマンス最適化** — DB インデックス、フロントエンドのメモ化
