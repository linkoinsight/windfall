---
name: visual-qa
description: Try out a Windows program or a page the way a user would, with Windfall, and mend what is wrong. Build, start, look, use it, repair, and look again.
---

# Trying out a program with Windfall

1. **Build and start** what is to be tried.
2. **Read it:** `desktop_act_batch` with `OpenOrFocusApp`, then `desktop_get_world`. Does every control have a name that says what it does? Is what should be possible switched on?
3. **Look at it:** `desktop_screenshot` with `annotateSetOfMark: false`. Is anything cut off, on top of something else, hard to read or out of line? Try a small window, a large one, and dark mode.
4. **Use it** as somebody who has never seen it: the main thing it is for, from beginning to end, with `desktop_act_batch`. Then what goes wrong for people: nothing filled in, too long a text, the same button twice, closing in the middle.
5. **Repair, build and do the same again.** Compare the pictures from before and after. Say what was tried, what it showed, and what was not tried.
