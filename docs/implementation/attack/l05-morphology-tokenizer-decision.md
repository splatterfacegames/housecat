# L05 Japanese lexical boundary decision: Lindera UniDic trial

Status: discovery only, 2026-09-08. This records isolated local prototypes. It does not add a HouseCat dependency or alter the L05 fixture.

## Recommendation

**Conditional candidate: `lindera = 6.0.0` with `embed-unidic`, `embedded://unidic`, and `Mode::Normal`, for `ja-JP` exact-term boundaries only.** It is the first evaluated on-device morphological lexer/lexicon that satisfies the frozen distinction: `猫` is a token before `です`, while `黒猫` is one token. Approval must explicitly accept its roughly 200 MB embedded release footprint and UniDic redistribution notice.

Do not apply this tokenization to Latin exact matching, normalization, or inflectional/lemma matching. The observed lexer splits `API` into individual Latin letters, keeps a decomposed combining accent separate from `Cafe`, and splits `走りました` into three surface tokens. L05's existing UTF-8 source-span and NFC comparison contracts remain separate layers.

## Version, data, and API pin

The scratch project at `B:\housecat\artifacts\attack\l05-morphology-unidic` has its own workspace and target directory. Its manifest pins:

```toml
lindera = { version = "=6.0.0", features = ["embed-unidic"] }
```

The resolved `Cargo.lock` pins `lindera`, `lindera-dictionary`, and `lindera-unidic` to 6.0.0. The registry source records revision `682450257821200a567eaf472145ebecd442ec34`. The primary [`lindera-unidic` build script](https://github.com/lindera/lindera/blob/682450257821200a567eaf472145ebecd442ec34/lindera-unidic/build.rs) pins data package `unidic-mecab-2.1.2.tar.gz`, URL `https://Lindera.dev/unidic-mecab-2.1.2.tar.gz`, and MD5 `f4502a563e1da44747f61dcd2b269e35`; the downloaded local archive was 140,515,741 bytes and had that MD5. The API uses:

```rust
let dictionary = load_dictionary("embedded://unidic")?;
let segmenter = Segmenter::new(Mode::Normal, dictionary, None);
let tokens = segmenter.segment(Cow::Borrowed(input))?;
```

`Token::byte_start` and `byte_end` are public original-text byte positions in the primary [`Token` source](https://github.com/lindera/lindera/blob/682450257821200a567eaf472145ebecd442ec34/lindera/src/token.rs). The experiment directly sliced Rust UTF-8 strings with those reported offsets; it did not translate normalized text positions.

`lindera` 6.0.0 and `lindera-unidic` 6.0.0 declare MIT and Rust 1.88. HouseCat core declares Rust 1.88.0, but `housecat-headless` declares 1.77, so L00 needs a workspace-MSRV decision before adoption.

## Observed prototype output

After a completed local build, this offline repeat was run without changing the scratch manifest or touching a HouseCat manifest:

```powershell
$env:CARGO_TARGET_DIR='B:\housecat\artifacts\attack\l05-morphology-unidic\target'
cargo run --release --offline
```

| Input | Actual tokens (`[original UTF-8 byte start..end: surface]`) | Contract implication |
| --- | --- | --- |
| `猫です。` | `[0..3:猫][3..9:です][9..12:。]` | Accepts the frozen standalone `猫` hit. |
| `黒猫です。` | `[0..6:黒猫][6..12:です][12..15:。]` | Rejects the frozen `猫`-within-`黒猫` hit. |
| `猫、犬。` | `[0..3:猫][3..6:、][6..9:犬][9..12:。]` | Separates CJK punctuation. |
| `猫APIを使う。` | `[0..3:猫][3..4:A][4..5:P][5..6:I][6..9:を][9..15:使う][15..18:。]` | Do not use this lexer for Latin-abbreviation boundary rules. |
| `走りました。` | `[0..6:走り][6..12:まし][12..15:た][15..18:。]` | Token equality is not inflection/lemma matching. |
| `Caféと猫。` (`e` + U+0301) | `[0..4:Cafe][4..6:U+0301][6..9:と][9..12:猫][12..15:。]` | Offsets preserve original bytes; normalization matching/remapping remains separate. |

The working source is `B:\housecat\artifacts\attack\l05-morphology-unidic\src\main.rs`. It prints `token.byte_start`, `token.byte_end`, and `token.surface` for every row above.

## Why UniDic, and why the other evaluated dictionary was rejected

The first plausible candidate was the same Lindera 6.0.0 API with embedded IPADIC. Its observed output for `黒猫です。` was `[0..3:黒][3..6:猫][6..12:です][12..15:。]`. A whole-token check would therefore falsely admit `猫`; IPADIC is rejected for this frozen contract. The UniDic result above required no script or whitespace heuristic.

This choice addresses only the two lexical-boundary semantics that were observed. Dictionary segmentation is still data/version dependent; new Japanese term classes require fixture-driven evaluation before extending the policy.

## Deployment, cost, and notices

The completed build embeds nine generated UniDic files totalling **199,312,990 bytes**. The scratch Windows release executable measured **199,969,792 bytes**. These are measured artifacts, not a guaranteed incremental HouseCat package cost; target architecture, linker behavior, and existing dependencies can change the final package delta.

The embedded application has no dictionary download path at runtime in this API call. A clean source build is not independently offline: the package build script fetches the pinned archive unless the build input/cache is supplied. The successful `--offline` command above only proves reproducibility after the archive and Cargo dependencies were already cached. A real offline release procedure must vendor the exact archive or extracted dictionary input, verify the pinned digest, and build from a locked dependency cache; a prebuilt signed artifact is another release-engineering option. MD5 is the checksum used by the upstream build script, not a modern provenance guarantee.

The primary [`lindera-unidic` NOTICE](https://github.com/lindera/lindera/blob/682450257821200a567eaf472145ebecd442ec34/lindera-unidic/NOTICE.txt) identifies the UniDic Consortium data as `unidic-mecab-2.1.2` and permits source/binary redistribution subject to retaining or reproducing its copyright, conditions, and disclaimer. If this candidate ships, include that notice in the binary distribution materials. This records the explicit redistribution condition; it does not request any additional permission.

## Decision boundary

Do not add the dependency until L00 approves the `ja-JP` locale scope, `Mode::Normal` and UniDic data pin, source UTF-8 span behavior, fixture coverage, package-cost budget, offline build inputs, and notice handling. ICU4X's rejection remains limited to its failure on this Japanese lexical contract; it does not block terminology QA generally.
