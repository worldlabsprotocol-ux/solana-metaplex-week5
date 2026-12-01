# Program API

Account order and constraints are defined by the Anchor contexts in
`programs/metaplex_core_staking/src/lib.rs`. All Core program accounts must
match the Metaplex Core program ID.

- `initialize_config(reward_per_day: u64)`: collection update authority
  signs; initializes the per-collection config and reward mint, and installs
  or updates the collection Attributes plugin with `total_staked = 0` and
  delegates it to the config. Existing nonzero or duplicate counts are rejected.
- `stake_nft(collection: Pubkey)`: owner signs; verifies asset membership,
  adds PDA-controlled BurnDelegate and frozen FreezeDelegate plugins, creates
  the position, and increments the count.
- `unstake_nft()`: position owner signs; thaws the asset, removes both
  delegates, decrements the count, and closes the position. It does not mint
  pending rewards.
- `claim_rewards()`: position owner signs; mints complete days of rewards to
  their existing reward ATA and advances the checkpoint by those days.
- `burn_staked_nft()`: position owner signs; thaws and burns through the PDA's
  BurnDelegate, decrements the count, mints complete-day rewards plus ten
  daily rewards, and closes the position.

The config PDA uses `["config", collection]`; the position PDA uses
`["stake", asset]`. Reward amounts are in the mint's base units (six decimals).
Each transaction is atomic, including the Core and token CPIs.
