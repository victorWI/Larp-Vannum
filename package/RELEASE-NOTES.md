Download **Vannum-Setup.exe** and run it. It also updates an older Vannum and keeps your saves and settings. The zip is the same program without an installer.

- **New in 0.5.5 beta**: the dips in streets with many lamps. Measured on the same street at the same time of day, five programs of bounced light took 27 ms a frame here, and everything else was as fast as always. They are now built the way LarpCity builds them.
  - F10 > Vannum > **Light programs** switches between five ways to build them while you play. Open F9 and watch the fps. After a new pick it takes a few seconds until it is built.
  - In a measuring run, **F12** tries all of them by itself in about two minutes while you stand still. It replaces the settings test, which found nothing.
- **New in 0.5.4 beta**: F10 has a page **Vannum** with every change of ours as a switch. Some work while you play, the rest after a restart, and the menu says which. An update keeps your choices. "All Vannum changes: off" runs plain VODKA to compare.
- New: **MEASURE-LARPCITY.cmd** (Start menu: "Vannum - measure LarpCity") starts the LarpCity on your PC with its own timing on. "Collect logs" takes its log along, to compare the two part by part.
- The automatic draw distance is off now. In the city it stood at its lowest all the time and gained no speed.
- Also new in 0.5.4 beta, for dips in busy and brightly lit places. Both come from comparing with LarpCity 1.3.1 on the same PC:
  - The picture's working buffers take far less video memory, packed as LarpCity does. Look at water edges: if you see red, blue or purple lines there, set `LARP_ALIAS_OVERLAP_LIMIT = 1` in `vannum.ini`.
  - Data the card still reads from normal RAM may use the freed space. On Windows 11 25H2 with Smart Access Memory part of it is written straight into video memory. How much this is worth is not measured yet: the log now lists what lies in normal RAM (`pc_pools`).
- **Fixed in 0.5.3 beta**: the game could get about 2.5 times slower after a setting that freezes for a moment (render resolution, light and shadow quality), and stay slow until a restart. The picture's working memory was made a second time and no longer fitted on an 8 GB card. It now goes back into the memory it already had. Picture quality is the same.
- The settings test (F12 in a measuring run) no longer touches the settings that freeze the game.
- The log shows how much of the game's graphics memory lies outside the card.
- **New in 0.5.2 beta**:
  - Small updates are written straight into video memory, with no copies to wait for. This needs a Windows 11 newer than 23H2 and Smart Access Memory on. Without them nothing changes.
  - Settings test: in a measuring run, stand still in a slow place and press **F12**. For about five minutes the game turns its own quality settings down one by one and back up, so the log shows which one is worth anything there. Nothing is saved. F12 again stops it.
  - A measuring run also compares the two newest changes by itself, on and off every five seconds. The draw distance stays still meanwhile.
  - "Collect logs" notes which slot speed your graphics card runs at.
- **New in 0.5.1 beta**: the F10 menu and the shader loading screen are redrawn in Vannum's own colours, with smooth letters.
  - Left and Right change a setting directly. Tab or LB/RB goes to the next page.
  - Rows that do nothing on your PC are gone: NVIDIA-only options on a Radeon, HDR levels without HDR.
  - What needs a restart or freezes for a moment says so. Everything else just takes effect.
- **New in 0.5.0 beta**, three things to test. Each has its own line in `vannum.ini`:
  - `LARP_AUTO_DETAIL`: the draw distance follows the frame rate. Under 30 fps it goes down in steps, with room to spare it comes back. It changes without a freeze, which the render resolution does not.
  - `LARP_RT_SPREAD_UPDATES`: moving shapes in reflections are updated every second frame, half of them each frame.
  - `LARP_ALIAS_TILED`: the picture's working buffers share video memory in small tiles. Off until you remove the `;` in front of it, so it can be tested alone.
- **Fixed in 0.5.0 beta**: 0.4.3 was slower, about 28 to 24 fps in the city. Its change to how small updates reach the graphics card is off again.
- New in 0.4.3: the launcher shows Vannum's own version, without the VODKA buttons.
- New in 0.4.2: fixes the crash (0x887A0006) right after the loading screen on RX 6000 cards. Ray tracing now waits until the card has finished the world's first scene data. New installs render at 960x540 and scale up, as LarpCity did.
- New in 0.4.1: pressing Play or Prepare downloads the files Vannum needs (Direct3D, FSR, SDL) by itself. 0.4.0 stopped with Direct3D error 0x887E0003 until you installed them under System.
- New look for the launcher, in the colours of the logo. The in-game panels (F9, F10) use them too.
- One-click installer, with shortcuts for measuring and for collecting logs.
- 1 GB of RAM for unpacked game data instead of 512 MB, so places you come back to load more smoothly.
- From before: steady texture pool, video memory priorities, F12 reload, measuring runs.

Built on VODKA 0.7.7. You need your own copy of the game.
