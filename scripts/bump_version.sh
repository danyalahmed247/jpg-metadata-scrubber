#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CARGO_TOML="$ROOT_DIR/Cargo.toml"
ANDROID_GRADLE="$ROOT_DIR/android/app/build.gradle.kts"
CHANGELOG="$ROOT_DIR/CHANGELOG.md"

usage() {
    cat <<'EOF'
Usage:
  ./scripts/bump_version.sh --self-test
  ./scripts/bump_version.sh --check [--tag vX.Y.Z]
  ./scripts/bump_version.sh <NEW_SEMVER> [--promote-changelog]
EOF
}

compute_version_code() {
    local semver="$1"
    python3 - "$semver" <<'PY'
import re
import sys

semver = sys.argv[1]
m = re.fullmatch(r"(\d+)\.(\d+)\.(\d+)(?:-(alpha|beta|rc)\.(\d+))?", semver)
if not m:
    print(f"ERROR: Invalid SemVer '{semver}'. Expected MAJOR.MINOR.PATCH or MAJOR.MINOR.PATCH-(alpha|beta|rc).N", file=sys.stderr)
    sys.exit(1)

major, minor, patch = int(m.group(1)), int(m.group(2)), int(m.group(3))
pre_kind, pre_num = m.group(4), int(m.group(5)) if m.group(5) else None

if minor > 99 or patch > 99:
    print(f"ERROR: MINOR and PATCH must be <= 99 (got {minor}.{patch})", file=sys.stderr)
    sys.exit(1)

if pre_kind is None:
    stage = 99
elif pre_kind == "alpha":
    if not (1 <= pre_num <= 49):
        print(f"ERROR: alpha.N must be 1..49 (got {pre_num})", file=sys.stderr)
        sys.exit(1)
    stage = pre_num
elif pre_kind == "beta":
    if not (1 <= pre_num <= 29):
        print(f"ERROR: beta.N must be 1..29 (got {pre_num})", file=sys.stderr)
        sys.exit(1)
    stage = 50 + pre_num
elif pre_kind == "rc":
    if not (1 <= pre_num <= 18):
        print(f"ERROR: rc.N must be 1..18 (got {pre_num})", file=sys.stderr)
        sys.exit(1)
    stage = 80 + pre_num
else:
    sys.exit(1)

code = (major * 1_000_000) + (minor * 10_000) + (patch * 100) + stage
print(code)
PY
}

read_cargo_version() {
    python3 - "$CARGO_TOML" <<'PY'
import re
import sys

with open(sys.argv[1], "r", encoding="utf-8") as f:
    text = f.read()

m = re.search(r'(?ms)^\[workspace\.package\]\s.*?^version\s*=\s*"([^"]+)"', text)
if not m:
    print("ERROR: Could not find [workspace.package] version in Cargo.toml", file=sys.stderr)
    sys.exit(1)
print(m.group(1))
PY
}

run_self_test() {
    local -a cases=(
        "1.0.0:1000099"
        "1.1.0-alpha.1:1010001"
        "1.1.0-beta.1:1010051"
        "1.1.0-beta.2:1010052"
        "1.1.0-rc.1:1010081"
        "1.1.0:1010099"
        "1.1.1:1010199"
        "2.0.0:2000099"
    )

    local prev_code=0
    for entry in "${cases[@]}"; do
        local ver="${entry%%:*}"
        local expected="${entry##*:}"
        local actual
        actual="$(compute_version_code "$ver")"
        if [[ "$actual" != "$expected" ]]; then
            echo "FAIL: $ver -> got $actual, expected $expected" >&2
            exit 1
        fi
        if (( actual <= prev_code )); then
            echo "FAIL: non-monotonic versionCode for $ver ($actual <= $prev_code)" >&2
            exit 1
        fi
        prev_code="$actual"
        echo "OK: $ver -> $actual"
    done

    for bad in "v1.0.0" "1.0" "1.0.0-alpha.0" "1.0.0-alpha.50" "1.0.0-beta.30" "1.0.0-rc.19" "1.0.0-foo.1"; do
        if compute_version_code "$bad" >/dev/null 2>&1; then
            echo "FAIL: invalid SemVer '$bad' unexpectedly succeeded" >&2
            exit 1
        fi
    done
    echo "Self-test passed."
}

run_check() {
    local tag="${1:-}"
    local cargo_ver
    cargo_ver="$(read_cargo_version)"
    local expected_code
    expected_code="$(compute_version_code "$cargo_ver")"

    if [[ -n "$tag" ]]; then
        local tag_ver="${tag#v}"
        if [[ "$tag_ver" != "$cargo_ver" ]]; then
            echo "ERROR: Tag '$tag' (version '$tag_ver') does not match Cargo.toml version '$cargo_ver'" >&2
            exit 1
        fi
    fi

    if [[ -f "$ANDROID_GRADLE" ]]; then
        python3 - "$ANDROID_GRADLE" "$cargo_ver" "$expected_code" <<'PY'
import re
import sys

gradle_path, expected_name, expected_code = sys.argv[1], sys.argv[2], int(sys.argv[3])
with open(gradle_path, "r", encoding="utf-8") as f:
    text = f.read()

m_name = re.search(r'versionName\s*=\s*"([^"]+)"', text)
m_code = re.search(r'versionCode\s*=\s*(\d+)', text)
if not m_name or not m_code:
    print("ERROR: Could not parse versionName / versionCode in android/app/build.gradle.kts", file=sys.stderr)
    sys.exit(1)

actual_name = m_name.group(1)
actual_code = int(m_code.group(1))
if actual_name != expected_name:
    print(f"ERROR: Android versionName '{actual_name}' != Cargo.toml version '{expected_name}'", file=sys.stderr)
    sys.exit(1)
if actual_code != expected_code:
    print(f"ERROR: Android versionCode {actual_code} != expected {expected_code}", file=sys.stderr)
    sys.exit(1)
PY
    fi

    echo "OK: Version check passed (version=$cargo_ver, versionCode=$expected_code${tag:+, tag=$tag})."
}

run_bump() {
    local new_ver="$1"
    local promote_changelog="$2"
    local new_code
    new_code="$(compute_version_code "$new_ver")"

    python3 - "$CARGO_TOML" "$new_ver" <<'PY'
import re
import sys

path, new_ver = sys.argv[1], sys.argv[2]
with open(path, "r", encoding="utf-8") as f:
    text = f.read()

updated, count = re.subn(
    r'(?ms)(^\[workspace\.package\]\s.*?^version\s*=\s*")([^"]+)(")',
    rf'\g<1>{new_ver}\g<3>',
    text,
    count=1,
)
if count != 1:
    print("ERROR: Failed to update [workspace.package] version in Cargo.toml", file=sys.stderr)
    sys.exit(1)

with open(path, "w", encoding="utf-8") as f:
    f.write(updated)
PY

    if [[ -f "$ANDROID_GRADLE" ]]; then
        python3 - "$ANDROID_GRADLE" "$new_ver" "$new_code" <<'PY'
import re
import sys

path, new_ver, new_code = sys.argv[1], sys.argv[2], sys.argv[3]
with open(path, "r", encoding="utf-8") as f:
    text = f.read()

text, c1 = re.subn(r'(versionName\s*=\s*")([^"]+)(")', rf'\g<1>{new_ver}\g<3>', text, count=1)
text, c2 = re.subn(r'(versionCode\s*=\s*)(\d+)', rf'\g<1>{new_code}', text, count=1)
if c1 != 1 or c2 != 1:
    print("ERROR: Failed to update versionName/versionCode in android/app/build.gradle.kts", file=sys.stderr)
    sys.exit(1)

with open(path, "w", encoding="utf-8") as f:
    f.write(text)
PY
    fi

    if [[ "$promote_changelog" == "true" ]]; then
        local today
        today="$(date +%Y-%m-%d)"
        python3 - "$CHANGELOG" "$new_ver" "$today" <<'PY'
import re
import sys

path, new_ver, today = sys.argv[1], sys.argv[2], sys.argv[3]
with open(path, "r", encoding="utf-8") as f:
    text = f.read()

if f"## [{new_ver}]" in text:
    print(f"ERROR: CHANGELOG.md already contains ## [{new_ver}]", file=sys.stderr)
    sys.exit(1)

updated, count = re.subn(
    r'^## \[Unreleased\]\s*$',
    f"## [Unreleased]\n\n## [{new_ver}] - {today}",
    text,
    count=1,
    flags=re.MULTILINE,
)
if count != 1:
    print("ERROR: Could not find '## [Unreleased]' in CHANGELOG.md", file=sys.stderr)
    sys.exit(1)

with open(path, "w", encoding="utf-8") as f:
    f.write(updated)
PY
    fi

    export PATH="$HOME/.cargo/bin:$PATH"
    cargo check -p scrubber-core --manifest-path "$CARGO_TOML" >/dev/null

    echo "Updated version to $new_ver (versionCode=$new_code)."
}

if [[ $# -lt 1 ]]; then
    usage
    exit 1
fi

case "$1" in
    --self-test)
        run_self_test
        ;;
    --check)
        shift
        TAG=""
        while [[ $# -gt 0 ]]; do
            case "$1" in
                --tag)
                    TAG="${2:-}"
                    shift 2
                    ;;
                *)
                    echo "Unknown option: $1" >&2
                    usage
                    exit 1
                    ;;
            esac
        done
        run_check "$TAG"
        ;;
    -h|--help)
        usage
        ;;
    *)
        NEW_VER="$1"
        shift
        PROMOTE="false"
        while [[ $# -gt 0 ]]; do
            case "$1" in
                --promote-changelog)
                    PROMOTE="true"
                    shift
                    ;;
                *)
                    echo "Unknown option: $1" >&2
                    usage
                    exit 1
                    ;;
            esac
        done
        run_bump "$NEW_VER" "$PROMOTE"
        ;;
esac
