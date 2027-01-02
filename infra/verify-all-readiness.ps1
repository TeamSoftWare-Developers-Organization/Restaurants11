$ErrorActionPreference = "Stop"

function Invoke-Checked {
    param([scriptblock]$Cmd)
    & $Cmd
    if ($LASTEXITCODE -ne 0) {
        exit $LASTEXITCODE
    }
}

Write-Host "=== 1. Tauri v2 Rust Core + Field Integration Tests ===" -ForegroundColor Cyan
Invoke-Checked { cargo test --manifest-path "restaurant-frontend\src-tauri\Cargo.toml" }

Write-Host "=== 2. Webhook Dispatcher Tests (#16) ===" -ForegroundColor Cyan
Invoke-Checked { cargo test --manifest-path "services\webhook-dispatcher\Cargo.toml" }

Write-Host "=== 3. Delivery Notifier (FCM + Stream) Tests (#21) ===" -ForegroundColor Cyan
Invoke-Checked { cargo test --manifest-path "services\delivery-notifier\Cargo.toml" }

Write-Host "=== 4. Frontend TypeScript Check (#25) ===" -ForegroundColor Cyan
Push-Location "restaurant-frontend"
try {
    Invoke-Checked { npx tsc --noEmit }
} finally {
    Pop-Location
}

Write-Host "=== ALL LOCAL VERIFICATION GATES PASSED ===" -ForegroundColor Green
