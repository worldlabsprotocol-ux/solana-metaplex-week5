# Test results

Executed on 2026-12-01 in WSL after synchronizing the program ID, using the
rebuilt staking SBF and the devnet Metaplex Core binary (SHA-256 recorded in
the README). The runtime suite used the commands and target directory in the
README.

`npm test`: **5 passed, 0 failed** (one parent test and four subtests):

1. Collection authority required for initialization; two collections have
   independent configs. Existing Attributes are preserved when initializing
   and staking on the second collection.
2. Count 0 -> 1 -> 2 -> 1, FreezeDelegate blocks transfer, owner cannot remove
   the BurnDelegate while frozen, unstake closes the position and permits
   transfer, and a mismatched collection argument fails.
3. Unauthorized claim and burn, wrong reward mint, and early claim fail.
   Two claims mint 100 each; half-day remainder is retained, repeat claim
   fails, and transfer remains blocked.
4. An artificially corrupted zero count causes a burn to fail after the Core
   burn CPI, rolling back the burn, thaw, reward balance and position. After
   restoring the account, burn pays two accrued days plus the ten-day bonus,
   changes the count 1 -> 0, closes the position, leaves Core's uninitialized
   burn tombstone, and prevents repeat burn and transfer. The plugin's
   authority is verified as the config PDA before burning.

`cargo test --workspace`: **2 passed, 0 failed** (program ID and elapsed-day
boundary/negative-time checks). `cargo build-sbf --tools-version v1.52` passed
with Anchor/Solana cfg warnings. `cargo fmt --all -- --check` passed.

With `ANCHOR_IDL_BUILD_PROGRAM_PATH` set to the program directory,
`cargo test -p metaplex_core_staking --lib --features idl-build`: **5 passed,
0 failed**, including Anchor's IDL-print tests, in the earlier run before the
program ID change. This is not a verification of a generated IDL file.
Anchor CLI 1.1.2 `idl build` failed after the ID change: its IDL validator
reported ambiguous discriminators for `BaseAssetV1` and `BaseCollectionV1`.
Anchor CLI 0.30.1 `anchor build` and `anchor test` remain unverified.

The runtime suite is not a validator, public-cluster deployment, security
audit, or proof of behavior with every possible Core plugin combination. It
requires the two SBF binaries described in the README.
