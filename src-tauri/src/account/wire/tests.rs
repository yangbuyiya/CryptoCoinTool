use super::*;
use tokio::{io::DuplexStream, sync::mpsc, task::JoinHandle};
use tokio_tungstenite::tungstenite::protocol::Role;

fn credentials() -> Credentials {
    Credentials {
        site: "global".into(),
        api_key: "wire-test-key".into(),
        secret_key: "wire-test-secret".into(),
        passphrase: "wire-test-pass".into(),
    }
}

#[test]
fn fixed_ws_signature_uses_seconds_and_does_not_send_secret() {
    let request = login_message(&credentials(), 1701234567).unwrap();
    let text = request.to_text().unwrap();
    assert!(!text.contains("wire-test-secret"));
    assert_eq!(
        serde_json::from_str::<Value>(text).unwrap(),
        json!({
            "op":"login", "args":[{
                "timestamp":"1701234567", "apiKey":"wire-test-key", "passphrase":"wire-test-pass",
                "sign":"fcuwmsrFG42XRb0PZN3WtC4yfY2/9mUT/OXi9y3l9gc="
            }]
        })
    );
}

#[test]
fn subscription_routes_are_closed_and_cover_derivatives_only() {
    assert_eq!(
        Route::Private.url("global").unwrap(),
        "wss://ws.okx.com/ws/v5/private"
    );
    assert_eq!(
        Route::Public.url("us").unwrap(),
        "wss://wsus.okx.com/ws/v5/public"
    );
    assert_eq!(
        Route::Business.url("eea").unwrap(),
        "wss://wseea.okx.com/ws/v5/business"
    );
    assert_eq!(
        Route::Private.url("global@bad.invalid"),
        Err(ApiError::Invalid)
    );
    for page in [Page::Summary, Page::Positions, Page::Orders, Page::Algos] {
        let (route, topics) = account_topics(page);
        assert_eq!(matches!(route, Route::Business), page == Page::Algos);
        let channels: &[&str] = match page {
            Page::Summary | Page::Positions => &["positions"],
            Page::Orders => &["orders"],
            Page::Algos => &["orders-algo", "algo-advance"],
        };
        assert_eq!(topics.len(), channels.len() * 2);
        for channel in channels {
            for kind in ["SWAP", "FUTURES"] {
                assert!(topics
                    .iter()
                    .any(|t| t["channel"] == *channel && t["instType"] == kind));
            }
        }
    }
}

#[tokio::test]
async fn unverified_and_mock_clients_cannot_open_private_sockets() {
    let (tx, _rx) = mpsc::channel(1);
    let fresh = Client::new(credentials()).unwrap();
    assert_eq!(
        private(&fresh, Page::Orders, false, tx.clone()).await,
        Err(ApiError::Permission)
    );
    let demo = Client::fixture(
        credentials(),
        |_| json!({"code":"0","data":[{"perm":"read_only"}]}),
    )
    .unwrap();
    demo.verify().await.unwrap();
    assert_eq!(
        private(&demo, Page::Positions, true, tx).await,
        Err(ApiError::Unavailable)
    );
}

type Peer = WebSocketStream<DuplexStream>;
async fn mock(
    login: Option<Message>,
    topics: Vec<Value>,
) -> (Peer, mpsc::Receiver<Frame>, JoinHandle<Result<()>>) {
    let (a, b) = tokio::io::duplex(65536);
    let client = WebSocketStream::from_raw_socket(a, Role::Client, None).await;
    let server = WebSocketStream::from_raw_socket(b, Role::Server, None).await;
    let (tx, rx) = mpsc::channel(8);
    (
        server,
        rx,
        tokio::spawn(listen(
            client,
            login,
            topics,
            tx,
            Instant::now() + Duration::from_secs(1),
        )),
    )
}

async fn incoming(peer: &mut Peer) -> Message {
    timeout(Duration::from_secs(1), peer.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap()
}

async fn push(peer: &mut Peer, value: Value) {
    peer.send(Message::text(value.to_string())).await.unwrap()
}

#[tokio::test]
async fn login_precedes_subscribe_and_every_ack_is_required_even_when_data_arrives() {
    let login = login_message(&credentials(), 1701234567).unwrap();
    let (_, topics) = account_topics(Page::Positions);
    let (mut server, mut frames, task) = mock(Some(login.clone()), topics.clone()).await;
    assert_eq!(incoming(&mut server).await, login);
    server.send(Message::text("ping")).await.unwrap();
    assert_eq!(incoming(&mut server).await, Message::text("pong"));
    push(&mut server, json!({"event":"login","code":"0"})).await;
    assert_eq!(
        serde_json::from_str::<Value>(incoming(&mut server).await.to_text().unwrap()).unwrap(),
        json!({"op":"subscribe","args":topics})
    );
    let swap = json!({"channel":"positions","instType":"SWAP"});
    for _ in 0..2 {
        push(&mut server, json!({"event":"subscribe","arg":swap})).await;
    }
    push(
        &mut server,
        json!({"event":"channel-conn-count","channel":"positions","connCount":"1"}),
    )
    .await;
    push(
        &mut server,
        json!({"arg":swap,"data":[{"instType":"SWAP","pos":"2"}]}),
    )
    .await;
    push(&mut server, json!({"event":"subscribe","arg":topics[1]})).await;
    assert!(
        matches!(frames.recv().await,Some(Frame::Data{channel,rows}) if channel=="positions" && rows[0]["pos"]=="2")
    );
    assert!(matches!(frames.recv().await, Some(Frame::Ready)));
    push(&mut server, json!({"event":"channel-conn-count-error"})).await;
    assert_eq!(task.await.unwrap(), Err(ApiError::Limited));
}

#[tokio::test]
async fn login_failure_exposes_only_typed_error_and_never_subscribes() {
    let login = login_message(&credentials(), 1701234567).unwrap();
    let (mut server, mut frames, task) = mock(Some(login), account_topics(Page::Orders).1).await;
    incoming(&mut server).await;
    push(
        &mut server,
        json!({"event":"error","code":"60009","msg":"sensitive echo"}),
    )
    .await;
    assert_eq!(task.await.unwrap(), Err(ApiError::Invalid));
    assert!(frames.recv().await.is_none());
    assert!(!matches!(server.next().await, Some(Ok(_))));
}

#[tokio::test]
async fn rejects_rows_for_different_contracts_and_honors_consumer_shutdown() {
    let topic = json!({"channel":"mark-price","instId":"BTC-USDT-SWAP"});
    let (mut server, _rx, task) = mock(None, vec![topic.clone()]).await;
    incoming(&mut server).await;
    push(
        &mut server,
        json!({"arg":topic,"data":[{"instId":"ETH-USDT-SWAP"}]}),
    )
    .await;
    assert_eq!(task.await.unwrap(), Err(ApiError::Incomplete));
    let (mut server, rx, task) = mock(None, vec![topic]).await;
    incoming(&mut server).await;
    drop(rx);
    assert_eq!(
        timeout(Duration::from_secs(1), task)
            .await
            .unwrap()
            .unwrap(),
        Ok(())
    );
}

#[tokio::test]
async fn missing_ack_times_out_even_if_another_topic_pushes_data() {
    let (_, topics) = account_topics(Page::Orders);
    let (mut server, mut frames, task) = mock(None, topics.clone()).await;
    incoming(&mut server).await;
    push(&mut server, json!({"event":"subscribe","arg":topics[0]})).await;
    push(&mut server, json!({"arg":topics[0],"data":[]})).await;
    assert!(matches!(frames.recv().await, Some(Frame::Data { .. })));
    assert_eq!(
        timeout(Duration::from_secs(2), task)
            .await
            .unwrap()
            .unwrap(),
        Err(ApiError::Network)
    );
    assert!(frames.recv().await.is_none());
}

#[tokio::test]
async fn revoked_key_close_frame_is_not_treated_as_temporary() {
    use tokio_tungstenite::tungstenite::protocol::CloseFrame;
    let (mut server, _rx, task) = mock(None, account_topics(Page::Orders).1).await;
    incoming(&mut server).await;
    server
        .close(Some(CloseFrame {
            code: 4007.into(),
            reason: "revoked".into(),
        }))
        .await
        .unwrap();
    assert_eq!(task.await.unwrap(), Err(ApiError::Invalid));
}

#[tokio::test]
#[ignore = "等待真实心跳超时，仅手动联调"]
async fn idle_connections_require_a_text_pong() {
    let topic = json!({"channel":"mark-price","instId":"BTC-USDT-SWAP"});
    let (mut server, mut rx, task) = mock(None, vec![topic.clone()]).await;
    incoming(&mut server).await;
    push(&mut server, json!({"event":"subscribe","arg":topic})).await;
    assert!(matches!(rx.recv().await, Some(Frame::Ready)));
    for attempt in 0..2 {
        let msg = timeout(IDLE + Duration::from_secs(1), server.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(msg, Message::text("ping"));
        if attempt == 0 {
            server.send(Message::text("pong")).await.unwrap();
        }
    }
    assert_eq!(
        timeout(IO_LIMIT + Duration::from_secs(1), task)
            .await
            .unwrap()
            .unwrap(),
        Err(ApiError::Network)
    );
}

#[tokio::test]
#[ignore = "访问 OKX 公开行情，仅手动联调"]
async fn public_mark_prices() {
    let ids = vec!["BTC-USDT-SWAP".to_string(), "ETH-USDT-SWAP".to_string()];
    let (tx, mut rx) = mpsc::channel(64);
    tokio::select! {
        result = marks("global",&ids,tx) => panic!("public socket ended: {result:?}"),
        result = timeout(Duration::from_secs(20), async {
            let mut ready = false;
            let mut seen = HashSet::new();
            while !ready || seen.len()!=ids.len() {
                match rx.recv().await.unwrap() {
                    Frame::Ready => ready=true,
                    Frame::Data{channel,rows} => {
                        assert_eq!(channel,"mark-price");
                        for row in rows {
                            assert!(row["markPx"].as_str().unwrap().parse::<f64>().unwrap()>0.0);
                            seen.insert(row["instId"].as_str().unwrap().to_owned());
                        }
                    }
                }
            }
        }) => result.unwrap(),
    }
}
