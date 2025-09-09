import * as anchor from "@coral-xyz/anchor";
import { Program } from "@coral-xyz/anchor";
import { BlueshiftAnchorFlashLoan } from "../target/types/blueshift_anchor_flash_loan";
import { Keypair, PublicKey, SystemProgram, SYSVAR_INSTRUCTIONS_PUBKEY} from "@solana/web3.js";
import { BN } from "bn.js";
import {randomBytes,sign} from "crypto";
import { ASSOCIATED_TOKEN_PROGRAM_ID, createMint, getOrCreateAssociatedTokenAccount, mintTo, TOKEN_2022_PROGRAM_ID } from "@solana/spl-token";
import { connect } from "http2";

describe("blueshift_anchor_flash_loan", () => {
  // Configure the client to use the local cluster.
  anchor.setProvider(anchor.AnchorProvider.env());

  const program = anchor.workspace.blueshiftAnchorFlashLoan as Program<BlueshiftAnchorFlashLoan>;
  const provider = anchor.getProvider();
  const connection = provider.connection;

  //Keypair for initializer and borrower
  const [admin,borrower] = [new Keypair(), new Keypair];

  const seed  = new BN(randomBytes(8));
  const fee = 30;
  const DECIMALS  = 6;

  let mint_token: PublicKey;
  let protocolPDA: PublicKey;
  let protocolATA: PublicKey;
  let borrowerATA: PublicKey;


   
  //Borrower, Protocol,Mint,Protocol_Ata,Borrower_Ata,Sysvar instructions,token program,AssociatedTokenProgram,SystemProgram..
  before("Airdrop and create mints", async() => {

    // Airdropping sol to admin and borrower
    const adminAirdrop = await connection.requestAirdrop(
      admin.publicKey,
      2*anchor.web3.LAMPORTS_PER_SOL
    );

    await connection.confirmTransaction(adminAirdrop);

    const borrowerAirdrop = await connection.requestAirdrop(
      borrower.publicKey,
      2*anchor.web3.LAMPORTS_PER_SOL
    );


    await connection.confirmTransaction(borrowerAirdrop);


    mint_token = await createMint(
      connection,
      admin,
      admin.publicKey,
      admin.publicKey,
      DECIMALS
    );

    [protocolPDA] = PublicKey.findProgramAddressSync(
      [Buffer.from("protocol")],
      program.programId
    );

    //Okay we're creating an protocolATA from this with protocolPDA as the owner/authority
    const protocolATAAccount = await getOrCreateAssociatedTokenAccount(
      connection,
      admin,      //payer (who pays for account creation)
      mint_token,  //the mintToken
      protocolPDA,   //owner/authority (the protocol PDA's)
      true   //allowOwnerOffCurve(required for PDAs to not be on the ed25519 curve) 
    )

    protocolATA = protocolATAAccount.address;

    const borrowerATAAccount = await getOrCreateAssociatedTokenAccount(
      connection,
      borrower,
      mint_token,
      borrower.publicKey,
      false
    )

    borrowerATA = borrowerATAAccount.address;

    await mintTo(
      connection,
      admin, //payer/signer
      mint_token, //mint
      protocolATA,  //destination (protocol's token account)
      admin,   //mint authority
      1000*10**DECIMALS  //amount
    );
  })


  it("Test Borrow Function",async() => {
    const tx = await program.methods.borrow(new BN(20)).accountsStrict({
      borrower: borrower.publicKey,
      protocol: protocolPDA,
      mint: mint_token,
      borrowerAta: borrowerATA,
      protocolAta: protocolATA,
      sysvarInstructions: SYSVAR_INSTRUCTIONS_PUBKEY,
      tokenProgram: TOKEN_2022_PROGRAM_ID,
      associatedTokenProgram: ASSOCIATED_TOKEN_PROGRAM_ID,
      systemProgram: SystemProgram.programId,
    })
  })

  it("Test Repay Function", async() => {
    const tx = await program.methods.repay().accountsStrict({
      borrower: borrower.publicKey,
      protocol: protocolPDA,
      mint: mint_token,
      borrowerAta: borrowerATA,
      protocolAta: protocolATA,
      sysvarInstructions: SYSVAR_INSTRUCTIONS_PUBKEY,
      tokenProgram: TOKEN_2022_PROGRAM_ID,
      associatedTokenProgram: ASSOCIATED_TOKEN_PROGRAM_ID,
      systemProgram: SystemProgram.programId,
    })
  })

 
});
