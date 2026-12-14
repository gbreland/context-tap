## Context Tap
Context Tap is a Gnome side-panel AI assistant extension.  It helps with any task in any application by providing AI prompts with more context
of the state of the app you are working with. You are always in control of what context is sent.  The UI just reduces the friction of sharing system context, app specific data and screenshots with each prompt.

- [Changelog](docs/changelog.md)
- [Windows build](docs/windows.md)
- [macOS build](docs/macos.md)
- [Linux / GNOME installation](docs/linux.md)
- [GitHub write access](docs/github.md)
- [Protocol](docs/protocol.md)

This app is currently more of a demo and only supports login with ChatGPT but if it proves useful, the future plans for improvement are:

* Add more AI agents via CLI integration
* Multiple screenshots instead of just the last one
* Live response mode where a cheap AI model watches and decides when your main model might want to provide feedback
* Multi-step mode where the model provides a series of steps and the app walks you through them one step at a time with AI feedback when needed.

<img src="data/images/Context Tap Full Desktop Hero.png" alt="Context Tap docked beside a terminal and a calculator" width="1030">

## Modes

The Mode control sits beside the model menu. The button shows **S** or **G**. The list shows Standard and Guided. The choice is saved in `layout.json`.

Standard is the current behavior. You click Run, then you send the next prompt yourself.

Guided sends the command by itself. Context Tap writes a colored start line before it and a colored done line after it. The command card shows the command. A finished command turns dark green or dark red. Hover shows success or failure, the check, and the time. Context Tap sends those results when every group in the newest reply is done, when a group exits with a code other than 0, or when the output misses a `# expect:` check. You can type a prompt at any time. Finished results that were not sent go with that prompt. A run with no result is reported as "no done line". Nothing runs until you click Run.
