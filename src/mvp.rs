//! MVP 条件で銘柄を選ぶ。直近 15 営業日について次の 3 つをすべて満たすもの。
//! - M（モメンタム）: 15 日のうち 12 日以上で、終値が前日より上がった。
//! - V（出来高）: 15 日目の出来高が 1 日目の 1.25 倍以上。
//! - P（株価）: 15 日目の終値が、期間の直前の日の終値の 1.2 倍以上。
use jiff::civil::Date;

pub const WINDOW: usize = 15;
pub const MIN_UP_DAYS: usize = 12;
pub const MIN_VOLUME_RATIO: f64 = 1.25;
pub const MIN_PRICE_RATIO: f64 = 1.20;

#[derive(Debug, Clone, PartialEq)]
pub struct Bar {
    pub date: Date,
    pub close: f64,
    pub volume: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Signal {
    pub up_days: usize,
    /// 15 日目の出来高 / 1 日目の出来高。
    pub volume_ratio: f64,
    /// 15 日目の終値 / 期間の直前の日の終値。
    pub price_ratio: f64,
    pub close: f64,
}

/// `bars` は古い順の日足。最後の 16 本（直前の日 + 15 日）で判定する。足りなければ判定しない。
pub fn evaluate(bars: &[Bar]) -> Option<Signal> {
    let bars = bars.get(bars.len().checked_sub(WINDOW + 1)?..)?;
    let base = &bars[0];
    let window = &bars[1..];
    let up_days = bars.windows(2).filter(|w| w[1].close > w[0].close).count();
    let first_volume = window[0].volume;
    let last = &window[WINDOW - 1];
    if first_volume <= 0 || base.close <= 0.0 {
        return None;
    }
    let volume_ratio = last.volume as f64 / first_volume as f64;
    let price_ratio = last.close / base.close;
    (up_days >= MIN_UP_DAYS && volume_ratio >= MIN_VOLUME_RATIO && price_ratio >= MIN_PRICE_RATIO)
        .then_some(Signal {
            up_days,
            volume_ratio,
            price_ratio,
            close: last.close,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-01-01 から 1 日ずつ進む日足を作る。`closes` は直前の日を含む 16 本。
    fn bars(closes: &[f64], first_volume: i64, last_volume: i64) -> Vec<Bar> {
        let start: Date = "2026-01-01".parse().unwrap();
        let n = closes.len();
        closes
            .iter()
            .enumerate()
            .map(|(i, &close)| Bar {
                date: start.saturating_add(jiff::Span::new().days(i as i64)),
                close,
                volume: match i {
                    1 => first_volume,
                    _ if i == n - 1 => last_volume,
                    _ => 1_000,
                },
            })
            .collect()
    }

    /// 100 から始め、`downs` に挙げた日（1〜15）だけ 0.5 下げ、ほかは `step` ずつ上げる。
    fn path(step: f64, downs: &[usize]) -> Vec<f64> {
        let mut v = vec![100.0];
        for day in 1..=WINDOW {
            let prev = v[day - 1];
            v.push(if downs.contains(&day) {
                prev - 0.5
            } else {
                prev + step
            });
        }
        v
    }

    #[test]
    fn matches_when_all_three_hold() {
        // 12 日上げ・3 日下げ、+12×2.0−1.5 = +22.5%、出来高 1.3 倍。
        let s = evaluate(&bars(&path(2.0, &[3, 7, 11]), 1_000, 1_300)).unwrap();
        assert_eq!(s.up_days, 12);
        assert!((s.price_ratio - 1.225).abs() < 1e-9);
        assert!((s.volume_ratio - 1.3).abs() < 1e-9);
    }

    #[test]
    fn rejects_each_failing_condition() {
        // M: 上げは 11 日。
        assert!(evaluate(&bars(&path(2.5, &[2, 5, 8, 11]), 1_000, 2_000)).is_none());
        // P: +12×1.5−1.5 = +16.5%。
        assert!(evaluate(&bars(&path(1.5, &[3, 7, 11]), 1_000, 2_000)).is_none());
        // V: 出来高 1.2 倍。
        assert!(evaluate(&bars(&path(2.0, &[3, 7, 11]), 1_000, 1_200)).is_none());
        // ちょうど境界（12 日、1.25 倍、+20%）は満たす。14 日目は 119.4 なので 15 日目の 120 は上昇。
        let mut closes = path(1.9, &[3, 7, 11]);
        *closes.last_mut().unwrap() = 120.0;
        assert!(evaluate(&bars(&closes, 1_000, 1_250)).is_some());
    }

    #[test]
    fn equal_closes_do_not_count_as_up_days() {
        // 11 日上げ・1 日据え置き・3 日下げ。株価と出来高は条件を満たすが、上昇は 11 日。
        let mut closes = vec![100.0];
        for day in 1..=WINDOW {
            let prev = closes[day - 1];
            closes.push(match day {
                4 => prev,
                8 | 12 | 15 => prev - 0.5,
                _ => prev + 2.0,
            });
        }
        assert!(evaluate(&bars(&closes, 1_000, 1_300)).is_none());
    }

    #[test]
    fn uses_only_the_latest_sixteen_bars_and_needs_enough_history() {
        let mut closes = vec![500.0, 1.0];
        closes.extend(path(2.0, &[3, 7, 11]));
        assert!(evaluate(&bars(&closes, 1_000, 1_300)).is_some());
        assert!(evaluate(&bars(&path(2.0, &[3, 7, 11])[1..], 1_000, 1_300)).is_none());
        assert!(evaluate(&bars(&path(2.0, &[]), 0, 1_300)).is_none());
    }
}
