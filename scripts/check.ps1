# RUSTibites integration gate.
#
# Run before declaring a milestone or merging a subsystem:
#   powershell -ExecutionPolicy Bypass -File scripts\check.ps1
#
# Pass -WithParity to also run local suites that require `testdata/` (non-CI):
#   powershell -ExecutionPolicy Bypass -File scripts\check.ps1 -WithParity
#
# The default commands match `.github/workflows/ci.yml` (ARCHITECTURE §12).

param(
    [switch]$WithParity
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

Write-Host "== cargo fmt --check ==" -ForegroundColor Cyan
cargo fmt --all -- --check
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "== cargo clippy (deny warnings) ==" -ForegroundColor Cyan
cargo clippy --locked --workspace --all-targets -- -D warnings
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "== reference constants (SPEC-039 D1, warning only) ==" -ForegroundColor Cyan
& (Join-Path $PSScriptRoot "reference_constants.ps1")

Write-Host "== cargo test ==" -ForegroundColor Cyan
cargo test --locked --workspace
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

if ($WithParity) {
    Write-Host "== local parity suites (-WithParity) ==" -ForegroundColor Cyan
    $testdata = Join-Path $root "testdata"
    if (-not (Test-Path $testdata)) {
        Write-Error "testdata/ directory not found at '$testdata'. -WithParity requires local game fixtures (see docs/TESTING_POLICY.md)."
        exit 1
    }

    Write-Host "-- bibites-io real-data & round-trip tests --" -ForegroundColor DarkCyan
    cargo test --locked -p bibites-io `
        --test bundle_i3 `
        --test world_i4a `
        --test save_coverage `
        --test robustness `
        --test settings_audit `
        --test template_compat `
        --test template_feeding `
        -- --nocapture
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Write-Host "-- bibites-cli parity & capture tests --" -ForegroundColor DarkCyan
    cargo test --locked -p bibites-cli -- --nocapture
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

exit 0
