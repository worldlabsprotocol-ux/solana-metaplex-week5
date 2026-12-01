# Submission status

The mandatory lifecycle passed the runtime tests described in
[TEST_PLAN.md](TEST_PLAN.md). The optional Oracle challenge was not started.

Before submitting:

1. Review the assignment's required submission format and include the source,
   lockfiles, test file, and reproducible test instructions.
2. The declared program ID now matches the tested local keypair, kept outside
   the repository. Securely back it up if deployment is required; never submit
   the private key. See the README for using a different keypair.
3. If an Anchor-generated IDL or `anchor test` is required, resolve the IDL
   validator failure and verify the matching Anchor CLI workflow. Anchor CLI
   1.1.2 IDL generation failed on ambiguous external Core account
   discriminators. Anchor CLI 0.30.1 was unavailable; its installation attempt
   ran out of temporary space, and a disk-backed retry was stopped during
   compilation. Direct SBF build and bankrun tests passed instead.
4. Confirm the repository is pushed and accessible to the intended reviewer.

Known scope limits: staking requires no existing FreezeDelegate or BurnDelegate
plugin. Existing incompatible asset plugins are not migrated. See the README
for collection initialization constraints, trust model and test prerequisites.
