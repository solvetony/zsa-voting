#!/usr/bin/env bash
# ZSA Token Voting — judge demo walkthrough (5 minutes)
set -euo pipefail
ROOT="$(cd "$(dirname "$0")" && pwd)"
cd "$ROOT"

echo "== 1. ZSA testnet =="
echo "   lightwalletd: https://zsa.methyl.cc"
echo "   faucet:       https://faucet.zsa.methyl.cc"
echo "   demo token:   MULTI 86dc4b7b2414e33e4a648eeb8a265902a15707a202631afccba8a00c144c868e  (500k→750k→250k @ 279517)"
echo

echo "== 1b. Install (pnpm) =="
echo "   pnpm i   # workspace root"
echo
echo "== 2. Backend unit tests (claim-v1 + zk-v1) =="
(cd backend && pnpm test 2>&1 | tail -6)
echo

echo "== 3. Historical ZSA series (zsa-history) =="
if [[ -x zsa-history/target/release/zsa-history ]]; then
  ./zsa-history/target/release/zsa-history balance \
    --wallet-db zsa-history/fixtures/multi_history.db --account 1 \
    --asset-id 86dc4b7b2414e33e4a648eeb8a265902a15707a202631afccba8a00c144c868e \
    --height 279517 \
    --block-hash GVdJbQ9Y/LyNPkvljBBMaPq/RAnV7JaOAEbznSzF6AA= \
    --lwd-url https://zsa.methyl.cc --json | head -20
else
  echo "   (build: cd zsa-history && cargo build --release)"
fi
echo

echo "== 4. zk-v1 Halo2 prove/verify =="
(cd libs/zk-v1 && cargo test --release 2>&1 | tail -5)
echo

echo "== 5. Browser extension (Chrome) =="
echo "   chrome://extensions → Developer mode → Load unpacked"
echo "   select: $ROOT/browser-plugin/dist  (or dist/chrome-mv3 after wxt build)"
echo "   open FE: cd fe && npm run dev  →  http://127.0.0.1:5173"
echo

echo "== 6. FE E2E (spaces → proposal → vote + validate proof) =="
(cd fe && ./node_modules/.bin/playwright test --project=desktop 2>&1 | tail -8)
echo

echo "== 7. Judge from scratch =="
echo "   a) faucet: https://faucet.zsa.methyl.cc  (tm… address)"
echo "   b) pnpm --filter zsa-voting-backend exec node tools/zsa.js init-wallet"
echo "   c) pnpm --filter zsa-voting-backend exec node tools/zsa.js issue --name MYVOTE --amount 1000000 --finalize"
echo "   d) pnpm --filter zsa-voting-backend exec node tools/zsa.js send --asset <assetBase> --to <uregtest1…> --amount 50000"
echo "   e) vote in FE → Validate proof"
echo
echo "Demo complete."
