#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"

MODE="release"
REQUIRE_SIGNING="false"

while [[ $# -gt 0 ]]; do
    case "$1" in
        --debug)
            MODE="debug"
            shift
            ;;
        --release)
            MODE="release"
            shift
            ;;
        --require-signing)
            REQUIRE_SIGNING="true"
            shift
            ;;
        -h|--help)
            cat <<'EOF'
Usage:
  ./scripts/build_android.sh [--debug | --release] [--require-signing]

Options:
  --debug            Build debug APKs (arm64-v8a + universal)
  --release          Build release APKs (default)
  --require-signing  Fail if ANDROID_KEYSTORE_PATH and signing env vars are not set
EOF
            exit 0
            ;;
        *)
            echo "ERROR: Unknown option '$1'" >&2
            exit 1
            ;;
    esac
done

# Resolve Android SDK / NDK paths
SDK_DIR="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Android/Sdk}}"
if [[ ! -d "$SDK_DIR" ]]; then
    echo "ERROR: Android SDK not found at '$SDK_DIR'. Set ANDROID_HOME or ANDROID_SDK_ROOT." >&2
    exit 1
fi
export ANDROID_HOME="$SDK_DIR"
export ANDROID_SDK_ROOT="$SDK_DIR"

if [[ -z "${ANDROID_NDK_HOME:-}" ]]; then
    if [[ -d "$SDK_DIR/ndk" ]]; then
        LATEST_NDK="$(find "$SDK_DIR/ndk" -mindepth 1 -maxdepth 1 -type d | sort -V | tail -n 1 || true)"
        if [[ -n "$LATEST_NDK" ]]; then
            export ANDROID_NDK_HOME="$LATEST_NDK"
        fi
    fi
fi

BUILD_TOOLS_DIR=""
if [[ -d "$SDK_DIR/build-tools/35.0.0" ]]; then
    BUILD_TOOLS_DIR="$SDK_DIR/build-tools/35.0.0"
elif [[ -d "$SDK_DIR/build-tools" ]]; then
    BUILD_TOOLS_DIR="$(find "$SDK_DIR/build-tools" -mindepth 1 -maxdepth 1 -type d | sort -V | tail -n 1 || true)"
fi

if [[ -z "$BUILD_TOOLS_DIR" || ! -x "$BUILD_TOOLS_DIR/aapt2" || ! -x "$BUILD_TOOLS_DIR/apksigner" ]]; then
    echo "ERROR: Could not locate aapt2 and apksigner under $SDK_DIR/build-tools." >&2
    exit 1
fi
AAPT2_BIN="$BUILD_TOOLS_DIR/aapt2"
APKSIGNER_BIN="$BUILD_TOOLS_DIR/apksigner"

# Read version from Cargo.toml (single source of truth)
VERSION="$(python3 - "$ROOT_DIR/Cargo.toml" <<'PY'
import re
import sys

with open(sys.argv[1], "r", encoding="utf-8") as f:
    text = f.read()
m = re.search(r'(?ms)^\[workspace\.package\]\s.*?^version\s*=\s*"([^"]+)"', text)
if not m:
    print("ERROR: Could not read [workspace.package] version from Cargo.toml", file=sys.stderr)
    sys.exit(1)
print(m.group(1))
PY
)"
TAG="v${VERSION}"

# Determine signing status for release builds
IS_SIGNED="false"
if [[ "$MODE" == "release" ]]; then
    if [[ -n "${ANDROID_KEYSTORE_PATH:-}" ]]; then
        if [[ ! -f "$ANDROID_KEYSTORE_PATH" ]]; then
            echo "ERROR: ANDROID_KEYSTORE_PATH '$ANDROID_KEYSTORE_PATH' does not exist." >&2
            exit 1
        fi
        for var in ANDROID_KEYSTORE_PASSWORD ANDROID_KEY_ALIAS ANDROID_KEY_PASSWORD; do
            if [[ -z "${!var:-}" ]]; then
                echo "ERROR: '$var' must be set when ANDROID_KEYSTORE_PATH is set." >&2
                exit 1
            fi
        done
        IS_SIGNED="true"
    elif [[ "$REQUIRE_SIGNING" == "true" ]]; then
        echo "ERROR: --require-signing specified, but ANDROID_KEYSTORE_PATH is not set." >&2
        exit 1
    elif [[ -f "$ROOT_DIR/jpgscrubber-release.jks" ]]; then
        echo "NOTE: Local keystore found at $ROOT_DIR/jpgscrubber-release.jks, but ANDROID_KEYSTORE_PATH is not exported."
        echo "      Export ANDROID_KEYSTORE_PATH, ANDROID_KEYSTORE_PASSWORD, ANDROID_KEY_ALIAS, and ANDROID_KEY_PASSWORD to sign."
        echo "      Proceeding with unsigned local release APK build."
    else
        echo "NOTE: No ANDROID_KEYSTORE_PATH set. Building unsigned local release APKs."
    fi
fi

echo "=== [1/7] Running Rust core & FFI unit tests ==="
cargo test -p scrubber-core -p scrubber-ffi

echo "=== [2/7] Cross-compiling native Android libraries (cargo-ndk) ==="
mkdir -p "$ROOT_DIR/android/app/src/main/jniLibs"
cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 \
    -o "$ROOT_DIR/android/app/src/main/jniLibs" \
    build --release -p scrubber-ffi

echo "=== [3/7] Verifying 16 KB ELF LOAD segment alignment ==="
for abi in arm64-v8a x86_64; do
    so_file="$ROOT_DIR/android/app/src/main/jniLibs/$abi/libscrubber_ffi.so"
    if [[ ! -f "$so_file" ]]; then
        echo "ERROR: Missing expected native library: $so_file" >&2
        exit 1
    fi
    load_output="$(readelf -l "$so_file" | grep 'LOAD')"
    echo "--- $abi ---"
    echo "$load_output"
    python3 - "$so_file" <<'PY'
import re
import subprocess
import sys

so_file = sys.argv[1]
out = subprocess.check_output(["readelf", "-l", so_file], text=True)
lines = [line.strip() for line in out.splitlines() if re.match(r"^\s*LOAD\s", line)]
if not lines:
    print(f"ERROR: No LOAD segments found in {so_file}", file=sys.stderr)
    sys.exit(1)

# Each LOAD line ends with Align (e.g. 0x4000 or 0x1000)
# On readelf -l output, alignment can appear on the same line or the following line.
raw_lines = out.splitlines()
found = 0
for i, line in enumerate(raw_lines):
    if re.match(r"^\s*LOAD\s", line):
        found += 1
        combined = line + " " + (raw_lines[i + 1] if i + 1 < len(raw_lines) else "")
        aligns = re.findall(r"0x[0-9a-fA-F]+", combined)
        if not aligns:
            print(f"ERROR: Could not parse alignment for LOAD segment in {so_file}", file=sys.stderr)
            sys.exit(1)
        align = int(aligns[-1], 16)
        if align < 0x4000 or align % 0x4000 != 0:
            print(f"ERROR: LOAD segment in {so_file} has alignment {hex(align)} (< 16 KB / 0x4000)", file=sys.stderr)
            sys.exit(1)
print(f"OK: {so_file} ({found} LOAD segments, >= 16 KB aligned)")
PY
done

echo "=== [4/7] Regenerating UniFFI Kotlin bindings ==="
cargo run -p scrubber-ffi --bin uniffi-bindgen -- generate \
    --library "$ROOT_DIR/android/app/src/main/jniLibs/arm64-v8a/libscrubber_ffi.so" \
    --language kotlin \
    --out-dir "$ROOT_DIR/android/app/src/main/kotlin"

if git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
    bindings_file="android/app/src/main/kotlin/uniffi/scrubber_ffi/scrubber_ffi.kt"
    if [[ -f "$bindings_file" ]] && ! git diff --quiet -- "$bindings_file"; then
        echo "WARNING: Regenerated UniFFI bindings differ from git HEAD ($bindings_file)."
    else
        echo "OK: UniFFI Kotlin bindings are clean and up to date."
    fi
fi

echo "=== [5/7] Running Gradle unit tests, lint, and assembling $MODE APKs ==="
GRADLE_TASKS=("testDebugUnitTest" "lintDebug")
if [[ "$MODE" == "release" ]]; then
    GRADLE_TASKS+=(":app:assembleRelease")
else
    GRADLE_TASKS+=(":app:assembleDebug")
fi
"$ROOT_DIR/android/gradlew" -p "$ROOT_DIR/android" "${GRADLE_TASKS[@]}" --no-daemon

echo "=== [6/7] Packaging APKs into dist/ ==="
mkdir -p "$ROOT_DIR/dist"
APK_OUT_DIR="$ROOT_DIR/android/app/build/outputs/apk/$MODE"

find_apk() {
    local abi="$1"
    if [[ -f "$APK_OUT_DIR/app-${abi}-${MODE}.apk" ]]; then
        echo "$APK_OUT_DIR/app-${abi}-${MODE}.apk"
    elif [[ -f "$APK_OUT_DIR/app-${abi}-${MODE}-unsigned.apk" ]]; then
        echo "$APK_OUT_DIR/app-${abi}-${MODE}-unsigned.apk"
    else
        echo ""
    fi
}

ARM64_SRC="$(find_apk "arm64-v8a")"
UNIV_SRC="$(find_apk "universal")"

if [[ -z "$ARM64_SRC" || -z "$UNIV_SRC" ]]; then
    echo "ERROR: Expected APKs not found in $APK_OUT_DIR" >&2
    ls -la "$APK_OUT_DIR" >&2 || true
    exit 1
fi

ARM64_DST="$ROOT_DIR/dist/jpg-scrubber-${TAG}-android-arm64-v8a.apk"
UNIV_DST="$ROOT_DIR/dist/jpg-scrubber-${TAG}-android-universal.apk"
cp "$ARM64_SRC" "$ARM64_DST"
cp "$UNIV_SRC" "$UNIV_DST"

echo "=== [7/7] Auditing zero permissions, signatures & SHA-256 checksums ==="
FORBIDDEN_PERMS='android\.permission\.(INTERNET|READ_MEDIA_IMAGES|READ_MEDIA_VIDEO|READ_MEDIA_VISUAL_USER_SELECTED|READ_EXTERNAL_STORAGE|WRITE_EXTERNAL_STORAGE|MANAGE_EXTERNAL_STORAGE)'

for apk in "$ARM64_DST" "$UNIV_DST"; do
    echo ""
    echo "--- $(basename "$apk") ---"
    ls -lh "$apk"
    perms="$("$AAPT2_BIN" dump permissions "$apk")"
    echo "$perms"
    if echo "$perms" | grep -qE "$FORBIDDEN_PERMS"; then
        echo "ERROR: Forbidden permission detected in $apk!" >&2
        exit 1
    fi
    echo "OK: Zero forbidden permissions (no INTERNET, no storage permissions)."

    if [[ "$MODE" == "debug" || "$IS_SIGNED" == "true" ]]; then
        "$APKSIGNER_BIN" verify --verbose "$apk" | head -n 12
        echo "OK: Signature verified."
    else
        echo "NOTE: Unsigned local release APK (skipped apksigner verify)."
    fi
done

# Update dist/SHA256SUMS.txt covering all packaged artifacts in dist/
(
    cd "$ROOT_DIR/dist"
    find . -maxdepth 1 -type f \( -name '*.exe' -o -name '*.apk' \) -printf '%f\n' | sort | xargs sha256sum > SHA256SUMS.txt
    echo ""
    echo "Updated dist/SHA256SUMS.txt:"
    cat SHA256SUMS.txt
)

echo ""
echo "SUCCESS: Android $MODE APKs ready in $ROOT_DIR/dist/"
