# Release Process

Releases are automated in [`.github/workflows/release.yml`](../.github/workflows/release.yml) for Windows, macOS, and Linux whenever:

- A version tag (`v*`, e.g. `v0.1.0`) is pushed,
- Changes are pushed to the `release` branch, or
- A maintainer triggers **Actions -> Release -> Run workflow**.

## Produced Artifacts

| Platform | Artifacts |
| :--- | :--- |
| **Windows** (`x64`, `arm64`) | WiX v5 installer (`.msi`) and portable archive (`.zip`) with `drawcraft.exe` + `drawcraft-cli.exe` |
| **macOS** (Universal `x86_64` + `arm64`) | Signed/ad-hoc `.dmg` + `.tar.gz` (`.app` bundle + CLI) + CLI `.zip` |
| **Linux** (`x86_64`, `aarch64`) | `.deb` package, `.rpm` package, `.AppImage`, and portable `.tar.gz` |
| **Checksums** | `SHA256SUMS.txt` covering every downloadable archive |

## Optional Signing Secrets

The release workflow works cleanly out of the box without paid signing certificates (ad-hoc signing on macOS, unsigned `.msi` on Windows). If you add secrets in GitHub repository settings:

- macOS: `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID`
