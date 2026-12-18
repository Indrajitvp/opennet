#!/usr/bin/env bash
# Sign an aligned APK (from tools/android-release.sh) and check it.
#
#   tools/android-sign.sh dist/opennet-v1.1.0-arm64.apk
#
# Uses the release key from KEYSTORE_B64 / KEYSTORE_PASSWORD / KEY_ALIAS /
# KEY_PASSWORD (release.yml passes the ANDROID_* secrets; KEY_PASSWORD defaults
# to KEYSTORE_PASSWORD, as in a PKCS12 keystore). Without them it
# signs with a throwaway debug key made on this machine and warns: phones
# must then uninstall the previous version before installing this one.
# Fails if the APK is debuggable.
set -euo pipefail

die() { echo "android-sign: $*" >&2; exit 1; }
apk="${1:-}"
[[ -f "$apk" ]] || die "usage: tools/android-sign.sh <aligned.apk>"
[[ -n "${ANDROID_HOME:-}" ]] || die "ANDROID_HOME is not set"
tools=$(ls -d "$ANDROID_HOME"/build-tools/* | sort -V | tail -1)

if [[ -n "${KEYSTORE_B64:-}" ]]; then
    # A PKCS12 keystore has one password: the key's is the store's unless set.
    export KEY_PASSWORD="${KEY_PASSWORD:-${KEYSTORE_PASSWORD:-}}"
    ks=$(mktemp)
    trap 'rm -f "$ks"' EXIT
    echo "$KEYSTORE_B64" | base64 -d > "$ks"
    "$tools/apksigner" sign --ks "$ks" --ks-pass env:KEYSTORE_PASSWORD \
        --ks-key-alias "$KEY_ALIAS" --key-pass env:KEY_PASSWORD "$apk"
else
    if [[ ! -f "$HOME/.android/debug.keystore" ]]; then
        mkdir -p "$HOME/.android"
        keytool -genkeypair -keystore "$HOME/.android/debug.keystore" -storepass android \
            -alias androiddebugkey -keypass android -keyalg RSA -keysize 2048 -validity 10000 \
            -dname "CN=Android Debug,O=Android,C=US" >/dev/null 2>&1
    fi
    echo "::warning::ANDROID_KEYSTORE_BASE64 is not set: $apk is signed with this runner's throwaway debug key, so phones must uninstall the previous version before installing this one. See docs/releasing.md."
    "$tools/apksigner" sign --ks "$HOME/.android/debug.keystore" --ks-pass pass:android \
        --ks-key-alias androiddebugkey --key-pass pass:android "$apk"
fi

"$tools/apksigner" verify --print-certs "$apk" | head -3
"$tools/aapt2" dump badging "$apk" > /tmp/badging.txt
head -1 /tmp/badging.txt
grep -E "^(application-label|application-icon-160):" /tmp/badging.txt || true
if grep -q "^application-debuggable" /tmp/badging.txt; then
    die "$apk is debuggable"
fi
