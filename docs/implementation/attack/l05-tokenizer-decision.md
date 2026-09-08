# L05 Japanese lexical boundary decision: ICU4X trial

Status: discovery only, 2026-09-08. This records one isolated local prototype and primary ICU4X documentation. It is neither a HouseCat production build nor a claim of a native/rival acceptance run.

## Decision

**Do not adopt `icu_segmenter` 2.3.0 as the `ja-JP` exact-term boundary implementation.** Its offline word segmentation satisfies the fixture's `猫` token in `猫です。`, but it splits `黒猫` into `黒` and `猫`; a whole-token test would therefore falsely match the standalone glossary term within the compound. The L05 fixture's `japanese-compound-boundary-rejection` must stay unchanged, so ICU4X cannot be the sole implementation of `BoundaryPolicy::LocaleLexicalV1`.

It is also not justified merely for Latin exact boundaries: the prototype correctly emits distinct `API`, `APIs`, `borderland`, and `border` tokens, but the existing local Unicode boundary rule already distinguishes those cases without adding ICU4X data. Keep Japanese exact recognition blocked pending an evaluated, version-pinned on-device morphological lexer/lexicon. Do not replace it with a browser tokenizer or a character/script heuristic and call that lexical segmentation.

## Primary evidence

The `icu_segmenter` 2.3.0 package describes itself as Unicode text segmentation, declares MSRV 1.88 and the Unicode-3.0 license in its published manifest. Its default features are `compiled_data` and `auto`. The primary [`WordSegmenter` documentation](https://docs.rs/icu_segmenter/2.3.0/icu_segmenter/struct.WordSegmenter.html) says it implements UAX #29 word boundaries and advises a content locale where one is available. Its [`new_auto` documentation](https://docs.rs/icu_segmenter/2.3.0/icu_segmenter/struct.WordSegmenter.html#method.new_auto) says the compiled-data constructor selects LSTM where available and a dictionary for Japanese/Chinese. The package's [`Cargo.toml`](https://github.com/unicode-org/icu4x/blob/a14f2dad852be26bad277ae704abf27a15cbfed1/components/segmenter/Cargo.toml) and [`WordSegmenter` source](https://github.com/unicode-org/icu4x/blob/a14f2dad852be26bad277ae704abf27a15cbfed1/components/segmenter/src/word.rs) at the crate's recorded source revision expose the same feature/data model. ICU4X's [workspace manifest](https://github.com/unicode-org/icu4x/blob/a14f2dad852be26bad277ae704abf27a15cbfed1/Cargo.toml) records `rust-version = "1.88"` and `license = "Unicode-3.0"` for that release revision.

The local Cargo-resolved package was exactly `icu_segmenter 2.3.0`; `Cargo.lock` selected `icu_segmenter_data 2.3.0`, `icu_locale_fallback 2.3.0`, `icu_locale_fallback_data 2.3.0`, and `icu_provider 2.3.1`. `cargo info icu_segmenter@2.3.0` reported the same MSRV, license, repository, and default feature set. This is primary package metadata, not an inference from a third-party comparison.

## Isolated prototype

The scratch project is outside every worktree at `B:\housecat\artifacts\attack\l05-tokenizer`, with its own `CARGO_TARGET_DIR=B:\housecat\artifacts\attack\l05-tokenizer\target`. Its manifest pins `icu_segmenter = "=2.3.0"`; it calls:

```rust
WordSegmenter::new_auto(WordBreakInvariantOptions::default()).segment_str(input)
```

One release build/run used:

```powershell
$env:CARGO_TARGET_DIR='B:\housecat\artifacts\attack\l05-tokenizer\target'
cargo run --release
```

It compiled only the scratch package and its dependencies, then produced these byte-offset breakpoints and contiguous slices:

| Input / contract concern | Actual `segment_str` output | Result |
| --- | --- | --- |
| `猫です。` / standalone Japanese noun before copula | `[0, 3, 9, 12]` → `猫`, `です`, `。` | Supports the required `猫` hit. |
| `黒猫です。` / compound rejection | `[0, 3, 6, 12, 15]` → `黒`, `猫`, `です`, `。` | Fails the required rejection: `猫` is a whole ICU4X token. |
| `Use the API, not APIs.` / case-sensitive abbreviation boundary | `[0, 3, 4, 7, 8, 11, 12, 13, 16, 17, 21, 22]` → `Use`, space, `the`, space, `API`, comma, space, `not`, space, `APIs`, period | `API` and `APIs` are distinct tokens. This does not itself apply HouseCat's case-sensitivity policy. |
| `The borderland has a border.` / Latin longer word | `[0, 3, 4, 14, 15, 18, 19, 20, 21, 27, 28]` → `The`, space, `borderland`, space, `has`, space, `a`, space, `border`, period | Supports rejecting `border` inside `borderland`. |
| `Café fermé` / U+0301 combining sequence | `[0, 6, 7, 13]` → `Café`, space, `fermé` | Does not break between the base `e` and U+0301. It does not implement the contract's NFC/case-fold span remapping. |
| `猫、犬。` / CJK punctuation | `[0, 3, 6, 9, 12]` → `猫`, `、`, `犬`, `。` | CJK punctuation is separated as its own slice. |

The iterator's offsets were directly used to slice UTF-8 Rust strings. They are byte offsets in this experiment, consistent with the L05 native span contract. This is a prototype observation, not a guarantee that every ICU4X release or custom provider preserves those results.

## Offline data and cost

`new_auto` uses compiled data: no provider path, remote service, or runtime download was configured by the prototype. The primary documentation describes compiled data for Japanese/Chinese dictionary behavior, and the package default enables `compiled_data`; this supports local/offline use after the application is built. This trial did not capture network traffic, so it does not certify the whole desktop runtime's network behavior.

Measured local package and build artifacts on this Windows release build are below. They are exact artifact sizes, **not** the incremental size of a HouseCat release: link-time optimization, other dependencies, target architecture, and packaging can change the final delta.

| Artifact | Bytes |
| --- | ---: |
| `icu_segmenter-2.3.0.crate` download | 4,216,403 |
| `icu_segmenter_data-2.3.0.crate` download | 3,433,531 |
| `icu_locale_fallback-2.3.0.crate` download | 16,436 |
| `icu_locale_fallback_data-2.3.0.crate` download | 6,784 |
| unpacked `icu_segmenter_data` data directory | 12,299,221 |
| dictionary-auto data input | 5,247,831 |
| dictionary-extended data input | 5,549,397 |
| LSTM-auto data input | 875,009 |
| release `libicu_segmenter_data` rlib | 12,362,112 |
| release `libicu_segmenter` rlib | 9,639,982 |
| scratch release executable | 2,530,816 |

The `auto` feature includes LSTM support, while the documented Japanese path is dictionary based. A later implementation should benchmark a narrower feature/provider configuration before accepting this footprint; this trial did not build a second configuration.

## Compatibility and remaining tradeoffs

`crates/housecat-core/Cargo.toml` declares Rust 1.88.0, so ICU4X 2.3.0's stated MSRV 1.88 meets that core crate's declared floor. `crates/housecat-headless/Cargo.toml` still declares Rust 1.77; L00 must reconcile that workspace policy before adding a core dependency with MSRV 1.88. HouseCat is AGPL-3.0-or-later while ICU4X is Unicode-3.0; legal review must confirm distribution notices and data-license treatment before a dependency decision.

The remaining technical choice is an on-device Japanese morphological lexer/lexicon whose segmentation keeps `猫` separate from `です` and keeps `黒猫` together. It must have a pinned lexicon/data version, declared distribution license, reproducible offline package size, source/target UTF-8 span behavior, and tests for the existing L05 fixtures plus ambiguity, mixed-script, inflection, and punctuation cases. A lexical analyzer also introduces dictionary update/versioning and domain-vocabulary tradeoffs; ICU4X's observed boundary result shows why generic word segmentation cannot stand in for that evaluation.
