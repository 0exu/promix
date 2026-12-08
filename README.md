> promix

- If I get a chance to build the editor then the plan should look like this.

> The tech stack for promix editor
> Only Rust ( Pure Rust )

> Recnet & first builds

1. ~~Line numbers~~
2. ~~One status bar~~
3. Eazy contorl/keymap 
4. ~~Auto pairs and auto intedent for (), {}, [], "", ''~~
5. ~~Clock on status bar~~
6. ~~TUI~~
7. ~~copy, paste, undo, redo~~
8. ~~select all~~
9. ~~Minimal theme~~
10. ~~fzf like file opener~~
11. ~~Ctrl +n for new file~~
12. ~~ctrl + o for nucleo~~

- We gonna provide the binary and source code both. 
- Setup Steps be like

```bash
git clone https://github.com/0exu/promix.git
```

> Run dev version for testing

```bash
cd promix/code-part/ 
```

> This is for debug & test build

```bash
cargo build --offline
```

> This is for release build
```bash
cargo build --release --offline
```
---
 
> Future implementations

1. Autosuggestion
2. Custom themeing
3. Session holder
4. Fuzzy finder, regex finder
5. Tree sitter

---

> Phase going on

[ ] Find & replace, syntax highlighting, lsp support.

[x] `Nucleo` support for fzf like file opening and `ctrl +o` for that keybinding and `ctrl + n` for creating new files in working folder. 

[x] Auto indent added `(), [], {}, '', ""`, This will now be autocomplete and auto tab will be there for coding languages.

[x] Line limitation removed using `Ropey` backend, enhanced mouse click and tab, (jusr powered up and boost performance).

[x] Bug fix of windows terminal and alacritty ui issue

[x] One 12 hour clock added to right corner of status bar

[x] Undo history fixed, UI polishment and auto expiring status messages

[x] Jumpt to specific line & copy, paste bug without clipboard fix

[x] cursor selection fix  

[x] Help Section update, scrolling fix (vertical & horizontal) 

[x] Copy, paste to & from clipboard

[x] Select all, cursor movement

[x] Line number and status bar added

[x] Basic Editing functions 

[x] Ratatui frame added

[x] os check

---
[x] Open for contribution. Only one rule is there don't use AI to push or write your code. 
