use super::*;
#[tokio::test]
#[ignore = "requires tests/loopback.py"]
async fn loopback() {
    let port = std::env::var("TEST_PORT").unwrap().parse().unwrap();
    let pin = std::env::var("TEST_PIN").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("test.sqlite");
    let password = "not a real passphrase";
    for kind in ["password", "key"] {
        let v = Vault::open(&db, password).unwrap();
        let secret = if kind == "key" {
            std::fs::read_to_string(std::env::var("TEST_KEY").unwrap()).unwrap()
        } else {
            "fixture".into()
        };
        v.save(
            Host {
                id: String::new(),
                label: kind.into(),
                host: "127.0.0.1".into(),
                username: "demo".into(),
                port,
                kind: kind.into(),
                tags: "".into(),
            },
            secret,
            if kind == "key" {
                "unlock".into()
            } else {
                String::new()
            },
        )
        .unwrap();
        drop(v);
        let v = Vault::open(&db, password).unwrap();
        let id = v
            .list()
            .unwrap()
            .into_iter()
            .find(|h| h.kind == kind)
            .unwrap()
            .id;
        let store = Arc::new(Mutex::new(Some(v)));
        if kind == "password" {
            assert_eq!(
                ssh::open(store.clone(), &id, String::new(), 80, 24)
                    .await
                    .err(),
                Some(format!("TRUST:{pin}"))
            );
        }
        let trust = if kind == "key" {
            String::new()
        } else {
            pin.clone()
        };
        let live = ssh::open(store.clone(), &id, trust, 80, 24).await.unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(8);
        tx.send(ssh::Action::Resize(100, 32)).await.unwrap();
        tx.send(ssh::Action::Input("probe\n".into())).await.unwrap();
        let mut bytes = Vec::new();
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            live.run(rx, |data| {
                bytes.extend_from_slice(data);
                true
            }),
        )
        .await
        .unwrap()
        .unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.contains("100x32") && text.contains("pong ✓"), "{text}");
    }
}
#[tokio::test]
#[ignore = "requires tests/openssh.py"]
async fn openssh() {
    let dir = tempfile::tempdir().unwrap();
    let v = Vault::open(&dir.path().join("test.sqlite"), "not a real passphrase").unwrap();
    v.save(
        Host {
            id: String::new(),
            label: "openssh".into(),
            host: "127.0.0.1".into(),
            username: std::env::var("TEST_USER").unwrap(),
            port: std::env::var("TEST_PORT").unwrap().parse().unwrap(),
            kind: "key".into(),
            tags: "".into(),
        },
        std::fs::read_to_string(std::env::var("TEST_KEY").unwrap()).unwrap(),
        String::new(),
    )
    .unwrap();
    let id = v.list().unwrap().remove(0).id;
    let store = Arc::new(Mutex::new(Some(v)));
    let pin = std::env::var("TEST_PIN").unwrap();
    let live = ssh::open(store, &id, pin, 80, 24).await.unwrap();
    let (tx, rx) = tokio::sync::mpsc::channel(8);
    tx.send(ssh::Action::Input("echo harbor-$((40+2))\nexit\n".into()))
        .await
        .unwrap();
    let mut bytes = Vec::new();
    tokio::time::timeout(
        std::time::Duration::from_secs(10),
        live.run(rx, |data| {
            bytes.extend_from_slice(data);
            true
        }),
    )
    .await
    .unwrap()
    .unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("harbor-42"), "{text}");
}
