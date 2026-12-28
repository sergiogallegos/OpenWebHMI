#![cfg(feature = "sim-tests")]

use std::collections::HashSet;
use std::net::SocketAddr;
use std::time::Duration;

use futures_util::StreamExt;
use openwebhmi_driver_api::{Driver, TagAddress};
use openwebhmi_driver_mqtt::MqttDriver;
use openwebhmi_protocol::{Quality, TagValue};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio::time::timeout;

const READY_TOPIC: &str = "test/ready";

async fn wait_for_subscriptions(driver: &MqttDriver) {
    // The broker processes this echo after all SUBSCRIBEs on the same connection.
    let topic = TagAddress::new(READY_TOPIC);
    let mut stream = driver.subscribe(vec![topic.clone()]).await.unwrap();
    let marker = TagValue::String("ready".into());
    driver.write(&topic, marker.clone()).await.unwrap();
    let echo = timeout(Duration::from_secs(3), stream.next())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(echo.value, marker);
}

#[tokio::test]
async fn sim_publishes_generic_and_sparkplug_updates() {
    let sim = sim_mqtt::start_ephemeral().await.unwrap();
    let mut driver = MqttDriver::new();
    driver
        .connect(serde_json::json!({
            "host": sim.host(),
            "port": sim.port(),
            "client_id": "openwebhmi-mqtt-test",
            "topics": [
                { "address": READY_TOPIC },
                {
                    "address": "factory/line1/temperature",
                    "payload_type": "raw_float_be"
                },
                {
                    "address": "factory/line1/count",
                    "payload_type": "raw_int_be"
                },
                {
                    "address": "factory/line1/json",
                    "payload_type": { "json_path": "$.outer.inner" }
                },
                {
                    "address": "spB/v1.0/group/DDATA/edge/device/Pressure",
                    "payload_type": "sparkplug_metric"
                }
            ]
        }))
        .await
        .unwrap();
    let mut stream = driver
        .subscribe(vec![
            TagAddress::new("factory/line1/temperature"),
            TagAddress::new("factory/line1/count"),
            TagAddress::new("factory/line1/json"),
            TagAddress::new("spB/v1.0/group/DDATA/edge/device/Pressure"),
        ])
        .await
        .unwrap();

    wait_for_subscriptions(&driver).await;
    sim.publish_once().await.unwrap();
    let first = timeout(Duration::from_secs(3), stream.next())
        .await
        .unwrap()
        .unwrap();
    let second = timeout(Duration::from_secs(3), stream.next())
        .await
        .unwrap()
        .unwrap();
    let third = timeout(Duration::from_secs(3), stream.next())
        .await
        .unwrap()
        .unwrap();
    let fourth = timeout(Duration::from_secs(3), stream.next())
        .await
        .unwrap()
        .unwrap();
    let mut values = vec![
        (first.address.raw.clone(), first.value.clone()),
        (second.address.raw.clone(), second.value.clone()),
        (third.address.raw.clone(), third.value.clone()),
        (fourth.address.raw.clone(), fourth.value.clone()),
    ];
    values.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        values,
        vec![
            ("factory/line1/count".to_string(), TagValue::Int(42)),
            ("factory/line1/json".to_string(), TagValue::Int(77)),
            (
                "factory/line1/temperature".to_string(),
                TagValue::Real(12.5)
            ),
            (
                "spB/v1.0/group/DDATA/edge/device/Pressure".to_string(),
                TagValue::Real(42.25)
            ),
        ]
    );
}

#[tokio::test]
async fn sim_accepts_websocket_transport() {
    let sim = sim_mqtt::start_ephemeral().await.unwrap();
    let mut driver = MqttDriver::new();
    driver
        .connect(serde_json::json!({
            "host": sim.ws_url(),
            "port": sim.ws_addr().port(),
            "client_id": "openwebhmi-mqtt-ws-test",
            "transport": "websocket",
            "topics": [
                { "address": READY_TOPIC },
                {
                    "address": "factory/line1/temperature",
                    "payload_type": "raw_float_be"
                }
            ]
        }))
        .await
        .unwrap();
    let mut stream = driver
        .subscribe(vec![TagAddress::new("factory/line1/temperature")])
        .await
        .unwrap();

    wait_for_subscriptions(&driver).await;
    sim.publish_once().await.unwrap();
    let update = timeout(Duration::from_secs(3), stream.next())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(update.value, TagValue::Real(12.5));
}

async fn relay(listener: &TcpListener, broker: SocketAddr) -> JoinHandle<()> {
    let (mut downstream, _) = listener.accept().await.unwrap();
    let mut upstream = TcpStream::connect(broker).await.unwrap();
    tokio::spawn(async move {
        let _ = tokio::io::copy_bidirectional(&mut downstream, &mut upstream).await;
    })
}

#[tokio::test]
async fn cell1_recovers_all_signals_after_tcp_loss() {
    timeout(Duration::from_secs(12), async {
        let sim = sim_mqtt::start_ephemeral().await.unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let project: serde_json::Value = toml::from_str(include_str!(
            "../../../examples/projects/cell1-mqtt/project.toml"
        ))
        .unwrap();
        let mut config = project["drivers"][0]["config"].clone();
        config["port"] = listener.local_addr().unwrap().port().into();
        let addresses = project["tags"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tag| TagAddress::new(tag["address"].as_str().unwrap()))
            .collect::<Vec<_>>();
        assert_eq!(addresses.len(), 53);
        let mut driver = MqttDriver::new();
        let (connected, connection) =
            tokio::join!(driver.connect(config), relay(&listener, sim.addr()));
        connected.unwrap();
        let mut updates = driver.subscribe(addresses.clone()).await.unwrap();
        for address in &addresses {
            assert!(
                driver.read(address).await.is_err(),
                "fabricated {}",
                address.raw
            );
        }
        sim.publish_assembly(60).await.unwrap();
        let mut connection = Some(connection);
        for quality in [Quality::Good, Quality::Bad, Quality::Good] {
            let mut seen = HashSet::new();
            while seen.len() < addresses.len() {
                let update = updates.next().await.unwrap();
                // QoS 1 can queue a duplicate snapshot before the relay closes.
                if quality == Quality::Bad && seen.is_empty() && update.quality == Quality::Good {
                    continue;
                }
                assert_eq!(update.quality, quality, "{}", update.address.raw);
                assert!(seen.insert(update.address.raw));
            }
            let heartbeat = TagAddress::new("cell/heartbeat");
            if quality == Quality::Bad {
                for address in &addresses {
                    assert_eq!(
                        driver.read(address).await.unwrap_err().into_quality(),
                        Quality::Bad
                    );
                }
                // Only advance the retry timer. Paused time can outrun real socket I/O.
                tokio::time::pause();
                tokio::time::advance(Duration::from_secs(1)).await;
                tokio::time::resume();
                sim.publish_assembly(720).await.unwrap();
                connection = Some(relay(&listener, sim.addr()).await);
            } else if driver.read(&heartbeat).await.unwrap() == TagValue::Int(60) {
                let link = connection.take().unwrap();
                link.abort();
                let _ = link.await;
            }
        }
        assert_eq!(
            driver
                .read(&TagAddress::new("cell/faultCode"))
                .await
                .unwrap(),
            TagValue::Int(101)
        );
        driver.disconnect().await.unwrap();
        let connection = connection.unwrap();
        connection.abort();
        let _ = connection.await;
    })
    .await
    .unwrap();
}
