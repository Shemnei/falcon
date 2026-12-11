use falcon_core::model::Deployment;
use serde_json::json;

#[test]
fn cached_deployments_remain_readable_and_source_ids_roundtrip() {
    let cached = json!({
        "environment": "production",
        "sha": "abc123",
        "reference": "v1.0.0",
        "state": "success",
        "created_at": "2026-11-04T10:00:00Z",
        "url": "https://example.com"
    });
    let mut deployment: Deployment = serde_json::from_value(cached).unwrap();
    assert_eq!(deployment.id, None);
    deployment.id = Some(101);
    let serialized = serde_json::to_value(&deployment).unwrap();
    assert_eq!(serialized["id"], 101);
    let restored: Deployment = serde_json::from_value(serialized).unwrap();
    assert_eq!(restored.id, Some(101));
}
