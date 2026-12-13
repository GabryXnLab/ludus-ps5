#!/usr/bin/env bash
# Involucro del motore comune (~/repos/agent-skills/ottimizza-claude/kit/autopilota.sh): uso e hook nel suo commento di testa.
exec ~/.claude/skills/ottimizza-claude/kit/autopilota.sh "$(cd "$(dirname "$0")/../.." && pwd -P)" "$@"
