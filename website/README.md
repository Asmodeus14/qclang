# Documentation site

The pages at <https://asmodeus14.github.io/qclang/docs/>, made with [Astro Starlight](https://starlight.astro.build/).

**Edit the pages in [`docs/`](../docs).** They are the only source. Before every build, `scripts/sync-docs.mjs` copies them here: it takes the title and the description from the text, turns links into addresses of the site or of the repository, and marks code blocks as QCLang. The copies are not in git.

It needs Node 22.23.4 or newer:

```bash
cd website
npm ci
npm run dev        # http://localhost:4321/qclang/docs/
npm test           # links, titles and the colours of QCLang code
npm run build      # into website/dist/
```

`npm run dev` copies the pages once, when it starts. `npm run sync` in a second terminal copies them again.

* **A new page** also needs a line in the menu, in `astro.config.mjs`.
* **Code blocks** that start with ` ```rust ` are QCLang: GitHub does not know the language, and Rust colours look nearly right there. Write real Rust as ` ```rs `.
* **A new keyword or gate** also belongs in `src/grammars/qc.json`. `npm test` compares the list with the compiler.

CI and the deployment put the [playground](../playground/README.md) and these pages into one folder, `_site/`. `scripts/check-site.mjs` then follows every link in it, and checks that each page is in the menu and in the search index. With `--external` it also asks the other sites.
