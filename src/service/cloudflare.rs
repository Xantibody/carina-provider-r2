//! The Cloudflare REST API, as far as R2 needs it.

use std::collections::BTreeMap;

use carina_plugin_sdk::core::schema::{AttributeType, ValidatedConfigSchema};
#[cfg(target_arch = "wasm32")]
use carina_plugin_sdk::protected_material::{GithubTokenMaterial, RegisteredGithubToken};
use carina_plugin_sdk::types::{ProviderError, Value};

#[cfg(test)]
pub mod fake;

/// The provider block attribute holding the Cloudflare account ID.
pub const ACCOUNT_ID: &str = "account_id";
/// The provider block attribute holding the Cloudflare API token.
pub const API_TOKEN: &str = "api_token";

/// The provider block attributes, as Carina checks their types.
pub fn provider_block_schema() -> ValidatedConfigSchema {
    ValidatedConfigSchema::validate(BTreeMap::from([
        (ACCOUNT_ID.to_owned(), AttributeType::string()),
        (API_TOKEN.to_owned(), AttributeType::string()),
    ]))
    .expect("two string attributes form a valid provider block schema")
}

/// What the provider block gives the Cloudflare client. It has no `Debug`, so the token is never printed.
pub struct Settings {
    pub account_id: String,
    pub api_token: String,
}

impl Settings {
    /// Read the settings from the provider block.
    ///
    /// # Errors
    ///
    /// An invalid-input error naming the attribute that is missing or malformed.
    pub fn from_provider_block(attrs: &BTreeMap<String, Value>) -> Result<Self, ProviderError> {
        let account_id = required(
            attrs,
            ACCOUNT_ID,
            "'<the 32 hex characters of the account ID>'",
        )?;
        if account_id.len() != 32
            || !account_id
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(ProviderError::invalid_input(format!(
                "{ACCOUNT_ID} must be a Cloudflare account ID: 32 lowercase hex characters"
            )));
        }
        let api_token = required(attrs, API_TOKEN, "env('CLOUDFLARE_API_TOKEN')")?;
        Ok(Self {
            account_id,
            api_token,
        })
    }
}

fn required(
    attrs: &BTreeMap<String, Value>,
    key: &str,
    example: &str,
) -> Result<String, ProviderError> {
    match attrs.get(key) {
        Some(Value::String(value)) if !value.is_empty() => Ok(value.clone()),
        _ => Err(ProviderError::invalid_input(format!(
            "set {key} in the provider block, for example `{key} = {example}`"
        ))),
    }
}

/// The way out of the component: the host registers the API token and sends requests authorized with it.
pub trait Transport {
    /// The API token once the host knows it, which masks it in every diagnostic from then on.
    type Token;

    /// Register the API token with the host.
    ///
    /// # Errors
    ///
    /// The host's reason for refusing it.
    fn register(&self, api_token: String) -> Result<Self::Token, String>;
}

/// The account every request is made for, and the token that authorizes it.
#[expect(dead_code, reason = "the bucket requests read them")]
struct Account<Token> {
    id: String,
    token: Token,
}

/// The Cloudflare REST API client.
pub struct Cloudflare<T: Transport> {
    transport: T,
    account: Option<Account<T::Token>>,
}

impl<T: Transport> Cloudflare<T> {
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            account: None,
        }
    }

    /// Make every later request for the account in `settings`, with its API token.
    ///
    /// # Errors
    ///
    /// The host refused to register the token.
    pub fn configure(&mut self, settings: Settings) -> Result<(), ProviderError> {
        let token = self
            .transport
            .register(settings.api_token)
            .map_err(|reason| {
                ProviderError::internal(format!(
                    "the Carina host refused to register {API_TOKEN}: {reason}"
                ))
            })?;
        self.account = Some(Account {
            id: settings.account_id,
            token,
        });
        Ok(())
    }
}

/// The Carina host's `wasi:http`.
#[cfg(target_arch = "wasm32")]
#[derive(Debug, Default)]
pub struct HostTransport;

#[cfg(target_arch = "wasm32")]
impl Transport for HostTransport {
    type Token = RegisteredGithubToken;

    fn register(&self, api_token: String) -> Result<Self::Token, String> {
        // AIDEV-NOTE: the SDK's only bearer material is named for GitHub; it sends any string as `Authorization: Bearer`.
        carina_plugin_sdk::ProviderDiagnostics::guest()
            .register_github_token(GithubTokenMaterial::new(api_token))
            .map_err(|error| error.to_string())
    }
}
