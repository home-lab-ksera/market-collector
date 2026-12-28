//! MVP の該当銘柄を api-hub の通知キュー経由で Slack に送る。
use crate::{config::Market, mvp::Signal};
use anyhow::{Result, bail};
use jiff::civil::Date;
use serde_json::json;

pub struct Hit {
    pub symbol: String,
    pub name: String,
    pub signal: Signal,
}

pub fn label(market: Market) -> &'static str {
    match market {
        Market::Sp500 => "S&P500",
        Market::Nikkei225 => "日経225",
    }
}

pub fn message(market: Market, date: Date, hits: &[Hit]) -> String {
    let mut text = format!(
        "*MVP 該当銘柄* {} {date}（{} 銘柄）\n直近 15 営業日: 12 日以上上昇・出来高 1.25 倍以上・株価 +20% 以上",
        label(market),
        hits.len()
    );
    for h in hits {
        let s = &h.signal;
        text.push_str(&format!(
            "\n• *{}* {}　上昇 {}/15 日・株価 {:+.1}%・出来高 {:.2} 倍・終値 {}",
            h.symbol,
            h.name,
            s.up_days,
            (s.price_ratio - 1.0) * 100.0,
            s.volume_ratio,
            s.close
        ));
    }
    text
}

/// 指数と取引日ごとに 1 通にするための ID。同じ日に再実行しても api-hub が同じ通知として扱う（冪等）。
pub fn event_id(market: Market, date: Date) -> String {
    format!("mvp:{}:{date}", market.as_str())
}

pub async fn send(
    http: &reqwest::Client,
    api_hub: &str,
    channel: &str,
    event_id: &str,
    text: &str,
) -> Result<()> {
    let resp = http
        .post(format!("{api_hub}/notifications"))
        .json(&json!({
            "producer": "market-collector",
            "event_id": event_id,
            "channel": channel,
            "text": text,
        }))
        .send()
        .await?;
    match resp.status().as_u16() {
        200..=299 => Ok(()),
        // 同じ日の通知を、違う内容（日足の修正などで該当が変わった）でもう一度送ろうとした。最初の通知を正とする。
        409 => {
            eprintln!("{event_id}: already notified with different content; keeping the first one");
            Ok(())
        }
        status => bail!(
            "{event_id}: api-hub returned {status}: {}",
            resp.text().await.unwrap_or_default()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    fn serve(responses: Vec<(u16, &'static str)>) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let captured = requests.clone();
        std::thread::spawn(move || {
            for (status, body) in responses {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = Vec::new();
                let mut chunk = [0u8; 1024];
                loop {
                    let n = stream.read(&mut chunk).unwrap();
                    buf.extend_from_slice(&chunk[..n]);
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&buf[..pos]).to_string();
                        let len = headers
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        while buf.len() < pos + 4 + len {
                            let n = stream.read(&mut chunk).unwrap();
                            buf.extend_from_slice(&chunk[..n]);
                        }
                        break;
                    }
                }
                captured
                    .lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&buf).to_string());
                let reason = match status {
                    200 => "OK",
                    409 => "Conflict",
                    _ => "Internal Server Error",
                };
                write!(
                    stream,
                    "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
                stream.flush().unwrap();
            }
        });
        (format!("http://{addr}"), requests)
    }

    #[test]
    fn event_ids_are_stable_per_market_and_date() {
        let date: Date = "2026-11-20".parse().unwrap();
        assert_eq!(event_id(Market::Sp500, date), "mvp:sp500:2026-11-20");
        assert_eq!(
            event_id(Market::Nikkei225, date),
            "mvp:nikkei225:2026-11-20"
        );
    }

    #[tokio::test]
    async fn posts_notification_and_treats_conflict_as_sent() {
        let (url, requests) = serve(vec![(200, "{}"), (409, "{}")]);
        let http = reqwest::Client::new();
        send(&http, &url, "C1", "evt-1", "hello").await.unwrap();
        send(&http, &url, "C1", "evt-1", "hello").await.unwrap();
        let reqs = requests.lock().unwrap();
        assert_eq!(reqs.len(), 2);
        assert!(
            reqs[0].starts_with("POST /notifications HTTP/1.1"),
            "{}",
            reqs[0]
        );
        let body = reqs[0].split("\r\n\r\n").nth(1).unwrap();
        let payload: serde_json::Value = serde_json::from_str(body).unwrap();
        assert_eq!(
            payload,
            json!({
                "producer": "market-collector",
                "event_id": "evt-1",
                "channel": "C1",
                "text": "hello",
            })
        );
    }

    #[tokio::test]
    async fn reports_api_hub_errors() {
        let (url, _) = serve(vec![(500, "boom")]);
        let http = reqwest::Client::new();
        let err = send(&http, &url, "C1", "evt-2", "hi")
            .await
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("evt-2") && err.contains("500") && err.contains("boom"),
            "{err}"
        );
    }

    #[test]
    fn formats_hits() {
        let hits = [Hit {
            symbol: "7203.T".into(),
            name: "トヨタ自動車".into(),
            signal: Signal {
                up_days: 13,
                volume_ratio: 1.5,
                price_ratio: 1.234,
                close: 3312.0,
            },
        }];
        let text = message(Market::Nikkei225, "2026-11-20".parse().unwrap(), &hits);
        assert!(
            text.starts_with("*MVP 該当銘柄* 日経225 2026-11-20（1 銘柄）"),
            "{text}"
        );
        assert!(
            text.ends_with(
                "• *7203.T* トヨタ自動車　上昇 13/15 日・株価 +23.4%・出来高 1.50 倍・終値 3312"
            ),
            "{text}"
        );
    }
}
