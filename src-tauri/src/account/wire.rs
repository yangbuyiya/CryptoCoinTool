//! OKX V5 只读推送。每次调用只管理一条连接，调用方丢弃 future 即停止。
//! 订阅确认前也可能收到数据，所有分类确认后才上报 Ready。
use super::{
    client::{ApiError, Client},
    Credentials, Page,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use crypto_coin_tool::okx;
use futures_util::{SinkExt, StreamExt};
use hmac::{Hmac, Mac};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::Sha256;
use std::{
    collections::{BTreeSet, HashSet},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::mpsc::Sender,
    time::{sleep_until, timeout, Instant},
};
use tokio_tungstenite::{tungstenite::Message, WebSocketStream};
use zeroize::Zeroizing;

type Result<T> = std::result::Result<T, ApiError>;
const STARTUP: Duration = Duration::from_secs(15);
const IDLE: Duration = Duration::from_secs(8);
const IO_LIMIT: Duration = Duration::from_secs(5);

pub(super) enum Frame {
    Ready,
    Data { channel: String, rows: Vec<Value> },
}

#[derive(Clone, Copy)]
enum Route {
    Private,
    Business,
    Public,
}

impl Route {
    fn url(self, site: &str) -> Result<String> {
        let host = match site {
            "global" => "ws.okx.com",
            "us" => "wsus.okx.com",
            "eea" => "wseea.okx.com",
            _ => return Err(ApiError::Invalid),
        };
        let path = match self {
            Self::Private => "private",
            Self::Business => "business",
            Self::Public => "public",
        };
        Ok(format!("wss://{host}/ws/v5/{path}"))
    }

    async fn connect(self, site: &str) -> Result<okx::Socket> {
        // 复用现货的 TLS 和系统代理握手。禁重定向，握手成功前绝不发送登录信息。
        timeout(STARTUP, okx::connect(&self.url(site)?))
            .await
            .map_err(|_| ApiError::Network)?
            .map_err(|_| ApiError::Network)
    }
}

fn account_topics(page: Page) -> (Route, Vec<Value>) {
    let mut topics = Vec::new();
    for kind in ["SWAP", "FUTURES"] {
        match page {
            Page::Summary | Page::Positions => topics.push(json!({
                "channel":"positions", "instType":kind,
                "extraParams": r#"{"updateInterval":"2000"}"#,
            })),
            Page::Orders => topics.push(json!({"channel":"orders","instType":kind})),
            Page::Algos => {
                topics.push(json!({"channel":"orders-algo","instType":kind}));
                topics.push(json!({"channel":"algo-advance","instType":kind}));
            }
        }
    }
    let route = if page == Page::Algos {
        Route::Business
    } else {
        Route::Private
    };
    (route, topics)
}

pub(super) async fn private(
    client: &Client,
    page: Page,
    swap_only: bool,
    output: Sender<Frame>,
) -> Result<()> {
    client.ws_timestamp()?;
    let deadline = Instant::now() + STARTUP;
    let (route, mut topics) = account_topics(page);
    if swap_only {
        topics.retain(|topic| topic["instType"] == "SWAP");
    }
    let creds = client.credentials();
    let socket = route.connect(&creds.site).await?;
    let login = login_message(creds, client.ws_timestamp()?)?;
    listen(socket, Some(login), topics, output, deadline).await
}

pub(super) async fn marks(site: &str, instruments: &[String], output: Sender<Frame>) -> Result<()> {
    let unique = instruments.iter().collect::<BTreeSet<_>>();
    if unique.is_empty()
        || unique
            .iter()
            .any(|s| s.is_empty() || s.len() > 128 || s.chars().any(char::is_control))
    {
        return Err(ApiError::Incomplete);
    }
    let topics = unique
        .into_iter()
        .map(|id| json!({"channel":"mark-price","instId":id}))
        .collect();
    let deadline = Instant::now() + STARTUP;
    listen(
        Route::Public.connect(site).await?,
        None,
        topics,
        output,
        deadline,
    )
    .await
}

fn login_message(creds: &Credentials, seconds: i64) -> Result<Message> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Auth<'a> {
        api_key: &'a str,
        passphrase: &'a str,
        timestamp: &'a str,
        sign: &'a str,
    }
    #[derive(Serialize)]
    struct Login<'a> {
        op: &'static str,
        args: [Auth<'a>; 1],
    }
    let timestamp = seconds.to_string();
    let mut mac = Hmac::<Sha256>::new_from_slice(creds.secret_key.as_bytes())
        .map_err(|_| ApiError::Invalid)?;
    mac.update(timestamp.as_bytes());
    mac.update(b"GET/users/self/verify");
    let sign = Zeroizing::new(STANDARD.encode(mac.finalize().into_bytes()));
    let login = Login {
        op: "login",
        args: [Auth {
            api_key: &creds.api_key,
            passphrase: &creds.passphrase,
            timestamp: &timestamp,
            sign: &sign,
        }],
    };
    serde_json::to_string(&login)
        .map(Message::text)
        .map_err(|_| ApiError::Invalid)
}

// 禁止透传原始错误，服务端 msg 可能包含带登录凭据的请求。
fn code_error(code: &str) -> ApiError {
    match code {
        "60005" | "60007" | "60009" | "60024" | "60032" | "50113" | "50119" => ApiError::Invalid,
        "60004" | "60006" => ApiError::Time,
        "60014" | "60023" => ApiError::Limited,
        "50035" | "50110" | "50121" => ApiError::Ip,
        "50030" | "50120" => ApiError::Permission,
        "60008" | "60012" | "60013" | "60018" | "60028" | "64001" | "64002" | "64003" => {
            ApiError::Unavailable
        }
        _ => ApiError::Network,
    }
}

fn decode(text: &str) -> Result<Value> {
    let value: Value = serde_json::from_str(text).map_err(|_| ApiError::Incomplete)?;
    let code = value["code"].as_str().unwrap_or_default();
    match value["event"].as_str() {
        Some("channel-conn-count-error") => Err(ApiError::Limited),
        Some("notice" | "unsubscribe") => Err(ApiError::Network),
        Some("error") => Err(code_error(code)),
        _ if !code.is_empty() && code != "0" => Err(code_error(code)),
        _ => Ok(value),
    }
}

fn dimension(channel: &str) -> &'static str {
    if channel == "mark-price" {
        "instId"
    } else {
        "instType"
    }
}

fn key(arg: &Value) -> Result<(String, String)> {
    let channel = arg["channel"].as_str().ok_or(ApiError::Incomplete)?;
    let value = arg[dimension(channel)]
        .as_str()
        .ok_or(ApiError::Incomplete)?;
    Ok((channel.to_owned(), value.to_owned()))
}

async fn send<S: AsyncRead + AsyncWrite + Unpin>(
    socket: &mut WebSocketStream<S>,
    message: Message,
) -> Result<()> {
    timeout(IO_LIMIT, socket.send(message))
        .await
        .map_err(|_| ApiError::Network)?
        .map_err(|_| ApiError::Network)
}

async fn subscribe<S: AsyncRead + AsyncWrite + Unpin>(
    socket: &mut WebSocketStream<S>,
    topics: &[Value],
) -> Result<()> {
    // 按批订阅，保持每条订阅消息小于 OKX 的 64 KB 限制。
    for args in topics.chunks(128) {
        let request = json!({"op":"subscribe","args":args});
        send(socket, Message::text(request.to_string())).await?;
    }
    Ok(())
}

async fn listen<S: AsyncRead + AsyncWrite + Unpin>(
    mut socket: WebSocketStream<S>,
    login: Option<Message>,
    topics: Vec<Value>,
    output: Sender<Frame>,
    mut deadline: Instant,
) -> Result<()> {
    let expected = topics.iter().map(key).collect::<Result<HashSet<_>>>()?;
    let mut pending = expected.clone();
    let mut logged_in = login.is_none();
    if let Some(message) = login {
        send(&mut socket, message).await?;
    } else {
        subscribe(&mut socket, &topics).await?;
    }
    let mut waiting_pong = false;
    loop {
        // 所有订阅确认共用同一截止时间，持续推送的单个合约不能掩盖其他合约漏订。
        let message = tokio::select! {
            biased;
            _ = output.closed() => return Ok(()),
            _ = sleep_until(deadline) => {
                if !pending.is_empty() || waiting_pong {
                    return Err(ApiError::Network);
                }
                waiting_pong = true;
                deadline = Instant::now() + IO_LIMIT;
                send(&mut socket, Message::text("ping")).await?;
                continue;
            }
            incoming = socket.next() => incoming.and_then(|m| m.ok()).ok_or(ApiError::Network)?,
        };
        if pending.is_empty() && !waiting_pong {
            deadline = Instant::now() + IDLE;
        }
        let value = match message {
            Message::Ping(payload) => {
                send(&mut socket, Message::Pong(payload)).await?;
                continue;
            }
            Message::Pong(_) => continue,
            Message::Text(text) if text == "pong" => {
                waiting_pong = false;
                if pending.is_empty() {
                    deadline = Instant::now() + IDLE;
                }
                continue;
            }
            Message::Text(text) if text == "ping" => {
                send(&mut socket, Message::text("pong")).await?;
                continue;
            }
            Message::Text(text) => decode(&text)?,
            Message::Close(Some(reason)) => {
                return Err(match u16::from(reason.code) {
                    4001 | 4007 => ApiError::Invalid,
                    4013 => ApiError::Permission,
                    4008 | 4009 => ApiError::Limited,
                    _ => ApiError::Network,
                })
            }
            Message::Close(None) => return Err(ApiError::Network),
            _ => return Err(ApiError::Incomplete),
        };
        if !logged_in {
            if value["event"] != "login" || value["code"] != "0" {
                return Err(ApiError::Incomplete);
            }
            logged_in = true;
            subscribe(&mut socket, &topics).await?;
            continue;
        }
        if value["event"] == "channel-conn-count" {
            continue;
        }
        let topic = key(&value["arg"])?;
        if !expected.contains(&topic) {
            return Err(ApiError::Incomplete);
        }
        let frame = match value["event"].as_str() {
            Some("subscribe") => {
                if !pending.remove(&topic) || !pending.is_empty() {
                    continue;
                }
                deadline = Instant::now() + IDLE;
                Frame::Ready
            }
            None => {
                let mut value = value;
                let Value::Array(rows) = value["data"].take() else {
                    return Err(ApiError::Incomplete);
                };
                let (channel, contract) = topic;
                let field = dimension(&channel);
                if rows.iter().any(|row| row[field] != contract) {
                    return Err(ApiError::Incomplete);
                }
                Frame::Data { channel, rows }
            }
            _ => return Err(ApiError::Incomplete),
        };
        timeout(IO_LIMIT, output.send(frame))
            .await
            .map_err(|_| ApiError::Network)?
            .map_err(|_| ApiError::Network)?;
    }
}

#[cfg(test)]
mod tests;
