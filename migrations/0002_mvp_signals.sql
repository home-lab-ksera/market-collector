-- MVP 条件に該当した銘柄。該当日の 1 か月後に値動きを Slack に報告する（reviewed_at が報告済みの印）。
-- 条件を満たしている間は毎日該当するので、同じ銘柄が続く日付で何度も現れる。
CREATE TABLE mvp_signals (
    market      text        NOT NULL CHECK (market IN ('sp500', 'nikkei225')),
    -- 該当した取引日（取引所の現地日付）。
    signal_date date        NOT NULL,
    symbol      text        NOT NULL,
    name        text        NOT NULL,
    reviewed_at timestamptz,
    PRIMARY KEY (market, signal_date, symbol)
);

CREATE INDEX mvp_signals_pending ON mvp_signals (market, signal_date) WHERE reviewed_at IS NULL;
