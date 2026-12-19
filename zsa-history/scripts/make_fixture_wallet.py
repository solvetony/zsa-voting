#!/usr/bin/env python3
"""Create Zkool-schema SQLite wallet fixtures for zsa-history tests.

No real credentials. Synthetic notes document the historical-balance
semantics in docs/. One fixture records PUBLIC on-chain ZKOOL issuance
openings exposed by this chain's CompactTx.issuances field.
"""
import argparse
import sqlite3
import struct
from pathlib import Path

SCHEMA = """
CREATE TABLE props(key TEXT PRIMARY KEY, VALUE TEXT NOT NULL);
CREATE TABLE accounts(
  id_account INTEGER PRIMARY KEY, name TEXT NOT NULL, seed TEXT,
  passphrase TEXT NOT NULL DEFAULT '', seed_fingerprint BLOB,
  aindex INTEGER NOT NULL, dindex INTEGER NOT NULL, def_dindex INTEGER NOT NULL,
  icon BLOB, birth INTEGER NOT NULL, position INTEGER NOT NULL,
  use_internal BOOL NOT NULL, hidden BOOL NOT NULL, saved BOOL NOT NULL,
  enabled BOOL NOT NULL DEFAULT TRUE, internal BOOL NOT NULL DEFAULT FALSE);
CREATE TABLE sync_heights(account INTEGER, pool INTEGER NOT NULL, height INTEGER NOT NULL,
  PRIMARY KEY (account, pool));
CREATE TABLE notes(
  id_note INTEGER PRIMARY KEY, height INTEGER NOT NULL, account INTEGER NOT NULL,
  pool INTEGER NOT NULL, scope INTEGER, nullifier BLOB NOT NULL, tx INTEGER NOT NULL,
  value INTEGER NOT NULL, cmx BLOB, taddress INTEGER, position INTEGER,
  diversifier BLOB, rcm BLOB, rho BLOB, locked BOOL NOT NULL DEFAULT FALSE,
  id_asset INTEGER, diversifier_index INTEGER, vout INTEGER,
  UNIQUE(account, nullifier));
CREATE TABLE spends(
  id_note INTEGER PRIMARY KEY, height INTEGER NOT NULL, account INTEGER NOT NULL,
  pool INTEGER NOT NULL, tx INTEGER NOT NULL, value INTEGER NOT NULL);
CREATE TABLE transactions(
  id_tx INTEGER PRIMARY KEY, txid BLOB NOT NULL, height INTEGER NOT NULL,
  account INTEGER NOT NULL, time INTEGER, details BOOL NOT NULL DEFAULT FALSE,
  tpe INTEGER, value INTEGER NOT NULL DEFAULT 0, fee INTEGER NOT NULL DEFAULT 0,
  UNIQUE (account, txid));
CREATE TABLE assets(
  id_asset INTEGER PRIMARY KEY, asset_desc_hash BLOB NOT NULL, ik BLOB NOT NULL,
  asset_base BLOB NOT NULL, finalized BOOL NOT NULL DEFAULT FALSE,
  first_seen_height INTEGER NOT NULL, asset_name TEXT,
  UNIQUE (asset_desc_hash, ik), UNIQUE (asset_base));
CREATE TABLE headers(height INTEGER PRIMARY KEY, hash BLOB NOT NULL, time INTEGER NOT NULL);
"""

ASSET_ZKOOL = bytes.fromhex("ca86a9fde68321f06d792600bdcf8cc923719db1d052323e01e1a3a99779cab1")
ASSET_ZUSD_BASE = bytes.fromhex("774b66fdae3b49737f9d9f8c7194c08d3401ef981b771ccb6a88a6c8b4912f11")


def put_note(conn, id_note, height, account, value, id_asset, position, locked=0, spend=None):
    conn.execute(
        "INSERT INTO notes(id_note, height, account, pool, nullifier, tx, value, position, locked, id_asset)"
        " VALUES (?,?,?,?,?,?,?,?,?,?)",
        (id_note, height, account, 2, struct.pack("<I", id_note) + b"\x00" * 28,
         id_note, value, position, locked, id_asset),
    )
    if spend is not None:
        spend_height, spend_value = spend
        conn.execute(
            "INSERT INTO spends(id_note, height, account, pool, tx, value) VALUES (?,?,?,?,?,?)",
            (id_note, spend_height, account, 2, id_note + 1000, spend_value),
        )


def build_spec_example(path: Path):
    """Task section 4 example realized with discrete notes.

    receive 1000@100, receive 500@110, spend 300 net @120 (spend 500 + change 200),
    receive 200@130.
    """
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.exists():
        path.unlink()
    conn = sqlite3.connect(path)
    conn.executescript(SCHEMA)
    conn.execute("INSERT INTO props(key, value) VALUES ('network','zsa')")
    conn.execute(
        "INSERT INTO accounts(id_account, name, birth, position, use_internal, hidden, saved,"
        " aindex, dindex, def_dindex)"
        " VALUES (1, 'spec', 0, 0, 1, 0, 1, 0, 0, 0)")
    conn.execute("INSERT INTO sync_heights(account, pool, height) VALUES (1, 2, 200)")
    conn.execute(
        "INSERT INTO assets(id_asset, asset_desc_hash, ik, asset_base, finalized, first_seen_height, asset_name)"
        " VALUES (1, ?, ?, ?, 1, 100, 'SPEC')",
        (b"\x11" * 32, b"\x00" + b"\x22" * 32, ASSET_ZKOOL),
    )
    put_note(conn, 1, 100, 1, 1000, 1, 0)
    put_note(conn, 2, 110, 1, 500, 1, 1, spend=(120, 500))
    put_note(conn, 3, 120, 1, 200, 1, 2)
    put_note(conn, 4, 130, 1, 200, 1, 3)
    for h in range(90, 201):
        conn.execute(
            "INSERT INTO headers(height, hash, time) VALUES (?,?,?)",
            (h, bytes([h % 256]) * 32, h),
        )
    conn.commit()
    conn.close()
    print("wrote", path)


def build_multi_asset(path: Path):
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.exists():
        path.unlink()
    conn = sqlite3.connect(path)
    conn.executescript(SCHEMA)
    conn.execute("INSERT INTO props(key, value) VALUES ('network','zsa')")
    for a in (1, 2):
        conn.execute(
            "INSERT INTO accounts(id_account, name, birth, position, use_internal, hidden, saved,"
            " aindex, dindex, def_dindex) VALUES (?,?,0,0,1,0,1,0,0,0)", (a, f"acct{a}"))
        conn.execute("INSERT INTO sync_heights(account, pool, height) VALUES (?, 2, 300)", (a,))
    conn.execute(
        "INSERT INTO assets(id_asset, asset_desc_hash, ik, asset_base, finalized, first_seen_height, asset_name)"
        " VALUES (1, X'01', X'0001', ?, 1, 10, 'A')", (ASSET_ZKOOL,))
    conn.execute(
        "INSERT INTO assets(id_asset, asset_desc_hash, ik, asset_base, finalized, first_seen_height, asset_name)"
        " VALUES (2, X'02', X'0002', ?, 0, 20, 'B')", (ASSET_ZUSD_BASE,))
    conn.execute(
        "INSERT INTO assets(id_asset, asset_desc_hash, ik, asset_base, finalized, first_seen_height, asset_name)"
        " VALUES (3, X'03', X'0003', ?, 1, 25, 'A')",
        (bytes([0xAA] * 32),),
    )
    put_note(conn, 1, 50, 1, 100, 1, 0)
    put_note(conn, 2, 60, 1, 7, None, 1)
    put_note(conn, 3, 70, 1, 50, 2, 2)
    put_note(conn, 4, 80, 2, 400, 1, 0)
    put_note(conn, 5, 90, 1, 3, 3, 3)
    for h in range(1, 301):
        conn.execute(
            "INSERT INTO headers(height, hash, time) VALUES (?,?,?)",
            (h, bytes([h % 256]) * 32, h),
        )
    conn.commit()
    conn.close()
    print("wrote", path)


def build_zkoool_public(path: Path):
    """PUBLIC ZKOOL issuance openings from CompactTx.issuances @ 191812.

    Note openings are visible on this ZSA chain. Spends cannot be observed
    without viewing keys, so this fixture is issuance-only. It is NOT a claim
    about current spend status of those notes.
    """
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.exists():
        path.unlink()
    conn = sqlite3.connect(path)
    conn.executescript(SCHEMA)
    conn.execute("INSERT INTO props(key, value) VALUES ('network','zsa')")
    conn.execute(
        "INSERT INTO accounts(id_account, name, birth, position, use_internal, hidden, saved,"
        " aindex, dindex, def_dindex)"
        " VALUES (1, 'zkoool-issuance-public', 191000, 0, 1, 0, 1, 0, 0, 0)")
    conn.execute("INSERT INTO sync_heights(account, pool, height) VALUES (1, 2, 279426)")
    desc = bytes.fromhex("ca86a9fde68321f06d792600bdcf8cc923719db1d052323e01e1a3a99779cab1")
    ik = bytes.fromhex("00f58efb23c3783218d37d5d88c77026690d1b4b51794f77e1aaa9f4fcab970657")
    conn.execute(
        "INSERT INTO assets(id_asset, asset_desc_hash, ik, asset_base, finalized, first_seen_height, asset_name)"
        " VALUES (1, ?, ?, ?, 1, 191812, 'ZKOOL')",
        (desc, ik, ASSET_ZKOOL),
    )
    # CompactIssuance notes: first is zero-value reference note, second is 1000000
    put_note(conn, 1, 191812, 1, 0, 1, 0)
    put_note(conn, 2, 191812, 1, 1000000, 1, 1)
    # Synthetic header placeholder; replace with live hash via --block-hash when online.
    conn.execute(
        "INSERT INTO headers(height, hash, time) VALUES (?,?,?)",
        (191812, bytes(32), 1791078968),
    )
    conn.execute(
        "INSERT INTO headers(height, hash, time) VALUES (?,?,?)",
        (279426, bytes(32), 1797680431),
    )
    conn.commit()
    conn.close()
    print("wrote", path)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("out_dir", type=Path)
    args = ap.parse_args()
    build_spec_example(args.out_dir / "spec_example.db")
    build_multi_asset(args.out_dir / "multi_asset.db")
    build_zkoool_public(args.out_dir / "zkoool_public.db")


if __name__ == "__main__":
    main()
