#!/usr/bin/env bash
set -euo pipefail

# housecat-core depends on byron-formats and byron-core from the private
# repository jethac/byron. This gives cargo read access to that repository
# and nothing else: the credential is a read-only deploy key, and the URL
# rewrite below matches jethac/byron only.
#
# Run after scripts/configure-shared-stack-auth.sh. That script may already
# have exported a GIT_SSH_COMMAND for the shared-stack deploy key; this one
# replaces it with an ssh config that carries both keys under separate host
# names, because GitHub accepts the first deploy key offered and then refuses
# the repository it does not belong to.

if [[ -z "${HOUSECAT_BYRON_DEPLOY_KEY:-}" ]]; then
  echo '::error::Set HOUSECAT_BYRON_DEPLOY_KEY to a read-only deploy key for jethac/byron.'
  exit 1
fi

runner_temp="${RUNNER_TEMP:?RUNNER_TEMP is required}"
if command -v cygpath >/dev/null 2>&1; then runner_temp=$(cygpath -u "$runner_temp"); fi
key_dir="$runner_temp/housecat-byron"
mkdir -p "$key_dir"
printf '%s\n' "$HOUSECAT_BYRON_DEPLOY_KEY" > "$key_dir/id_ed25519"
chmod 600 "$key_dir/id_ed25519"
# GitHub's published Ed25519 key, verified through https://api.github.com/meta.
printf '%s\n' 'github.com ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl' > "$key_dir/known_hosts"

# `byron-deploy` is a name for github.com that selects the Byron key.
{
  printf 'Host byron-deploy\n'
  printf '  HostName github.com\n'
  printf '  HostKeyAlias github.com\n'
  printf '  User git\n'
  printf '  IdentityFile %s/id_ed25519\n' "$key_dir"
  printf '  IdentitiesOnly yes\n'
  printf '  StrictHostKeyChecking yes\n'
  printf '  UserKnownHostsFile %s/known_hosts\n' "$key_dir"
  # Keep the shared-stack deploy key working for plain github.com, if the
  # earlier step installed one.
  shared_key="$runner_temp/housecat-shared-stack/id_ed25519"
  if [[ -f "$shared_key" ]]; then
    printf 'Host github.com\n'
    printf '  User git\n'
    printf '  IdentityFile %s\n' "$shared_key"
    printf '  IdentitiesOnly yes\n'
    printf '  StrictHostKeyChecking yes\n'
    printf '  UserKnownHostsFile %s/known_hosts\n' "$key_dir"
  fi
} > "$key_dir/ssh_config"
chmod 600 "$key_dir/ssh_config"

printf "GIT_SSH_COMMAND=ssh -F '%s/ssh_config'\n" "$key_dir" >> "${GITHUB_ENV:?GITHUB_ENV is required}"

# The URL rewrite is passed through the job's environment, not written to the
# global git config: the runners are self-hosted, and a rewrite left behind
# would send every later job on the machine that fetches jethac/byron to an
# ssh host name only this job can resolve.
index="${GIT_CONFIG_COUNT:-0}"
{
  printf 'GIT_CONFIG_COUNT=%s\n' "$((index + 1))"
  printf 'GIT_CONFIG_KEY_%s=url.ssh://git@byron-deploy/jethac/byron.insteadOf\n' "$index"
  printf 'GIT_CONFIG_VALUE_%s=https://github.com/jethac/byron\n' "$index"
} >> "$GITHUB_ENV"
