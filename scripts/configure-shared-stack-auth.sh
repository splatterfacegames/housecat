#!/usr/bin/env bash
set -euo pipefail

# HouseCat's two pinned dependencies come from this private repository.
# Scope the credential to that repository, never to all GitHub downloads.
if [[ -z "${HOUSECAT_SHARED_STACK_READ_TOKEN:-}" ]]; then
  echo '::error::Set the HOUSECAT_SHARED_STACK_READ_TOKEN Actions secret to a credential with Contents: read access to jethac/tools-frontend-stack.'
  exit 1
fi

authorization=$(printf 'x-access-token:%s' "$HOUSECAT_SHARED_STACK_READ_TOKEN" | base64 | tr -d '\r\n')
echo "::add-mask::$authorization"
for repository in https://github.com/jethac/tools-frontend-stack https://github.com/jethac/tools-frontend-stack.git; do
  git config --global "http.$repository.extraheader" "AUTHORIZATION: basic $authorization"
done
git config --global url.https://github.com/jethac/tools-frontend-stack.git.insteadOf \
  ssh://git@github.com/jethac/tools-frontend-stack.git
