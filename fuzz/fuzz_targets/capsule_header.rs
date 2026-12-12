#![no_main]
#[allow(dead_code)]
#[path = "../src/lib.rs"]
mod harness;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| harness::capsule_header(bytes));
