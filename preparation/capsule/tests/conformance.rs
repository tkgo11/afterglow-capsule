use ag_capsule::{CapsuleHeader, SectionKind};
use ag_prepared_capsule::{CapsuleAssembler, CapsuleError, LoadedCapsule, serialize};
use ag_prepared_object_crypto::{CompressionPolicy, decrypt};
use ag_prepared_object_store::{Binding, Limits};
use ag_prepared_timelock::{QuicknetEngine, TimelockEngine, TimelockError};
use ag_schema::{Manifest, ObjectClass, StableId, Validate};
use semver::Version;

#[path = "../../test_support.rs"]
mod fixtures;

const PRIVATE_BYTES: &[u8] = br#"{"message":"synthetic private conformance fixture"}"#;
const PUBLIC_BYTES: &[u8] = br#"{"message":"synthetic public conformance fixture"}"#;

fn fixture_capsule() -> Vec<u8> {
    let mut manifest = fixtures::manifest();
    manifest.project_id = StableId::parse("00112233-4455-4677-8899-aabbccddeeff").unwrap();
    manifest.build_id = StableId::parse("10213243-5465-4768-899a-abbccddeeff0").unwrap();
    manifest.private_manifest_id = StableId::parse("21324354-6576-4879-9aab-bccddeeff001").unwrap();
    let private_id = manifest.private_manifest_id;
    let public_id = StableId::parse("31425364-7586-498a-abbc-cddeeff00112").unwrap();
    let viewer = manifest.viewer_min_version.clone();
    let mut assembler = CapsuleAssembler::new(manifest, Limits::default()).unwrap();
    assembler
        .add_public(public_id, ObjectClass::PublicJson, PUBLIC_BYTES)
        .unwrap();
    assembler
        .add_private(
            private_id,
            ObjectClass::PrivateJson,
            PRIVATE_BYTES,
            CompressionPolicy::Text,
        )
        .unwrap();
    assembler.finish(&viewer, &[PRIVATE_BYTES]).unwrap()
}

struct Sections<'a> {
    manifest: Manifest,
    public: &'a [u8],
    private: &'a [u8],
    envelope: &'a [u8],
}

fn sections(bytes: &[u8]) -> Sections<'_> {
    let header = CapsuleHeader::parse(bytes).unwrap();
    let section = |kind| {
        header
            .section(bytes, kind, Limits::default().max_store_bytes)
            .unwrap()
    };
    Sections {
        manifest: Manifest::from_json(section(SectionKind::Manifest), &Version::new(0, 1, 0))
            .unwrap(),
        public: section(SectionKind::PublicStore),
        private: section(SectionKind::PrivateStore),
        envelope: section(SectionKind::Timelock),
    }
}

#[test]
fn assembler_rejects_invalid_manifest_metadata_at_construction() {
    type Mutation = (&'static str, fn(&mut Manifest));
    let mutations: [Mutation; 6] = [
        ("format name", |manifest| manifest.format_name.clear()),
        ("format version", |manifest| manifest.format_version += 1),
        ("minimum reader", |manifest| {
            manifest.minimum_reader_version += 1
        }),
        ("identity", |manifest| manifest.identity.title.clear()),
        ("layout", |manifest| manifest.layout.pre_release.clear()),
        ("theme", |manifest| manifest.theme_id.clear()),
    ];
    let unexpectedly_accepted: Vec<_> = mutations
        .iter()
        .filter_map(|(label, mutate)| {
            let mut manifest = fixtures::manifest();
            mutate(&mut manifest);
            CapsuleAssembler::new(manifest, Limits::default())
                .is_ok()
                .then_some(*label)
        })
        .collect();
    assert!(
        unexpectedly_accepted.is_empty(),
        "{unexpectedly_accepted:?}"
    );
}

#[test]
fn serializer_rejects_public_store_digest_mismatch() {
    let bytes = fixture_capsule();
    let parts = sections(&bytes);
    let mut public = parts.public.to_vec();
    public[0] ^= 1;
    assert!(matches!(
        serialize(
            &parts.manifest,
            &public,
            parts.private,
            parts.envelope,
            Limits::default(),
        ),
        Err(CapsuleError::Digest)
    ));
}

#[test]
fn serializer_rejects_private_store_metadata_mismatch() {
    let bytes = fixture_capsule();
    let mut parts = sections(&bytes);
    parts
        .manifest
        .objects
        .iter_mut()
        .find(|object| object.class == ObjectClass::PrivateJson)
        .unwrap()
        .plaintext_length += 1;
    parts.manifest.validate().unwrap();
    assert!(matches!(
        serialize(
            &parts.manifest,
            parts.public,
            parts.private,
            parts.envelope,
            Limits::default(),
        ),
        Err(CapsuleError::Metadata)
    ));
}

#[test]
fn serializer_rejects_invalid_envelope() {
    let bytes = fixture_capsule();
    let parts = sections(&bytes);
    assert!(matches!(
        serialize(
            &parts.manifest,
            parts.public,
            parts.private,
            b"invalid envelope fixture",
            Limits::default(),
        ),
        Err(CapsuleError::Timelock(_))
    ));
}

#[test]
fn schema_and_serialization_agree_on_valid_capsule_metadata() {
    let bytes = fixture_capsule();
    let parts = sections(&bytes);
    assert_eq!(
        serialize(
            &parts.manifest,
            parts.public,
            parts.private,
            parts.envelope,
            Limits::default(),
        )
        .unwrap(),
        bytes
    );

    let loaded = LoadedCapsule::parse(&bytes, &Version::new(0, 1, 0), Limits::default()).unwrap();
    assert_eq!(loaded.manifest(), &parts.manifest);
    let private = loaded.object(parts.manifest.private_manifest_id).unwrap();
    assert!(
        !bytes
            .windows(PRIVATE_BYTES.len())
            .any(|window| window == PRIVATE_BYTES)
    );
    let engine = QuicknetEngine::new(parts.manifest.release.clone()).unwrap();
    let beacon = engine.verify_beacon(&fixtures::beacon()).unwrap();
    let cek = engine.unlock_cek(loaded.envelope(), &beacon).unwrap();
    let binding = Binding {
        project_id: parts.manifest.project_id,
        build_id: parts.manifest.build_id,
        object_id: parts.manifest.private_manifest_id,
    };
    assert_eq!(
        decrypt(&cek, binding, private, Limits::default())
            .unwrap()
            .as_slice(),
        PRIVATE_BYTES
    );
}

#[test]
fn validated_beacon_is_authorized_only_for_its_pinned_capsule_round() {
    let bytes = fixture_capsule();
    let parts = sections(&bytes);
    let target_round = parts.manifest.release.target_round;
    let target = QuicknetEngine::new(parts.manifest.release).unwrap();
    let beacon_wire = fixtures::beacon();
    let verified = target.verify_beacon(&beacon_wire).unwrap();
    let cek = target.unlock_cek(parts.envelope, &verified).unwrap();

    for other_round in [target_round - 1, target_round + 1] {
        let other = QuicknetEngine::new(fixtures::release(other_round)).unwrap();
        assert!(matches!(
            other.verify_beacon(&beacon_wire),
            Err(TimelockError::Beacon)
        ));
        let other_envelope = other.lock_cek(&cek).unwrap();
        assert!(matches!(
            other.unlock_cek(&other_envelope, &verified),
            Err(TimelockError::Beacon)
        ));
        assert!(matches!(
            target.unlock_cek(&other_envelope, &verified),
            Err(TimelockError::Envelope)
        ));
    }
    assert!(target.unlock_cek(parts.envelope, &verified).is_ok());
}
