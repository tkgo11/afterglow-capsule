#![no_main]
#[allow(dead_code)]
#[path = "../src/prepared.rs"]
mod harness;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| harness::prepared_encrypted_object(bytes));
