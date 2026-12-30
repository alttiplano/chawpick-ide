# Line editing in the workspace

Notes and CODE share line insertion through `app-lines`. See [the text edits](../../../../features/toolbox/mini_apps/notes/src/markdown/tasks.rs)
and [the editor integration](../../../../features/toolbox/mini_apps/notes/src/ui/editor.rs).

| Shortcut in CODE | Operation |
| --- | --- |
| Ctrl+Enter | Insert a blank line after the logical line and move the caret to its start. |
| Ctrl+Backspace (⌘+Forward Delete on macOS) | Delete the caret's logical line, including its line break. On the last line remove the preceding break instead. |

Ctrl+Delete (⌘+Delete on macOS) closes the project, including while editing code
or a filename. Shift+Alt+R restarts the IDE with or without a project open.
Finish editing a filename first. Use Refresh in the Explorer menu to reload the tree.

Keep the line editing bindings local to the focused editor. Name fields, dialogs, search
and terminals have their own editing behavior. Wrapped rows belong to one line.

Notes retains its word deletion shortcuts. Keep keyboard routing, undo, scrolling and
selection in each editor. Convert character positions to UTF-8 byte offsets at
the buffer boundary and cover Unicode, empty lines and CRLF in tests. Markdown
formatting and task continuation belong to Notes.
