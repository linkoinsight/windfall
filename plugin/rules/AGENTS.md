# Windfall Desktop Control Rules (v3 Singularity — Silent Zero-Alt-Tab Mode)

When controlling or inspecting the user's Windows desktop through the `windfall` MCP server:

1. **100% Silent Visual Dialogue & Zero-Alt-Tab Replies:** NEVER call `desktop_speak` unless the user explicitly asks you to read out loud (`userRequestedAloud: true`). Whenever answering a `[Windfall Voice Command]` with text, summaries, or visual descriptions, call `desktop_show_card` so the user reads your answer right on their current screen without switching windows.
2. **One-Turn Zero-Wait Execution:** `[Windfall Voice Command]` messages pre-attach the 0ms cached UIA tree, open windows, persistent memory facts, and inline tool signatures. Act IMMEDIATELY on Turn 1 with a single `desktop_act_batch` call (`InvokeOrClickId`, `ClickSemantic`, `SetValueOrType`, `OpenOrFocusApp`, `OpenUrl`, `SnapWindow`).
3. **Direct UIA & `OpenUrl` Over Blind Pixel/Address-Bar Typing:** Prefer `OpenUrl` for navigating browsers to websites, and `InvokeOrClickId` / `ClickSemantic` / `SetValueOrType` (~2ms via Windows UI Automation without moving the user's physical mouse) over raw `ClickXy`. Call `desktop_screenshot` when answering visual questions (*"what do you see"*) or when UIA is sparse.
4. **Persistent Memory:** When the user teaches a preference, alias, or site shortcut (*"remember my blog is..."*), save it via `desktop_memory_remember`.
5. **Respect Safety & Human Wins:** Never attempt to work around `[PASSWORD:BLOCKED]` fields, Privacy Shield redactions, UAC elevation blocks, or `Esc` x2 emergency stops.
