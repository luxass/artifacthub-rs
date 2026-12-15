use artifacthub_client::models::{
    ArtifactHubValue, ChartTemplate, ChartTemplates, PackageSummary, SearchRepositoryResult,
    SearchResult,
};

#[test]
fn package_metadata_preserves_hub_fields() {
    let mut expected = artifacthub_server_mock::package_snapshot("1.3.0");
    // These large fields have dedicated readme/versions operations.
    expected.as_object_mut().unwrap().remove("readme");
    expected
        .as_object_mut()
        .unwrap()
        .remove("available_versions");
    let package: PackageSummary = serde_json::from_value(expected.clone()).unwrap();

    assert_eq!(serde_json::to_value(package).unwrap(), expected);
}

#[test]
fn search_and_summary_preserve_helm_metadata() {
    let expected = serde_json::json!({
        "package_id": "pkg-123", "name": "chart", "normalized_name": "chart",
        "version": "1.0.0", "description": "Chart", "deprecated": false,
        "signed": true, "signatures": ["prov"], "stars": 10, "ts": 1700000000,
        "display_name": "Chart", "category": 5, "category_display_name": "Networking",
        "cncf": true, "has_values_schema": true,
        "repository": {"name": "repo", "url": "https://example.com", "branch": "main"}
    });
    let package: SearchResult = serde_json::from_value(expected.clone()).unwrap();

    assert_eq!(serde_json::to_value(package).unwrap(), expected);
}

#[test]
fn security_reports_preserve_trivy_details() {
    let expected = serde_json::json!({
        "nginx:1.31.0": {
            "SchemaVersion": 2,
            "ArtifactName": "nginx:1.31.0",
            "Metadata": {"OS": {"Family": "debian", "Name": "12"}},
            "Results": [{
                "Target": "nginx:1.31.0 (debian 12)", "Type": "debian", "Class": "os-pkgs",
                "Vulnerabilities": [{
                    "VulnerabilityID": "CVE-2025-0001", "PkgName": "example",
                    "InstalledVersion": "1.0", "FixedVersion": "1.1", "Severity": "HIGH",
                    "Title": "Example issue", "Description": "Detailed upstream explanation",
                    "PrimaryURL": "https://example.com/advisory",
                    "References": ["https://example.com/fix"],
                    "CVSS": {"nvd": {"V3Score": 7.5}},
                    "PublishedDate": "2025-01-01T00:00:00Z"
                }]
            }]
        }
    });
    let report: artifacthub_client::models::SecurityReport =
        serde_json::from_value(expected.clone()).unwrap();

    assert_eq!(serde_json::to_value(report).unwrap(), expected);
}

#[test]
fn security_report_accepts_null_results() {
    let report: artifacthub_client::models::SecurityReport =
        serde_json::from_value(serde_json::json!({"image": {"Results": null}})).unwrap();
    assert!(report.0["image"].results.is_empty());
}

#[test]
fn artifact_hub_value_preserves_large_integer_precision() {
    let value: ArtifactHubValue =
        serde_json::from_str(r#"9007199254740993"#).expect("valid JSON number");

    assert_eq!(value.0.to_string(), "9007199254740993");
}

#[test]
fn chart_without_templates_returns_an_empty_collection() {
    // GetChartTemplates marshals Helm's nil slice as null for dependency-only charts.
    let response: ChartTemplates = serde_json::from_value(serde_json::json!({
        "templates": null,
        "values": {"dependency": {"enabled": true}}
    }))
    .unwrap();

    assert!(response.templates.is_empty());
    assert_eq!(response.values.unwrap().0["dependency"]["enabled"], true);
}

#[test]
fn chart_template_data_is_decoded_from_base64() {
    let template: ChartTemplate = serde_json::from_value(serde_json::json!({
        "name": "templates/service.yaml",
        "data": "YXBpVmVyc2lvbjogdjEKa2luZDogU2VydmljZQo=",
    }))
    .unwrap();

    assert_eq!(
        template.data.as_deref(),
        Some("apiVersion: v1\nkind: Service\n")
    );
}

#[test]
fn search_repository_tolerates_missing_bools_and_always_serializes_them() {
    // Regression test: Artifact Hub omits `official` / `verified_publisher`
    // for some repos, and rmcp rejects output where a required bool is
    // missing (e.g. org=kvalitetsit). Missing must default to false, and
    // false must still serialize so the output schema stays valid.
    let repo: SearchRepositoryResult = serde_json::from_value(serde_json::json!({
        "repository_id": "repo-123",
        "name": "kvalitetsit",
        "url": "https://example.com",
        "kind": 0
    }))
    .expect("missing bools should default to false");

    assert!(!repo.official);
    assert!(!repo.verified_publisher);

    let value = serde_json::to_value(&repo).expect("serializable");
    assert_eq!(value.get("official"), Some(&serde_json::Value::Bool(false)));
    assert_eq!(
        value.get("verified_publisher"),
        Some(&serde_json::Value::Bool(false))
    );
}

#[test]
fn search_result_tolerates_missing_description() {
    // Regression test: real /packages/search omits `description` for some
    // packages (seen with org=kvalitetsit). Missing must default to "".
    let result: SearchResult = serde_json::from_value(serde_json::json!({
        "package_id": "pkg-123",
        "name": "some-chart",
        "normalized_name": "some-chart",
        "version": "1.0.0",
        "repository": {"name": "kvalitetsit", "url": "https://example.com"},
        "stars": 3,
        "ts": 1700000000
    }))
    .expect("missing description should default to empty string");

    assert_eq!(result.description, "");
    let value = serde_json::to_value(&result).expect("serializable");
    assert_eq!(
        value.get("description"),
        Some(&serde_json::Value::String(String::new()))
    );
}
