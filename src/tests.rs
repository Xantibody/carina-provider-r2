use super::*;

use carina_core::test_utils::provider_text::BindProviderText;
use carina_plugin_sdk::core::schema::{ConfigSecrecy, SecretRequirement};
use carina_plugin_sdk::types::ProviderErrorKind;

use crate::service::cloudflare::fake::FakeTransport;

const ACCOUNT_ID: &str = "0123456789abcdef0123456789abcdef";
const API_TOKEN: &str = "cloudflare-api-token";

fn provider_block(entries: &[(&str, &str)]) -> BTreeMap<String, Value> {
    entries
        .iter()
        .map(|(key, value)| ((*key).to_owned(), Value::String((*value).to_owned())))
        .collect()
}

fn valid_provider_block() -> BTreeMap<String, Value> {
    provider_block(&[("account_id", ACCOUNT_ID), ("api_token", API_TOKEN)])
}

fn provider() -> R2Provider<FakeTransport> {
    R2Provider::new(FakeTransport::default())
}

#[test]
fn describes_itself_as_the_r2_provider_with_a_bucket_resource() {
    let provider = provider();

    assert_eq!(provider.info().name, "r2");
    let types: Vec<String> = provider
        .schemas()
        .iter()
        .map(|schema| schema.as_schema().resource_type().to_owned())
        .collect();
    assert_eq!(types, ["Bucket"]);
}

#[test]
fn declares_account_id_and_api_token_as_provider_block_attributes() {
    let schema = provider().provider_config_attribute_types();

    let attributes: Vec<&str> = schema.parts().keys().map(String::as_str).collect();
    assert_eq!(attributes, ["account_id", "api_token"]);
}

#[test]
fn declares_the_api_token_secret_and_the_account_id_public() {
    let schema = provider().provider_config_attribute_types();

    let secrecy = |name: &str| schema.parts()[name].secrecy();
    assert_eq!(secrecy("account_id"), ConfigSecrecy::Public);
    assert_eq!(
        secrecy("api_token"),
        ConfigSecrecy::Secret(SecretRequirement::Required)
    );
}

#[test]
fn accepts_a_provider_block_with_an_account_id_and_an_api_token() {
    assert!(provider().validate_config(&valid_provider_block()).is_ok());
}

#[test]
fn accepts_a_provider_block_whose_values_carina_has_not_evaluated_yet() {
    for block in [
        provider_block(&[]),
        provider_block(&[("account_id", ACCOUNT_ID)]),
    ] {
        assert!(provider().validate_config(&block).is_ok(), "{block:?}");
    }
}

fn assert_names_the_attribute(
    error: ProviderError,
    block: &BTreeMap<String, Value>,
    attribute: &str,
) {
    let error = error.into_host_for_test();
    assert_eq!(error.kind(), ProviderErrorKind::InvalidInput, "{block:?}");
    let message = error.to_wire().message;
    assert!(message.contains(attribute), "{message}");
}

#[test]
fn rejects_a_malformed_provider_block_naming_the_attribute_to_fix() {
    for (block, attribute) in [
        (
            provider_block(&[("account_id", "not-an-account"), ("api_token", API_TOKEN)]),
            "account_id",
        ),
        (
            provider_block(&[("account_id", ACCOUNT_ID), ("api_token", "")]),
            "api_token",
        ),
    ] {
        let error = provider().validate_config(&block).unwrap_err();

        assert_names_the_attribute(error, &block, attribute);
    }
}

#[test]
fn refuses_to_initialize_without_an_attribute_naming_it() {
    for (block, attribute) in [
        (provider_block(&[("api_token", API_TOKEN)]), "account_id"),
        (provider_block(&[("account_id", ACCOUNT_ID)]), "api_token"),
    ] {
        let error = provider().initialize(&block).unwrap_err();

        assert_names_the_attribute(error, &block, attribute);
    }
}

#[test]
fn registers_the_api_token_with_the_host_on_initialize() {
    let fake = FakeTransport::default();
    let mut provider = R2Provider::new(fake.clone());

    provider.initialize(&valid_provider_block()).unwrap();

    assert_eq!(fake.registered_tokens(), [API_TOKEN]);
}
