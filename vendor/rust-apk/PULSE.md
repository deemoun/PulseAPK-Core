Local patch of rust-apk 1.0.0 from crates.io. See the included upstream licenses.
Only the explicit verify_padded entry point permits an empty 132-byte ZIP padding record with a zero payload and a whole-file signing scheme. It still verifies the original APK bytes. Standard open, signing and verification retain upstream behavior.
