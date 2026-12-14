//! `r2.Bucket`: an R2 bucket.

use std::collections::BTreeMap;

use carina_plugin_sdk::core::provider_text::ProviderDiagnostic;
use carina_plugin_sdk::core::resource::{ConcreteValue, Value as SchemaValue};
use carina_plugin_sdk::core::schema::{
    AttributeSchema, AttributeType, PatternMatch, PatternSpec, ResourceSchema, TypeIdentity,
    ValidatedResourceSchema,
};
use carina_plugin_sdk::types::{
    AppliedIdentifier, AppliedPersistedState, AppliedState, CreateRequest, Observation,
    ProviderError, ReadOutcome, ResourceId, UpdateOutcome as Updated, UpdateRequest, Value,
};
use carina_plugin_sdk::{
    CreateAttempt, CreateStep, CreateVerdict, DeleteOutcome, Never, Sent, UpdateOutcome,
    expect_diagnostic,
};
use http::StatusCode;

use crate::PROVIDER_NAME;
use crate::service::cloudflare::{Bucket, Cloudflare, DEFAULT_JURISDICTION, NewBucket, Transport};

/// The resource type, as written after the provider name (`r2.Bucket`).
pub const RESOURCE_TYPE: &str = "Bucket";

const NAME: &str = "name";
const JURISDICTION: &str = "jurisdiction";
const LOCATION_HINT: &str = "location_hint";
const STORAGE_CLASS: &str = "storage_class";
const LOCATION: &str = "location";
const CREATION_DATE: &str = "creation_date";

/// Cloudflare's error code for deleting a bucket that still holds objects.
const BUCKET_NOT_EMPTY: u32 = 10008;

/// Cloudflare's jurisdictions, each paired with its DSL spelling.
const JURISDICTIONS: [(&str, &str); 5] = [
    ("default", "default"),
    ("eu", "eu"),
    ("us", "us"),
    ("fedramp", "fedramp"),
    ("fedramp-high", "fedramp_high"),
];
const LOCATION_HINTS: [&str; 6] = ["apac", "eeur", "enam", "weur", "wnam", "oc"];
const STORAGE_CLASSES: [&str; 2] = ["Standard", "InfrequentAccess"];

fn enum_type(name: &str, values: &[&str], dsl_aliases: &[(&str, &str)]) -> AttributeType {
    AttributeType::enum_(
        TypeIdentity::new(Some(PROVIDER_NAME), [RESOURCE_TYPE], name),
        Some(values.iter().map(|value| (*value).to_owned()).collect()),
        dsl_aliases
            .iter()
            .map(|(api, dsl)| ((*api).to_owned(), (*dsl).to_owned()))
            .collect(),
        None,
        None,
    )
}

fn default_string(value: &str) -> SchemaValue {
    SchemaValue::Concrete(ConcreteValue::String(value.into()))
}

pub fn schema() -> ValidatedResourceSchema {
    let jurisdictions: Vec<&str> = JURISDICTIONS.iter().map(|(api, _)| *api).collect();
    expect_diagnostic(
        ResourceSchema::new(RESOURCE_TYPE)
            .with_description("An R2 bucket")
            .attribute(
                AttributeSchema::required(
                    NAME,
                    AttributeType::refined_string(
                        Some(TypeIdentity::new(
                            Some(PROVIDER_NAME),
                            [RESOURCE_TYPE],
                            "Name",
                        )),
                        Some(PatternSpec::new(
                            r"^[a-z0-9][a-z0-9-]{1,61}[a-z0-9]$",
                            PatternMatch::Full,
                        )),
                        None,
                        None,
                    ),
                )
                .create_only()
                .identity()
                .with_description(
                    "Bucket name: 3 to 63 lowercase letters, digits and hyphens, \
                     starting and ending with a letter or digit",
                )
                .build(),
            )
            .attribute(
                AttributeSchema::optional(
                    JURISDICTION,
                    enum_type("Jurisdiction", &jurisdictions, &JURISDICTIONS),
                )
                .create_only()
                .identity()
                .with_default(default_string(DEFAULT_JURISDICTION))
                .with_description(
                    "Where the bucket's data is guaranteed to stay. A bucket's name is unique \
                     within its jurisdiction",
                )
                .build(),
            )
            .attribute(
                AttributeSchema::optional(
                    LOCATION_HINT,
                    enum_type("LocationHint", &LOCATION_HINTS, &[]),
                )
                .create_only()
                .write_only()
                .with_description(
                    "The region Cloudflare should place the bucket in. A hint only: \
                     `location` reports where it went",
                )
                .build(),
            )
            .attribute(
                AttributeSchema::optional(
                    STORAGE_CLASS,
                    enum_type("StorageClass", &STORAGE_CLASSES, &[]),
                )
                .with_default(default_string("Standard"))
                .with_description("The storage class of objects uploaded without one")
                .build(),
            )
            .attribute(
                AttributeSchema::provider_populated(LOCATION, AttributeType::string())
                    .with_description("The region Cloudflare placed the bucket in")
                    .build(),
            )
            .attribute(
                AttributeSchema::provider_populated(CREATION_DATE, AttributeType::string())
                    .with_description("When the bucket was created")
                    .build(),
            )
            .validate()
            .map_err(ProviderDiagnostic::new),
    )
}

/// The bucket the configuration asks for.
struct Desired {
    jurisdiction: String,
    bucket: NewBucket,
}

impl Desired {
    fn from_attributes(attributes: &BTreeMap<String, Value>) -> Result<Self, ProviderError> {
        let name =
            string(attributes, NAME)?.ok_or_else(|| invalid(format!("{NAME} is required")))?;
        Ok(Self {
            jurisdiction: string(attributes, JURISDICTION)?
                .unwrap_or_else(|| DEFAULT_JURISDICTION.to_owned()),
            bucket: NewBucket {
                name,
                location_hint: string(attributes, LOCATION_HINT)?,
                storage_class: string(attributes, STORAGE_CLASS)?,
            },
        })
    }

    /// How state names the bucket: its jurisdiction and name, which together are unique in an account.
    fn identifier(&self) -> Result<AppliedIdentifier, ProviderError> {
        AppliedIdentifier::new(format!("{}/{}", self.jurisdiction, self.bucket.name))
            .map_err(|_| invalid(format!("{NAME} must not be empty")))
    }
}

/// The jurisdiction and name an identifier holds.
fn located(identifier: &AppliedIdentifier) -> Result<(&str, &str), ProviderError> {
    identifier
        .as_str()
        .split_once('/')
        .filter(|(jurisdiction, name)| !jurisdiction.is_empty() && !name.is_empty())
        .ok_or_else(|| {
            invalid(format!(
                "a bucket's identifier is \"<jurisdiction>/<name>\", not {:?}",
                identifier.as_str()
            ))
        })
}

fn string(
    attributes: &BTreeMap<String, Value>,
    key: &str,
) -> Result<Option<String>, ProviderError> {
    match attributes.get(key) {
        None => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(invalid(format!("{key} must be a string"))),
    }
}

fn invalid(message: String) -> ProviderError {
    ProviderError::invalid_input(message).for_provider(PROVIDER_NAME)
}

/// The state Carina keeps for `bucket`.
fn attributes(jurisdiction: &str, bucket: &Bucket) -> BTreeMap<String, Value> {
    BTreeMap::from([
        (NAME.to_owned(), Value::String(bucket.name.clone())),
        (
            JURISDICTION.to_owned(),
            Value::String(jurisdiction.to_owned()),
        ),
        (
            STORAGE_CLASS.to_owned(),
            Value::String(bucket.storage_class.clone()),
        ),
        (
            LOCATION.to_owned(),
            Value::String(bucket.location.to_lowercase()),
        ),
        (
            CREATION_DATE.to_owned(),
            Value::String(bucket.creation_date.clone()),
        ),
    ])
}

/// Read the bucket `identifier` names.
pub fn read<T: Transport>(
    cloudflare: &Cloudflare<T>,
    id: &ResourceId,
    identifier: &AppliedIdentifier,
) -> Result<ReadOutcome, ProviderError> {
    let (jurisdiction, name) = located(identifier)?;
    match cloudflare.bucket(jurisdiction, name) {
        Ok(bucket) => Ok(ReadOutcome::Found {
            state: AppliedState {
                id: id.clone(),
                identifier: identifier.clone(),
                attributes: attributes(jurisdiction, &bucket),
            },
        }),
        Err(failure) if failure.status == Some(StatusCode::NOT_FOUND) => {
            Ok(ReadOutcome::NotFound { id: id.clone() })
        }
        Err(failure) => Err(failure.error.for_provider(PROVIDER_NAME)),
    }
}

/// Create the bucket `request` describes. The verdict is boxed because the SDK's is large.
pub fn create<T: Transport>(
    cloudflare: &Cloudflare<T>,
    request: &CreateRequest,
    attempt: CreateAttempt,
) -> Result<CreateStep<Never>, Box<CreateVerdict<Never>>> {
    let desired = match Desired::from_attributes(&request.resource.attributes) {
        Ok(desired) => desired,
        Err(error) => return Err(Box::new(attempt.not_created(error))),
    };
    let identifier = match desired.identifier() {
        Ok(identifier) => identifier,
        Err(error) => return Err(Box::new(attempt.not_created(error))),
    };
    match cloudflare.create_bucket(&desired.jurisdiction, &desired.bucket) {
        Ok(bucket) => Ok(attempt
            .issued(identifier, Sent::AllRequestAttributes)
            .succeeded(attributes(&desired.jurisdiction, &bucket))),
        Err(failure) if !failure.maybe_applied => Err(Box::new(
            attempt.not_created(failure.error.for_provider(PROVIDER_NAME)),
        )),
        Err(failure) => {
            // AIDEV-NOTE: Carina forgets a bucket reported as not created, so an uncertain create reports its identifier, with only the identifying attributes as sent.
            let issued = attempt.issued(identifier, Sent::only([NAME, JURISDICTION]));
            let observation = match read(cloudflare, &request.resource.id, issued.identifier()) {
                Ok(outcome) => Observation::Read(outcome),
                Err(error) => Observation::ReadFailed(error),
            };
            Err(Box::new(issued.identifier_reported(
                observation,
                failure.error.for_provider(PROVIDER_NAME),
            )))
        }
    }
}

/// Apply `request`'s patch to the bucket `identifier` names. Only the storage class changes in place.
pub fn update<T: Transport>(
    cloudflare: &Cloudflare<T>,
    id: &ResourceId,
    identifier: &AppliedIdentifier,
    request: &UpdateRequest,
) -> Result<UpdateOutcome<Never>, ProviderError> {
    let mut storage_class = None;
    for op in &request.patch.ops {
        match (op.key(), op.sent_value()) {
            (STORAGE_CLASS, Some(Value::String(value))) => storage_class = Some(value.as_str()),
            (key, _) => {
                return Err(invalid(format!(
                    "only {STORAGE_CLASS} can change on an existing bucket, not {key}; \
                     Carina replaces the bucket for the others"
                )));
            }
        }
    }
    if let Some(storage_class) = storage_class {
        let (jurisdiction, name) = located(identifier)?;
        cloudflare
            .set_storage_class(jurisdiction, name, storage_class)
            .map_err(|failure| failure.error.for_provider(PROVIDER_NAME))?;
    }
    Ok(UpdateOutcome::Done(Updated::Success {
        state: AppliedPersistedState {
            id: id.clone(),
            identifier: identifier.clone(),
            attributes: request.state_after_patch().attributes,
        },
    }))
}

/// Delete the bucket `identifier` names.
pub fn delete<T: Transport>(
    cloudflare: &Cloudflare<T>,
    identifier: &AppliedIdentifier,
) -> Result<DeleteOutcome<Never>, ProviderError> {
    let (jurisdiction, name) = located(identifier)?;
    match cloudflare.delete_bucket(jurisdiction, name) {
        Ok(()) => Ok(DeleteOutcome::Deleted),
        Err(failure) if failure.status == Some(StatusCode::NOT_FOUND) => Ok(DeleteOutcome::Deleted),
        Err(failure) if failure.codes.contains(&BUCKET_NOT_EMPTY) => {
            Err(ProviderError::api_error(format!(
                "{name} is not empty, and R2 deletes only empty buckets: delete the objects in \
                 {name} first. This provider does not delete objects, with force_delete or without"
            ))
            .for_provider(PROVIDER_NAME))
        }
        Err(failure) => Err(failure.error.for_provider(PROVIDER_NAME)),
    }
}

#[cfg(test)]
mod tests;
