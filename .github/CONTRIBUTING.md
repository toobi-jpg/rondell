# Contributing to Rondell

Thank you for helping. You can report a bug, fix one, improve the docs or suggest a feature.

## Before you write code

- **A bug:** [open an issue](../../../issues/new/choose) that says how to repeat it. For a small fix you can also send the change right away.
- **A feature, or a change to how something looks:** open an issue first, and wait until we agree on it. Rondell should stay small, and not every good idea fits.
- **A security problem:** don't open an issue. [SECURITY.md](SECURITY.md) says where to write.

## Set up

Install Rust, Microsoft's C++ build tools, Git and Node.js ([what you need](../docs/build-and-test.md#what-you-need)). Clone the repository. Then build a version to try, and run the tests:

```powershell
tools\check.cmd --exe
```

Start it:

```powershell
powershell -ExecutionPolicy Bypass -File tools/live.ps1 start
```

This version keeps its settings in the repository's folder, apart from a Rondell that you have installed. `powershell -ExecutionPolicy Bypass -File tools/live.ps1 stop` closes it.

## Make the change

1. Read the page of the part you change: the [developer docs](../docs/README.md) list them. Comments such as `(N18)` name a rule there. The N rules are not up for debate in a small change.
2. Keep the change small. Fix one thing, and leave the code around it as it is.
3. Add a test that fails without your change.
4. Try anything you can see in the running app. Tests can't tell you that it looks right.
5. Update the docs in the same change: the page of the part, and the [manual](../docs/manual.md) when people will notice the difference.
6. Run everything that a pull request needs:

```powershell
tools\check.cmd --all
```

Then open the pull request. Say what changes and why. Add a picture from before and after when something looks different.

## Style

- Match the code around you. `cargo fmt` formats the Rust code, and Clippy must have no complaints.
- A comment says why, not what.
- The words in the app are plain and short. Users see "ring", "pill" and "action", never "step", "node" or "payload".
- Build screens from the shared controls and colours ([design core](../docs/design-core.md)).
- Add a dependency only when it saves real work. Its licence must be a permissive one, and its text goes into `assets/Rondell.notices.txt`.
- Use made-up data in tests, pictures and commit messages: `example.com`, "Anna", `D:\Work`. Never a real key, name or folder.

## What we don't take

- Tracking, analytics, or anything that sends a user's text without their doing.
- A feature that works in one language only. Rondell is for every language that Windows can show.
- A second way to do what a shared control or an existing action already does.

## Your work and the licence

You keep the copyright of what you write. By sending it, you agree that it is published under the project's [licence](../LICENSE).

Be friendly and patient with each other. We remove insults and harassment, and block who keeps at it.
