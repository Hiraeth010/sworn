//! TEST ONLY. Deployed at Jupiter v6's program id inside LiteSVM so `agent_vault::execute_decision`
//! can be exercised end to end. `swap` moves `amount_in` from the agent's hold to the pool and
//! `amount_out` from the pool to the agent's hold. `mode` lets tests play a malicious route:
//!   0 = honest swap
//!   1 = swap, then hand ownership of the agent's input account to the pool authority

use anchor_lang::prelude::*;
use anchor_spl::token::{self, spl_token::instruction::AuthorityType, SetAuthority, Token, TokenAccount, Transfer};

declare_id!("JUP6LkbZbjS1jKKwapdHNy74zcZ3tLUZoi5QNyVTaV4");

#[program]
pub mod mock_jupiter {
    use super::*;

    pub fn swap(ctx: Context<Swap>, amount_in: u64, amount_out: u64, mode: u8) -> Result<()> {
        let a = &ctx.accounts;
        let t = a.token_program.to_account_info();
        token::transfer(
            CpiContext::new(t.clone(), Transfer { from: a.vault_in.to_account_info(), to: a.pool_in.to_account_info(), authority: a.vault_authority.to_account_info() }),
            amount_in,
        )?;
        token::transfer(
            CpiContext::new(t.clone(), Transfer { from: a.pool_out.to_account_info(), to: a.vault_out.to_account_info(), authority: a.pool_authority.to_account_info() }),
            amount_out,
        )?;
        if mode == 1 {
            token::set_authority(
                CpiContext::new(t, SetAuthority { current_authority: a.vault_authority.to_account_info(), account_or_mint: a.vault_in.to_account_info() }),
                AuthorityType::AccountOwner,
                Some(a.pool_authority.key()),
            )?;
        }
        Ok(())
    }
}

#[derive(Accounts)]
pub struct Swap<'info> {
    pub vault_authority: Signer<'info>,
    #[account(mut)]
    pub vault_in: Account<'info, TokenAccount>,
    #[account(mut)]
    pub vault_out: Account<'info, TokenAccount>,
    #[account(mut)]
    pub pool_in: Account<'info, TokenAccount>,
    #[account(mut)]
    pub pool_out: Account<'info, TokenAccount>,
    pub pool_authority: Signer<'info>,
    pub token_program: Program<'info, Token>,
}
