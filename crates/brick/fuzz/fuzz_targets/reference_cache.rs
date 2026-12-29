#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| brick_fuzz::reference_cache(data));
