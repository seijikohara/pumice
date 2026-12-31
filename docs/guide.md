# Use Pumice

This guide is for people who installed Pumice.
For the installation, read the [README](../README.md#install).

- [Check the health of your Mac](#check-the-health-of-your-mac)
- [Solve a symptom](#solve-a-symptom)
- [Free disk space](#free-disk-space)
- [Change a hidden setting](#change-a-hidden-setting)
- [Control the startup items](#control-the-startup-items)
- [Undo an operation](#undo-an-operation)
- [Find a command](#find-a-command)
- [Change the settings of Pumice](#change-the-settings-of-pumice)
- [Give Full Disk Access](#give-full-disk-access)
- [What Pumice stores](#what-pumice-stores)
- [Solve a problem](#solve-a-problem)
- [Keyboard shortcuts](#keyboard-shortcuts)

The window has six pages: **Health**, **Symptoms**, **Disk space**, **Hidden settings**, **Startup items**, and **History**.
A number in the sidebar shows the checks that need attention, the settings that you changed with Pumice, or the broken startup items.

When you open Pumice, it only reads. It measures the disk space only after you click **Measure**.

If you close the window or quit Pumice during an operation, Pumice waits until the operation ends.
Pumice also interrupts a logout, a restart, or a shutdown of the Mac in this time. Start it again after Pumice closes.

To quit immediately, close the window or quit a second time. A running command can then continue without Pumice.
At the next start, the history shows [the interrupted operation](#undo-an-operation), and explains how to check its effect.

## Check the health of your Mac

The page **Health** checks your Mac when Pumice opens.
To check it again, click **Refresh**, or press <kbd>⌘R</kbd>. The checks only read.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/health-dark.png">
  <img src="images/health-light.png" alt="The page Health with two checks that need attention, and seven good checks">
</picture>

The most urgent check is at the top. It shows the reason and the next step.
Most of these checks have a button that opens the correct page, app, or system setting.
Click a good check to see its explanation.
If a check has no result, the title of the page says so. The check then stays above the good checks.

| Level | Meaning |
| --- | --- |
| **Problem** | Act now. |
| **Attention** | Plan the next step. |
| **Not available** | macOS did not give the value to Pumice. |
| **Good** | You do not have to do anything. |

These conditions lead to the levels:

| Check | **Attention** | **Problem** |
| --- | --- | --- |
| **Disk space** | Less than 25 GB are available | Less than 10 GB are available |
| **Disk condition** | Never | The disk reports that it will fail |
| **Battery** | The capacity is below 80%, or the battery has 1,000 cycles or more | macOS reports a condition other than "Good" |
| **Last backup** | The backup is more than 7 days old, or Time Machine has no disk | The backup is more than 30 days old, or no backup is complete |
| **Disk encryption** | FileVault is off | Never |
| **Software update** | An update is available, or the last search is more than 14 days old | Never |
| **Memory pressure** | High | Critical |
| **Swap files** | The files are larger than half of the memory | Never |
| **Time since the last start** | More than 30 days | Never |

- A Mac without a battery does not show the check **Battery**.
- The available disk space includes the space that macOS can free by itself.
- The check **Last backup** needs [Full Disk Access](#give-full-disk-access). It knows only Time Machine. Ignore it if you use another backup app.

## Solve a symptom

The page **Symptoms** connects a problem with the steps that can solve it.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/symptoms-dark.png">
  <img src="images/symptoms-light.png" alt="The page Symptoms with the steps for the symptom “Spotlight does not find a file”">
</picture>

1. Select the symptom, or enter a word in the field **What is wrong?**. The search also reads the explanations.
2. Read the text at the top. It names the usual cause, and what to check first.
3. Open the first step, and read its explanation:

   | Line | Content |
   | --- | --- |
   | **Changes** | What the task changes on your Mac |
   | **You lose** | The data or the state that disappears |
   | **To return** | How you return to the state before |
   | **Time** | The usual duration |
   | **Sources** | The manual pages and articles that describe the effect |

4. Click **Run**. The task starts immediately, and its output appears below the button. If the task needs an administrator, macOS asks for a password.
   If the button shows **Run…**, the task deletes data. Read the confirmation, and click **Run the task**.
5. Follow the message at the end. Some tasks need a new login or a restart of the Mac.
6. Answer the question **Did this solve the problem?**, or click **Try the next step**.

To stop a task, click **Stop**. A part of the change can remain.
A task of an administrator has no such button, because macOS does not let Pumice stop it.

You cannot undo a task. The line **To return** tells you what to do instead.

Each task shows its commands, so you can also copy them to the Terminal.
A command that needs an administrator starts with `sudo` there.

### Symptoms and their steps

The first step has the smallest effect on your Mac.

| Symptom | Steps |
| --- | --- |
| Open With shows an app twice, or shows an app that I removed | Reset the list of apps and file types |
| Spotlight does not find a file | 1. Show the Spotlight status<br>2. Rebuild the Spotlight index |
| A file has an old preview, or no preview | 1. Reset Quick Look<br>2. Restart the Finder |
| An app or a file has the wrong icon | 1. Restart the Finder<br>2. Restart the Dock<br>3. Reset the list of apps and file types |
| Text has wrong characters, or a font is missing | Reset the font databases |
| A website does not open on this Mac, but it opens on another device | Clear the DNS cache |
| There is no sound, or a microphone is missing | Restart the audio system |
| The printer does not print, and the jobs wait | 1. Show the print jobs<br>2. Cancel all print jobs |
| The Finder does not respond, or the desktop is empty | Restart the Finder |
| The Dock, Mission Control, or the app switcher hangs | Restart the Dock |
| The clock or a status icon is missing in the menu bar | Restart the menu bar |
| The disk is full, although I deleted files | 1. Find what uses the disk space<br>2. Show the local snapshots<br>3. Delete the local snapshots |
| An app does not open, or macOS says that it is damaged | 1. Check the app<br>2. Search for damaged preferences files |
| An app forgets its settings, or quits when it opens | Search for damaged preferences files |
| The Mac is slow, or slow after the login | 1. Look at the health of the Mac<br>2. Look at the startup items<br>3. Find what uses the disk space |

### All tasks

The list **All tasks** below the symptoms contains the same tasks in the order of their effect:

| Task | Effect | Administrator | Afterwards |
| --- | --- | --- | --- |
| Show the Spotlight status | Only reads | No | |
| Show the print jobs | Only reads | No | |
| Show the local snapshots | Only reads | No | |
| Restart the Finder | Stops a copy or a move that the Finder performs | No | |
| Restart the Dock | The Dock disappears for a moment | No | |
| Restart the menu bar | The status icons disappear for a moment | No | |
| Restart the audio system | All sound stops for a moment. A call or a recording can end. | Yes | |
| Reset the list of apps and file types | macOS searches for the apps again | No | Restart the Mac |
| Reset Quick Look | macOS creates the thumbnails again | No | |
| Clear the DNS cache | macOS asks for the addresses of the websites again | Yes | |
| Rebuild the Spotlight index | Searches have gaps for hours or days, until the new index is complete | Yes | |
| Reset the font databases | Deletes your font libraries and the list of the disabled fonts | No | Log out |
| Cancel all print jobs | Deletes the waiting documents of all users | Yes | |
| Delete the local snapshots | Deletes the earlier versions of files on this Mac. The versions on your backup disk stay. | Yes | |

Pumice asks for a confirmation before the last three tasks, because they delete data.

### Check an app

The step **Check the app** compares every file of an app with the signature of its developer.
It also finds missing parts, and an app that needs a newer macOS.
Click **Select an app…**, and select the app. The check only reads. It takes up to a minute for a large app.

### Find damaged preferences files

The step **Search for damaged preferences files** lists the settings files that no app can read.
To remove such a file, quit its app, and click **Move to the Trash…**.
The app then starts with its standard settings and creates a new file.

### Why there is no scheduled cleaning

The last entry of the list explains the maintenance that macOS performs by itself.
Pumice does not clean on a schedule, because macOS and your tools must create the removed data again.
[Maintenance catalogs](maintenance.md) lists the procedures that Pumice leaves out.

## Free disk space

The page **Disk space** measures the folders that macOS and your tools can fill again, and some folders with your own files.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/disk-space-dark.png">
  <img src="images/disk-space-light.png" alt="The page Disk space with four selected items and the button that moves them to the Trash">
</picture>

1. Select the folders below **Include protected folders** that you want to measure:
   - For **Downloaded installers** and **Docker disk image**, macOS asks for your permission during the measurement.
   - For **Backups of iPhone and iPad** and **Trash**, macOS does not ask. Click **Open the Full Disk Access settings**, and [give the access](#give-full-disk-access) first.
2. Click **Measure**. The measurement only reads. To stop it, click **Stop**.
3. Click a folder in the list, or a layer in the picture. Pumice explains the content and what happens after a removal.
4. Select the folders or single items to remove.
5. Click **Move … to the Trash…**, or press <kbd>⇧⌘⌫</kbd>. Pumice lists the items and the consequences.
6. Click **Move to the Trash**.
7. Empty the Trash in the Finder. Only then the free space grows.

Until you empty the Trash, you can [undo the move](#undo-an-operation).

If the items share their data with other files, the free space grows less than their size.
Pumice then shows **Only … become free** next to the selection.

### Read the list

| Column | Content |
| --- | --- |
| **After a removal** | What happens to the data after you remove it. The next table explains the values. |
| **Items** | The number of items in a folder, or the number of files in an item |
| **Last used** | The time of the last change or the last access |
| **Size** | The space on the disk. Files that share their data count once. |

A narrow window hides the columns **After a removal** and **Last used**.

| After a removal | Meaning |
| --- | --- |
| **Comes back** | macOS or a tool creates or downloads the data again. |
| **Partly returns** | Some of the data can be lost. The explanation of the folder tells you which part. |
| **Never returns** | Nothing creates the data again. |
| **Not readable** | macOS denied the access. |

These folders return only partly:

- **Xcode device support files**, because Xcode copies the symbols only from a device with the same version of iOS
- **Maven local repository**, because it can contain libraries that you built yourself

These folders never return:

- **Xcode archives**, which you need to read the crash reports of released apps
- **Simulator devices**, with their apps and data
- **Logs of your apps** and **Crash reports**
- **Backups of iPhone and iPad**
- **Downloaded installers** in the folder Downloads
- **Large files** from your own search

The confirmation names the data that you lose, before anything moves.

The folder **Playwright browsers** lists only the browsers. Other tools of Playwright keep profiles in the same place, and a profile can contain your logins.
For **Homebrew downloads**, Pumice moves only the downloaded archives. The installed packages stay.

A file can be in two folders of the list, such as **Downloaded installers** and **Large files**. Pumice counts and moves it once.

### Clean with the command of a tool

Some tools must remove their data themselves. Open the folder, and click **Clean with this command…**:

| Folder | Command |
| --- | --- |
| **Simulator devices** | `xcrun simctl delete unavailable` |
| **pnpm store** | `pnpm store prune` |
| **Go build cache** | `go clean -cache` |
| **Go modules** | `go clean -modcache` |
| **uv cache** | `uv cache clean` |

The command deletes the data immediately. The Trash does not receive it, and you cannot undo it.
Pumice uses the tool from the search path of your login shell.

For **Docker disk image** and **Trash**, Pumice shows only the size.
Use the clean-up functions of Docker Desktop, or empty the Trash in the Finder.

### Search for more

| Search | Steps |
| --- | --- |
| **Build folders of Cargo** | Click **Select a folder…**, and select the folder with your Rust projects. Pumice remembers it for the next search. |
| **Large files** | Select the smallest size, from 100 MB to 5 GB. Click **Search the home folder**, or select another folder. |

- The folders must be in your home folder.
- A new measurement of all folders removes the results of the searches and your selection.

The search for large files finds only your own files:

- It leaves out your Library folder, hidden folders, caches, and the libraries of Photos and Music.
- It leaves out the folders that only a tool can clean, such as **Go modules**.
- It shows a document with many files as one item, such as a Pages document, an app, or a virtual machine.

To see the large files of apps and tools, select **Include the Library folder and hidden folders** before the search.
The option is off by default, and Pumice does not store it. The files are in the row **Large files of apps and tools**:

- Each file shows its folder, and the app or the tool that it belongs to. If Pumice does not find the app, the row shows the name of a folder.
- The files cannot move to the Trash, because a missing file can damage its app. Remove the data in the app itself.
- The files of a hidden folder that you select, such as `.git`, are also in the row.
- To see a file, click the button with the folder behind its name. The Finder opens.
- Some caches have their own row in the list. Pumice counts a file in two rows once.

A search ends after 5 minutes, also if macOS still waits for your answer to a question about the access. It lists at most the 10,000 largest files of your own, and as many of apps and tools.
A message above the buttons explains why files can be missing in the list:

- **Limit:** The search ended before it read all folders. Select a folder to search a smaller part. The list does not contain a document with many files if its size is not complete.
- **Closed folders:** Pumice could not read some folders. [Give Full Disk Access](#give-full-disk-access) to Pumice, and search again.

If you select a folder that the search leaves out, the search does not start. A message explains the reason and another way.

If iCloud synchronizes a selected file, the confirmation contains the line **iCloud**. The file then also disappears from your other devices.

To measure the same folders again, click **Measure again**, or press <kbd>⌘R</kbd>.
The new measurement includes the protected folders that you measured before.

## Change a hidden setting

The page **Hidden settings** contains settings that macOS stores but does not show, or shows with fewer values.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/settings-dark.png">
  <img src="images/settings-light.png" alt="The page Hidden settings with changed settings of the Finder and the Dock">
</picture>

1. Click the name of a setting to see its standard, its commands, and its sources.
2. Change the value. Pumice writes it immediately.
3. If a line appears below the setting, follow it. It tells you to restart a part of macOS, to open your apps again, or to log out.

A dot marks each setting that you changed with Pumice.

| Goal | Action |
| --- | --- |
| Return one setting to its earlier value | Click **Reset** next to it |
| Return all settings to their earlier values | Click **Reset all to the earlier values…** |
| Return to the standard of macOS | Select the value that the line **Standard** names |

The earlier value is the one that Pumice found before its first change.
It can differ from the standard of macOS.

| Line below a setting | Meaning |
| --- | --- |
| **Not the standard of macOS. You or another app selected this value.** | The value existed before Pumice changed anything. |
| **Your organization controls this setting** | A profile sets the value, so Pumice locks the control. |

### All hidden settings

The column **Visible** tells you when macOS uses the new value.

| Setting | Standard | Visible |
| --- | --- | --- |
| **Finder** | | |
| Show hidden files | Off | After a restart of the Finder |
| Show icons on the desktop | On | After a restart of the Finder |
| Add a Quit command to the Finder | Off | After a restart of the Finder |
| Turn off the animations of the Finder | Off | After a restart of the Finder |
| Do not use .DS_Store files on network disks | Off | After you log out |
| **Dock** | | |
| Delay of the hidden Dock | 0.2 seconds | After a restart of the Dock |
| Animation of the hidden Dock | 0.5 seconds | After a restart of the Dock |
| Dim the icons of hidden apps | Off | After a restart of the Dock |
| Scroll on a Dock icon to show its windows | Off | After a restart of the Dock |
| Hold a file over a Dock icon to open the app | Off | After a restart of the Dock |
| Lock the size of the Dock | Off | After a restart of the Dock |
| Show the app switcher on all displays | Off | After a restart of the Dock |
| **Screenshots** | | |
| Capture windows without their shadow | Off | At once |
| File format of screenshots | PNG | At once |
| Add the date to the names of screenshots | On | At once |
| **Keyboard** | | |
| Show accents while you hold a key | On | In apps that you open afterwards |
| Speed of repeated characters | The speed that macOS selects | After you log out |
| Delay until a key repeats | The delay that macOS selects | After you log out |
| **Menu bar** | | |
| Show icons in the menus | On | In apps that you open afterwards |
| Distance between the icons in the menu bar | 16 points | After you log out |
| Space around the icons in the menu bar | The width that macOS selects | After you log out |
| **Windows** | | |
| Move a window from every point | Off | After you log out |
| Delay of the document icon in a title bar | 0.5 seconds | In apps that you open afterwards |
| Offer iCloud first for new documents | On | In apps that you open afterwards |
| Dialog after a crash | Standard | At once |

Nobody confirmed the visible effect of each setting. If a setting has no effect on your Mac, click **Reset**.

## Control the startup items

The page **Startup items** lists the programs that macOS starts by itself. It leaves out the parts of macOS.

| Group | Content |
| --- | --- |
| **Broken** | Items that cannot work, for example because their program does not exist |
| **Login items** | Apps that open at login |
| **Your agents** | Programs in `~/Library/LaunchAgents`, which run for your account |
| **Agents of all users** | Programs in `/Library/LaunchAgents` |
| **Daemons** | Programs in `/Library/LaunchDaemons`, which run with the rights of the system |

Click an item to see its program, its arguments, its file, and the reason for a problem.

| Column | Content |
| --- | --- |
| **Signed by** | The developer of the program. **No identity** means a local build. **Not signed** is normal for a script. |
| **Starts** | The events that start the program, such as a login or a fixed time |
| **State** | What the item does now. The next table explains the values. |

| State | Meaning |
| --- | --- |
| **Running** | The program runs now. |
| **Waiting** | The program starts after the next event. |
| **On** | The app opens at the next login. |
| **Off** | macOS does not start the item. |
| **Not loaded** | macOS does not use the agent in this session, but it loads the agent at the next login. |
| **Not available** | macOS did not give the state to Pumice. |

To stop or start one of your agents:

1. Click its switch, or select it and press <kbd>Space</kbd>. Pumice shows the commands and the consequences.
2. Click **Stop** or **Start**.

The switch shows whether macOS starts the agent at the next login. The column **State** can differ from it until then.
macOS keeps the new state for all later logins. The file of the agent stays.
If the change fails, Pumice returns the agent to its earlier state.

Only your own agents have a switch. An agent has no switch in these cases, because the change could stop another program:

- Its label starts with `com.apple.`.
- Another file has the same label.

Pumice cannot start a broken agent again after you stop it.
For the other items, click **Open the Login Items settings**, or use the app that installed the item.
To remove a broken item, move its file to the Trash in the Finder.

If macOS hides the login items from Pumice, a message appears above the list.
The Login Items settings of macOS always show them.

## Undo an operation

The page **History** lists the operations of Pumice, with the newest at the top.
Click an entry to see its commands, its output, and the way back.
Pumice writes each operation to the history before it starts, and adds the result at the end.

| Result | Meaning |
| --- | --- |
| **Running** | The operation is not complete. |
| **Done** | The operation is complete. |
| **Failed** | The operation failed, or you stopped it. The details contain the reason. |
| **Unknown** | Pumice did not record the result, or did not find each item after a move to the Trash. For all operations except a move, the line **To check** explains how to find out. |
| **Undone** | You already undid the operation. |

If Pumice ends during a move to the Trash, it looks for the items at the next start. The history then contains the items that moved.

If Pumice cannot write the history, for example on a full disk:

- A task or a command of a tool still runs, because it has no way back. A message says that the history is not complete.
- A move to the Trash and a change of a setting or an agent do not start. You could not undo them.

To undo an operation, click **Undo**, and confirm it:

| Operation | Effect of **Undo** |
| --- | --- |
| A move to the Trash | All items of the move return to their original folders. You must not empty the Trash before. |
| A change of a hidden setting | The setting returns to the value before this change. |
| The start or the stop of an agent | The agent returns to its earlier state. |
| A task, or a command of a tool | Not possible. The details explain what to do instead. |

To return a single item of a move, open the entry, and click **Put back** next to the item.

The history keeps the last 500 operations, and all older ones that you can still undo.
An item that did not move to the Trash is not in the history. A message contains the reason.

## Find a command

Press <kbd>⌘K</kbd>, or click **Commands**.
The list contains all pages, commands, symptoms, tasks, and hidden settings.
Enter a part of the name, select a row with <kbd>↑</kbd> and <kbd>↓</kbd>, and press <kbd>Return</kbd>.
A task does not start from the list. Pumice shows its explanation first.

## Change the settings of Pumice

Press <kbd>⌘,</kbd> to open the settings:

| Setting | Default | Effect |
| --- | --- | --- |
| **Text size** | 100% | Changes the size of the text, from 75% to 137% |
| **Sound after a move to the Trash** | On | Plays the sound of the Finder |
| **History** | None | **Clear history…** deletes the list of all operations. You cannot undo it, and the buttons **Undo** disappear. |

After you clear the history, your changes stay on the Mac.
Pumice still knows the earlier values of the hidden settings, so **Reset** still works.

To see the version, select **Pumice** > **About Pumice** in the menu bar.

## Give Full Disk Access

macOS protects some folders. Pumice works without the access to them, with these effects:

| Part of Pumice | Without Full Disk Access |
| --- | --- |
| **Downloaded installers**, **Docker disk image**, and the search for large files | macOS can ask for your permission for each folder |
| **Include the Library folder and hidden folders** | The search leaves out the protected folders, such as the data of Mail |
| **Trash** and **Backups of iPhone and iPad** | The list can show **Not readable** |
| The check **Last backup** | It shows **Not available** |
| **Login items** | The list can be absent |
| **Undo** and **Put back** for a move to the Trash | macOS can refuse the access to the Trash. Give the access, or put the item back in the Finder. |

Nobody tested all these effects. All other parts of Pumice work without this permission.

To give the permission:

1. Open **System Settings**, and select **Privacy & Security** > **Full Disk Access**. If Pumice shows the button **Open the Full Disk Access settings**, click it instead.
2. Turn on **Pumice**. If it is absent, click the button with the plus sign, and select the app.
3. Quit Pumice, and open it again.

After an update, macOS can ignore the permission, although the switch is on.
The reason is the missing certificate from Apple. Turn the switch off and on again.

## What Pumice stores

| Content | Location |
| --- | --- |
| The history, and the earlier values of the hidden settings | `~/Library/Application Support/Pumice/history.json` |
| A damaged history that Pumice replaced with a new one | `history-damaged-….json` in the same folder |
| The settings, the folders of the Cargo search, and the position of the window | `~/Library/Preferences/io.github.seijikohara.pumice.plist` |

An entry of the history contains the time, the commands, and up to 16 KB of output. It also contains the paths of moved files and the values of a setting.
The output can contain names of files and disks.

Pumice does not store the measurements. They disappear when you quit the app.
It sends nothing to anyone. The [README](../README.md#privacy) describes the connections of links and tools.

## Solve a problem

| Problem or message | Solution |
| --- | --- |
| **macOS did not get the password of an administrator, so nothing changed.** | Click **Run again**, and enter the password. |
| **The command … is not installed.** | Install the tool, or add its folder to the PATH of your shell. Then start Pumice again. |
| **… failed.** | Read the text of the command behind the message. The history contains the complete output. |
| **You stopped the task. A part of the change can remain.** | Run the task again to complete it. |
| **The output of … has an unknown format.** | Update Pumice. If the message stays, [report it](https://github.com/seijikohara/pumice/issues). |
| **macOS does not let Pumice read this folder.** | [Give Full Disk Access](#give-full-disk-access) to Pumice, and measure again. |
| **The folder is a link to another place.** | Pumice does not follow the link. Look at the other place in the Finder. |
| **… changed after the scan, so Pumice did not touch it.** | Measure the folder again, and select the item again. |
| **… is not a direct part of its folder, so Pumice did not touch it.** | Measure the folder again. If the message stays, a part of the path is a link. Remove the item in the Finder. |
| **… did not move to the Trash.** | Read the reason behind the message. Quit the app that uses the item, and try again. |
| **Pumice does not search … for large files.** | The folder contains the data of an app or a tool. Follow the advice in the message, or select another folder. To see its files, select **Include the Library folder and hidden folders**. |
| **macOS waits for your answer to its question about the access to a folder.** | Answer the question of macOS, and start the function again. |
| **Pumice could not read …, so files can be missing in the list.** | [Give Full Disk Access](#give-full-disk-access) to Pumice, and search again. |
| **The search ended at its limit, so files are missing in the list.** | Click **Select a folder…**, and search a smaller part of your home folder. |
| **Pumice does not move this item to the Trash.** | The item belongs to an app or a tool. Follow the advice in the message. |
| **… stays, because Pumice could not write its history.** | Make sure that the disk has free space, and that you can write to `~/Library/Application Support/Pumice`. Then try again. |
| **… exists again.** | Another item uses the original path. Move it to another place, and click **Undo** again. |
| **… is not in the Trash anymore, so Pumice cannot put it back.** | You emptied the Trash, or the item moved. Look for it in the Finder or in a backup. |
| **macOS did not let Pumice open the Trash.** | [Give Full Disk Access](#give-full-disk-access) to Pumice, or put the item back in the Finder. |
| **… of … items returned.** | Read the reason behind the message. Solve it, and click **Undo** again for the other items. |
| **… is not accessible.** | Read the reason behind the message. If macOS denies the access, [give Full Disk Access](#give-full-disk-access) to Pumice. |
| The free space did not grow | Empty the Trash. If the disk stays full, follow the symptom **The disk is full, although I deleted files**. |
| **The value of … did not change.** | A profile of your organization can control the setting. Ask your administrator. |
| A hidden setting has no effect | Follow the line **Visible** in its details, such as a new login. |
| **Pumice cannot start this item, because it is broken.** | Install its app again, or move its file to the Trash in the Finder. |
| **… has no usable label, so macOS cannot start it.** | Install the app of the item again, or remove its file. |
| **Pumice changes only the agents in your own LaunchAgents folder.** | Use the app that installed the item. |
| **The name … belongs to macOS, so Pumice does not change it.** | The label of the agent starts with `com.apple.`. Use the app that installed the agent. |
| **macOS uses the name … for another file, ….** | Two files have the same label. Remove the file that you do not need, and log in again. |
| **… is in the same state as before.** | Read the reason behind the message, and try again. |
| **The change of … is not complete.** | Look at the state of the agent on the page **Startup items**, and use its switch again. |
| **macOS did not let Pumice read the login items.** | Click **Open the Login Items settings**, or [give Full Disk Access](#give-full-disk-access) to Pumice. |
| **… is not an app** | Select a file with the extension `.app`. |
| **The change is complete, but Pumice could not write its result to the history.** | The change stays on your Mac. Make sure that the disk has free space, and that you can write to `~/Library/Application Support/Pumice`. |
| **Pumice found a damaged history, and started a new one.** | Click **Show the file in the Finder**. The file contains the old operations and the earlier values of the settings. |
| **Pumice cannot read … of the history.** | Update Pumice, because a later version can have written these parts. The other operations and values still work. |

## Keyboard shortcuts

| Action | Shortcut |
| --- | --- |
| Show **Health**, **Symptoms**, or **Disk space** | <kbd>⌘1</kbd>, <kbd>⌘2</kbd>, <kbd>⌘3</kbd> |
| Show **Hidden settings**, **Startup items**, or **History** | <kbd>⌘4</kbd>, <kbd>⌘5</kbd>, <kbd>⌘6</kbd> |
| Find a command | <kbd>⌘K</kbd> |
| Search on the pages **Symptoms** and **Hidden settings** | <kbd>⌘F</kbd> |
| Read or measure the page again | <kbd>⌘R</kbd> |
| Move the selected items to the Trash | <kbd>⇧⌘⌫</kbd> |
| Open the settings | <kbd>⌘,</kbd> |
| Larger text, smaller text, original size | <kbd>⌘+</kbd>, <kbd>⌘−</kbd>, <kbd>⌘0</kbd> |
| Close the window and quit | <kbd>⌘W</kbd> or <kbd>⌘Q</kbd> |
| Minimize the window | <kbd>⌘M</kbd> |
| Hide Pumice, or hide the other apps | <kbd>⌘H</kbd>, <kbd>⌥⌘H</kbd> |

On the other pages, <kbd>⌘F</kbd> opens the list of the commands.
The first measurement of the disk space needs a click on **Measure**. Before that, <kbd>⌘R</kbd> has no effect on this page.

These shortcuts work in the sidebar and in the lists of the symptoms and the startup items:

| Action | Shortcut |
| --- | --- |
| Select the next or the previous row | <kbd>↓</kbd>, <kbd>↑</kbd> |
| Start or stop the selected startup item | <kbd>Space</kbd> |

To reach a control without the pointer, press <kbd>Tab</kbd>.
To close a dialog, press <kbd>Esc</kbd>.
If you cannot undo an operation, its dialog starts with the focus on **Cancel**.
