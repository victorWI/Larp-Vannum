Download **Vannum-Setup.exe** and run it. It also updates an older Vannum and keeps your saves and settings. The zip is the same program without an installer.

- **New in 0.5.0 beta**, three things to test. Each has its own line in `vannum.ini` and goes off with `0`:
  - `LARP_AUTO_DETAIL`: the draw distance follows the frame rate. Under 30 fps it goes down in steps, with room to spare it comes back. It changes without a freeze, which the render resolution does not.
  - `LARP_RT_SPREAD_UPDATES`: moving shapes in reflections are updated every second frame, half of them each frame.
  - `LARP_ALIAS_TILED`: the picture's working buffers share video memory in small tiles.
- New in 0.4.3: each frame's small updates go to the graphics card on one queue instead of two. The card stood still about 4 ms a frame waiting for the second one on an RX 6650 XT. `LARP_UPLOADS_IN_LINE = 0` in `vannum.ini` goes back. The launcher shows Vannum's own version, without the VODKA buttons.
- New in 0.4.2: fixes the crash (0x887A0006) right after the loading screen on RX 6000 cards. Ray tracing now waits until the card has finished the world's first scene data. New installs render at 960x540 and scale up, as LarpCity did.
- New in 0.4.1: pressing Play or Prepare downloads the files Vannum needs (Direct3D, FSR, SDL) by itself. 0.4.0 stopped with Direct3D error 0x887E0003 until you installed them under System.
- New look for the launcher, in the colours of the logo. The in-game panels (F9, F10) use them too.
- One-click installer, with shortcuts for measuring and for collecting logs.
- 1 GB of RAM for unpacked game data instead of 512 MB, so places you come back to load more smoothly.
- From before: steady texture pool, video memory priorities, F12 reload, measuring runs.

Built on VODKA 0.7.7. You need your own copy of the game.
