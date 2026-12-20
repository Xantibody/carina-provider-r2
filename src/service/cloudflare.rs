//! The Cloudflare REST API, as far as R2 needs it.

use std::collections::BTreeMap;

use carina_plugin_sdk::core::schema::{AttributeType, SecretRequirement, ValidatedConfigSchema};
#[cfg(target_arch = "wasm32")]
use carina_plugin_sdk::protected_material::{RegisteredSecret, SecretMaterial};
use carina_plugin_sdk::types::{ProviderError, Value};
use http::{Method, Request, Response, StatusCode};
use serde::de::{DeserializeOwned, IgnoredAny};
use serde::{Deserialize, Serialize};

#[cfg(test)]
pub mod fake;

/// The provider block attribute holding the Cloudflare account ID.
pub const ACCOUNT_ID: &str = "account_id";
/// The provider block attribute holding the Cloudflare API token.
pub const API_TOKEN: &str = "api_token";

/// Where every request goes; the component's egress allows this host and no other.
const API_BASE: &str = "https://api.cloudflare.com/client/v4";
/// The jurisdiction Cloudflare assumes when a request names none.
pub const DEFAULT_JURISDICTION: &str = "default";

/// The provider block attributes, as Carina checks their types. The token is a secret Carina
/// masks in its output and keeps out of saved plans.
pub fn provider_block_schema() -> ValidatedConfigSchema {
    ValidatedConfigSchema::builder()
        .attribute(ACCOUNT_ID, AttributeType::string())
        .secret_attribute(
            API_TOKEN,
            AttributeType::string(),
            SecretRequirement::Required,
        )
        .build()
        .expect("a string and a secret string form a valid provider block schema")
}

/// What the provider block gives the Cloudflare client. It has no `Debug`, so the token is never printed.
pub struct Settings {
    pub account_id: String,
    pub api_token: String,
}

const ACCOUNT_ID_EXAMPLE: &str = "'<the 32 hex characters of the account ID>'";
const API_TOKEN_EXAMPLE: &str = "env('CLOUDFLARE_API_TOKEN')";

impl Settings {
    /// Check the provider block attributes that already have a value.
    ///
    /// # Errors
    ///
    /// An invalid-input error naming the attribute that is malformed.
    pub fn check_provider_block(attrs: &BTreeMap<String, Value>) -> Result<(), ProviderError> {
        // AIDEV-NOTE: Carina drops an attribute it has not evaluated yet, such as `env(...)`, before validate, so only initialize can tell one is missing.
        account_id(attrs)?;
        api_token(attrs)?;
        Ok(())
    }

    /// Read the settings from the provider block.
    ///
    /// # Errors
    ///
    /// An invalid-input error naming the attribute that is missing or malformed.
    pub fn from_provider_block(attrs: &BTreeMap<String, Value>) -> Result<Self, ProviderError> {
        Ok(Self {
            account_id: account_id(attrs)?.ok_or_else(|| unset(ACCOUNT_ID, ACCOUNT_ID_EXAMPLE))?,
            api_token: api_token(attrs)?.ok_or_else(|| unset(API_TOKEN, API_TOKEN_EXAMPLE))?,
        })
    }
}

/// The account ID, when the provider block has one.
fn account_id(attrs: &BTreeMap<String, Value>) -> Result<Option<String>, ProviderError> {
    let Some(account_id) = string(attrs, ACCOUNT_ID, ACCOUNT_ID_EXAMPLE)? else {
        return Ok(None);
    };
    if account_id.len() != 32
        || !account_id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(ProviderError::invalid_input(format!(
            "{ACCOUNT_ID} must be a Cloudflare account ID: 32 lowercase hex characters"
        )));
    }
    Ok(Some(account_id))
}

/// The API token, when the provider block has one.
fn api_token(attrs: &BTreeMap<String, Value>) -> Result<Option<String>, ProviderError> {
    string(attrs, API_TOKEN, API_TOKEN_EXAMPLE)
}

/// The value of `key`, when the provider block has one. Anything but a non-empty string is refused.
fn string(
    attrs: &BTreeMap<String, Value>,
    key: &str,
    example: &str,
) -> Result<Option<String>, ProviderError> {
    match attrs.get(key) {
        None => Ok(None),
        Some(Value::String(value)) if !value.is_empty() => Ok(Some(value.clone())),
        Some(_) => Err(unset(key, example)),
    }
}

fn unset(key: &str, example: &str) -> ProviderError {
    ProviderError::invalid_input(format!(
        "set {key} in the provider block, for example `{key} = {example}`"
    ))
}

/// How a request failed before Cloudflare's response came back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportError {
    /// The request never left the component.
    NotSent,
    /// The request may have reached Cloudflare; whether it took effect is unknown.
    MaybeSent,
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

    /// Authorize `request` with `token` and send it, returning Cloudflare's response whatever its status.
    ///
    /// # Errors
    ///
    /// No response came back.
    fn send(
        &self,
        token: &Self::Token,
        request: Request<Vec<u8>>,
    ) -> Result<Response<Vec<u8>>, TransportError>;
}

/// An R2 bucket as Cloudflare reports it.
#[derive(Debug, Deserialize)]
pub struct Bucket {
    pub name: String,
    pub location: String,
    pub storage_class: String,
    pub creation_date: String,
}

/// The bucket a create request asks for. Cloudflare picks what is left out.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewBucket {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location_hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub storage_class: Option<String>,
}

/// The `{success, errors, result}` wrapper around every Cloudflare response body.
#[derive(Deserialize)]
struct Envelope {
    #[serde(default)]
    success: bool,
    #[serde(default)]
    errors: Vec<Message>,
    /// Read as the call's own type only after `success`, since a refusal's result is null.
    #[serde(default)]
    result: serde_json::Value,
}

#[derive(Deserialize)]
struct Message {
    code: u32,
    message: String,
}

/// The account every request is made for, and the token that authorizes it.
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

    /// Create a bucket in `jurisdiction`.
    ///
    /// # Errors
    ///
    /// Cloudflare refused the request, or no usable answer came back.
    pub fn create_bucket(&self, jurisdiction: &str, bucket: &NewBucket) -> Result<Bucket, Failure> {
        let body = serde_json::to_vec(bucket).map_err(|error| {
            Failure::unanswered(ProviderError::internal(format!(
                "cannot encode the bucket to create: {error}"
            )))
        })?;
        self.call(Method::POST, "/r2/buckets", jurisdiction, &[], body)
    }

    /// The bucket `name` in `jurisdiction`.
    ///
    /// # Errors
    ///
    /// Cloudflare refused the request, or no usable answer came back.
    pub fn bucket(&self, jurisdiction: &str, name: &str) -> Result<Bucket, Failure> {
        self.call(
            Method::GET,
            &format!("/r2/buckets/{name}"),
            jurisdiction,
            &[],
            Vec::new(),
        )
    }

    /// Set the storage class of objects later uploaded to bucket `name` without one.
    ///
    /// # Errors
    ///
    /// Cloudflare refused the request, or no usable answer came back.
    pub fn set_storage_class(
        &self,
        jurisdiction: &str,
        name: &str,
        storage_class: &str,
    ) -> Result<Bucket, Failure> {
        self.call(
            Method::PATCH,
            &format!("/r2/buckets/{name}"),
            jurisdiction,
            &[("cf-r2-storage-class", storage_class)],
            Vec::new(),
        )
    }

    /// Delete bucket `name`. Cloudflare deletes only an empty bucket.
    ///
    /// # Errors
    ///
    /// Cloudflare refused the request, or no usable answer came back.
    pub fn delete_bucket(&self, jurisdiction: &str, name: &str) -> Result<(), Failure> {
        self.call::<IgnoredAny>(
            Method::DELETE,
            &format!("/r2/buckets/{name}"),
            jurisdiction,
            &[],
            Vec::new(),
        )
        .map(drop)
    }

    fn call<R: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        jurisdiction: &str,
        headers: &[(&str, &str)],
        body: Vec<u8>,
    ) -> Result<R, Failure> {
        let account = self.account.as_ref().ok_or_else(|| {
            Failure::unanswered(ProviderError::internal(
                "the provider made a request before initialize",
            ))
        })?;
        let mut request = Request::builder()
            .method(method)
            .uri(format!("{API_BASE}/accounts/{}{path}", account.id))
            .header(
                "user-agent",
                concat!("carina-provider-r2/", env!("CARGO_PKG_VERSION")),
            );
        if jurisdiction != DEFAULT_JURISDICTION {
            request = request.header("cf-r2-jurisdiction", jurisdiction);
        }
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        if !body.is_empty() {
            request = request.header("content-type", "application/json");
        }
        let request = request.body(body).map_err(|error| {
            Failure::unanswered(ProviderError::internal(format!(
                "cannot build the Cloudflare request: {error}"
            )))
        })?;
        let response = self
            .transport
            .send(&account.token, request)
            .map_err(|error| Failure {
                error: ProviderError::api_error(match error {
                    TransportError::NotSent => "the request to Cloudflare was not sent",
                    TransportError::MaybeSent => {
                        "the request to Cloudflare was sent but no answer came back"
                    }
                }),
                status: None,
                codes: Vec::new(),
                maybe_applied: error == TransportError::MaybeSent,
            })?;
        let status = response.status();
        let envelope: Envelope = serde_json::from_slice(response.body()).map_err(|error| {
            Failure::answered(
                status,
                ProviderError::api_error(format!(
                    "Cloudflare answered HTTP {status} with a body that is not its JSON envelope: {error}"
                )),
            )
        })?;
        if !(envelope.success && status.is_success()) {
            return Err(Failure {
                codes: envelope.errors.iter().map(|error| error.code).collect(),
                ..Failure::answered(
                    status,
                    ProviderError::api_error(format!(
                        "Cloudflare answered HTTP {status}: {}",
                        envelope
                            .errors
                            .iter()
                            .map(|error| format!("{} (code {})", error.message, error.code))
                            .collect::<Vec<_>>()
                            .join("; ")
                    )),
                )
            });
        }
        serde_json::from_value(envelope.result).map_err(|error| {
            Failure::answered(
                status,
                ProviderError::api_error(format!(
                    "Cloudflare answered HTTP {status} with a result this provider cannot read: {error}"
                )),
            )
        })
    }
}

/// Why a call returned no value.
pub struct Failure {
    pub error: ProviderError,
    /// The status Cloudflare answered with, when an answer came back.
    pub status: Option<StatusCode>,
    /// Cloudflare's error codes, when it refused the request.
    pub codes: Vec<u32>,
    /// Whether Cloudflare may have acted on the request. Only a request never sent, or one
    /// Cloudflare refused with a 4xx, certainly changed nothing.
    pub maybe_applied: bool,
}

impl Failure {
    /// The request never left the component.
    fn unanswered(error: ProviderError) -> Self {
        Self {
            error,
            status: None,
            codes: Vec::new(),
            maybe_applied: false,
        }
    }

    fn answered(status: StatusCode, error: ProviderError) -> Self {
        Self {
            error,
            status: Some(status),
            codes: Vec::new(),
            maybe_applied: !status.is_client_error(),
        }
    }
}

/// The Carina host's `wasi:http`.
#[cfg(target_arch = "wasm32")]
#[derive(Debug, Default)]
pub struct HostTransport;

#[cfg(target_arch = "wasm32")]
impl Transport for HostTransport {
    type Token = RegisteredSecret;

    fn register(&self, api_token: String) -> Result<Self::Token, String> {
        carina_plugin_sdk::ProviderDiagnostics::guest()
            .register_secret(SecretMaterial::new(api_token))
            .map_err(|error| error.to_string())
    }

    fn send(
        &self,
        token: &Self::Token,
        request: Request<Vec<u8>>,
    ) -> Result<Response<Vec<u8>>, TransportError> {
        use carina_plugin_sdk::wasi_http::{SendPhase, send_request};

        let request = token
            .authorize_bearer(request)
            .map_err(|_| TransportError::NotSent)?;
        send_request(request).map_err(|error| match error.phase() {
            SendPhase::NotSent => TransportError::NotSent,
            SendPhase::MaybeSent => TransportError::MaybeSent,
        })
    }
}
