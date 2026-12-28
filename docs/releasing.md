# Releasing

What the OpenTofu registry requires, who does it, and in which order. Taken from the source of
[opentofu/registry](https://github.com/opentofu/registry) in December 2026.

## What a release is made of

The registry reads the GitHub releases of the public repository `kernoid/terraform-provider-kernoid`. The tag is
`v<version>`, and the release holds:

| File | |
|---|---|
| `terraform-provider-kernoid_<version>_<os>_<arch>.zip` | The program `terraform-provider-kernoid_v<version>`, with licence, README and `licenses.txt`, the licences of what others made and is in it (`scripts/licenses.py`). For `darwin_arm64`, `linux_amd64`, `linux_arm64`, `windows_amd64`. |
| `terraform-provider-kernoid_<version>_manifest.json` | That the provider speaks protocol 6.0. Without it the registry assumes 5.0, and OpenTofu would refuse the provider. |
| `terraform-provider-kernoid_<version>_SHA256SUMS` | The hashes of the files above. |
| `terraform-provider-kernoid_<version>_SHA256SUMS.sig` | Its detached GPG signature, binary, not armoured. |

`scripts/package.py` makes all but the signature. `.github/workflows/release.yml` builds, tries each archive with
`tofu init`, signs, and leaves a **draft**.

## Once, by the maintainer

Each of these needs a person with rights in the organisation.

1. **Repository.** Create `kernoid/terraform-provider-kernoid`, public – the registry accepts no other name – and push
   `main`. Switch on private vulnerability reporting, and immutable releases, which the registry recommends.
2. **Signing key.** On a computer of your own, an RSA key of 4096 bits for signing only, that does not expire:

   ```sh
   export GNUPGHOME=$(mktemp -d)
   gpg --quick-generate-key "kernoid releases" rsa4096 sign never   # choose a passphrase
   gpg --armor --export "kernoid releases" > kernoid-releases.asc           # public: for step 5
   gpg --armor --export-secret-keys "kernoid releases" > secret.asc         # secret: for step 3
   ```

   Keep the secret key and its passphrase offline too: with another key every user has to be told. Which kinds of key
   beside RSA the registry and OpenTofu take is OPEN.
3. **Environment.** In the repository's settings create the environment `release`: only tags `v*`, approval by the team
   `core`. Give it the secrets `GPG_PRIVATE_KEY` (all of `secret.asc`) and `GPG_PASSPHRASE`. Then delete `secret.asc`.
4. **Membership.** Whoever submits must be a *public* member of the organisation (the organisation's page, People, own
   entry, Public) – the registry checks it.
5. **Submission.** After the first release is published, in the browser at
   [opentofu/registry](https://github.com/opentofu/registry/issues/new/choose) – only the forms work, not `gh` and not a
   pull request:
   - "Submit new Provider": `kernoid/terraform-provider-kernoid`;
   - "Submit new Provider Signing Key": namespace `kernoid`, the text of `kernoid-releases.asc`.

   A bot checks both and opens the pull requests. New versions are found by themselves afterwards.

## Every release

1. Set the version in `Cargo.toml` (`[workspace.package]`), run `cargo check` for the lock file and `python3 scripts/licenses.py`, and in `CHANGELOG.md`
   put the version and date over what was unreleased. Commit, push, wait for CI on `main`.
2. `git tag -s v<version> && git push origin v<version>` – a tag is for the maintainer to set.
3. Approve the environment `release` when the workflow asks.
4. Look at the draft: six files besides GitHub's own source archives plus the signature, seven in all. Check the
   signature with the public key:

   ```sh
   gpg --verify terraform-provider-kernoid_<version>_SHA256SUMS.sig terraform-provider-kernoid_<version>_SHA256SUMS
   ```
5. Publish it. A version cannot be changed any more once the registry has read it: a mistake is mended by the next one.

The macOS archive is built on the project's own Mac if it is online, else on GitHub's (job `mac`), from a fresh checkout.
The crates and the build lie outside of the home directory there, and a program that names it or the account is refused.

The programs are not signed for macOS or Windows; OpenTofu checks the hash and the signature above instead.
