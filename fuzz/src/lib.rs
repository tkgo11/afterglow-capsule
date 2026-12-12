use ag_capsule::{CapsuleHeader, DEFAULT_MAX_CAPSULE_BYTES, SectionKind};
use ag_project::{ProjectDocument, WORKSPACE_FORMAT};
use ag_schema::{Manifest, ObjectMetadata, bounded_json, validate_object_table};

pub fn capsule_header(bytes: &[u8]) {
    if let Ok(header) = CapsuleHeader::parse(bytes) {
        for kind in [
            SectionKind::Manifest,
            SectionKind::PublicStore,
            SectionKind::PrivateStore,
            SectionKind::Timelock,
            SectionKind::DigestTable,
        ] {
            assert!(
                header
                    .section(bytes, kind, DEFAULT_MAX_CAPSULE_BYTES)
                    .is_ok()
            );
        }
        let encoded = header
            .encode(bytes.len() as u64, DEFAULT_MAX_CAPSULE_BYTES)
            .unwrap();
        assert_eq!(&bytes[..encoded.len()], &encoded);
    }
}

pub fn manifest(bytes: &[u8]) {
    let viewer_version = semver::Version::new(1, 0, 0);
    if let Ok(manifest) = Manifest::from_json(bytes, &viewer_version) {
        let encoded = manifest.to_json().unwrap();
        assert_eq!(
            manifest,
            Manifest::from_json(&encoded, &viewer_version).unwrap()
        );
    }
}

pub fn object_table(bytes: &[u8]) {
    if let Ok(objects) = bounded_json::<Vec<ObjectMetadata>>(bytes) {
        let _ = validate_object_table(&objects);
    }
}

pub fn workspace(bytes: &[u8]) {
    if let Ok(project) = ProjectDocument::from_json(bytes, WORKSPACE_FORMAT) {
        let encoded = project.to_json(WORKSPACE_FORMAT).unwrap();
        assert_eq!(
            project,
            ProjectDocument::from_json(&encoded, WORKSPACE_FORMAT).unwrap()
        );
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn regression_files() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fuzz/regressions");
        for (name, run) in [
            ("capsule_header", super::capsule_header as fn(&[u8])),
            ("manifest", super::manifest),
            ("object_table", super::object_table),
            ("workspace", super::workspace),
        ] {
            let entries = std::fs::read_dir(root.join(name)).unwrap();
            let mut count = 0;
            for entry in entries {
                let path = entry.unwrap().path();
                assert!(
                    path.is_file(),
                    "unexpected regression entry: {}",
                    path.display()
                );
                run(&std::fs::read(&path).unwrap());
                count += 1;
            }
            assert!(count > 0, "no regression files for {name}");
        }
    }
}
