# Security

## Which versions get fixes

The latest release. There are no separate fixes for older ones. Dockyard Center shows a new version and installs it, but for now only with the [GitHub CLI](https://cli.github.com)
installed and signed in. Without it, look at the [releases](https://github.com/exrest-com/dockyard/releases) from time to time.

## Reporting a problem

Do not open a public issue. Use [Report a vulnerability](https://github.com/exrest-com/dockyard/security/advisories/new) on GitHub: only the maintainers see it.

Write which version it is, what someone could do with the problem and how to repeat it. Leave out other people's data and working tokens.

You will get an answer within seven days. Please give us time for a fix before you publish the details. If you like, we will name you in the release notes.

## What has to hold

A way around any of these is a security problem:

- The fan service runs with administrator rights. All it does for other programs is give readings and move fans within safe limits. It does not run, read or write anything else for them.
- The assistant gets only our own tools. Serious actions wait for a person's click, unless that person has turned the questions off, and a voice cannot answer for them.
  The assistant's own direct tools, `computer` and `files`, ask even then before turning off the network or the computer, ending a program or touching files outside the person's own folders.
  That promise is only about those two tools: with questions turned off, the assistant does not ask when it does the same by clicking or typing in other programs, for example in a terminal.
- A style file from a stranger can only choose from what Dockyard already has: colours, sizes, places, one of the two looks of Files and whether Launchpad or the menu opens. It cannot carry CSS, addresses or scripts.
- An update is installed only if it matches the checksum published on GitHub.
- Dockyard does not read or store sign-ins of GitHub or Codex. It asks their own programs. Claude accounts added in Dockyard are kept by Claude Code in the program's data folder, under `konta`, so never attach that folder to a report.
- The address and key of an OpenBot server, if you paste them, are kept in Windows Credential Manager. Dockyard uses them only to ask that server for the list of agents, to send an agent the messages you write in the pop-up and to get its answers, over HTTPS. If you select the Chats permission for that connection, it also reads the main chats of those agents. They stay in memory only. Other conversations started in the pop-up are kept on your computer in `openbot-talks.json`, not encrypted, until you disconnect the server.
- The addresses of connected calendars let anyone who has them read the whole calendar. They are kept in Windows Credential Manager, never in `config.json` or a log, and are not shown again. Dockyard only reads the calendar, over HTTPS. The events stay in memory, and the assistant and other programs cannot ask for them.
- If you sign in with Google, you do it in your own browser, so Dockyard never sees the password. It gets the right to read the list of your calendars and their events, and nothing else. The pass from Google and the ids of the calendars are kept in Windows Credential Manager, and signing out in Dockyard Center removes them and asks Google to take the consent back.
- Deleting a file moves it to the Recycle Bin. A file that would not fit there is left alone.

## What is already known

- Reading the motherboard needs the PawnIO driver. It is off by default, and some games with cheat protection do not accept it.
- Releases are not signed yet, so Windows may warn about the file on the first start.
