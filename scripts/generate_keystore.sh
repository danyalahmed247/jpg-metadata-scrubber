#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
KEYSTORE_PATH="${1:-$ROOT_DIR/jpgscrubber-release.jks}"
KEY_ALIAS="${2:-jpgscrubber}"
VALIDITY_DAYS=10000
KEY_SIZE=4096

if ! command -v keytool >/dev/null 2>&1; then
    echo "ERROR: 'keytool' not found. Install OpenJDK 21 (e.g., openjdk-21-jdk-headless)." >&2
    exit 1
fi

if [[ -e "$KEYSTORE_PATH" ]]; then
    echo "ERROR: Keystore already exists at: $KEYSTORE_PATH" >&2
    echo "Refusing to overwrite an existing signing key." >&2
    exit 1
fi

mkdir -p "$(dirname "$KEYSTORE_PATH")"

echo "=== Generating 4096-bit RSA Android release keystore ==="
echo "Output path : $KEYSTORE_PATH"
echo "Key alias   : $KEY_ALIAS"
echo "Validity    : $VALIDITY_DAYS days (~27 years)"
echo ""
echo "IMPORTANT: Store the keystore file and passwords safely offline."
echo "           If lost, future APK builds cannot upgrade existing installs in place."
echo ""

keytool -genkeypair \
    -v \
    -storetype JKS \
    -keystore "$KEYSTORE_PATH" \
    -alias "$KEY_ALIAS" \
    -keyalg RSA \
    -keysize "$KEY_SIZE" \
    -validity "$VALIDITY_DAYS"

chmod 600 "$KEYSTORE_PATH"

cat <<EOF

=== Keystore generated successfully ===
File: $KEYSTORE_PATH
Note: *.jks is git-ignored. NEVER commit this file to Git.

Next steps for GitHub Actions automated signed releases:
1. Back up $KEYSTORE_PATH and its passwords in a password manager / offline vault.
2. Base64-encode the keystore:
     base64 -w0 "$KEYSTORE_PATH"
3. Add these 4 GitHub Repository Secrets (Settings -> Secrets and variables -> Actions):
     ANDROID_KEYSTORE_BASE64    -> output of the base64 command above
     ANDROID_KEYSTORE_PASSWORD  -> keystore password you entered
     ANDROID_KEY_ALIAS          -> $KEY_ALIAS
     ANDROID_KEY_PASSWORD       -> key password you entered

Local signed release build example:
  export ANDROID_KEYSTORE_PATH="$KEYSTORE_PATH"
  export ANDROID_KEYSTORE_PASSWORD="<your-store-password>"
  export ANDROID_KEY_ALIAS="$KEY_ALIAS"
  export ANDROID_KEY_PASSWORD="<your-key-password>"
  ./scripts/build_android.sh --release --require-signing
EOF
