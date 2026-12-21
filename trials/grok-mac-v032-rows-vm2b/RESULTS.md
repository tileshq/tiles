# Tiles v0.3.2 macOS cloud test VM2b — Row 74 Omni set-key (corrected spec)

- Repo: https://github.com/tileshq/tiles
- SHA: `00126bb009f297ed59c68fbef5e5876f22bb2e4c`
- Binary: already-built `target/release/tiles` from that SHA; `tiles --version` printed `tiles 0.0.0 (intent schema 1)`
- Branch: `scratch/grok-mac-v032-rows-vm2b`
- No sign-in, no real keys, stills only
- Dummy key typed at the set-key prompt: `made-up-not-real` (not a real Omni key)

A scratch `HOME` with no Keychain files made macOS show **Keychain Not Found** (`A keychain cannot be found to store "url".`). That dialog was cancelled. The recorded run used a fresh scratch `HOME` with the VM login Keychain symlinked in, so the login Keychain stayed accessible.

## PASS/FAIL

| Step | Result | Proof |
| --- | --- | --- |
| 1. `tiles omni topics` exits 1 with exact no-Omni-URL stderr | **PASS** | exit `1`; stderr exactly `tiles: no Omni URL: set TILES_OMNI_URL, OMNI_BASE_URL, or run tiles omni set-key <your Omni URL> (docs/omni.md)`. Logs: `logs/01-topics-before.*`. Still: `stills/01-02-topics-and-set-key.png` |
| 2. `tiles omni set-key https://127.0.0.1:9`, type `made-up-not-real` | **PASS** | Prompt `Omni API key for 127.0.0.1:9 (input hidden):`; stdout `tiles: stored the Omni URL and API key for 127.0.0.1:9 in the login Keychain; ...`; exit `0`. No Keychain dialog on the successful run. Earlier scratch-HOME dialog still: `stills/02-keychain-not-found-scratch-home.png` |
| 3. `security find-generic-password -s tiles.omni` shows the item exists | **PASS** | exit `0`; `keychain: "/Users/lume/Library/Keychains/login.keychain-db"`; `"svce"<blob>="tiles.omni"`; `"acct"<blob>="url"`. Also found `api-key@127.0.0.1:9`. Still: `stills/03-keychain-item-exists.png` |
| 4. `tiles omni topics` no longer says `no Omni URL` | **PASS** | stderr `tiles: GET /v1/models failed: could not connect to Omni; check the network or VPN`; exit `1`; `no Omni URL` absent. Still: `stills/04-topics-after.png` |
| 5. Delete the Keychain item and verify it is gone | **PASS** | `password has been deleted.` for `url` and `api-key@127.0.0.1:9`; then `security find-generic-password -s tiles.omni` → `The specified item could not be found in the keychain.` Still: `stills/05-keychain-gone.png` |

## Exact outputs

### Step 1

```
exit=1
stderr:
tiles: no Omni URL: set TILES_OMNI_URL, OMNI_BASE_URL, or run tiles omni set-key <your Omni URL> (docs/omni.md)
```

### Step 2

```
Omni API key for 127.0.0.1:9 (input hidden):
tiles: stored the Omni URL and API key for 127.0.0.1:9 in the login Keychain; only this tiles binary reads them without a macOS prompt. To check, run: security find-generic-password -s tiles.omni -a api-key@127.0.0.1:9 -w, which should ask first (choose Deny)
exit=0
```

### Step 3

```
security find-generic-password -s tiles.omni
exit=0
keychain: "/Users/lume/Library/Keychains/login.keychain-db"
"acct"<blob>="url"
"svce"<blob>="tiles.omni"
```

### Step 4

```
exit=1
stderr:
tiles: GET /v1/models failed: could not connect to Omni; check the network or VPN
```

### Step 5

```
security find-generic-password -s tiles.omni
security: SecKeychainSearchCopyNext: The specified item could not be found in the keychain.
find_exit=44
```
