use ag_prepared_object_store::{EncryptedObject, Limits};

pub fn prepared_encrypted_object(bytes: &[u8]) {
    if let Ok(object) = EncryptedObject::parse(bytes, Limits::default()) {
        for chunk in object.chunks() {
            let _ = object.aad(chunk);
            let _ = ag_prepared_object_store::nonce(object.header.nonce_prefix, chunk.index);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn regression_files() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fuzz/regressions/prepared_encrypted_object");
        let mut count = 0;
        for entry in std::fs::read_dir(root).unwrap() {
            let path = entry.unwrap().path();
            assert!(path.is_file());
            super::prepared_encrypted_object(&std::fs::read(path).unwrap());
            count += 1;
        }
        assert!(count > 0);
    }
}
