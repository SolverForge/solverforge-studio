# Release Studio

On explicit request only, use a clean, synced `master` checkout with both
remotes (`studio` for GitHub and `git.local` for Forgejo). Set `FORGEJO_SCRIPTS`
to the operator directory containing `forgejo-common.sh`, `dispatch-workflow.sh`
and `push-branch.sh`. Use the Linux development environment, Xvfb, jq, gh with
workflow and release access, and csemver. Keep the checkout and its evidence
until publication is confirmed.

Run `make release RELEASE_AS=patch` for a patch, or `make release` for the
csemver default. The command rehearses in a disposable clone, prepares the
release commit without a tag, pushes it and checks development CI. GitHub builds
Linux, Windows and the [browser workspace](../../apps/studio/web/README.md) in
parallel. The web job runs Pi and the native workers, builds a custom model,
reloads the tested image and packs it with source, notices and a launcher.
Local `make pre-release` and Forgejo Linux qualification run sequentially to
avoid competing for disk. GitHub must pass the native Windows build, MSI and
installed Windows checks. Forgejo's Windows push checks are advisory. To test
a specific candidate on the local Windows runner, dispatch `windows-distribution.yml`
with its full commit ID. Neither Forgejo Windows workflow blocks publication.
GitHub signs the tested downloads and a manifest identifying the source.
Only after verification does csemver tag that commit. The publisher checks
each draft asset against its local SHA-256 before making the release public.

Run the same command again after a connection or publication failure. It
reuses the release commit, receipts in `evidence/release/`, and downloaded
packages. A runner outage leaves the release pending. GitHub retries an
isolated runner failure up to twice. For other infrastructure failures retry
the affected job on the original run. For a source failure, fix the code and
qualify a new commit. Never move a tag or overwrite a conflicting asset.

To recover an existing tag, use `make release RELEASE_TAG=v0.2.2 RELEASE_TREE=/path/to/clean/tag/checkout`
from current `master`. Both remotes must already point the tag at that checkout.
`QUALIFICATION_RUN` can identify a GitHub rehearsal whose workflow commit
landed unchanged. The source and workflow revisions are checked separately.
