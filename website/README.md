# Website

The [home page](https://asmodeus14.github.io/qclang/) of QCLang and its [documentation](https://asmodeus14.github.io/qclang/docs/), made with [Astro Starlight](https://starlight.astro.build/).

## Documentation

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

* **A new page** also needs a line in the menu, in `astro.config.mjs`. What search engines show for it is in `src/search-results.mjs`; without a line there, it is the heading and the first sentences.
* **Code blocks** that start with ` ```rust ` are QCLang: GitHub does not know the language, and Rust colours look nearly right there. Write real Rust as ` ```rs `.
* **A new keyword or gate** also belongs in `src/grammars/qc.json`. `npm test` compares the list with the compiler.

## Home page

`home/index.html` is one file with its styles. The program and the error on it are the first two blocks of the main [README](../README.md), which `cargo test` compares with the compiler. It uses the fonts and colours of the documentation, and shares its choice of light or dark.

The playground was at the address of the home page until December 2026. A script at the top forwards old links to its lessons and programs.

## The whole site

| Address | Made from |
|---|---|
| `/qclang/` | `home/index.html` |
| `/qclang/docs/` | `docs/` |
| `/qclang/playground/` | [`playground/`](../playground/README.md) |

After `npm run build` here and in `playground/`:

```bash
npm run site                         # puts all three into _site/ at the top of the repository
node scripts/check-site.mjs ../_site
cd ../playground && npm run test:site
```

`npm run site` also moves the sitemap from `docs/` to https://asmodeus14.github.io/qclang/sitemap-index.xml, because a sitemap may only list addresses below its own folder.

`check-site.mjs` follows every link, and checks that each page of the documentation is in the menu and in the search index. Every page has to name its own address as canonical, and the sitemap has to list exactly these addresses. With `--external` it also asks the other sites. The last command opens the site in Chrome. CI and the deployment do the same.
