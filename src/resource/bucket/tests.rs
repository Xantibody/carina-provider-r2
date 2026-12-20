use std::collections::BTreeMap;

use carina_core::test_utils::provider_text::BindProviderText;
use carina_plugin_sdk::protocol::types::{
    CreateStep as WireCreateStep, CreateVerdict as WireCreateVerdict,
};
use carina_plugin_sdk::types::{
    AppliedIdentifier, CreateRequest, DeleteRequest, Directives, Observation, PatchOp,
    PersistedState, ReadOutcome, ReadRequest, Resource, ResourceId, UpdatePatch, UpdateRequest,
    Value,
};
use carina_plugin_sdk::{CarinaProvider, DeleteOutcome, Sent, UpdateOutcome, dispatch_create};
use serde_json::json;

use crate::R2Provider;
use crate::service::cloudflare::TransportError;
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

fn identifier(value: &str) -> AppliedIdentifier {
    AppliedIdentifier::new(value).unwrap()
}

#[test]
fn reads_a_bucket_by_its_jurisdiction_and_name() {
    let fake = FakeTransport::default();
    fake.respond(200, &success(&photos("WEUR")));

    let outcome = provider(&fake)
        .read(&id(), &identifier("eu/photos"), ReadRequest)
        .unwrap();

    let ReadOutcome::Found { state } = outcome else {
        panic!("expected the bucket, got {outcome:?}");
    };
    assert_eq!(state.identifier.as_str(), "eu/photos");
    assert_eq!(
        state.attributes,
        strings(&[
            ("name", "photos"),
            ("jurisdiction", "eu"),
            ("storage_class", "Standard"),
            ("location", "weur"),
            ("creation_date", "2026-12-14T00:00:00.000Z"),
        ])
    );
    let request = &fake.requests()[0];
    assert_eq!(request.method, "GET");
    assert_eq!(request.uri, format!("{BUCKETS}/photos"));
    assert_eq!(request.header("cf-r2-jurisdiction"), Some("eu"));
}

#[test]
fn reads_a_bucket_cloudflare_does_not_have_as_not_found() {
    let fake = FakeTransport::default();
    fake.respond(404, &failure(10006, "The specified bucket does not exist."));

    let outcome = provider(&fake)
        .read(&id(), &identifier("default/photos"), ReadRequest)
        .unwrap();

    assert!(
        matches!(outcome, ReadOutcome::NotFound { .. }),
        "{outcome:?}"
    );
}

#[test]
fn keeps_a_bucket_that_may_have_been_created_and_reads_it_back() {
    for first_reply in [
        Err(TransportError::MaybeSent),
        Ok((500, failure(10001, "Internal error"))),
        Ok((503, failure(10001, "Service unavailable"))),
    ] {
        let fake = FakeTransport::default();
        match &first_reply {
            Err(error) => fake.fail(*error),
            Ok((status, body)) => fake.respond(*status, body),
        }
        fake.respond(200, &success(&photos("APAC")));

        let verdict = dispatch_create(
            &provider(&fake),
            &id(),
            create_request(&[("name", "photos"), ("storage_class", "Standard")]),
        )
        .unwrap_err();

        let WireCreateVerdict::IdentifierReported(reported) = *verdict else {
            panic!("{first_reply:?} must keep the identifier, got {verdict:?}");
        };
        assert_eq!(reported.identifier.as_str(), "default/photos");
        assert_eq!(reported.sent, Sent::only(["name", "jurisdiction"]));
        let Observation::Read(ReadOutcome::Found { state }) = reported.observation else {
            panic!(
                "expected the bucket read back, got {:?}",
                reported.observation
            );
        };
        assert_eq!(state.attributes["location"], Value::String("apac".into()));
        let requests = fake.requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[1].method, "GET");
    }
}

fn update_request(storage_class: &str) -> UpdateRequest {
    UpdateRequest {
        from: PersistedState {
            id: id(),
            identifier: Some("eu/photos".into()),
            attributes: strings(&[
                ("name", "photos"),
                ("jurisdiction", "eu"),
                ("storage_class", "Standard"),
                ("location", "weur"),
                ("creation_date", "2026-12-14T00:00:00.000Z"),
            ])
            .into_iter()
            .map(|(key, value)| (key, value.into()))
            .collect(),
            exists: true,
        },
        patch: UpdatePatch {
            ops: vec![PatchOp::Replace {
                key: "storage_class".into(),
                value: Value::String(storage_class.into()),
            }],
        },
    }
}

#[test]
fn changes_the_storage_class_in_place() {
    let fake = FakeTransport::default();
    fake.respond(200, &success(&photos("WEUR")));

    let outcome = provider(&fake)
        .update(
            &id(),
            &identifier("eu/photos"),
            update_request("InfrequentAccess"),
        )
        .unwrap();

    let UpdateOutcome::Done(carina_plugin_sdk::types::UpdateOutcome::Success { state }) = outcome
    else {
        panic!("expected the bucket updated, got {outcome:?}");
    };
    assert_eq!(
        state.attributes["storage_class"],
        Value::String("InfrequentAccess".into()).into()
    );
    let requests = fake.requests();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(request.method, "PATCH");
    assert_eq!(request.uri, format!("{BUCKETS}/photos"));
    assert_eq!(request.header("cf-r2-jurisdiction"), Some("eu"));
    assert_eq!(
        request.header("cf-r2-storage-class"),
        Some("InfrequentAccess")
    );
    assert_eq!(request.body, b"");
}

fn delete_request() -> DeleteRequest {
    DeleteRequest {
        directives: Directives::default(),
    }
}

#[test]
fn deletes_a_bucket() {
    let fake = FakeTransport::default();
    fake.respond(200, &success(&json!({})));

    let outcome = provider(&fake)
        .delete(&id(), &identifier("eu/photos"), delete_request())
        .unwrap();

    assert!(matches!(outcome, DeleteOutcome::Deleted), "{outcome:?}");
    let request = &fake.requests()[0];
    assert_eq!(request.method, "DELETE");
    assert_eq!(request.uri, format!("{BUCKETS}/photos"));
    assert_eq!(request.header("cf-r2-jurisdiction"), Some("eu"));
}

#[test]
fn deletes_a_bucket_that_is_already_gone() {
    let fake = FakeTransport::default();
    fake.respond(404, &failure(10006, "The specified bucket does not exist."));

    let outcome = provider(&fake)
        .delete(&id(), &identifier("default/photos"), delete_request())
        .unwrap();

    assert!(matches!(outcome, DeleteOutcome::Deleted), "{outcome:?}");
}

#[test]
fn tells_to_empty_a_bucket_cloudflare_will_not_delete() {
    let fake = FakeTransport::default();
    fake.respond(
        409,
        &failure(10008, "The bucket you tried to delete is not empty."),
    );

    let error = provider(&fake)
        .delete(&id(), &identifier("default/photos"), delete_request())
        .unwrap_err();

    let message = error.into_host_for_test().to_wire().message;
    assert!(message.contains("not empty"), "{message}");
    assert!(
        message.contains("delete the objects in photos"),
        "{message}"
    );
}

#[test]
fn refuses_to_change_anything_but_the_storage_class_in_place() {
    let fake = FakeTransport::default();
    let mut request = update_request("Standard");
    request.patch.ops = vec![PatchOp::Replace {
        key: "location_hint".into(),
        value: Value::String("apac".into()),
    }];

    let error = provider(&fake)
        .update(&id(), &identifier("eu/photos"), request)
        .unwrap_err();

    let message = error.into_host_for_test().to_wire().message;
    assert!(
        message.contains("only storage_class can change"),
        "{message}"
    );
    assert!(fake.requests().is_empty());
}
