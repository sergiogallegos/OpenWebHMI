//! Minimal OPC UA simulator used by OpenWebHMI driver tests.

use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result, anyhow};
use opcua::server::address_space::{AccessLevel, VariableBuilder};
use opcua::server::node_manager::memory::{SimpleNodeManager, simple_node_manager_imports};
use opcua::server::{ANONYMOUS_USER_TOKEN_ID, ServerBuilder, ServerHandle};
use opcua::types::{
    DataTypeId, DataValue, MessageSecurityMode, NodeId, NodeSetNamespaceMapper, ObjectId, Variant,
};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

const NAMESPACE_URI: &str = "urn:openwebhmi:sim-opcua";
// async-opcua's generated diagnostics node manager claims namespace 1 before custom
// managers. The simulator reserves a padding namespace and installs test nodes into
// the namespace owned by its SimpleNodeManager so service routing is unambiguous.
const RESERVED_NAMESPACE_URI: &str = "urn:openwebhmi:sim-opcua:reserved";
const NODESET_RESERVED_NAMESPACE_INDEX: u16 = 1;
const NODESET_NAMESPACE_INDEX: u16 = NODESET_RESERVED_NAMESPACE_INDEX;

/// Running simulator handle.
pub struct SimHandle {
    endpoint: String,
    namespace_index: u16,
    server: ServerHandle,
    task: JoinHandle<()>,
    manager: Arc<SimpleNodeManager>,
}

impl SimHandle {
    /// Publish a virtual milling sample without connecting to a controller.
    pub fn update_orbit(&self, milliseconds: u32) -> Result<()> {
        for (name, _, value) in orbit_nodes(milliseconds) {
            self.manager
                .set_value(
                    self.server.subscriptions(),
                    &NodeId::new(self.namespace_index, name),
                    None,
                    DataValue::new_now(value),
                )
                .map_err(|status| anyhow!("set {name} failed: {status}"))?;
        }
        Ok(())
    }

    /// OPC UA endpoint URL.
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// Namespace index assigned to simulator nodes.
    pub fn namespace_index(&self) -> u16 {
        self.namespace_index
    }

    /// Publish a sample of the North Loop demonstration to subscribers.
    pub fn update_cooling(&self, seconds: f64) -> Result<()> {
        for (name, value) in cooling_plant(seconds) {
            self.manager
                .set_value(
                    self.server.subscriptions(),
                    &NodeId::new(self.namespace_index, name),
                    None,
                    DataValue::new_now(value),
                )
                .map_err(|status| anyhow!("set {name} failed: {status}"))?;
        }
        Ok(())
    }

    /// Write the pressure node and notify subscribers.
    pub fn set_pressure(&self, value: f64) -> Result<()> {
        self.manager
            .set_value(
                self.server.subscriptions(),
                &pressure_node_id(self.namespace_index),
                None,
                DataValue::new_now(value),
            )
            .map_err(|status| anyhow!("set Pressure failed: {status}"))
    }

    /// Wait for the server to release the listener before reusing the endpoint.
    pub async fn stop_and_wait(self) -> Result<()> {
        self.stop();
        self.task.await.context("join OPC UA simulator")
    }

    /// Stop the simulator.
    pub fn stop(&self) {
        self.server.cancel();
    }
}

/// Start on an ephemeral local port.
pub async fn start_ephemeral() -> Result<SimHandle> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .context("bind sim-opcua ephemeral port")?;
    start_with_listener(listener).await
}

/// Start with an already-bound listener.
pub async fn start_with_listener(listener: TcpListener) -> Result<SimHandle> {
    start_server(
        listener,
        Path::new("./target/sim-opcua-pki"),
        opcua::crypto::SecurityPolicy::None,
        MessageSecurityMode::None,
        install_nodes,
    )
    .await
}

/// Start the read-only North Loop fixture on an IPv4 loopback listener.
pub async fn start_cooling(listener: TcpListener) -> Result<SimHandle> {
    if listener.local_addr()?.ip() != std::net::Ipv4Addr::LOCALHOST {
        return Err(anyhow!("cooling demo requires 127.0.0.1"));
    }
    start_server(
        listener,
        Path::new("./target/sim-opcua-pki"),
        opcua::crypto::SecurityPolicy::None,
        MessageSecurityMode::None,
        install_cooling,
    )
    .await
}

/// Serve Orbit's seven read-only signals on IPv4 loopback.
pub async fn start_orbit(listener: TcpListener) -> Result<SimHandle> {
    if listener.local_addr()?.ip() != std::net::Ipv4Addr::LOCALHOST {
        return Err(anyhow!("Orbit requires 127.0.0.1"));
    }
    start_server(
        listener,
        Path::new("./target/sim-opcua-pki"),
        opcua::crypto::SecurityPolicy::None,
        MessageSecurityMode::None,
        |manager, namespace| {
            let mut space = manager.address_space().write();
            for (name, kind, value) in orbit_nodes(0) {
                if !VariableBuilder::new(&NodeId::new(namespace, name), name, name)
                    .value(value)
                    .data_type(kind)
                    .access_level(AccessLevel::CURRENT_READ)
                    .user_access_level(AccessLevel::CURRENT_READ)
                    .organized_by(ObjectId::ObjectsFolder)
                    .insert(&mut *space)
                {
                    return Err(anyhow!("failed to insert orbit node {name}"));
                }
            }
            Ok(())
        },
    )
    .await
}

fn orbit(milliseconds: u32) -> [f64; 7] {
    let phase = milliseconds % 20_000;
    let angle = f64::from(phase.saturating_sub(4000).min(12000)) * std::f64::consts::TAU / 12000.;
    let depth = phase
        .saturating_sub(2000)
        .min(18000u32.saturating_sub(phase))
        .min(2000);
    let block = match phase {
        0..2000 => 10.,
        2000..4000 => 20.,
        4000..16000 => 30.,
        16000..18000 => 40.,
        _ => 50.,
    };
    [
        55. + 25. * angle.cos(),
        40. + 25. * angle.sin(),
        5. - f64::from(depth) * 0.0035,
        f64::from(phase.min(20000 - phase).min(2000) * 3),
        block,
        f64::from(phase),
        f64::from(milliseconds / 20000),
    ]
}

fn orbit_nodes(milliseconds: u32) -> [(&'static str, DataTypeId, Variant); 7] {
    let [x, y, z, speed, block, phase, parts] = orbit(milliseconds);
    [
        ("Xmm", DataTypeId::Double, Variant::Double(x)),
        ("Ymm", DataTypeId::Double, Variant::Double(y)),
        ("Zmm", DataTypeId::Double, Variant::Double(z)),
        ("Rpm", DataTypeId::Int32, Variant::Int32(speed as i32)),
        ("Block", DataTypeId::Int32, Variant::Int32(block as i32)),
        ("PhaseMs", DataTypeId::Int32, Variant::Int32(phase as i32)),
        ("Parts", DataTypeId::Int32, Variant::Int32(parts as i32)),
    ]
}

/// Start a signed and encrypted simulator with a caller-owned PKI directory.
pub async fn start_secure(listener: TcpListener, pki_dir: &Path) -> Result<SimHandle> {
    start_server(
        listener,
        pki_dir,
        opcua::crypto::SecurityPolicy::Basic256Sha256,
        MessageSecurityMode::SignAndEncrypt,
        install_nodes,
    )
    .await
}

async fn start_server(
    listener: TcpListener,
    pki_dir: &Path,
    policy: opcua::crypto::SecurityPolicy,
    mode: MessageSecurityMode,
    install: fn(&SimpleNodeManager, u16) -> Result<()>,
) -> Result<SimHandle> {
    let addr = listener.local_addr()?;
    let endpoint = format!("opc.tcp://127.0.0.1:{}/", addr.port());
    let builder = ServerBuilder::new()
        .application_name("OpenWebHMI sim-opcua")
        .application_uri("urn:openwebhmi:sim-opcua")
        .product_uri("urn:openwebhmi:sim-opcua")
        .create_sample_keypair(true)
        .host("127.0.0.1")
        .pki_dir(pki_dir)
        .discovery_urls(vec![endpoint.clone()])
        .with_node_manager(simple_node_manager_imports(
            vec![Box::new(SimNodeSetImport)],
            "openwebhmi-sim",
        ))
        .add_endpoint(
            "simulation",
            ("/", policy, mode, &[ANONYMOUS_USER_TOKEN_ID] as &[&str]),
        );
    let (server, handle) = builder.build().map_err(|err| anyhow!(err))?;
    let manager = handle
        .node_managers()
        .get_of_type::<SimpleNodeManager>()
        .ok_or_else(|| anyhow!("simple node manager missing"))?;

    let namespace_index = *manager
        .namespaces()
        .iter()
        .find(|(_, uri)| uri.as_str() == RESERVED_NAMESPACE_URI)
        .map(|(index, _)| index)
        .ok_or_else(|| anyhow!("sim-opcua namespace missing"))?;
    install(&manager, namespace_index)?;

    let task = tokio::spawn(async move {
        let _ = server.run_with(listener).await;
    });

    Ok(SimHandle {
        endpoint,
        namespace_index,
        server: handle,
        task,
        manager,
    })
}

fn cooling_plant(seconds: f64) -> [(&'static str, f64); 13] {
    let phase = seconds.rem_euclid(60.0);
    let incident = ((phase - 18.0).min(38.0 - phase) / 6.0).clamp(0.0, 1.0);
    let demand = (phase * std::f64::consts::TAU / 30.0).sin();
    let supply = 18.0 + 6.0 * incident;
    let primary_in = 13.0 + 6.0 * incident;
    let flow = 180.0 + 5.0 * demand;
    let rise = 6.0 + 0.2 * demand;
    // Water at nominal density, with flow converted from cubic metres/hour to kg/s.
    let load = (flow * rise * 4.186 / 3.6).round();
    [
        ("supply", supply),
        ("returnTemp", supply + rise),
        ("primaryIn", primary_in),
        ("primaryOut", primary_in + rise),
        ("flow", flow),
        ("pressure", 255.0 * (flow / 180.0).powi(2)),
        ("level", 68.0 + demand),
        ("valve", 62.0 + 32.0 * incident + 2.0 * demand),
        ("pumpA", (1450.0 * flow / 180.0).round()),
        ("pumpB", 0.0),
        ("load", load),
        ("power", (load / (4.0 - incident) + 1.0).round()),
        ("ambient", 28.0 + 0.3 * demand),
    ]
}

fn install_cooling(manager: &SimpleNodeManager, namespace_index: u16) -> Result<()> {
    let mut address_space = manager.address_space().write();
    for (name, value) in cooling_plant(0.0) {
        let node = NodeId::new(namespace_index, name);
        if !VariableBuilder::new(&node, name, name)
            .value(value)
            .data_type(DataTypeId::Double)
            .access_level(AccessLevel::CURRENT_READ)
            .user_access_level(AccessLevel::CURRENT_READ)
            .organized_by(ObjectId::ObjectsFolder)
            .insert(&mut *address_space)
        {
            return Err(anyhow!("failed to insert cooling node {name}"));
        }
    }
    Ok(())
}

fn install_nodes(manager: &SimpleNodeManager, namespace_index: u16) -> Result<()> {
    let mut address_space = manager.address_space().write();
    let pressure = pressure_node_id(namespace_index);
    let counter = counter_node_id(namespace_index);
    let pressure_inserted = VariableBuilder::new(&pressure, "Pressure", "Pressure")
        .value(12.5_f64)
        .data_type(DataTypeId::Double)
        .access_level(AccessLevel::CURRENT_READ | AccessLevel::CURRENT_WRITE)
        .user_access_level(AccessLevel::CURRENT_READ | AccessLevel::CURRENT_WRITE)
        .organized_by(ObjectId::ObjectsFolder)
        .insert(&mut *address_space);
    let counter_inserted = VariableBuilder::new(&counter, "Counter", "Counter")
        .value(0_i64)
        .data_type(DataTypeId::Int64)
        .access_level(AccessLevel::CURRENT_READ | AccessLevel::CURRENT_WRITE)
        .user_access_level(AccessLevel::CURRENT_READ | AccessLevel::CURRENT_WRITE)
        .organized_by(ObjectId::ObjectsFolder)
        .insert(&mut *address_space);
    if !pressure_inserted || !counter_inserted {
        return Err(anyhow!("sim-opcua failed to insert variable nodes"));
    }
    Ok(())
}

struct SimNodeSetImport;

impl opcua::nodes::NodeSetImport for SimNodeSetImport {
    fn register_namespaces(&self, namespaces: &mut NodeSetNamespaceMapper) {
        namespaces.add_namespace(RESERVED_NAMESPACE_URI, NODESET_RESERVED_NAMESPACE_INDEX);
        namespaces.add_namespace(NAMESPACE_URI, NODESET_NAMESPACE_INDEX);
    }

    fn get_own_namespaces(&self) -> Vec<String> {
        vec![
            RESERVED_NAMESPACE_URI.to_string(),
            NAMESPACE_URI.to_string(),
        ]
    }

    fn load<'a>(
        &'a self,
        _namespaces: &'a NodeSetNamespaceMapper,
    ) -> Box<dyn Iterator<Item = opcua::nodes::ImportedItem> + 'a> {
        Box::new(std::iter::empty())
    }
}

/// Pressure node id in a specific namespace.
pub fn pressure_node_id(namespace_index: u16) -> NodeId {
    NodeId::new(namespace_index, "Pressure")
}

/// Counter node id.
pub fn counter_node_id(namespace_index: u16) -> NodeId {
    NodeId::new(namespace_index, "Counter")
}

/// Default state placeholder retained for light unit tests.
pub fn default_state() -> (f64, i64) {
    (12.5, 0)
}

#[cfg(test)]
mod tests {
    use super::{cooling_plant, orbit};

    #[test]
    fn orbit_interpolates_a_full_circle_before_counting_parts() {
        assert_eq!(orbit(0), [80., 40., 5., 0., 10., 0., 0.]);
        assert_eq!(orbit(3_000)[2], 1.5);
        for tick in 40..160 {
            let [x, y, depth, speed, block, _, parts] = orbit(tick * 100);
            assert!(((x - 55.).hypot(y - 40.) - 25.).abs() < 1e-9);
            assert_eq!([depth, speed, block, parts], [-2., 6000., 30., 0.]);
        }
        assert_eq!(orbit(7_000)[1], 65.);
        assert_eq!(orbit(17_000)[2], 1.5);
        assert_eq!(orbit(20_000), [80., 40., 5., 0., 10., 0., 1.]);
    }

    #[test]
    fn high_supply_temperature_recovers_then_repeats() {
        let normal = cooling_plant(0.0);
        assert_eq!(
            normal.map(|(_, value)| value),
            [
                18.0, 24.0, 13.0, 19.0, 180.0, 255.0, 68.0, 62.0, 1450.0, 0.0, 1256.0, 315.0, 28.0
            ]
        );
        assert_eq!(normal, cooling_plant(60.0));
        assert_eq!(normal[0], cooling_plant(38.0)[0]);
        assert_eq!(cooling_plant(22.0)[0], ("supply", 22.0));
        assert_eq!(cooling_plant(25.0)[0], ("supply", 24.0));
        assert_eq!(cooling_plant(34.0)[0], ("supply", 22.0));
        for tick in 0..240 {
            let seconds = f64::from(tick) / 4.0;
            let values = cooling_plant(seconds);
            assert_eq!(values[0].1 > 22.0, seconds > 22.0 && seconds < 34.0);
            assert!(values[1].1 > values[0].1);
            assert!(values[0].1 > values[2].1);
            assert!(values[7].1 <= 100.0);
            assert!(values[8].1 > 0.0 && values[9].1 == 0.0);
            let load = values[4].1 * (values[1].1 - values[0].1) * 4.186 / 3.6;
            assert!((values[10].1 - load).abs() < 1.0);
        }
    }
}
