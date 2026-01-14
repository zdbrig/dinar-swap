use anchor_lang::prelude::*;
use anchor_spl::{
    token::{self, Token, TokenAccount, Transfer as TokenTransfer},
    token_2022::{self, Token2022, TransferChecked},
};

declare_id!("HditxV1HySm8ASRGow5mvpAgFADWVLhj7xCSFziz39v5");

// Token addresses (hardcoded for security in production)
#[cfg(not(feature = "localnet"))]
pub const PUMP_TOKEN_MINT: Pubkey = pubkey!("3ytJmRr1tFFMV4cgvpYeFcD7B17vajeap7QBh68npump");
#[cfg(not(feature = "localnet"))]
pub const DINAR_TOKEN_MINT: Pubkey = pubkey!("dinarCb8e1DXM7riBR2i1cMWE9ARXAC6as1uyU4jbZt");
#[cfg(not(feature = "localnet"))]
pub const PUMP_DESTINATION: Pubkey = pubkey!("296YxfPLY1TH41fEEBFfXkNeWF4purqkB8NCHU6fYweZ");

pub const DINAR_DECIMALS: u8 = 6;

#[program]
pub mod dinar_swap {
    use super::*;

    /// Initialize the swap vault
    pub fn initialize(ctx: Context<Initialize>) -> Result<()> {
        let vault = &mut ctx.accounts.vault;
        vault.authority = ctx.accounts.authority.key();
        vault.bump = ctx.bumps.vault;
        vault.vault_bump = ctx.bumps.dinar_vault;
        msg!("Swap vault initialized");
        Ok(())
    }

    /// Swap pump tokens for Dinar tokens 1:1
    pub fn swap(ctx: Context<Swap>, amount: u64) -> Result<()> {
        require!(amount > 0, SwapError::ZeroAmount);

        // Check vault has enough Dinar tokens
        require!(
            ctx.accounts.dinar_vault.amount >= amount,
            SwapError::InsufficientVaultBalance
        );

        // 1. Transfer pump tokens from user to destination
        let transfer_pump_ctx = CpiContext::new(
            ctx.accounts.token_program.to_account_info(),
            TokenTransfer {
                from: ctx.accounts.user_pump_account.to_account_info(),
                to: ctx.accounts.pump_destination.to_account_info(),
                authority: ctx.accounts.user.to_account_info(),
            },
        );
        token::transfer(transfer_pump_ctx, amount)?;

        // 2. Transfer Dinar tokens from vault to user (Token-2022)
        let vault_seeds = &[
            b"vault".as_ref(),
            &[ctx.accounts.vault.bump],
        ];
        let signer_seeds = &[&vault_seeds[..]];

        let transfer_dinar_ctx = CpiContext::new_with_signer(
            ctx.accounts.token_2022_program.to_account_info(),
            TransferChecked {
                from: ctx.accounts.dinar_vault.to_account_info(),
                mint: ctx.accounts.dinar_mint.to_account_info(),
                to: ctx.accounts.user_dinar_account.to_account_info(),
                authority: ctx.accounts.vault.to_account_info(),
            },
            signer_seeds,
        );
        token_2022::transfer_checked(transfer_dinar_ctx, amount, DINAR_DECIMALS)?;

        msg!("Swapped {} pump tokens for {} Dinar tokens", amount, amount);
        Ok(())
    }

    /// Withdraw Dinar tokens from vault (admin only)
    pub fn withdraw(ctx: Context<Withdraw>, amount: u64) -> Result<()> {
        let vault_seeds = &[
            b"vault".as_ref(),
            &[ctx.accounts.vault.bump],
        ];
        let signer_seeds = &[&vault_seeds[..]];

        let transfer_ctx = CpiContext::new_with_signer(
            ctx.accounts.token_2022_program.to_account_info(),
            TransferChecked {
                from: ctx.accounts.dinar_vault.to_account_info(),
                mint: ctx.accounts.dinar_mint.to_account_info(),
                to: ctx.accounts.authority_dinar_account.to_account_info(),
                authority: ctx.accounts.vault.to_account_info(),
            },
            signer_seeds,
        );
        token_2022::transfer_checked(transfer_ctx, amount, DINAR_DECIMALS)?;

        msg!("Withdrew {} Dinar tokens from vault", amount);
        Ok(())
    }
}

#[derive(Accounts)]
pub struct Initialize<'info> {
    #[account(mut)]
    pub authority: Signer<'info>,

    #[account(
        init,
        payer = authority,
        space = 8 + Vault::INIT_SPACE,
        seeds = [b"vault"],
        bump
    )]
    pub vault: Account<'info, Vault>,

    /// CHECK: Dinar mint validation (only enforced in production)
    #[cfg_attr(not(feature = "localnet"), account(address = DINAR_TOKEN_MINT))]
    #[cfg_attr(feature = "localnet", account())]
    pub dinar_mint: UncheckedAccount<'info>,

    #[account(
        init,
        payer = authority,
        seeds = [b"dinar_vault"],
        bump,
        token::mint = dinar_mint,
        token::authority = vault,
        token::token_program = token_2022_program,
    )]
    pub dinar_vault: InterfaceAccount<'info, anchor_spl::token_interface::TokenAccount>,

    pub token_2022_program: Program<'info, Token2022>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct Swap<'info> {
    #[account(mut)]
    pub user: Signer<'info>,

    #[account(
        seeds = [b"vault"],
        bump = vault.bump,
    )]
    pub vault: Account<'info, Vault>,

    /// CHECK: Pump token mint (only enforced in production)
    #[cfg_attr(not(feature = "localnet"), account(address = PUMP_TOKEN_MINT))]
    #[cfg_attr(feature = "localnet", account())]
    pub pump_mint: UncheckedAccount<'info>,

    /// CHECK: Dinar token mint (only enforced in production)
    #[cfg_attr(not(feature = "localnet"), account(address = DINAR_TOKEN_MINT))]
    #[cfg_attr(feature = "localnet", account())]
    pub dinar_mint: UncheckedAccount<'info>,

    #[account(
        mut,
        token::mint = pump_mint,
        token::authority = user,
    )]
    pub user_pump_account: Account<'info, TokenAccount>,

    #[account(
        mut,
        token::mint = dinar_mint,
    )]
    pub user_dinar_account: InterfaceAccount<'info, anchor_spl::token_interface::TokenAccount>,

    #[account(
        mut,
        seeds = [b"dinar_vault"],
        bump = vault.vault_bump,
        token::mint = dinar_mint,
        token::authority = vault,
    )]
    pub dinar_vault: InterfaceAccount<'info, anchor_spl::token_interface::TokenAccount>,

    /// Pump destination account (address constraint only in production)
    #[cfg_attr(not(feature = "localnet"), account(
        mut,
        token::mint = pump_mint,
        address = get_associated_token_address(&PUMP_DESTINATION, &PUMP_TOKEN_MINT)
    ))]
    #[cfg_attr(feature = "localnet", account(
        mut,
        token::mint = pump_mint,
    ))]
    pub pump_destination: Account<'info, TokenAccount>,

    pub token_program: Program<'info, Token>,
    pub token_2022_program: Program<'info, Token2022>,
}

#[derive(Accounts)]
pub struct Withdraw<'info> {
    #[account(mut, address = vault.authority)]
    pub authority: Signer<'info>,

    #[account(
        seeds = [b"vault"],
        bump = vault.bump,
    )]
    pub vault: Account<'info, Vault>,

    /// CHECK: Dinar token mint (only enforced in production)
    #[cfg_attr(not(feature = "localnet"), account(address = DINAR_TOKEN_MINT))]
    #[cfg_attr(feature = "localnet", account())]
    pub dinar_mint: UncheckedAccount<'info>,

    #[account(
        mut,
        seeds = [b"dinar_vault"],
        bump = vault.vault_bump,
        token::mint = dinar_mint,
        token::authority = vault,
    )]
    pub dinar_vault: InterfaceAccount<'info, anchor_spl::token_interface::TokenAccount>,

    #[account(
        mut,
        token::mint = dinar_mint,
    )]
    pub authority_dinar_account: InterfaceAccount<'info, anchor_spl::token_interface::TokenAccount>,

    pub token_2022_program: Program<'info, Token2022>,
}

#[account]
#[derive(InitSpace)]
pub struct Vault {
    pub authority: Pubkey,
    pub bump: u8,
    pub vault_bump: u8,
}

fn get_associated_token_address(wallet: &Pubkey, mint: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(
        &[
            wallet.as_ref(),
            anchor_spl::token::ID.as_ref(),
            mint.as_ref(),
        ],
        &anchor_spl::associated_token::ID,
    ).0
}

#[error_code]
pub enum SwapError {
    #[msg("Amount must be greater than zero")]
    ZeroAmount,
    #[msg("Insufficient Dinar tokens in vault")]
    InsufficientVaultBalance,
}
