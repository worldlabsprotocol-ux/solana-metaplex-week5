const { test } = require("node:test");
const assert = require("node:assert/strict");
const { createHash } = require("node:crypto");
const { readFileSync } = require("node:fs");
const { join } = require("node:path");
const { start, Clock } = require("solana-bankrun");
const {
  PublicKey, Keypair, Transaction, TransactionInstruction, SystemProgram,
  SYSVAR_RENT_PUBKEY, ComputeBudgetProgram,
} = require("@solana/web3.js");
const {
  TOKEN_PROGRAM_ID, ASSOCIATED_TOKEN_PROGRAM_ID, AccountLayout,
  getAssociatedTokenAddressSync, createAssociatedTokenAccountInstruction,
} = require("@solana/spl-token");
const { getCollectionV1AccountDataSerializer } =
  require("@metaplex-foundation/mpl-core/dist/src/hooked/collectionAccountData");
const { getAssetV1AccountDataSerializer } =
  require("@metaplex-foundation/mpl-core/dist/src/hooked/assetAccountData");

const PROGRAM = new PublicKey("5XS9vgDNNQWnY5SGezzJQj8nZR3FE2LRSoeZC4GFVKeV");
const CORE = new PublicKey("CoREENxT6tW1HoK8ypY1SxRMZTcVPm7R94rH4PZNhX7d");
const SYSTEM = SystemProgram.programId;
const meta = (pubkey, isWritable = false, isSigner = false) => ({ pubkey, isWritable, isSigner });
const discriminator = (name) => createHash("sha256").update(`global:${name}`).digest().subarray(0, 8);
const u64 = (value) => { const b = Buffer.alloc(8); b.writeBigUInt64LE(BigInt(value)); return b; };
const str = (value) => { const b = Buffer.from(value); const n = Buffer.alloc(4); n.writeUInt32LE(b.length); return Buffer.concat([n, b]); };
const instruction = (programId, keys, data) => new TransactionInstruction({ programId, keys, data });

test("mandatory staking lifecycle with real Metaplex Core", async (t) => {
  assert.ok(process.env.SBF_OUT_DIR, "SBF_OUT_DIR must contain both program binaries");
  const loader = new PublicKey("BPFLoader2111111111111111111111111111111111");
  const binary = (address, name) => ({
    address,
    info: {
      lamports: 10_000_000_000,
      owner: loader,
      executable: true,
      data: readFileSync(join(process.env.SBF_OUT_DIR, `${name}.so`)),
    },
  });
  const context = await start([], [
    binary(PROGRAM, "metaplex_core_staking"), binary(CORE, "mpl_core"),
  ], 1_400_000n);
  const client = context.banksClient;
  const payer = context.payer;
  const user = payer.publicKey;
  const collection = Keypair.generate();
  const mint = Keypair.generate();
  const assets = [Keypair.generate(), Keypair.generate()];
  const [config] = PublicKey.findProgramAddressSync([Buffer.from("config"), collection.publicKey.toBuffer()], PROGRAM);
  const position = (asset) => PublicKey.findProgramAddressSync([Buffer.from("stake"), asset.toBuffer()], PROGRAM)[0];
  const ata = getAssociatedTokenAddressSync(mint.publicKey, user);
  let sequence = 0;

  async function send(ix, signers = [], expectFailure = false) {
    const tx = new Transaction().add(
      ComputeBudgetProgram.setComputeUnitLimit({ units: 1_000_000 + sequence++ }),
      ix,
    );
    const latestBlockhash = await client.getLatestBlockhash();
    assert.ok(latestBlockhash, "no recent blockhash");
    tx.recentBlockhash = latestBlockhash[0];
    tx.feePayer = user;
    tx.sign(payer, ...signers);
    const result = await client.tryProcessTransaction(tx);
    if (expectFailure) {
      assert.notEqual(result.result, null, "transaction unexpectedly succeeded");
      assert.ok(result.meta, `transaction was not executed: ${result.result}`);
    } else {
      assert.equal(result.result, null, `${result.result}\n${result.meta?.logMessages.join("\n")}`);
    }
    return result;
  }

  const coreCreateCollection = instruction(CORE,
    [meta(collection.publicKey, true, true), meta(user), meta(user, true, true), meta(SYSTEM)],
    Buffer.concat([Buffer.from([1]), str("Staking Collection"), str(""), Buffer.from([0])]));
  await send(coreCreateCollection, [collection]);
  const init = instruction(PROGRAM, [
    meta(user, true, true), meta(config, true), meta(collection.publicKey, true),
    meta(mint.publicKey, true, true), meta(TOKEN_PROGRAM_ID), meta(CORE), meta(SYSTEM), meta(SYSVAR_RENT_PUBKEY),
  ], Buffer.concat([discriminator("initialize_config"), u64(100)]));
  await send(init, [mint]);
  await send(createAssociatedTokenAccountInstruction(user, ata, user, mint.publicKey));

  async function count(collectionKey = collection.publicKey) {
    const account = await client.getAccount(collectionKey);
    const [decoded] = getCollectionV1AccountDataSerializer().deserialize(account.data);
    const attributes = decoded.attributes.attributeList;
    return attributes.find((entry) => entry.key === "total_staked").value;
  }
  async function balance() {
    const account = await client.getAccount(ata);
    return AccountLayout.decode(account.data).amount;
  }
  const createAsset = (asset) => instruction(CORE, [
    meta(asset, true, true), meta(collection.publicKey, true), meta(user, false, true),
    meta(user, true, true), meta(user), meta(CORE), meta(SYSTEM), meta(CORE),
  ], Buffer.concat([Buffer.from([0, 0]), str("NFT"), str(""), Buffer.from([0])]));
  const stake = (asset) => instruction(PROGRAM, [
    meta(user, true, true), meta(config), meta(asset, true), meta(collection.publicKey, true),
    meta(position(asset), true), meta(CORE), meta(SYSTEM),
  ], Buffer.concat([discriminator("stake_nft"), collection.publicKey.toBuffer()]));
  const unstake = (asset) => instruction(PROGRAM, [
    meta(user, true, true), meta(config), meta(asset, true), meta(collection.publicKey, true),
    meta(position(asset), true), meta(CORE), meta(SYSTEM),
  ], discriminator("unstake_nft"));
  const claim = (asset) => instruction(PROGRAM, [
    meta(user, true, true), meta(config), meta(asset), meta(collection.publicKey),
    meta(position(asset), true), meta(ata, true), meta(mint.publicKey, true),
    meta(TOKEN_PROGRAM_ID), meta(ASSOCIATED_TOKEN_PROGRAM_ID),
  ], discriminator("claim_rewards"));
  const burn = (asset) => instruction(PROGRAM, [
    meta(user, true, true), meta(config), meta(asset, true), meta(collection.publicKey, true),
    meta(position(asset), true), meta(ata, true), meta(mint.publicKey, true),
    meta(TOKEN_PROGRAM_ID), meta(CORE), meta(SYSTEM), meta(ASSOCIATED_TOKEN_PROGRAM_ID),
  ], discriminator("burn_staked_nft"));
  const transfer = (asset) => instruction(CORE, [
    meta(asset, true), meta(collection.publicKey), meta(user, true, true), meta(user, false, true),
    meta(Keypair.generate().publicKey), meta(SYSTEM), meta(CORE),
  ], Buffer.from([14, 0]));
  const removeBurnDelegate = (asset) => instruction(CORE, [
    meta(asset, true), meta(collection.publicKey), meta(user, true, true),
    meta(user, false, true), meta(SYSTEM), meta(CORE),
  ], Buffer.from([4, 2]));

  await t.test("collection authority controls initialization independently per collection", async () => {
    const otherCollection = Keypair.generate();
    const otherMint = Keypair.generate();
    const attacker = Keypair.generate();
    const [otherConfig] = PublicKey.findProgramAddressSync(
      [Buffer.from("config"), otherCollection.publicKey.toBuffer()], PROGRAM,
    );
    await send(instruction(CORE, [
      meta(otherCollection.publicKey, true, true), meta(user), meta(user, true, true), meta(SYSTEM),
    ], Buffer.concat([Buffer.from([1]), str("Other"), str(""), Buffer.from([0])])), [otherCollection]);
    await send(instruction(CORE, [
      meta(otherCollection.publicKey, true), meta(user, true, true),
      meta(user, false, true), meta(SYSTEM), meta(CORE),
    ], Buffer.concat([Buffer.from([3, 6, 1, 0, 0, 0]), str("existing"), str("preserved"), Buffer.from([0])])));
    await send(SystemProgram.transfer({ fromPubkey: user, toPubkey: attacker.publicKey, lamports: 1_000_000_000 }));
    const initialize = (authority) => instruction(PROGRAM, [
      meta(authority, true, true), meta(otherConfig, true), meta(otherCollection.publicKey, true),
      meta(otherMint.publicKey, true, true), meta(TOKEN_PROGRAM_ID), meta(CORE), meta(SYSTEM), meta(SYSVAR_RENT_PUBKEY),
    ], Buffer.concat([discriminator("initialize_config"), u64(100)]));
    const denied = await send(initialize(attacker.publicKey), [attacker, otherMint], true);
    assert.match(denied.meta.logMessages.join("\n"), /NotCollectionAuthority/);
    await send(initialize(user), [otherMint]);
    assert.equal(await count(otherCollection.publicKey), "0");
    assert.equal(await count(), "0");
    const otherAsset = Keypair.generate();
    await send(instruction(CORE, [
      meta(otherAsset.publicKey, true, true), meta(otherCollection.publicKey, true), meta(user, false, true),
      meta(user, true, true), meta(user), meta(CORE), meta(SYSTEM), meta(CORE),
    ], Buffer.concat([Buffer.from([0, 0]), str("Other NFT"), str(""), Buffer.from([0])])), [otherAsset]);
    await send(instruction(PROGRAM, [
      meta(user, true, true), meta(otherConfig), meta(otherAsset.publicKey, true),
      meta(otherCollection.publicKey, true), meta(position(otherAsset.publicKey), true),
      meta(CORE), meta(SYSTEM),
    ], Buffer.concat([discriminator("stake_nft"), otherCollection.publicKey.toBuffer()])));
    assert.equal(await count(otherCollection.publicKey), "1");
    const [other] = getCollectionV1AccountDataSerializer().deserialize((await client.getAccount(otherCollection.publicKey)).data);
    assert.equal(other.attributes.attributeList.find((entry) => entry.key === "existing").value, "preserved");
    assert.equal(await count(), "0");

    const invalidCollection = Keypair.generate();
    const invalidMint = Keypair.generate();
    const [invalidConfig] = PublicKey.findProgramAddressSync(
      [Buffer.from("config"), invalidCollection.publicKey.toBuffer()], PROGRAM,
    );
    await send(instruction(CORE, [
      meta(invalidCollection.publicKey, true, true), meta(user), meta(user, true, true), meta(SYSTEM),
    ], Buffer.concat([Buffer.from([1]), str("Invalid"), str(""), Buffer.from([0])])), [invalidCollection]);
    await send(instruction(CORE, [
      meta(invalidCollection.publicKey, true), meta(user, true, true),
      meta(user, false, true), meta(SYSTEM), meta(CORE),
    ], Buffer.concat([Buffer.from([3, 6, 1, 0, 0, 0]), str("total_staked"), str("1"), Buffer.from([0])])));
    const invalid = await send(instruction(PROGRAM, [
      meta(user, true, true), meta(invalidConfig, true), meta(invalidCollection.publicKey, true),
      meta(invalidMint.publicKey, true, true), meta(TOKEN_PROGRAM_ID), meta(CORE), meta(SYSTEM), meta(SYSVAR_RENT_PUBKEY),
    ], Buffer.concat([discriminator("initialize_config"), u64(100)])), [invalidMint], true);
    assert.match(invalid.meta.logMessages.join("\n"), /InvalidCollectionAccount/);
    assert.equal(await count(invalidCollection.publicKey), "1");
    assert.equal(await client.getAccount(invalidConfig), null);
  });

  await t.test("collection count, freezing, and unstaking", async () => {
    assert.equal(await count(), "0");
    for (const asset of assets) await send(createAsset(asset.publicKey), [asset]);
    const wrongCollection = stake(assets[0].publicKey);
    wrongCollection.data = Buffer.concat([discriminator("stake_nft"), Keypair.generate().publicKey.toBuffer()]);
    const wrong = await send(wrongCollection, [], true);
    assert.match(wrong.meta.logMessages.join("\n"), /CollectionMismatch/);
    assert.equal(await count(), "0");
    await send(stake(assets[0].publicKey));
    assert.equal(await count(), "1");
    await send(stake(assets[1].publicKey));
    assert.equal(await count(), "2");
    const [decoded] = getAssetV1AccountDataSerializer().deserialize((await client.getAccount(assets[0].publicKey)).data);
    assert.equal(decoded.freezeDelegate.frozen, true);
    assert.equal(decoded.burnDelegate.authority.type, "Address");
    assert.equal(decoded.burnDelegate.authority.address, config.toBase58());
    await send(transfer(assets[0].publicKey), [], true);
    await send(removeBurnDelegate(assets[1].publicKey), [], true);
    await send(unstake(assets[1].publicKey));
    assert.equal(await count(), "1");
    assert.equal(await client.getAccount(position(assets[1].publicKey)), null);
    await send(transfer(assets[1].publicKey));
  });

  await t.test("claims mint only elapsed whole days without unlocking", async () => {
    const attacker = Keypair.generate();
    await send(SystemProgram.transfer({ fromPubkey: user, toPubkey: attacker.publicKey, lamports: 1_000_000_000 }));
    const unauthorized = claim(assets[0].publicKey);
    unauthorized.keys[0] = meta(attacker.publicKey, true, true);
    const rejected = await send(unauthorized, [attacker], true);
    assert.match(rejected.meta.logMessages.join("\n"), /UnauthorizedCaller/);
    const unauthorizedBurn = burn(assets[0].publicKey);
    unauthorizedBurn.keys[0] = meta(attacker.publicKey, true, true);
    const rejectedBurn = await send(unauthorizedBurn, [attacker], true);
    assert.match(rejectedBurn.meta.logMessages.join("\n"), /UnauthorizedCaller/);
    const wrongMint = claim(assets[0].publicKey);
    const otherMint = Keypair.generate().publicKey;
    context.setAccount(otherMint, await client.getAccount(mint.publicKey));
    wrongMint.keys[6] = meta(otherMint, true);
    const rejectedMint = await send(wrongMint, [], true);
    assert.match(rejectedMint.meta.logMessages.join("\n"), /ConstraintHasOne/);
    const early = await send(claim(assets[0].publicKey), [], true);
    assert.match(early.meta.logMessages.join("\n"), /RewardAlreadyClaimed/);
    const clock = await client.getClock();
    context.setClock(new Clock(clock.slot, clock.epochStartTimestamp, clock.epoch, clock.leaderScheduleEpoch, clock.unixTimestamp + 129_600n));
    await send(claim(assets[0].publicKey));
    assert.equal(await balance(), 100n);
    await send(claim(assets[0].publicKey), [], true);
    await send(transfer(assets[0].publicKey), [], true);
    const next = await client.getClock();
    context.setClock(new Clock(next.slot, next.epochStartTimestamp, next.epoch, next.leaderScheduleEpoch, next.unixTimestamp + 43_200n));
    await send(claim(assets[0].publicKey));
    assert.equal(await balance(), 200n);
  });

  await t.test("burn through delegate destroys the asset and decrements the collection", async () => {
    const clock = await client.getClock();
    context.setClock(new Clock(clock.slot, clock.epochStartTimestamp, clock.epoch, clock.leaderScheduleEpoch, clock.unixTimestamp + 172_800n));
    // Force an inconsistent count to exercise rollback after the Core burn CPI.
    const original = await client.getAccount(collection.publicKey);
    const corrupted = Buffer.from(original.data);
    const key = Buffer.concat([Buffer.from([12, 0, 0, 0]), Buffer.from("total_staked")]);
    const offset = corrupted.indexOf(key);
    assert.notEqual(offset, -1);
    const valueOffset = offset + key.length;
    assert.equal(corrupted.readUInt32LE(valueOffset), 1);
    assert.equal(corrupted[valueOffset + 4], "1".charCodeAt(0));
    corrupted[valueOffset + 4] = "0".charCodeAt(0);
    context.setAccount(collection.publicKey, { ...original, data: corrupted });
    const failure = await send(burn(assets[0].publicKey), [], true);
    assert.match(failure.meta.logMessages.join("\n"), /CollectionStatsUnderflow/);
    assert.match(failure.meta.logMessages.join("\n"), /Instruction: Burn\n/);
    assert.match(failure.meta.logMessages.join("\n"), /owner_managed\/burn_delegate\.rs.*Approve/);
    assert.equal(await balance(), 200n);
    assert.ok(await client.getAccount(position(assets[0].publicKey)));
    const [stillStaked] = getAssetV1AccountDataSerializer().deserialize((await client.getAccount(assets[0].publicKey)).data);
    assert.equal(stillStaked.freezeDelegate.frozen, true);
    context.setAccount(collection.publicKey, original);

    await send(burn(assets[0].publicKey));
    assert.equal(await balance(), 1400n);
    assert.equal(await count(), "0");
    const burned = await client.getAccount(assets[0].publicKey);
    assert.deepEqual(Buffer.from(burned.data), Buffer.from([0]));
    assert.equal(await client.getAccount(position(assets[0].publicKey)), null);
    await send(burn(assets[0].publicKey), [], true);
    await send(transfer(assets[0].publicKey), [], true);
  });
});
