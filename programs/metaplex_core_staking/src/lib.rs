use anchor_lang::prelude::*;
use anchor_spl::associated_token::AssociatedToken;
use anchor_spl::token_interface::{self, Mint, MintTo, TokenAccount, TokenInterface};
use mpl_core::{
    accounts::{BaseAssetV1, BaseCollectionV1},
    fetch_plugin,
    instructions::{
        AddCollectionPluginV1CpiBuilder, AddPluginV1CpiBuilder,
        ApproveCollectionPluginAuthorityV1CpiBuilder, BurnV1CpiBuilder, RemovePluginV1CpiBuilder,
        UpdateCollectionPluginV1CpiBuilder, UpdatePluginV1CpiBuilder,
    },
    types::{
        Attribute, Attributes, BurnDelegate, FreezeDelegate, Plugin, PluginAuthority, PluginType,
        UpdateAuthority,
    },
};

pub mod errors;
pub mod state;

use errors::StakingError;
use state::{StakingConfig, StakingPosition};

declare_id!("5XS9vgDNNQWnY5SGezzJQj8nZR3FE2LRSoeZC4GFVKeV");

const DAY: i64 = 86_400;

#[program]
pub mod metaplex_core_staking {
    use super::*;

    pub fn initialize_config(ctx: Context<InitializeConfigCtx>, reward_per_day: u64) -> Result<()> {
        let config = &mut ctx.accounts.config;
        config.authority = ctx.accounts.authority.key();
        config.collection = ctx.accounts.collection.key();
        config.reward_mint = ctx.accounts.reward_mint.key();
        config.reward_per_day = reward_per_day;
        config.bump = ctx.bumps.config;

        let collection = ctx.accounts.collection.to_account_info();
        let authority = ctx.accounts.authority.to_account_info();
        let system = ctx.accounts.system_program.to_account_info();
        let core = ctx.accounts.mpl_core_program.to_account_info();
        let delegate = PluginAuthority::Address {
            address: config.key(),
        };
        match fetch_plugin::<BaseCollectionV1, Attributes>(&collection, PluginType::Attributes) {
            Ok((plugin_authority, mut attributes, _)) => {
                require!(
                    plugin_authority == PluginAuthority::UpdateAuthority
                        || plugin_authority
                            == PluginAuthority::Address {
                                address: authority.key()
                            },
                    StakingError::NotCollectionAuthority
                );
                let mut counts = attributes
                    .attribute_list
                    .iter()
                    .filter(|a| a.key == "total_staked");
                if let Some(count) = counts.next() {
                    require!(count.value == "0", StakingError::InvalidCollectionAccount);
                    require!(
                        counts.next().is_none(),
                        StakingError::InvalidCollectionAccount
                    );
                } else {
                    attributes.attribute_list.push(Attribute {
                        key: "total_staked".into(),
                        value: "0".into(),
                    });
                }
                UpdateCollectionPluginV1CpiBuilder::new(&core)
                    .collection(&collection)
                    .payer(&authority)
                    .authority(Some(&authority))
                    .system_program(&system)
                    .plugin(Plugin::Attributes(attributes))
                    .invoke()?;
                ApproveCollectionPluginAuthorityV1CpiBuilder::new(&core)
                    .collection(&collection)
                    .payer(&authority)
                    .authority(Some(&authority))
                    .system_program(&system)
                    .plugin_type(PluginType::Attributes)
                    .new_authority(delegate)
                    .invoke()?;
            }
            Err(error)
                if error.to_string()
                    == mpl_core::errors::MplCoreError::PluginNotFound.to_string() =>
            {
                AddCollectionPluginV1CpiBuilder::new(&core)
                    .collection(&collection)
                    .payer(&authority)
                    .authority(Some(&authority))
                    .system_program(&system)
                    .plugin(Plugin::Attributes(Attributes {
                        attribute_list: vec![Attribute {
                            key: "total_staked".into(),
                            value: "0".into(),
                        }],
                    }))
                    .init_authority(delegate)
                    .invoke()?;
            }
            Err(_) => return err!(StakingError::InvalidCollectionAccount),
        }
        Ok(())
    }

    pub fn stake_nft(ctx: Context<StakeNFTCtx>, collection: Pubkey) -> Result<()> {
        require_keys_eq!(
            collection,
            ctx.accounts.collection.key(),
            StakingError::CollectionMismatch
        );
        let user = ctx.accounts.user.to_account_info();
        let asset = ctx.accounts.asset.to_account_info();
        let collection = ctx.accounts.collection.to_account_info();
        let system = ctx.accounts.system_program.to_account_info();
        let core = ctx.accounts.mpl_core_program.to_account_info();
        let delegate = PluginAuthority::Address {
            address: ctx.accounts.config.key(),
        };

        AddPluginV1CpiBuilder::new(&core)
            .asset(&asset)
            .collection(Some(&collection))
            .payer(&user)
            .authority(Some(&user))
            .system_program(&system)
            .plugin(Plugin::BurnDelegate(BurnDelegate {}))
            .init_authority(delegate.clone())
            .invoke()?;
        AddPluginV1CpiBuilder::new(&core)
            .asset(&asset)
            .collection(Some(&collection))
            .payer(&user)
            .authority(Some(&user))
            .system_program(&system)
            .plugin(Plugin::FreezeDelegate(FreezeDelegate { frozen: true }))
            .init_authority(delegate)
            .invoke()?;

        update_total_staked(
            &collection,
            &user,
            &ctx.accounts.config,
            &core,
            &system,
            true,
        )?;
        let position = &mut ctx.accounts.stake_position;
        position.user = ctx.accounts.user.key();
        position.asset = ctx.accounts.asset.key();
        position.collection = ctx.accounts.collection.key();
        position.staked_at = Clock::get()?.unix_timestamp;
        position.last_reward_claim = position.staked_at;
        Ok(())
    }

    pub fn unstake_nft(ctx: Context<UnstakeNFTCtx>) -> Result<()> {
        let user = ctx.accounts.user.to_account_info();
        let asset = ctx.accounts.asset.to_account_info();
        let collection = ctx.accounts.collection.to_account_info();
        let system = ctx.accounts.system_program.to_account_info();
        let core = ctx.accounts.mpl_core_program.to_account_info();
        thaw(
            &asset,
            &collection,
            &user,
            &ctx.accounts.config,
            &core,
            &system,
        )?;
        for plugin_type in [PluginType::FreezeDelegate, PluginType::BurnDelegate] {
            RemovePluginV1CpiBuilder::new(&core)
                .asset(&asset)
                .collection(Some(&collection))
                .payer(&user)
                .authority(Some(&user))
                .system_program(&system)
                .plugin_type(plugin_type)
                .invoke()?;
        }
        update_total_staked(
            &collection,
            &user,
            &ctx.accounts.config,
            &core,
            &system,
            false,
        )
    }

    pub fn claim_rewards(ctx: Context<ClaimRewardsCtx>) -> Result<()> {
        let now = Clock::get()?.unix_timestamp;
        let days = elapsed_days(now, ctx.accounts.stake_position.last_reward_claim)?;
        require!(days > 0, StakingError::RewardAlreadyClaimed);
        let reward = ctx
            .accounts
            .config
            .reward_per_day
            .checked_mul(days)
            .ok_or(StakingError::InvalidRewardCalculation)?;
        mint_rewards(
            &ctx.accounts.config,
            &ctx.accounts.reward_mint,
            &ctx.accounts.user_reward_ata,
            &ctx.accounts.token_program,
            reward,
        )?;
        let elapsed = i64::try_from(days)
            .map_err(|_| error!(StakingError::InvalidRewardCalculation))?
            .checked_mul(DAY)
            .ok_or(StakingError::InvalidRewardCalculation)?;
        ctx.accounts.stake_position.last_reward_claim = ctx
            .accounts
            .stake_position
            .last_reward_claim
            .checked_add(elapsed)
            .ok_or(StakingError::InvalidRewardCalculation)?;
        Ok(())
    }

    pub fn burn_staked_nft(ctx: Context<BurnStakedNFTCtx>) -> Result<()> {
        let days = elapsed_days(
            Clock::get()?.unix_timestamp,
            ctx.accounts.stake_position.last_reward_claim,
        )?;
        let reward = ctx
            .accounts
            .config
            .reward_per_day
            .checked_mul(days)
            .and_then(|amount| {
                ctx.accounts
                    .config
                    .reward_per_day
                    .checked_mul(10)
                    .and_then(|bonus| amount.checked_add(bonus))
            })
            .ok_or(StakingError::InvalidRewardCalculation)?;
        let user = ctx.accounts.user.to_account_info();
        let asset = ctx.accounts.asset.to_account_info();
        let collection = ctx.accounts.collection.to_account_info();
        let system = ctx.accounts.system_program.to_account_info();
        let core = ctx.accounts.mpl_core_program.to_account_info();
        let config = ctx.accounts.config.to_account_info();
        let bump = [ctx.accounts.config.bump];
        let seeds: &[&[u8]] = &[b"config", ctx.accounts.config.collection.as_ref(), &bump];

        thaw(
            &asset,
            &collection,
            &user,
            &ctx.accounts.config,
            &core,
            &system,
        )?;
        BurnV1CpiBuilder::new(&core)
            .asset(&asset)
            .collection(Some(&collection))
            .payer(&user)
            .authority(Some(&config))
            .system_program(Some(&system))
            .invoke_signed(&[seeds])?;
        update_total_staked(
            &collection,
            &user,
            &ctx.accounts.config,
            &core,
            &system,
            false,
        )?;
        mint_rewards(
            &ctx.accounts.config,
            &ctx.accounts.reward_mint,
            &ctx.accounts.user_reward_ata,
            &ctx.accounts.token_program,
            reward,
        )?;
        Ok(())
    }
}

fn elapsed_days(now: i64, last_claim: i64) -> Result<u64> {
    let elapsed = now
        .checked_sub(last_claim)
        .ok_or(StakingError::InvalidRewardCalculation)?;
    let elapsed =
        u64::try_from(elapsed).map_err(|_| error!(StakingError::InvalidRewardCalculation))?;
    Ok(elapsed / DAY as u64)
}

fn mint_rewards<'info>(
    config: &Account<'info, StakingConfig>,
    mint: &InterfaceAccount<'info, Mint>,
    recipient: &InterfaceAccount<'info, TokenAccount>,
    token_program: &Interface<'info, TokenInterface>,
    amount: u64,
) -> Result<()> {
    let bump = [config.bump];
    let seeds: &[&[u8]] = &[b"config", config.collection.as_ref(), &bump];
    token_interface::mint_to(
        CpiContext::new_with_signer(
            token_program.to_account_info(),
            MintTo {
                mint: mint.to_account_info(),
                to: recipient.to_account_info(),
                authority: config.to_account_info(),
            },
            &[seeds],
        ),
        amount,
    )
}

fn thaw<'info>(
    asset: &AccountInfo<'info>,
    collection: &AccountInfo<'info>,
    user: &AccountInfo<'info>,
    config: &Account<'info, StakingConfig>,
    core: &AccountInfo<'info>,
    system: &AccountInfo<'info>,
) -> Result<()> {
    let bump = [config.bump];
    let seeds: &[&[u8]] = &[b"config", config.collection.as_ref(), &bump];
    UpdatePluginV1CpiBuilder::new(core)
        .asset(asset)
        .collection(Some(collection))
        .payer(user)
        .authority(Some(&config.to_account_info()))
        .system_program(system)
        .plugin(Plugin::FreezeDelegate(FreezeDelegate { frozen: false }))
        .invoke_signed(&[seeds])?;
    Ok(())
}

fn update_total_staked<'info>(
    collection: &AccountInfo<'info>,
    user: &AccountInfo<'info>,
    config: &Account<'info, StakingConfig>,
    core: &AccountInfo<'info>,
    system: &AccountInfo<'info>,
    increment: bool,
) -> Result<()> {
    let (authority, mut attributes, _) =
        fetch_plugin::<BaseCollectionV1, Attributes>(collection, PluginType::Attributes)
            .map_err(|_| error!(StakingError::InvalidCollectionAccount))?;
    require!(
        authority
            == PluginAuthority::Address {
                address: config.key()
            },
        StakingError::NotCollectionAuthority
    );
    let mut matching = attributes
        .attribute_list
        .iter_mut()
        .filter(|a| a.key == "total_staked");
    let count = matching
        .next()
        .ok_or(StakingError::InvalidCollectionAccount)?;
    let value = count
        .value
        .parse::<u64>()
        .map_err(|_| error!(StakingError::InvalidCollectionAccount))?;
    count.value = if increment {
        value
            .checked_add(1)
            .ok_or(StakingError::InvalidRewardCalculation)?
    } else {
        value
            .checked_sub(1)
            .ok_or(StakingError::CollectionStatsUnderflow)?
    }
    .to_string();
    require!(
        matching.next().is_none(),
        StakingError::InvalidCollectionAccount
    );
    let bump = [config.bump];
    let seeds: &[&[u8]] = &[b"config", config.collection.as_ref(), &bump];
    UpdateCollectionPluginV1CpiBuilder::new(core)
        .collection(collection)
        .payer(user)
        .authority(Some(&config.to_account_info()))
        .system_program(system)
        .plugin(Plugin::Attributes(attributes))
        .invoke_signed(&[seeds])?;
    Ok(())
}

#[derive(Accounts)]
pub struct InitializeConfigCtx<'info> {
    #[account(mut)]
    pub authority: Signer<'info>,
    #[account(init, payer = authority, space = 8 + StakingConfig::SPACE, seeds = [b"config", collection.key().as_ref()], bump)]
    pub config: Account<'info, StakingConfig>,
    #[account(mut, constraint = collection.update_authority == authority.key() @ StakingError::NotCollectionAuthority)]
    pub collection: Account<'info, BaseCollectionV1>,
    #[account(init, payer = authority, mint::decimals = 6, mint::authority = config, mint::token_program = token_program)]
    pub reward_mint: InterfaceAccount<'info, Mint>,
    pub token_program: Interface<'info, TokenInterface>,
    /// CHECK: constrained to the Metaplex Core program.
    #[account(address = mpl_core::ID, executable)]
    pub mpl_core_program: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
    pub rent: Sysvar<'info, Rent>,
}

#[derive(Accounts)]
#[instruction(collection_key: Pubkey)]
pub struct StakeNFTCtx<'info> {
    #[account(mut)]
    pub user: Signer<'info>,
    #[account(seeds = [b"config", collection.key().as_ref()], bump = config.bump, has_one = collection)]
    pub config: Account<'info, StakingConfig>,
    #[account(mut, constraint = asset.owner == user.key() @ StakingError::UnauthorizedCaller,
        constraint = asset.update_authority == UpdateAuthority::Collection(collection.key()) @ StakingError::CollectionMismatch)]
    pub asset: Account<'info, BaseAssetV1>,
    #[account(mut)]
    pub collection: Account<'info, BaseCollectionV1>,
    #[account(init, payer = user, space = 8 + StakingPosition::SPACE, seeds = [b"stake", asset.key().as_ref()], bump)]
    pub stake_position: Account<'info, StakingPosition>,
    /// CHECK: constrained to the Metaplex Core program.
    #[account(address = mpl_core::ID, executable)]
    pub mpl_core_program: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct UnstakeNFTCtx<'info> {
    #[account(mut)]
    pub user: Signer<'info>,
    #[account(seeds = [b"config", collection.key().as_ref()], bump = config.bump, has_one = collection)]
    pub config: Account<'info, StakingConfig>,
    #[account(mut, constraint = asset.owner == user.key() @ StakingError::UnauthorizedCaller,
        constraint = asset.update_authority == UpdateAuthority::Collection(collection.key()) @ StakingError::CollectionMismatch)]
    pub asset: Account<'info, BaseAssetV1>,
    #[account(mut)]
    pub collection: Account<'info, BaseCollectionV1>,
    #[account(mut, seeds = [b"stake", asset.key().as_ref()], bump, close = user,
        has_one = user, has_one = asset, has_one = collection)]
    pub stake_position: Account<'info, StakingPosition>,
    /// CHECK: constrained to the Metaplex Core program.
    #[account(address = mpl_core::ID, executable)]
    pub mpl_core_program: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct ClaimRewardsCtx<'info> {
    #[account(mut)]
    pub user: Signer<'info>,
    #[account(seeds = [b"config", collection.key().as_ref()], bump = config.bump, has_one = collection, has_one = reward_mint)]
    pub config: Account<'info, StakingConfig>,
    #[account(constraint = asset.owner == user.key() @ StakingError::UnauthorizedCaller,
        constraint = asset.update_authority == UpdateAuthority::Collection(collection.key()) @ StakingError::CollectionMismatch)]
    pub asset: Account<'info, BaseAssetV1>,
    pub collection: Account<'info, BaseCollectionV1>,
    #[account(mut, seeds = [b"stake", asset.key().as_ref()], bump, has_one = user, has_one = asset, has_one = collection)]
    pub stake_position: Account<'info, StakingPosition>,
    #[account(mut, associated_token::mint = reward_mint, associated_token::authority = user, associated_token::token_program = token_program)]
    pub user_reward_ata: InterfaceAccount<'info, TokenAccount>,
    #[account(mut, mint::token_program = token_program)]
    pub reward_mint: InterfaceAccount<'info, Mint>,
    pub token_program: Interface<'info, TokenInterface>,
    pub associated_token_program: Program<'info, AssociatedToken>,
}

#[derive(Accounts)]
pub struct BurnStakedNFTCtx<'info> {
    #[account(mut)]
    pub user: Signer<'info>,
    #[account(seeds = [b"config", collection.key().as_ref()], bump = config.bump, has_one = collection, has_one = reward_mint)]
    pub config: Account<'info, StakingConfig>,
    #[account(mut, constraint = asset.owner == user.key() @ StakingError::UnauthorizedCaller,
        constraint = asset.update_authority == UpdateAuthority::Collection(collection.key()) @ StakingError::CollectionMismatch)]
    pub asset: Account<'info, BaseAssetV1>,
    #[account(mut)]
    pub collection: Account<'info, BaseCollectionV1>,
    #[account(mut, seeds = [b"stake", asset.key().as_ref()], bump, close = user,
        has_one = user, has_one = asset, has_one = collection)]
    pub stake_position: Account<'info, StakingPosition>,
    #[account(mut, associated_token::mint = reward_mint, associated_token::authority = user, associated_token::token_program = token_program)]
    pub user_reward_ata: InterfaceAccount<'info, TokenAccount>,
    #[account(mut, mint::token_program = token_program)]
    pub reward_mint: InterfaceAccount<'info, Mint>,
    pub token_program: Interface<'info, TokenInterface>,
    /// CHECK: constrained to the Metaplex Core program.
    #[account(address = mpl_core::ID, executable)]
    pub mpl_core_program: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
    pub associated_token_program: Program<'info, AssociatedToken>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elapsed_days_checks_boundaries_and_clock_regressions() {
        assert_eq!(elapsed_days(86_399, 0).unwrap(), 0);
        assert_eq!(elapsed_days(86_400, 0).unwrap(), 1);
        assert_eq!(elapsed_days(172_801, 0).unwrap(), 2);
        assert!(elapsed_days(0, 1).is_err());
        assert!(elapsed_days(i64::MAX, i64::MIN).is_err());
    }
}
