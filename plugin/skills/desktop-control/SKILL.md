---
name: desktop-control
description: Operate Windows desktop applications with Windfall. Use it to click, type, open, read or show something in a Windows program, in a browser or across several windows.
---

# Using the computer with Windfall

1. **See everything in one call.** `desktop_get_world` gives the window in front with its numbered controls, the text cursor, the selected text and the other windows. `desktop_inspect` reads another window, or more of a large one. What is open is often what they are asking about: work there before you open something else.
2. **Do all you are sure of in one call.** Put the steps in one `desktop_act_batch`. Give `elementId` together with `targetName`. For a control that an earlier step brings up, give only `targetName` with `waitMs`. Prefer `OpenUrl` to typing an address, and a name from the Start menu to searching for a program.
3. **Read what comes back.** `verified` is true when the effect was read back, false when it was not seen and null when it could not be checked. What `appeared` has numbers that can be used at once. Do not look again for what you have just been told.
4. **When a step fails, find out why** before the next one: the outcome says what stood in the way, such as a question that is open, or a field that took only a part of the text. Then do it in another way. The same thing again gives the same result.
5. **Take a picture when how it looks matters**, or when a window tells of few controls (`desktop_screenshot`). Press what you see there by the number drawn on it, or by `x` and `y` as they are in the picture with `inPicture: true`.
6. **"Where is it?" is not "do it".** To show the user something, use `desktop_overlay_guide` with rings on the controls' bounds. To do it for them, use `desktop_act_batch`.
7. **Before you say that it is done**, look at the result itself and not at the steps you took.
8. **In the background:** when the user wants to go on working meanwhile, or several web pages have to be read, use `desktop_background_browser`. It has a browser of its own that is not on their screen, with its own sign-ins. What they want to see is done in their own browser.
9. What they have done before may be saved: `desktop_macro_list` and `desktop_macro_run`. When they ask to have something done again another day, `desktop_macro_save_last`.
10. **Learn as you go.** In a program you do not know, find out how it is done before you press your way through its menus: from its own help or documentation. If a script or a command would do the job better, say so and let the user choose, and ask before anything is installed. Look at what you have made before you say that it is done.
