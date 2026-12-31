# Looking after the project

How changes get into Dockyard and how we treat the people who send them. The rules for them are in [CONTRIBUTING.md](../CONTRIBUTING.md).

The way of working follows larger open projects, above all [OpenBot](https://github.com/openbot-hub/openbot): clear rules on what can be sent, forms, checks on every change, one commit per change and notes
written together with it. We leave out what only makes sense with thousands of issues, such as robots that close them. Our own texts and scripts are not taken from there.

## What we promise

| | Goal |
|---|---|
| First answer to an issue or a pull request | 2 days |
| Word about what is going on, while someone waits for us | once a week |
| Answer to a security report | 7 days |
| A pull request that is ready | merged or declined within a week, with a reason |

A person who sent a good change and hears nothing will not come back. So other people's pull requests go before our own work.

## An issue, step by step

1. Thank the person and try to repeat the problem on the current version.
2. Say what came out of it: it is confirmed, it cannot be repeated and this is what we still need (`needs-info`), or it is already known (close as a duplicate, with a link).
3. An idea: decide whether it fits. If so, add `approved` and write down in a few sentences what exactly was agreed. If not, say why and close it.
4. Take off `needs-triage`.
5. When it is fixed, say in which release it will be. The person who reported it may be asked to check.

| Label | Meaning |
|---|---|
| `needs-triage` | Nobody has looked at it yet. The forms add it |
| `needs-info` | We are waiting for the person who wrote it. Closed after 30 days without an answer |
| `approved` | The idea is accepted, code can be written |
| `hardware` | How fans and readings work on a given computer |
| `no-changelog` | A pull request that nobody using Dockyard will notice |
| `good first issue` | Small, well described, with a pointer to the place in the code |

## A pull request, step by step

1. The checks have to pass. A pull request from someone outside needs a click before they start: look at the changes first, above all in `.github`, `tools` and `build.rs`.
2. Read the change against the list in [CONTRIBUTING.md](../CONTRIBUTING.md#what-we-look-at-in-a-review). Fans, deleting files, updates, the assistant's permissions and the checks themselves get a second pair of eyes.
3. Try visible changes on a real screen. The tests and the pictures from `tools\looks.mjs` do not see the real Windows.
4. Fix small things yourself instead of sending the person round again, and say what you changed.
5. **Squash and merge.** The title becomes the commit message, so correct it if needed. The person who sent the change stays its author. Take out the co-author lines that GitHub adds for us or for AI tools.

Our own changes take the same road: a branch, a pull request, checks, a review, one commit.

## A release

1. `node tools/notes.mjs check` says which notes have no Polish part yet. Add it.
2. `node tools/notes.mjs collect 0.3.0` moves all notes to `docs/releases/0.3.0.md`. Read them as a whole, and send them through a pull request.
   A trial version is called `0.3.0-beta`, and the next ones `0.3.0-beta.2` and so on. Before the final one, rename the notes of the beta to `0.3.0.md` and collect the rest into them: most people skip the betas and should see everything.
3. `tools\release.ps1`, as described in [architecture.md](architecture.md#releases-and-updates).
4. Answer in the issues that the release closes.

## Settings on GitHub

Kept here, because they cannot be seen in the code.

- Merging: only “Squash and merge”, with the title of the pull request. Branches are removed after merging.
- Rules on `main`: changes come through a pull request, a maintainer other than its author approves it, “All checks passed” and “Release note” are required, all conversations are resolved, and nobody rewrites the history.
  New commits after the approval need it again.
  They are kept in [`.github/rulesets/main.json`](../.github/rulesets/main.json). Only the owner may skip them: `tools\release.ps1` pushes the version number and the tag itself, and nobody can approve their own pull request. Their own changes still wait for the checks.
- Checks of every pull request from outside wait for a click of a maintainer.
- Discussions are on. Private reporting of security problems is on.
- The checks use the machines of GitHub. The variables `LINUX_RUNNER` and `WINDOWS_RUNNER` point them at our own, but only while a repository is private: in a public one, anyone's pull request could run its code there.
- Workflows can only read the code. Actions are given by their full commit number, and Dependabot raises it.

This turns the rules on, for example in a copy of the project (a private repository needs a paid plan for it):

```powershell
gh api -X POST repos/exrest-com/dockyard/rulesets --input .github/rulesets/main.json
```
