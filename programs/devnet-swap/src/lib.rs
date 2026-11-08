//! DEVNET ONLY. A token/USDC pool that swaps at the live Pyth price minus a spread, so agents can
//! trade on devnet, where Jupiter doesn't exist. One pool per base token (PDA ["pool2", usdc, base]).
//! agent-vault built with `--features devnet` calls this program in `execute_decision` instead of
//! Jupiter, with the same post-trade checks.
//!
//! `swap(amount_in, min_out)`: the direction follows the mint of `user_in`. USDC in buys the base
//! token at price × (1 + spread); base in sells for USDC at price × (1 − spread). The owner refills it.

use anchor_lang::prelude::*;
use anchor_lang::solana_program::pubkey;
use anchor_spl::token::{self, Mint, Token, TokenAccount, Transfer};
use fp_core::math;

declare_id!("4Zzt3ekkjiy67ezc9hbbZH2U8iSN8cmb1dWVPemdNoDW");

pub const PYTH_RECEIVER: Pubkey = pubkey!("rec5EKMGg6MxZYaMdyBfgwp4d5rB9T1VQH5pJv5LtFJ");
const PRICE_UPDATE_V2: [u8; 8] = [0x22, 0xf1, 0x23, 0x63, 0x9d, 0x7e, 0xf4, 0xcd];

#[program]
pub mod devnet_swap {
    use super::*;

    pub fn init_pool(ctx: Context<InitPool>, feed_id: [u8; 32], spread_bps: u16, max_age_secs: u32) -> Result<()> {
        require!(spread_bps <= 1_000, SwapError::BadParams);
        let p = &mut ctx.accounts.pool;
        p.admin = ctx.accounts.admin.key();
        p.usdc_mint = ctx.accounts.usdc_mint.key();
        p.wsol_mint = ctx.accounts.wsol_mint.key();
        p.base_decimals = ctx.accounts.wsol_mint.decimals;
        p.pool_usdc = ctx.accounts.pool_usdc.key();
        p.pool_wsol = ctx.accounts.pool_wsol.key();
        p.price_update = ctx.accounts.price_update.key();
        p.feed_id = feed_id;
        p.spread_bps = spread_bps;
        p.max_age_secs = max_age_secs;
        p.bump = ctx.bumps.pool;
        Ok(())
    }

    pub fn swap(ctx: Context<Swap>, amount_in: u64, min_out: u64) -> Result<()> {
        let p = &ctx.accounts.pool;
        require_keys_eq!(ctx.accounts.price_update.key(), p.price_update, SwapError::WrongOracle);
        let price = read_price(&ctx.accounts.price_update, &p.feed_id, p.max_age_secs)?;
        let (usdc_in, pool_in, pool_out) = if ctx.accounts.user_in.mint == p.usdc_mint {
            require_keys_eq!(ctx.accounts.user_out.mint, p.wsol_mint, SwapError::WrongMint);
            (true, p.pool_usdc, p.pool_wsol)
        } else {
            require_keys_eq!(ctx.accounts.user_in.mint, p.wsol_mint, SwapError::WrongMint);
            require_keys_eq!(ctx.accounts.user_out.mint, p.usdc_mint, SwapError::WrongMint);
            (false, p.pool_wsol, p.pool_usdc)
        };
        require_keys_eq!(ctx.accounts.pool_in.key(), pool_in, SwapError::WrongPoolAccount);
        require_keys_eq!(ctx.accounts.pool_out.key(), pool_out, SwapError::WrongPoolAccount);

        let keep = 10_000 - p.spread_bps as u64;
        let fair = if usdc_in { math::base_for_usd(amount_in, p.base_decimals, price) } else { math::base_value_micro(amount_in, p.base_decimals, price) };
        let out = ((fair as u128 * keep as u128) / 10_000) as u64;
        require!(out > 0 && out >= min_out, SwapError::BelowMinOut);
        require!(ctx.accounts.pool_out.amount >= out, SwapError::PoolEmpty);

        let t = ctx.accounts.token_program.to_account_info();
        token::transfer(
            CpiContext::new(t.clone(), Transfer { from: ctx.accounts.user_in.to_account_info(), to: ctx.accounts.pool_in.to_account_info(), authority: ctx.accounts.user.to_account_info() }),
            amount_in,
        )?;
        let seeds: &[&[u8]] = &[b"pool2", p.usdc_mint.as_ref(), p.wsol_mint.as_ref(), &[p.bump]];
        token::transfer(
            CpiContext::new_with_signer(t, Transfer { from: ctx.accounts.pool_out.to_account_info(), to: ctx.accounts.user_out.to_account_info(), authority: ctx.accounts.pool.to_account_info() }, &[seeds]),
            out,
        )?;
        emit!(Swapped { usdc_in, amount_in, amount_out: out, price_micro: price });
        Ok(())
    }

    /// Pool owner takes liquidity back (devnet SOL is scarce).
    pub fn withdraw(ctx: Context<Withdraw>, amount: u64) -> Result<()> {
        let p = &ctx.accounts.pool;
        let seeds: &[&[u8]] = &[b"pool2", p.usdc_mint.as_ref(), p.wsol_mint.as_ref(), &[p.bump]];
        token::transfer(
            CpiContext::new_with_signer(ctx.accounts.token_program.to_account_info(), Transfer { from: ctx.accounts.from.to_account_info(), to: ctx.accounts.to.to_account_info(), authority: ctx.accounts.pool.to_account_info() }, &[seeds]),
            amount,
        )
    }
}

/// Pico-USD per whole token from a fully verified Pyth PriceUpdateV2 no older than `max_age`.
fn read_price(ai: &AccountInfo, feed_id: &[u8; 32], max_age: u32) -> Result<u64> {
    require_keys_eq!(*ai.owner, PYTH_RECEIVER, SwapError::WrongOracle);
    let d = ai.try_borrow_data()?;
    require!(d.len() >= 41 + 60 && d[..8] == PRICE_UPDATE_V2 && d[40] == 1, SwapError::WrongOracle);
    let m = 41;
    require!(&d[m..m + 32] == feed_id, SwapError::WrongOracle);
    let price = i64::from_le_bytes(d[m + 32..m + 40].try_into().unwrap());
    let expo = i32::from_le_bytes(d[m + 48..m + 52].try_into().unwrap());
    let publish = i64::from_le_bytes(d[m + 52..m + 60].try_into().unwrap());
    require!(Clock::get()?.unix_timestamp - publish <= max_age as i64, SwapError::StalePrice);
    math::pyth_to_pico(price, expo).ok_or_else(|| error!(SwapError::WrongOracle))
}

#[account]
#[derive(InitSpace)]
/// `wsol_*` fields hold the base token (named from the first, SOL-only version).
pub struct Pool {
    pub admin: Pubkey,
    pub usdc_mint: Pubkey,
    pub wsol_mint: Pubkey,
    pub pool_usdc: Pubkey,
    pub pool_wsol: Pubkey,
    pub price_update: Pubkey,
    pub feed_id: [u8; 32],
    pub spread_bps: u16,
    pub max_age_secs: u32,
    pub base_decimals: u8,
    pub bump: u8,
}

#[derive(Accounts)]
pub struct InitPool<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    #[account(init, payer = admin, space = 8 + Pool::INIT_SPACE, seeds = [b"pool2", usdc_mint.key().as_ref(), wsol_mint.key().as_ref()], bump)]
    pub pool: Account<'info, Pool>,
    pub usdc_mint: Account<'info, Mint>,
    pub wsol_mint: Account<'info, Mint>,
    #[account(init, payer = admin, seeds = [b"usdc", pool.key().as_ref()], bump, token::mint = usdc_mint, token::authority = pool)]
    pub pool_usdc: Account<'info, TokenAccount>,
    #[account(init, payer = admin, seeds = [b"wsol", pool.key().as_ref()], bump, token::mint = wsol_mint, token::authority = pool)]
    pub pool_wsol: Account<'info, TokenAccount>,
    /// CHECK: Pyth PriceUpdateV2, read in swap.
    pub price_update: UncheckedAccount<'info>,
    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
    pub rent: Sysvar<'info, Rent>,
}

/// Account order is the route an agent's operator passes as remaining accounts.
#[derive(Accounts)]
pub struct Swap<'info> {
    pub user: Signer<'info>,
    #[account(mut, token::authority = user)]
    pub user_in: Account<'info, TokenAccount>,
    #[account(mut, token::authority = user)]
    pub user_out: Account<'info, TokenAccount>,
    pub pool: Account<'info, Pool>,
    #[account(mut)]
    pub pool_in: Account<'info, TokenAccount>,
    #[account(mut)]
    pub pool_out: Account<'info, TokenAccount>,
    /// CHECK: must be the pool's Pyth account; parsed in read_price.
    pub price_update: UncheckedAccount<'info>,
    pub token_program: Program<'info, Token>,
}

#[derive(Accounts)]
pub struct Withdraw<'info> {
    pub admin: Signer<'info>,
    #[account(has_one = admin)]
    pub pool: Account<'info, Pool>,
    #[account(mut, token::authority = pool)]
    pub from: Account<'info, TokenAccount>,
    #[account(mut)]
    pub to: Account<'info, TokenAccount>,
    pub token_program: Program<'info, Token>,
}

#[event]
pub struct Swapped {
    pub usdc_in: bool,
    pub amount_in: u64,
    pub amount_out: u64,
    pub price_micro: u64,
}

#[error_code]
pub enum SwapError {
    #[msg("bad pool parameters")]
    BadParams,
    #[msg("not the pool's Pyth price account, or unreadable")]
    WrongOracle,
    #[msg("Pyth price too old")]
    StalePrice,
    #[msg("token accounts don't match the pool's mints")]
    WrongMint,
    #[msg("not the pool's token account")]
    WrongPoolAccount,
    #[msg("output below min_out")]
    BelowMinOut,
    #[msg("pool doesn't hold enough of the output token")]
    PoolEmpty,
}
