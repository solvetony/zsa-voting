# ZSA Voting

## 1. Team
- Name: Eugene Gusev
- Role: Solo Founder

## 2. Project Description

**What problem does your project solve?**  
Zcash has no Snapshot-style governance for shielded assets (ZSAs). Existing voting either exposes balances publicly or requires unshielding.

**Who is it for?**  
ZSA token communities, DAOs, meme coins, and developers who want token-weighted votes without leaking holdings.

**How does it work?**  
Users connect a Zcash wallet (Chrome extension), request a **historical ZSA balance proof** at a proposal’s pinned snapshot height, and submit a signed vote. The backend verifies the proof (Halo2 `zk-v1` or signed `claim-v1`) and tallies `weightRaw` from verified proofs only.

Demo token **MULTI** (`86dc4b7b2414e33e4a648eeb8a265902a15707a202631afccba8a00c144c868e`) on the ZSA testnet: mint 500k @ 279492 → re-mint 250k @ 279494 → witness spend @ 279517 (balance 750k → 250k).

## 3. Zcash Integration

| Area | Implementation |
|---|---|
| Assets | ZIP-227 ZSA (`assetBase` 32-byte canonical id) |
| Notes | Orchard ZSA (V3ZSA); Method A selection (created ≤ H, not spent ≤ H) |
| Chain | Lightwalletd `https://zsa.methyl.cc` (branch `77190ad8`), Zebra 5.0 |
| Snapshots | Block hash + Orchard commitment tree root pinned on proposals |
| Proofs | `zk-v1` Halo2 (Poseidon Merkle + value sum + note-set root) or `claim-v1` signed snapshot |
| Tooling | `zsa-history` Rust CLI (historical balance, mint, Orchard witness spend) |

**Tools / libraries / protocols:** ZIP-226/227/228 · Orchard-ZSA (`orchard@be62b6ec`) · `librustzcash`/`pczt@179557d4` · `zcash-trees` · lightwalletd gRPC · WXT · Fastify · Preact · StandardJS · BeautifulRust.

**What remains private:** Note openings, viewing keys, and spend keys never leave the wallet. The server sees only the proof, `weightRaw`, nullifiers, and public snapshot identity.

**Who can access this information:** Anyone can verify public snapshot identity (height, block hash, genesis). Only the wallet holder can produce a matching balance proof.

**Why testnet:** ZSA is **not on Zcash mainnet**. The demo token and snapshots use the community ZSA testnet (Zebra + Orchard-ZSA). Proof:

```bash
zsa-history/target/release/zsa-history network-info --lwd-url https://zsa.methyl.cc --json
# networkId=test, genesisHash=b72ba743…e5303, /Zebra:5.0.0/
zsa-history/target/release/zsa-history balance \
  --wallet-db zsa-history/fixtures/multi_history.db --account 1 \
  --asset-id 86dc4b7b2414e33e4a648eeb8a265902a15707a202631afccba8a00c144c868e \
  --height 279517 --block-hash GVdJbQ9Y/LyNPkvljBBMaPq/RAnV7JaOAEbznSzF6AA= \
  --lwd-url https://zsa.methyl.cc --json
# balanceRaw=250000, snapshotVerified=true
```

**Browser plugin** is based on [anoma/zillions](https://github.com/anoma/zillions) `apps/keychain` (MV3) + Zconnect + zcore (Rust/WASM). Pinned rev `c47664f4`.

## 4. Installation

**Prerequisites:** Node.js **≥ 24**, [pnpm](https://pnpm.io), Rust toolchain, `protoc`

If you do not have pnpm yet:

```bash
npm install -g pnpm
```

**Dependencies:** see `backend/package.json`, `fe/package.json`, `browser-plugin/package.json`; Rust crates in `zsa-history/Cargo.toml` and `libs/zk-v1/Cargo.toml`.

**Prebuilt binaries — Linux x86_64 only:**

These ELF binaries will **not** run on macOS or Windows. Other platforms: rebuild with Rust (below).

| Binary | Path | Purpose |
|---|---|---|
| `zsa-history` | `bin/zsa-history` (linux-x64) | Historical balance, `network-info`, mint (`issue`), Orchard spend |
| `zsa-zk-verify` | `bin/zsa-zk-verify` (linux-x64) | Halo2 `zk-v1` proof verifier (JSON on stdin) |

```bash
./bin/zsa-history network-info --lwd-url https://zsa.methyl.cc --json
echo '{"proof":"<hex>","publicInputs":{...}}' | ./bin/zsa-zk-verify
```

**Chrome extension (prebuilt zip):** `plugin-dist/zsa-voting-keychain.zip`

Chrome cannot Load unpacked from a zip — unzip first:

```bash
cd plugin-dist
unzip zsa-voting-keychain.zip -d zsa-voting-keychain
# chrome://extensions → Developer mode → Load unpacked → zsa-voting-keychain/
```

**Installation steps (optional rebuild):**

```bash
pnpm i                          # workspace: backend + fe + browser-plugin
cd zsa-history && cargo build --release --features issuer
cd ../libs/zk-v1 && cargo build --release
cd ../browser-plugin && pnpm i && pnpm build   # → dist/chrome-mv3
```

Copy release binaries into `bin/` if you rebuild:

```bash
cp zsa-history/target/release/zsa-history bin/
cp libs/zk-v1/target/release/zsa-zk-verify bin/
```

## 5. Running the Project

**Configuration:** `backend/.env` (copy from `.env.example`) — S3/IPFS for records; `ZSA_LWD_URL=https://zsa.methyl.cc`; optional `ZSA_HISTORY_BIN` / `ZSA_ZK_VERIFY_BIN`.

**Commands:**

```bash
# API  http://127.0.0.1:3101
cd backend && pnpm start

# UI   http://localhost:5173
cd fe && pnpm dev

# Demo token distribution (MULTI + test voters)
cd backend && pnpm exec node tools/setup-demo.js

# Judge walkthrough (tests + live MULTI + extension + FE)
./judge-demo.sh
```

**ZSA Faucet:** https://faucet.zsa.methyl.cc  
Then `node tools/zsa.js init-wallet` → `issue` → `send` (see `backend/tools/zsa.js`).

**Chrome extension:** unzip `plugin-dist/zsa-voting-keychain.zip` → **Load unpacked** the extracted folder.

## 6. Testing

```bash
pnpm test                              # workspace JS tests
cd zsa-history && cargo test           # historical balance units
cd libs/zk-v1 && cargo test            # Halo2 prove/verify + Merkle
cd browser-plugin/packages/zcore && cargo test
cd fe && pnpm exec playwright test --project=desktop
```

**Expected results:**

| Check | Result |
|---|---|
| Backend envelopes + claim-v1 + zk-v1 binary | 12/12 |
| FE E2E (space → proposal → vote + validate proof) | 3/3 |
| zk-v1 Halo2 (sum + Poseidon Merkle + note-set root) | 3/3 |
| zcore Method A + note-set root | 3/3 |
| MULTI series 0→500k→750k→250k | Pass (`zsa-history/docs/orchard-spend.md`) |
| Snapshot hash vs lightwalletd | `snapshotVerified: true` |

## Screenshots

**Frontend — spaces list**

![Spaces](docs/screenshots/fe-spaces.png)

**Frontend — proposal + vote panel**

![Proposal](docs/screenshots/fe-proposal.png)

**Frontend — vote receipt (Validate proof)**

![Vote receipt](docs/screenshots/fe-vote-receipt.png)

**Browser extension popup** (`plugin-dist/zsa-voting-keychain.zip`)

![Plugin popup](docs/screenshots/plugin-popup.png)

| File | Path |
|---|---|
| Spaces | `docs/screenshots/fe-spaces.png` |
| Proposal | `docs/screenshots/fe-proposal.png` |
| Vote receipt | `docs/screenshots/fe-vote-receipt.png` |
| Extension popup | `docs/screenshots/plugin-popup.png` |

## 7. Project Limitations

**Incomplete features**
- Full no-omitted-notes completeness (note-set non-membership circuit)
- zcore WASM cmx uses zsa-history/orchard native path (not yet a standalone WASM build)
- WXT TypeScript approval UI is scaffolded; static `dist/` is the primary unpacked build

**Known issues**
- Testnet only (ZSA not on mainnet) — [Zcash Integration](#3-zcash-integration)
- S3/IPFS required for full run; unit tests mock storage
- Issuer keys are testnet-only and gitignored (`backend/tools/wallet.local.json`)

## License

| Path | License |
|---|---|
| `backend/`, `fe/`, `zsa-history/`, `libs/` | [MIT](LICENSE) |
| `browser-plugin/` | GPL-3.0 (derived from [anoma/zillions](https://github.com/anoma/zillions) keychain)|

