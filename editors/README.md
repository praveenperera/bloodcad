# Editor and syntax highlighting support

This directory contains syntax highlighting definitions for FerusCAD (`.fcad` and backward-compatible `.bcad` files).

## GitHub

The repository root [`.gitattributes`](../.gitattributes) maps `*.fcad` and `*.bcad` to `linguist-language=Rust` so GitHub highlights FerusCAD files cleanly out of the box.

## Shiki

[`feruscad.tmLanguage.json`](feruscad.tmLanguage.json) is a Shiki- and TextMate-compatible grammar (`scopeName: "source.feruscad"`, `fileTypes: ["fcad", "bcad"]`).

Register it with Shiki by passing the parsed JSON as a custom language:

```js
import fs from "node:fs";
import { createHighlighter } from "shiki";

const feruscad = JSON.parse(fs.readFileSync("editors/feruscad.tmLanguage.json", "utf8"));
const highlighter = await createHighlighter({
  themes: ["github-dark"],
  langs: [{ ...feruscad, name: "feruscad", aliases: ["fcad", "bcad"] }],
});
```

## Zed

[`zed/`](zed/) is a Zed language extension backed by the Tree-sitter grammar in [`tree-sitter-feruscad/`](tree-sitter-feruscad/).

To install it locally as a dev extension:

1. If you are testing from a local checkout or branch before the grammar lands on `master`, temporarily point `[grammars.feruscad]` in [`zed/extension.toml`](zed/extension.toml) at your local repository with a `file://` URL and the commit SHA you want to test:

   ```toml
   [grammars.feruscad]
   repository = "file:///path/to/feruscad"
   rev = "<commit-sha>"
   path = "editors/tree-sitter-feruscad"
   ```

2. Open Zed, run **Extensions: Install Dev Extension** from the command palette, and select the `editors/zed` directory.

Before publishing or sharing the extension against a remote repository, pin `rev` in [`zed/extension.toml`](zed/extension.toml) to the landed commit SHA on `master` that contains `editors/tree-sitter-feruscad`.

## VS Code

VS Code uses TextMate grammars directly. To wire [`feruscad.tmLanguage.json`](feruscad.tmLanguage.json) into a local VS Code extension, add the following to `package.json`:

```json
{
  "contributes": {
    "languages": [
      {
        "id": "feruscad",
        "aliases": ["FerusCAD"],
        "extensions": [".fcad", ".bcad"]
      }
    ],
    "grammars": [
      {
        "language": "feruscad",
        "scopeName": "source.feruscad",
        "path": "./feruscad.tmLanguage.json"
      }
    ]
  }
}
```

## Tree-sitter

[`tree-sitter-feruscad/`](tree-sitter-feruscad/) is a self-contained Tree-sitter grammar with pre-generated `src/` files (ABI 14), highlight/bracket/indent queries, and corpus tests.

To regenerate and run tests after changing `grammar.js`:

```sh
cd editors/tree-sitter-feruscad
tree-sitter generate --abi=14
tree-sitter test
```
