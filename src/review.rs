//! MVP の該当から 1 か月後の値動きを報告する。該当日の終値を基準に、1 か月後の終値と、その間の高値・安値を出す。
use crate::config::Market;
use jiff::civil::Date;

#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub symbol: String,
    pub name: String,
    /// 該当日の終値。
    pub base: Option<f64>,
    /// 1 か月後の日（休場ならその前の取引日）とその終値。指数から外れて日足が途切れたら、その前の最後の日。
    pub end: Option<(Date, f64)>,
    /// 該当日の翌日から 1 か月後の日までの終値の最大・最小。
    pub high: Option<f64>,
    pub low: Option<f64>,
}

impl Outcome {
    /// 該当日の終値からの変化率。日足が無ければ `None`。
    pub fn change(&self) -> Option<f64> {
        Some(self.end?.1 / self.base? - 1.0)
    }
}

fn pct(ratio: f64) -> String {
    format!("{:+.1}%", ratio * 100.0)
}

pub fn event_id(market: Market, signal_date: Date) -> String {
    format!("mvp-review:{}:{signal_date}", market.as_str())
}

pub fn message(market: Market, signal_date: Date, outcomes: &[Outcome]) -> String {
    // 見出しの日付は、多くの銘柄がそろう最も新しい日。それより前で途切れた銘柄には個別に日付を付ける。
    let last = outcomes.iter().filter_map(|o| o.end.map(|e| e.0)).max();
    let mut text = format!(
        "*MVP 該当から 1 か月後* {} {signal_date} の該当（{} 銘柄）→ {}",
        crate::notify::label(market),
        outcomes.len(),
        last.map_or("日足なし".into(), |d| d.to_string()),
    );
    let mut changes = Vec::new();
    for o in outcomes {
        text.push_str(&format!("\n• *{}* {}　", o.symbol, o.name));
        let (Some(change), Some(base), Some((end_date, end))) = (o.change(), o.base, o.end) else {
            text.push_str("日足なし");
            continue;
        };
        changes.push(change);
        text.push_str(&format!("{}（{base} → {end}", pct(change)));
        if Some(end_date) != last {
            text.push_str(&format!("、{end_date} まで"));
        }
        text.push('）');
        if let (Some(high), Some(low)) = (o.high, o.low) {
            text.push_str(&format!(
                "・期間中 高値 {}・安値 {}",
                pct(high / base - 1.0),
                pct(low / base - 1.0)
            ));
        }
    }
    if !changes.is_empty() {
        let up = changes.iter().filter(|c| **c > 0.0).count();
        text.push_str(&format!(
            "\n平均 {}・上昇 {up}/{} 銘柄",
            pct(changes.iter().sum::<f64>() / changes.len() as f64),
            changes.len()
        ));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Date {
        s.parse().unwrap()
    }

    #[test]
    fn event_ids_are_stable_per_market_and_date() {
        assert_eq!(
            event_id(Market::Sp500, d("2026-11-20")),
            "mvp-review:sp500:2026-11-20"
        );
        assert_eq!(
            event_id(Market::Nikkei225, d("2026-11-20")),
            "mvp-review:nikkei225:2026-11-20"
        );
    }

    #[test]
    fn counts_only_positive_changes_as_up() {
        let o = |symbol: &str, end_close: f64| Outcome {
            symbol: symbol.into(),
            name: "社名".into(),
            base: Some(100.0),
            end: Some((d("2026-12-18"), end_close)),
            high: None,
            low: None,
        };
        let text = message(
            Market::Sp500,
            d("2026-11-20"),
            &[o("A", 105.0), o("B", 103.0), o("C", 90.0), o("D", 100.0)],
        );
        assert!(text.contains("• *A* 社名　+5.0%（100 → 105）\n"), "{text}");
        assert!(text.ends_with("平均 -0.5%・上昇 2/4 銘柄"), "{text}");
    }

    #[test]
    fn formats_outcomes() {
        let o = |symbol: &str, end: Option<(&str, f64)>| Outcome {
            symbol: symbol.into(),
            name: "社名".into(),
            base: Some(100.0),
            end: end.map(|(date, close)| (d(date), close)),
            high: Some(112.0),
            low: Some(97.5),
        };
        let text = message(
            Market::Nikkei225,
            d("2026-11-20"),
            &[
                o("1111.T", Some(("2026-12-18", 105.0))),
                o("2222.T", Some(("2026-12-10", 90.0))),
                o("3333.T", None),
            ],
        );
        assert_eq!(
            text,
            "*MVP 該当から 1 か月後* 日経225 2026-11-20 の該当（3 銘柄）→ 2026-12-18\n\
             • *1111.T* 社名　+5.0%（100 → 105）・期間中 高値 +12.0%・安値 -2.5%\n\
             • *2222.T* 社名　-10.0%（100 → 90、2026-12-10 まで）・期間中 高値 +12.0%・安値 -2.5%\n\
             • *3333.T* 社名　日足なし\n\
             平均 -2.5%・上昇 1/2 銘柄"
        );
    }
}
