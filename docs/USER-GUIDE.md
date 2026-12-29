# Using BOHCA 0.6.3

Missing metadata and HowLongToBeat estimates are now filled automatically.
**Settings → General → Automatic library care** controls each separately.
The notification bell shows progress and lets you pause, retry or correct a match.
Offline mode and paused downloads take precedence. Saved connections are checked
in the background; temporary failures retry gradually and rejected credentials
offer a repair action. A green **Active** badge requires actual online verification.

Run `bohca.exe`. No provider login or internet connection is required to open
your saved library. Library files live in the current user's Windows local app
data directory; Settings shows the exact database/artwork/log paths.

When launching a development build from the Microsoft Store Codex host, use
`scripts/start-windows.ps1` (or `-Configuration Release`) to open it through the
normal Windows desktop shell. Direct child processes can inherit Codex's package
identity and silently read a separate AppData database under its `LocalCache`.
Identical-looking logical paths do not prove that the same library was opened.
Do not replace either database to work around this; open the normal EXE from
Explorer. Isolated acceptance still uses explicit `--data-dir` fixtures.

## Installing, updating and removing

BOHCA needs Windows 10 version 1809 or newer, 64-bit. Neither way needs administrator
rights or another download first. Signing in to stores uses Microsoft's WebView2, which is
part of Windows 11 and of most Windows 10 PCs.

**Installer** (`BOHCA-<version>-windows-x64-setup.exe`): installs for your Windows account in
`%LOCALAPPDATA%\Programs\BOHCA`. Run a newer installer to update; it asks a running BOHCA to
quit first. Remove BOHCA in Windows Settings → Apps. Your library, artwork and backups stay
in `%LOCALAPPDATA%\BOHCA`; delete that folder yourself if you no longer need it.

**Portable ZIP** (`BOHCA-<version>-windows-x64.zip`): unpack it anywhere you may write and run
`bohca.exe`. Because of the file `portable.txt`, the library is kept in the `data` folder
beside the program. To update, quit BOHCA and unpack the newer ZIP over the folder. Store
sign-ins and API keys stay in Windows, so another PC asks for them again. Only one BOHCA runs
at a time, so quit an installed copy before starting a portable one.

**New versions:** once a day BOHCA asks the project's GitHub page for the newest version. The
request carries only the word "BOHCA": no account, library, settings or version. GitHub sees
your IP address, as with any web page. The answer counts only when it is signed with BOHCA's
key. When there is a newer version, a button appears in the title bar. **Update now** downloads
the installer, checks it, closes BOHCA and opens the new version with the same library. Nothing
is installed until you choose that. A portable copy only leads you to the download page. Turn this
off in **Settings → General → Updates**; **Check now** still works. Offline mode stops both.

**Checksums:** compare the result with the line in `SHA256SUMS.txt`:

```powershell
Get-FileHash .\BOHCA-*-windows-x64-setup.exe -Algorithm SHA256
```

The files are not signed yet, so Windows SmartScreen may warn about an unknown publisher.

## Guided setup and connected accounts

Open **Settings → Setup** (or **Continue setup** in the library panel). Follow eleven
optional steps: appearance/Store region, Steam, Epic, GOG, Xbox, Amazon,
SteamGridDB, IGDB, Steam Web API, local discovery and finish. Back, Skip and the
step picker let you return later; progress is saved. Account sign-in does not
create API keys. Enter your own keys in the explicit, masked provider fields.

Steam OpenID verifies your Steam ID; owned-game sync additionally needs your
Steam Web API key and visible game details. Epic/GOG/Amazon cards offer
**Sign in & sync**, **Sync library**, Cancel and Disconnect. GOG automatically
checks its isolated session without navigating away from inline login/MFA, then
hides the login window after identity verification and synchronizes in the
background. An older Amazon identity-only session may need one reconnect to
register the device serial used by live inventory sync.

itch.io owned-library synchronization supports either a personal API key (saved
in Windows Credential Manager under **Settings → Metadata & keys → itch.io API
key**) or official **OAuth 2.0 Authorization Code + PKCE S256** sign-in when
your registered itch.io OAuth Client ID is entered in **Settings → General**.
Both methods verify your itch.io profile and fetch all owned download keys
until the terminal empty page is reached.

Xbox uses Microsoft's official sign-in in BOHCA's separate window and reads
Store license collections. Set your account's two-letter Store region in Setup
or General. Direct perpetual Full licenses appear under **Xbox owned games**;
verified PC Game Pass / Ultimate catalog observations appear under **Game Pass
access**. Other subscription tiers and shared/console-only licenses are not
inferred. Subscription access expires locally within 24 hours without refresh.

A partial Xbox catalog result is a successful limited sync: resolved games are
imported, omitted/unlocalized products are retried individually, and remaining
omissions are counted in the account message. Previous ownership and subscription
observations stay intact. Check the Store region or retry later. Partial does
not mean that the omitted product was uninstalled or no longer owned.

## Build your collection

- **Add game** opens a native EXE picker. Review the title, working directory
  and arguments (one argument per line), then save. Import does not execute it.
- **Scan Steam** discovers Steam's registry installation and every libraryfolder.
  Additional Steam root paths can be entered in Settings, one per line.
- **Connections** rescans Steam, Epic, GOG, Amazon, Ubisoft Connect, Battle.net
  and itch.io local installations. Ubisoft Connect and Battle.net require an
  existing installation directory and a verified executable on disk; itch.io
  reads `%APPDATA%\itch\db\butler.db` and `.itch.toml` manifests read-only.
  **Choose installed applications** lists Windows packages; select actual games
  yourself. Installed status is separate from ownership.
- Games are stored immediately. Close/reopen BOHCA to use them offline.

**Ctrl+K** opens a list of every game, page and action. Type part of a name, or its
first letters ("gta"), choose with the arrow keys and press Enter: an installed game
starts, and any other game opens its page. Shift+Enter always opens the game page, and
Esc closes the list. On a game page it also offers actions for that game. Clicking
"Ctrl K" in the search box does the same.

Search titles/tags in the library with Ctrl+F. Both searches ignore case, accents and
punctuation, so "halflife" finds Half-Life and "pokemon" finds Pokémon. If nothing fits,
they look for typing mistakes: "oblibion" finds Oblivion, marked as a similar name. Words
of up to three letters and numbers have to be right. **View** switches between covers and a list and
sets the cover size and the order; choose the current order again to reverse it. In the
list, a click on a column heading sorts by it, and the button at the end of the headings
chooses the columns. Drag a heading to move its column, or use the arrows in that
menu. Select library presets, toggle
favorites, and save current queries/presets as named views in Settings. Click a
game to show it in a side panel, and choose **Open game page** there for the rest.
When the window is too narrow for the panel, a click opens the game page. Clicking
the shown game twice launches its preferred profile. The stack icon beside the tabs
opens the collections panel.

**Smart collections** in that panel fill themselves. Press **+**, give a name and add
rules, such as "Time to beat: at most 10 hours" and "Played: Never played". Choose whether a game has
to fit all rules or any one of them; the dialog shows which games fit while you change
the rules. Rules can look at the store, tags, genre, installation, favorites, playtime,
last played, time to beat and your rating. A game without a known time to beat or rating
fits neither "at least" nor "at most". The pencil beside the chosen collection changes or
deletes it; games are never deleted with it. **Keep as smart collection** in the filter
panel starts one from the current filters. The first four are also tabs above the
library, and Ctrl+K finds all of them by name.

**Status and notes.** Mark a game as Playing, Backlog, Completed or Dropped in its menu,
in the side panel or on its page. Click the chosen status again to clear it. Each status
in use gets a place in the collections panel, and Playing and Backlog also get a tab. The
game page keeps a note, for example about where you left off.

**Several games at once.** Ctrl+click or Shift+click games in the library, press Ctrl+A,
or right-click one and pick **Choose several games**. The bar at the bottom changes status,
tags and favorites of all of them, or hides them. **Ctrl+Z** takes back such changes one by
one until BOHCA closes, and Ctrl+Y repeats them. This includes the Edit game dialog: name,
description, tags, pictures, time to beat, launch options, merging and splitting. A picture
can only come back while its file is still in the picture storage.

**What should I play?** on Home, or in the Ctrl+K list, suggests a game from your library.
Say how much time you have; BOHCA looks at your statuses, ratings, favorite genres and how
long games take, and says why it picked one. Nothing leaves your computer.

Multiple copies
have separate source badges and launch targets. Context menus offer common actions.

## Synchronization and identity review

Connections separates Local, Account and CachedAccount operations. Select a recent
operation to inspect added/updated/unchanged/unavailable counts and pages of 100
field changes. Legacy v0.2 observed counts remain labeled as legacy, not updates.
Failed or partial scans preserve previous installation/ownership observations.
Complete disappearance of a source (even one game), or a proposal removing at
least 10 copies and half the observed installations, is held as partial. Check drives/source state, then explicitly confirm a fresh
local scan using the Connections checkbox/action if the removals are expected.

In Health, open cross-store identity review. Select a suggestion to inspect both
source IDs, installation/ownership observations, evidence and edition conflicts.
Choose the canonical record to keep and confirm the exact game/edition before
merging. Not the same game persists a rejection; Include rejected relationships
lets you reconsider it. Review later persists a deferred decision. Suggestions
never merge automatically; bounded candidate reports disclose truncation.

Amazon local discovery reads the installed-game database. Its separate Import
Amazon cached account library action reads only the local game-entitlement cache
under the same Windows user. Cached positive ownership is labeled as potentially
stale; it is not a fresh server login/sync and may include earlier account
observations. Nothing in this account cache implies installation or a launchable
EXE. Play and Install open Amazon's own launcher, which has to be installed.

## Correct details and launch targets

Save & lock fields preserves your title/description/tags across source refresh.
Unlock title to return to provider/store values. Add/repair an EXE profile with
its own working directory and argv entries; choose a preferred copy. No command
shell is used for ordinary EXE launching.

## The game page

The header shows the artwork, cover, title, an accurate state line and the actions:
Play, favourite, launch options, saves and edit, with everything else behind the
three-dot menu. The row below shows playtime, completion estimates, critics when known,
and your rating: click the stars to rate a game and the same star again to clear it.
Uninstalled games never show a fake Play button; they offer to install or open the
store instead. The tabs below are:

- **Overview:** trailers and screenshots, the description, installation details and facts.
- **News:** what the makers of the game wrote lately. See [News of your games](#news-of-your-games).
- **Achievements:** shown when BOHCA found any. See [Achievements](#achievements).
- **Gallery:** your screenshots and clips of the game, when there are any.
- **Install & launch:** each store copy with its status, and the launch profiles.
- **Saves:** where the saves are, and backups of them. See [Save backups](#save-backups).
- **Requirements:** shown when the store publishes them.

The page performs no blocking work on the render thread and keeps your search context
and scroll position.

Ownership is shown honestly: installed, verified ownership, historical ownership,
cached Amazon observation and Game Pass subscription access are labelled
separately and never merged into a single "owned" claim.

## Achievements

**Connections → Achievements** shows where they come from and what each store needs:

- **Steam:** from the files of the Steam client on this PC, for games you started here.
  With a Steam Web API key in **Settings → Setup**, all other Steam games too.
- **Epic Games:** connect your Epic account under **Connections**. Your Epic achievements
  must be visible to others.
- **GOG:** connect your GOG account under **Connections**. Your GOG profile must be public,
  and the texts are in English.
- **Xbox, EA and Ubisoft Connect:** select **Sign in** next to the store and sign in on its
  own page. BOHCA never sees your password. **Sign out** removes the sign-in from this PC.
- **RetroAchievements,** for console games: enter your name there and your own web API key in
  **Settings → Metadata & keys**. See below.
- **GOG Galaxy,** if it is installed, is read as well, for the accounts connected in it.

Except for Steam's and RetroAchievements', these are not official services for other programs. If a store changes
something, its list may stop being updated; what BOHCA already read stays. Battle.net, Riot
and Rockstar offer no usable list, and Amazon Games and itch.io have no achievements.

The **Achievements** page shows what you unlocked last, your rarest ones, and the games that
are complete or nearly so. On the page of a game, the tab lists all of them. Hidden
achievements keep their secret until you click them. After you close a game, new ones appear
within seconds from Steam and within a few minutes from other stores.

**Console games:** your emulator unlocks the achievements, so sign in to RetroAchievements
there too; BOHCA shows them. It finds out on this PC which game a file is, in the same way as
the emulator, and sends no file names. A changed or unusual copy of a game may not be known, and
then has no achievements in the emulator either. Discs packed as `.chd`, `.rvz` or `.cso`, `.7z`
files, and games for the Dreamcast, the Wii and the PC Engine CD are found by their name, so the file
should be named after the game. With many games the first round takes a while: BOHCA asks for
one game every two seconds.

How many players have an achievement on Steam is asked with the number of the game only.
Offline mode, paused downloads or turning off automatic metadata stops all online questions.

## Your year

**Statistics** shows every day of the past year: the more you played, the brighter. Click a
day to see its sessions. Only playtime that BOHCA counted itself has a day.

**Look back on your year** makes a picture of your most played games, playtime, longest
streak and achievements. Save it or copy it to share it; BOHCA does not upload it.

## Screenshots and clips

The **Gallery** shows screenshots taken with Steam, and screenshots and clips from the
Windows Game Bar, sorted by month. Click one to see it large, and use the arrow keys to go
through them. Clips open in your own video player. BOHCA only reads these folders; to delete
something, use **Show in folder**. Recordings made with Steam's own recorder are not shown.
Game Bar captures are matched by the title of the window; those that fit no game are shown
under the title of the window. Captures of hidden games are left out.

## Completion estimates

Each game page can store Main Story, Main + Extras, Completionist and All Styles
estimates separately from BOHCA-tracked playtime. Missing estimates download
automatically when enabled in General settings. **Set <style>** records your own
hours; **Download estimates** requests a lookup manually, and **Search /
change match** selects a result explicitly. Native HLTB lookup uses the public
website search protocol and caches recent estimates. Manual/imported values are
preserved. Suggested and selected matches are labelled, and the source website
remains available. See [completion times](COMPLETION-TIMES.md) and
[metadata and connection health](METADATA-AND-CONNECTION-HEALTH.md).

## Migrate from Playnite

In **Settings → Library & storage → Migrate from Playnite**, choose a Playnite
JSON export file or your Playnite library folder. BOHCA reads it read-only and
shows a preview of new, linked and already-imported records before writing
anything. On **Apply import**, BOHCA creates a recovery backup and applies the
records in one transaction. Existing canonical games, favourites, locks, artwork
and play history are preserved, and re-importing the same export does not create
duplicates. Playnite credentials, cookies and authentication data are never
imported. If your Playnite build stores games in an internal database, export the
library to JSON first.

Manual merge requires explicit confirmation of the same game and edition.
Split separates one source copy. Similar names are never merged automatically.
Hide from library keeps installation files and history; restore hidden games in
Settings. This reversible operation does not uninstall anything.

Playtime runs while any program from the game's folder is open, so a starter that
closes after opening the real game does not end the session. The session closes 20
seconds after the last one exits, and those seconds, like time the PC sleeps, are not
counted. If the game does not appear within three minutes, BOHCA says so and adds
nothing. BOHCA's own count is kept apart from the playtime stores report.

Games started from a store, a shortcut or another launcher are counted too, as long as
BOHCA is open or in the tray. They are noticed within about ten seconds, and anything
shorter than 30 seconds is ignored as an updater or settings tool. Turn this off with
**Settings → General → Count playtime of games started outside BOHCA**. Nothing about
running programs leaves the PC, and other programs are not recorded.

You can close or restart BOHCA while a game runs. If the game is still open when BOHCA
comes back, its session goes on and the time in between is added. If it has closed
meanwhile, the time up to BOHCA's last save is kept; it saves every ten seconds.

After ten minutes without keyboard, mouse or Xbox-compatible controller input, the whole
pause is noted as idle, for example "21 min idle" under Playtime on the game page. Idle
time stays part of the playtime. BOHCA only sees that there was input, not what it was.
While a controller is connected that is not Xbox-compatible, such as one from PlayStation,
BOHCA cannot tell whether it is used during a game, and notes no idle time.

Not counted: copies whose folder BOHCA does not know, and, when started outside BOHCA,
games that share one folder, such as Half-Life and Counter-Strike, because the folder
does not tell which one runs.

## Save backups

The Saves tab shows which folders and files hold a game's saves, and how sure that is:

- **Known save location:** the game is in the Ludusavi Manifest, a public list made from
  PCGamingWiki. It is matched by Steam or GOG id first, then by title.
- **Folder you chose:** open **Custom folder…**, enter the full path and choose **Back up
  now**. BOHCA uses that folder again while a backup of it exists.
- **Folder name:** only a folder named like the game was found. Check that it is right.

BOHCA downloads the list when you first open a game, and looks for a newer one at most
once a week. The request does not say which games you have. In offline mode nothing is
downloaded, and saves are found by folder name until the list is there.

**Back up now** copies every place shown. **Restore** first makes a backup of the files it
is about to replace, so it can be undone, and it is refused while BOHCA sees the game
running. Files that are not in the backup stay where they are. **Delete** asks once more and
removes only the backup.

Not covered: saves in the Windows registry (the tab says so when a game uses them), saves
that exist only online, and automatic backups.

## Mods

Games that have mods at [Thunderstore](https://thunderstore.io) show a **Mods** tab on their
page once they are installed. This covers its games that use BepInEx, bought on Steam, GOG or
itch.io or added by hand. Copies from Epic and Xbox cannot be started with mods yet.

Search or browse the list and click **Install**. BOHCA first shows everything that would come,
also what the mod needs besides, and nothing is downloaded before you agree. Mods are programs
made by players. Nobody checked them, and in games with others they can get you banned.

After the first mod, the Play button says **Play with mods**. The switch above the list turns
that off and on for the whole game; each mod has a switch of its own. Mods that need each other
go on, off and away together, and BOHCA says which. Settings that a mod wrote stay when it is
updated or removed. Mods cannot be changed while the game runs.

- **Profiles** hold separate sets of mods, for example one for a group of friends.
- **Share** uploads the list of the profile and its settings to Thunderstore, and gives you a
  code. Anyone with the code can see both. **Enter a code** makes a profile out of a friend's
  code, also one from r2modman or the Thunderstore app.
- **Clean the game folder** takes out the files that load the mods. Everything else of the mods
  is in BOHCA's own data folder, and BOHCA never changes a file of the game.

If another mod manager already put its loader beside the game, BOHCA leaves that alone and says
so. Remove it there first.

BOHCA asks Thunderstore once a week which games have mods, when you open the page of a game. It
reads the public list of a game's mods when you open the tab, at most every six hours. Nothing
about you or your PC is sent, and in offline mode nobody is asked.

## Sync between your PCs

**Settings → Sync** keeps the library the same on several PCs. Choose a folder that all of
them can open: in OneDrive, Google Drive, Dropbox or Syncthing, on a network drive or on a
USB stick. On the first PC you choose a password, on the others you enter it once. BOHCA
makes a folder "BOHCA Sync" there and only reads and writes files in it; carrying them is up
to your cloud drive or network.

**Write the password down.** Everything in the folder is encrypted with it, and nobody can
recover it. If it is lost, your libraries are still there: turn syncing off and start again
with another folder.

Synced are favorites, status, ratings, notes, tags, your own titles and details, times you
entered yourself, hidden games, smart collections, saved filters, your wish list and the
playtime BOHCA counted. BOHCA looks for changes of the others every minute, and every ten minutes while you
play. If you change the same thing on two PCs, the later change counts. Notes that were on both
PCs before they knew each other are put one below the other.

Not synced are accounts, keys, installed games, folders, artwork, merged copies and the other
settings. A game shows up on another PC once you connect the same account there; until then what
belongs to it waits. Programs you added yourself are matched by their exact title.

**Sync saves too** puts the saves of a game into the folder after you played it, and after
**Back up now**. If another PC has newer ones, the game page says so before you start; **Use on
this PC** puts them in place and backs up yours first. Nothing is replaced without that click.
Each PC keeps its last three saves of a game in the folder. Not shared are saves over 1 GB,
saves found only by the folder's name, and those of console games. If a store syncs the saves
of a game itself, let one of the two do it.

A library backup that you restore gets the newer values of your other PCs again. Turn syncing
off first if you do not want that.

## Language

BOHCA speaks English and Turkish. It follows the language of Windows until you choose one
under **Settings → General → Language**, or press **Ctrl+K** and type `language` or `dil`.
The change shows at once. Names, descriptions, genres and dates from the stores stay in the
language they arrive in. Log files and the command line options are always in English. In
Turkish, the palette also finds pages and actions by their English names.

## Keyboard, size and contrast

The arrow keys choose a game on Home and in the library, Enter opens it and the menu key
(or Shift+F10) shows its menu. Tab moves through everything else, with a ring around the
current place; Enter or Space presses it. Up, Down, Page Up and Page Down scroll other
pages, and Esc closes dialogs. Screen readers get the names of all controls.

Under **Settings → General → Accessibility**:

- **Interface size** enlarges everything up to 150 %, as far as the screen has room.
- **High contrast** uses plain backgrounds and solid outlines without tint from artwork.
- **Less motion** stops fades and spinning icons and never starts trailers by itself.

All three follow Windows at first: its text size, contrast themes and animation effects.

## Couch mode

Couch mode shows your library on the whole screen, for a controller and a chair further
away. Open and close it with **F11**, the screen button in the title bar, the palette
(Ctrl+K), or on the controller with View, Share or minus. It opens by itself with
**Settings → General → Couch mode → Open couch mode when BOHCA starts**, or when you start
`bohca.exe --couch`.

| | Xbox | PlayStation | Keyboard |
| --- | --- | --- | --- |
| Move | Stick or directional buttons | Stick or directional buttons | Arrow keys |
| Choose | A | Cross | Enter |
| Back | B | Circle | Esc |
| Favorite | X | Square | F2 |
| Search | Y | Triangle | F3 |
| Previous or next section | LB, RB | L1, R1 | Shift+Tab, Tab |
| Previous or next letter | LT, RT | L2, R2 | Page Up, Page Down |
| Menu | Menu | Options | F10 |
| Leave couch mode | View | Share or Create | F11 |

The bottom of the screen always shows the buttons of what you used last. Controllers can be
connected and removed at any time. Xbox-compatible ones and those that Windows lists as game
controllers work; on a make that BOHCA does not know, the names of the buttons may be wrong.

Search opens a keyboard on the screen, with Turkish letters when BOHCA speaks Turkish. You
can also just type on a real one. The menu changes the volume of Windows, and puts the PC to
sleep, restarts it or shuts it down. The last two need the button held for a moment, so that
nothing happens by accident.

The cover you rest on moves when you have chosen an animated one for that game: those from
SteamGridDB are offered in **Edit game** when its key is set up. Covers never move on battery, with
**Less motion**, or when turned off in the settings. The short sounds can be turned off there or
in the menu.

**Install** on a GOG game starts the download with the usual choices; pressing it again
pauses it, and once more goes on.

Connecting accounts, editing details and the install windows of the stores still need a
mouse or keyboard.

## Install games from GOG

Games you own on GOG can be installed without GOG Galaxy. Connect GOG under **Connections**,
open a game that is not installed and choose **Install**. BOHCA asks GOG for its installers
and shows the languages, the size, the free space and your add-ons. The language of BOHCA is
chosen when GOG has it, otherwise English.

The page **Downloads** shows how far everything is. One game is fetched at a time; the others
wait and can be moved to the front. A download can be paused at any time. It also survives
closing BOHCA, a crash or a power cut: BOHCA checks what is already there and fetches only
the rest. Without a connection it tries again by itself.

When all files are here and checked, GOG's installer runs without its windows, but never while
a game is running. Windows may ask for permission. **Show the installer's own windows** lets
you make the choices there yourself. By installing you accept the licence agreement of the
game's publisher. After a restart of BOHCA, a finished download waits until you press
**Install**.

Games go to `C:\GOG Games` until you choose another folder, in the install window, on the
Downloads page or in **Settings → General → Downloads**. The installers lie beside them in
`BOHCA downloads` and are deleted after installing, unless you keep them with the setting
there. The download and the installed game need space at the same time.

How to update, move or uninstall these games is told below. Goodies, older versions and
installers for other systems are not offered.

## Install games from itch.io

Games you own on itch.io can be installed without the itch app. Save an API key from itch.io
under **Settings → Metadata & keys**, open a game that is not installed and choose **Install**.
When a game comes in several versions, you choose one; demos and 32-bit versions stand last.

The first time, BOHCA also fetches butler (11 MB), itch.io's own tool. It unpacks the game and
compares it with what its makers uploaded. Pausing, going on after a power cut, the folder and
the setting for the downloaded files work as with GOG.

BOHCA never installs a game into a folder that already has something else in it. Extra programs
that a game asks for, such as a Visual C++ package, are not installed for you. Browser games,
`.msi` packages and files that lie on other sites are not offered.

## Update, repair, move and uninstall games

This is for games that BOHCA itself installed from GOG and itch.io. You find them at the end of
the page **Downloads**, and the same buttons on the page of the game under **Install & launch
options**. Games that a store's own program installed are left to that program. Close the game
first; one game is worked on at a time.

- **Update:** once a day BOHCA asks the store whether there is a newer version, and tells you. It
  is only fetched when you press **Update**. Turn the daily look off in **Settings → General →
  Downloads**; **Look for an update** still asks at once. The old version stays playable until
  the new one is here and checked.
- **Repair:** games from itch.io are first compared with what was installed. Only when a file is
  missing or changed is the game fetched again. For GOG games, the installer is always fetched
  and run again. If there is a newer version by then, you get that one.
- **Move:** choose another folder. On the same drive this takes a moment. On another drive every
  file is copied, read again and compared before the old one is deleted. If BOHCA is closed or
  the power goes off, the game is whole in one of the two places after the next start.
- **Uninstall:** asks first. Files that did not come with the game, such as saves and settings, stay
  in its folder unless you choose to delete them too. Backups that BOHCA made of your saves always
  stay.

Updating a game from itch.io keeps your saves and the settings files you changed. If its makers
changed the same file too, theirs is used. A repair brings back every file that comes with the
game. With GOG games, their installer and uninstaller decide what happens to such files.

GOG's uninstaller knows only the place where the game was installed. When you move such a game,
a link stays in the old place and leads to the new one. Leave it there: the game and its
uninstaller need it. Uninstall a moved game in BOHCA, not in the Windows settings, which may
leave its files behind. The old drive has to be formatted with NTFS, as Windows does by default.

## See what takes the room

**Downloads → Storage** shows every drive, how much of it your games take and what is still
free. Click a drive to see only its games. Ctrl+K and "storage" lead there too.

The map below gives each installed game an area as large as its share. Click one to open its
page; very small games share one area. The list under the map has every game with its size, its
folder and when you last played it. Sort it by size, or put the games first that you have not
played for longest.

**Uninstall** depends on who installed the game:

- Games that BOHCA installed are uninstalled by BOHCA, which asks first.
- For Steam games, Steam opens and asks.
- For games from GOG Galaxy, Ubisoft Connect, EA, Rockstar, Battle.net, Amazon and Xbox,
  Windows' list of installed apps opens. Choose the game there.
- Epic Games, the itch app and games you added yourself have no such button. Uninstall those in
  their own launcher or by hand.

BOHCA only reads the folders to add up their files. The sizes are those of the files, so a
folder that Windows compresses takes less than shown. A Steam game includes its workshop items,
its shaders and an update that is not finished. The sizes are kept until BOHCA closes and
measured again when you come back after ten minutes; **Measure again** does it at once. For a
game you added yourself, the folder of its program is counted, unless it is a shared one such as
Downloads.

## Your own console games

BOHCA can list the console games that you have as files and start them in an emulator. It does
not bring or download games, BIOS files or keys, and it never changes your files.

1. Open **Settings → Emulators** and add the folder with your games. Subfolders are included.
2. The same page shows which emulators BOHCA found: RetroArch, Dolphin, PCSX2, DuckStation and
   PPSSPP. If one is missing, select **Install**, or use **Choose program** and pick the `.exe`
   file of one that you have elsewhere.
3. The games are now in your library. **Play** starts the emulator with the game, and the time
   until you close the emulator counts for that game.

BOHCA finds out the console from the ending of the file, from what the disc says about itself,
and from the name of the folder, such as `SNES` or `Sony - PlayStation 2`. For compressed discs
(`.chd`) and archives (`.zip`, `.7z`) only the folder can tell. If its name does not, click
**Console: automatic** beside the folder and choose the console. For a folder within another one,
add it as well: it then follows its own choice.

Discs of one game become one entry, which starts with the first disc or with the `.m3u` list.
Copies of the BIOS and folders named `bios`, `saves` or `states` are left out.

**How each console is played** appears when there are games. If more than one emulator, or more
than one core of RetroArch, plays a console, choose one there. Controls, graphics and full
screen are set in the emulator.

**If an emulator is missing**, select **Install** on the same page. BOHCA downloads it from the
server of its makers and puts it into its own folder; nothing else on the PC changes. RetroArch
comes with the cores for the consoles that you have games for. When you add games of another
console later, **Get the core** appears beside it. BOHCA brings no BIOS files; some consoles
need one, and the emulator tells you when it is missing.

- **Update to …** appears when there is a newer version. BOHCA asks when you open the page, at
  most twice a day, or when you select **Look for newer versions**. Nothing is updated by itself.
- **Go back to …** brings back the version before the last update, for example when a game runs
  worse. BOHCA keeps one version, and only the files that differ.
- **Remove** deletes what came with the emulator. RetroArch and PPSSPP keep saves in their own
  folder; those stay there and are found again when you install the emulator once more.
- Updating, going back and removing keep your saves and settings. If you changed a file that came
  with the emulator, your change stays unless the new version brings another one of it.
- Emulators that you installed yourself are only used. Update them in their own way.
- Close the emulator first. If the PC goes off in the middle, the next start of BOHCA restores
  one whole version.
- Dolphin, PCSX2 and DuckStation need Microsoft's Visual C++ runtime. Most PCs with games have
  it; if yours does not, the page says so and opens Microsoft's page.

If a folder cannot be found, for example because its drive is unplugged, its games stay as they
are. If you remove a folder from the list, its games leave the library, except those that you
have played: they stay as not installed and keep their time.

Time is counted for games that you start from BOHCA. If BOHCA is closed completely while a
game runs, counting stops there. For RetroArch, BOHCA also takes over the time that RetroArch
itself has counted, if that is switched on there.

**In the library**, console games show their console. **Filter → Console** shows the games of
one console, and a smart collection can use the console as a rule. The storage map counts all
files of a game, such as every disc. BOHCA does not delete them; use **Open folder** for that.

**Pictures and details:** covers and logos come from the collection that RetroArch uses too, and
no key is needed. They are found best if your files have their full names, such as
`Example Game (Europe).sfc`. Wide boxes are shown whole on a blurred ground. Descriptions need
your IGDB key, and only games for the same console are considered. A game that is not found keeps
its name on a plain cover. A few pictures in the collection belong to another game; you can always
choose a picture yourself.

**Arcade games** have short file names such as `pang.zip`. BOHCA reads the real names from the
lists that come with RetroArch (**Online Updater → Update Databases** there). Without them, the
file name is shown. The folder must be named `Arcade`, `MAME`, `FBNeo` or `Neo Geo`, or be set to
Arcade.

## Tray and starting with Windows

Closing the window leaves BOHCA running beside the clock. Click its icon to open it, or
right-click it to quit. **Settings → General → Keep running beside the clock when the
window is closed** turns this off, so that closing the window quits BOHCA.

**Start with Windows, hidden beside the clock** is off at first. It applies to your
Windows account and to this copy of BOHCA; after moving the program, turn it on again.
Turning BOHCA off in Task Manager's startup list works too.

## News of your games

The home page shows the newest news of twelve games: those you played last, then others that are
installed. Select one to read it in BOHCA. The **News** tab of a game has its last ten, and
**Read in the browser** opens the page in Steam, which also has the videos.

The news come from the public pages of Steam's shop, in the language of BOHCA when the makers
translated them. You need no account. A copy from another store has news too when Steam sells the
game; on the home page only Steam copies are counted. What was read once stays readable offline.

BOHCA asks for the home page at most every six hours. Turn it off under **Settings → General →
Automatic library care → Show news of my games on the home page**.

## Wish list and prices

Open **Wish list** on the left. Type the name of a game and press Enter: BOHCA looks at Steam,
GOG and Epic Games and shows their prices. **Add to the list** keeps the game there.

- A click on a price opens the page of the game in that shop, in your browser. BOHCA sells
  nothing and earns nothing from it.
- You are told once when a game on the list is discounted. With the flag on the right of a game
  you set a price of your own instead; you then hear of it only at that price or below.
- *Lowest that BOHCA saw* begins on the day you add the game. It is not the lowest price ever.
- *In your library* marks games that you have already.
- **On sale** at the top shows what each shop sells for less now, with what many people buy
  first. The plus puts a game on your list. You can leave out games you have, and small discounts.
- **Free at Epic Games** shows what Epic gives away now or next. Take it in Epic's own shop.
- **Show my wish list at Steam here too** brings in the games from Steam. It needs your Steam
  account connected and your game details at Steam set to public. A game you take off here stays
  on the list at Steam. If you buy it or take it off there, it goes away here too.
- Prices are those of the country Windows is set to. Another one can be set at the bottom of the
  page, with two letters.

Prices are read twice a day, and on opening the page when they are older than half an hour.
Several prices are shown for a game only if its name and its maker are the same in the shops.
Epic may ask for the money of your country where Steam and GOG ask for dollars; BOHCA then shows
both, but does not say which is cheaper.

If you [share your library between PCs](#sync-between-your-pcs), your wish list with your
own prices goes along. Games that are only there because they are on your list at Steam do not:
switch that on at each PC.

## Friends

Switch on **Show my Steam friends on the home page** under **Settings**, beside the switch for
news. The home page then shows who is online and what they play, and the page of a game says who
plays it now. A click on a friend opens the game if you have it, otherwise their Steam profile.

It needs your own Steam Web API key (**Settings → Metadata & keys**) and your friends list set to
public in the privacy settings of your Steam profile. BOHCA asks every two minutes and saves
nothing about your friends. Friends with a private profile look offline.

## Automatic metadata and manual corrections

Missing covers, information, icons, backgrounds and logos are filled automatically
in small batches. Completion estimates have their own automatic setting. Both
options are enabled by default under **Settings → General → Automatic library care**.
Pause in the bell stops downloading and planning new work; **Cancel all** also
pauses future downloads until you resume them. Offline mode takes precedence.

In Settings, save your SteamGridDB API key to Windows Credential Manager. Native
Ctrl+V is enabled for text fields, including the masked credential field. Choose
artwork from game details, confirm the exact title/edition, then click a preview.
Queue artwork can use an exact Steam App ID or an existing provider match.
The notification bell’s metadata manager fills selected categories in the current
filtered view and lists missing items by game. It tries suitable source fallbacks;
manual choices/locks and existing useful assets remain intact. Keys are checked
online before showing Active; saved credentials alone are not green. Library
Health groups findings in collapsible sections and offers Retry / Fill missing.
Select grid, hero, logo or icon in game details. Selected artwork is locked;
Allow automatic artwork updates clears that kind's lock. Previews preserve aspect ratio.
The bell also retains advanced provider-specific and exact-match actions. Settings shows progress and supports
pause/resume, failed retries and cancelled-task resume. Details can cancel one
game's tasks. Completed assets survive restart; selected URLs are also durable.

For IGDB, supply your own Twitch Client ID and app access token. Suitable title
matches are used automatically; choose Match IGDB to select a different entry.
BOHCA does not ship or ask you to embed a client secret. Expired tokens are
reported and must be replaced by the user. Public Steam/GOG fallback sources
can still fill suitable fields when an optional metadata key is unavailable.
Genres/platforms/developers/publishers/release date/rating appear when available.
Edit structured metadata saves user locks; Use provider fields clears those
structured locks while preserving title/description/artwork choices.

Optional Steam account sync requires your own Web API key and 17-digit SteamID64.
Steam's game-details privacy controls may prevent access. BOHCA never changes
privacy or collects store passwords. Amazon live sync and Xbox license/access
sync are described above; the local Amazon cache remains a separate historical import.
Source-reported playtime is displayed separately from BOHCA-tracked sessions.

## Frame rate and cache

Settings offers maximum UI frame rates of 60/120/144/240 FPS. The default is 120.
VSync remains enabled: a 60 Hz display cannot show 120/144/240 distinct frames.
Idle windows remain event-driven. Changing the frame limit does not change Windows
display settings. Actual presentation performance still needs hardware measurement.

The default soft artwork-cache limit is 1024 MiB. Cleanup only removes old,
unused BOHCA cache files. Selected assets and recent/in-flight files are preserved,
even when selected assets exceed the configured limit. Settings can clean unused
files manually; automatic quota maintenance runs at most once per minute.

## Repair and portability

Health reports missing artwork/paths, same-title candidates, stale source errors
and failed metadata jobs from real data. Each finding offers a relevant repair.
Cancel scans/metadata in Settings; failed scans preserve the previous collection.

JSON export/import includes source IDs, profiles, tags, overrides and artwork
references. Artwork files need a separate copy when moving machines. JSON import
is additive and existing records win. SQLite backup is consistent; restore
validates the file and creates a recovery backup first. Choose a new output
filename: existing backups/exports are never overwritten.

## Diagnostics and release limitations

`bohca.exe --diagnose` opens/validates storage without a window.
`--data-dir C:\absolute\path` isolates all state for testing.
`--quit` asks the BOHCA running from the same folder to quit and waits for it.
`--scan-local` imports Steam/Epic/GOG/Amazon local records into that selected library.
`--smoke-ui` auto-closes an idle window; `--smoke-scroll` measures a short native
scrolling sample. These developer modes never seed production sample games.
`--fps 60|120|144|240` overrides the frame cap for a developer run without saving it.
`--frame-latency 1|2|3` is an optional swapchain measurement override (default 2).

This is an unsigned alpha. Subscription ownership semantics, additional
authenticated store connectors (see the [source roadmap](SOURCES-ROADMAP.md)) and
shortcut import remain unimplemented. Epic/GOG account scope limits are described below.
Full v1 performance gates are still
under measurement. See IMPLEMENTATION-STATUS.md for precise delivery state.

If an older graphics driver cannot initialize DX12, try a supported alternate
wgpu backend from a terminal, for example set `$env:WGPU_BACKEND='vulkan'` for
that session and run `bohca.exe`. Keep the driver's limitations in mind; BOHCA
does not silently modify machine-wide driver or environment settings.

## Epic's new launcher

BOHCA finds installed games of both Epic launchers, also if you have only the new one.
Refresh the library after you install or remove a game there. **Install** and **Play** open
Epic's launcher; BOHCA does not download Epic games itself.

## Connect Epic and GOG

Connections → Epic → Connect Epic Account opens Epic's official sign-in in BOHCA's
own window. Finish login there; verification and sync start automatically. You
never need to press Enter in a terminal or copy a code/token. BOHCA verifies the
immutable Epic account ID before and after paging through Library Service, then
applies the complete staged result in one transaction. Catalog categories are
metadata; namespace/catalog IDs remain immutable. Existing titles/launch profiles,
locks and historical observations are retained. No Legendary executable is used.

Connections → GOG → Connect GOG Account opens the official GOG login. Automatic
session checks detect inline login as well as navigation returns. Signed in — verify & sync remains
a fallback if the provider leaves the page in an unrecognized state. Closing cancels.
All visible pages are required; hidden products are staged separately and deduplicated.
A failed optional hidden query retains the validated visible result and reports
unknown hidden coverage. Connections shows the last verified query breakdown. Nested
DLC/extra coverage is not claimed. Google redirects are protocol-tested, with live
Google/MFA acceptance pending. Apple/other unverified identity providers are blocked
with an actionable message; use regular GOG sign-in if necessary.

Both first sign-ins require Microsoft Edge WebView2 Evergreen Runtime. The offline
library and Epic saved-token refresh do not. BOHCA does not install WebView2 or
another launcher automatically. Verify & sync saved session reuses valid authorization.
Expired sessions ask for reconnect. Disconnect stops account work, then clears only
BOHCA's refresh token/browser profile while retaining imported games. Remote,
account-wide session revocation is not claimed. Other browser/launcher sessions are
untouched. Restart/import/restore does not prove access; quiet checks must verify the connection, while inventory sync remains explicit;
stored timestamps describe historical observations. A different account requires
disconnect first. Schema 6 retires old helper associations without aliasing a display
name to a native Epic ID; the original helper observations stay historical.

Epic uses an unofficial launcher-compatible OAuth client. Provider changes can
invalidate compatibility. Neither provider inventory grants subscription or DRM access.

Advanced JSON fallback: expand Advanced: import an existing JSON snapshot.
If you already have a legitimate library export, choose Connections → Epic/GOG, enter
a short account label (letters/digits/hyphen/underscore), then Import / retry
exported JSON. Epic accepts Legendary list --json output; GOG accepts
LGOGDownloader --list=json output. This file-import action does not run these tools or authenticate an account. Export to UTF-8 JSON (UTF-8 BOM is accepted); Windows PowerShell 5
redirection may write UTF-16, which is not accepted. Do not select credentials
files. Files are limited to 32 MiB; malformed/empty/duplicate/conflicting imports
preserve previous inventory and show a safe failure in source history.

The label is your own identifier, not provider-verified account identity. Reuse
the same label only for the same real account. Disconnect snapshot before
switching labels; old games and scoped observations remain saved. Owned views
and source counts follow the selected scope; details retain historical scopes.
Steam scope switching similarly requires Forget Steam inventory scope first;
your API key remains managed separately in Settings.

Use the owned views in the collections panel for connected services, owned-but-uninstalled games,
subscription observations and duplicate candidates. Historical Amazon cache
imports remain distinct from verified Amazon account observations. Xbox permanent
ownership and supported Game Pass access remain separate; a saved observation
does not prove current access. Uninstalled imports have no new launch profiles;
Open Store opens the provider page and does not install or play games.

Settings → Offline mode pauses active asset jobs and prevents new provider
requests; save settings to apply. Jobs remain durable. Resume the queue after
turning offline mode off. Cached images render locally; a missing managed
thumbnail regenerates from its original where available.

Upgrade/recovery instructions: RELEASE-0.4.2.md. For explicitly isolated native
acceptance, --smoke-review cycles grid/list/search/Sources/identity/details and
closes after eight seconds; never use a production directory for acceptance.


## Library usability follow-up

BOHCA opens on Home: one game on stage, shelves for what you can continue or start,
and the whole library below. The rail on the left switches pages and can expand to
show labels. In the library, the collections panel keeps advanced collections under
More.
Use the filter button above the covers for service, installation, tags, favorites and personal
score.
Single-game tags remain in Edit game. Renaming/removing library tags is a separate,
labelled library-wide action; removal requires confirmation. Edit game contains personal rating,
metadata, artwork and launch-profile controls, leaving the main game page focused
on its description, media, activity and completion estimates.

The bell opens Activity; its badge reports failed or active tasks.
Queue, pause, resume and retry metadata work there. Use Failed or Full download log
to search stored tasks and open/copy complete failure details. See
[the implementation and verification note](LIBRARY-UX-2026-10-17.md) for current
limits and the hybrid-GPU scrolling fix. The launcher prefers the integrated GPU
for its own interface; this does not change the GPU selected by launched games.
For diagnostics, `WGPU_POWER_PREF=high` restores discrete-GPU preference and
`WGPU_POWER_PREF=low` explicitly selects the default low-power preference.

## Game details and diagnostics

Open a game for the larger cover and cinematic header. Play uses the preferred
profile; a stale path or missing client shows a repair/unavailable state. Alternate
profiles remain in the secondary column. Each source has an (i) control for a
compact modal with source IDs, observations and installation paths. Ownership
details remain in that modal. The heart toggles immediately; Edit game
contains title, description, metadata, artwork, tags, launch repair and advanced
copy/identity management. HLTB estimates download automatically and remain cached;
Search / change match corrects a suggestion, while manual/imported times are
preserved. Trailer links open in your browser.

The button at the bottom of the rail expands it; the narrow rail uses icons and
tooltips. Filters combine installation with the selected source: GOG +
Installed requires an installed GOG copy, even if a Steam copy is installed.

Settings → Library & storage and Library health display the final Windows database
path. A package-virtualized context shows a warning and an Open normal desktop
library action. It opens a separate normal session; no databases are moved or
merged. Keep using `scripts/start-windows.ps1` from Store-hosted development tools.


List view opens games beside the list when the window is wide enough; the grid
icon returns to covers. Identical-title duplicates prefer Steam → Xbox → Epic →
GOG. General → Hide duplicate entries by source priority can show all entries
again; this preference never deletes records. Sources cards share a fixed layout,
Refresh checks and reconnect/sync shortcuts. Connection alerts appear in the bell;
General settings control automatic connection checks. Healthy saved connections
are checked every 15 minutes; HLTB service checks are reused for six hours.
Temporary failures retry after 1, 2, 5, 15 and 30 minutes. Rejected credentials
wait for a replacement or explicit retry; saving a key requests verification.
Green **Active** requires a successful authenticated provider response, or a
successful public lookup for HLTB. Downloading a public image alone does not
verify a metadata key.
