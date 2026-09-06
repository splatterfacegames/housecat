# Platform acceptance matrix

Status as of 2026-09-06: proposed MATCH_PLAN profiles, not certified platforms.

| Profile | Required evidence | Current status |
|---|---|---|
| Windows x64, 8 logical cores / 16 GB / NVMe benchmark profile | Actual OS/build, CPU/RAM/disk, release installer, WebView runtime, native IME/accessibility/offline/recovery trials | Development commands available; profile match and native acceptance unverified |
| Apple Silicon macOS, 16 GB benchmark profile | Actual supported OS versions, signed/notarized installer, native input/accessibility/offline/recovery trials | Unverified |
| Linux x64, 8 logical cores / 16 GB / NVMe benchmark profile | Supported distribution/runtime versions, native installer, input/accessibility/offline/recovery trials | Unverified |
| On-premises server, 8 cores / 32 GB / controlled LAN | Actual host/network, 2–5 users and 25-user stress, permissions/conflicts/restore | Service not implemented; unverified |

Record observed environment separately from target profiles. Do not claim support
for an OS merely because the toolchain can compile a target. Actual release minimum
versions and hardware must be established in A2/H1 with native test results.
