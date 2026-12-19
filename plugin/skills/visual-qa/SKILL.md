---
name: visual-qa
description: Closed-loop Windows UI testing and visual QA workflow: build, launch, inspect UIA tree, verify layout via cropped screenshots, exercise flows via batched actions, and fix visual or functional defects.
---

# Windfall Closed-Loop Visual QA

Use this skill when building or debugging a desktop app or local web UI on Windows and the user wants visual verification or automated interactive testing.

## Procedure

1. **Build & launch** the application under test.
2. **Focus & inspect:** Call `desktop_list_windows` to find the app HWND, `desktop_act_batch` with `FocusWindow`, then `desktop_inspect` to verify accessible labels, enabled states, and bounding boxes.
3. **Visual check:** Call `desktop_screenshot` (`scope: "active_window"`, `annotateSetOfMark: true`) to check alignment, clipping, contrast, and DPI scaling.
4. **Exercise interactions:** Run a compact `desktop_act_batch` sequence ending with `WaitUiChange`, then re-inspect to assert state transitions.
5. **Fix & re-verify:** If defects appear, edit the source code, rebuild, and re-run steps 2-4 until clean.
