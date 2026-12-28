//! 対象の指数。
use anyhow::{Result, bail};
use std::ops::RangeInclusive;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Market {
    Sp500,
    Nikkei225,
}

impl Market {
    pub fn parse(s: &str) -> Result<Self> {
        match s {
            "sp500" => Ok(Market::Sp500),
            "nikkei225" => Ok(Market::Nikkei225),
            _ => bail!("MARKET must be sp500 or nikkei225: {s}"),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Market::Sp500 => "sp500",
            Market::Nikkei225 => "nikkei225",
        }
    }

    /// 取得した構成銘柄の数がこの範囲外なら、取得元の形が変わったとみなして同期しない。
    /// S&P500 は複数の株式クラスを含むため 500 を少し超える。
    pub fn plausible_count(self) -> RangeInclusive<usize> {
        match self {
            Market::Sp500 => 490..=520,
            Market::Nikkei225 => 220..=230,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats_markets() {
        assert_eq!(Market::parse("sp500").unwrap(), Market::Sp500);
        assert_eq!(Market::parse("nikkei225").unwrap(), Market::Nikkei225);
        assert!(Market::parse("SP500").is_err());
        assert!(Market::parse("").is_err());
        assert_eq!(Market::Sp500.as_str(), "sp500");
        assert_eq!(Market::Nikkei225.as_str(), "nikkei225");
    }

    #[test]
    fn plausible_count_accepts_only_the_expected_range() {
        assert!(Market::Sp500.plausible_count().contains(&490));
        assert!(Market::Sp500.plausible_count().contains(&520));
        assert!(!Market::Sp500.plausible_count().contains(&489));
        assert!(!Market::Sp500.plausible_count().contains(&521));
        assert!(Market::Nikkei225.plausible_count().contains(&220));
        assert!(Market::Nikkei225.plausible_count().contains(&230));
        assert!(!Market::Nikkei225.plausible_count().contains(&219));
        assert!(!Market::Nikkei225.plausible_count().contains(&231));
    }
}
