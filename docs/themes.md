# Themes

Settings > Appearance > New theme makes a theme on top of the one in use. You change its colors there.

To share a theme, or to set every color, write it as a file and choose Load a theme file:

```json
{
  "My theme": {
    "base": "black",
    "colors": { "bg-root": "#050b12", "accent": "#8fd0ff" }
  }
}
```

- Each entry is one theme. Its name is shown in the settings. A theme with the same name is replaced.
- A file with one theme can also hold only its `base` and `colors`. The theme gets the name of the file.
- `base` is `kraken` or `black`. Colors that you leave out come from it.
- A color is `#rrggbb`, or `#rrggbbaa` for a see-through one.

| Colors | Used for |
| --- | --- |
| `bg-root`, `bg-panel`*, `bg-raised` | The window, the views, menus and inputs |
| `bg-hover`, `bg-selected` | Rows under the pointer, chosen rows |
| `text-primary`*, `text-secondary`, `text-tertiary` | Main text, quieter text, hints |
| `text-danger`, `text-success`, `text-running` | Errors, success, work in progress |
| `border-default`, `border-strong`, `focus-ring` | Lines, focused fields, keyboard focus |
| `accent`, `accent-hover`, `text-on-accent` | Switches, main buttons and the text on them. With only `accent`, the others follow |
| `accent-text` | Links and small icons in the accent |
| `code-token-*` | `constant`, `string`, `comment`, `keyword`, `function`, `punctuation`, `link`, `inserted`, `deleted`, `changed` |
| `terminal-*`* | `selection`, `cursor`, and the 16 colors such as `red` and `bright-red` |

\* These cannot be see-through.
