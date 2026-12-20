//! Direct Proxmox access. No embedded service or API passthrough.
use reqwest::{header, redirect::Policy, Client, StatusCode, Url};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{sync::Mutex, time::Duration};

const INVALID: &str = "Enter a Proxmox HTTPS address, token ID (user@realm!name), token secret and, if needed, a trusted public CA certificate.";
const STALE: &str = "This Proxmox connection has closed. Connect again.";
const LIMIT: usize = 2 * 1024 * 1024;

// Only the documented virtual console is supported; never accept host serial paths.
fn unsupported_serial_console(config: &serde_json::Map<String, serde_json::Value>) -> bool {
    config.iter().any(|(key, value)| {
        key.starts_with("serial") && (key != "serial0" || value.as_str() != Some("socket"))
    })
}

pub(crate) mod actions;
pub(crate) mod credentials;
pub(crate) mod provisioning;
pub(crate) mod snapshots;
use credentials::Vault;

#[derive(Clone)]
struct Provider {
    endpoint: Url,
    authorization: header::HeaderValue,
    client: Client,
}

#[derive(Default)]
struct Session {
    generation: u64,
    provider: Option<Provider>,
}

#[derive(Default)]
pub struct DirectProxmox {
    session: Mutex<Session>,
    journal: actions::Journal,
    vault: Vault,
}

/// Node capacity comes with /nodes for tokens allowed to audit the node; absent otherwise.
#[derive(Deserialize, Serialize)]
pub struct Node {
    node: String,
    status: String,
    #[serde(default)]
    cpu: Option<f64>,
    #[serde(default)]
    maxcpu: Option<u32>,
    #[serde(default)]
    mem: Option<u64>,
    #[serde(default)]
    maxmem: Option<u64>,
    #[serde(default)]
    disk: Option<u64>,
    #[serde(default)]
    maxdisk: Option<u64>,
    #[serde(default)]
    uptime: Option<u64>,
}
impl Node {
    /// Drops implausible usage figures instead of displaying them.
    fn sanitize(&mut self) {
        if !self
            .cpu
            .is_some_and(|cpu| cpu.is_finite() && (0.0..=1.0).contains(&cpu))
        {
            self.cpu = None;
        }
        if self
            .mem
            .zip(self.maxmem)
            .is_some_and(|(used, total)| used > total)
        {
            (self.mem, self.maxmem) = (None, None);
        }
        if self
            .disk
            .zip(self.maxdisk)
            .is_some_and(|(used, total)| used > total)
        {
            (self.disk, self.maxdisk) = (None, None);
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum MachineKind {
    Qemu,
    Lxc,
}

#[derive(Deserialize, Serialize)]
pub struct Machine {
    vmid: u32,
    node: String,
    #[serde(rename = "type")]
    kind: MachineKind,
    name: Option<String>,
    status: String,
    #[serde(default, deserialize_with = "template_flag")]
    template: bool,
    maxmem: Option<u64>,
    maxcpu: Option<u32>,
}

fn template_flag<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    match value {
        serde_json::Value::Bool(b) => Ok(b),
        serde_json::Value::Number(n) if n.as_u64() == Some(0) => Ok(false),
        serde_json::Value::Number(n) if n.as_u64() == Some(1) => Ok(true),
        _ => Err(serde::de::Error::custom("expected boolean or 0/1")),
    }
}

#[derive(Deserialize)]
struct Version {
    version: String,
}

#[derive(Deserialize)]
struct Envelope<T> {
    data: T,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    connection_id: u64,
    endpoint: String,
    version: String,
    nodes: Vec<Node>,
    machines: Vec<Machine>,
}

impl Provider {
    fn new(endpoint: &str, token_id: &str, secret: &str, ca: &str) -> Result<Self, String> {
        let endpoint = Url::parse(endpoint).map_err(|_| INVALID)?;
        let (account, token) = token_id.split_once('!').ok_or(INVALID)?;
        let valid_id = !account.starts_with('@')
            && !account.ends_with('@')
            && account.matches('@').count() == 1
            && !token.is_empty()
            && !token.contains('!')
            && token_id.len() <= 256
            && token_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"@!._-".contains(&b));
        if endpoint.scheme() != "https"
            || endpoint.host_str().is_none()
            || !endpoint.username().is_empty()
            || endpoint.password().is_some()
            || endpoint.path() != "/"
            || endpoint.query().is_some()
            || endpoint.fragment().is_some()
            || !valid_id
            || secret.is_empty()
            || secret.len() > 256
            || secret.bytes().any(|b| !b.is_ascii_graphic())
        {
            return Err(INVALID.into());
        }
        let mut authorization =
            header::HeaderValue::from_str(&format!("PVEAPIToken={token_id}={secret}"))
                .map_err(|_| INVALID)?;
        authorization.set_sensitive(true);
        let mut builder = Client::builder()
            .https_only(true)
            .no_proxy()
            .redirect(Policy::none())
            .retry(reqwest::retry::never())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15));
        let ca = ca.trim();
        if !ca.is_empty() {
            if ca.len() > 16384
                || !ca.starts_with("-----BEGIN CERTIFICATE-----")
                || !ca.ends_with("-----END CERTIFICATE-----")
                || ca.matches("-----BEGIN ").count() != 1
                || ca.contains("PRIVATE KEY")
            {
                return Err("Enter one trusted public CA certificate in PEM format.".into());
            }
            builder = builder.add_root_certificate(
                reqwest::Certificate::from_pem(ca.as_bytes()).map_err(|_| INVALID)?,
            );
        }
        Ok(Self {
            endpoint,
            authorization,
            client: builder.build().map_err(|_| INVALID)?,
        })
    }

    async fn get<T: DeserializeOwned>(
        &self,
        path: &[&str],
        query: &[(&str, &str)],
    ) -> Result<T, String> {
        let mut url = self.endpoint.clone();
        url.path_segments_mut()
            .map_err(|_| INVALID)?
            .extend(["api2", "json"])
            .extend(path);
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query.iter().copied());
        }
        let response = self
            .client
            .get(url)
            .header(header::AUTHORIZATION, self.authorization.clone())
            .send()
            .await
            .map_err(transport_error)?;
        Self::decode(response).await
    }

    async fn decode<T: DeserializeOwned>(mut response: reqwest::Response) -> Result<T, String> {
        match response.status() {
            StatusCode::UNAUTHORIZED => {
                return Err("Proxmox rejected the token. Check its ID and secret.".into())
            }
            StatusCode::FORBIDDEN => {
                return Err("The Proxmox token lacks permission to read this resource.".into())
            }
            status if status.is_redirection() => {
                return Err(
                    "Proxmox redirected the request. Enter its direct HTTPS address.".into(),
                )
            }
            status if !status.is_success() => {
                return Err(format!(
                    "Proxmox could not complete the request (HTTP {}). Try refreshing later.",
                    status.as_u16()
                ))
            }
            _ => {}
        }
        if response.content_length().is_some_and(|n| n > LIMIT as u64) {
            return Err("Proxmox inventory exceeds the supported response size.".into());
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(transport_error)? {
            if body.len() + chunk.len() > LIMIT {
                return Err("Proxmox inventory exceeds the supported response size.".into());
            }
            body.extend_from_slice(&chunk);
        }
        serde_json::from_slice::<Envelope<T>>(&body)
            .map(|v| v.data)
            .map_err(|_| "Proxmox returned an unsupported response.".into())
    }

    async fn inventory(&self, connection_id: u64) -> Result<Inventory, String> {
        let version: Version = self.get(&["version"], &[]).await?;
        let mut nodes: Vec<Node> = self.get(&["nodes"], &[]).await?;
        let mut machines: Vec<Machine> = self
            .get(&["cluster", "resources"], &[("type", "vm")])
            .await?;
        if nodes.len() > 1024
            || machines.len() > 10000
            || nodes.iter().any(|n| !valid_node(&n.node))
            || machines
                .iter()
                .any(|m| !valid_node(&m.node) || !(100..=999999999).contains(&m.vmid))
        {
            return Err("Proxmox returned an unsupported inventory.".into());
        }
        nodes.iter_mut().for_each(Node::sanitize);
        nodes.sort_by(|a, b| a.node.cmp(&b.node));
        machines.sort_by(|a, b| a.node.cmp(&b.node).then(a.vmid.cmp(&b.vmid)));
        Ok(Inventory {
            connection_id,
            endpoint: self.endpoint.to_string(),
            version: version.version,
            nodes,
            machines,
        })
    }
}

fn valid_node(node: &str) -> bool {
    !node.is_empty()
        && node.len() <= 255
        && node != "."
        && node != ".."
        && node
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

fn transport_error(error: reqwest::Error) -> String {
    if error.is_timeout() { "Proxmox request timed out. Check your network or VPN." }
    else { "Cannot securely reach Proxmox. Check its address, network or VPN, and trusted TLS certificate." }.into()
}

impl DirectProxmox {
    pub fn with_journal(directory: std::path::PathBuf) -> Self {
        Self {
            session: Mutex::default(),
            journal: actions::Journal::new(directory),
            vault: Vault::default(),
        }
    }

    fn begin(&self) -> Result<u64, String> {
        let mut state = self.session.lock().map_err(|_| STALE)?;
        state.generation = state.generation.checked_add(1).ok_or(STALE)?;
        state.provider = None;
        Ok(state.generation)
    }

    fn provider(&self, id: u64) -> Result<Provider, String> {
        let state = self.session.lock().map_err(|_| STALE)?;
        if state.generation != id {
            return Err(STALE.into());
        }
        state.provider.clone().ok_or_else(|| STALE.into())
    }

    async fn connect(
        &self,
        endpoint: &str,
        token_id: &str,
        secret: &str,
        ca: &str,
    ) -> Result<Inventory, String> {
        let id = self.begin()?;
        let provider = Provider::new(endpoint, token_id, secret, ca)?;
        let inventory = provider.inventory(id).await?;
        let mut state = self.session.lock().map_err(|_| STALE)?;
        if state.generation != id {
            return Err(STALE.into());
        }
        state.provider = Some(provider);
        Ok(inventory)
    }

    async fn refresh(&self, id: u64) -> Result<Inventory, String> {
        let inventory = self.provider(id)?.inventory(id).await?;
        self.provider(id)?;
        Ok(inventory)
    }
}

#[tauri::command]
pub async fn connect_proxmox(
    state: tauri::State<'_, DirectProxmox>,
    endpoint: String,
    token_id: String,
    token_secret: String,
    ca_pem: String,
    use_saved_token: Option<bool>,
    remember_token: Option<bool>,
) -> Result<Inventory, String> {
    let secret = zeroize::Zeroizing::new(token_secret);
    state
        .connect_credentials(
            &endpoint,
            &token_id,
            secret,
            &ca_pem,
            use_saved_token.unwrap_or(false),
            remember_token.unwrap_or(false),
        )
        .await
}

#[tauri::command]
pub async fn refresh_proxmox(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
) -> Result<Inventory, String> {
    state.refresh(connection_id).await
}

#[tauri::command]
pub fn disconnect_proxmox(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
) -> Result<(), String> {
    let mut session = state.session.lock().map_err(|_| STALE)?;
    if session.generation == connection_id {
        session.generation = session.generation.checked_add(1).ok_or(STALE)?;
        session.provider = None;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
