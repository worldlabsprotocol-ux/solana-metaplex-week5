use anchor_lang::prelude::*;

#[error_code]
pub enum StakingError {
    #[msg("Unauthorized caller")]
    UnauthorizedCaller,

    #[msg("Collection mismatch")]
    CollectionMismatch,

    #[msg("Invalid mint")]
    InvalidMint,

    #[msg("Invalid PDA")]
    InvalidPDA,

    #[msg("NFT already staked")]
    AlreadyStaked,

    #[msg("Not staked")]
    NotStaked,

    #[msg("Invalid reward calculation")]
    InvalidRewardCalculation,

    #[msg("Reward already claimed")]
    RewardAlreadyClaimed,

    #[msg("NFT already burned")]
    AlreadyBurned,

    #[msg("Collection stats underflow")]
    CollectionStatsUnderflow,

    #[msg("Invalid collection account")]
    InvalidCollectionAccount,

    #[msg("Not collection authority")]
    NotCollectionAuthority,
}
