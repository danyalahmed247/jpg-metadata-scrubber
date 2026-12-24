## Summary

<!-- Briefly describe what this PR changes and why. -->

## Type of Change

- [ ] Bug fix
- [ ] New feature
- [ ] Documentation / housekeeping
- [ ] CI / build / release

## Verification

- [ ] `./scripts/bump_version.sh --self-test && ./scripts/bump_version.sh --check`
- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --exclude scrubber-gui --all-targets -- -D warnings`
- [ ] `cargo test -p scrubber-core -p scrubber-cli`
- [ ] `cargo clippy -p scrubber-gui --target x86_64-pc-windows-gnu -- -D warnings`
- [ ] Android changes only: `./scripts/build_android.sh --debug` and `./android/gradlew -p android lintDebug testDebugUnitTest --no-daemon`

## Invariants Check

- [ ] No JPEG re-encoding (`MSE = 0` preserved)
- [ ] No overwriting of original input files/URIs
- [ ] Zero new Android `INTERNET` or broad storage permissions
- [ ] No compiled binaries, `jniLibs/`, keystores, or personal test photos committed
