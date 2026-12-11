use ag_capsule::{CapsuleError, CapsuleHeader, DEFAULT_MAX_CAPSULE_BYTES, SectionKind};

const WIRE_HEADER_BYTES: usize = 128;
const SECTIONS: [SectionKind; 5] = [
    SectionKind::Manifest,
    SectionKind::PublicStore,
    SectionKind::PrivateStore,
    SectionKind::Timelock,
    SectionKind::DigestTable,
];
const CONTENTS: [&[u8]; 5] = [b"manifest", b"public", b"private", b"timelock", b"digests"];

// Write the wire fixture independently of CapsuleHeader::encode (SPEC §19).
fn wire_capsule(contents: [&[u8]; 5]) -> Vec<u8> {
    let mut bytes = vec![0; WIRE_HEADER_BYTES];
    bytes[..8].copy_from_slice(b"AGCAPS1\0");
    bytes[8..10].copy_from_slice(&1_u16.to_le_bytes());
    bytes[10..12].copy_from_slice(&128_u16.to_le_bytes());
    bytes[96..98].copy_from_slice(&1_u16.to_le_bytes());
    for (index, content) in contents.into_iter().enumerate() {
        if !content.is_empty() {
            let start = bytes.len() as u64;
            write_u64(&mut bytes, 16 + index * 16, start);
            write_u64(&mut bytes, 24 + index * 16, content.len() as u64);
            bytes.extend_from_slice(content);
        }
    }
    bytes
}

fn write_u64(bytes: &mut [u8], offset: usize, value: u64) {
    bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
}

#[test]
fn v1_section_extents_are_relative_and_public_store_can_be_empty() {
    let mut no_public_store = CONTENTS;
    no_public_store[1] = b"";
    for contents in [CONTENTS, no_public_store] {
        let bytes = wire_capsule(contents);
        let length = bytes.len() as u64;
        let header = CapsuleHeader::parse_with_limit(&bytes, length).unwrap();
        assert_eq!(header.encode(length, length).unwrap(), bytes[..128]);
        for (kind, contents) in SECTIONS.into_iter().zip(contents) {
            assert_eq!(header.section(&bytes, kind, length).unwrap(), contents);
        }
        assert_eq!(
            CapsuleHeader::parse_with_limit(&bytes, length - 1),
            Err(CapsuleError::TooLarge)
        );
    }
    assert_eq!(DEFAULT_MAX_CAPSULE_BYTES, 1 << 30);
}

#[test]
fn malformed_header_seeds_fail_even_with_expert_size_override() {
    let valid = wire_capsule(CONTENTS);
    let empty_public = wire_capsule([b"manifest", b"", b"private", b"timelock", b"digests"]);
    let mut noncanonical_empty = empty_public.clone();
    write_u64(&mut noncanonical_empty, 32, WIRE_HEADER_BYTES as u64);
    assert_eq!(
        CapsuleHeader::parse(&noncanonical_empty),
        Err(CapsuleError::Bounds)
    );

    for (offset, error) in [
        (0, CapsuleError::Magic),
        (8, CapsuleError::Version),
        (10, CapsuleError::HeaderSize),
        (12, CapsuleError::Reserved),
        (96, CapsuleError::Version),
        (127, CapsuleError::Reserved),
    ] {
        let mut bytes = valid.clone();
        bytes[offset] ^= 0x80;
        assert_eq!(
            CapsuleHeader::parse_with_limit(&bytes, u64::MAX),
            Err(error)
        );
    }

    for index in 0..SECTIONS.len() {
        let offset = 16 + index * 16;
        for invalid_start in [127, valid.len() as u64, u64::MAX] {
            let mut bytes = valid.clone();
            write_u64(&mut bytes, offset, invalid_start);
            assert_eq!(
                CapsuleHeader::parse_with_limit(&bytes, u64::MAX),
                Err(CapsuleError::Bounds),
                "v1 section {index} offset {invalid_start}"
            );
        }
        let mut bytes = valid.clone();
        write_u64(&mut bytes, offset + 8, 0);
        let expected = if index == 1 {
            CapsuleError::Bounds
        } else {
            CapsuleError::MissingSection
        };
        assert_eq!(CapsuleHeader::parse(&bytes), Err(expected));
    }

    let mut overlapping = valid.clone();
    write_u64(&mut overlapping, 32, WIRE_HEADER_BYTES as u64);
    assert_eq!(
        CapsuleHeader::parse(&overlapping),
        Err(CapsuleError::Overlap)
    );
    for cut in [0, WIRE_HEADER_BYTES - 1, valid.len() - 1] {
        assert!(CapsuleHeader::parse(&valid[..cut]).is_err());
    }
}

#[test]
fn section_access_rejects_bytes_with_a_malformed_header() {
    let mut bytes = wire_capsule(CONTENTS);
    let header = CapsuleHeader::parse(&bytes).unwrap();
    bytes[127] = 1;
    assert!(CapsuleHeader::parse(&bytes).is_err());
    assert!(
        header
            .section(&bytes, SectionKind::Manifest, DEFAULT_MAX_CAPSULE_BYTES)
            .is_err()
    );
}

#[test]
fn section_access_rejects_a_different_valid_layout_of_equal_size() {
    let bytes = wire_capsule(CONTENTS);
    let header = CapsuleHeader::parse(&bytes).unwrap();
    let mut shifted = CONTENTS;
    shifted[0] = b"manifest+";
    shifted[1] = b"publi";
    let shifted = wire_capsule(shifted);
    assert_eq!(bytes.len(), shifted.len());
    assert_ne!(CapsuleHeader::parse(&shifted).unwrap(), header);
    assert!(
        header
            .section(&shifted, SectionKind::Manifest, DEFAULT_MAX_CAPSULE_BYTES)
            .is_err()
    );
}
