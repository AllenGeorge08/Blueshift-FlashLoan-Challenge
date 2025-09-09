use anchor_lang::prelude::*;
use anchor_spl::{
    associated_token::AssociatedToken,
    token::{transfer, Mint, Token, TokenAccount, Transfer},
};

use anchor_lang::{
    solana_program::sysvar::instructions::{
        load_current_index_checked, load_instruction_at_checked, ID as INSTRUCTIONS_SYSVAR_ID,
    },
    Discriminator, //e In Solana, all account data is a raw byte array. The runtime doesn't know what 'type' an account is...
};

//e A discriminator is a hash that uniquely identifies the account type or instruction type...

declare_id!("22222222222222222222222222222222222222222222");

#[program]
pub mod blueshift_anchor_flash_loan {

    use super::*;

    pub fn borrow(ctx: Context<Loan>, borrow_amount: u64) -> Result<()> {
        // Make sure we're not sending in an invalid amount that can crash our protocol...
        require!(borrow_amount > 0, ProtocolError::InvalidAmount);

        // Derive the signer seeds for the protocol amount
        let seeds = &[
            b"protocol".as_ref(),
            &[ctx.bumps.protocol], //e This is the protocol bump..
        ];
        let signer_seeds = &[&seeds[..]];

        //Transfer CPI Instruction...
        transfer(
            CpiContext::new_with_signer(
                ctx.accounts.token_program.to_account_info(),
                Transfer {
                    from: ctx.accounts.protocol_ata.to_account_info(),
                    to: ctx.accounts.borrower_ata.to_account_info(),
                    authority: ctx.accounts.protocol.to_account_info(),
                },
                signer_seeds,
            ),
            borrow_amount,
        )?;

        /* This is the primary means by which we secure our program, enfore atomicity while making a great UX for our users */
        let ixs = ctx.accounts.sysvar_instructions.to_account_info();

        //e Finally, we perform the most crucial check: ensuring that the last instruction in the transaction is a valid repayment instruction:

        //e Check if this is the first instruction in the transaction, look at it idknow
        let current_index = load_current_index_checked(&ctx.accounts.sysvar_instructions)?;
        require_eq!(current_index, 0, ProtocolError::InvalidTx);

        //e Check how many instructions we have in this transaction

        //e It gives you the raw bytes of the instruction sysvar account
        let instruction_sysvar = ixs.try_borrow_data()?; //e BorrowData from the Solana accountInfo...
        let len = u16::from_le_bytes(instruction_sysvar[0..2].try_into().unwrap()); //Interpret these bytes as a number in little-endian order
                                                                                    //Little-endian (LE): least significant byte first..

        //try_into.unwrap() convers that slice [u8;2]

        // Ensure we have a repay ix
        if let Ok(repay_ix) = load_instruction_at_checked(len as usize - 1, &ixs) {
            //Instruction checks
            require_keys_eq!(repay_ix.program_id, ID, ProtocolError::InvalidProgram);
            require!(
                repay_ix.data[0..8].eq(instruction::Repay::DISCRIMINATOR), //e Confirming the discriminator...
                ProtocolError::InvalidTx
            ); //e We are checking if the instruction data's discriminator is correct...

            // We could check the Wallet and Mint Separately but by checking the ATA we do this automatically
            require_keys_eq!(
                repay_ix
                    .accounts
                    .get(3)
                    .ok_or(ProtocolError::InvalidBorrowerATA)?
                    .pubkey,
                ctx.accounts.borrower_ata.key(),
                ProtocolError::InvalidBorrowerATA
            );
            require_keys_eq!(
                repay_ix
                    .accounts
                    .get(4)
                    .ok_or(ProtocolError::InvalidProtocolATA)?
                    .pubkey,
                ctx.accounts.protocol_ata.key(),
                ProtocolError::InvalidProtocolATA
            );
        } else {
            return Err(ProtocolError::MissingRepayInstruction.into());
        }

        Ok(())
    }

    pub fn repay(ctx: Context<Loan>) -> Result<()> {
        //e Here we are retrieving the account instructions
        let ixs = ctx.accounts.sysvar_instructions.to_account_info(); //e .to_account_info() is a public key

        let mut amount_borrowed: u64;

        //q What is this whole block doing..
        if let Ok(borrow_ix) = load_instruction_at_checked(0, &ixs) {
            //Check the amount borrowed:
            let mut borrowed_data: [u8; 8] = [0u8; 8];
            borrowed_data.copy_from_slice(&borrow_ix.data[8..16]);
            amount_borrowed = u64::from_le_bytes(borrowed_data)
        } else {
            return Err(ProtocolError::MissingBorrowInstruction.into());
        }

        //e Okay we are calculating the fees here,cool...
        let fee = (amount_borrowed as u128) //e Amount*checked_mul(500) .unwrap()? what.. then we divide it by /10000 ... What is an Okay or.
            .checked_mul(500)
            .unwrap()
            .checked_div(10_000)
            .ok_or(ProtocolError::Overflow)? as u64;
        amount_borrowed = amount_borrowed
            .checked_add(fee)
            .ok_or(ProtocolError::Overflow)?;

        // Transfer the funds from the protocol to the borrower
        transfer(
            CpiContext::new(
                //e What is a cpi context haha?I Don't know...
                ctx.accounts.token_program.to_account_info(),
                Transfer {
                    from: ctx.accounts.borrower_ata.to_account_info(),
                    to: ctx.accounts.protocol_ata.to_account_info(),
                    authority: ctx.accounts.borrower.to_account_info(),
                },
            ),
            amount_borrowed,
        )?;

        Ok(())
    }
}

#[derive(Accounts)]
pub struct Loan<'info> {
    #[account(mut)]
    pub borrower: Signer<'info>, //e The Borrower is the payer/singner

    #[account(
        seeds = [b"protocol".as_ref()], //e Why are we putting as_ref here...
        bump,
    )]
    pub protocol: SystemAccount<'info>, //e Protocol PDA..Why is it a system account and not a Account<'info>

    pub mint: Account<'info, Mint>, //e It's a mint account

    #[account(
        init_if_needed,
        payer = borrower,
        associated_token::mint = mint,
        associated_token::authority = borrower,
    )]
    pub borrower_ata: Account<'info, TokenAccount>, //e This is how the associated token account of the borrower...

    #[account(
        mut,
        associated_token::mint = mint,
        associated_token::authority = protocol,
    )]
    pub protocol_ata: Account<'info, TokenAccount>, //e This is the pda of the protocol

    /// CHECK:
    #[account(address = INSTRUCTIONS_SYSVAR_ID)]
    pub sysvar_instructions: UncheckedAccount<'info>,
    pub token_program: Program<'info, Token>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
}

#[error_code]
pub enum ProtocolError {
    #[msg("Invalid Instruction")]
    InvalidTx,
    #[msg("Invalid Instruction Index")]
    InvalidInstructionIndex,
    #[msg("Invalid Amount")]
    InvalidAmount,
    #[msg("Not Enough Funds")]
    NotEnoughFunds,
    #[msg("Program Mismatch")]
    ProgramMismatch,
    #[msg("Invalid Program")]
    InvalidProgram,
    #[msg("Invalid Borrower ATA")]
    InvalidBorrowerATA,
    #[msg("Invalid Protocol ATA")]
    InvalidProtocolATA,
    #[msg("Missing Repay Instruction")]
    MissingRepayInstruction,
    #[msg("Missing Borrow Instruction")]
    MissingBorrowInstruction,
    #[msg("Overflow")]
    Overflow,
}
