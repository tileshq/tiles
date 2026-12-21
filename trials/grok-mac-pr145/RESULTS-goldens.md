# PR 145 macOS golden trial (VM1: fonts and goldens)

Clean-room check of [tileshq/tiles PR 145](https://github.com/tileshq/tiles/pull/145) (combo chart) on an Apple Silicon Mac cloud VM.

- Commit tested: `048ebf805fe489d7173149e6727548e50d026eab`
- Branch: `scratch/grok-mac-pr145-goldens`
- Sign-in / paid API keys: none used
- `TILES_BLESS=1`: **not run** (fonts did not match)

## Environment

| Item | Value |
|---|---|
| macOS | 26.6.2 (25G83) |
| Kernel | Darwin 25.6.0, `RELEASE_ARM64_VMAPPLE`, arm64 |
| Machine | Apple Virtual Machine 1 |
| `HOME` | `/Users/lume` |
| Rust | cargo 1.99.1 / rustc 1.99.1 (`rust-toolchain.toml` channel 1.99.1) |
| HEAD verified | `048ebf805fe489d7173149e6727548e50d026eab` |

## Font sha256 table

`crates/tiles-engine/tests/golden-plain/worst-case-macos/fonts.txt` records, for each family and weight, the hex SHA-256 of that typeface's `head` table (`SystemFont.head` in `crates/tiles-engine/src/text.rs`). The values below are the digests the engine loaded on this Mac, which is the comparison the golden test uses.

**Every font differed. 0 of 9 matched.**

| Font | Weight | Recorded in `fonts.txt` | This Mac (`head` SHA-256) | Match |
|---|---|---|---|---|
| PingFang SC | 400 | `2e201ca73ef4928d64f220820a5abe33ca63493120468e9341104e4307a1ff1f` | `45f6f9fb50b6d31a1c65998fa5dc0b5fd70430a092fe4396ac19da39d1a98ed3` | NO |
| PingFang SC | 500 | `27ff9594fd68970d23fb001820a8f42dc63e39143590c0ff40dc28890fb20354` | `45f6f9fb50b6d31a1c65998fa5dc0b5fd70430a092fe4396ac19da39d1a98ed3` | NO |
| PingFang SC | 600 | `e4938d564bd9016f0faf1e3f7928305ddc39ad7e8cdb4dbe746e156ea2ffff23` | `45f6f9fb50b6d31a1c65998fa5dc0b5fd70430a092fe4396ac19da39d1a98ed3` | NO |
| Geeza Pro | 400 | `3de1fdf2292768e76e0941524a31810b47bd9fcf28fd40a69c7036727afab351` | `23b7b9e52a62bcca03fc3020bd1ac8240c8c26683d1dc21bb72d50ab6676e85c` | NO |
| Geeza Pro | 500 | `c0357bd47e132961bf0680513e0f52c1b68f4134efd5319c15d31268e7e6d3a8` | `1d733f86e9ec382833ba44a26e052244c68853f686fcaf51ebb0c6e8ffa76021` | NO |
| Geeza Pro | 600 | `c0357bd47e132961bf0680513e0f52c1b68f4134efd5319c15d31268e7e6d3a8` | `1d733f86e9ec382833ba44a26e052244c68853f686fcaf51ebb0c6e8ffa76021` | NO |
| Apple Color Emoji | 400 | `d894fa3364cc9907f790143211c8d3905cbe124fd9f66514c7d75af7e6d43c74` | `581a994aeefdf8f4a5ff4183a7f360532af9a8c0112034bd9900974b4606ddc4` | NO |
| Apple Color Emoji | 500 | `d894fa3364cc9907f790143211c8d3905cbe124fd9f66514c7d75af7e6d43c74` | `581a994aeefdf8f4a5ff4183a7f360532af9a8c0112034bd9900974b4606ddc4` | NO |
| Apple Color Emoji | 600 | `d894fa3364cc9907f790143211c8d3905cbe124fd9f66514c7d75af7e6d43c74` | `581a994aeefdf8f4a5ff4183a7f360532af9a8c0112034bd9900974b4606ddc4` | NO |

On this Mac the engine resolved PingFang SC 400/500/600 to one face (`head` `45f6f9fb…`), Geeza Pro 500 and 600 to the Bold face (`head` `1d733f86…`), and Apple Color Emoji 400/500/600 to one face (`head` `581a994a…`).

Whole font-file SHA-256 on this Mac (not stored in `fonts.txt`):

| File | SHA-256 |
|---|---|
| `/System/Library/PrivateFrameworks/FontServices.framework/Versions/A/Resources/Reserved/PingFangUI.ttc` | `13b201d63324db59de86956c11c46d1f0ad9ac0aeaa0b9d035c012a794062db7` |
| `/System/Library/Fonts/GeezaPro.ttc` | `5b4309f8d596abee520c0826885a39483a16fb244489d2c313322575df4b04a2` |
| `/System/Library/Fonts/Apple Color Emoji.ttc` | `435ee0b75b26d671e089ddad38640473cc31febc4dbdfae27843a0a000d7ff62` |

## Golden diff results

Command run at `048ebf805fe489d7173149e6727548e50d026eab`:

```
cargo test -p tiles-engine --test golden worst_cases_beyond_inter
```

Result: **1 passed, 0 failed**. The test did **not** compare the macOS baselines. Because this machine's system fonts differ from `fonts.txt`, it printed that worst cases beyond Inter are checked with Inter alone, then returned without drawing `worst-case-macos/` images.

Exact command output (`logs/golden-worst-cases-beyond-inter-exact.log`):

```
running 1 test
test worst_cases_beyond_inter_match_their_macos_baselines ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out; finished in 0.02s
```

The same test with `--nocapture` (`logs/golden-worst-cases-beyond-inter-nocapture.log`) printed the skip reason and this machine's font record (the table above).

**Images that differ:** none were compared. The expected bar-line worst-case diffs (`bar-line-worst-dark.png`, `bar-line-one-row-dark.png`) were not observed on this VM, because the macOS golden path never ran.

`TILES_BLESS=1` was not run. `trials/grok-mac-pr145/blessed/` was not created. No file under `crates/tiles-engine/tests/golden-plain/worst-case-macos/` changed.

## Logs

- `logs/environment.txt`
- `logs/fonts.txt.recorded`
- `logs/font-file-hashes.txt`
- `logs/font-comparison.txt`
- `logs/engine-fonts.txt`
- `logs/fetch-skia.log`
- `logs/golden-worst-cases-beyond-inter.log` (first compile + `--nocapture` run)
- `logs/golden-worst-cases-beyond-inter-exact.log` (exact requested command)
- `logs/golden-worst-cases-beyond-inter-nocapture.log`

## git status

Recorded after the golden run and before committing trial artifacts. Tracked goldens were unchanged. Only untracked `trials/` was present.

```
On branch scratch/grok-mac-pr145-goldens
Untracked files:
  (use "git add <file>..." to include in what will be committed)
	trials/

nothing added to commit but untracked files present (use "git add" to track)
```

HEAD at that point: `048ebf805fe489d7173149e6727548e50d026eab`.

## Verdict

Fonts on this Mac do **not** match `fonts.txt`. Blessing was skipped. The macOS worst-case goldens were not checked and were not rewritten.
