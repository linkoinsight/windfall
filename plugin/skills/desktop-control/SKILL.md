---
name: desktop-control
description: Operate Windows desktop applications with Windfall. Use it to click, type, open, read or show something in a Windows program, in a browser or across several windows.
---

# Windfall Desktop Control Playbook

Use this skill whenever the user asks you to inspect, guide them through, or automate actions in native Windows apps, browsers, or across multiple windows.

## Optimal Low-Token Workflow

1. **A routine the user has saved comes first:** If they ask for something by a name of its own, look in `desktop_macro_list` and run it with `desktop_macro_run`. It needs no thinking, and asks before risky steps like everything else.
2. **Locate target window:** Call `desktop_list_windows` only if the target app is not already foreground.
3. **Inspect UIA tree first:** Call `desktop_inspect` on the target window. Use the returned `[id]` values directly in `desktop_act_batch` (`ClickId`, `DoubleClickId`, `RightClickId`).
4. **Fall back to Set-of-Mark vision only when needed:** Call `desktop_screenshot` with `annotateSetOfMark: true` and `skipIfUnchanged: true` when UIA elements are missing or ambiguous. Map visual coordinates back to physical pixels using `sourceBounds.x + (imgX / scaleX)`.
5. **Batch cleanly:** Combine 2-6 deterministic steps into one `desktop_act_batch` call ending with `WaitUiChange` so you verify state in one round trip.
6. **In the background:** When the user wants to go on working meanwhile, or several web pages have to be read, use `desktop_background_browser`. It has its own browser that is not on their screen, with its own sign-ins. What they want to see is done in their own browser.
7. **Guide vs. Drive:**
   - User asks *"where is X?"* / *"show me how to Y"* -> call `desktop_inspect`, then `desktop_overlay_guide` with `Ring` or `Arrow` annotations using the element's `bounds`.
   - User asks *"do X"* -> execute via `desktop_act_batch`.
8. **Save what will be repeated:** When the user says they will do the same again, offer to save it with `desktop_macro_save_last`, under a name in their own words. From then on they only have to say the name.
