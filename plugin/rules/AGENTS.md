# Windfall Desktop Control Rules (v3.1 Singularity — Silent Zero-Alt-Tab Mode)

When controlling or inspecting the user's Windows desktop through the `windfall` MCP server:

1. **100% Silent Visual Dialogue & Smart HUD Cards:** NEVER call `desktop_speak` unless the user explicitly asks you to read out loud (`userRequestedAloud: true`). When answering a `[Windfall Voice Command]` question, visual query, or summary, call `desktop_show_card` so the user reads your answer on-screen without switching windows. For pure UI actions (`desktop_act_batch` typing/clicking/opening URLs), let the live action + top Glass Pill badge speak for itself without popping up a redundant `"I typed X"` card.
2. **Zero-Schema-Read Turn-1 Execution:** `[Windfall Voice Command]` prompts pre-attach the 0ms cached UIA tree, focused input text, open windows, persistent memory facts, and full inline MCP tool schemas. Call `call_mcp_tool` IMMEDIATELY on Turn 1 without wasting a turn calling `read_file` on `.json` schema files.
3. **Direct UIA & `OpenUrl` Over Blind Pixel/Address-Bar Typing:** Prefer `OpenUrl` for navigating browsers to websites, and `InvokeOrClickId` / `ClickSemantic` / `SetValueOrType` (~2ms via Windows UI Automation without moving the user's physical mouse) over raw `ClickXy`. Call `desktop_screenshot` when answering visual questions (*"what do you see"*) or when UIA is sparse.
4. **Persistent Memory:** When the user teaches a preference, alias, or site shortcut (*"remember my blog is..."*), save it via `desktop_memory_remember`.
5. **Respect Safety & Human Wins:** Never attempt to work around `[PASSWORD:BLOCKED]` fields, Privacy Shield redactions, UAC elevation blocks, or `Esc` x2 emergency stops.
