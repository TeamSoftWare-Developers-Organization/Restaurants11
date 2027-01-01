#!/usr/bin/env bash
set -euo pipefail

# سكربت بناء إصدار محصّن (Obfuscated + Split Debug Info) لتطبيقَي driver_app و staff_app
# المتغيرات المطلوبة:
#   API_BASE_URL              (يجب أن يبدأ بـ https://)
#   SSL_PIN_ALLOWED_HOST      (اسم النطاق المطابق تماماً)
#   SSL_PINS_SHA256           (بصمتان على الأقل مفصولتان بفاصلة: نشطة,احتياطية)
#   RASP_ANDROID_PACKAGE_NAME (معرّف حزمة Android)
#   RASP_SIGNING_CERT_HASHES  (بصمة شهادة توقيع Android بـ Base64)

required_vars=(
  API_BASE_URL
  SSL_PIN_ALLOWED_HOST
  SSL_PINS_SHA256
  RASP_ANDROID_PACKAGE_NAME
  RASP_SIGNING_CERT_HASHES
)

for var in "${required_vars[@]}"; do
  if [[ -z "${!var:-}" ]]; then
    echo "ERROR: Required environment variable '$var' is missing." >&2
    exit 1
  fi
done

if [[ "${API_BASE_URL}" != https://* ]]; then
  echo "ERROR: API_BASE_URL must use https:// for release builds." >&2
  exit 1
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
OUT_DIR="${OUT_DIR:-${ROOT_DIR}/release_artifacts}"
mkdir -p "${OUT_DIR}/symbols/driver_app" "${OUT_DIR}/symbols/staff_app"

COMMON_DEFINES=(
  "--dart-define=APP_ENV=prod"
  "--dart-define=API_BASE_URL=${API_BASE_URL}"
  "--dart-define=SSL_PINNING_ENABLED=true"
  "--dart-define=SSL_PIN_ALLOWED_HOST=${SSL_PIN_ALLOWED_HOST}"
  "--dart-define=SSL_PINS_SHA256=${SSL_PINS_SHA256}"
  "--dart-define=RASP_ENABLED=true"
  "--dart-define=RASP_ANDROID_PACKAGE_NAME=${RASP_ANDROID_PACKAGE_NAME}"
  "--dart-define=RASP_SIGNING_CERT_HASHES=${RASP_SIGNING_CERT_HASHES}"
  "--dart-define=RASP_ALLOW_SIDELOAD=${RASP_ALLOW_SIDELOAD:-true}"
)

for app in driver_app staff_app; do
  echo "=== Building hardened release APK for ${app} ==="
  (
    cd "${ROOT_DIR}/apps/${app}"
    flutter pub get
    flutter build apk --release \
      --obfuscate \
      --split-debug-info="${OUT_DIR}/symbols/${app}" \
      "${COMMON_DEFINES[@]}"
  )
done

echo ""
echo "Done. IMPORTANT: Archive ${OUT_DIR}/symbols/ OUTSIDE Git for crash symbolication."
