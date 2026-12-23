//! OPC UA driver connection configuration.

use serde::{Deserialize, Serialize};

/// OPC UA authentication mode.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "lowercase")]
pub enum AuthMode {
    /// Anonymous session.
    #[default]
    Anonymous,
    /// Username/password session.
    Username {
        /// Username.
        username: String,
        /// Password.
        password: String,
    },
}

/// OPC UA security policies supported by this client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Policy {
    /// Signed and encrypted channel using Basic256Sha256.
    Basic256Sha256,
    /// Anonymous laboratory endpoints only.
    None,
}

/// Message protection required of the server endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SecurityMode {
    /// Require both integrity and confidentiality.
    SignAndEncrypt,
    /// Anonymous laboratory endpoints only.
    None,
}

/// OPC UA client configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct OpcUaConfig {
    /// Endpoint URL, for example `opc.tcp://127.0.0.1:4855/`.
    pub endpoint: String,
    /// Route discovery and session traffic to IPv4 loopback while verifying the configured hostname.
    pub connect_via_loopback: bool,
    /// Endpoint policy. Set both policy and mode to None for an anonymous simulator.
    pub security_policy: Policy,
    /// Endpoint mode. Defaults to SignAndEncrypt.
    pub message_security_mode: SecurityMode,
    /// Automatically trust unseen server certificates (off by default).
    pub trust_server_certs: bool,
    /// Check hostname, application URI and validity dates (on by default).
    pub verify_server_certs: bool,
    /// Authentication mode.
    pub auth: AuthMode,
    /// Sampling and publishing interval in milliseconds.
    pub sampling_interval_ms: u64,
    /// Browse depth limit.
    pub browse_depth: usize,
    /// Browse breadth limit per node.
    pub browse_breadth: usize,
    /// PKI directory for generated client certificates.
    pub pki_dir: String,
}

impl Default for OpcUaConfig {
    fn default() -> Self {
        Self {
            endpoint: "opc.tcp://127.0.0.1:4855/".to_string(),
            connect_via_loopback: false,
            security_policy: Policy::Basic256Sha256,
            message_security_mode: SecurityMode::SignAndEncrypt,
            trust_server_certs: false,
            verify_server_certs: true,
            auth: AuthMode::Anonymous,
            sampling_interval_ms: 250,
            browse_depth: 4,
            browse_breadth: 100,
            pki_dir: "./pki-opcua-client".to_string(),
        }
    }
}

impl OpcUaConfig {
    /// Parse config from JSON.
    pub fn from_value(value: serde_json::Value) -> Result<Self, serde_json::Error> {
        serde_json::from_value(value)
    }
}
