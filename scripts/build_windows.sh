#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

export PATH="$HOME/.cargo/bin:$PATH"

echo "=== [1/4] Running native Linux test suite (scrubber-core + scrubber-cli) ==="
cargo test -p scrubber-core -p scrubber-cli

echo "=== [2/4] Cross-compiling Windows x86_64 release binaries ==="
cargo build --release --target x86_64-pc-windows-gnu -p scrubber-gui -p scrubber-cli

echo "=== [3/4] Packaging executables into dist/ ==="
mkdir -p "$ROOT_DIR/dist"
cp "$ROOT_DIR/target/x86_64-pc-windows-gnu/release/jpg-scrubber.exe" "$ROOT_DIR/dist/jpg-scrubber.exe"
cp "$ROOT_DIR/target/x86_64-pc-windows-gnu/release/jpg-scrubber-cli.exe" "$ROOT_DIR/dist/jpg-scrubber-cli.exe"

echo "=== [4/4] Verifying PE32+ headers, DLL imports, sizes, and SHA-256 ==="
OBJDUMP_BIN="x86_64-w64-mingw32-objdump"
if ! command -v "$OBJDUMP_BIN" >/dev/null 2>&1; then
    OBJDUMP_BIN="objdump"
fi

for exe in "$ROOT_DIR/dist/jpg-scrubber.exe" "$ROOT_DIR/dist/jpg-scrubber-cli.exe"; do
    echo ""
    echo "--- $(basename "$exe") ---"
    file "$exe"
    ls -lh "$exe"
    sha256sum "$exe"
    echo "Imported DLLs:"
    dlls="$("$OBJDUMP_BIN" -p "$exe" | grep "DLL Name:" | awk '{print $3}' | sort -u)"
    echo "$dlls" | sed 's/^/  - /'

    if echo "$dlls" | grep -qiE 'libgcc|libstdc\+\+|libwinpthread'; then
        echo "ERROR: Non-system MinGW runtime DLL detected in $exe!" >&2
        exit 1
    fi
done

gui_file="$(file "$ROOT_DIR/dist/jpg-scrubber.exe")"
cli_file="$(file "$ROOT_DIR/dist/jpg-scrubber-cli.exe")"

for check in "PE32\+ executable" "MS Windows" "x86-64" "\(GUI\)"; do
    echo "$gui_file" | grep -qE "$check" || {
        echo "ERROR: Unexpected file output for jpg-scrubber.exe: $gui_file" >&2
        exit 1
    }
done
for check in "PE32\+ executable" "MS Windows" "x86-64" "\(console\)"; do
    echo "$cli_file" | grep -qE "$check" || {
        echo "ERROR: Unexpected file output for jpg-scrubber-cli.exe: $cli_file" >&2
        exit 1
    }
done

(
    cd "$ROOT_DIR/dist"
    sha256sum jpg-scrubber.exe jpg-scrubber-cli.exe > SHA256SUMS.txt
)

echo ""
echo "SUCCESS: Portable Windows binaries ready in $ROOT_DIR/dist/"
