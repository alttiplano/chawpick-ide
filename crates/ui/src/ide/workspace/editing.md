# Line editing in the workspace

Notes already implements two operations that could be shared with the future
workspace editor. See [the text edits](../../../../features/toolbox/mini_apps/notes/src/markdown/tasks.rs)
and [the editor integration](../../../../features/toolbox/mini_apps/notes/src/ui/editor.rs).

| Shortcut in Notes | Operation |
| --- | --- |
| Ctrl+Enter | Insert a blank line after the logical line and move the caret to its start. |
| Ctrl+Backspace or Ctrl+Delete | Delete the caret's logical line, including its line break. On the last line remove the preceding break instead. |

Keep these bindings local to the focused editor. Name fields, dialogs, search
and terminals have their own editing behavior. Wrapped rows belong to one line.

When the workspace has an editable buffer, share the line operations and tests
through a UI-independent module. Keep keyboard routing, undo, scrolling and
selection in each editor. Convert character positions to UTF-8 byte offsets at
the buffer boundary and cover Unicode, empty lines and CRLF in tests. Markdown
formatting and task continuation belong to Notes.
