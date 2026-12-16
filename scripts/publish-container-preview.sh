#!/usr/bin/env bash
set -euo pipefail

[[ $SHA =~ ^[0-9a-f]{40}$ ]]
image="$REGISTRY_IMAGE:preview-$SHA"
if [[ -n $PR ]]; then
  [[ $PR =~ ^[1-9][0-9]*$ ]]
  image="$REGISTRY_IMAGE:pr-$PR-$SHA"
fi

inspect() {
  docker buildx imagetools inspect "$image" --format '{{.Manifest.Digest}}'
}

# Reuse the original digest on reruns. Only a missing manifest permits a push.
if ! digest=$(inspect 2>&1); then
  case $digest in
    *'not found'*|*'manifest unknown'*) ;;
    *) echo "$digest" >&2; exit 1 ;;
  esac
  docker tag "$LOCAL_IMAGE" "$image"
  docker push "$image"
  digest=$(inspect)
fi
[[ $digest =~ ^sha256:[0-9a-f]{64}$ ]]
echo "\`$image@$digest\`" >> "$GITHUB_STEP_SUMMARY"

[[ -n $PR ]] || exit 0
head=$(gh api "repos/$GITHUB_REPOSITORY/pulls/$PR" --jq 'select(.state == "open") | .head.sha')
if [[ $head == "$SHA" ]]; then
  docker buildx imagetools create --prefer-index=false --tag "$REGISTRY_IMAGE:pr-$PR" "$REGISTRY_IMAGE@$digest"
  echo "Updated \`$REGISTRY_IMAGE:pr-$PR\`" >> "$GITHUB_STEP_SUMMARY"
fi
