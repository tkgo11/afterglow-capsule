use ag_capsule::{CapsuleError, CapsuleHeader, HEADER_SIZE, MAGIC};

fn capsule() -> [u8; HEADER_SIZE + 4] {
    let mut bytes = [0; HEADER_SIZE + 4];
    bytes[..8].copy_from_slice(&MAGIC);
    bytes[8..10].copy_from_slice(&1_u16.to_le_bytes());
    bytes[10..12].copy_from_slice(&(HEADER_SIZE as u16).to_le_bytes());
    bytes[96..98].copy_from_slice(&1_u16.to_le_bytes());
    // Adjacent sections can be out of order. The public store can be absent.
    for (field, offset) in [(16, 130), (48, 128), (64, 131), (80, 129)] {
        set_extent(&mut bytes, field, offset, 1);
    }
    bytes
}

fn set_extent(bytes: &mut [u8], field: usize, offset: u64, length: u64) {
    bytes[field..field + 8].copy_from_slice(&offset.to_le_bytes());
    bytes[field + 8..field + 16].copy_from_slice(&length.to_le_bytes());
}

#[test]
fn every_incomplete_header_returns_truncated() {
    let bytes = capsule();
    for length in 0..HEADER_SIZE {
        assert_eq!(
            CapsuleHeader::parse(&bytes[..length]),
            Err(CapsuleError::Truncated),
            "input length {length}"
        );
    }
}

#[test]
fn declared_header_size_must_equal_the_fixed_size() {
    for claimed_size in [0_u16, HEADER_SIZE as u16 + 1, u16::MAX] {
        let mut bytes = capsule();
        bytes[10..12].copy_from_slice(&claimed_size.to_le_bytes());
        assert_eq!(CapsuleHeader::parse(&bytes), Err(CapsuleError::HeaderSize));
    }
}

#[test]
fn section_extents_must_fit_the_input_without_overflow_or_header_overlap() {
    for (offset, length) in [
        (HEADER_SIZE as u64 - 1, 1),
        (HEADER_SIZE as u64, 5),
        (u64::MAX, 1),
        (usize::MAX as u64, 1),
        (HEADER_SIZE as u64, u64::MAX),
    ] {
        let mut bytes = capsule();
        set_extent(&mut bytes, 16, offset, length);
        assert_eq!(
            CapsuleHeader::parse_with_limit(&bytes, u64::MAX),
            Err(CapsuleError::Bounds),
            "offset {offset}, length {length}"
        );
    }
}

#[test]
fn out_of_order_adjacent_sections_are_valid_until_they_overlap() {
    let mut bytes = capsule();
    assert!(CapsuleHeader::parse(&bytes).is_ok());

    set_extent(&mut bytes, 48, HEADER_SIZE as u64, 2);
    assert_eq!(CapsuleHeader::parse(&bytes), Err(CapsuleError::Overlap));
}
