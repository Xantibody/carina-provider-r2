#[cfg(target_arch = "wasm32")]
use carina_provider_r2::{HostTransport, R2Provider};

#[cfg(target_arch = "wasm32")]
carina_plugin_sdk::export_provider!(R2Provider<HostTransport>, http, egress: ["api.cloudflare.com"]);

// AIDEV-NOTE: the Carina host calls the component's exports, never main; the native binary exists so tests build.
fn main() {}
