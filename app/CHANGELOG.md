# Changelog

What changed in each version of the Patch Pilot app. The section for a version
becomes its release notes, which the app shows when it offers that update
(see `docs/releasing.md`). Write for users, not developers.

## 0.4.82 - 2026-12-03

### New

- **Open a preset folder from its icon.** On This machine > Advanced > Preset folders, click a folder's little icon to open it in Explorer or Finder. Hover over it to see the full path, which tells folders with the same name apart.

### Fixed

- **Sync that downloads everything and then starts over.** On a Mac where Reaper's Scripts, Themes, FX Chains or template folders were links to a place that no longer exists (for example an old Dropbox folder), synced files had nowhere to land, so every sync fetched them again. This machine now says which folders are dead links, and one button, **Make them real folders**, swaps each for an empty folder. The link pointed at nothing, so nothing is lost, and the files arrive with the next sync.

## 0.4.81 - 2026-12-03

### Fixed

- **"Link offline" on a big rig, for good.** 0.4.79 wasn't enough for a rig whose list is over the sync service's size limit on its own. Patch Pilot now sends a big list in several parts, so there's no limit to hit. Update every linked machine: one on an older version stays online but won't see news from a big rig until it updates.

## 0.4.80 - 2026-12-03

### Fixed

- **Blank white tray popover on a Mac.** macOS can stop the part of Patch Pilot that draws a window, for example when a big session uses a lot of memory, and the popover or main window then stayed white until you quit. Patch Pilot now notices and draws it again on its own.

## 0.4.79 - 2026-12-03

### Changed

- **Name your Primary Rig.** Hover its line under This machine › Advanced and click Rename, or use Settings › Primary Rig › Name. The name shows up on all your linked machines, and the "v5"-style number now only shows in hover hints and History.

### Fixed

- **"Link offline" on a big rig.** Since 0.4.78 the Primary machine could say its list was too big for the sync service and stop syncing live. It now leaves the oldest Primary Rig versions out of what it sends when they don't fit, so the link stays online. Your other machines still get the latest Primary Rig.

## 0.4.78 - 2026-12-03

### Changed

- **The Primary Rig keeps itself up to date.** On your Primary machine, a plug-in you install or a preset, template or script you edit becomes part of the Primary Rig after the next scan, and your other machines catch up. No more pressing Update Primary Rig. If a scan is suddenly missing a big part of the rig (a drive that wasn't plugged in, say), it waits for you instead. Prefer to do it by hand? Settings › Primary Rig.
- **Go back to an earlier Primary Rig.** History now lists Primary Rig versions and what changed in each; "Use this version…" brings an earlier one back.
- First-run setup and the tour explain it.

## 0.4.77 - 2026-12-03

### Fixed

- **A broken folder link is named in plain words.** If a folder in Reaper's resource folder (Scripts, say) is a link to somewhere that no longer exists, or a Finder alias, bringing files into it used to fail with "File exists (os error 17)". Patch Pilot now says which folder it is and where it points, before changing anything, and the startup action notice explains it instead of offering a button that can't work.
- The startup action notice reads "so they come from …" instead of "so them come from …".

## 0.4.76 - 2026-12-03

### Fixed

- **Reaper's startup action notice can bring over scripts the Primary Rig doesn't have yet.** When a script your startup action runs is missing here and the saved Primary Rig is older than that script, Patch Pilot now copies it from the linked machine that has it (your Primary machine, usually) instead of saying nobody has it.

## 0.4.75 - 2026-12-02

### Fixed

- **The GitHub download count moves.** "Downloading 0 of … changed files" now counts up after every batch. A batch of big files (old backup lists are about 17 MB each) used to leave it at 0 for minutes while it was working.

## 0.4.74 - 2026-12-02

### Fixed

- **Syncing through GitHub downloads only what changed.** A Mac or PC that was missing more than 50 files used to download your whole GitHub repo again (several gigabytes, mostly old backup lists), which is why the Mac kept showing thousands of files downloading. Patch Pilot now asks GitHub for exactly the files this machine doesn't have, looks only in folders that changed since the last sync, and does nothing at all when nothing changed. A GitHub answer that was cut off can no longer make Patch Pilot think files were removed and fetch them all again.

## 0.4.73 - 2026-12-02

### New

- **Set a plug-in's vendor, once for every machine.** In All plug-ins (This machine, under Advanced), hover a plug-in and click **Set vendor**, or right-click it. Type or pick the vendor and press Enter. The plug-in moves under that vendor here and on every linked machine. Right-click and **Use the detected vendor** puts it back.

### Fixed

- **Fewer plug-ins under "Unknown vendor".** Older Valhalla plug-ins (ValhallaDelay, ValhallaShimmer) now go under Valhalla DSP, T-RackS 5 under IK Multimedia, VISION 4X under Excite Audio, MORPH and MORPH SC under Zynaptiq, and a DynOne3 AAX joins the DynOne3 you already have under Leapwing Audio. Plug-ins like Soundtower's PRO 3 PlugSE also get their vendor and version now. This takes effect on the scan after updating.

## 0.4.71 - 2026-12-02

### Improved

- **Hover for an explanation, everywhere.** Rest the pointer on a group, tag, number or button and a small note says what it means, in plain words: what "New here", "Edited here" or "Not in Primary" are and whether they lower the score, what the parity score measures, what a tag like "template" or "edited since" is telling you, what each plug-in format is, and what a button will do before you click it. The notes open quickly and match the app's look.
- **Compare's "Item by item" list can be put away.** A Hide button at its top folds the whole list to one line ("Item by item · 3 need a look"). Patch Pilot remembers the choice.

### Fixed

- **Versions in "Updated here" read old to new.** A plug-in you updated showed as "1.11.1 → 1.11.0", which looked like a downgrade. It now reads "1.11.0 → 1.11.1", and hovering the versions says which is installed and which is in the Primary Rig.

## 0.4.70 - 2026-12-02

### Fixed

- **This machine no longer sits on "Checking…" when you switch back to it.** It shows the last sync status right away and checks again quietly. Patch Pilot used to re-read every backup's file list each time; it now reads each one once.
- **"Getting in sync" no longer gives your other machine's to-dos.** It now says what this machine is waiting for.

## 0.4.69 - 2026-12-02

### Fixed

- **Templates no longer say they're missing plug-ins you have.** Ableton names a plug-in the way Live shows it ("Kick 2", "TR5 One", "Pro-C 3", "Little Plate"), while the plug-in's own file can call it something a little different ("Kick2", "One", "FabFilter Pro-C", "LittlePlate"). Patch Pilot now also matches by the plug-in's file name and ignores spaces, dashes and `x64`, so only plug-ins that really aren't installed are listed.

## 0.4.68 - 2026-12-02

### Fixed

- **No more yellow "name only" tags in All plug-ins.** Some plug-ins (for example Arturia's on Windows) ship a Pro Tools (AAX) copy with no version info inside, so that one copy could only be known by its file name, and it tagged the whole plug-in. A plug-in now counts as identified when any of its copies is, and the tag is gone from All plug-ins and Compare's rows. Hover a plug-in's name to see when it really is known by name only.

## 0.4.67 - 2026-12-02

### Fixed

- **The Primary machine no longer lists "New here" things.** On the machine the Primary Rig is made from, files sync placed and things Patch Pilot started tracking after the Primary Rig was saved (Reaper extensions, scripts, presets) were listed as new, which they weren't. That line, its tray line and its notification are gone there. They still sit in the folded "New here" group in Compare, and Update Primary Rig at the top saves them. Other machines are unchanged.

## 0.4.66 - 2026-12-02

### Fixed

- **Compare on the Primary machine no longer says "not in the Primary Rig yet".** What you added there since the Primary Rig was saved now reads "New here: 11 plug-ins, 15 apps…", the tray says the same, and the explanation paragraph is gone (the buttons explain themselves when you hover them).

## 0.4.65 - 2026-12-02

### Improved

- **A simpler Compare screen.** The score's reasons are now one line ("Why 78, not 100") that opens to a tidy list, one reason per row with the points it costs. The row of tabs that repeated the group counts is gone. Groups start folded and sit under two headings, "Needs a look" and "Fine as they are", with In parity as a group like the rest. The vendor and format menus are behind a small Filter button.

## 0.4.64 - 2026-12-02

### Fixed

- **"Bring them over" on the Reaper startup action notice now brings the scripts.** If the scripts had been removed since this machine's last scan, Patch Pilot still believed they were here, brought nothing, and said "Nothing was brought over" in green. It now checks the disk, brings the missing scripts with the files they need, and rescans.
- **Bring over always says why when a file doesn't come.** A file you asked for that is already here, isn't on the Primary Rig either, or is hidden on this machine is named with the reason. "Nothing was brought over" is never shown as a success.
- The startup action notice only offers "Bring them over" for scripts the Primary Rig has, and says so when it doesn't have them.

## 0.4.63 - 2026-12-02

### Improved

- **Plainer words in Compare on your Primary machine.** "Gone since v3", "Changed since v3", "Updated since v3" and "Not in v3 yet" now read "Removed here", "Edited here", "Updated here" and "Not in Primary Rig yet". Hover a group to see which Primary Rig version it's measured against.

## 0.4.62 - 2026-12-01

### New

- **Ignore for "templates are missing plug-ins".** In Compare you can now ignore the whole notice, one app's plug-ins, a single plug-in or a single template, and Get Up To Speed's template lines have Ignore too. Ignored plug-ins and templates drop out of every count, and "things ignored" lists them so you can bring them back.

### Fixed

- Reaper templates that use multichannel plug-ins no longer show them as missing. Reaper's channel note, like "(12ch)" or "(16 out)", was being read as the plug-in's maker. This corrects itself on each machine's next scan.

## 0.4.61 - 2026-12-01

### New

- **This machine is much simpler.** It now shows one line that says whether everything's in sync, and under it only the things that really need you. Everything that was there before (the Primary Rig, Sync & backup, plug-in updates, all plug-ins, drives, preset folders, duplicate presets, vendor apps, Share Rig Report) is one click away under **Advanced**, which stays open or closed the way you left it.
- **Files changed on two machines sort themselves out.** Patch Pilot no longer asks you to pick a copy file by file. The newest copy wins on both machines, and the copy it replaces is saved first, so History can bring it back. Files it asked about before settle the same way. Both machines need this version for that, so update each one; until then those files simply wait and nothing asks. If you'd rather the Primary Rig's copy always wins, or want to be asked like before, choose that in Settings under What syncs.
- **Big files send themselves.** Files your other machines need that are too big for the link now go through your cloud folder on their own, up to 2 GB at a time, instead of waiting for you to press Send. You can turn that off in Settings under What syncs.

### Improved

- **One Patch Pilot folder in your cloud folder.** Backups and big files now go in a single "Patch Pilot" folder, with "Backup" and "Transfers" inside it, instead of "Patch Pilot Backup" and "Patch Pilot Transfers" side by side. Patch Pilot moves the folders you already have on its own, once every linked machine has this version and has backed up once. Until then everything keeps working where it is, and Sync & backup says which machine it's waiting for. The folders are renamed in place, so nothing is copied, deleted or uploaded again. If you sync through GitHub or your home network, an older "Patch Pilot Backup" folder left in your cloud folder moves into the same place.
- The tray popover only lists what this machine needs. Your other machines still show their score there, and a click opens them in the full window.
- Sync & backup is shorter: the long explanation is folded behind "How syncing works", and a short list shows which files settled on their own and whose copy was kept.
- On your Primary machine, Compare says what it shows: what changed there since the Primary Rig was saved, with Gone, Changed and Updated since v3 sections and an Update Primary Rig button that asks before saving the next version.

### Fixed

- Compare no longer gets stuck on "Comparing with the Primary Rig…" on a big rig. A sync or rescan landing no longer restarts the comparison, and the window no longer freezes when thousands of files aren't in the Primary Rig yet.

## 0.4.59 - 2026-11-09

### Fixed

- Your Primary Rig's own machine no longer offers to "Bring over from the Primary Rig". If you change a key map, menu, script or template there after the Primary Rig was saved, Get Up To Speed now says "Changed here since Primary Rig" with an **Update Primary Rig** button, instead of offering to put the older copy back.
- Adding a plug-in to the Primary Rig from another machine no longer makes that machine the Primary one. Rigs where this already happened are put right automatically.
- Compare's machine list shows "Primary" first, so it's no longer cut off.

### Improved

- When you sync over your home network and Patch Pilot can't find one of your linked machines, it now says which one and, when it can tell, why: a VPN is blocking local network traffic, Windows has the network set to Public, your Mac isn't letting it use the local network, this machine isn't on a network, or the other machine runs a different Patch Pilot version. Open Sync & backup to see each machine and a short list of what to check. It no longer says "In sync" while none of your other machines are on the network.
- Your linked machines now tell each other about their home network, so Patch Pilot can also say when the other machine is on a different network, has a VPN on that may block local traffic, isn't using Home network sync, hasn't checked in for a while (asleep or closed), or can hear this machine but not the other way round (usually a firewall). It names a reason only when both machines agree.
- Home network sync now works with a VPN on, as long as the VPN allows local network traffic: Patch Pilot also sends straight onto your Wi-Fi or wired network instead of only where the VPN routes it. The same goes for virtual network adapters from WSL or Docker.

## 0.4.58 - 2026-11-06

### New

- Get Up To Speed, Set up, This machine and Settings now say how your scripts, templates and presets get to your other machines. One line shows the next thing to do (link your machines, then turn on Keep Files in Sync) with a button for it, and turns green once both are done. "How it works" walks through the steps in order, ticks the ones already done, and says what's never copied: plug-ins, Reaper extensions like SWS and ReaPack, and sample libraries, which need their own installers.

## 0.4.57 - 2026-11-06

### New

- Setting up Patch Pilot on a new machine now asks a few quick questions first: is this your main machine, which DAWs you use (Reaper, Ableton Live), how your machines should share files (a cloud folder like Dropbox, your home network, or a private GitHub repo, each with what it's good at and its limits), and what should stay the same on every machine. Your answers set things up for you: your main machine becomes the Primary Rig, the sync folder or GitHub repo is picked right there, a second machine goes straight to linking, and DAWs you don't use are left out. Everything can still be changed in Settings.

## 0.4.56 - 2026-11-01

### Fixed

- On Windows the tray popover opens in the corner by the clock, just above the taskbar, like Windows' own panels. It used to open above the icon, which left it floating mid-screen when the icon was in the hidden-icons (^) area.

## 0.4.55 - 2026-10-31

### Changed

- Backups are now signed with your rig key, the secret only your linked machines share. A machine keeps files in sync only from a backup one of your linked machines signed, so anyone else who can get into your Dropbox, Drive or GitHub sync folder can't slip scripts or presets onto your machines. Update every machine: once one sends a signed backup, the others won't take unsigned ones from it.

### Fixed

- Removing an installer from the Installer Vault can only ever remove a file inside the vault, even if the vault's index file was edited.
- On a Mac, the file holding your rig key can now be read by your user account only.

## 0.4.54 - 2026-10-30

### Fixed

- On Windows the tray popover could open with its contents pushed up and to the left, cut off, with a white space beside and below them. The part of Windows' web view that draws the window had slipped out of place, and Patch Pilot now puts it back every time the popover or the main window opens.

## 0.4.53 - 2026-10-30

### Fixed

- The first launch after an update no longer starts everything at once. Patch Pilot used to rescan this machine and catch up on synced files from your other machines at the same moment, both going through tens of thousands of files at full speed. Now catching up waits for the rescan, and all of Patch Pilot's work in the background runs at low priority, so your computer, and your DAW, always come first.

## 0.4.52 - 2026-10-30

### Fixed

- Linked machines use far less of the sync service. Every time a machine uploaded a new scan it asked the service for its whole list of shared files, which with thousands of presets and scripts used up the daily free allowance. Now it asks only about files it hasn't seen there before, and waits longer between tries when the service can't be reached.

## 0.4.51 - 2026-10-29

### Fixed

- Patch Pilot opened to a blank window and a blank tray (since 0.4.48) when one of a machine's drives held none of your plug-ins, presets or DAW files. It opens normally again.
- If a screen can't be drawn, Patch Pilot now says so and shows what went wrong, with Copy details, Reload and Try again, instead of opening a blank window. The update offer stays at the top, so a fix can still be installed.

## 0.4.50 - 2026-10-29

### Changed

- The tray popover, the top bar, the dialogs and the first run look like This machine now. In the tray each machine has a small icon in its score's colour, and what a machine needs is listed with the same icons as Compare. The open tab at the top sits on a raised pill. Errors, update offers and "what just happened" messages show as one line with an icon under the top bar. Link your machines and Rig Report have icons beside their titles, and the first scan lists its steps with an icon each.
- Compare says "1 template from the Primary Rig isn't here yet" instead of "aren't".

## 0.4.49 - 2026-10-29

### Changed

- The Installer Vault, History and Settings look like This machine now. The Vault shows installers to add and installers you have in rounded panels grouped by vendor, each with a small icon. History is grouped by day, with an icon for each kind of entry. Settings puts each section under a small heading with its icon.

## 0.4.48 - 2026-10-29

### Changed

- Compare, Get Up To Speed and Set up look like This machine now. Their lines and lists sit in rounded panels with a small icon each, and every parity state has its own coloured icon: red for missing, amber for what needs an update or a look, green when it matches. The details of a selected plug-in show its versions side by side in two small boxes.
- Get Up To Speed and Set up fill a bar under their title as you tick steps off, and it turns green when every step is done. Every step's tick box looks the same, final checks included.
- On a small window Compare's side panes get narrower, so plug-in names have more room.

## 0.4.47 - 2026-10-29

### New

- Reaper's startup action now follows your Primary Rig. If SWS runs an action every time Reaper opens on your Primary Rig (Extensions > Startup actions > Set global startup action), This machine and Get Up To Speed say when another machine runs none or a different one, name the action, and set it in one click while Reaper is closed. You can undo it in History. The scripts the action runs come with it, and Keep Files in Sync carries later changes. Only the startup action is copied; the rest of SWS's settings stay as they are on each machine. You can turn it off in Choose what syncs.

## 0.4.46 - 2026-10-29

### Changed

- The status lines at the top of This machine look nicer. Primary Rig, Sync & backup and the other lines sit together in one panel, each with a small icon in its status colour: green when all is well and in sync, amber when something needs a look, blue when there's something to do. All plug-ins gets a matching panel.

## 0.4.45 - 2026-10-29

### Changed

- "Also on this machine" looks nicer. Drives, preset folders, duplicate presets and vendor apps sit together in one panel with a small icon each. The Drives row shows a little bar of how full the drive is, preset folders show their total size, and vendor apps say how many are licensing tools. Open Drives and your drives sit side by side.

## 0.4.44 - 2026-10-29

### New

- Reaper extensions just work. Patch Pilot now checks SWS, ReaPack, js_ReaScriptAPI and ReaImGui in Reaper's UserPlugins folder, and finds which of your scripts need them. When one won't load, This machine and Get Up To Speed say why and how to fix it: Unblock when macOS has blocked a download, Move into UserPlugins when it's in a subfolder, Remove older copy when there are two, or the exact file to get when it's the wrong build for this computer or isn't installed.
- When the Primary Rig has a Reaper extension another machine lacks, Get Up To Speed adds a step to install it, with a link to its downloads.

## 0.4.43 - 2026-10-29

### Changed

- Every drive shows now, not just the one holding your plug-ins. On Windows each drive letter appears with its name, like "Samples (D:)"; on a Mac each internal and external volume. Each drive still says what's on it.
- A nearly full drive that holds nothing Patch Pilot uses, like a backup drive, turns amber in the list but no longer shows "Running out of space".

## 0.4.42 - 2026-10-29

### New

- See how much drive space every machine has. Compare and the tray show each machine's free space, and turn it amber when a drive is nearly full. Compare's side panel lists each drive with what's on it (plug-ins, presets, DAW files, home folder, Installer Vault), and This machine has a new Drives section. Linked machines share their numbers.
- A "Running out of space" line appears on This machine and in Get Up To Speed when a drive is nearly full.

### Changed

- Bring over, big files and Run installer check for room first, and tell you which drive is too full instead of stopping halfway.

## 0.4.41 - 2026-10-29

### Changed

- Right-click a machine in Compare to remove it from Patch Pilot, or to rescan this machine. The browser-style right-click menu (Reload, Inspect) is gone; text fields keep cut, copy and paste.
- Vault: skipped installers now sit at the bottom of the tab, and the list just shows how many installers you have.

### Fixed

- Start over no longer leaves a second copy of this machine after you scan again. If you already see one, right-click it in Compare and remove it.

## 0.4.40 - 2026-10-29

### Fixed

- Linking machines no longer fails with "An existing connection was forcibly closed by the remote host" when typing the code on the other machine takes more than a minute or so. The code keeps working for its full 10 minutes.
- A brief network drop no longer leaves a linked machine "offline": Patch Pilot tries again, and one shared file that won't upload no longer stops sync. When it can't reach the sync service, it says why instead of showing a long web address.

## 0.4.39 - 2026-10-28

### New

More in Settings:

- Scanning: rescan when folders change (as before), also once a day, or only when you press Rescan; turn off the rescan right after an update; add plug-in folders outside the standard ones (a second drive, say).
- DAWs on this machine: untick Reaper or Ableton Live on a machine that doesn't use it, and its files stop counting against that machine's score and checklist.
- Layout: Compact draws everything a little tighter.
- Startup: show the window too when Patch Pilot opens at login.
- Notifications: turn "Files kept in sync" notifications and update offers on or off, and set quiet hours (say 10 PM to 8 AM) with no notifications.
- Data: keep undo history forever, a year, 90 or 30 days; show the data folder; start over on this machine (the old data is kept aside, nothing else is touched).

## 0.4.38 - 2026-10-28

### New

- Settings, in the top bar and in the tray menu: everything you can set for this machine in one place. How it syncs (cloud folder, GitHub or home network), Choose what syncs, text size, light or dark, Open at login, Drift alerts, linked machines, everything you've hidden with Ignore (to bring it back), and the version with Check for Updates.
- Text size: four steps from Smaller to Largest, for easier reading. Each machine keeps its own.
- Theme: match the system, or always light or always dark.

## 0.4.37 - 2026-10-28

### Improved

- See which templates need a missing plug-in: on Compare, open "N templates are missing plug-ins" and click a plug-in to list the templates, track templates, FX chains and racks that use it, with their kind and folder. Hover one for its full path, or click the folder icon to show it in Finder or Explorer. Get Up To Speed's template list works the same way.
- No more cut-off names and counts in that list: plug-ins that aren't in your Primary Rig now sit together under one label instead of a tag on every row.

## 0.4.36 - 2026-10-27

### New

- Sync over your home network, with no cloud: under Sync & backup, pick "Sync over your home network instead (no cloud)" (or "Home network…") on each machine. Linked machines on the same Wi-Fi or wired network copy templates, FX chains, scripts, presets and settings straight from each other, encrypted so only your machines can read them. Changes move while both machines are on that network. The first time, macOS asks to let Patch Pilot find devices on your local network and Windows may ask to allow it through the firewall: say yes.

## 0.4.35 - 2026-10-27

### Fixed

- Syncing with GitHub works with big repos: "The repo has more files than GitHub lists at once" no longer appears. Patch Pilot now reads a large repo's file list in pieces.

## 0.4.34 - 2026-10-27

### Changed

- After an update, Patch Pilot rescans this machine a few seconds after it starts, with "Scanning this machine…" showing, so This machine and Compare reflect what the new version reads (like the zip files left out of preset folders in 0.4.31) without pressing Rescan. Otherwise the startup check still waits a minute to stay out of the way.

## 0.4.32 - 2026-10-27

### Changed

- The first-run tour (How it works) matches today's app: the Primary Rig, what the parity score's points mean, Not installed and Update in Get Up To Speed, Ignore, keeping files and settings in sync through a cloud folder or GitHub, Choose what syncs, Reaper shortcuts between PC and Mac, and a new step on History, duplicate presets and the Vault. Each step is shorter.

## 0.4.31 - 2026-10-27

### Fixed

- Preset folders no longer list zip files. Kilohearts' downloaded factory content ("kphp-factory-presets.zip" and the like) was showing as dozens of preset folders. Only normal folders count now, and zip files inside a preset folder are left out too.

## 0.4.30 - 2026-10-27

### Fixed

- Ignore in a Set up or Get Up To Speed step works on the first click, even when Patch Pilot's window wasn't in front. Every line in a step shows its Ignore while you point at the step, instead of some lines showing it and others not.

## 0.4.29 - 2026-10-27

### Fixed

- More preset folders show up on This machine. Serum and Serum 2 presets are found on a Mac, where Xfer keeps them in the Library's Audio Presets folder. Soundtoys presets are found too, and so are the shared AU and VST3 preset folders for all users.
- Patch Pilot also finds "Presets" folders inside a plug-in maker's own folder, such as Valhalla VintageVerb, Universal Audio, Baby Audio, Slate Fresh Air or soothe2.

## 0.4.28 - 2026-10-27

### Fixed

- This machine no longer warns about hundreds of plug-ins with "no readable version info". Some vendors (MeldaProduction, Soundtoys, Arturia's AAX on Windows) don't put a version number in their files. That's normal, so those plug-ins are simply listed without one. If a file really can't be read, one quiet line says so and lists the file names.
- Fewer false "updates available". Arturia plug-ins no longer show an update because the Mac writes their versions differently. Each format is compared with the same format on your other machine, "5.12" and "5.12.6.6914" count as the same version, and Serum's "1,3,6,8" matches "1.368".

## 0.4.27 - 2026-10-27

### Changed

- In Set up and Get Up To Speed, each plug-in and app line says "Not installed" when it isn't here in any format, or "Update" when it's here but older, with both versions: "Kontakt 7: 7.9.0 here, Primary Rig has 7.10.1".

## 0.4.26 - 2026-10-27

### Changed

- Compare says what the numbers under the score mean: "Why 72, not 100", then each reason with the points it costs, such as "205 plug-ins are missing −41 points". Reasons worth less than a point share one line instead of showing −0.
- On the machine your Primary Rig came from, "New since v3" now reads "Not in v3 yet". Hover over it to see why: most are files Patch Pilot started tracking after that version was saved.
- A Modified file offers "Use this machine's copy in Primary Rig".

### Fixed

- A Reaper key map you haven't touched no longer shows as Modified just because Patch Pilot now fingerprints key maps differently.

## 0.4.25 - 2026-10-27

### Fixed

- A plug-in you have in any format counts as installed in Set up and Get Up To Speed. A Mac with the VST3 of a plug-in your Primary Rig has as a VST2 isn't asked to install it again. Below the checklist, "N plug-ins are here in another format" lists which formats differ, and the setup report does too.
- Kilohearts plug-ins on a Mac, named "kHs 3-Band EQ" and so on, are matched to the same plug-ins on a PC.
- Mark done, Undo and Ignore in a checklist take effect the moment you click.

## 0.4.24 - 2026-10-27

### Fixed

- On a Mac, Patch Pilot stops asking for your Documents folder every time it opens. Click Allow once and it remembers. Until the Mac app is signed by Apple, macOS may ask once more after an update. The prompt now says why: Patch Pilot watches preset folders in Documents to keep them in sync.

## 0.4.23 - 2026-10-27

### Fixed

- On a Mac, vendor apps kept in a folder inside Applications are found, like Arturia Software Center in `Applications/Arturia`. Set up and Get Up To Speed stop asking you to install them, and their buttons say "Open" instead of "Get".
- Wavesfactory plug-ins no longer ask for Waves Central. They don't come from Waves.
- PACE License Support counts as installed on a Mac when iLok License Manager is there, since one installer puts in both.
- When an older copy of a missing app turns up, its step says "Update" and shows the version you have.

### New

- Manual steps say where plug-ins come from. "Install from FabFilter" has a "Get from fabfilter.com" button. Plug-ins whose maker Patch Pilot can't tell get a Search link each.
- More plug-ins are matched to their maker: anything in a folder named after a known vendor (like MeldaProduction), plus Minimal Audio, Mixed In Key and a few others.

## 0.4.22 - 2026-10-27

### Fixed

- On a Mac with moved Reaper shortcuts, Bring over no longer keeps offering a key map that's already here ("Already here" and the button stayed).

## 0.4.21 - 2026-10-27

### Fixed

- Text is readable again. Since 0.4.7 the whole window was drawn about a fifth smaller than designed, so the small grey lines and buttons were tiny. Everything is back to its proper size.

## 0.4.20 - 2026-10-26

### New

- Reaper shortcuts from a PC now work on a Mac. Reaper already turns Ctrl into Cmd, Alt into Option and Win into Control, but macOS keeps a few Cmd shortcuts for itself (Cmd+H, Cmd+Space, Cmd+Tab, Cmd+Shift+3/4/5 and more). On a Mac those now move to the same key with Control, and back again on a PC. Turn it off under Sync & backup, Choose what syncs, Reaper. It also lists shortcuts on keys a Mac doesn't have, like Insert.

## 0.4.19 - 2026-10-26

### New

- Choose what syncs: under Sync & backup, untick any kind of file or setting (for example Reaper shortcuts, Live Places or plug-in presets) to keep this machine's own. Reaper, Ableton Live and plug-in presets each have their own section.

## 0.4.18 - 2026-10-26

### New

- Ableton Live's Places now keep in sync too. Add a folder from Dropbox (or another cloud folder, or your User Library) to Places on one machine and it appears on your others, pointing at the same folder there. Places on other drives stay on their own machine.
- If a Place's folder isn't on this machine yet, Sync & backup's details name it.

### Fixed

- Collections you remove in Live's browser (with Edit) are now removed on your other machines too, and shown again when you bring them back. Before, only their names synced.

## 0.4.17 - 2026-10-26

### Fixed

- "Sync with" always uses your other machine's latest backup. Before, it kept the backup that was newest when you opened the window, so it could fall several backups behind and bring over older files, such as older Collection names.
- While Keep Files in Sync is on, "Sync with" offers only each machine's latest backup.
- Files you bring over with "Sync with" now stay in sync afterwards: your other machine's next change replaces them, instead of being treated as a change you made here.

## 0.4.16 - 2026-10-26

### Fixed

- Renaming an Ableton Collection (or changing Reaper shortcuts, menus or mouse modifiers) now reaches your other machines within a minute. Before, Patch Pilot didn't notice the change until something else changed, or until it restarted.
- After files come over, the Sync & backup line says what came over and from where, for example "Synced 1 Ableton file (Collection names) from Studio PC", instead of only "nothing changed since the last backup", which was about this machine's own backup.
- While Ableton Live or Reaper is open, the Sync & backup line says the changes are waiting for you to close it.

## 0.4.15 - 2026-10-26

### New

- Keep Files in Sync now carries your settings too: Reaper shortcuts and custom actions, menus and toolbars, mouse modifiers and theme adjuster settings, and Ableton Live's Collection names and Options.txt. Settings change only while that app is closed; until then they wait and come over once you close it.
- Rename or move a template, script, preset or rack on one machine and it's renamed on your others too, instead of leaving a copy under the old name. If you edited that file on the other machine, your edit stays. Undo it in History.
- Also kept in sync now: Reaper toolbar icons and FX presets saved in Reaper's preset menu, and Live tunings and control surface scripts.

## 0.4.14 - 2026-10-26

### Fixed

- Syncing with GitHub: the first upload could fail with "GitHub didn't take the files" followed by codes. Uploads now go through, and if GitHub ever turns one down, the message says why in words.
- Files inside a `.git` folder (a script folder that is its own Git checkout) stay on the machine instead of stopping the upload.

## 0.4.13 - 2026-10-26

### Fixed

- Compare no longer offers **Get Up To Speed** for another machine. Installing happens on the machine that needs it, so looking at your Mac from your PC now says "Get Up To Speed runs on that machine" with a **See its checklist** link. The tray does the same.
- When a backup can't be opened, Patch Pilot now says why (still downloading, removed, damaged, or held by your cloud app), tries again on its own, and shows it under the backup list with **Try again** instead of a red bar across the window.

## 0.4.12 - 2026-10-26

### Improved

- Syncing with GitHub now handles big rigs. The first upload of thousands of files goes up in a few large batches instead of one file at a time, so GitHub no longer asks Patch Pilot to slow down. If an upload is interrupted, it picks up where it stopped on its own.
- A machine joining GitHub sync downloads the other machine's files in one go.
- The Sync & backup line shows progress ("Uploading 3,200 of 15,456 files to GitHub…"), tells you what to do next on your other machine, and has a **View on GitHub** link that opens your repo.
- Choosing a GitHub repo turns on Keep Files in Sync. While syncing, **Sync with** only lists your other machines, not this one.

## 0.4.11 - 2026-10-26

### Improved

- Files left out of a backup now have **Show in Finder** (Mac) or **Show in Explorer** (Windows), which opens their folder with the file selected. Duplicate presets have the same link on each copy when you point at it.

## 0.4.10 - 2026-10-26

### Improved

- The GitHub option is easier to find: **Use GitHub…** now sits beside Change folder on This machine's Sync & backup line, instead of only appearing after you click Change folder.

## 0.4.9 - 2026-10-26

### Improved

- Keep Files in Sync now catches a machine up to your Primary Rig. When two machines sync for the first time and a file differs, the Primary Rig's copy wins (you can undo it in History) instead of asking about every file.
- The Sync & backup line says what syncing is doing: how many files from each machine are already the same, brought over, still downloading, or waiting for you to choose. **Check now** looks in your cloud folder straight away.
- More reliable pickup from Dropbox and OneDrive on Mac, which don't always report files they download: Patch Pilot looks again a few minutes after another machine scans, and keeps checking while files are still arriving.
- "Restore" from a backup is now called **Sync with**, so it's clearer what it does.
- "Files skipped" in a backup now explains itself: click it to see each file, where it is, why it was left out (too big, with its size, or couldn't be read) and what to do.

## 0.4.8 - 2026-10-26

### New

- Advanced: sync with GitHub. Under This machine → Sync & backup, you can keep backups and synced files in a private GitHub repo instead of a cloud folder. Every change is kept in the repo's history.

### Improved

- This machine opens shorter: your whole plug-in list now sits in one All plug-ins folder (with its count, vendors and any updates in the header), like Preset folders and Vendor apps. Open it once and it stays open.

### Fixed

- The first launch after an update could show "index snapshot_items_item already exists" and leave Compare greyed out until Patch Pilot was restarted. Your data was never affected.

## 0.4.7 - 2026-10-26

### Improved

- Much faster on big rigs. Opening Patch Pilot, Compare and the tray no longer stall, and background rescans no longer keep your CPU busy. The cause was how "last scanned" was looked up, which got slower with every plug-in, preset and saved scan.
- No more blank window: while Patch Pilot loads you see the logo and what it's doing, in the main window and the tray.
- Compare shows the last result at once when you come back to a machine and refreshes it in the background.

## 0.4.6 - 2026-10-26

### New

- Keep your files in sync. Pick your cloud folder (Dropbox, OneDrive, Google Drive, iCloud Drive or any folder) in the tour or on This machine, and new or changed Reaper templates, FX chains, scripts and themes, Ableton User Library files and plug-in presets reach your other linked machines on their own the next time Patch Pilot runs there. A quiet notification says what came in, and History can undo it.
- It's careful: files deleted on one machine stay on the others, settings like key maps never sync on their own, ignored files stay out, and Ableton files wait until Live is closed. If a file changed on two machines, Patch Pilot keeps both as they are and asks which copy you want, with no "conflicted copy" files.
- "Keep Files in Sync" in the tray menu turns it off and on.

### Improved

- The top bar now says "Machines linked" instead of "Live sync on", so it isn't mixed up with syncing files.
- One cloud folder for everything: picking it for syncing also sets it for big files.

## 0.4.5 - 2026-10-26

### New

- Bring over all your templates at once: "Bring over all templates" in Compare (or "Copy all templates here" when you look at another machine) and "All templates" on the Bring over card bring every Reaper track and project template and every Ableton template. The Bring over card also has "All presets".
- Big files no longer need a Send click. When you bring over a file too big for the link and a cloud folder is picked on this machine, Patch Pilot asks for it through that folder: the machine that has it sends it by itself the next time Patch Pilot runs there, and this machine puts it in place when it arrives. Big files in the list show which service they'll come through, such as "Via Dropbox".

### Improved

- Cleaner, more consistent layout across every screen.

## 0.4.4 - 2026-10-26

### New

- Back up everything to your cloud folder. A Backup line on This machine copies your Reaper templates, FX chains, scripts, themes and key maps, your Ableton templates and settings, your plug-in presets and the Installer Vault list into a "Patch Pilot Backup" folder in Dropbox, OneDrive, Google Drive, iCloud Drive or any folder you pick. Click Back up now, or tick "Back up after every scan that finds a change".
- Each backup copies only what changed, and earlier versions are kept, so you can go back to any backup. Patch Pilot never deletes anything in that folder, and it's laid out by app so you can browse it yourself.
- Restore from a backup on any machine, Mac or PC: pick a backup and what to restore, and each file goes to the right place, with Undo in History. A new machine that finds another machine's backup offers to restore it, and Set up has a "Restore from a backup" choice.

### Fixed

- Script packages brought over from a saved scan now keep every file they need. This needs a rescan with this version.

## 0.4.3 - 2026-10-26

### New

- Ignore anything you don't want on a machine. Hover over a file, a folder, a script package, a whole app's files, a missing or outdated plug-in in Compare, a Get Up To Speed step, or a suggestion for the Primary Rig, and click Ignore. It stops being asked for and leaves every count: the parity score, Get Up To Speed, Bring over, the tray and alerts.
- "N ignored" under each list shows what you ignored. Un-ignore brings it back, and you can choose whether an ignore applies to this machine only or to every linked machine. Ignored suggestions can be suggested again.
- Files too big for the link (up to 64 MB) can travel through a cloud folder you already use, such as Dropbox, OneDrive, Google Drive or iCloud Drive, or any folder you pick. The machine that needs a file places it by itself once it has fully arrived, and the copy in the cloud folder is removed once no linked machine needs it.
- Find and clean up duplicate presets on This machine (undo in History).

## 0.4.2 - 2026-10-26

### Improved

- Scripts arrive whole. A script that loads other files (a library, images, settings), every file of a ReaPack package, a JSFX with its imports, and a theme with its image folder now come over together, so they work on arrival. If one of those files is too big to send over the link, Patch Pilot says so instead of bringing a script that would fail.
- Bring over whole folders from Compare: each Reaper folder has a "Bring over" button for this machine, and when you look at another linked machine, "Copy here" copies its files straight onto this one.
- One button for all of them: "Bring over all Reaper scripts" in Compare (or "Copy all Reaper scripts here" when you look at another machine), and "All scripts" on the Bring over card, bring every script and ReaPack package at once, each with the files it needs. Anything too large to send is left out and counted.
- Bring over now carries plug-in presets (FabFilter, Serum, Vital, u-he, Valhalla and more) between linked machines; files over 1.9 MB show as too large to send for now.
- In Bring over, every folder has a checkbox, and ticking a script ticks the files it needs.
- Compare shows when a script is missing files it needs on a machine.
- A script that loads files from another folder (a shared library, a theme's images) now counts once among the suggestions for the Primary Rig, together with those files. This needs a rescan with this version on the machine that has them.

### Fixed

- Bring over no longer keeps offering a key map this machine already has. The same shortcuts saved on a Mac and on a PC now count as the same, and the list refreshes after every Bring over.
- When everything is here, the Bring over card turns green and says it's up to date, and when something is skipped it says why.

## 0.4.1 - 2026-10-26

### Improved

- Suggestions for the Primary Rig say what they are ("3 plug-ins, 12 scripts and 2 templates") instead of one big number, and a script package counts once: the files in one Scripts folder are one script, and everything ReaPack installs is one. In Compare they're listed in folders by kind, and a whole package can be added or ignored in one click.

## 0.4.0 - 2026-10-26

### Improved

- Reaper files in Compare and Bring over fold by folder: Scripts, Themes, FX chains, templates and configuration each get a folder, and so does every subfolder inside them (ReaTeam Scripts, Items Editing...). Copies a sync app like Dropbox made of a file ("conflicted copy") are marked, and Bring over leaves them unticked.

### Changed

- The Golden Rig is now called the Primary Rig, everywhere in the app. Nothing about how it works has changed, and machines on older versions still sync with it.
- On the machine the Primary Rig was made from, things added or found since read "New since v1" instead of "Not in Primary", and one button, "Update Primary Rig", makes the next version from that machine's latest scan.
- Preset folder rows (Arturia presets, Kilohearts presets, ...) now show where the folder is and how big it is, and say what Patch Pilot does with it.
- "no profile" on Compare now reads "whole rig".

### Fixed

- Compare really stays on the machine you click now. With a big rig, the slower comparison of this machine could finish after the one you picked and replace it on screen, while the sidebar still showed your pick.

## 0.3.1 - 2026-10-25

### New

- "Check for Updates…" in the menu bar or tray icon's menu checks right away and tells you if you're up to date.

### Improved

- Long lists fold into folders. Plug-ins on This machine sit in one folder per vendor (or format), with a count and how many have updates; click to open, or Expand all. Typing in the filter opens the folders that match. Compare, Get Up To Speed, Bring over, Reaper setup, the Installer Vault, History and the Rig Report fold the same way, and Patch Pilot remembers which folders you left open.
- Get Up To Speed crosses steps off by itself. Install something on the list and, a few seconds after the installer finishes, its step is ticked and marked "Installed" instead of disappearing. Steps that are partly done tick off each plug-in as it arrives, and "Mark done" covers anything Patch Pilot can't see. Installing a vendor app or iLok now triggers a rescan too, not just plug-ins.
- "Scanned" times now show when Patch Pilot last checked the machine, even when nothing had changed.

### Fixed

- Live sync works again on machines with thousands of ReaPack scripts. Their list was too big for the sync service, so the machine showed "Sync offline". Uploads are now compressed. Update every linked machine: older versions can't read the compressed lists.
- Compare stays on the machine you picked. A sync or rescan landing in the background could jump it back to this machine.
- Patch Pilot now notices new versions while it keeps running in the menu bar or tray: it checks again when you open its window, at most once an hour.
- Arturia Audio Units show their real version (1.1.5) instead of a long number (65797).
- ReaPack scripts show as one "ReaPack: 8,071 packages" row in Compare and its suggestions instead of thousands of rows, and alerts mention them once.
- The button for adding something to the Golden Rig names the machine it comes from, e.g. "Add Windows PC's copy to Golden Rig". The "your other machines show up here" note in Compare is gone once a machine is linked.

## 0.3.0 - 2026-10-24

### New

- Bring over: copy your Golden Rig's own files to the machine you're on with one click. For Reaper that means templates, FX chains, scripts, themes, key maps and menus. For Ableton it means templates, presets, racks, Collections and Options.txt. Files travel encrypted between your linked machines. Plug-ins, sample libraries and anything licensed are never copied.
- Reaper setup: Get Up To Speed restores missing ReaPack repositories and packages, and points Reaper's folder settings at this machine's folders.
- Ableton: Collection names stay the same on every machine, and Patch Pilot warns when a set or rack uses a plug-in this machine doesn't have.
- History and undo: Patch Pilot saves a restore point before it changes any file. Undo a change, or go back to an earlier scan, from History. It never writes to Reaper or Ableton files while that app is open.
- Set up a new machine: a guided checklist that ticks itself off as you install things, then ends with a setup report you can save.
- Installer Vault: keep your installers in one folder you choose. Patch Pilot spots new ones in Downloads, runs the right installer for whatever is missing, and opens vendor apps and iLok for you. It never runs an installer without you.
- Propose to Golden: when a machine has a plug-in, or a newer version of one, that the Golden Rig lacks, Compare offers to add it. Add updates the Golden Rig for every linked machine; Ignore stops suggesting that version.
- Drift alerts: a quiet notification when a machine falls behind the Golden Rig or picks up something new. Turn them off with "Drift Alerts" in the tray menu.
- Update alerts: find out when a newer version of a plug-in is on another machine, in the Golden Rig, or available from its maker.
- Preset folders: third-party preset folders are found and compared between machines.
- Share a Rig Report: a web page or text listing of your plug-ins and score for forums or collaborators. It never includes file paths or licence details.

### Improved

- "Templates not ready" in Compare is now one tidy line. Expand it to see which plug-ins are missing, grouped by app, and which templates use each one. Reaper's built-in plug-ins no longer show as missing.
- The Up To Speed button is now called Get Up To Speed.
- The tour covers the new features.

## 0.2.0 - 2026-10-24

### New

- Link your machines live over the internet. Click "Link a machine" in the top bar, show a code on one machine and type it on the other. Linked machines appear in Compare by themselves and stay current as each one changes. Everything is encrypted on your machine before it leaves, so the sync server can't read your rig.
- Patch Pilot now opens when you log in and keeps watching quietly from the menu bar or tray. When you install, update or remove a plug-in, it rescans by itself a few seconds later, so every score stays current. Turn this off with "Open at Login" in the tray icon's menu.
- A short tour on first launch explains the Golden Rig, comparisons and the parity score, Up To Speed, and the tray or menu bar icon. Skip it any time, and reopen it from "How it works".

### Improved

- Easier to get from the tray to the full window: a labelled Expand button, clickable rows, and double-click anywhere in the popover. On Windows, double-click the tray icon.
- Clearer wording throughout: the main screen now says it lists the plug-ins installed on this machine, and each screen says in a line what it shows. Patch Pilot only reads metadata and never changes anything.

## 0.1.0 - 2026-10-23

### New

- First scan of this machine: "Here's your rig", with plug-ins by vendor and format.
- Make this machine your Golden Rig.
- Compare machines against the Golden Rig, with a parity score, the reasons behind it and an Up To Speed checklist.
- Drop a `patchpilot export` file on the window to add another machine.
- A compact look with light and dark themes that follow your system, and the new Patch Pilot icon.
- Patch Pilot lives in the menu bar (Mac) or system tray (Windows): click the icon for every machine's score and what the worst one needs.
- Automatic updates: Patch Pilot checks for a new version at launch and shows what changed before you install it.
