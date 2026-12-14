use std::collections::BTreeMap;

use carina_core::test_utils::provider_text::BindProviderText;
use carina_plugin_sdk::protocol::types::{
    CreateStep as WireCreateStep, CreateVerdict as WireCreateVerdict,
};
use carina_plugin_sdk::types::{CreateRequest, Directives, Resource, ResourceId, Value};
use carina_plugin_sdk::{CarinaProvider, dispatch_create};
use serde_json::json;

use crate::R2Provider;
use crate::service::cloudflare::fake::FakeTransport;

const ACCOUNT_ID: &str = "0123456789abcdef0123456789abcdef";
const BUCKETS: &str =
    "https://api.cloudflare.com/client/v4/accounts/0123456789abcdef0123456789abcdef/r2/buckets";

fn strings(entries: &[(&str, &str)]) -> BTreeMap<String, Value> {
    entries
        .iter()
        .map(|(key, value)| ((*key).to_owned(), Value::String((*value).to_owned())))
        .collect()
}

fn provider(fake: &FakeTransport) -> R2Provider<FakeTransport> {
    let mut provider = R2Provider::new(fake.clone());
    provider
        .initialize(&strings(&[
            ("account_id", ACCOUNT_ID),
            ("api_token", "token"),
        ]))
        .unwrap();
    provider
}

fn id() -> ResourceId {
    ResourceId {
        provider: "r2".into(),
        resource_type: "Bucket".into(),
        identity: "photos".into(),
    }
}

fn create_request(attributes: &[(&str, &str)]) -> CreateRequest {
    CreateRequest {
        resource: Resource {
            id: id(),
            attributes: strings(attributes),
            directives: Directives::default(),
        },
    }
}

/// Cloudflare's response envelope around a successful `result`.
fn success(result: &serde_json::Value) -> serde_json::Value {
    json!({"success": true, "errors": [], "messages": [], "result": result})
}

fn photos(location: &str) -> serde_json::Value {
    json!({
        "name": "photos",
        "creation_date": "2026-12-14T00:00:00.000Z",
        "location": location,
        "storage_class": "Standard",
        "jurisdiction": "default",
    })
}

#[test]
fn creates_a_bucket_and_records_where_cloudflare_put_it() {
    let fake = FakeTransport::default();
    fake.respond(200, &success(&photos("APAC")));

    let step = dispatch_create(
        &provider(&fake),
        &id(),
        create_request(&[
            ("name", "photos"),
            ("jurisdiction", "default"),
            ("location_hint", "apac"),
            ("storage_class", "Standard"),
        ]),
    )
    .unwrap();

    let WireCreateStep::Success {
        identifier,
        attributes,
    } = step
    else {
        panic!("expected a created bucket, got {step:?}");
    };
    assert_eq!(identifier.as_str(), "default/photos");
    assert_eq!(
        attributes,
        strings(&[
            ("name", "photos"),
            ("jurisdiction", "default"),
            ("storage_class", "Standard"),
            ("location", "apac"),
            ("creation_date", "2026-12-14T00:00:00.000Z"),
        ])
    );
    let requests = fake.requests();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(request.token, "token");
    assert_eq!(request.method, "POST");
    assert_eq!(request.uri, BUCKETS);
    assert_eq!(request.header("cf-r2-jurisdiction"), None);
    assert_eq!(
        request.json(),
        json!({"name": "photos", "locationHint": "apac", "storageClass": "Standard"})
    );
}

/// Cloudflare's response envelope around a refusal.
fn failure(code: u32, message: &str) -> serde_json::Value {
    json!({"success": false, "errors": [{"code": code, "message": message}], "messages": [], "result": null})
}

#[test]
fn names_a_jurisdiction_other_than_the_default_in_a_header() {
    let fake = FakeTransport::default();
    fake.respond(200, &success(&photos("WEUR")));

    let step = dispatch_create(
        &provider(&fake),
        &id(),
        create_request(&[("name", "photos"), ("jurisdiction", "eu")]),
    )
    .unwrap();

    let WireCreateStep::Success { identifier, .. } = step else {
        panic!("expected a created bucket, got {step:?}");
    };
    assert_eq!(identifier.as_str(), "eu/photos");
    let request = &fake.requests()[0];
    assert_eq!(request.header("cf-r2-jurisdiction"), Some("eu"));
    assert_eq!(request.json(), json!({"name": "photos"}));
}

#[test]
fn reports_a_bucket_cloudflare_refused_as_not_created() {
    let fake = FakeTransport::default();
    fake.respond(
        409,
        &failure(
            10004,
            "The bucket you tried to create already exists, and you own it.",
        ),
    );

    let verdict = dispatch_create(
        &provider(&fake),
        &id(),
        create_request(&[("name", "photos")]),
    )
    .unwrap_err();

    let WireCreateVerdict::NotCreated(error) = *verdict else {
        panic!("expected not created, got {verdict:?}");
    };
    let message = error.into_host_for_test().to_wire().message;
    assert!(message.contains("already exists"), "{message}");
    assert!(message.contains("10004"), "{message}");
}
