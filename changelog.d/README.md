# Notes for the next release

Every change that a person using Dockyard will notice brings its own file here, so two changes never touch the same lines.
Name it after your branch, with `-` instead of `/`: `changelog.d/dock-after-sleep.md`.

```md
- The dock stays on the second monitor after sleep. Before, it moved to the main one

## Po polsku

- Dok po uśpieniu zostaje na drugim monitorze. Wcześniej przeskakiwał na główny
```

- One item is one change. Write what a person will see, not what changed in the code. For a fix, say what it was like before.
- Both languages have the same number of items. **If you do not speak Polish, leave the Polish part out.** We will add it before the release: Dockyard Center shows it to people who use it in Polish.
- A longer item goes on in the next line, after two spaces.
- Nobody will notice the change? Then no file is needed, and a maintainer adds the `no-changelog` label.

`node tools/notes.mjs check` says whether the files are written properly. Right before a release a maintainer runs `node tools/notes.mjs collect 0.3.0`: it moves everything into
`docs/releases/0.3.0.md` and removes the files.
