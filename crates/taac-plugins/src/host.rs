//! Extism WebAssembly plugin loader and typed RPC wrapper.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use extism::{Manifest, Wasm};
use indexmap::IndexMap;
use serde::Serialize;
use serde::de::DeserializeOwned;
use taac_plugin_api::{
    Capability, FN_PLUGIN_INFO, PLUGIN_API_VERSION, PlaceSearchRequest, PlaceSearchResponse,
    PlanRouteRequest, PlanRouteResponse, PluginInfo, VerifyRouteRequest, VerifyRouteResponse,
};

use crate::cache::{
    DEFAULT_TTL_SECS, RequestBudget, ResponseCache, cache_key, code_hash, default_cache_dir,
    now_unix_secs,
};

const TAAC_REPO_URL: &str = "https://github.com/trip-as-a-code/taac";

/// Where a plugin's code comes from.
#[derive(Debug, Clone)]
pub enum PluginWasm {
    /// A `.wasm` file on disk.
    File(PathBuf),
    /// A plugin built into this `taac` (see [`crate::bundled`]).
    Bundled(&'static str, &'static [u8]),
}

impl PluginWasm {
    fn label(&self) -> String {
        match self {
            Self::File(path) => path.display().to_string(),
            Self::Bundled(name, _) => format!("bundled plugin `{name}`"),
        }
    }

    fn bytes(&self) -> Result<Vec<u8>> {
        match self {
            Self::File(path) => {
                fs::read(path).with_context(|| format!("reading plugin {}", path.display()))
            }
            Self::Bundled(_, bytes) => Ok(bytes.to_vec()),
        }
    }
}

/// Options for loading an Extism plugin.
#[derive(Debug, Clone)]
pub struct PluginLoadOptions {
    pub wasm: PluginWasm,
    /// Hostnames permitted in the Extism sandbox. Empty means the host of
    /// `baseUrl` when it's set, otherwise the plugin's `default_hosts` (never `*`).
    pub allowed_hosts: Vec<String>,
    /// Key-value configuration passed into the plugin manifest.
    pub config: IndexMap<String, String>,
    /// Directory for cached responses and 24h rate-limit state.
    pub cache_dir: Option<PathBuf>,
    pub use_cache: bool,
    pub max_requests: usize,
    pub min_delay_ms: u64,
    pub timeout_secs: u64,
}

impl PluginLoadOptions {
    pub fn new(wasm: PluginWasm) -> Self {
        Self {
            wasm,
            allowed_hosts: Vec::new(),
            config: IndexMap::new(),
            cache_dir: None,
            use_cache: true,
            max_requests: 50,
            min_delay_ms: 250,
            timeout_secs: 30,
        }
    }

    pub fn from_wasm(wasm_path: PathBuf) -> Self {
        Self::new(PluginWasm::File(wasm_path))
    }
}

/// A loaded and sandboxed Extism plugin, called by capability.
pub struct Plugin {
    info: PluginInfo,
    runtime: extism::Plugin,
    primary_host: String,
    /// The plugin's name and code hash, which cached answers are keyed by.
    cache_scope: String,
    cache: ResponseCache,
    budget: RequestBudget,
    cache_hits: usize,
}

impl Plugin {
    /// Read a plugin's `taac_plugin_info` with zero network access, without
    /// setting it up to run.
    pub fn probe(wasm: &PluginWasm) -> Result<PluginInfo> {
        let manifest =
            Manifest::new([Wasm::data(wasm.bytes()?)]).with_timeout(Duration::from_secs(5));
        let mut probe = extism::Plugin::new(&manifest, [], false)
            .with_context(|| format!("instantiating {}", wasm.label()))?;
        let raw_info: String = probe
            .call(FN_PLUGIN_INFO, "")
            .with_context(|| format!("calling {FN_PLUGIN_INFO} on {}", wasm.label()))?;
        let info: PluginInfo = serde_json::from_str(&raw_info)
            .with_context(|| format!("parsing {FN_PLUGIN_INFO} response"))?;
        if info.api_version != PLUGIN_API_VERSION {
            bail!(
                "plugin `{}` uses unsupported API version `{}` (expected `{PLUGIN_API_VERSION}`)",
                info.name,
                info.api_version
            );
        }
        Ok(info)
    }

    /// Load a plugin, verify its `taac_plugin_info` metadata with zero network
    /// access first, and then initialize the sandboxed runtime.
    pub fn load(opts: &PluginLoadOptions) -> Result<Self> {
        let info = Self::probe(&opts.wasm)?;

        // Never permit wildcards, and follow `baseUrl` rather than block it.
        let allowed_hosts = if !opts.allowed_hosts.is_empty() {
            opts.allowed_hosts.clone()
        } else if let Some(host) = extract_base_url_host(&opts.config) {
            vec![host]
        } else {
            info.default_hosts.clone()
        };
        for host in &allowed_hosts {
            if host.trim() == "*" {
                bail!("wildcard `*` is not permitted in plugin `allowedHosts`");
            }
        }
        let primary_host = extract_base_url_host(&opts.config)
            .or_else(|| allowed_hosts.first().cloned())
            .unwrap_or_else(|| "unknown".to_owned());

        let mut runtime_config = opts.config.clone();
        let user_agent = build_user_agent(opts.config.get("contact").map(String::as_str));
        runtime_config
            .entry("user_agent".to_owned())
            .or_insert(user_agent);
        runtime_config
            .entry("taac_version".to_owned())
            .or_insert_with(|| env!("CARGO_PKG_VERSION").to_owned());
        runtime_config
            .entry("now_unix".to_owned())
            .or_insert_with(|| now_unix_secs().to_string());

        let wasm = opts.wasm.bytes()?;
        let cache_scope = format!("{}@{}", info.name, code_hash(&wasm));
        let mut manifest = Manifest::new([Wasm::data(wasm)])
            .with_timeout(Duration::from_secs(opts.timeout_secs.max(1)))
            .with_config(runtime_config.into_iter());
        for host in &allowed_hosts {
            manifest = manifest.with_allowed_host(host);
        }

        let plugin = extism::Plugin::new(&manifest, [], false)
            .with_context(|| format!("initializing sandbox for plugin `{}`", info.name))?;

        let cache_dir = opts.cache_dir.clone().unwrap_or_else(default_cache_dir);
        let cache = ResponseCache::new(cache_dir.clone(), DEFAULT_TTL_SECS, opts.use_cache);
        let budget = RequestBudget::new(&cache_dir, opts.max_requests, opts.min_delay_ms);

        Ok(Self {
            info,
            runtime: plugin,
            primary_host,
            cache_scope,
            cache,
            budget,
            cache_hits: 0,
        })
    }

    pub fn info(&self) -> &PluginInfo {
        &self.info
    }

    pub fn supports(&self, capability: Capability) -> bool {
        self.info.capabilities.contains(&capability)
    }

    pub fn live_requests(&self) -> usize {
        self.budget.live_requests()
    }

    pub fn cache_hits(&self) -> usize {
        self.cache_hits
    }

    /// Call `capability` with `req`, from the cache when it has a fresh
    /// answer, otherwise live within the request budget.
    pub fn call<Req: Serialize, Resp: Serialize + DeserializeOwned>(
        &mut self,
        capability: Capability,
        req: &Req,
    ) -> Result<Resp> {
        if !self.supports(capability) {
            bail!(
                "plugin `{}` doesn't offer `{}`",
                self.info.name,
                capability.as_str()
            );
        }
        let payload = serde_json::to_string(req)?;
        let key = cache_key(&self.cache_scope, capability.as_str(), &payload);
        if let Some(cached) = self.cache.get::<Resp>(&key) {
            self.cache_hits += 1;
            return Ok(cached);
        }

        let limit = self.info.fair_use.iter().find(|f| {
            f.hosts
                .iter()
                .any(|h| h.eq_ignore_ascii_case(&self.primary_host))
        });
        if let Some(warning) = self.budget.acquire(&self.primary_host, limit)? {
            eprintln!("{warning}");
        }

        let export = capability.export();
        let raw: String = self
            .runtime
            .call(export, &payload)
            .with_context(|| format!("calling {export} on plugin `{}`", self.info.name))?;
        let resp: Resp =
            serde_json::from_str(&raw).with_context(|| format!("parsing {export} response"))?;
        self.cache.put(&key, &resp);
        Ok(resp)
    }

    pub fn plan_route(&mut self, req: &PlanRouteRequest) -> Result<PlanRouteResponse> {
        self.call(Capability::RoutePlan, req)
    }

    pub fn verify_route(&mut self, req: &VerifyRouteRequest) -> Result<VerifyRouteResponse> {
        self.call(Capability::RouteVerify, req)
    }

    pub fn search_places(&mut self, req: &PlaceSearchRequest) -> Result<PlaceSearchResponse> {
        self.call(Capability::PlaceSearch, req)
    }
}

/// The `User-Agent` plugins send: app name, version, and an optional contact.
pub fn build_user_agent(contact: Option<&str>) -> String {
    let version = env!("CARGO_PKG_VERSION");
    match contact.map(str::trim).filter(|c| !c.is_empty()) {
        Some(extra) => format!("taac/{version} (+{TAAC_REPO_URL}; {extra})"),
        None => format!("taac/{version} (+{TAAC_REPO_URL})"),
    }
}

fn extract_base_url_host(config: &IndexMap<String, String>) -> Option<String> {
    let url = config
        .get("baseUrl")
        .or_else(|| config.get("base_url"))?
        .trim();
    let without_scheme = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let host_port = without_scheme.split('/').next()?;
    let host = host_port.split(':').next()?;
    (!host.is_empty()).then(|| host.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_user_agent() {
        let ua = build_user_agent(None);
        assert!(ua.starts_with("taac/"));
        assert!(ua.contains(TAAC_REPO_URL));

        let with_contact = build_user_agent(Some("alice@example.org"));
        assert!(with_contact.contains("alice@example.org"));
    }

    #[test]
    fn extracts_host_from_base_url() {
        let mut cfg = IndexMap::new();
        cfg.insert("baseUrl".into(), "http://127.0.0.1:8080/api".into());
        assert_eq!(extract_base_url_host(&cfg).as_deref(), Some("127.0.0.1"));
    }
}
