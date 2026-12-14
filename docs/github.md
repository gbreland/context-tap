# GitHub write access

[Context Tap](../README.md)

Configure your Git commit name and email separately using `git config --global user.name` and `git config --global user.email`. Use your own GitHub-associated identity. Verify push access without changing the remote branch using `git push --dry-run origin cross-desktop`.

## Windows

For an HTTPS clone, Git Credential Manager (included with Git for Windows) can authenticate through your browser:

```powershell
git credential-manager github login
```

## macOS

For an HTTPS clone, GitHub CLI can authenticate through your browser:

```sh
brew install gh
gh auth login
```
