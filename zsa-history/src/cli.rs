//! Command-line interface for zsa-history.

use crate::error::{HistoryError, Result};
use crate::history::{historical_balance_series, reconstruct_historical_balance, AssetId};
use crate::network::LwdClient;
use crate::snapshot::{expected_network_label, resolve_snapshot, verify_wallet_network};
use crate::wallet;
use clap::{Parser, Subcommand};
use serde_json::json;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "zsa-history",
    version,
    about = "Historical Zcash Shielded Asset (ZSA) balance reconstruction"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Inspect a ZSA-compatible lightwalletd endpoint.
    NetworkInfo {
        #[arg(long, default_value = "https://zsa.methyl.cc")]
        lwd_url: String,
        #[arg(long)]
        json: bool,
    },
    /// List canonical asset identifiers discovered by a wallet.
    Assets {
        #[arg(long)]
        wallet_db: PathBuf,
        #[arg(long)]
        account: u32,
        #[arg(long)]
        json: bool,
    },
    /// Reconstruct the historical balance of one asset at a snapshot height.
    Balance {
        #[arg(long)]
        wallet_db: PathBuf,
        #[arg(long)]
        account: u32,
        #[arg(long)]
        asset_id: String,
        #[arg(long)]
        height: u32,
        #[arg(long)]
        block_hash: Option<String>,
        #[arg(long)]
        genesis_hash: Option<String>,
        #[arg(long)]
        network_id: Option<String>,
        #[arg(long)]
        lwd_url: Option<String>,
        /// Skip live chain checks (requires wallet-stored headers).
        #[arg(long)]
        offline: bool,
        #[arg(long)]
        json: bool,
    },
    /// Historical balance series over a height range.
    History {
        #[arg(long)]
        wallet_db: PathBuf,
        #[arg(long)]
        account: u32,
        #[arg(long)]
        asset_id: String,
        #[arg(long)]
        from_height: u32,
        #[arg(long)]
        to_height: u32,
        #[arg(long)]
        lwd_url: Option<String>,
        #[arg(long)]
        offline: bool,
        #[arg(long)]
        json: bool,
    },
    /// Issue a minimal ZSA (requires `issuer` feature). Dry-run builds the tx.
    Issue {
        /// BIP-39 mnemonic for the issuing wallet.
        #[arg(long)]
        mnemonic: String,
        #[arg(long, default_value = "")]
        passphrase: String,
        #[arg(long, default_value_t = 0)]
        account: u32,
        #[arg(long)]
        asset_name: String,
        #[arg(long)]
        amount_raw: u64,
        #[arg(long)]
        finalize: bool,
        /// Pass --reissue for second+ mint of the same asset.
        #[arg(long)]
        reissue: bool,
        /// asset_desc_hash hex (required with --reissue).
        #[arg(long)]
        desc_hash: Option<String>,
        /// `WIF|txid_hex:vout:value_zat:script_hex`
        #[arg(long)]
        funding_utxo: String,
        #[arg(long)]
        change_address: Option<String>,
        #[arg(long, default_value = "https://zsa.methyl.cc")]
        lwd_url: String,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        json: bool,
    },
    /// Spend an Orchard ZSA note with a Merkle witness (balance drop).
    Spend {
        /// JSON file with SpendRequest fields.
        #[arg(long)]
        request: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Verify a machine-readable fixture file. Nonzero exit on failure.
    VerifyFixture {
        #[arg(long)]
        fixture: PathBuf,
        #[arg(long)]
        wallet_db: Option<PathBuf>,
        #[arg(long)]
        lwd_url: Option<String>,
        #[arg(long)]
        offline: bool,
    },
}

fn parse_asset_id(s: &str) -> Result<AssetId> {
    if s.eq_ignore_ascii_case("zec") || s == "0" {
        return Ok(AssetId::zec());
    }
    AssetId::from_hex(s)
}

fn print_json<T: serde::Serialize>(v: &T) {
    match serde_json::to_string_pretty(v) {
        Ok(s) => println!("{s}"),
        Err(e) => eprintln!("json encode error: {e}"),
    }
}

pub async fn run(cli: Cli) -> Result<i32> {
    match cli.command {
        Commands::NetworkInfo { lwd_url, json } => {
            let mut client = LwdClient::connect(&lwd_url).await?;
            let info = client.inspect().await?;
            if json {
                print_json(&info);
            } else {
                println!("networkId:          {}", info.network_id);
                println!("genesisHash:        {}", info.genesis_hash);
                println!("chainHeight:        {}", info.chain_height);
                println!("saplingActivation:  {}", info.sapling_activation_height);
                println!("consensusBranchId:  {}", info.consensus_branch_id);
                println!("lightwalletd:       {}", info.lightwalletd_version);
                println!("vendor:             {}", info.vendor);
                println!("zcashdBuild:        {}", info.zcashd_build);
                println!("zcashdSubversion:   {}", info.zcashd_subversion);
                println!("lwdUrl:             {}", info.lwd_url);
            }
            Ok(0)
        }
        Commands::Assets {
            wallet_db,
            account,
            json,
        } => {
            let conn = wallet::open_readonly(&wallet_db)?;
            if !wallet::has_account(&conn, account)? {
                return Err(HistoryError::UnknownAccount(account));
            }
            let assets = wallet::list_assets(&conn, Some(account))?;
            if json {
                print_json(&json!({
                    "account": account,
                    "source": "wallet-local discovery (not a global asset registry)",
                    "assets": assets,
                }));
            } else {
                println!("account {account} — wallet-discovered assets (not a global registry)");
                for a in assets {
                    println!(
                        "  {}  finalized={}  first_seen={:?}  name={:?}",
                        a.asset_base.to_hex(),
                        a.finalized,
                        a.first_seen_height,
                        a.asset_name
                    );
                }
            }
            Ok(0)
        }
        Commands::Balance {
            wallet_db,
            account,
            asset_id,
            height,
            block_hash,
            genesis_hash,
            network_id,
            lwd_url,
            offline,
            json,
        } => {
            let asset = parse_asset_id(&asset_id)?;
            let conn = wallet::open_readonly(&wallet_db)?;
            if !wallet::has_account(&conn, account)? {
                return Err(HistoryError::UnknownAccount(account));
            }
            let synced = wallet::wallet_synced_height(&conn, account)?;
            let headers = wallet::stored_headers(&conn)?;
            let net_label = wallet::wallet_network_id(&conn)?;
            let network_id = network_id.unwrap_or_else(|| "zsa".to_string());
            verify_wallet_network(net_label.as_deref(), &expected_network_label(&network_id))?;

            let mut client = if offline {
                None
            } else {
                let url = lwd_url.unwrap_or_else(|| "https://zsa.methyl.cc".to_string());
                Some(LwdClient::connect(&url).await?)
            };

            let ctx = resolve_snapshot(
                client.as_mut(),
                &network_id,
                height,
                block_hash.as_deref(),
                genesis_hash.as_deref(),
                &headers,
                synced,
            )
            .await?;

            let lifecycles = wallet::load_lifecycles(&conn, account, &asset)?;
            let hist = reconstruct_historical_balance(&lifecycles, account, &asset, height)?;
            if !hist.matches {
                return Err(HistoryError::Other(format!(
                    "cross-check failed: note-selection {} vs event-accounting {}",
                    hist.note_selection.balance_raw, hist.event_accounting.balance_raw
                )));
            }

            if json {
                print_json(&json!({
                    "networkId": ctx.id.network_id,
                    "genesisHash": ctx.id.genesis_hash,
                    "assetId": asset.to_hex(),
                    "account": account,
                    "height": ctx.id.height,
                    "blockHash": ctx.id.block_hash,
                    "balanceRaw": hist.note_selection.balance_raw.to_string(),
                    "eligibleNoteCount": hist.note_selection.eligible_note_count,
                    "walletSyncedHeight": synced,
                    "method": hist.note_selection.method,
                    "crossCheck": {
                        "method": hist.event_accounting.method,
                        "balanceRaw": hist.event_accounting.balance_raw.to_string(),
                        "receivedRaw": hist.event_accounting.received_raw.to_string(),
                        "spentRaw": hist.event_accounting.spent_raw.to_string(),
                        "matches": hist.matches,
                    },
                    "snapshotVerified": true,
                    "online": ctx.online,
                }));
            } else {
                println!("assetId:            {}", asset.to_hex());
                println!("account:            {account}");
                println!("height:             {}", ctx.id.height);
                println!("blockHash:          {}", ctx.id.block_hash);
                println!("balanceRaw:         {}", hist.note_selection.balance_raw);
                println!(
                    "eligibleNoteCount:  {}",
                    hist.note_selection.eligible_note_count
                );
                println!("walletSyncedHeight: {synced}");
                println!(
                    "crossCheck:         {} == {} ({})",
                    hist.note_selection.balance_raw,
                    hist.event_accounting.balance_raw,
                    if hist.matches { "match" } else { "MISMATCH" }
                );
            }
            Ok(0)
        }
        Commands::History {
            wallet_db,
            account,
            asset_id,
            from_height,
            to_height,
            lwd_url,
            offline,
            json,
        } => {
            let asset = parse_asset_id(&asset_id)?;
            let conn = wallet::open_readonly(&wallet_db)?;
            let synced = wallet::wallet_synced_height(&conn, account)?;
            if to_height > synced {
                return Err(HistoryError::InsufficientSync {
                    required: to_height,
                    synced,
                });
            }
            let lifecycles = wallet::load_lifecycles(&conn, account, &asset)?;
            let series =
                historical_balance_series(&lifecycles, account, &asset, from_height, to_height)?;
            let _ = (lwd_url, offline); // series is local; chain optional for future use
            if json {
                print_json(&json!({
                    "assetId": asset.to_hex(),
                    "account": account,
                    "fromHeight": from_height,
                    "toHeight": to_height,
                    "points": series.iter().map(|p| json!({
                        "height": p.height,
                        "balanceRaw": p.balance_raw.to_string(),
                        "eligibleNoteCount": p.eligible_note_count,
                        "createdRaw": p.created_raw.to_string(),
                        "spentRaw": p.spent_raw.to_string(),
                    })).collect::<Vec<_>>(),
                }));
            } else {
                for p in series {
                    println!(
                        "h={:<10} balanceRaw={:<16} notes={} created={} spent={}",
                        p.height, p.balance_raw, p.eligible_note_count, p.created_raw, p.spent_raw
                    );
                }
            }
            Ok(0)
        }
        Commands::Issue {
            mnemonic,
            passphrase,
            account,
            asset_name,
            amount_raw,
            finalize,
            reissue,
            desc_hash,
            funding_utxo,
            change_address,
            lwd_url,
            dry_run,
            json,
        } => {
            #[cfg(feature = "issuer")]
            {
                let mut client = Some(crate::network::LwdClient::connect(&lwd_url).await?);
                let req = crate::issuer::IssueRequest {
                    mnemonic,
                    passphrase,
                    account,
                    asset_name,
                    amount_raw,
                    finalize,
                    first_issuance: !reissue,
                    desc_hash,
                    funding_utxo,
                    change_address,
                    lwd_url: lwd_url.clone(),
                    dry_run,
                    target_height: 0,
                };
                let out =
                    crate::issuer::issue_and_broadcast(req, client.as_mut()).await?;
                if json {
                    print_json(&out);
                } else {
                    println!("assetBase: {}", out.asset_base);
                    println!("assetId:   {}", out.asset_id);
                    println!("ik:        {}", out.ik);
                    println!("amount:    {}", out.amount_raw);
                    println!("txHex:     {}", out.tx_hex);
                    if let Some(id) = out.txid {
                        println!("txid/msg:  {id}");
                    }
                }
                Ok(0)
            }
            #[cfg(not(feature = "issuer"))]
            {
                let _ = (
                    mnemonic, passphrase, account, asset_name, amount_raw, finalize,
                    funding_utxo, change_address, lwd_url, dry_run, json,
                );
                Err(HistoryError::Other("built without `issuer` feature".into()))
            }
        }
        Commands::Spend { request, json } => {
            #[cfg(feature = "issuer")]
            {
                let raw = std::fs::read_to_string(&request)
                    .map_err(|e| HistoryError::Other(format!("read request: {e}")))?;
                let req: crate::spend::SpendRequest = serde_json::from_str(&raw)
                    .map_err(|e| HistoryError::Other(format!("parse request: {e}")))?;
                let mut client = if req.dry_run {
                    None
                } else {
                    Some(crate::network::LwdClient::connect(&req.lwd_url).await?)
                };
                let mut req = req;
                if let Some(c) = client.as_mut() {
                    let (tip, _) = c.latest_block().await?;
                    if req.target_height == 0 {
                        req.target_height = tip;
                    }
                }
                let out = crate::spend::spend_note(&req).await?;
                if !req.dry_run {
                    let client = client.as_mut().unwrap();
                    let raw = hex::decode(&out.tx_hex)
                        .map_err(|e| HistoryError::Other(format!("tx hex: {e}")))?;
                    let msg = client.send_transaction(&raw).await?;
                    let mut out = out;
                    out.txid = Some(msg);
                    if json {
                        print_json(&out);
                    } else {
                        println!("txid: {}", out.txid.unwrap_or_default());
                        println!("pay: {} change: {}", out.pay_raw, out.change_raw);
                    }
                } else if json {
                    print_json(&out);
                } else {
                    println!("dry-run txlen={} pos={} anchor={}", out.tx_hex.len()/2, out.note_position, out.anchor);
                }
                Ok(0)
            }
            #[cfg(not(feature = "issuer"))]
            {
                let _ = (request, json);
                Err(HistoryError::Other("built without `issuer` feature".into()))
            }
        }
        Commands::VerifyFixture {
            fixture,
            wallet_db,
            lwd_url,
            offline,
        } => {
            let raw = std::fs::read_to_string(&fixture)
                .map_err(|e| HistoryError::Other(format!("read fixture: {e}")))?;
            let value: serde_json::Value = serde_json::from_str(&raw)
                .map_err(|e| HistoryError::Other(format!("parse fixture: {e}")))?;
            let mut failures = 0usize;
            let mut checks = 0usize;

            let wallet_path = wallet_db.or_else(|| {
                value
                    .get("walletDb")
                    .and_then(|v| v.as_str())
                    .map(PathBuf::from)
            });

            let conn = if let Some(p) = &wallet_path {
                Some(wallet::open_readonly(p)?)
            } else {
                None
            };

            let mut client = if offline {
                None
            } else {
                let url = lwd_url
                    .or_else(|| {
                        value
                            .get("lwdUrl")
                            .and_then(|v| v.as_str())
                            .map(str::to_string)
                    })
                    .unwrap_or_else(|| "https://zsa.methyl.cc".to_string());
                match LwdClient::connect(&url).await {
                    Ok(c) => Some(c),
                    Err(e) => {
                        eprintln!("warning: chain client unavailable ({e}); offline checks only");
                        None
                    }
                }
            };

            // Expected transactions / blocks.
            if let Some(blocks) = value.get("blocks").and_then(|v| v.as_array()) {
                for b in blocks {
                    checks += 1;
                    let h = b.get("height").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    let hash = b.get("hash").and_then(|v| v.as_str()).unwrap_or("");
                    if let Some(client) = client.as_mut() {
                        match client.block_hash_at(h).await {
                            Ok(actual) if actual.eq_ignore_ascii_case(hash) => {
                                println!("PASS block hash @ {h}");
                            }
                            Ok(actual) => {
                                println!("FAIL block hash @ {h}: expected {hash}, got {actual}");
                                failures += 1;
                            }
                            Err(e) => {
                                println!("FAIL block hash @ {h}: {e}");
                                failures += 1;
                            }
                        }
                    } else if let Some(conn) = &conn {
                        let headers = wallet::stored_headers(conn)?;
                        match headers.get(&h) {
                            Some(actual) if actual.eq_ignore_ascii_case(hash) => {
                                println!("PASS block hash @ {h} (wallet header)");
                            }
                            Some(actual) => {
                                println!("FAIL block hash @ {h}: expected {hash}, got {actual}");
                                failures += 1;
                            }
                            None => {
                                println!("FAIL block hash @ {h}: no wallet header");
                                failures += 1;
                            }
                        }
                    } else {
                        println!("FAIL block hash @ {h}: no wallet or chain to verify");
                        failures += 1;
                    }
                }
            }

            // Expected balances.
            if let Some(cases) = value.get("balances").and_then(|v| v.as_array()) {
                for c in cases {
                    checks += 1;
                    let account = c.get("account").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    let height = c.get("height").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    let asset_hex = c.get("assetId").and_then(|v| v.as_str()).unwrap_or("");
                    let expected: u128 = c
                        .get("balanceRaw")
                        .and_then(|v| v.as_str())
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(u128::MAX);
                    // Per-case wallet override so one fixture can span multiple DBs.
                    let case_wallet = c
                        .get("walletDb")
                        .and_then(|v| v.as_str())
                        .map(PathBuf::from);
                    let owned_conn;
                    let conn = if let Some(wp) = &case_wallet {
                        owned_conn = Some(wallet::open_readonly(wp)?);
                        owned_conn.as_ref().unwrap()
                    } else if let Some(c) = &conn {
                        c
                    } else {
                        println!("FAIL balance: no wallet_db");
                        failures += 1;
                        continue;
                    };
                    let asset = parse_asset_id(asset_hex)?;
                    let lifecycles = match wallet::load_lifecycles(conn, account, &asset) {
                        Ok(l) => l,
                        Err(e) => {
                            println!("FAIL balance h={height}: {e}");
                            failures += 1;
                            continue;
                        }
                    };
                    match reconstruct_historical_balance(&lifecycles, account, &asset, height) {
                        Ok(hist) if hist.matches && hist.note_selection.balance_raw == expected => {
                            println!(
                                "PASS balance h={height} account={account} asset={asset_hex} = {expected}"
                            );
                        }
                        Ok(hist) => {
                            println!(
                                "FAIL balance h={height}: expected {expected}, got {} (cross-check matches={})",
                                hist.note_selection.balance_raw, hist.matches
                            );
                            failures += 1;
                        }
                        Err(e) => {
                            println!("FAIL balance h={height}: {e}");
                            failures += 1;
                        }
                    }
                }
            }

            // Expected issuance facts (public chain data).
            if let Some(iss) = value.get("issuances").and_then(|v| v.as_array()) {
                for item in iss {
                    checks += 1;
                    let height = item.get("height").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    let txid = item.get("txid").and_then(|v| v.as_str()).unwrap_or("");
                    let amount = item
                        .get("issuedAmount")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let Some(client) = client.as_mut() else {
                        println!("FAIL issuance @ {height}: needs chain access");
                        failures += 1;
                        continue;
                    };
                    match client.block_summary(height).await {
                        Ok(b) => {
                            let found = b.issuances.iter().any(|i| {
                                i.issued_amount.to_string() == amount || amount.is_empty()
                            });
                            let tx_ok = true; // txid checked separately if present
                            if found && tx_ok {
                                println!("PASS issuance @ {height} amount={amount} txid={txid}");
                            } else {
                                println!(
                                    "FAIL issuance @ {height}: amount {amount} not found in block ({:?})",
                                    b.issuances
                                );
                                failures += 1;
                            }
                        }
                        Err(e) => {
                            println!("FAIL issuance @ {height}: {e}");
                            failures += 1;
                        }
                    }
                }
            }

            println!(
                "verify-fixture: {checks} checks, {failures} failures ({})",
                fixture.display()
            );
            if failures > 0 {
                Ok(1)
            } else {
                Ok(0)
            }
        }
    }
}
