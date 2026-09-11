#!/usr/bin/env bash
set -euo pipefail

# HouseCat's two pinned dependencies come from this private repository.
# Scope the credential to that repository, never to all GitHub downloads.
if [[ -n "${HOUSECAT_SHARED_STACK_DEPLOY_KEY:-}" ]]; then
  key_dir="${RUNNER_TEMP:?RUNNER_TEMP is required}/housecat-shared-stack"
  if command -v cygpath >/dev/null 2>&1; then key_dir=$(cygpath -u "$key_dir"); fi
  mkdir -p "$key_dir"
  printf '%s\n' "$HOUSECAT_SHARED_STACK_DEPLOY_KEY" > "$key_dir/id_ed25519"
  chmod 600 "$key_dir/id_ed25519"
  # GitHub's published Ed25519 key, verified through https://api.github.com/meta.
  printf '%s\n' 'github.com ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl' > "$key_dir/known_hosts"
  printf "GIT_SSH_COMMAND=ssh -i '%s/id_ed25519' -o IdentitiesOnly=yes -o StrictHostKeyChecking=yes -o UserKnownHostsFile='%s/known_hosts'\n" "$key_dir" "$key_dir" >> "${GITHUB_ENV:?GITHUB_ENV is required}"
  git config --global url.ssh://git@github.com/splatterfacegames/jethaforge.insteadOf \
    https://github.com/splatterfacegames/jethaforge
  exit 0
fi

if [[ -z "${HOUSECAT_SHARED_STACK_READ_TOKEN:-}" ]]; then
  echo '::error::Set HOUSECAT_SHARED_STACK_DEPLOY_KEY to a read-only shared-stack deploy key, or HOUSECAT_SHARED_STACK_READ_TOKEN to a credential with Contents: read access to splatterfacegames/jethaforge.'
  exit 1
fi

# Drop checkout's repo-scoped GITHUB_TOKEN extraheader — it shadows the
# credential helper for any github.com fetch made from this worktree.
git config --local --unset-all http.https://github.com/.extraheader || true
git config --global url."https://github.com/".insteadOf "ssh://git@github.com/"
git config --global url."https://github.com/".insteadOf "git@github.com:"
git config --global credential.helper \
  "!f() { echo \"username=x-access-token\"; echo \"password=$HOUSECAT_SHARED_STACK_READ_TOKEN\"; }; f"
git ls-remote https://github.com/splatterfacegames/jethaforge.git HEAD >/dev/null
