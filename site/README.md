# feruscad.com

Static files, with no framework and no build step for the page itself. What is in this folder is what gets served.

| File | Made by |
| --- | --- |
| `index.html`, `style.css`, `app.js`, `llms.txt`, `demos/*/model.fcad` | hand |
| `demos/*/viewer.html`, `demos/*/check.txt`, `demos/*/preview.png`, `llms-full.txt` | `build.sh` |
| `fonts/` | Archivo and IBM Plex Mono, under the SIL Open Font License in `fonts/LICENSE.txt` |

## Look at it

```sh
python3 -m http.server -d site
```

Then open <http://localhost:8000>. Opening `index.html` as a file shows the page and the viewers, but a browser loads no source and no check
answers that way.

## Rebuild the demos and the docs

```sh
site/build.sh                                               # builds feruscad first, which takes some minutes
FERUSCAD_BIN=rust/target/release/feruscad site/build.sh     # with a program that is built already
```

It stops when a demo is not formatted, or fails or warns in `feruscad check --ends`. The viewers, pictures and `llms-full.txt` come out the same each
time. `check.txt` differs in its last line, which says how long the check took.

Rebuild whenever a demo, the documentation, or the CLI options change. For a new demo, make `demos/<slug>/model.fcad`, run the
script, and add a tab in `index.html` and its text in `app.js`.

## Deploy

From the root of the repository, one of these:

```sh
npx wrangler pages deploy site --project-name feruscad      # Cloudflare Pages
git subtree push --prefix site origin gh-pages              # GitHub Pages, from the branch gh-pages
```

- **Cloudflare Pages:** `npx wrangler login` once. Then add `feruscad.com` under the custom domains of the project
- **GitHub Pages:** once, choose the branch `gh-pages` and the folder `/` in the settings of the repository under Pages. For the domain,
  commit a file `site/CNAME` with the line `feruscad.com` before the push, so that a later push does not remove it. `git subtree` takes only
  what is committed

## When something is ready

- When FerusCAD 0.1.0 ships, verify each install command before removing the pre-release notes in `index.html`, `llms.txt`, and
  `rust/docs/install.md`. Rebuild `llms-full.txt` after updating the installation guide.
- **The demo video:** replace the `iframe` at `HERO SLOT` in `index.html`. The comment there has the tag
- If the Rust workspace moves to the repository root, update the links and paths in the site source, then run `build.sh`.
