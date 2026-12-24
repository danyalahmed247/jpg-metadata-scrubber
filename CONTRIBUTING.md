# Contributing to JPG Scrubber

Thanks for taking the time to contribute!

## Non-Negotiable Invariants

All changes must preserve these guarantees:

1. **Lossless marker-level scrubbing:** Never decode or re-encode JPEG DCT scan data (`MSE = 0`).
2. **Never overwrite originals:** Desktop inputs use read-only `File::open` and write exclusively to separate folders with `create_new(true)`. Android inputs use read-only `openInputStream(uri)` and write only new `MediaStore` rows, collision-suffixed SAF files, or ephemeral cache files.
3. **Zero Android network & broad storage permissions:** `AndroidManifest.xml` must not declare `INTERNET`, `READ_MEDIA_IMAGES`, `READ_EXTERNAL_STORAGE`, `WRITE_EXTERNAL_STORAGE`, or `MANAGE_EXTERNAL_STORAGE`.
4. **No binaries or secrets in Git:** Never commit compiled `.exe`/`.apk` files, `jniLibs/`, keystores (`*.jks`, `*.keystore`), or personal test photos.

## Local Checks Before Opening a PR

Run the same checks enforced by `.github/workflows/ci.yml`:

```bash
# Version consistency
./scripts/bump_version.sh --self-test
./scripts/bump_version.sh --check

# Rust formatting, Clippy & tests
cargo fmt --all -- --check
cargo clippy --workspace --exclude scrubber-gui --all-targets -- -D warnings
cargo test -p scrubber-core -p scrubber-cli
cargo clippy -p scrubber-gui --target x86_64-pc-windows-gnu -- -D warnings

# If touching Android / scrubber-ffi:
./scripts/build_android.sh --debug
./android/gradlew -p android lintDebug testDebugUnitTest --no-daemon
```

## Pull Request Workflow

1. Create a focused branch off an up-to-date `main`.
2. Keep changes scoped and include tests for parser, FFI, or storage behavior changes.
3. Ensure CI passes on your pull request.
4. Maintainers tag releases on `main` only after PRs are merged (never push `v*` tags from feature branches).
