# Use Pumice

The guide is for people who installed Pumice. For the installation, read the [README](../README.md#install).

- [Open and quit Pumice](#open-and-quit-pumice)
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

## Open and quit Pumice

The window has six pages: **Health**, **Symptoms**, **Disk space**, **Hidden settings**, **Startup items**, and **History**.

- **Start:** When you open Pumice, the app only reads. Pumice measures the disk space only after you click **Measure**.
- **Numbers in the sidebar:** A number shows the checks that need attention, the settings that you changed with Pumice, or the broken startup items.

If you quit Pumice during an operation, Pumice protects the operation:

| Action | Effect |
| --- | --- |
| Close the window or quit Pumice | Pumice waits until the operation ends, and then closes. |
| Log out, restart, or shut down the Mac | Pumice interrupts the action. Start the action again after Pumice closes. |
| Close the window or quit a second time | Pumice quits immediately. A running command can continue without Pumice. |

After an immediate end, the history shows [the operation without a result](#undo-an-operation), and explains how to check the effect.

## Check the health of your Mac

The page **Health** checks your Mac when Pumice opens. The checks only read.

To check your Mac again, click **Refresh**, or press <kbd>⌘R</kbd>.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/health-dark.png">
  <img src="images/health-light.png" alt="The page Health with two checks that need attention, and seven good checks">
</picture>

- **Order:** The most urgent check is at the top. A check without a result is above the good checks, and the title of the page mentions the missing result.
- **Next step:** An urgent check shows the reason and the next step. Most of the urgent checks have a button that opens the correct page, app, or system setting.
- **Good checks:** Click a good check to see the explanation. A second click hides the explanation.

| Level | Meaning |
| --- | --- |
| **Problem** | Act immediately. |
| **Attention** | Plan the next step. |
| **Not available** | macOS did not give the value to Pumice. |
| **Good** | You do not have to do anything. |

### Conditions for the levels

| Check | **Attention** | **Problem** |
| --- | --- | --- |
| **Disk space** | Less than 25 GB are available | Less than 10 GB are available |
| **Disk condition** | Never | The disk reports that the disk will fail |
| **Battery** | The capacity is below 80%, or the battery has 1,000 cycles or more | macOS reports a condition other than "Good" |
| **Last backup** | The backup is more than 7 days old, or Time Machine has no disk | The backup is more than 30 days old, or no backup is complete |
| **Disk encryption** | FileVault is off | Never |
| **Software update** | An update is available, or the last search is more than 14 days old | Never |
| **Memory pressure** | High | Critical |
| **Swap files** | The files are larger than half of the memory | Never |
| **Time since the last start** | More than 30 days | Never |

- **Battery:** A Mac without a battery does not show the check.
- **Disk space:** The available space includes the space that macOS can free without your action.
- **Last backup:** The check needs [Full Disk Access](#give-full-disk-access). The check knows only Time Machine, so ignore the check if you use another backup app.

## Solve a symptom

The page **Symptoms** connects a problem with the steps that can solve the problem.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/symptoms-dark.png">
  <img src="images/symptoms-light.png" alt="The page Symptoms with the steps for the symptom “Spotlight does not find a file”">
</picture>

1. Select the symptom, or enter a word in the field **What is wrong?**. The search also reads the explanations.
2. Read the text at the top. The text names a cause, and what to check first.
3. Open the first step. One step is open at a time.
4. Read the [explanation of the task](#read-the-explanation-of-a-task).
5. Click **Run**. The output appears below the button.
6. Follow the message at the end. Some tasks need a login or a restart of the Mac.
7. Answer the question **Did this solve the problem?** with **Yes** or **Try the next step**. At the last step, the second answer is **No**.

The buttons depend on the task:

- **Confirmation:** The button **Run…** means that the task deletes data. Read the confirmation, and click **Run the task**.
- **Password:** If the task needs an administrator, macOS asks for a password.
- **Tasks that only read:** After a task that only reads, Pumice shows only **Try the next step**.
- **End of a task:** To stop a task, click **Stop**. A part of the change can remain.
- **Tasks of an administrator:** The task has no button **Stop**, because macOS does not let Pumice stop the task.

> [!CAUTION]
> You cannot undo a task. The line **To return** in the explanation tells you what to do instead.

### Read the explanation of a task

| Line | Content |
| --- | --- |
| **Changes** | What the task changes on your Mac |
| **You lose** | The data or the state that disappears |
| **To return** | How you return to the state before the task |
| **Time** | The duration of the task |
| **Sources** | The manual pages and articles that describe the effect |

Each task also shows the commands, so you can copy the commands to the Terminal. In the copied text, a command that needs an administrator starts with `sudo`.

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
| Rebuild the Spotlight index | Searches have gaps for hours or days, until the index is complete | Yes | |
| Reset the font databases | Deletes your font libraries and the list of the disabled fonts | No | Log out |
| Cancel all print jobs | Deletes the waiting documents of all users | Yes | |
| Delete the local snapshots | Deletes the earlier versions of files on your Mac. The versions on your backup disk stay. | Yes | |

- **Confirmation:** Pumice asks for a confirmation before the last three tasks, because the tasks delete data.
- **Spotlight:** If the output of a Spotlight task contains an error of macOS, Pumice shows the task as **Failed**.

### Check an app

The step **Check the app** compares every file of an app with the signature of the developer. The check only reads.

1. Click **Select an app…**.
2. Select the app.

- **Other causes:** The check also finds missing parts, and an app that needs a later version of macOS.
- **Time:** The check takes up to a minute for a large app.

### Find damaged preferences files

The step **Search for damaged preferences files** lists the settings files that no app can read. To remove a damaged file:

1. Quit the app that owns the file.
2. Click **Move to the Trash…**.

The app then starts with the standard settings and creates the file again.

### Why there is no scheduled cleaning

The last entry of the list explains the maintenance that macOS performs without your action.

- **Reason:** Pumice does not clean on a schedule, because macOS and your tools must create the removed data again.
- **Omitted procedures:** [Maintenance catalogs](maintenance.md) lists the procedures that Pumice leaves out.

## Free disk space

The page **Disk space** measures the folders that macOS and your tools can fill again, and some folders with your own files.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/disk-space-dark.png">
  <img src="images/disk-space-light.png" alt="The page Disk space with four selected items and the button that moves the items to the Trash">
</picture>

1. Select the [protected folders](#measure-the-protected-folders) that you want to measure.
2. Click **Measure**. The measurement only reads.
3. Click a folder in the list, or a layer in the picture. Pumice explains the content and what happens after a removal.
4. Select the folders or single items to remove.
5. Click **Move … to the Trash…**, or press <kbd>⇧⌘⌫</kbd>. Pumice lists the items and the consequences.
6. Click **Move to the Trash**.
7. Empty the Trash in the Finder. The free space grows only after you empty the Trash.

- **Undo:** Until you empty the Trash, you can [undo the move](#undo-an-operation).
- **End of a measurement:** To stop the measurement, click **Stop**.
- **Repetition:** To measure the same folders again, click **Measure again**, or press <kbd>⌘R</kbd>. The measurement includes the protected folders that you measured before.
- **Shared data:** If the items share their data with other files, the free space grows less than the size. Pumice shows **Only … become free** next to the selection if the difference is large.
- **iCloud:** If iCloud synchronizes a selected file, the confirmation contains the line **iCloud**. The move then also removes the file from your other devices.

### Measure the protected folders

Before the first measurement, the page lists the protected folders below **Include protected folders**:

| Folder | Access |
| --- | --- |
| **Downloaded installers**, **Docker disk image** | macOS asks for your permission during the measurement. |
| **Backups of iPhone and iPad**, **Trash** | macOS does not ask. Click **Open the Full Disk Access settings**, and [give the access](#give-full-disk-access) before the measurement. |

After the first measurement, each protected folder without a result has a button **Measure**.

### Read the list

| Column | Content |
| --- | --- |
| **After a removal** | What happens to the data after you remove the data |
| **Items** | The number of items in a folder, or the number of files in an item |
| **Last used** | The time of the last change or the last access |
| **Size** | The space on the disk. Files that share their data count once. |

A narrow window hides the columns **After a removal** and **Last used**.

| After a removal | Meaning |
| --- | --- |
| **Comes back** | macOS or a tool creates or downloads the data again. |
| **Partly returns** | You can lose a part of the data. The explanation of the folder names the part. |
| **Never returns** | Nothing creates the data again. |
| **Not readable** | macOS denied the access. |
| **Not measured** | The folder is a link to another place, or the measurement failed. |

The following folders return only partly:

- **Xcode device support files:** Xcode copies the symbols only from a device with the same version of iOS.
- **Maven local repository:** The folder can contain libraries that you built yourself.

The following folders never return:

- **Xcode archives**, which you need to read the crash reports of released apps
- **Simulator devices**, with their apps and data
- **Logs of your apps** and **Crash reports**
- **Backups of iPhone and iPad**
- **Downloaded installers** in the folder Downloads
- **Large files** from your own search

Three more facts apply to the list:

- **Playwright browsers:** The folder lists only the browsers. Other tools of Playwright keep profiles in the same place, and a profile can contain your logins.
- **Homebrew downloads:** Pumice moves only the downloaded archives. The installed packages stay.
- **Files in two rows:** A file can be in two rows of the list, such as **Downloaded installers** and **Large files**. Pumice counts and moves the file once.

### Clean with the command of a tool

Some tools must remove their data themselves. Open the folder, and click **Clean with this command…**:

| Folder | Command |
| --- | --- |
| **Simulator devices** | `xcrun simctl delete unavailable` |
| **pnpm store** | `pnpm store prune` |
| **Go build cache** | `go clean -cache` |
| **Go modules** | `go clean -modcache` |
| **uv cache** | `uv cache clean` |

> [!CAUTION]
> The command deletes the data immediately. The Trash does not receive the data, and you cannot undo the command.

- **Path of the tool:** Pumice uses the tool from the search path of your login shell.
- **Folders without a command:** For **Docker disk image** and **Trash**, Pumice shows only the size. Use the clean-up functions of Docker Desktop, or empty the Trash in the Finder.

### Search for build folders of Cargo

Below **Build folders of Cargo**, click **Select a folder…**, and select the folder with your Rust projects.

- **Next search:** Pumice remembers the folder. To search again, click **Search**.
- **More folders:** To add a folder, click **Add a folder…**. To remove a folder from the search, click the button with the X next to the folder.
- **Place:** The folder must be in your home folder.

### Search for large files

1. Below **Large files**, select the smallest size: 100 MB, 500 MB, 1 GB, or 5 GB.
2. To see the files of apps and tools also, select **Include the Library folder and hidden folders**.
3. Click **Search the home folder**, or click **Select a folder…** and select a folder in your home folder.

- **Packages:** The search shows a document with many files as one item, such as a Pages document, an app, or a virtual machine.
- **End of the results:** A measurement of all folders removes the results of the searches and your selection.

The search leaves out the following content:

| Content | With the option **Include the Library folder and hidden folders** |
| --- | --- |
| Your Library folder, and hidden files and folders such as `.git` | The search includes the content. |
| `node_modules`, folders with a file `CACHEDIR.TAG`, and folders that only a tool can clean, such as **Go modules** | The search includes the content only inside the Library folder and inside hidden folders. |
| Libraries of Photos, Music, TV, iMovie, Aperture, and Photo Booth | The search leaves out the libraries. |
| Folders on another disk, and symbolic links | The search leaves out the folders and links. |
| Files whose content is only in iCloud | The search leaves out the files, because the search downloads nothing. |

If you select a folder that the search leaves out, the search does not start. A message explains the reason and another way.

### See the large files of apps and tools

With the option **Include the Library folder and hidden folders**, the list contains the row **Large files of apps and tools**. The option is off by default, and Pumice does not store the option.

- **Owner:** Each file shows the folder, and the app or the tool that owns the file. If Pumice does not find the app, the row shows the name of a folder.
- **No move to the Trash:** The files cannot move to the Trash, because a missing file can damage the app. Remove the data in the app itself.
- **Hidden folders:** The row contains the files of every hidden folder, such as `.git`, also if you select the hidden folder for the search.
- **Finder:** To see a file, click the button with the folder behind the name of the file.
- **Caches:** Some caches have their own row in the list. Pumice counts a file in two rows once.

### Understand an incomplete search

A search can end before the list is complete:

- **Time:** A search ends after 5 minutes, also if macOS still waits for your answer to a question about the access.
- **Stop:** To end a search earlier, click **Stop**. The list does not receive the files of a stopped search.
- **Number of files:** The list contains at most the 10,000 largest files of your own, and the 10,000 largest files of apps and tools.
- **Packages:** The list does not contain a document with many files if the size is not complete at the end.

A message above the buttons explains why files can be missing:

| Message | Solution |
| --- | --- |
| **The search ended at its limit, so files are missing in the list.** | Select a folder to search a smaller part. |
| **Pumice could not read …, so files can be missing in the list.** | The message contains the number of the folders. [Give Full Disk Access](#give-full-disk-access) to Pumice, and search again. |
| **macOS waits for your answer to its question about the access to a folder.** | Earlier searches or measurements still wait for macOS. Answer the question, and search again. |

## Change a hidden setting

The page **Hidden settings** contains settings that macOS stores but does not show, or shows with fewer values.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/settings-dark.png">
  <img src="images/settings-light.png" alt="The page Hidden settings with changed settings of the Finder and the Dock">
</picture>

1. Click the name of a setting to see the standard, the commands, and the sources.
2. Change the value. Pumice writes the value immediately.
3. If a line appears below the setting, follow the line. The line tells you to restart a part of macOS, to open your apps again, or to log out.

A dot marks each setting that you changed with Pumice.

| Goal | Action |
| --- | --- |
| Find a setting | Enter a word in the field **Search the settings**. |
| Return one setting to the earlier value | Click **Reset** next to the setting. |
| Return all settings to their earlier values | Click **Reset all to the earlier values…**, and confirm the question. |
| Return to the standard of macOS | Select the value that the line **Standard** names. |

The earlier value is the value that Pumice found before the first change. The earlier value can differ from the standard of macOS.

| Line below a setting | Meaning |
| --- | --- |
| **Not the standard of macOS. You or another app selected this value.** | The value existed before Pumice changed anything. |
| **Your organization controls this setting** | A profile sets the value, so Pumice locks the control. |

### All hidden settings

The column **Visible** tells you when macOS uses the changed value.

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

> [!NOTE]
> Nobody confirmed the visible effect of each setting. If a setting has no effect on your Mac, click **Reset**.

## Control the startup items

The page **Startup items** lists the programs that macOS starts without your action. The page leaves out the parts of macOS.

| Group | Content |
| --- | --- |
| **Broken** | Items that cannot work |
| **Login items** | Apps that open at login |
| **Your agents** | Programs in `~/Library/LaunchAgents`, which run for your account |
| **Agents of all users** | Programs in `/Library/LaunchAgents` |
| **Daemons** | Programs in `/Library/LaunchDaemons`, which run with the rights of the system |

Click an item to see the program, the arguments, the file, and the reason for a problem. An item is broken for one of five reasons:

- The program does not exist.
- The file of the item names no program.
- The file of the item has no label.
- macOS cannot read the file of the item.
- Another file has the same label.

### Read the list of startup items

| Column | Content |
| --- | --- |
| **Signed by** | The developer of the program. **No identity** means a local build. **Not signed** is normal for a script. |
| **Starts** | The events that start the program, such as a login or a fixed time |
| **State** | What the item does |

| State | Meaning |
| --- | --- |
| **Running** | The program runs. |
| **Waiting** | The program starts after the next event. |
| **On** | The app opens at the next login. |
| **Off** | macOS does not start the item. |
| **Not loaded** | macOS does not use the agent in the present session, but loads the agent at the next login. |
| **Not available** | macOS did not give the state to Pumice. |

### Stop or start one of your agents

1. Click the switch of the agent, or select the agent and press <kbd>Space</kbd>. Pumice shows the commands and the consequences.
2. Click **Stop** or **Start**.

- **Switch:** The switch shows whether macOS starts the agent at the next login. Until the next login, the column **State** can differ from the switch.
- **Duration:** macOS keeps the state for all later logins. The file of the agent stays.
- **Failure:** If the change fails, Pumice returns the agent to the earlier state.
- **Broken agent:** Pumice cannot start a broken agent again after you stop the agent.

Only your own agents have a switch. An agent has no switch in the following cases, because the change could stop another program:

- The label of the agent starts with `com.apple.`.
- Another file has the same label.
- The file has no label.

### Change the other items

| Goal | Action |
| --- | --- |
| Change an item without a switch | Click **Open the Login Items settings**, or use the app that installed the item. |
| Remove a broken item | Move the file of the item to the Trash in the Finder. |
| See the login items that macOS hides from Pumice | Open the Login Items settings of macOS. A message above the list tells you that the items are missing. |

## Undo an operation

The page **History** lists the operations of Pumice, with the latest operation at the top.

Click an entry to see the commands, the output, and the way back.
Pumice writes each operation to the history before the start, and adds the result at the end.

| Result | Meaning |
| --- | --- |
| **Running** | The operation is not complete. |
| **Done** | The operation is complete. |
| **Failed** | The operation failed, or you stopped the operation. The line **Reason** contains the cause. |
| **Unknown** | Pumice did not record the result, or did not find each item after a move to the Trash. |
| **Undone** | You already undid the operation. |

### Check an operation with the result Unknown

An operation has the result **Unknown** if Pumice ended before the end of the operation, or if Pumice could not write the result.

- **Tasks, commands, settings, and agents:** Open the entry, and read the line **To check**. The line explains how to find out whether the operation had an effect.
- **Move to the Trash:** Pumice looks for the items at the next start. The history then contains the items that moved.
- **Undo:** You can also undo an unknown change of a setting or an agent, and an unknown move of items that Pumice found in the Trash.

### Return to the earlier state

To undo an operation, click **Undo**, and confirm the question:

| Operation | Effect of **Undo** |
| --- | --- |
| A move to the Trash | All items of the move return to their original folders, if you did not empty the Trash. |
| A change of a hidden setting | The setting returns to the value before the change. |
| The start or the stop of an agent | The agent returns to the earlier state. |
| A task, or a command of a tool | Not possible. The details explain what to do instead. |

To return a single item of a move, open the entry, and click **Put back** next to the item.

### Know the limits of the history

- **Length:** The history keeps the last 500 operations, and all older operations that you can still undo.
- **Items that stayed:** An item that did not move to the Trash is not in the history. A message contains the reason.
- **Tasks and commands without a history:** If Pumice cannot write the history, a task or a command of a tool still runs, because you cannot undo the operation. A message tells you that the history is not complete.
- **Changes without a history:** A move to the Trash and a change of a setting or an agent do not start, because you could not undo the operation. For example, a full disk prevents Pumice from writing the history.

## Find a command

1. Press <kbd>⌘K</kbd>, or click **Commands**. The list contains all pages, commands, symptoms, tasks, and hidden settings.
2. Enter a part of the name.
3. Select a row with <kbd>↑</kbd> and <kbd>↓</kbd>.
4. Press <kbd>Return</kbd>.

A task does not start from the list. Pumice shows the explanation of the task first.

## Change the settings of Pumice

1. Press <kbd>⌘,</kbd>.
2. Select a page at the left, or enter a word in the field **Search**.
3. Change a value. The change applies immediately.

| Page | Setting | Default | Effect |
| --- | --- | --- | --- |
| **General** | **Text size** | 100% | Changes the size of the text, from 75% to 137% |
| **General** | **Sound after a move to the Trash** | On | Plays the sound of the Finder |
| **History** | **Number of entries** | None | Shows the number of operations in the history |
| **History** | **Clear the history** | None | **Clear history…** deletes the list of all operations. |

- **Clear the history:** You cannot undo the deletion, and the buttons **Undo** disappear. Your changes stay on the Mac.
- **Hidden settings:** Pumice keeps the earlier values of the hidden settings after the deletion, so **Reset** still works.
- **Version:** To see the version, select **Pumice** > **About Pumice** in the menu bar.

## Give Full Disk Access

macOS protects some folders. Pumice works without the access to the folders, with the following effects:

| Part of Pumice | Without Full Disk Access |
| --- | --- |
| **Downloaded installers**, **Docker disk image**, and the search for large files | macOS can ask for your permission for each folder. |
| **Include the Library folder and hidden folders** | The search leaves out the protected folders, such as the data of Mail. |
| **Trash** and **Backups of iPhone and iPad** | The list can show **Not readable**. |
| The check **Last backup** | The check shows **Not available**. |
| **Login items** | The list can be absent. |
| **Undo** and **Put back** for a move to the Trash | macOS can refuse the access to the Trash. Give the access, or put the item back in the Finder. |

Nobody tested all effects in the table. All other parts of Pumice work without the permission.

To give the permission:

1. Open **System Settings** > **Privacy & Security** > **Full Disk Access**. If Pumice shows the button **Open the Full Disk Access settings**, click the button instead.
2. Turn on **Pumice**. If Pumice is absent, click the button with the plus sign, and select the app.
3. Quit Pumice.
4. Open Pumice again.

> [!NOTE]
> After an update, macOS can ignore the permission although the switch is on, because Pumice has no certificate from Apple. Turn the switch off and on again.

## What Pumice stores

| Content | Location |
| --- | --- |
| The history, and the earlier values of the hidden settings | `~/Library/Application Support/Pumice/history.json` |
| A damaged history that Pumice replaced with an empty history | `history-damaged-….json` in the same folder |
| The settings, the folders of the Cargo search, and the position of the window | `~/Library/Preferences/io.github.seijikohara.pumice.plist` |
| The process ID of the running app. Pumice locks the file, and therefore runs only once. | `io.github.seijikohara.pumice.lock` in the temporary folder of your account (`$TMPDIR`) |

- **Content of an entry:** An entry of the history contains the time, the commands, and up to 16 KB of output. The entry also contains the paths of moved files and the values of a setting.
- **Names in the output:** The output can contain names of files and disks.
- **Measurements:** Pumice does not store the measurements. The measurements disappear when you quit the app.
- **Network:** Pumice sends nothing to anyone. The [README](../README.md#privacy) describes the connections of links and tools.

## Solve a problem

### Tasks and commands

| Message | Solution |
| --- | --- |
| **macOS did not get the password of an administrator, so nothing changed.** | Click **Run again**, and enter the password. |
| **The command … is not installed.** | Install the tool, or add the folder of the tool to the PATH of your shell. Then start Pumice again. |
| **… failed.** | Read the text of the command behind the message. The history contains the end of the output, up to 16 KB. |
| **You stopped the task. A part of the change can remain.** | Run the task again to complete the change. |
| **The output of … has an unknown format.** | Update Pumice. If the message stays, [report the message](https://github.com/seijikohara/pumice/issues). |
| **… is not an app** | Select a file with the extension `.app`. |

### Measurements and searches

| Problem or message | Solution |
| --- | --- |
| **macOS does not let Pumice read this folder.** | [Give Full Disk Access](#give-full-disk-access) to Pumice, and measure again. |
| **The folder is a link to another place.** | Pumice does not follow the link. Look at the other place in the Finder. |
| **… is not accessible.** | Read the reason behind the message. If macOS denies the access, [give Full Disk Access](#give-full-disk-access) to Pumice. |
| **Pumice does not search … for large files.** | The folder contains the data of an app or a tool. Follow the advice in the message, or select another folder. To see the files, select **Include the Library folder and hidden folders**. |
| **macOS waits for your answer to its question about the access to a folder.** | Answer the question of macOS, and start the function again. |
| **Pumice could not read …, so files can be missing in the list.** | [Give Full Disk Access](#give-full-disk-access) to Pumice, and search again. |
| **The search ended at its limit, so files are missing in the list.** | Click **Select a folder…**, and search a smaller part of your home folder. |

### Moves to the Trash

| Problem or message | Solution |
| --- | --- |
| **… changed after the scan, so Pumice did not touch it.** | Measure the folder again, and select the item again. |
| **… is not a direct part of its folder, so Pumice did not touch it.** | Measure the folder again. If the message stays, a part of the path is a link. Remove the item in the Finder. |
| **… did not move to the Trash.** | Read the reason behind the message. Quit the app that uses the item, and try again. |
| **Pumice does not move this item to the Trash.** | The item belongs to an app or a tool. Follow the advice in the message. |
| **… stays, because Pumice could not write its history.** | Make sure that the disk has free space, and that you can write to `~/Library/Application Support/Pumice`. Then try again. |
| **… exists again.** | Another item uses the original path. Move the other item to another place, and click **Undo** again. |
| **… is not in the Trash anymore, so Pumice cannot put it back.** | You emptied the Trash, or the item moved. Look for the item in the Finder or in a backup. |
| **macOS did not let Pumice open the Trash.** | [Give Full Disk Access](#give-full-disk-access) to Pumice, or put the item back in the Finder. |
| **… of … items returned.** | Read the reason behind the message. Solve the cause, and click **Undo** again for the other items. |
| The free space did not grow | Empty the Trash. If the disk stays full, follow the symptom **The disk is full, although I deleted files**. |

### Hidden settings and startup items

| Problem or message | Solution |
| --- | --- |
| **The value of … did not change.** | A profile of your organization can control the setting. Ask your administrator. |
| A hidden setting has no effect | Follow the line **Visible** in the details of the setting, such as a login. |
| **Pumice cannot start this item, because it is broken.** | Install the app of the item again, or move the file of the item to the Trash in the Finder. |
| **… has no usable label, so macOS cannot start it.** | Install the app of the item again, or remove the file of the item. |
| **Pumice changes only the agents in your own LaunchAgents folder.** | Use the app that installed the item. |
| **The name … belongs to macOS, so Pumice does not change it.** | The label of the agent starts with `com.apple.`. Use the app that installed the agent. |
| **macOS uses the name … for another file, ….** | Two files have the same label. Remove the file that you do not need, and log in again. |
| **… is in the same state as before.** | Read the reason behind the message, and try again. |
| **The change of … is not complete.** | Look at the state of the agent on the page **Startup items**, and use the switch of the agent again. |
| **macOS did not let Pumice read the login items.** | Click **Open the Login Items settings**, or [give Full Disk Access](#give-full-disk-access) to Pumice. |

### History

| Message | Solution |
| --- | --- |
| **The change is complete, but Pumice could not write its result to the history.** | The change stays on your Mac. Make sure that the disk has free space, and that you can write to `~/Library/Application Support/Pumice`. |
| **Pumice found a damaged history, and started a new one.** | Click **Show the file in the Finder**. The file contains the old operations and the earlier values of the settings. |
| **Pumice cannot read … of the history.** | Update Pumice, because a later version can have written the unreadable parts. The other operations and values still work. |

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

- **Search on the other pages:** On the other pages, <kbd>⌘F</kbd> opens the list of the commands.
- **First measurement:** <kbd>⌘R</kbd> has no effect on the page **Disk space** before the first measurement. Click **Measure** first.

The lists have more shortcuts:

| List | Action | Shortcut |
| --- | --- | --- |
| Symptoms and startup items | Select the next or the previous row | <kbd>↓</kbd>, <kbd>↑</kbd> |
| Startup items | Start or stop the selected item | <kbd>Space</kbd> |
| Sidebar, and the pages of the settings | Move the focus to the next or the previous page | <kbd>↓</kbd>, <kbd>↑</kbd> |
| Sidebar, and the pages of the settings | Move the focus to the first or the last page | <kbd>Home</kbd>, <kbd>End</kbd> |
| Sidebar, and the pages of the settings | Open the page with the focus | <kbd>Return</kbd> or <kbd>Space</kbd> |

- **Controls:** To reach a control or a link without the pointer, press <kbd>Tab</kbd>. To use a link, press <kbd>Return</kbd>. To use a button, press <kbd>Return</kbd> or <kbd>Space</kbd>.
- **Dialogs:** To close a dialog, press <kbd>Esc</kbd>.
- **Operations without an undo:** If you cannot undo an operation, the dialog starts with the focus on **Cancel**.
