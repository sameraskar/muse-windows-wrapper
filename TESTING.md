# Testing Muse 0.1.3 on SAM_11

This script is written for you, not for a developer. Do the steps in order and
write the result in the table. Nothing here needs a command prompt except where
it says so.

## Before you start

- Download the installer from the GitHub Actions run for the build you are
  testing, or from the release page. The file is
  `Muse_0.1.3_x64-setup.exe`.
- Have Task Manager ready (right click the taskbar, Task Manager).
- Have a stopwatch or a phone timer ready.
- For the memory baseline, open muse.ai in Thorium in app mode so you compare
  like with like.

## Install

1. Double click `Muse_0.1.3_x64-setup.exe`.
2. Windows SmartScreen appears because the installer is unsigned. Choose **More
   info**, then **Run anyway**. This is expected for this build.
3. The installer is per user and does not ask for an administrator password.
   Finish it, then start **Muse** from the Start menu.

Write down the SmartScreen text if it says anything unusual.

## Test 1: sign in, and does it stick

1. Sign in to muse.ai in the Muse window. With 0.1.1 the Meta sign-in pages
   stay inside the Muse window: facebook.com, meta.com and instagram.com are
   allowed there, subdomains included. If the sign-in still opens in your
   browser, note the blocked host from the log (Test 5 explains where it is).
2. Close the window with X. Right click the tray icon, choose **Quit Muse**.
3. Start Muse again. You should still be signed in.
4. Set `hidden_threshold_minutes` to `1` in the config file (see Test 6 for the
   path), quit Muse, start it, hide the window with `Ctrl+Alt+M`, wait two
   minutes, then press `Ctrl+Alt+M`.
5. The window is recreated and you should still be signed in.

## Test 2: microphone

1. Use voice input on muse.ai.
2. The site should get the microphone without a Windows permission dialog
   appearing over and over. Muse grants microphone to muse.ai only; other sites
   never reach it.
3. Restart Muse, use voice input again. It should work without asking again.
4. Hide for two minutes so the WebView is destroyed, summon it, use voice input
   again. It should still work.

## Test 3: uploading files

1. Drag a file from Explorer into the muse.ai chat and drop it. It should upload
   through the page's own upload handling.
2. Use the page's attach button and pick a file in the Windows file picker. It
   should upload.
3. Drag a whole folder in. Write down what happens, either way; Muse does not
   change the site's behaviour.

## Test 4: downloading

1. Ask muse.ai for a download.
2. The file should appear in your Downloads folder with its real name, and a
   Windows notification should appear when it finishes.
3. Download the same file again. The new copy must be `name (1).ext` and the
   first file must still be there. A third download makes `name (2).ext`.
4. If no notification appeared, look in the log for `notification shown` or
   `could not show notification`. If it says `notification shown`, Windows
   accepted the toast and something hid it: check Focus Assist (turn it off or
   set it to priority only), and Settings, System, Notifications, Muse, which
   must be on. Only a `could not show notification` line is a Muse failure.
5. Right click the tray icon, choose **Open Downloads folder**. Explorer should
   open there.

## Test 5: external links and blocked origins

1. Click a github.com link in muse.ai with a normal click. It should open in
   your default browser exactly once, not inside the Muse window.
2. Repeat with Ctrl+click. Same result: one browser window.
3. The log should show `click forwarding script registered`, then `new window
   requested origin=`, then `opened in the default browser`.
4. An allowlisted link (anything on muse.ai, facebook.com, meta.com or
   instagram.com) must still open inside Muse, and a `#anchor` link must not open
   a browser.
5. If a link still does nothing, send Samer the log tail: the three lines above
   say which layer stopped it.

## Test 6: hide, destroy, summon, over and over

Log file: `%LOCALAPPDATA%\com.samer.musewrapper\logs\muse.log`
Config file: `%LOCALAPPDATA%\com.samer.musewrapper\config.json`

1. Press `Ctrl+Alt+M` ten times, slowly. The window should hide and show each
   time, with no second window and no freeze.
2. Set `hidden_threshold_minutes` to `1`, quit Muse, start it again.
3. Hide the window and wait two minutes. The window should be gone from the task
   bar and only the tray icon should remain.
4. Press `Ctrl+Alt+M`. One window should come back, reloading muse.ai.
5. Do steps 3 and 4 five times. No duplicate windows, no hang, no "not
   responding".
6. While the window is destroyed, launch Muse again from the Start menu. It
   should summon the existing instance, not start a second one.
7. While the window is destroyed, use the tray menu **Open Muse**. Same result.
8. Turn **Keep ready** on and repeat step 3. After two minutes the window should
   stay hidden but still exist, and summon should be instant.
9. Turn **Keep ready** back off.

## Test 7: memory

Measure the sum of every Muse process, including the WebView2 children.

1. Open Task Manager, Details tab. Add the **Working set (memory)** and
   **Private working set** columns if they are not shown.
2. With Muse visible and idle for a minute, add up every `muse-wrapper.exe` and
   every `msedgewebview2.exe` process that belongs to Muse. Record both totals.
3. Press `Ctrl+Alt+M`, wait five minutes, measure again.
4. Wait past the threshold with the window still hidden, measure again. Only the
   small shell should remain.
5. Do the same measurement for muse.ai open in Thorium app mode and idle.
6. If your tool shows GPU memory, record that too.

| Measurement | Working set (MB) | Private working set (MB) | GPU memory (MB) |
| --- | --- | --- | --- |
| Muse visible, idle |  |  |  |
| Muse hidden 5 minutes (suspended) |  |  |  |
| Muse hidden past threshold (destroyed) |  |  |  |
| muse.ai in Thorium app mode, idle |  |  |  |

## Test 8: summon speed

Use a stopwatch. Time from the key press to the moment the window is usable.

| Case | Try 1 (s) | Try 2 (s) | Try 3 (s) |
| --- | --- | --- | --- |
| Summon from suspended |  |  |  |
| Summon from destroyed |  |  |  |

## Test 9: GPU on versus off

1. With `gpu_acceleration` at `true`, note scrolling smoothness, video playback
   and any rendering glitches. Note the memory numbers from Test 7.
2. Set `gpu_acceleration` to `false` in the config. Quit Muse and start it
   again. Muse uses a separate profile here, so sign in again.
3. Repeat the same checks and the same measurements.
4. Write down which one you want as the default.

| Mode | Sign-in needed again | Glitches | Scrolling | Memory (MB) |
| --- | --- | --- | --- | --- |
| GPU on | no |  |  |  |
| GPU off | yes |  |  |  |

## Results table

| # | Test | Pass or fail | Notes |
| --- | --- | --- | --- |
| 0 | Installer runs, SmartScreen warning is the only prompt |  |  |
| 1 | Sign in persists across restart and destroy/recreate |  |  |
| 2 | Microphone works and is remembered |  |  |
| 3 | File drop, attach picker, folder drop noted |  |  |
| 4 | Download lands in Downloads, toast appears, no overwrite |  |  |
| 5 | External link opens in the default browser, log reviewed |  |  |
| 6 | Repeated hide, destroy and summon without deadlock or duplicates |  |  |
| 7 | Memory measured for all three states and the Thorium baseline |  |  |
| 8 | Summon latency measured for suspended and destroyed |  |  |
| 9 | GPU on versus off compared on this driver |  |  |

## When something fails

Send back:

- the number of the test that failed,
- what you expected and what happened instead,
- the last 50 lines of `%LOCALAPPDATA%\com.samer.musewrapper\logs\muse.log`,
- your config file contents.

The log never contains page content, full URLs or anything you typed, so it is
safe to send.
