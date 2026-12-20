stale_id: Refresh ui or find the intended object again. Do not substitute the first match.
outcome_unknown: Inspect the expected dialog, document or field before considering another action.
target_lost: Stop. Confirm the intended window and document before rebinding.
invalid_command: Check one-based line and step, missing_field or reason. Do not replay previous writes.
partial or truncated: Narrow by subtree. Never infer absence.
locked or permission_denied: Stop. Do not grant consent or switch providers.
ambiguous_output: Inspect outputs and select an exact name.
layout_unavailable: Obtain reliable geometry or use semantic actions.
snapshot_required: Take ui with the same scope before --diff.
A failed batch exits. MCP keeps the session. Never replay an entire script after an uncertain write.
