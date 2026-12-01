use anchor_lang::prelude::*;

#[account]
pub struct StakingConfig {
    pub authority: Pubkey,
    pub collection: Pubkey,
    pub reward_mint: Pubkey,
    pub reward_per_day: u64,
    pub bump: u8,
}

impl StakingConfig {
    pub const SPACE: usize = 32 + 32 + 32 + 8 + 1;
}

#[account]
pub struct StakingPosition {
    pub user: Pubkey,
    pub asset: Pubkey,
    pub collection: Pubkey,
    pub staked_at: i64,
    pub last_reward_claim: i64,
}

impl StakingPosition {
    pub const SPACE: usize = 32 + 32 + 32 + 8 + 8;
}
