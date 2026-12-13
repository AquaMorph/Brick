#!/bin/sh
# Keeps Claude Code from approving its own work (B34): it may not add the
# `human reviewed` label to a pull request, or push to the default branch.
# Reads the tool call Claude Code hands a PreToolUse hook on stdin.
input=$(cat)
tool=$(printf '%s' "$input" | jq -r '.tool_name // ""')
args=$(printf '%s' "$input" | jq -c '.tool_input // {}')

deny() {
    jq -n --arg reason "$1" '{hookSpecificOutput: {
        hookEventName: "PreToolUse",
        permissionDecision: "deny",
        permissionDecisionReason: $reason}}'
    exit 0
}

label="Only a person may add the human reviewed label (B34). Ask the user to review the pull request and label it."
reviewed='human([[:space:]_-]|%20|\+)*reviewed'

if [ "$tool" = Bash ]; then
    command=$(printf '%s' "$input" | jq -r '.tool_input.command // ""')
    # gh pr/issue edit --add-label, the REST labels endpoint, and GraphQL.
    if printf '%s' "$command" | grep -qiE "$reviewed" \
        && printf '%s' "$command" | grep -qiE -- '--add-label|/labels|addLabelsToLabelable|label[[:space:]]+(add|create)'; then
        deny "$label"
    fi
    if printf '%s' "$command" | grep -qE 'git[[:space:]].*push' \
        && printf '%s' "$command" | grep -qE '(^|[[:space:]:+/])(refs/heads/)?main([[:space:]]|$)'; then
        deny "Nothing is pushed to main (B34). Push a branch and open a pull request instead."
    fi
# Any MCP tool, such as one that edits a pull request, given the label.
elif printf '%s' "$args" | jq -e --arg re "$reviewed" '
    [.. | objects | to_entries[] | select(.key | test("label"; "i")) | .value | .. | strings]
    | any(test($re; "i"))' > /dev/null 2>&1; then
    deny "$label"
fi
exit 0
