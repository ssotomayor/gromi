# Client dependencies

What the client's dependency tree is shaped by, and how to check it again.
Upgrade results and measurements belong in the PR that made them.

## Trims

| Change | Preserved behavior |
|---|---|
| `vendor/dioxus-desktop/PATCHES.md` | PNG/JPEG/GIF/WebP, Windows clipboard BMP, PNG/ICO icons, transparent windows, Tokio |
| Explicit Dioxus features | Launch, UI, signals/hooks, document, assets, warnings, CLI configuration |
| App-owned logging | Existing log file, panic reports and Diagnostics panel |
| `--features devtools` | Dioxus hot reload and developer tools |
| Workspace LiveKit API | Server/coordinator token minting and SFU administration; client grant tests |
| WebRTC build-helper pin in build dependencies | Exact SDK-compatible version without compiling the helper as a runtime library |
| `winresource` build dependency | Embeds Windows executable identity and icon; no runtime dependency |

Remaining Reqwest, Tokio-Tungstenite, Rand and Windows versions are constrained
by upstream SDKs/frameworks or incompatible APIs. No forced version overrides.

```sh
cargo tree -p gromi --locked --target x86_64-pc-windows-msvc -e normal,build --prefix none --format '{p}'
cargo tree -p gromi --locked --target aarch64-apple-darwin -e normal,build --prefix none --format '{p}'
cargo tree -p gromi --locked --target x86_64-pc-windows-msvc -e features -i image
```

Deduplicate package/version pairs and exclude `gromi`. Feature checks use
default builds; `--all-features` deliberately enables developer tools.
`Cargo.lock` covers optional features, other platforms and tests, so its entry
count is not the client build count.

## Browser media SDK

Both bundled files are the official
[`livekit-client` npm package](https://registry.npmjs.org/livekit-client/-/livekit-client-2.22.4.tgz),
2.22.4, unmodified. `e2ee-worker-shim.js` is separate and applied by `AppHead`.

| Artifact | SHA-256 of upstream bytes |
|---|---|
| `client/assets/livekit-client.umd.js` | `c7635b98785139085e0c30105404af894551d0870e19f06f64951f809812bd4a` |
| `client/assets/livekit-client.e2ee.worker.js` | `dc707d8e2b2174a92f3f8152e64a29d23cc9817a30f7169697f0a546999999cc` |

`node client/tests/e2ee_worker.cjs` runs the bundled worker with the shim, real
WebCrypto and synthetic Opus/H.264 frames: encrypted roundtrips, key-before-enable
ordering and key isolation. `LIVEKIT_REFERENCE_WORKER=<previous worker file>`
adds old/new checks in both directions. It checks encrypted bytes, not decoding
or playback; the screen/camera/audio bridge suites are still required.

## Native media SDK

`livekit`, `webrtc-sys` and `webrtc-sys-build` are vendored from crates.io
at one upstream revision, with local changes in each crate's `PATCHES.md`;
`libwebrtc` and the `livekit-*` crates follow that SDK's manifest. Linux's C++ bridge must share the WebRTC artifact's hermetic
libc++ ABI: CI and the devcontainer install Clang 21 through
`scripts/install-webrtc-toolchain.sh` with `CC=clang-21`, `CXX=clang++-21`.

Encoder check against a real decoder (Windows, NVIDIA):

```sh
GROMI_TEST_REQUIRE_NVENC=1 GROMI_TEST_NVENC_RATES=1 GROMI_TEST_NVENC_1440P60=1 GROMI_TEST_MEDIA_LOG=warn \
  cargo test -p gromi native_screen_codecs_reach_a_real_decoder -- --ignored --nocapture
```

The rate assertion checks that allocation reaches the budget during the run;
congestion control may lower the final allocation even on loopback.
