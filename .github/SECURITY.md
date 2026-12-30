# Security

## Report a security problem

Use GitHub's [private report](https://github.com/toobi-jpg/rondell/security/advisories/new). Please don't open a public issue. Tell us what you found, how to repeat it and which version you have. Fixes go into the newest version only.

## Check your download

Official copies come only from the [Releases page](https://github.com/toobi-jpg/rondell/releases) here, and [rondell.app](https://rondell.app/download) links to it. GitHub builds each one from this code ([how](../docs/releasing.md)). They aren't signed, so Windows can't show who made them. To check the installer, run this in PowerShell in the folder you saved it to:

```powershell
Get-FileHash .\RondellApp-win-Setup.exe
```

The result must match the SHA-256 in the text of that release. Capital and small letters don't matter.

## How Rondell protects you

- **Keys.** Saved API keys are encrypted for your Windows user, and left out when you export settings or share a pill. A key goes only to the host it belongs to.
- **Antigravity CLI.** If you use Google's program through Rondell, your text goes to Google through your own sign-in of that program. Rondell never sees that sign-in, and it gives the program no tool to open your files or run anything. The program keeps a copy of your questions, files and answers on your PC, in a folder that Rondell gives it. Rondell deletes everything in that folder but a random installation id when it ends the program: five minutes after the last answer, or when you close Rondell. Anything left after that, for example after a crash, goes at Rondell's next start.
- **The log.** It never holds your prompts, your selections, your file names or your keys.
- **Shared pills and rings.** Before you paste or import one, Rondell lists what it can do: the programs it starts, the sites it opens, what it sends and where.
- **Models and their programs.** Rondell runs or loads a download only when its SHA-256 matches the one in [Rondell.models.json](../assets/Rondell.models.json).
- **Updates.** An installed copy asks the Releases page here for a newer version once a day, and when it starts after a crash. It takes a package only when it is newer, when its size and SHA-256 are the ones the release names, and when it holds that version of Rondell and no other programs than two of Velopack: the starter and the updater. Rondell checks the names of these two, not their content. Updates aren't signed: whoever can publish a release here can change every installed copy. A copy that you build from this code never updates itself.
- **Web content.** An answer's page loads nothing from the web before you click, except the small icons of its sources. Those come from Google, and you can turn them off (Settings, Chat panel, Source icons).
- **No reports.** Rondell sends no crash reports, no statistics and no ID. After a crash, only the place in the code stands in the log on your PC.

What Rondell sends, and to whom, is on the page [What Rondell can see](https://rondell.app/trust).
