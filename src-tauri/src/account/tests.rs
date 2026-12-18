use super::*;
use serde_json::json;

pub(super) fn sample() -> Credentials {
    Credentials {
        site: "global".into(),
        api_key: "fake-sample-api".into(),
        secret_key: "fake-sample-secret".into(),
        passphrase: "fake-sample-pass".into(),
    }
}

pub(super) fn isolated(dir: &tempfile::TempDir) -> Account {
    Account {
        vault: Arc::new(Vault::in_memory(dir.path().into())),
        demo: Some(Arc::new(demo::Fixture::default())),
        ..Account::new(dir.path().into())
    }
}

pub(super) async fn wait_update(
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<Value>,
    mut matches: impl FnMut(&Value) -> bool,
) -> Value {
    tokio::time::timeout(Duration::from_secs(4), async {
        while let Some(value) = rx.recv().await {
            let text = value.to_string();
            assert!(!text.contains("fake-sample") && !text.contains("raw response"));
            if matches(&value) {
                return value;
            }
        }
        panic!("stream closed before the expected update")
    })
    .await
    .expect("account stream did not update")
}

fn subscribe(
    account: Arc<Account>,
    page: Page,
) -> (
    tokio::task::JoinHandle<()>,
    tokio::sync::mpsc::UnboundedReceiver<Value>,
) {
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let stop = account.stop.subscribe();
    let refresh = account.refresh.subscribe();
    let join = tokio::spawn(async move {
        live::run(&account, page, stop, refresh, |update| {
            tx.send(json!(update)).is_ok()
        })
        .await;
    });
    (join, rx)
}

#[tokio::test]
async fn pushed_marks_and_hedges_share_one_summary_without_polling() {
    let dir = tempfile::tempdir().unwrap();
    let account = Arc::new(isolated(&dir));
    account.connect(Some(sample()), false).await.unwrap();
    let fixture = account.demo.as_ref().unwrap();
    let (join, mut rx) = subscribe(account.clone(), Page::Summary);
    let first = wait_update(&mut rx, |v| v["state"] == "live" && v["estimated"] == true).await;
    let requests = fixture.requests.load(Ordering::Acquire);
    let updated = wait_update(&mut rx, |v| v["rows"][0]["upl"] != first["rows"][0]["upl"]).await;
    assert_eq!(updated["rows"][0]["estimated"], true);
    assert!(updated["rows"][0].get("avgPx").is_none());
    assert!(updated["rows"][0].get("ctVal").is_none());
    fixture.hedged.store(true, Ordering::Release);
    let hedged = wait_update(&mut rx, |v| {
        v["rows"].as_array().is_some_and(|r| r.len() == 3)
    })
    .await;
    assert_eq!(hedged["rows"][0]["direction"], "long");
    assert_eq!(hedged["rows"][1]["direction"], "short");
    fixture.hedged.store(false, Ordering::Release);
    wait_update(&mut rx, |v| {
        v["rows"].as_array().is_some_and(|r| r.len() == 2)
    })
    .await;
    assert_eq!(fixture.requests.load(Ordering::Acquire), requests);
    account.stop(false);
    tokio::time::timeout(Duration::from_secs(1), join)
        .await
        .unwrap()
        .unwrap();
    assert!(rx.recv().await.is_none());
    assert!(account.status().await.unwrap().connected);
}

#[tokio::test]
async fn fallback_requires_fresh_rest_and_lost_permissions_close_stream() {
    let dir = tempfile::tempdir().unwrap();
    let account = Arc::new(isolated(&dir));
    account.connect(Some(sample()), false).await.unwrap();
    let fixture = account.demo.as_ref().unwrap();
    let (join, mut rx) = subscribe(account.clone(), Page::Orders);
    wait_update(&mut rx, |v| {
        v["state"] == "live" && v["rows"][0]["remaining"] == "6"
    })
    .await;
    fixture.filled.store(true, Ordering::Release);
    wait_update(&mut rx, |v| v["state"] == "live" && v["rows"] == json!([])).await;
    fixture.ws_down.store(true, Ordering::Release);
    wait_update(&mut rx, |v| {
        v["state"] == "fallback" && v["rows"] == json!([])
    })
    .await;
    fixture.offline.store(true, Ordering::Release);
    account.refresh.send_replace(());
    let stale = wait_update(&mut rx, |v| v["state"] == "stale").await;
    assert!(stale.get("rows").is_none());
    fixture.ws_down.store(false, Ordering::Release);
    fixture.offline.store(false, Ordering::Release);
    account.refresh.send_replace(());
    wait_update(&mut rx, |v| v["state"] == "live" && v["rows"] == json!([])).await;
    fixture.elevated.store(true, Ordering::Release);
    account.session.lock().unwrap().as_mut().unwrap().verified -= VERIFY_AFTER;
    account.refresh.send_replace(());
    let closed = wait_update(&mut rx, |v| v["state"] == "closed").await;
    assert!(closed.get("rows").is_none());
    join.await.unwrap();
    assert!(!account.status().await.unwrap().connected);
}

#[tokio::test]
async fn session_only_no_saved_input_or_secret_output() {
    let dir = tempfile::tempdir().unwrap();
    let account = isolated(&dir);
    let fixture = account.demo.as_ref().unwrap();
    assert!(!account.status().await.unwrap().connected);
    assert_eq!(fixture.requests.load(Ordering::Relaxed), 0);
    assert!(account.fetch(Page::Orders).await.is_err());
    let status = account.connect(Some(sample()), false).await.unwrap();
    assert!(status.connected && !status.remembered);
    assert!(!serde_json::to_string(&status)
        .unwrap()
        .contains("fake-sample"));
    assert!(account.connect(Some(sample()), false).await.is_err());
    let summary = account.fetch(Page::Summary).await.unwrap();
    assert_eq!(summary.len(), 2);
    for row in summary {
        assert_eq!(row.as_object().unwrap().len(), 6);
        for key in ["key", "instId", "direction", "size", "ccy", "upl"] {
            assert!(row[key].is_string());
        }
        assert!(!row.to_string().contains("fake-sample"));
    }
    account.stop(false);
    for page in [Page::Positions, Page::Orders, Page::Algos] {
        let rows = account.fetch(page).await.unwrap();
        assert!(!rows.is_empty());
        assert!(!json!(rows).to_string().contains("fake-sample"));
    }
    assert!(std::fs::read_dir(dir.path()).unwrap().next().is_none());
    drop(account);
    let next = isolated(&dir);
    assert!(next.connect(None, false).await.is_err());
    assert!(!next.status().await.unwrap().connected);
}

#[tokio::test]
async fn restore_requires_reverification_before_any_private_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let account = isolated(&dir);
    let saved = account.connect(Some(sample()), true).await.unwrap();
    assert!(saved.connected && saved.remembered);
    let restarted = Account {
        vault: account.vault.clone(),
        ..isolated(&dir)
    };
    drop(account);
    let fixture = restarted.demo.as_ref().unwrap();
    assert!(restarted.status().await.unwrap().remembered);
    assert_eq!(fixture.requests.load(Ordering::Relaxed), 0);
    fixture.elevated.store(true, Ordering::Relaxed);
    assert!(restarted.connect(None, false).await.is_err());
    assert!(restarted.fetch(Page::Positions).await.is_err());
    assert_eq!(fixture.requests.load(Ordering::Relaxed), 1);
    fixture.elevated.store(false, Ordering::Relaxed);
    assert!(restarted.connect(None, false).await.unwrap().connected);
    let status = restarted.disconnect().await.unwrap();
    assert!(!status.connected && !status.remembered);
    assert!(restarted.connect(None, false).await.is_err());
}

#[tokio::test]
async fn stale_permissions_suspend_then_revoke_the_session() {
    let dir = tempfile::tempdir().unwrap();
    let account = isolated(&dir);
    let fixture = account.demo.as_ref().unwrap();
    account.connect(Some(sample()), false).await.unwrap();
    account.session.lock().unwrap().as_mut().unwrap().verified -= VERIFY_AFTER;
    fixture.offline.store(true, Ordering::Relaxed);
    assert!(account.fetch(Page::Orders).await.is_err());
    assert!(account.status().await.unwrap().connected);
    assert_eq!(fixture.requests.load(Ordering::Relaxed), 2);
    fixture.offline.store(false, Ordering::Relaxed);
    fixture.elevated.store(true, Ordering::Relaxed);
    assert!(account.fetch(Page::Orders).await.is_err());
    assert!(!account.status().await.unwrap().connected);
    assert!(account.fetch(Page::Orders).await.is_err());
    assert_eq!(fixture.requests.load(Ordering::Relaxed), 3);
}

#[tokio::test]
async fn disconnect_cancels_in_flight_pages_and_rejects_old_errors() {
    let dir = tempfile::tempdir().unwrap();
    let account = isolated(&dir);
    account.connect(Some(sample()), false).await.unwrap();
    let old = account.stop.subscribe();
    let cancel = async {
        tokio::time::sleep(Duration::from_millis(20)).await;
        account.disconnect().await.unwrap();
    };
    let (result, _) = tokio::join!(account.fetch(Page::Algos), cancel);
    assert_eq!(result.unwrap_err(), STOPPED);
    assert!(
        account
            .connect(Some(sample()), false)
            .await
            .unwrap()
            .connected
    );
    assert_eq!(account.handle_error(&old, ApiError::Permission), STOPPED);
    assert!(account.status().await.unwrap().connected);
}
