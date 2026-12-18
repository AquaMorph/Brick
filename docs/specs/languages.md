# Languages

- **L1** — Every piece of text the program shows, including menus, buttons, labels, tooltips, dialogs, the status bar, and error messages (U5), is looked up by key from a translation file. No user visible text is written in the code.

- **L2** — Translation files use Project Fluent (`.ftl`), one per language, in `crates/brick-i18n/locales/` named by the language tag (for example `en-US.ftl`). They are built into the program, so it needs no files beside it.

- **L3** — English (`en-US`) is the only translation for now and is the reference: it has every key. Adding a language takes only a new translation file and one line listing it in the program. Tests check that every key the program uses is in the English file and that every translation file is valid.

- **L4** — The program uses the operating system's language when there is a translation for it, matching the language alone when there is none for the region (for example `en-GB` uses `en-US`), and English otherwise. Text a translation is missing is shown in English.

- **L5** — Plurals, and where values such as names and numbers go in a sentence, are written in the translation file, not the code, so each language follows its own grammar.

- **L6** — Log messages (B4), config files, and file and folder names (P4, P13) are not translated, so logs can be read in bug reports and a project is the same in every language. The program's name, Brick, camera names, and camera setting values as the camera names them (such as `Large` or `Bulb`, which are saved in `shot.conf`) are not translated.
