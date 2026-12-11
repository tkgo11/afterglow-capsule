use ag_project::{
    CONTRIBUTOR_FORMAT, ENTRY_FORMAT, ProjectDocument, RELEASE_FORMAT, SCHEMA_FORMAT,
    TERMINOLOGY_FORMAT, WORKSPACE_FORMAT,
};
use ag_schema::{
    Document, Manifest, ObjectProtection, SchemaError, StableId, Terminology, Validate,
    reviewed_relay_origins, target_round, validate_object_store_bounds, validate_object_table,
};
use semver::Version;
use serde_json::{Value, json};

const PROJECT: &str = "2ee81f75-44be-4d52-82c1-1c6c104dbd52";
const BUILD: &str = "c2c4774f-1ad8-45cc-ac90-e867de6ddbf1";
const PRIVATE: &str = "58df0307-79a5-4eb8-bd67-46c71a3bd979";
const PUBLIC: &str = "01890f3e-c7b5-7cc5-8bc6-9a1f7bccbf18";

fn manifest() -> Value {
    json!({
        "format_name": "afterglow-project", "format_version": 1, "minimum_reader_version": 1,
        "project_id": PROJECT, "build_id": BUILD, "viewer_min_version": "1.0.0",
        "identity": {"title": "Conformance archive"},
        "release": {
            "utc": "2030-03-01T15:00:00.000000001Z", "timezone": "Asia/Seoul",
            "target_round": 2, "timelock_profile": "synthetic",
            "network": {
                "profile_id": "synthetic", "chain_hash": "00".repeat(32),
                "public_key": "01".repeat(96), "genesis_utc": "2030-03-01T15:00:00Z",
                "period_seconds": 3, "scheme_id": "synthetic",
                "relays": reviewed_relay_origins().unwrap()
            }
        },
        "layout": {"pre_release": "countdown-default", "post_release": "single-entry"},
        "theme_id": "minimal-future",
        "private_manifest_id": PRIVATE,
        "objects": [
            {
                "object_id": PRIVATE, "class": "private-json", "offset": 0, "length": 137,
                "plaintext_length": 2, "compression": "none",
                "protection": {"kind": "private", "nonce_prefix": [0,1,2,3,4,5,6,7],
                               "chunk_count": 1, "chunk_size": 1048576}
            },
            {
                "object_id": PUBLIC, "class": "public-json", "offset": 0, "length": 2,
                "plaintext_length": 2, "compression": "none",
                "protection": {"kind": "public",
                               "sha256": "44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a"}
            }
        ]
    })
}

fn document_json(name: &str, data: Value) -> Value {
    json!({"format_name": name, "format_version": 1, "minimum_reader_version": 1, "data": data})
}

fn workspace() -> Value {
    document_json(
        WORKSPACE_FORMAT,
        json!({
            "project_id": PROJECT, "identity": {"title": "Conformance archive"}, "locale": "ko-KR",
            "terminology": document_json(TERMINOLOGY_FORMAT, json!(Terminology::default())),
            "schema": document_json(SCHEMA_FORMAT, json!({"fields": [{
                "id": "role", "label": "Role", "field_type": "single-select",
                "visibility": "private-encrypted", "required": true, "choices": ["member"]
            }]})),
            "release": document_json(RELEASE_FORMAT, json!({
                "utc": "2030-03-01T15:00:00Z", "timezone": "Asia/Seoul",
                "timelock_profile": "synthetic"
            })),
            "contributors": [document_json(CONTRIBUTOR_FORMAT, json!({
                "project_id": PROJECT, "contributor_id": PUBLIC, "status": "APPROVED",
                "fields": {"role": "member"}
            }))],
            "entries": [document_json(ENTRY_FORMAT, json!({
                "project_id": PROJECT, "entry_id": PRIVATE, "contributor_id": PUBLIC,
                "title": "Entry", "blocks": [{"kind": "image", "object_id": PRIVATE, "alt": "A letter"}]
            }))]
        }),
    )
}

fn manifest_at_viewer(value: &Value, viewer: &Version) -> Result<Manifest, SchemaError> {
    Manifest::from_json(&serde_json::to_vec(value).unwrap(), viewer)
}

fn read_workspace(value: &Value) -> Result<ProjectDocument, SchemaError> {
    ProjectDocument::from_json(&serde_json::to_vec(value).unwrap(), WORKSPACE_FORMAT)
}

#[test]
fn manifest_wire_boundaries_and_unknown_optional_fields() {
    let mut value = manifest();
    value["optional_future_note"] = json!("allowed");
    let viewer = Version::new(1, 0, 0);
    let model = manifest_at_viewer(&value, &viewer).unwrap();
    assert_eq!(
        Manifest::from_json(&model.to_json().unwrap(), &viewer).unwrap(),
        model
    );
    assert!(manifest_at_viewer(&value, &Version::parse("1.0.0-rc.1").unwrap()).is_err());

    for (field, invalid) in [
        ("/format_name", json!(WORKSPACE_FORMAT)),
        ("/format_version", json!(2)),
        ("/minimum_reader_version", json!(0)),
        ("/minimum_reader_version", json!(2)),
        ("/project_id", json!("a77850ef-d2ef-5bb2-9d4a-e383877e816c")),
        ("/build_id", json!("c2c4774f-1ad8-45cc-2c90-e867de6ddbf1")),
        ("/private_manifest_id", json!(PUBLIC)),
        ("/layout/pre_release", json!("unrecognized")),
        ("/release/timezone", json!("not/a-zone")),
        ("/release/target_round", json!(1)),
        ("/release/target_round", json!(0)),
        ("/release/target_round", json!(3)),
        ("/release/network/period_seconds", json!(0)),
        (
            "/release/network/relays/0",
            json!("https://example.invalid/"),
        ),
        (
            "/release/network/relays/0",
            value["release"]["network"]["relays"][1].clone(),
        ),
    ] {
        let mut invalid_value = value.clone();
        *invalid_value.pointer_mut(field).unwrap() = invalid;
        assert!(
            manifest_at_viewer(&invalid_value, &viewer).is_err(),
            "manifest accepted {field}: {}",
            invalid_value.pointer(field).unwrap()
        );
    }
    value
        .as_object_mut()
        .unwrap()
        .remove("minimum_reader_version");
    assert!(manifest_at_viewer(&value, &viewer).is_err());
    assert!(StableId::parse(PROJECT).is_ok());
    assert!(StableId::parse(PUBLIC).is_ok());
}

#[test]
fn pinned_target_round_is_first_scheduled_round_at_or_after_release() {
    let genesis = "2030-03-01T15:00:00Z".parse().unwrap();
    for (requested, round) in [
        ("2030-03-01T15:00:00Z", 1),
        ("2030-03-01T15:00:00.000000001Z", 2),
        ("2030-03-01T15:00:03Z", 2),
        ("2030-03-01T15:00:03.000000001Z", 3),
    ] {
        assert_eq!(
            target_round(requested.parse().unwrap(), genesis, 3).unwrap(),
            round
        );
    }
    assert!(
        target_round(
            "2030-03-01T14:59:59.999999999Z".parse().unwrap(),
            genesis,
            3
        )
        .is_err()
    );
    assert!(target_round(genesis, genesis, 0).is_err());
}

#[test]
fn object_table_enforces_protection_identity_nonce_and_store_boundaries() {
    let model = manifest_at_viewer(&manifest(), &Version::new(1, 0, 0)).unwrap();
    let private = &model.objects[0];
    let public = &model.objects[1];
    validate_object_store_bounds(&model.objects, 2, 137).unwrap();
    assert!(validate_object_store_bounds(&model.objects, 1, 137).is_err());
    assert!(validate_object_store_bounds(&model.objects, 2, 136).is_err());

    let mut second = private.clone();
    second.object_id = public.object_id;
    second.offset = private.length;
    assert!(validate_object_table(&[private.clone(), second.clone()]).is_err());
    second.protection = ObjectProtection::Private {
        nonce_prefix: [8; 8],
        chunk_count: 1,
        chunk_size: 1048576,
    };
    validate_object_table(&[private.clone(), second.clone()]).unwrap();
    assert!(validate_object_table(&[private.clone(), public.clone(), second.clone()]).is_err());
    second.offset -= 1;
    assert!(validate_object_table(&[private.clone(), second.clone()]).is_err());
    second.offset = u64::MAX;
    assert!(second.validate().is_err());

    let mut mislabeled = private.clone();
    mislabeled.protection = public.protection.clone();
    assert!(mislabeled.validate().is_err());
    let mut bad_public = public.clone();
    bad_public.plaintext_length -= 1;
    assert!(bad_public.validate().is_err());
    bad_public = public.clone();
    bad_public.protection = ObjectProtection::Public {
        sha256: "00".repeat(31),
    };
    assert!(bad_public.validate().is_err());
}

#[test]
fn document_constructor_rejects_blank_format_names() {
    for name in ["", " ", "\t"] {
        assert!(Document::new(name, Terminology::default()).is_err());
    }
}

#[test]
fn direct_document_deserialization_checks_envelope_and_data() {
    let baseline = document_json(TERMINOLOGY_FORMAT, json!(Terminology::default()));
    let direct: Document<Terminology> = serde_json::from_value(baseline.clone()).unwrap();
    assert_eq!(
        direct,
        Document::from_json(&serde_json::to_vec(&baseline).unwrap(), TERMINOLOGY_FORMAT).unwrap()
    );
    for (field, invalid) in [
        ("/format_name", json!("")),
        ("/format_version", json!(2)),
        ("/minimum_reader_version", json!(0)),
        ("/minimum_reader_version", json!(2)),
        ("/data/contributor_singular", json!(" ")),
    ] {
        let mut value = baseline.clone();
        *value.pointer_mut(field).unwrap() = invalid;
        assert!(
            serde_json::from_value::<Document<Terminology>>(value).is_err(),
            "{field}"
        );
    }
}

#[test]
fn workspace_checks_document_boundaries_and_relationships() {
    let baseline = workspace();
    let model = read_workspace(&baseline).unwrap();
    let encoded = model.to_json(WORKSPACE_FORMAT).unwrap();
    assert_eq!(
        ProjectDocument::from_json(&encoded, WORKSPACE_FORMAT).unwrap(),
        model
    );
    assert!(Manifest::from_json(&encoded, &Version::new(1, 0, 0)).is_err());
    assert!(!String::from_utf8(encoded).unwrap().contains("target_round"));
    for (field, invalid) in [
        ("/data/release/format_version", json!(2)),
        ("/data/terminology/minimum_reader_version", json!(0)),
        ("/data/schema/format_name", json!(TERMINOLOGY_FORMAT)),
        ("/data/contributors/0/data/project_id", json!(BUILD)),
        ("/data/entries/0/data/contributor_id", json!(BUILD)),
        ("/data/contributors/0/data/fields", json!({})),
        ("/data/contributors/0/data/fields/role", json!("undeclared")),
        ("/data/entries/0/data/blocks/0/alt", json!(" ")),
        ("/data/entries/0/data/blocks/0", json!({"kind": "script"})),
        (
            "/data/entries/0/data/blocks/0",
            json!({"kind": "link", "label": "Local file", "url": "file:///document.txt"}),
        ),
    ] {
        let mut value = baseline.clone();
        *value.pointer_mut(field).unwrap() = invalid;
        assert!(read_workspace(&value).is_err(), "{field}");
    }

    let mut missing_draft_field = baseline;
    let contributor = &mut missing_draft_field["data"]["contributors"][0]["data"];
    contributor["status"] = json!("DRAFT");
    contributor["fields"] = json!({});
    read_workspace(&missing_draft_field).unwrap();
}

#[test]
fn direct_workspace_deserialization_enforces_cross_document_references() {
    let mut value = workspace();
    assert!(serde_json::from_value::<ProjectDocument>(value.clone()).is_ok());
    value["data"]["entries"][0]["data"]["contributor_id"] = json!(BUILD);
    assert!(serde_json::from_value::<ProjectDocument>(value).is_err());
}
