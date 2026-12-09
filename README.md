# market-collector

S&P500 と日経225 の全構成銘柄について、組み入れ・除外の履歴と日足（終値・出来高）を PostgreSQL に保存し、
MVP 条件を満たす銘柄を Slack に通知するバッチです。
home-lab-k8s の CronJob `market-collector-sp500` / `market-collector-nikkei225`（sandbox）として動きます。

## 動き

1 回の実行で 1 つの指数（`MARKET`）を扱います。

1. `migrations/` を適用する。
2. 構成銘柄の一覧を取る。
   - S&P500: 英語版 Wikipedia の [List of S&P 500 companies](https://en.wikipedia.org/wiki/List_of_S%26P_500_companies) の表（wikitext）。
   - 日経225: 日経の公開 CSV（`nikkei_stock_average_weight_jp.csv`、Shift_JIS）。月末時点のウエート一覧のため、入れ替えの反映が遅れることがある。
3. 件数が想定外（S&P500 は 490〜520、日経225 は 220〜230）なら、取得元の形が変わったとみなして何もせず失敗する。
4. `index_memberships` と突き合わせる。一覧に現れた銘柄は期間を開き（`added_on`）、消えた銘柄は閉じる（`removed_on`）。
   再び組み入れられたら新しい期間を作る。ティッカーの変更は「旧ティッカーの除外と新ティッカーの組み入れ」として記録される。
5. 有効な全銘柄の日足を Yahoo Finance から取り、`daily_prices` に upsert する。
   日足の無い銘柄は `BACKFILL_RANGE`（既定 `10y`）、それ以外は `LOOKBACK_RANGE`（既定 `1mo`）を取り直す。値が変わった行だけ更新する。
6. 取引中でまだ確定していない当日分と、終値か出来高が無い日は保存しない。
7. MVP 条件で銘柄を選び、1 つ以上あれば記録して Slack に通知する（下の「MVP 通知」）。
8. 該当日から 1 か月が経った該当について、その間の値動きを Slack に報告する（下の「1 か月後の報告」）。
9. 1 銘柄でも価格が取れないか通知に失敗したら、残りを処理したうえで終了コード 1 で終わる。

`added_on` / `removed_on` は変化を検知した日（JST）で、指数の正式な実施日ではありません。
初回の実行より前の組み入れ・除外は持ちません（初回の銘柄は初回の日付で組み入れとして記録されます）。
除外した銘柄の日足は消しません。

Yahoo Finance の chart API は非公式です。応答の形が変わると失敗します。
日経の CSV は日経の著作物です。取り込んだ一覧を再配布しないでください（このリポジトリのテストは架空のデータを使っています）。

## MVP 通知

有効な構成銘柄のうち、直近 15 営業日で次の 3 つをすべて満たすものを選びます（`src/mvp.rs`）。

| 条件 | 判定 |
|---|---|
| M（モメンタム） | 15 日のうち 12 日以上で、終値が前日より上がった |
| V（出来高） | 15 日目の出来高が 1 日目の 1.25 倍以上 |
| P（株価） | 15 日目の終値が、期間の直前の日（16 営業日前）の終値の 1.2 倍以上 |

- 最新の取引日がその指数の最新の取引日と違う銘柄（売買停止など）と、日足が 16 本に満たない銘柄は判定しません。
- 該当があれば、指数と取引日ごとに 1 通を api-hub の `POST /notifications`（`producer=market-collector`、`event_id=mvp:<指数>:<取引日>`）に送ります。
  条件を満たしている間は毎日通知します。同じ日に再実行しても二重には送りません。
- 該当が無い日は送りません。
- 通知の経路だけを確かめるときは `NOTIFY_TEST=1` で実行します。テストの 1 通を送って終わり、収集はしません。

### 1 か月後の報告

該当は `mvp_signals` に記録し、該当日の 1 か月後の日がその指数の最新の取引日以前になった最初の実行で、該当日ごとに 1 通を送ります（`event_id=mvp-review:<指数>:<該当日>`、`src/review.rs`）。

- 銘柄ごとに、該当日の終値から 1 か月後の日（休場ならその前の取引日）の終値までの変化率と、その間の終値の最高・最安を出します。最後に平均と上昇した銘柄の数を付けます。
- 条件を満たしている間は毎日該当するので、同じ銘柄が続く日付の報告に何度も現れます。
- 指数から外れた銘柄は日足が途切れるので、最後の日までの値動きを日付付きで出します。
- 送れた該当日だけ報告済み（`reviewed_at`）にします。失敗した分は次の実行で送り直します。
- 送り先が無いときはログに出すだけで、報告済みにはしません。

## 設定

| 環境変数 | 内容 |
|---|---|
| `MARKET` | `sp500` か `nikkei225`（必須） |
| `LOOKBACK_RANGE` | 日足がある銘柄で毎回取り直す期間。既定 `1mo` |
| `BACKFILL_RANGE` | 日足の無い銘柄で取る期間。既定 `10y`（`max` で上場来） |
| `REQUEST_INTERVAL_MS` | Yahoo への要求の間隔。既定 `1000` |
| `API_HUB_URL` `SLACK_CHANNEL` | MVP 通知の送り先（例: `http://api-hub.sandbox.svc:3000`、`C09DNN3S76D`）。無ければ該当をログに出すだけ |
| `NOTIFY_TEST` | `1` なら通知のテストだけを行う |
| `CONSTITUENTS_URL` `YAHOO_BASE_URL` `USER_AGENT` | 取得先と User-Agent の上書き（テスト用） |
| `PGHOST` `PGUSER` `PGDATABASE` `PGPASSWORD` `PGSSLROOTCERT` | 共用 PostgreSQL への接続（`verify-full`） |
| `DATABASE_URL` | 指定すると `PG*` より優先する（ローカル用） |

## テーブル

```sql
index_memberships (
  id bigint, market text,            -- 'sp500' | 'nikkei225'
  symbol text, name text,            -- symbol は Yahoo のシンボル（BRK-B、7203.T）
  added_on date, removed_on date     -- removed_on が NULL なら現在の構成銘柄
)
daily_prices (
  symbol text, trade_date date,      -- 主キー。trade_date は取引所の現地日付
  currency text, close numeric(18,4), volume bigint, fetched_at timestamptz
)
mvp_signals (
  market text, signal_date date,     -- 主キー（market, signal_date, symbol）
  symbol text, name text,
  reviewed_at timestamptz            -- 1 か月後の報告を送った時刻
)
```

ある日の構成銘柄の終値:

```sql
SELECT m.symbol, m.name, p.close, p.volume
FROM index_memberships m
JOIN daily_prices p ON p.symbol = m.symbol AND p.trade_date = DATE '2026-11-18'
WHERE m.market = 'sp500'
  AND m.added_on <= p.trade_date AND (m.removed_on IS NULL OR m.removed_on > p.trade_date);
```

## 開発

```bash
cargo test --locked
# DB を使うテスト（空の DB を用意する）
TEST_DATABASE_URL=postgres://postgres@127.0.0.1:5432/market_test cargo test --locked -- --ignored --test-threads=1
# ローカルで実行
DATABASE_URL=postgres://... MARKET=nikkei225 cargo run
```

`main` への push で GitHub Actions が検証し、Harbor の `sandbox/market-collector:latest` に公開します。
