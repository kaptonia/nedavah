#!/bin/sh
# 查过隐私再提交：tools/commit.sh "Title"
cd "$(dirname "$0")/.."; git add -A; if git diff --cached -- . ':!tools/commit.sh' | grep -nE '^\+.*(/Users/[a-z]+/|/Volumes/|/private/tmp|claude-tmp|@gmail|@icloud|ghp_|github_pat)'; then echo 有不该进的东西; exit 1; fi
D=$(date -u +%Y-%m-%dT%H:%M:%S+0000); GIT_AUTHOR_DATE=$D GIT_COMMITTER_DATE=$D git -c user.name=kaptonia -c user.email=kaptonia@users.noreply.github.com commit -qm "$1" -m "Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>" && git log --oneline | head -1
