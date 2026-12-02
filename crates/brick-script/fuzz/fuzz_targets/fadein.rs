#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| brick_script_fuzz::archive(
    "fadein",
    "document.xml",
    data
));
