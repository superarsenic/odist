# Code signing policy

**Status:** the releases of Odist do not have a code signing certificate yet. We plan to apply to SignPath Foundation. This policy applies to the Windows files from the first release that is signed.

When the application is accepted: Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

## Roles

Odist has one maintainer.

| Role | Member |
|---|---|
| Author, can change the source | [superarsenic](https://github.com/superarsenic) |
| Reviewer, examines changes from other persons | [superarsenic](https://github.com/superarsenic) |
| Approver, approves each release for signing | [superarsenic](https://github.com/superarsenic) |

Odist does not accept pull requests at this time.

## Rules

- Only files that are built from the source in [this repository](https://github.com/superarsenic/odist) are signed.
- GitHub Actions builds the files that are signed. The build instructions are in this repository.
- The approver approves each release by hand.
- Files of other projects are not signed with this certificate.
- No file is signed before the accounts on GitHub and SignPath use multi-factor authentication.

## Privacy

Odist does not collect data about you or about your use of the program. It does not send your text, your files or your settings.

Odist connects to the internet itself only for updates:

- It asks GitHub for the newest release when you use the command **Update Odist**. If you set **Look for a new version** to on in Preferences, it also does this at each start. This setting is off at first.
- It gets the description of the new version, and its signature, from GitHub.
- It downloads the new version only after you choose to update.

GitHub then receives your IP address and the program name `odist`. The [privacy statement of GitHub](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement) applies.

When you open a link, Odist gives its address to your web browser.

## Remove Odist

Odist is one file and has no installer. To remove it:

1. Close Odist.
2. Delete the program file. On macOS, delete `Odist.app`.
3. To delete your settings also, delete the folder `odist` in this place:

| System | Place |
|---|---|
| Windows | `%LOCALAPPDATA%` |
| Linux and macOS | `~/.local/share`, or the folder in `XDG_DATA_HOME` |

This folder can also contain working copies of your chapters. Before you delete it, make sure that your work is saved. Your projects are in the folders that you selected. Odist does not delete them.

## Report a problem

If a signed file is not correct, or if you think that it breaks this policy, write an [issue](https://github.com/superarsenic/odist/issues). You can also write to SignPath: support@signpath.io.
