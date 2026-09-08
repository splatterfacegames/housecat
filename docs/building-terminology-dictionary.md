# Preparing the local terminology dictionary

HouseCat's Japanese terminology recognizer uses Lindera `6.0.0` with embedded UniDic `2.1.2`. The dictionary archive is approximately 140 MB and is expanded/compiled by Lindera during the Cargo build; the resulting application-size impact observed in the isolated experiment was about 200 MB. There is no runtime dictionary download and this script installs no Cargo dependencies or hooks.

## Seed the archive

Use an empty, dedicated, absolute Windows cache directory. The script accepts native drive-letter paths and writes exactly:

```text
<cache>\6.0.0-fmt2\unidic-mecab-2.1.2.tar.gz
```

By default it only verifies an existing archive and makes no network request:

```powershell
pwsh -File scripts\prepare-terminology-dictionary.ps1 -CacheDirectory B:\housecat-cache\lindera
```

To obtain the pinned Lindera primary archive deliberately, pass `-Download`:

```powershell
pwsh -File scripts\prepare-terminology-dictionary.ps1 -CacheDirectory B:\housecat-cache\lindera -Download
```

The archive must be exactly `140515741` bytes with SHA-256 `24ac75fe4e44d973b55e65847c35fa4aec2db7a41a07b49ca125146db9fc1189`. The script rejects a directory, reparse point, wrong-size file, or wrong hash and never overwrites an existing archive. A download is staged beside the destination, checked, then moved without replacement. This makes a corrupted cache or concurrent seeder an explicit error.

For this checkout, an already verified scratch artifact may be used as a source for a local copy or hard link; do not place it in the repository:

```text
B:\housecat\artifacts\attack\l05-morphology-unidic\target\release\build\lindera-unidic-572e68909b556cfe\out\unidic-mecab-2.1.2.tar.gz
```

## Build offline after seeding

The Lindera build script reads `LINDERA_BUILD_DICTIONARY_CACHE_DIR`; set it to the same cache root, not the version subdirectory:

```powershell
$env:LINDERA_BUILD_DICTIONARY_CACHE_DIR = 'B:\housecat-cache\lindera'
cargo build --locked --offline
```

This script alone does not make a build offline. Cargo still needs the pinned crate sources and package archives in its own source/cache directories, plus the normal compiler/toolchain. Lindera `6.0.0` subsequently checks its upstream MD5 (`f4502a563e1da44747f61dcd2b269e35`); HouseCat's provisioning check intentionally uses SHA-256 and byte count first.

## Provenance and notices

The exact primary URL, archive name, and upstream MD5 are from `lindera-unidic 6.0.0` `build.rs`, available in the cached Cargo source at `C:\Users\jetha\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\lindera-unidic-6.0.0\build.rs`. Lindera's cache-key construction is in `lindera-dictionary 6.0.0` `src/assets.rs`; its key is package version plus dictionary format version, yielding `6.0.0-fmt2`.

The required notices are preserved in [the UniDic notice](licenses/terminology-unidic-notice.txt), [the Lindera MIT notice](licenses/terminology-lindera-mit.txt), and [the ICU4X Unicode notice](licenses/terminology-icu4x-unicode-3.0.txt). UniDic's notice identifies the original `unidic-mecab-2.1.2_src` source; Lindera's published crate metadata declares MIT; ICU4X `2.3.0` crates used for case mapping, normalization, and properties declare Unicode-3.0.

This records build-input provenance only. It does not certify installer size, a full offline Cargo build, native application behavior, or Japanese recognition acceptance.
