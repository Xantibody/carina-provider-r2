//! `r2.Bucket`: an R2 bucket.

use carina_plugin_sdk::core::provider_text::ProviderDiagnostic;
use carina_plugin_sdk::core::schema::{
    AttributeSchema, AttributeType, PatternMatch, PatternSpec, ResourceSchema, TypeIdentity,
    ValidatedResourceSchema,
};
use carina_plugin_sdk::expect_diagnostic;

/// The resource type, as written after the provider name (`r2.Bucket`).
pub const RESOURCE_TYPE: &str = "Bucket";

pub fn schema() -> ValidatedResourceSchema {
    expect_diagnostic(
        ResourceSchema::new(RESOURCE_TYPE)
            .with_description("An R2 bucket")
            .attribute(
                AttributeSchema::required(
                    "name",
                    AttributeType::refined_string(
                        Some(TypeIdentity::new(Some("r2"), [RESOURCE_TYPE], "Name")),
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
            .validate()
            .map_err(ProviderDiagnostic::new),
    )
}
