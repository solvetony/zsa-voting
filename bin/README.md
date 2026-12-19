# Prebuilt binaries — Linux x86_64 only

| File | Arch | Notes |
|---|---|---|
| `zsa-history` | linux-x64 (ELF) | Historical ZSA balance / mint / spend CLI |
| `zsa-zk-verify` | linux-x64 (ELF) | Halo2 zk-v1 verifier (JSON on stdin) |

**These will not run on macOS or Windows.**

Rebuild on your platform:

```bash
# requires Rust + protoc
cd ../zsa-history && cargo build --release --features issuer
cp target/release/zsa-history ../bin/zsa-history

cd ../libs/zk-v1 && cargo build --release
cp target/release/zsa-zk-verify ../bin/zsa-zk-verify
```
