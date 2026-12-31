# Contributing to Dockyard

Thank you for helping. A small change that says what it does and how it was checked is the easiest one to accept.

You can write in English or in Polish.

## What you can send

| Send a pull request right away | Open an issue first and wait for the `approved` label |
|---|---|
| Bug fixes | New features and widgets |
| Small improvements that do not change how something looks or works | Changes in how something looks or works |
| Documentation and translations | New dependencies and large refactors |
| Tests | Fans, deleting files, updates, what the assistant may do, the style file format and the checks on GitHub |

The label means that the idea fits Dockyard and that your work will not go to waste. Without it we may have to decline even a good pull request.

Some things need no code at all:

- **Your own style.** Save it in Dockyard Center and share the file in [Discussions](https://github.com/exrest-com/dockyard/discussions). The format is in [docs/styles.md](docs/styles.md).
- **Your motherboard or graphics card.** Fans were tried on one computer only. A [hardware report](https://github.com/exrest-com/dockyard/issues/new?template=hardware_report.yml) tells us whether they work on yours.

## Before you open an issue

- Look for the same thing among the [issues](https://github.com/exrest-com/dockyard/issues?q=is%3Aissue), closed ones too.
- Use the form. It asks only for what is needed to repeat the problem.
- Questions and loose ideas go to [Discussions](https://github.com/exrest-com/dockyard/discussions).
- Security problems go through [SECURITY.md](SECURITY.md), never through a public issue.
- Remove names, private paths, e-mail addresses and tokens from texts and pictures.

## Setting up

You need Windows 11, Rust, Visual Studio Build Tools (C++) and, for the scripts in `tools`, Node 22 or newer.

```powershell
git clone https://github.com/exrest-com/dockyard.git
cd dockyard
cargo test --workspace
cargo build --release
```

`target\release\dockyard.exe` replaces your taskbar while it runs. “Quit Dockyard” in the menu under the right mouse button brings the Windows one back.
Where things are is described in [docs/architecture.md](docs/architecture.md). [AGENTS.md](AGENTS.md) lists the pitfalls. Both are worth reading before a larger change, whether or not you work with a coding agent.

## Making a change

1. Start a branch from the current `main`. One branch, one change.
2. For a bug, first write a test that fails because of it.
3. Run the checks:

   ```powershell
   cargo test --workspace
   ```

   The tests also check how the views look and what a click on them does, without opening a window. For a change in how something looks, draw pictures of the views with `node tools\looks.mjs` (`node tools\looks.mjs center files` for only some) and look at them in `.preview/looks`.
4. If a person using Dockyard will notice the change, describe it in `changelog.d`. How is in [changelog.d/README.md](changelog.d/README.md).
5. Open a pull request and fill in the template. **Say plainly what you did not check.** That is not a reason to reject it, and it tells us where to look.

GitHub runs the same checks. When they pass and the review is done, a maintainer merges the pull request as one commit. Its title becomes the commit message, so write it as a sentence about the result:
“Keep the dock on the second monitor after sleep”.

## What we look at in a review

- **Lightness.** Dockyard runs all day. No extra programs in the background, no window that exists without a reason, no animation that never rests. The rules are in [docs/architecture.md](docs/architecture.md#keeping-it-light).
- **Safety of files and hardware.** Deleting goes to the Recycle Bin. A fan never stays without someone in charge of it. Questions about permission are answered with a click.
- **Look.** Blurred glass, large rounded corners, icons that move when pointed at. Show before and after pictures of anything visible.
- **Where it comes from.** Send only what you made yourself, or name the source and its licence and add it to [THIRD-PARTY.md](THIRD-PARTY.md). No icons, sounds or design kits of other companies.

## Languages

The interface is in English and Polish, the comments in the code are in Polish, and documentation and commits are in English.
Every text a person sees needs both languages, next to each other: `pick("Zamknij", "Close")` or `say!("Zapisano {name}", "Saved {name}")`. `node tools/words.mjs` finds those with only the Polish one.
An issue or a pull request can be in Polish. We will translate its title before merging.
If you do not speak Polish, write the texts and comments in English, also in the Polish place. We will translate them during the review.

## Work with AI tools

It is welcome. You are still the author: read the change, run it and be able to explain it. Do not send reports or fixes for problems that nobody has seen happen.

## What happens next

- Someone reads every issue and pull request. We aim for a first answer within two days, and for a word about what is going on at least once a week after that.
- `needs-info` means that we are waiting for you. After 30 days without an answer we close the issue. Write in it and we will open it again.
- When we decline something, we say why.

## Licence

Dockyard is under [GPL-3.0](LICENSE), and so is everything you send. You keep the copyright. There is no agreement to sign.

Everyone here follows the [Code of Conduct](CODE_OF_CONDUCT.md).
