---
name: desktop-control
description: Operate Windows desktop applications safely, accurately, and with minimal token usage using Windfall's UIA-first inspector, Set-of-Mark vision, batched actions, Guide Mode overlay, and zero-token macros.
---

# Windfall Desktop Control Playbook

Use this skill whenever the user asks you to inspect, guide them through, or automate actions in native Windows apps, browsers, or across multiple windows.

## Optimal Low-Token Workflow

1. **Check macros first for repeated tasks:** Call `desktop_macro_list` if the user mentions a saved routine; running a local macro executes deterministically with zero extra LLM turns.
2. **Locate target window:** Call `desktop_list_windows` only if the target app is not already foreground.
3. **Inspect UIA tree first:** Call `desktop_inspect` on the target window. Use the returned `[id]` values directly in `desktop_act_batch` (`ClickId`, `DoubleClickId`, `RightClickId`).
4. **Fall back to Set-of-Mark vision only when needed:** Call `desktop_screenshot` with `annotateSetOfMark: true` and `skipIfUnchanged: true` when UIA elements are missing or ambiguous. Map visual coordinates back to physical pixels using `sourceBounds.x + (imgX / scaleX)`.
5. **Batch cleanly:** Combine 2-6 deterministic steps into one `desktop_act_batch` call ending with `WaitUiChange` so you verify state in one round trip.
6. **Guide vs. Drive:**
   - User asks *"where is X?"* / *"show me how to Y"* -> call `desktop_inspect`, then `desktop_overlay_guide` with `Ring` or `Arrow` annotations using the element's `bounds`.
   - User asks *"do X"* -> execute via `desktop_act_batch`.
7. **Distill repeated workflows:** After a successful multi-step workflow the user says they'll repeat, offer to call `desktop_macro_save_last` with a short `voiceTriggers` phrase so next time it runs locally for 0 tokens.
