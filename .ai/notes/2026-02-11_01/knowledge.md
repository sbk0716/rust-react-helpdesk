# 技術知見・ノウハウ集 — 2026-02-11

ヘルプデスクアプリ開発セッションで得た、再利用可能な技術的知見をまとめる。

---

## Docker / 企業プロキシ環境（Netskope）

### CA 証明書はビルドステージとランタイムステージの両方に必要

マルチステージビルドでは、ビルドステージ（`cargo build` で crates.io にアクセス）とランタイムステージ（アプリが外部 API を呼ぶ）の **両方** に証明書が必要。

```dockerfile
# ビルドステージ
FROM rust:1.93-slim AS builder
COPY .certs/nscacert.pem /usr/local/share/ca-certificates/nscacert.crt
RUN update-ca-certificates

# ランタイムステージ
FROM debian:bookworm-slim
COPY .certs/nscacert.pem /usr/local/share/ca-certificates/nscacert.crt
RUN update-ca-certificates
ENV SSL_CERT_FILE=/etc/ssl/certs/ca-certificates.crt
```

### 言語別の CA 証明書設定

| 言語/ランタイム | 環境変数 |
|---|---|
| Rust (reqwest/rustls) | `SSL_CERT_FILE=/etc/ssl/certs/ca-certificates.crt` |
| Node.js | `NODE_EXTRA_CA_CERTS=/path/to/cert.pem` |
| Python (requests) | `REQUESTS_CA_BUNDLE=/path/to/cert.pem` |

### Azurite のテレメトリと企業プロキシ

Azurite（Node.js）の ApplicationInsights テレメトリが企業プロキシの CA 証明書で `self-signed certificate in certificate chain` エラーを出す場合、テレメトリ自体を無効化するのが最善:

```yaml
command: >-
  azurite-blob
  --blobHost 0.0.0.0
  --blobPort 10000
  --loose                  # 非厳密モード（SDK バージョン差異を許容）
  --disableTelemetry       # ApplicationInsights 無効化
  --skipApiVersionCheck    # API バージョンチェックをスキップ
```

ローカル開発用エミュレータにテレメトリは不要。証明書をマウントするより `--disableTelemetry` が根本的。

---

## Rust / Cargo

### edition2024 と Rust バージョン要件

- `edition = "2024"` は **Rust 1.85 以上** が必要
- ただし、依存クレートがさらに新しいバージョンを要求する場合がある:
  - `time-core 0.1.8` → Rust 1.85+
  - `home`, `time` → Rust 1.88+
- **ベストプラクティス**: Docker の Rust バージョンはローカル環境（`rustc --version`）と同じにする

### Cargo.lock はバイナリプロジェクトではコミットする

- ライブラリ: `Cargo.lock` を `.gitignore` に入れる（利用者側のバージョン解決に任せる）
- バイナリ/アプリ: `Cargo.lock` をコミットする（再現可能なビルドのため）
- 今回のヘルプデスクはバイナリプロジェクトなのでコミット対象

---

## sqlx マイグレーション

### search_path 問題

`DATABASE_URL` に `?search_path=helpdesk` を含めると、sqlx のマイグレーションランナーが `_sqlx_migrations` テーブルを作成する時点で `helpdesk` スキーマが存在せずエラーになる。

```
# NG: スキーマが存在しない段階で search_path を指定
postgres://user:pass@host:5432/db?search_path=helpdesk

# OK: search_path を外し、クエリで完全修飾名を使う
postgres://user:pass@host:5432/db
```

SQL 側では `helpdesk.tickets`, `helpdesk.categories` のようにスキーマ名を明示する。

### マイグレーション失敗時のリカバリ

マイグレーションが途中で失敗すると、`_sqlx_migrations` テーブルに一部のレコードが残り、再実行時に不整合が起きる。

**対策（実装済み）**:

1. **冪等なマイグレーション SQL**: `IF NOT EXISTS` / `DO $$ ... $$` ガードで再実行安全に
2. **リトライ機構**: `main.rs` で 3 回リトライ（5 秒間隔）、失敗時にリカバリ手順をログ出力
3. **管理スクリプト**: `scripts/db-manage.sh` で status / backup / restore / reset-failed を提供

```bash
# 失敗レコードの確認と削除
./scripts/db-manage.sh status
./scripts/db-manage.sh reset-failed

# バックアップ・リストア
./scripts/db-manage.sh backup
./scripts/db-manage.sh restore backups/helpdesk_20260211_120000.sql

# 最終手段（データ全消去）
docker compose down -v
```

### マイグレーション SQL の冪等化パターン

| DDL 文 | 冪等化の方法 |
|---|---|
| `CREATE SCHEMA` | `CREATE SCHEMA IF NOT EXISTS` |
| `CREATE TYPE (ENUM)` | `DO $$ IF NOT EXISTS (SELECT FROM pg_type ...) THEN CREATE TYPE ... $$` |
| `CREATE TABLE` | `CREATE TABLE IF NOT EXISTS` |
| `CREATE INDEX` | `CREATE INDEX IF NOT EXISTS` |
| `CREATE TRIGGER` | `DO $$ IF NOT EXISTS (SELECT FROM pg_trigger ...) THEN CREATE TRIGGER ... $$` |
| `CREATE FUNCTION` | `CREATE OR REPLACE FUNCTION`（元から冪等） |

---

## Azure Document Intelligence

### サポートファイル形式

| 対応 | 非対応 |
|---|---|
| PDF, JPEG, PNG, BMP, TIFF, HEIF, DOCX, XLSX, PPTX | **プレーンテキスト (.txt)**, HTML, CSV |

テストで `.txt` を使うと `400 Bad Request` になる。テストには PDF を使用すること。

### 非同期 API のフロー

```
1. POST /formrecognizer/documentModels/prebuilt-layout:analyze
   → 202 Accepted + Operation-Location ヘッダー

2. GET {Operation-Location}
   → 200 + status: "running" / "succeeded" / "failed"

3. status == "succeeded" のレスポンスから結果を取得
```

### 実装上の注意点

1. **ステータスコードを先に確認**: Operation-Location ヘッダーを取得する前に、レスポンスが 202 であることを確認する
2. **エンドポイント URL の正規化**: Azure ポータルからコピーした URL の末尾に `/` が付く場合がある → `trim_end_matches('/')` で除去
3. **API バージョン**: クエリパラメータ `api-version` を必ず指定（例: `2024-11-30`）

---

## Docker Compose の .env メカニズム

### 2つの異なるメカニズム

| 機能 | 動作 | 用途 |
|---|---|---|
| **暗黙的 `.env` 読み込み** | Compose v2 が自動で `.env` を読み、`${VAR}` を置換 | `compose.yaml` 内の変数展開 |
| **`env_file` ディレクティブ** | 指定ファイルの変数をコンテナ環境変数に直接注入 | サービスコンテナの環境変数設定 |

```yaml
# ${POSTGRES_USER} は .env から自動置換される（暗黙的メカニズム）
services:
  backend:
    environment:
      DATABASE_URL: postgres://${POSTGRES_USER}:${POSTGRES_PASSWORD}@db:5432/${POSTGRES_DB}
```

### トップレベル `env_file` の注意

- Docker Compose のスキーマバリデータがトップレベルの `env_file` をエラーとして報告する場合がある
- `${VAR}` 置換だけが目的なら、暗黙的な `.env` 読み込みで十分

---

## .gitignore 設計原則

### 役割分担

| レベル | 責務 | 例 |
|---|---|---|
| ルート `.gitignore` | プロジェクト横断の共通ルール | `.env`, `.DS_Store`, `.vscode/`, `.idea/`, `backups/` |
| サブディレクトリ `.gitignore` | その技術スタック固有のパターン | `target/`（Rust）, `node_modules/`（Node） |

### パターンのスコープ

- パス区切り（`/`）を含まないパターン（例: `.env`）はルートで定義すれば**全階層**で無視される
- パス区切りを含むパターン（例: `backend/target/`）はそのディレクトリ基準で解釈される
- サブディレクトリの `.gitignore` に重複定義は不要
