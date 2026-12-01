# Metaplex Core staking

The active Anchor program is in `programs/metaplex_core_staking/src/lib.rs`,
with state and error definitions alongside it.
The program ID is `5XS9vgDNNQWnY5SGezzJQj8nZR3FE2LRSoeZC4GFVKeV`.

## Mandatory behavior

- `claim_rewards` mints one `reward_per_day` for each complete 86,400-second
  period since the previous checkpoint. Fractional time is retained for the
  next claim. The asset remains frozen.
- `burn_staked_nft` thaws the asset, burns it with the config PDA as its Core
  BurnDelegate, updates the collection count, and mints accrued rewards plus
  ten daily rewards. A failed operation rolls back the transaction.
- A collection's Core Attributes plugin holds `total_staked`: stake increments
  it; unstake and burn decrement it. Other entries are retained on update.

`initialize_config` requires the collection update authority to sign. It
creates a per-collection config PDA and a reward mint, and creates or updates
the Attributes plugin and delegates it to the config. An existing plugin must
be controlled by the collection authority, and any existing `total_staked`
must be a single `"0"` entry. Other attributes are preserved. The owner must
create their reward ATA before claiming or burning. Stake requires an asset without existing FreezeDelegate or
BurnDelegate plugins. Existing incompatible plugins are not migrated.
Unstaking discards unclaimed rewards; claim first if desired.

PDAs: config = `["config", collection]`, position = `["stake", asset]`.
The collection authority can still change Core plugin authority outside this
program; operationally it must preserve the delegation while stakes exist.

## Build and test

On Linux x64 (including WSL), with Node 20, Rust, Solana CLI and SBF tools:

```bash
npm ci
export CARGO_TARGET_DIR="$HOME/.cache/week5-sbf-target"
cargo build-sbf --tools-version v1.52
solana program dump --url https://api.devnet.solana.com \
  CoREENxT6tW1HoK8ypY1SxRMZTcVPm7R94rH4PZNhX7d "$CARGO_TARGET_DIR/deploy/mpl_core.so"
SBF_OUT_DIR="$CARGO_TARGET_DIR/deploy" RUST_LOG=error npm test
CARGO_TARGET_DIR="$HOME/.cache/week5-cargo-target" cargo test --workspace
cargo fmt --all -- --check
```

The runtime test uses `solana-bankrun`, the compiled staking SBF program, and
the actual Core program binary downloaded from devnet. It does not require a
running validator or funded wallet. It changes the test clock and injects one
corrupt count to verify rollback. The tested Core binary had SHA-256
`7e033fd24ce189d9e7dc2600152c6c88ce80d662deeeb7ecc64f0c8437867cf7`;
the devnet program can change, so record the hash when reproducing.

The local deployment keypair matching the program ID is stored outside this
repository at `$HOME/.cache/week5-sbf-target/deploy/metaplex_core_staking-keypair.json`
in the tested WSL environment. Back it up securely; do not commit or share it.
A fresh clone will not contain this keypair. To deploy with a different keypair,
update the program ID in `lib.rs`, `Anchor.toml`, and the runtime test, then
rebuild and rerun the tests. No deployment was performed.

Anchor CLI 0.30.1's build and test workflows remain unverified. An attempt to
generate an IDL with the available Anchor CLI 1.1.2 failed because its IDL
validator reports ambiguous discriminators for Metaplex Core's external
`BaseAssetV1` and `BaseCollectionV1` accounts. No IDL is included.

See [TEST_PLAN.md](TEST_PLAN.md) for observed results and
[SUBMISSION.md](SUBMISSION.md) for outstanding submission steps.
