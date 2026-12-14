//! A Carina provider that manages Cloudflare R2 buckets.

mod resource;
mod service;

use std::collections::BTreeMap;

use carina_plugin_sdk::core::schema::{
    AssignabilityEdge, ReferenceForms, ValidatedConfigSchema, ValidatedResourceSchema,
};
use carina_plugin_sdk::types::{
    AppliedIdentifier, CreateRequest, DeleteRequest, ProviderError, ProviderInfo, ReadOutcome,
    ReadRequest, ReferenceScope, Resource, ResourceId, State, UpdateRequest, Value,
};
use carina_plugin_sdk::{
    CarinaProvider, CreateAttempt, CreateStep, CreateVerdict, DeleteOutcome, Never, Pending,
    PendingDelete, PlanOp, Poll, PollRequest, PollVerdict, Resume, ResumeStep, ResumeVerdict,
    UpdateOutcome,
};

use resource::bucket;
use service::cloudflare::{self, Cloudflare, Settings};

#[cfg(target_arch = "wasm32")]
pub use service::cloudflare::HostTransport;
pub use service::cloudflare::Transport;

/// The name users write in `provider r2 { ... }` and before each resource type.
const PROVIDER_NAME: &str = "r2";

/// The provider the host loads: it manages R2 buckets through the Cloudflare REST API.
pub struct R2Provider<T: Transport> {
    cloudflare: Cloudflare<T>,
}

impl<T: Transport> R2Provider<T> {
    /// A provider that reaches Cloudflare through `transport`.
    pub fn new(transport: T) -> Self {
        Self {
            cloudflare: Cloudflare::new(transport),
        }
    }
}

impl<T: Transport + Default> Default for R2Provider<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

fn unknown_resource_type(resource_type: &str) -> ProviderError {
    ProviderError::invalid_input(format!("r2 has no resource type {resource_type}"))
        .for_provider(PROVIDER_NAME)
}

fn not_yet(operation: &str) -> ProviderError {
    ProviderError::internal(format!("{operation} is not implemented yet"))
        .for_provider(PROVIDER_NAME)
}

impl<T: Transport> CarinaProvider for R2Provider<T> {
    type CreateToken = Never;
    type UpdateToken = Never;
    type DeleteToken = Never;

    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: PROVIDER_NAME.into(),
            display_name: "Cloudflare R2".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            capabilities: self.capabilities(),
        }
    }

    fn schemas(&self) -> Vec<ValidatedResourceSchema> {
        vec![bucket::schema()]
    }

    fn reference_forms(&self) -> ReferenceForms {
        ReferenceForms::new()
    }

    fn assignability_edges(&self) -> Vec<AssignabilityEdge> {
        Vec::new()
    }

    fn provider_config_attribute_types(&self) -> ValidatedConfigSchema {
        cloudflare::provider_block_schema()
    }

    fn validate_config(&self, attrs: &BTreeMap<String, Value>) -> Result<(), ProviderError> {
        Settings::from_provider_block(attrs)
            .map(drop)
            .map_err(|error| error.for_provider(PROVIDER_NAME))
    }

    fn initialize(
        &mut self,
        attrs: &BTreeMap<String, Value>,
    ) -> Result<ReferenceScope, ProviderError> {
        Settings::from_provider_block(attrs)
            .and_then(|settings| self.cloudflare.configure(settings))
            .map_err(|error| error.for_provider(PROVIDER_NAME))?;
        Ok(ReferenceScope::Unavailable)
    }

    fn read(
        &self,
        id: &ResourceId,
        identifier: &AppliedIdentifier,
        _request: ReadRequest,
    ) -> Result<ReadOutcome, ProviderError> {
        match id.resource_type.as_str() {
            bucket::RESOURCE_TYPE => bucket::read(&self.cloudflare, id, identifier),
            other => Err(unknown_resource_type(other)),
        }
    }

    fn read_data_source(&self, _resource: &Resource) -> Result<State, ProviderError> {
        Err(ProviderError::invalid_input("r2 has no data sources").for_provider(PROVIDER_NAME))
    }

    fn create(
        &self,
        id: &ResourceId,
        request: CreateRequest,
        attempt: CreateAttempt,
    ) -> Result<CreateStep<Never>, CreateVerdict<Never>> {
        match id.resource_type.as_str() {
            bucket::RESOURCE_TYPE => {
                bucket::create(&self.cloudflare, &request, attempt).map_err(|verdict| *verdict)
            }
            other => Err(attempt.not_created(unknown_resource_type(other))),
        }
    }

    fn poll_create(
        &self,
        _id: &ResourceId,
        _request: CreateRequest,
        poll: Poll<Never>,
        _poll_request: PollRequest,
    ) -> Result<CreateStep<Never>, PollVerdict<Never>> {
        match poll {
            Poll::Unissued(_, token) | Poll::Issued(_, token) => match token {},
        }
    }

    fn resume_create(
        &self,
        _id: &ResourceId,
        _request: CreateRequest,
        resume: Resume<Never>,
        _poll_request: PollRequest,
    ) -> Result<ResumeStep<Never>, ResumeVerdict<Never>> {
        match resume {
            Resume::Unissued(_, token) | Resume::Issued(_, token) => match token {},
        }
    }

    fn update(
        &self,
        id: &ResourceId,
        identifier: &AppliedIdentifier,
        request: UpdateRequest,
    ) -> Result<UpdateOutcome<Never>, ProviderError> {
        match id.resource_type.as_str() {
            bucket::RESOURCE_TYPE => bucket::update(&self.cloudflare, id, identifier, &request),
            other => Err(unknown_resource_type(other)),
        }
    }

    fn poll_update(
        &self,
        _id: &ResourceId,
        _identifier: &AppliedIdentifier,
        _request: UpdateRequest,
        pending: Pending<Never>,
        _poll_request: PollRequest,
    ) -> Result<UpdateOutcome<Never>, ProviderError> {
        match pending.token {}
    }

    fn delete(
        &self,
        _id: &ResourceId,
        _identifier: &AppliedIdentifier,
        _request: DeleteRequest,
    ) -> Result<DeleteOutcome<Never>, ProviderError> {
        Err(not_yet("delete"))
    }

    fn poll_delete(
        &self,
        _id: &ResourceId,
        _identifier: &AppliedIdentifier,
        _request: DeleteRequest,
        pending: PendingDelete<Never>,
    ) -> Result<DeleteOutcome<Never>, ProviderError> {
        match pending.token {}
    }

    fn required_permissions(
        &self,
        _id: &ResourceId,
        _op: PlanOp,
    ) -> Result<Vec<String>, ProviderError> {
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests;
