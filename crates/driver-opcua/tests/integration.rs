#![cfg(feature = "sim-tests")]

use opcua::crypto::{CertificateStore, X509};
use std::fs;
use std::path::Path;
use std::time::Duration;
use tokio::net::TcpListener;

use futures_util::StreamExt;
use openwebhmi_driver_api::{Driver, TagAddress};
use openwebhmi_driver_opcua::OpcUaDriver;
use openwebhmi_protocol::{Quality, TagValue};
use tokio::time::timeout;

#[tokio::test]
async fn local_runtime_can_use_its_advertised_name_over_ipv4_loopback() {
    let sim = sim_opcua::start_ephemeral().await.unwrap();
    let mut driver = OpcUaDriver::new();
    driver
        .connect(serde_json::json!({
            "endpoint": sim.endpoint().replace("127.0.0.1", "mill.invalid"),
            "connect_via_loopback": true,
            "security_policy": "None",
            "message_security_mode": "None",
            "pki_dir": "./target/opcua-loopback-test-pki"
        }))
        .await
        .unwrap();
    let pressure = format!("ns={};s=Pressure", sim.namespace_index());
    assert_eq!(
        driver.read(&TagAddress::new(pressure)).await.unwrap(),
        TagValue::Real(12.5)
    );
    driver.disconnect().await.unwrap();
    sim.stop();
}

#[tokio::test]
async fn sim_reads_browses_writes_and_subscribes() {
    let sim = sim_opcua::start_ephemeral().await.unwrap();
    let mut driver = OpcUaDriver::new();
    assert!(
        driver
            .connect(serde_json::json!({
                "endpoint": sim.endpoint(),
                "pki_dir": "./target/opcua-driver-test-pki"
            }))
            .await
            .is_err(),
        "secure defaults must reject a None-only simulator"
    );
    driver
        .connect(serde_json::json!({
            "endpoint": sim.endpoint(),
            "security_policy": "None",
            "message_security_mode": "None",
            "sampling_interval_ms": 100,
            "pki_dir": "./target/opcua-driver-test-pki"
        }))
        .await
        .unwrap();
    let pressure = format!("ns={};s=Pressure", sim.namespace_index());

    assert_eq!(
        driver.read(&TagAddress::new(&pressure)).await.unwrap(),
        TagValue::Real(12.5)
    );
    let tree = driver.browse(None).await.unwrap();
    assert!(
        tree.iter().any(|node| node.name == "Pressure"),
        "browse should expose Pressure: {tree:?}"
    );

    let mut stream = driver
        .subscribe(vec![TagAddress::new("invalid"), TagAddress::new(&pressure)])
        .await
        .unwrap();
    let invalid = stream.next().await.unwrap();
    assert_eq!(invalid.address.raw, "invalid");
    assert_eq!(invalid.quality, Quality::Bad);
    sim.set_pressure(42.25).unwrap();
    let update = timeout(Duration::from_secs(2), stream.next())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(update.quality, Quality::Good);

    driver
        .write(&TagAddress::new(&pressure), TagValue::Real(7.5))
        .await
        .unwrap();
    assert_eq!(
        driver.read(&TagAddress::new(&pressure)).await.unwrap(),
        TagValue::Real(7.5)
    );
    // The gateway indexes by original spelling, even for equivalent NodeIds.
    let alias = format!("ns=0{};s=Pressure", sim.namespace_index());
    let mut aliases = driver
        .subscribe(vec![TagAddress::new(&pressure), TagAddress::new(&alias)])
        .await
        .unwrap();
    let mut received = vec![];
    for _ in 0..2 {
        let sample = timeout(Duration::from_secs(2), aliases.next())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(sample.quality, Quality::Good);
        received.push(sample.address.raw);
    }
    assert!(received.contains(&pressure) && received.contains(&alias));
    sim.stop();
}

fn trust_fixture(peer: &Path, local: &Path) {
    let der = fs::read(peer.join("own/cert.der")).unwrap();
    let name = CertificateStore::cert_file_name(&X509::from_der(&der).unwrap());
    let rejected = local.join("rejected").join(&name);
    if rejected.exists() {
        assert_eq!(fs::read(&rejected).unwrap(), der);
        fs::rename(rejected, local.join("trusted").join(name)).unwrap();
    } else {
        fs::write(local.join("trusted").join(name), der).unwrap();
    }
}

#[tokio::test]
async fn secure_session_requires_explicit_peer_trust() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = listener.local_addr().unwrap();
    let root = std::env::temp_dir().join(format!(
        "openwebhmi-opcua-{}-{}",
        std::process::id(),
        listener.local_addr().unwrap().port()
    ));
    fs::create_dir(&root).unwrap();
    let server = root.join("server");
    let client = root.join("client");
    let sim = sim_opcua::start_secure(listener, &server).await.unwrap();
    let config = serde_json::json!({"endpoint":sim.endpoint(),"pki_dir":client});
    let mut driver = OpcUaDriver::new();
    assert!(driver.connect(config.clone()).await.is_err());
    trust_fixture(&server, &client);
    trust_fixture(&client, &server);
    let mut wrong_identity = config.clone();
    wrong_identity["connect_via_loopback"] = true.into();
    wrong_identity["endpoint"] = sim.endpoint().replace("127.0.0.1", "mill.invalid").into();
    assert!(driver.connect(wrong_identity).await.is_err());
    driver.connect(config.clone()).await.unwrap();
    let pressure = TagAddress::new(format!("ns={};s=Pressure", sim.namespace_index()));
    assert_eq!(driver.read(&pressure).await.unwrap(), TagValue::Real(12.5));
    let mut updates = driver.subscribe(vec![pressure.clone()]).await.unwrap();
    assert_eq!(
        timeout(Duration::from_secs(5), updates.next())
            .await
            .unwrap()
            .unwrap()
            .quality,
        Quality::Good
    );
    sim.stop_and_wait().await.unwrap();
    timeout(Duration::from_secs(5), async {
        while updates.next().await.is_some() {}
    })
    .await
    .unwrap();
    driver.disconnect().await.unwrap();

    // A replacement certificate on the same endpoint needs its own trust decision.
    let replacement = root.join("replacement");
    let listener = TcpListener::bind(endpoint).await.unwrap();
    let renewed = sim_opcua::start_secure(listener, &replacement)
        .await
        .unwrap();
    assert_ne!(
        fs::read(server.join("own/cert.der")).unwrap(),
        fs::read(replacement.join("own/cert.der")).unwrap()
    );
    trust_fixture(&client, &replacement);
    assert!(driver.connect(config.clone()).await.is_err());
    trust_fixture(&replacement, &client);
    driver.connect(config).await.unwrap();
    renewed.set_pressure(8.25).unwrap();
    assert_eq!(driver.read(&pressure).await.unwrap(), TagValue::Real(8.25));
    driver.disconnect().await.unwrap();
    renewed.stop_and_wait().await.unwrap();
    fs::remove_dir_all(root).unwrap();
}
