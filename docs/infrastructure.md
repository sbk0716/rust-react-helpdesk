# インフラストラクチャ

Docker Compose によるコンテナ構成、Dockerfile、nginx 設定、起動順序を解説します。

## Docker Compose 構成

4 つのサービスと 2 つの永続ボリュームで構成されています。設定ファイルは `compose.yaml` を参照してください。

| サービス | イメージ | ポート | ボリューム |
|---|---|---|---|
| db | postgres:16-alpine | 5432 | db-data |
| azurite | mcr.microsoft.com/azure-storage/azurite | 10000 | azurite-data |

### Azurite の起動オプション

Azurite には以下のフラグを指定しています（`compose.yaml` 参照）。

| フラグ | 目的 |
|---|---|
| `--blobHost 0.0.0.0` | コンテナ外からのアクセスを許可 |
| `--loose` | ヘッダー検証を緩和（SDK バージョン差異を許容） |
| `--disableTelemetry` | テレメトリ送信を無効化（SSL エラー回避） |
| `--skipApiVersionCheck` | API バージョンチェックをスキップ |

`--disableTelemetry` がないと、Azurite が ApplicationInsights へテレメトリを送信しようとし、企業プロキシ環境で `self-signed certificate in certificate chain` エラーが発生します。
| backend | カスタム（Dockerfile.backend） | 8080 | なし |
| frontend | カスタム（Dockerfile.frontend） | 80 | なし |

## 起動順序

Docker Compose の `depends_on` と `condition` により、サービスの起動順序が制御されています。

```mermaid
sequenceDiagram
    autonumber
    participant DC as docker compose
    participant DB as PostgreSQL
    participant AZ as Azurite
    participant BE as Backend
    participant FE as Frontend

    DC->>DB: 起動
    DC->>AZ: 起動
    DB->>DB: healthcheck（pg_isready）
    DB-->>DC: healthy
    AZ-->>DC: started
    DC->>BE: 起動（depends_on: db healthy, azurite started）
    BE->>BE: マイグレーション実行
    BE->>AZ: コンテナ作成確認
    BE-->>DC: 起動完了
    DC->>FE: 起動（depends_on: backend）
```

- **db**: healthcheck（`pg_isready`、5 秒間隔、最大 5 回）で起動完了を判定
- **azurite**: 起動したことのみ確認（healthcheck なし）
- **backend**: db の healthcheck 通過 + azurite の起動を待ってから起動
- **frontend**: backend の起動を待ってから起動

## Dockerfile

### Backend（Dockerfile.backend）

マルチステージビルドで、ビルド環境とランタイム環境を分離しています。

| ステージ | ベースイメージ | 役割 |
|---|---|---|
| builder | rust:1.93-slim | Rust コンパイル |
| runtime | debian:bookworm-slim | 実行環境 |

**ビルドの最適化**: `Cargo.toml` と `Cargo.lock` を先にコピーし、ダミーの `main.rs` でビルドすることで依存クレートのキャッシュを活用しています。ソースコード変更時は依存クレートの再ビルドをスキップできます。

### Frontend（Dockerfile.frontend）

| ステージ | ベースイメージ | 役割 |
|---|---|---|
| builder | node:22-alpine | npm install + Vite ビルド |
| runtime | nginx:alpine | 静的ファイル配信 |

`npm ci` で依存をインストールし、`npm run build` で静的ファイルを生成。nginx イメージにコピーして配信します。

## nginx 設定

`nginx.conf` で 2 つのロケーションを定義しています。

| パス | 動作 |
|---|---|
| `/` | 静的ファイル配信 + SPA フォールバック（`try_files $uri $uri/ /index.html`） |
| `/api/` | backend:8080 へのリバースプロキシ |

- **SPA フォールバック**: React Router がクライアントサイドルーティングを行うため、存在しないパスへのリクエストは `index.html` にフォールバックします
- **ファイルアップロード上限**: `client_max_body_size 50m` で 50MB まで許容
- **プロキシヘッダー**: `X-Real-IP`, `X-Forwarded-For`, `X-Forwarded-Proto` を付与

## 環境変数

`.env.example` をコピーして `.env` を作成します。Docker Compose は `.env` ファイルを自動的に読み込み、`${VAR}` を置換します。

| カテゴリ | 変数例 | 説明 |
|---|---|---|
| PostgreSQL | `POSTGRES_USER`, `POSTGRES_PASSWORD`, `POSTGRES_DB` | DB 接続情報 |
| Azurite | `AZURITE_BLOB_CONNECTION_STRING` | Blob Storage エミュレータ接続文字列 |
| Azure AI | `AZURE_DOCUMENT_INTELLIGENCE_ENDPOINT` 等 | オプション（未設定でも動作） |
| Server | `BACKEND_PORT`, `FRONTEND_PORT` | 公開ポート |

> `.env` には実際の認証情報が含まれるため、`.gitignore` で除外しています。

## CA 証明書（企業プロキシ環境）

企業プロキシ（Netskope 等）を使用する環境では、`.certs/nscacert.pem` に CA 証明書を配置し、Docker ビルドとランタイムの両方で使用しています。

- **ビルドステージ**: `update-ca-certificates` で証明書をインストール（crates.io / npm レジストリへのアクセスに必要）
- **ランタイム**: `SSL_CERT_FILE` 環境変数で証明書パスを指定（Azure サービスへのアクセスに必要）

企業プロキシを使用しない環境では、この設定は不要です。

## DB 管理スクリプト

`scripts/db-manage.sh` で、マイグレーション状況の確認やバックアップ・リカバリが行えます。

| コマンド | 内容 |
|---|---|
| `./scripts/db-manage.sh status` | マイグレーション適用状況を表示（失敗レコードがあれば警告） |
| `./scripts/db-manage.sh backup` | `backups/` に pg_dump を保存 |
| `./scripts/db-manage.sh restore <file>` | バックアップファイルからリストア |
| `./scripts/db-manage.sh reset-failed` | 失敗したマイグレーションレコードを削除（再実行可能にする） |

マイグレーションが途中で失敗した場合のリカバリフローは以下の通りです。

```mermaid
graph TD
    A[マイグレーション失敗] -->|"状況確認"| B["db-manage.sh status"]
    B -->|"失敗レコードあり"| C["db-manage.sh backup"]
    C -->|"バックアップ後"| D["db-manage.sh reset-failed"]
    D -->|"再実行"| E["docker compose restart backend"]
    E -->|"成功"| F[復旧完了]
    E -->|"再度失敗"| G["db-manage.sh restore で巻き戻し"]
```
