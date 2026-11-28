# Troubleshooting

## My game is in the library but says “Not present in Eden”

EDC can find a game by scanning your game files. To install a cheat directly, it also looks for that game’s title ID under the emulator’s `load` folder. On Android, the same status reads **Not present in the load folder**.

1. Launch the game once in the emulator you use to play it.
2. In EDC, check that you selected that installation’s `load` folder. On Windows and Linux, look under **Settings → Eden storage**. On Android, look under **Settings → Cheat install folder**.
3. Return to the game library and tap or click the refresh icon. If the message persists, open the game’s three-dot menu and look at **Cheat file location**. Check whether a folder with that ID exists directly inside the `load` folder you selected.

## Which folder do I import on Android?

After you choose **Prepare for import** and install a cheat in EDC, open the game’s **Installed** tab. Under **Files for import**, EDC shows the path ending in `load/<title ID>`. Select that game folder in your emulator’s importer. Selecting all of `load` can exceed an importer’s file limit.

For example, in Peanuts Native, open the game and choose **Mods & Cheats → Add → A folder**, then select the game’s title-ID folder. When you update the cheat in EDC, remove the old copy in Peanuts Native before importing the folder again.
