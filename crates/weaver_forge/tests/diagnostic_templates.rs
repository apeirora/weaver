// SPDX-License-Identifier: Apache-2.0

//! Regression tests for the built-in GitHub diagnostic template.

use include_dir::{include_dir, Dir};
use serde_json::{json, Value};
use weaver_forge::config::Params;
use weaver_forge::{OutputProcessor, OutputTarget};

static TEMPLATES: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../../defaults/diagnostic_templates");

fn render(diagnostics: Value) -> String {
    let processor = OutputProcessor::new(
        "gh_workflow_command",
        "errors",
        Some(&TEMPLATES),
        None,
        OutputTarget::Stdout,
        Params::default(),
    )
    .expect("built-in GitHub diagnostic template should load");
    processor
        .generate_to_string(&diagnostics)
        .expect("GitHub diagnostics should render")
}

fn diagnostic(message: &str, severity: Option<&str>) -> Value {
    let mut result = json!({
        "error": {},
        "diagnostic": {
            "message": message,
            "ansi_message": "ANSI output must not be rendered",
        },
    });
    if let Some(severity) = severity {
        result["diagnostic"]["severity"] = json!(severity);
    }
    result
}

#[test]
fn warning_only_report_emits_annotations() {
    let mut warning = diagnostic("File format is not yet stable", Some("Warning"));
    warning["error"] = json!({
        "FailToResolveDefinition": {
            "UnstableFileFormat": {
                "file_format": "definition/2",
                "provenance": "model/rpc/events.yaml",
            },
        },
    });
    let output = render(json!([warning]));
    assert!(output.contains("::group::Diagnostic report"));
    assert!(output.contains("::warning file=model/rpc/events.yaml::File format is not yet stable"));
    assert!(!output.contains("::error"));
    assert!(!output.contains("Policy violation report"));
    assert!(!output.contains("ANSI output"));
}

#[test]
fn severity_selects_error_warning_or_notice() {
    let output = render(json!([
        diagnostic("An error", Some("Error")),
        diagnostic("A warning", Some("Warning")),
        diagnostic("Advice", Some("Advice")),
        diagnostic("Missing severity", None),
    ]));
    for expected in [
        "::error::An error",
        "::warning::A warning",
        "::notice::Advice",
        "::error::Missing severity",
    ] {
        assert!(output.lines().any(|line| line == expected), "{output}");
    }
    assert!(!output.contains("file="));
    assert!(!output.contains("line="));
}

#[test]
fn mixed_report_emits_each_diagnostic_once() {
    let mut policy = diagnostic("A policy violation", None);
    policy["error"] = json!({
        "type": "policy_violation",
        "provenance": "policies/check.rego",
        "violation": {
            "id": "brief_required",
            "message": "A policy violation",
        },
    });
    let output = render(json!([policy, diagnostic("A warning", Some("Warning"))]));
    assert_eq!(output.matches("A policy violation").count(), 1);
    assert_eq!(output.matches("A warning").count(), 1);
    assert!(output
        .contains("::error file=policies/check.rego,title=brief_required::A policy violation"));
    assert_eq!(output.matches("::group::").count(), 2);
    assert_eq!(output.matches("::endgroup::").count(), 2);
}

#[test]
fn workflow_command_data_and_properties_are_escaped() {
    let mut policy = diagnostic("Unused", None);
    policy["error"] = json!({
        "type": "policy_violation",
        "provenance": "path,with:punctuation%\r\n::error::injection",
        "violation": {
            "id": "id,with:punctuation%\r\n",
            "message": "100%\r\n::warning::untrusted text",
        },
    });
    let mut warning = diagnostic("Warning%\n::error::untrusted text", Some("Warning"));
    warning["diagnostic"]["code"] = json!("code,with:punctuation%\r\n");
    let output = render(json!([policy, warning]));
    assert!(output.contains("file=path%2Cwith%3Apunctuation%25%0D%0A%3A%3Aerror%3A%3Ainjection"));
    assert!(output
        .contains("title=id%2Cwith%3Apunctuation%25%0D%0A::100%25%0D%0A::warning::untrusted text"));
    assert!(output.contains(
        "::warning title=code%2Cwith%3Apunctuation%25%0D%0A::Warning%25%0A::error::untrusted text"
    ));
    assert!(!output.contains('\r'));
    assert_eq!(
        output
            .lines()
            .filter(|line| line.starts_with("::error "))
            .count(),
        1
    );
    assert_eq!(
        output
            .lines()
            .filter(|line| line.starts_with("::warning "))
            .count(),
        1
    );
}

#[test]
fn known_diagnostic_provenance_fields_are_used() {
    for error in [
        json!({"MissingManifestFileFormat": {"path": "model/manifest.yaml"}}),
        json!({"FailToResolveDefinition": {
            "MissingRequirementLevelWarning": {"path_or_url": "model/events.yaml"},
        }}),
        json!({"FailToResolveDefinition": {
            "InvalidAttributeWarning": {"path_or_url": "model/deprecated.yaml"},
        }}),
    ] {
        let mut warning = diagnostic("A warning", Some("Warning"));
        warning["error"] = error;
        let output = render(json!([warning]));
        assert!(output.contains("::warning file=model/"), "{output}");
        assert!(!output.contains("line="));
    }
}

#[test]
fn empty_report_emits_no_workflow_commands() {
    assert!(render(json!([])).trim().is_empty());
}
