BRYCE REBORN

A new program that opens, edits and renders the scenes of Bryce 3D (MetaCreations, 1997) on today's
Windows and looks and works like the original.

You need your own copy of Bryce 3D. None of its files are in here: Bryce Reborn reads the interface,
the presets and the sample scenes out of your Bryce 3D folder and never writes into it.

STARTING

  1. Put this folder anywhere you like.
  2. Start bryce-reborn.exe.
  3. The first time it may ask for your Bryce 3D folder, the one with "Bryce 3D.exe" and "Data"
     in it. It remembers your choice.

Windows may warn about an unknown program, because this one is not signed: "More info", then
"Run anyway".

GOOD TO KNOW

  - The menus appear when the pointer touches the top edge of the screen.
  - F11 changes between the original's full screen and an ordinary window with a menu bar.
  - Scenes are saved as "<name> (Bryce Reborn).br3" beside the scene you opened, so your own files
    stay as they are.
  - If something goes wrong, your scene is kept in the folder %APPDATA%\Bryce Reborn\Recovery and
    the details are in %APPDATA%\Bryce Reborn\crash.log.
  - Your settings are in %APPDATA%\Bryce Reborn too. Delete that folder and this one to remove
    everything.

RENDERING WITHOUT THE WINDOW

  set REBORN_BRYCE=C:\Program Files\Bryce 3D
  reborn-render.exe "scene.br3" picture.png 640 480 1

LICENCE

  Copyright (c) 2026 Landon Musgrave (RamenNuudlss). All rights reserved. You may use these programs
  free of charge for any purpose, and what you make with them is yours. You may not change, copy or
  sell them. The full text is in LICENSE.txt; the open-source libraries inside have their own, in
  THIRD-PARTY-NOTICES.txt.

News, new versions and a place to report faults: https://github.com/RamenNuudlss/BryceReborn

Bryce Reborn is an unofficial fan project, not affiliated with or endorsed by Daz 3D. Bryce is a
trademark of Daz 3D.
