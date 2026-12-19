# browser-plugin — ZSA Voting Keychain (Chrome MV3)

Zconnect-style wallet for historical ZSA balance proofs.

## Based on

| Upstream | Role |
|---|---|
| **[anoma/zillions](https://github.com/anoma/zillions)** `apps/keychain` | Chrome MV3 shell: injected provider, content bridge, background service, prove-worker / offscreen |
| **Zconnect** ([forum proposal](https://forum.anoma.net/t/zconnect-as-a-standard-web-wallet-interface-for-zcash/2734)) | `window.zconnect` request surface |
| **zcore** (Rust→WASM) | Note selection (Method A) + historical witnesses + `proveHistoricalAssetBalance` |
| **WXT** | TypeScript MV3 build (`wxt build` → `dist/chrome-mv3/`) |

Inspected zillions revision: `c47664f42cf7989b68f682b28027e386b905c59a`. We fork the keychain layout and add ZSA historical-balance proving; we do not modify upstream Zillions.

## Load unpacked (Chrome)

WXT production build:

```bash
pnpm i
pnpm build   # → dist/chrome-mv3/
```

Load either `dist/` (static) or `dist/chrome-mv3/` (WXT output).

1. Open `chrome://extensions`
2. Enable **Developer mode**
3. **Load unpacked** → select this folder’s `dist/` directory
4. Open the voting FE (`http://127.0.0.1:5173`) — `window.zconnect` is injected

## Zconnect API

```js
await window.zconnect.requestAccounts()
await window.zconnect.signMessage(text)
await window.zconnect.proveHistoricalAssetBalance({
  assetBase, snapshotHeight, snapshotBlockHash, proposalId, choice
})
```

## Layout

```
dist/manifest.json       MV3
dist/injected.js         page provider
dist/content.js          inject + bridge
dist/background.js       Zconnect handlers
dist/popup.html          test UI
src/                     TS sources for WXT port (optional)
packages/zcore/          Rust→WASM (note select + prove)
```

## Build (optional WXT)

`pnpm i && pnpm build` if network allows; `dist/` is already a working unpacked extension.
