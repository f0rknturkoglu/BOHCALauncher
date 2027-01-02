# BOHCA Launcher

**All your games. One bundle.**

A game library for Windows. It brings the games of Steam, Epic, GOG, Xbox, Amazon, Ubisoft, EA,
Battle.net, Rockstar and itch.io together, and your console games too. Native, written in Rust with
GPUI: no browser inside the main window, no account, no telemetry, no ads. Your library is a file
on your PC and opens without a connection.

> **Version 0.6.3, in development.** Everything below is built, but there is no public download
> yet, and some of it has not been tried with real accounts. [ROADMAP.md](ROADMAP.md) says exactly
> what, what comes next and how to work on it.

[What it does](#what-it-does) · [Stores](#stores) · [Build it yourself](#build-it-yourself) ·
[Guide](#guide) · [Privacy](#privacy) · [Licences](#licences)

## What it does

- **Be welcomed:** seven steps at the first start for language, look, games on this PC,
  accounts, API keys and preferences. Leave out what you do not need, and go on later.
- **Find and start games:** press Ctrl+K and type to start any game or reach any page or
  action. Covers or a list, filters, tags, favorites and collections that fill themselves.
- **Decide what to play next:** mark games as Playing, Backlog, Completed or Dropped, add
  notes, change many games at once with undo, or let BOHCA suggest one that fits your time.
- **See what you achieved:** achievements from Steam, GOG, Epic Games, Xbox, EA, Ubisoft
  Connect and, for console games, RetroAchievements in one place, with the
  rarest and the nearly complete games. A calendar shows every day you played, and your year becomes a picture you can share.
- **Stay up to date:** news and patch notes of the games you play, to be read in BOHCA.
- **Keep your PCs the same:** library, playtime and saves go through a folder you choose, such as
  one in your cloud drive, encrypted with your password. No account, no server.
- **Look back:** screenshots and clips from Steam, the Game Bar and BOHCA's in-game panel, sorted by game and month.
- **In-game panel:** press Shift+F9 (configurable) over windowed and borderless games for live
  playtime, achievements, notes, the song that plays, the volume of each program, a screenshot, pausing
  the count, closing the game and a quick way back to BOHCA. A controller can open it too.
  Nothing is put into the game's process, and it stays off in exclusive full screen and beside
  anti-cheat software.
- **Clips of the last moments:** off until you want it. While a game runs, BOHCA keeps its last
  15 seconds to 5 minutes with sound, and Shift+F7 (configurable) saves them to the gallery, where
  you can cut them. It can also keep the moment in which you unlock an achievement at Steam.
- **Know before you play:** whether a game runs on this PC, what stands in its way right now, and why
  it did not open.
- **Open what belongs to it:** OBS, Discord or a mod manager can open with a game and close after it.
- **See how it ran:** the frame rate of a session in the panel and on the page of the game, measured
  from outside the game.
- **Automatic save backups:** after a game closes, BOHCA backs up changed saves automatically (with
  a retention limit you choose in Settings) and also backs up and restores safe
  `HKEY_CURRENT_USER\Software` registry saves.
- **Install from GOG and itch.io without their apps:** pick the version and folder, and BOHCA
  downloads, checks and installs your game. Downloads can be paused and survive a restart.
  Later you can update, repair, move and uninstall those games, and your saves stay.
- **Your own console games:** add your folders and play them in RetroArch, Dolphin, PCSX2,
  DuckStation or PPSSPP. BOHCA can install these from their makers, update them and go back to
  the version before. Covers fit the console and need no key. BOHCA brings no games, BIOS files
  or keys.
- **Storage map:** see which games fill your drives, and which of them you have not played for long.
- **Play from the couch:** F11 or a controller opens a fullscreen view with big covers, muted
  trailers behind the chosen game, optional per-game music, an on-screen keyboard and a menu for
  volume, sleep and shutdown. Xbox, PlayStation and other controllers work, each with its own
  button icons.
- **Use it your way:** everything works from the keyboard, with a larger interface, high
  contrast, less motion and names for screen readers.
- **Use it in 20 languages:** BOHCA follows the language of Windows, or the one you choose in
  **Settings → General**, and changes at once.
- **Custom fields:** define your own game details (such as Engine, Price paid or Edition) in
  **Settings → General**, edit them per game, view them on the sidebar, filter the library by them
  and use them in smart collections.
- **Same game, one entry:** BOHCA suggests which copies belong together and shows why. It never
  merges by title alone, and you can always split them again.
- **Know where a value is from:** every title, picture and description has a visible source. What you
  edit is locked.
- **Move in easily:** import from Playnite with a preview and a backup.

## Stores

Finding a game on the PC and knowing that you own it are two things. BOHCA keeps them apart.

| | Installed games | Games you own | Install without the launcher | Achievements |
| --- | :-: | :-: | :-: | :-: |
| Steam | ✅ | with your key | — | ✅ |
| Epic Games | ✅ both launchers | ✅ | — | ✅ |
| GOG | ✅ | ✅ | ✅ | ✅ |
| Xbox / Microsoft Store | you choose the apps | ✅ and PC Game Pass | — | ✅ |
| Amazon Games | ✅ | ✅ | — | there are none |
| itch.io | ✅ | ✅ | ✅ | there are none |
| Ubisoft Connect | ✅ | through GOG Galaxy | — | ✅ |
| EA app | ✅ | through GOG Galaxy | — | ✅ |
| Battle.net | ✅ | through GOG Galaxy | — | — |
| Rockstar Games | ✅ | — | — | — |
| Console games | your folders | — | — | RetroAchievements |
| Anything else | any `.exe` | — | — | — |

The stores' own programs and copy protection stay in charge. Only Steam's Web API, itch.io's API and
RetroAchievements are official interfaces for other programs; the rest may change without notice.

## Build it yourself

You need 64-bit Windows, Git, [rustup](https://rustup.rs) and the Visual Studio Build Tools with
"Desktop development with C++". rustup fetches the right compiler by itself.

```powershell
git clone https://github.com/f0rknturkoglu/BOHCALauncher.git
Set-Location BOHCALauncher
cargo run --locked -p bohca-app
```

`scripts/bootstrap-windows.ps1 -CheckOnly` tells what is missing. For an installer and a portable
ZIP in `dist/`, with PowerShell 7 and Inno Setup 6:

```powershell
.\scripts\package-windows.ps1
```

Before you change something, read [AGENTS.md](AGENTS.md) and [ROADMAP.md](ROADMAP.md).

## Guide

### Install, update and remove

**There is no public release yet.** What follows holds for the files that
[packaging](#build-it-yourself) makes.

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

### The first start

BOHCA greets you at the first start. Seven steps fill the whole window, and you can leave out
any of them, go back or jump to another one:

1. **Welcome:** choose the language.
2. **Appearance:** theme, colours and size, shown at once.
3. **Games:** search this PC for installed games of nine stores, choose Windows apps, bring your
   library over from Playnite or add a game by hand.
4. **Accounts:** sign in to Steam, Epic, GOG, Xbox and Amazon on their own pages, and choose
   your Microsoft Store region.
5. **Keys:** SteamGridDB, IGDB, Steam, itch.io and RetroAchievements, each with a link to where
   you get it and what to do there. All are optional.
6. **Preferences:** what BOHCA may do by itself.
7. **Ready:** what you have now, and where to go on.

If you close BOHCA in between, it goes on where you left. **Skip setup** ends it for good. You can
open it again under **Settings → Setup**, and everything in it is also in Settings.
Signing in to an account does not create API keys.

### Accounts

Every sign-in happens on the store's own page in a window of BOHCA, so BOHCA never sees your
password. These windows need Microsoft's WebView2, which is part of Windows 11 and of most
Windows 10 PCs. **Disconnect** clears only what BOHCA keeps; your games stay in the list. No other
browser or launcher is read or signed out.

- **Steam:** the sign-in tells BOHCA who you are. For all games you own it needs your own Web API
  key too, and game details that are visible in your Steam privacy settings. Games that your **Steam
  Family** shares with you come with a second sign-in: open Steam's **Details** under **Connections** and
  sign in at **Steam Family**. They are marked as shared, never as owned, and have a place of their own in
  the collections panel. If the family no longer shares one, it is not shown any more. An installed
  game that belongs to another account is recognized without that sign-in.
- **Epic Games:** your whole library. BOHCA signs in the way Epic's own launcher does, which Epic
  does not officially offer to others, so a change there can break it.
- **GOG:** all visible and hidden products of your account. Sign-in through Google opens
  in a second window and is little tested; through Apple it does not work.
- **Xbox / Microsoft Store:** set the two-letter region of your account in Setup or
  **Settings → General**. Games you bought stand under **Xbox owned games**; those of PC Game Pass
  and Ultimate stand apart and expire after 24 hours without a new sync. If Microsoft does not name
  some products, the others are imported and the number of missing ones is shown.
- **Amazon Games:** your whole library. Older sign-ins may need to be done once more. What Amazon's
  launcher left on this PC can be imported too; it may be out of date and is marked so.
- **itch.io:** with an API key (**Settings → Metadata & keys**), or in the browser if you registered
  an OAuth application of your own there.

Saved connections are checked at the start and every 15 minutes; after trouble BOHCA waits longer
each time. Green **Active** means that the service really answered. A saved key alone is not green.
The [bell](#notifications) tells when you have to sign in again.

If signing in to Epic or GOG does not work, open **Advanced** there and import a list as JSON, from
`legendary list --json` or `lgogdownloader --list=json`, in UTF-8. It belongs to a name you choose
and counts as unverified.

### Your collection

- **Connections** looks for installed games of Steam, Epic, GOG, Amazon, Ubisoft Connect,
  Battle.net, EA, Rockstar and itch.io, and those of Riot, HoYoPlay and Minecraft, which start
  through their own programs. Further Steam folders can be entered in Settings, one per
  line. **Choose installed applications** lists the apps of Windows; pick the games yourself.
- **EA, Ubisoft and Battle.net** do not let other programs ask what you own. If you use GOG Galaxy
  and connected them there, BOHCA reads those games from Galaxy's file on this PC, at its start and
  whenever you scan one of the three. No sign-in is needed. The list is as complete and as new as
  Galaxy's own: if a game is missing, open Galaxy and refresh the connection there. Games that you
  bought at Steam or Epic come from there.
- **Add game** takes any `.exe`. Check the title, folder and options (one per line), then save. This
  does not start it.
- Finding a game never starts it, and BOHCA only reads the files of the launchers.

**Ctrl+K** opens a list of every game, page and action. Type part of a name, or its
first letters ("gta"), choose with the arrow keys and press Enter: an installed game
starts, and any other game opens its page. Shift+Enter always opens the game page, and
Esc closes the list. On a game page it also offers actions for that game. Clicking
"Ctrl K" in the search box does the same. It finds single settings too, such as "contrast", and
leads to them. The field above the pages of the settings does the same there.

You can also write what you are looking for, such as "installed racing games under 20 GB" or
"unplayed co-op games under 10 hours". BOHCA reads such words by fixed rules on your PC, in the
language you chose, and in English.

Search titles/tags in the library with Ctrl+F. Both searches ignore case, accents and
punctuation, so "halflife" finds Half-Life and "pokemon" finds Pokémon. If nothing fits,
they look for typing mistakes: "oblibion" finds Oblivion, marked as a similar name. Words
of up to three letters and numbers have to be right. **View** switches between covers and a list and
sets the cover size and the order; choose the current order again to reverse it. Every tab and
collection keeps an order of its own; those you never sorted follow **All games**. In the order of
titles, letters stand beside a long library: click one, or draw along them, to go there. In the
list, a click on a column heading sorts by it, and the button at the end of the headings
chooses the columns. Drag a heading to move its column, or use the arrows in that
menu. **Group** in the same menu splits the library by status, store, genre or year; a click on the
heading of a group folds it. Select library presets, toggle
favorites, and save current queries/presets as named views in Settings. Click a
game to show it in a side panel, and choose **Open game page** there for the rest.
When the window is too narrow for the panel, a click opens the game page. Clicking
the shown game twice launches its preferred profile. The stack icon beside the tabs
opens the collections panel. Soundtracks, art books, add-ons, editors and test versions that a store
lists among your games stand there under **More → Not games**. Give one a status or make it a
favorite if it is a game after all.

**Smart collections** in that panel fill themselves. Press **+**, give a name and add
rules, such as "Time to beat: at most 10 hours" and "Played: Never played". Choose whether a game has
to fit all rules or any one of them; the dialog shows which games fit while you change
the rules. Rules can look at the store, tags, genre, installation, favorites, playtime,
last played, time to beat and your rating. A game without a known time to beat or rating
fits neither "at least" nor "at most". The pencil beside the chosen collection changes or
deletes it; games are never deleted with it. **Keep as smart collection** in the filter
panel starts one from the current filters. The first four are also tabs above the
library, and Ctrl+K finds all of them by name.

**Language, way of playing, series.** The filter panel also finds games that speak your language,
apart for interface, subtitles and audio, and games to play together, online or on one screen. Steam
tells this about its games; for others it stays unknown, and they are left out. Games of one series
stand together when you choose the series, and the page of a game lists the others. **Friend** shows
which games you both have; with a hidden library BOHCA says that it does not know.

**Status and notes.** Mark a game as Playing, Backlog, Completed or Dropped in its menu,
in the side panel or on its page. Click the chosen status again to clear it. Each status
in use gets a place in the collections panel, and Playing and Backlog also get a tab. The
game page keeps a note, for example about where you left off.

**Several games at once.** Ctrl+click or Shift+click games in the library, press Ctrl+A,
or right-click one and pick **Choose several games**. The bar at the bottom changes status,
tags and favorites of all of them, or hides them. **Ctrl+Z** takes back such changes one by
one until BOHCA closes, and Ctrl+Y repeats them. This includes the Edit game dialog: name,
description, tags, pictures, time to beat, launch options, merging and splitting. A picture
can only come back while its file is still in the picture storage. When BOHCA installed some of
the chosen games, the bar also moves or uninstalls them; see
[Update, repair, move and uninstall games](#update-repair-move-and-uninstall-games).

**What should I play?** on Home, or in the Ctrl+K list, suggests a game from your library.
Say how much time you have; BOHCA looks at your statuses, ratings, favorite genres and how
long games take, and says why it picked one. Nothing leaves your computer.

### Copies and syncing with stores

**Connections** keeps scans of this PC, accounts and cached lists apart. Choose a recent run to
see what was added, changed, unchanged or gone, field by field. A scan that failed or was not
complete never removes anything. If a whole source disappears, or at least ten copies that are
half of it, BOHCA holds that back until you confirm a fresh scan; first check whether a drive
is missing.

**The same game from several stores:** open the review in **Health**. BOHCA shows the evidence and
what speaks against it. Choose the entry to keep and confirm. **Not the same game** is remembered.
Similar names are never merged by themselves, and **Split** takes a copy out again. In the library,
entries with exactly the same title are shown once, in the order Steam, Xbox, Epic, GOG; turn that
off in **Settings → General**. Nothing is deleted by it.

**Hide from library** keeps the files and the history. Hidden games come back in Settings.

### The game page

The header shows the artwork, cover, title, an accurate state line and the actions:
Play, favourite, launch options, saves and edit, with everything else behind the
three-dot menu. The row below shows playtime, completion estimates, critics when known,
and your rating: click the stars to rate a game and the same star again to clear it.
Uninstalled games never show a fake Play button; they offer to install or open the
store instead. The tabs below are:

- **Overview:** trailers and screenshots, the description, installation details and facts. Trailers
  play in the page after their first seconds have arrived; **Theater** opens a larger window.
- **News:** what the makers of the game wrote lately. See [News of your games](#news-of-your-games).
- **Achievements:** shown when BOHCA found any. See [Achievements](#achievements).
- **Gallery:** your screenshots and clips of the game, when there are any.
- **Install & launch:** each store copy with its status, the launch profiles, and the programs that open
  together with the game.
- **Saves:** where the saves are, and backups of them. See [Save backups](#save-backups).
- **Requirements:** shown when the store publishes them. One sentence says whether the game runs on this
  PC. When BOHCA does not know a part well enough, it says that instead of guessing.

**Where you were** shows your last session, what you unlocked in it and your note. **How it ran**
appears after a measured session; see [Frame rate of your games](#frame-rate-of-your-games).

**Like this in your library** lists up to six of your games that resemble this one: by genre, by what
their descriptions say and by who made them. It is worked out on your PC. The other parts of a
series have their own card and are not repeated there.

**Before a game starts** BOHCA takes a short look: a drive that is almost full, an update that waits, a
missing console file, newer saves from another PC, or a controller that is almost empty. You only hear
of it when something is wrong, and **Play anyway** is always there. Turn it off in Settings → General.

**Launch profiles** say how a game is started. For a program you choose yourself they hold its file, its
folder, arguments and environment variables, one on each line as `NAME=value`. Only that program sees
those. Windows does not pass them to a program that asks for administrator rights; BOHCA says so
instead of starting it without them. The pencil changes a profile, the cross removes one of your own.

**Programs that open with games,** such as OBS, Discord or a mod manager: add them on **Install &
launch** for one game, or in Settings → General for every game. One that already runs is left alone.
If you want, BOHCA asks the ones it opened to close when the game is over. It never forces them, so a
program that only hides beside the clock when it is closed stays there.

**When a game is over,** a small card tells how long you played, how much that is in total, which
achievements you unlocked and how it ran, if that was measured. Stores report achievements a little
later, so they can appear after a while. Settings → General → **When a game is over** turns the card
off, and can also bring BOHCA to the front after games you started from it.

**A game on a drive that is not connected** is not treated as deleted. Its page says which drive is
missing, and it can be played again as soon as the drive is back.

**If a game does not open,** BOHCA looks for the reason in what Windows noted and in the files of the
game: a missing runtime, missing files, a failed graphics driver. It names one only when it found
one, and offers what helps. An installer runs only after your click.

**Missing packages** on the **Health** page looks through all installed games at once for Visual C++,
DirectX, .NET and others that they need and this PC lacks. It opens the page of the maker, or the
installer that came with the game. BOHCA never installs one by itself.

**The screen of a game:** under **Edit → Launch** you choose a resolution, a refresh rate and HDR
for one game. The main screen changes when you start the game from BOHCA and goes back when the game
closes, also if BOHCA itself crashes. Games that you start elsewhere leave the screen as it is.

**Close game** in BOHCA and in the in-game panel asks the game to close, as its own cross would. If it
stays open you can force it, after a warning, since what it has not saved is then lost.

**The in-game panel** opens with Shift+F9, or the keys you choose in Settings → General. There you also
choose what it shows: playtime, frame rate, music, volume, achievements and notes. The music is
whatever program on this PC plays and answers to the media keys of a keyboard, such as Spotify or a
browser; you can pause it and go to the next or previous song. BOHCA asks Windows for the title only
while the panel is open and does not keep it.

**From a controller:** choose a button for the panel, for a clip or for a screenshot in Settings →
General → **Controller while a game runs**. Hold View and press it. None is chosen at first, because both
buttons also reach the game. In the panel, a direction goes from one button to the next, A presses
it, B closes the panel and LB and RB change between achievements and notes. Some games keep listening to
the controller while the panel is open. This works with Xbox-compatible controllers; others tell only
the program in front what they do. A short tone tells whether the screenshot was taken.

**Shortcuts:** the menu of a game puts one on the desktop or in the Start menu. It starts the game
through BOHCA, so playtime and save backups go on. The games you played last are also in the menus of
the icon on the taskbar and of the one beside the clock.

Ownership is shown honestly: installed, verified ownership, historical ownership,
cached Amazon observation and Game Pass subscription access are labelled
separately and never merged into a single "owned" claim.

### Playtime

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

**Pause the time** beside **Close game**, in the in-game panel, in the menu of a game and in couch mode
stops the count while the game stays open, for example when you leave it running overnight. Press it
again to go on. The next session counts as usual.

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

### Pictures, descriptions and corrections

Missing covers, descriptions, icons, backgrounds, logos and completion times are filled in small
batches. Two switches for this are under **Settings → General → Automatic library care**. The bell
shows progress and lets you pause, resume, retry or cancel; **Cancel all** also pauses what would
come next. Offline mode stops all of it. The number on its **Fill missing** button is how many games
still lack something, and the line above says what. What was found nowhere is asked for again after a
week; the button asks at once.

- **SteamGridDB** (your key): covers, backgrounds, logos and icons.
- **IGDB** (client ID and client secret of an application you make at Twitch): descriptions, genres,
  makers, dates, ratings and covers. BOHCA fetches the passes it needs from Twitch by itself.
- Without keys, the public pages of Steam and GOG fill what they can.

BOHCA takes the best title that is similar enough. If it is the wrong one, open **Edit game** and
choose another match or picture. What you choose or write yourself is locked and never replaced;
you can unlock it there. Every value shows where it came from.

### Completion estimates

Each game page can store Main Story, Main + Extras, Completionist and All Styles
estimates separately from BOHCA-tracked playtime. Missing estimates download
automatically when enabled in General settings. **Set <style>** records your own
hours; **Download estimates** requests a lookup manually, and **Search /
change match** selects a result explicitly. Native HLTB lookup uses the public
website search protocol and caches recent estimates. Manual/imported values are
preserved. Suggested and selected matches are labelled, and the source website
remains available.

### Achievements

**Connections → Achievements** shows where they come from and what each store needs:

- **Steam:** from the files of the Steam client on this PC, for games you started here.
  With a Steam Web API key in **Settings → Metadata & keys**, all other Steam games too.
- **Epic Games:** connect your Epic account under **Connections**. Your Epic achievements
  must be visible to others.
- **GOG:** connect your GOG account under **Connections**. Your GOG profile must be public,
  and the texts are in English.
- **Xbox, EA and Ubisoft Connect:** select **Sign in** next to the store and sign in on its
  own page. BOHCA never sees your password. **Sign out** removes the sign-in from this PC.
  The terms of EA and Ubisoft do not provide for other programs asking their services. Without this
  sign-in BOHCA asks them nothing.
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

**Three you are after:** point at a locked achievement and click the pin. Up to three of a game then
stand at the top of its list, in the in-game panel and on the Achievements page, until you have them.

**If a store does not tell:** the tick beside a locked achievement marks it as unlocked by hand. It
says so there, counts for the game, and has no date, so your calendar stays true. Once the store tells
it itself, the mark goes. Marks stay on this PC.

Unlocked achievements that fewer than one in ten players have wear a golden frame.

**Console games:** your emulator unlocks the achievements, so sign in to RetroAchievements
there too; BOHCA shows them. It finds out on this PC which game a file is, in the same way as
the emulator, and sends no file names. A changed or unusual copy of a game may not be known, and
then has no achievements in the emulator either. Discs packed as `.chd`, `.rvz` or `.cso`, `.7z`
files, and games for the Dreamcast, the Wii and the PC Engine CD are found by their name, so the file
should be named after the game. With many games the first round takes a while: BOHCA asks for
one game every two seconds.

How many players have an achievement on Steam is asked with the number of the game only.
Offline mode, paused downloads or turning off automatic metadata stops all online questions.

### Your year

**Statistics** shows every day of the past year: the more you played, the brighter. Click a
day to see its sessions. Only playtime that BOHCA counted itself has a day.

Below it you see on which days of the week and at which hours you play. Point at a bar for the time.

**A goal for the year:** choose how many games you want to finish. Statistics then shows how many are
done, whether you are ahead or behind, and their covers. A game counts once you set it to Completed.
Its day is the last one you played it, or today if BOHCA never saw it played. When you sort several
games at once, only those with a known day get one. Change the day under **Edit** on the page of the game.

**Look back on your year** makes a picture of your most played games, playtime, longest
streak and achievements. Save it or copy it to share it; BOHCA does not upload it. **Watch as a
story** shows the year page by page over the whole window.

The same page sums up this and last week and month and compares them with the time before. When a
week or a month is over, a short summary arrives in the bell.

### Screenshots and clips

The **Gallery** shows screenshots taken with Steam, and screenshots and clips from the
Windows Game Bar, sorted by month. Click one to see it large, and use the arrow keys to go
through them. Clips open in your own video player. **Cut** makes a shorter clip out of one: choose
where it begins and ends. Nothing is encoded again, so it is quick and looks the same, and your clip
stays. The new one may begin up to a second earlier; with clips of other programs it can be more, and
BOHCA tells you then. BOHCA never changes what is there; to delete
something, use **Show in folder**. Recordings made with Steam's own recorder are not shown.
Game Bar captures are matched by the title of the window; those that fit no game are shown
under the title of the window. Captures of hidden games are left out.

**Clips of your own:** switch on **Keep the last moments while a game runs** in Settings →
General and choose a length from 15 seconds to 5 minutes. Then press Shift+F7, or the keys you chose there, when something worth keeping has
happened. A short tone tells you that the clip is in the gallery; the other tone means that it did
not work, and the bell says why.

- The clip is an MP4 file with 60 pictures a second, at most 1920x1080. Half a minute takes about
  75 MB. Up to a minute is kept in memory, and nothing is written to the drive before you press the
  keys. Longer ones are kept on the drive, up to 150 MB a minute, until the game ends.
- Only the game's own window and sound are recorded: no other programs, no voice chat in another
  program, and not your microphone. Nothing is put into the game.
- It works for games in a window or without borders. In exclusive full screen and beside anti-cheat
  software nothing is recorded.
- It needs a PC with two graphics cards, as most gaming laptops are, where the screen is connected to
  the slower one. On other PCs recording would take time from the game, so BOHCA does not offer it
  there yet; Settings say so.

**When an achievement is unlocked,** BOHCA can take a picture or save a clip: choose it in Settings →
General. This works with Steam games only, as other stores tell it after the game. If Steam
writes the achievement down too late, nothing is kept, rather than a picture of something else.

### Frame rate of your games

Switch on **Measure how smoothly games run** in Settings → General. The in-game panel then shows the
pictures a second of this session and of its slowest hundredth, and the page of the game keeps the
last twelve sessions with one sentence on how it ran. Sessions with less than two minutes in front are
not kept, and only the game in front is measured.

BOHCA reads what Windows itself writes down when a program shows a picture. Nothing enters the game.
Windows lets only administrators and the members of a group of its own read this, so the first time
you press **Ask Windows** and allow it; then sign out of Windows and in again. That group may read
performance records of the whole PC. To take it back, remove your account from *Performance Log
Users* in Windows' computer management.

The panel also shows how warm the graphics card is, if its driver tells. This needs no permission.

### Save backups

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

Saves in the Windows registry are backed up and restored too, if they lie in the game's own key
below `HKEY_CURRENT_USER\Software`. After a game closes, changed saves are backed up by themselves;
**Settings → General** turns this off and says how many of these backups are kept. It can also back
up every few minutes while the game runs; a file that is being written is left for the next time.

Give a backup a **name**, such as "before the last boss", and **pin** it so that it is never deleted
by itself. **Backups of the library** in the settings keeps the last seven daily copies of the
library itself.

**Console games:** BOHCA finds the saves of RetroArch, Dolphin, PCSX2, DuckStation and PPSSPP, memory
cards included. Saved states are included for RetroArch only, as those of the others are very large.
If a card holds saves of several games, restoring it puts all of them back, and the tab says so.

Not covered: registry saves anywhere else, and saves that exist only online.

### Mods

Games that have mods at [Thunderstore](https://thunderstore.io) show a **Mods** tab on their
page once they are installed. This covers games using BepInEx, MelonLoader, Shimloader,
ReturnOfModding, GDWeave or Lovely, bought on Steam, GOG or itch.io or added by hand. Copies from
Epic and Xbox cannot be started with mods yet. You can also install local `.zip` mod archives
with **Install from file…**.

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
- Started from its store, the game runs without mods. Loaders other than BepInEx would load with
  every start, so BOHCA puts them beside the game only while it runs with mods.
- **Clean the game folder** takes out the files that load the mods. Everything else of the mods
  is in BOHCA's own data folder, and BOHCA never changes a file of the game.

If another mod manager already put its loader beside the game, BOHCA leaves that alone and says
so. Remove it there first.

BOHCA asks Thunderstore once a week which games have mods, when you open the page of a game. It
reads the public list of a game's mods when you open the tab, at most every six hours. Nothing
about you or your PC is sent, and in offline mode nobody is asked.

### Sync between your PCs

**Settings → Sync** keeps the library the same on several PCs. Choose a folder that all of
them can open: in OneDrive, Google Drive, Dropbox or Syncthing, on a network drive or on a
USB stick. On the first PC you choose a password, on the others you enter it once. BOHCA
makes a folder "BOHCA Sync" there and only reads and writes files in it; carrying them is up
to your cloud drive or network.

**Write the password down.** Everything in the folder is encrypted with it, and nobody can
recover it. If it is lost, your libraries are still there: turn syncing off and start again
with another folder.

Synced are favorites, status and the day you finished a game, ratings, notes, tags, your own titles and details, times you
entered yourself, hidden games, smart collections, saved filters, your wish list and the
playtime BOHCA counted. BOHCA looks for changes of the others every minute, and every ten minutes while you
play. If you change the same thing on two PCs, the later change counts. Notes that were on both
PCs before they knew each other are put one below the other.

Not synced are accounts, keys, installed games, folders, artwork, merged copies and the other
settings. A game shows up on another PC once you connect the same account there; until then what
belongs to it waits. Programs you added yourself are matched by their exact title.

**Sync saves too** puts the saves of a game into the folder after you played it, and after
**Back up now**. If another PC has newer ones, the game page says so before you start; **Use on
this PC** or **Bring them here and play** puts them in place and backs up yours first. Nothing is replaced without that click.
Each PC keeps its last three saves of a game in the folder. Not shared are saves over 1 GB,
saves found only by the folder's name, and memory cards that also hold other games. If a store syncs the saves
of a game itself, let one of the two do it.

A library backup that you restore gets the newer values of your other PCs again. Turn syncing
off first if you do not want that.

### Install games from GOG

Games you own on GOG can be installed without GOG Galaxy. Connect GOG under **Connections**,
open a game that is not installed and choose **Install**. BOHCA asks GOG for its installers
and shows the languages, the size, the free space and your add-ons, each of which you can leave out.
The language of BOHCA is chosen when GOG has it, otherwise English.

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

**Speed and times** on the Downloads page sets a limit, slows down for an hour, or downloads only
between certain hours. **When all is done** can put the PC to sleep or shut it down; BOHCA counts down
60 seconds first, and **Leave it on** stops it.

How to update, move or uninstall these games is told below. Goodies, older versions and
installers for other systems are not offered.

### Install games from itch.io

Games you own on itch.io can be installed without the itch app. Save an API key from itch.io
under **Settings → Metadata & keys**, open a game that is not installed and choose **Install**.
When a game comes in several versions, you choose one; demos and 32-bit versions stand last.

The first time, BOHCA also fetches butler (11 MB), itch.io's own tool. It unpacks the game and
compares it with what its makers uploaded. Pausing, going on after a power cut, the folder and
the setting for the downloaded files work as with GOG.

BOHCA never installs a game into a folder that already has something else in it. Extra programs
that a game asks for, such as a Visual C++ package, are not installed for you. Browser games,
`.msi` packages and files that lie on other sites are not offered.

### Update, repair, move and uninstall games

This is for games that BOHCA itself installed from GOG and itch.io. You find them at the end of
the page **Downloads**, and the same buttons on the page of the game under **Install & launch
options**. Games that a store's own program installed are left to that program. Close the game
first; one game is worked on at a time.

To move or uninstall several, choose them in the library and press **Move** or **Uninstall** in the
bar at the bottom. The dialog lists them with their sizes and says how many of the chosen ones BOHCA
did not install. They are done one after the other. One that fails does not stop the others, each
can be taken out of the line, and **Skip the rest** drops all that still wait.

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

### Epic's new launcher

BOHCA finds installed games of both Epic launchers, also if you have only the new one.
Refresh the library after you install or remove a game there. **Install** and **Play** open
Epic's launcher; BOHCA does not download Epic games itself.

### See what takes the room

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

### Your own console games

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
console later, **Get the core** appears beside it. BOHCA brings no BIOS files. When a console needs
one and it is missing, the page says so, names the file and opens the folder where the emulator
looks for it. It comes from your own console.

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

### News of your games

The home page shows the newest news of twelve games: those you played last, then others that are
installed. Select one to read it in BOHCA. The **News** tab of a game has its last ten, and
**Read in the browser** opens the page in Steam, which also has the videos.

The news come from the public pages of Steam's shop, in the language of BOHCA when the makers
translated them. You need no account. A copy from another store has news too when Steam sells the
game; on the home page only Steam copies are counted. What was read once stays readable offline.

BOHCA asks for the home page at most every six hours. Turn it off under **Settings → General →
Automatic library care → Show news of my games on the home page**.

### Wish list and prices

Open **Wish list** on the left. Type the name of a game and press Enter: BOHCA looks at Steam,
GOG and Epic Games and shows their prices. **Add to the list** keeps the game there.

- A click on a price opens the page of the game in that shop, in your browser. BOHCA sells
  nothing and earns nothing from it.
- You are told once when a game on the list is discounted. With the flag on the right of a game
  you set a price of your own instead; you then hear of it only at that price or below.
- *Lowest that BOHCA saw* begins on the day you add the game. For the lowest price ever and a chart of
  the last two years, get a free key from IsThereAnyDeal and enter it in **Settings → Metadata & keys**.
- **Still to come** lists when the games of your list come out. The bell tells you on the day.
- *In your library* marks games that you have already.
- **On sale** at the top shows what each shop sells for less now, with what many people buy
  first. The plus puts a game on your list. You can leave out games you have, and small discounts.
- **Free games** shows what Epic Games and GOG give away now or next. Take it in the shop itself.
  Amazon Prime has no public list; if you switch it on below, BOHCA reads one that the project LootScraper
  keeps (feed.eikowagenknecht.com).
- You are told once more when such a discount ends within a day and a half.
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

### Friends

Under **Settings → General**, at **Show my friends on the home page**, switch on the stores whose
friends you want to see: Steam, Xbox, Epic Games, GOG. The home page then shows who is online and
what they play, and the page of a game says who plays it now. A click on a friend opens the game if
you have it, otherwise their profile at the store.

- **Steam** needs your own Steam Web API key (**Settings → Metadata & keys**) and your friends list
  set to public in the privacy settings of your Steam profile. Friends with a private profile look
  offline.
- **Xbox, Epic Games and GOG** use the sign-in that you made for your library under **Connections**.
  There is nothing else to set up. For GOG, a friend that you add shows up after up to six hours.

BOHCA asks every two minutes and saves nothing about your friends. It only looks: it does not tell
the stores or your friends that you are online, and there is no chat.

### Notifications

The bell at the top right keeps what happened while you were not looking: new achievements, price
drops on your wish list, finished installs and newer versions, new games in a store's library,
sign-ins that ran out, and problems. The number on it is how many you have not read, red if one of
them needs you.

- A click opens what it is about and marks it as read. The small tick marks it without opening.
- **Mark all as read** and then **Remove read ones** clear the list; **Unread** shows only what is new.
- The newest 100 are kept in the library file, on this PC only. The same problem twice is one entry,
  and a sign-in that works again takes its entry away.

**Settings → General → Notifications** chooses which kinds you want to hear of. While a game runs, BOHCA
keeps them for later and tells you afterwards how many there were; that can be switched off.

**Activity**, the other side of the same window, shows what BOHCA is doing, connections that fail and
what the library lacks.

### Couch mode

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

**When a controller is switched on,** BOHCA offers couch mode if it is in front. In the settings you can
let it open at once or not at all. The Xbox or PlayStation button opens it too, even while BOHCA is
beside the clock.

The top of the screen shows the clock and, where the PC has them, the battery and the strength of the
Wi-Fi. Beside them is the battery of each controller without a cable that tells it; many connected by
Bluetooth do not.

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

### Keyboard, size and contrast

The arrow keys choose a game on Home and in the library, Enter opens it and the menu key
(or Shift+F10) shows its menu. Tab moves through everything else, with a ring around the
current place; Enter or Space presses it. Up, Down, Page Up and Page Down scroll other
pages, and Esc closes dialogs. Screen readers get the names of all controls.

Under **Settings → General → Accessibility**:

- **Interface size** enlarges everything up to 150 %, as far as the screen has room.
- **High contrast** uses plain backgrounds and solid outlines without tint from artwork.
- **Less motion** stops fades and spinning icons and never starts trailers by itself.

All three follow Windows at first: its text size, contrast themes and animation effects.

### Language

BOHCA speaks 20 languages: English, Türkçe, Deutsch, Français, Español, Português (Brasil),
Italiano, Русский, Polski, 日本語, 한국어, 简体中文, 繁體中文, Nederlands, Українська, Čeština,
Svenska, Magyar, Română and Tiếng Việt. It follows the language of Windows until you choose one
under **Settings → General → Language**, or press **Ctrl+K** and type `language` or `dil`.
The change shows at once. Names, descriptions, genres and dates from the stores stay in the
language they arrive in. Log files and the command line options are always in English. In other
languages, the palette also finds pages and actions by their English names.

### Tray and starting with Windows

Closing the window leaves BOHCA running beside the clock. Click its icon to open it, or
right-click it to quit. **Settings → General → Keep running beside the clock when the
window is closed** turns this off, so that closing the window quits BOHCA.

**Start with Windows, hidden beside the clock** is off at first. It applies to your
Windows account and to this copy of BOHCA; after moving the program, turn it on again.
Turning BOHCA off in Task Manager's startup list works too.

### Migrate from Playnite

1. Close Playnite completely, also beside the clock. It keeps its library to itself while it runs.
2. In **Settings → Library & storage → Migrate from Playnite**, press **Import Playnite library
   folder…**. The window opens at Playnite's library, when it is installed for you; otherwise choose
   the folder `library`, usually `%APPDATA%\Playnite\library`, or the one beside a portable Playnite.
3. Look at the preview of new, linked and already-imported games, choose what to take over, and press
   **Apply import**.

Names, playtime, last played, favourites, hidden games, notes, genres, developers, tags, your
completion status, covers, backgrounds and the program of games you added by hand come along. BOHCA
only reads Playnite's files. Before it writes, it makes a recovery backup, and everything is applied
in one step. Games, favourites, locks, artwork and play history that are already in BOHCA stay, and
importing again does not create duplicates. Passwords, cookies and sign-ins are never imported.

A JSON export (one file up to 128 MiB, or a folder with such files) works too.

### Frame rate and cache

Settings limits the interface to 60, 120, 144 or 240 frames per second; 120 is the default. A
display never shows more than its own rate, and a window in which nothing moves draws nothing. While
a game covers the window, BOHCA lets go of its pictures and draws nothing at all.

Pictures may take 1 GB on the drive, which you can change. BOHCA then clears out old ones that are
not in use. Pictures you chose stay, even above the limit.

### If something goes wrong

**Health** lists missing pictures, folders that are gone, sources that failed and downloads that did
not work, each with a way to repair it. **Settings → Library & storage** shows where the library is.

**Backups:** a SQLite backup holds everything except pictures and sign-ins. Restoring checks the
file and shows what would change: how many games, statuses, notes and hours are there now and would be
then. Nothing happens until you agree, and the current library is backed up first. The JSON export is meant for moving games, titles,
launch options and tags; importing it only adds. Existing files are never overwritten.

**Moving to a new PC:** **Settings → Library & storage → Move to another PC** writes one file with the
library, the settings and, if you want, the pictures. On the new PC choose it with **Restore a library**.
Sign-ins, keys, saves of games and clips are not in it; sign in anew there.

**A file for asking for help:** the same page writes a report about BOHCA and the last messages of its
log. Names, folders, addresses and keys are taken out. You read it first; BOHCA sends it nowhere.

**Options for the command line:** `--data-dir <absolute path>` uses another library, `--diagnose`
checks the storage without a window, `--quit` closes the running BOHCA, `--tray` starts it hidden and
`--couch` in couch mode. `--play <id>` starts a game, which is what the shortcuts use. `--help` lists the rest, which are for development.

## Privacy

BOHCA has no server and no telemetry. It asks only the stores and services you use, and each part of
the guide says what is sent. Settings show every address that BOHCA asked since it was started, and
how often. Offline mode stops all of it. Passwords are typed on the stores' own
pages. Keys and sign-ins are kept in the Windows Credential Manager and in browser profiles of
BOHCA, never in the library, in exports or in logs.

## Licences

BOHCA is available under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), as you like. What it
contains keeps its own terms, which `scripts/third-party-notices.ps1` collects for every package:

- **GPUI** by Zed Industries (Apache-2.0), two crates of it [changed](vendor/README.md).
- **Phosphor Icons** (MIT) and the font **Geist** (OFL-1.1); see [icons](crates/bohca-app/assets/icons/README.md)
  and [fonts](crates/bohca-app/assets/fonts/README.md).
- **Store logos** from PlayniteExtensions (MIT) and from SteamGridDB and Twitch; see
  [their sources](crates/bohca-app/assets/providers/README.md). They stand for the services and do
  not mean that those support BOHCA.
- Microsoft's **WebView2 loader** (SDK 1.0.3800.47), linked through webview2-com 0.39.1 (MIT); the terms of
  both are in [packaging/third-party](packaging/third-party).
- `option-ext` (MPL-2.0), whose source goes along in every package.

Not contained, but fetched when needed: save locations from the
[Ludusavi Manifest](https://github.com/mtkennerly/ludusavi-manifest) and
[PCGamingWiki](https://www.pcgamingwiki.com), which allow only non-commercial use with their name;
butler by itch.io (MIT); emulators and mods from their makers; pictures and texts of games, which
belong to their owners. The HowLongToBeat lookup was written after studying
[Lacro59's plugin](https://github.com/Lacro59/playnite-howlongtobeat-plugin) (MIT) without using
its code.
