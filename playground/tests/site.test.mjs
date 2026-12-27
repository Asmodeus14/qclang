// The whole site in a real browser, as GitHub Pages serves it: the home page, the documentation and
// the playground. node website/scripts/build-site.mjs makes it, and npm run test:site tests it.
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import test, { after, before } from "node:test";
import { deflateRawSync } from "node:zlib";
import * as playwright from "playwright-core";
import { serve } from "./serve.mjs";

const SITE = new URL("../../_site/", import.meta.url);
const read = (name) => readFileSync(new URL(`../../${name}`, import.meta.url), "utf8").replaceAll("\r\n", "\n");
const code = (source) => `code=${deflateRawSync(Buffer.from(source)).toString("base64url")}`;
const MINE = "fn main() -> int {\n    qubit mine = |0>;\n    return 0;\n}\n";

const name = process.env.BROWSER ?? "chrome";
const chromium = !["firefox", "webkit"].includes(name);
let browser;
let server;
let home;

before(async () => {
  assert.ok(existsSync(SITE), "make the site first: node website/scripts/build-site.mjs");
  server = await serve(SITE, "/qclang/");
  home = server.page;
  browser = await (chromium ? playwright.chromium.launch({ channel: name }) : playwright[name].launch());
});
after(async () => {
  await browser?.close();
  server?.stop();
});

/** Any error, any missing file and any contact with another site fails the test. */
async function visit(address, body, { missing = false, ...options } = {}) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, ...options });
  context.setDefaultTimeout(20_000);
  const page = await context.newPage();
  const requests = [];
  const wrong = [];
  page.on("pageerror", (error) => wrong.push(`error: ${error.message}`));
  page.on("console", (message) => {
    if (["error", "warning"].includes(message.type())) wrong.push(`console: ${message.text()}`);
  });
  page.on("request", (request) => {
    requests.push(request.url());
    if (!request.url().startsWith(home) && !request.url().startsWith("data:")) wrong.push(`request: ${request.url()}`);
  });
  page.on("response", (response) => {
    if (response.status() >= 400) wrong.push(`${response.status()}: ${response.url()}`);
  });
  try {
    const response = await page.goto(address);
    await body(page, { requests, response });
    if (!missing) assert.deepEqual(wrong, []);
  } finally {
    await context.close();
  }
}

/** Waits until the playground has run its program. */
async function program(page) {
  await page.waitForFunction(() => document.querySelector("#heard")?.textContent);
  return (await page.locator(".cm-line").allTextContents()).join("\n");
}
const follow = async (page, link, address) => {
  await page.click(link);
  await page.waitForURL(address);
};
const theme = (page) => page.evaluate(() => [document.documentElement.dataset.theme, getComputedStyle(document.body).backgroundColor]);
const LIGHT = ["light", "rgb(250, 250, 250)"];
const DARK = ["dark", "rgb(17, 24, 39)"];

test("the site", { concurrency: 4, timeout: 120_000 }, async (t) => {
  const it = (title, body) => t.test(title, body);
  await Promise.all([
    it("starts with a small page that shows the example of the README", () =>
      visit(home, async (page, { requests }) => {
        await page.waitForLoadState("networkidle");
        assert.match(await page.textContent("h1"), /checks what your code promises/);
        const readme = read("README.md");
        for (const [place, language] of [[".program", "rust"], [".output", "text"]]) {
          const block = readme.split(`\`\`\`${language}\n`)[1].split("\n```")[0];
          assert.equal(await page.textContent(place), block);
        }
        // Itself, the icon and two fonts: no compiler and no editor.
        const files = requests.map((url) => url.slice(home.length)).filter((file) => file && !file.endsWith(".svg"));
        assert.equal(files.length, 2, files.join(", "));
        assert.ok(files.every((file) => file.endsWith(".woff2")), files.join(", "));
        const meta = (name) => page.getAttribute(`meta[name="${name}"], meta[property="${name}"]`, "content");
        assert.ok((await meta("description")).length > 50);
        assert.ok(await meta("og:title"));
        assert.equal(await meta("og:url"), "https://asmodeus14.github.io/qclang/");
        assert.equal(await page.getAttribute("link[rel=canonical]", "href"), "https://asmodeus14.github.io/qclang/");
        assert.deepEqual(await page.locator(".bar nav a").allTextContents(), ["Benchmarks", "PyPI", "GitHub"]);
      })),

    it("leads to the documentation and the playground, and their logos lead back", () =>
      visit(home, async (page) => {
        await follow(page, ".start a:text-is('Docs')", `${home}docs/`);
        assert.equal(await page.textContent("h1"), "QCLang documentation");
        // On the site it has its full address, so that it also works in `npm run dev`.
        const playground = page.locator("header a:text-is('Playground')");
        assert.equal(await playground.getAttribute("href"), "https://asmodeus14.github.io/qclang/playground/");
        await follow(page, "header .site-title", home);
        await follow(page, ".start a:text-is('Playground')", `${home}playground/`);
        assert.match(await program(page), /fn bell/);
        assert.equal(await page.textContent(".verdict"), "All 3 promises kept");
        await follow(page, "header a:text-is('Docs')", `${home}docs/`);
        await page.goBack();
        await follow(page, ".name a", home);
      })),

    it("is light until someone chooses dark, also in the documentation", () =>
      visit(
        home,
        async (page) => {
          assert.deepEqual(await theme(page), LIGHT);
          await page.click(".theme");
          assert.deepEqual(await theme(page), DARK);
          assert.equal(await page.getAttribute(".theme", "aria-pressed"), "true");
          await page.reload();
          assert.deepEqual(await theme(page), DARK);
          await follow(page, ".start a:text-is('Docs')", `${home}docs/`);
          assert.deepEqual(await theme(page), DARK);
          await page.click("header theme-switch button");
          await page.goto(home);
          assert.deepEqual(await theme(page), LIGHT);
        },
        { colorScheme: "dark" },
      )),

    it("forwards old links to the playground without showing the home page", async () => {
      const links = {
        [`#${code(MINE)}`]: /qubit mine/,
        "#lesson=entanglement": /Connect a and b here/,
        [`#lesson=grover&${code(MINE)}`]: /qubit mine/,
        [`?from=somewhere#${code(MINE)}`]: /qubit mine/,
        [`index.html#${code(MINE)}`]: /qubit mine/,
        "#code=broken!": /fn bell/,
      };
      for (const [link, expected] of Object.entries(links)) {
        await visit("about:blank", async (page) => {
          const seen = [];
          await page.exposeFunction("seen", (text) => seen.push(text));
          await page.addInitScript(() => {
            requestAnimationFrame(function frame() {
              const title = document.querySelector("h1");
              if (!location.pathname.includes("/playground/") && title?.getClientRects().length) globalThis.seen(title.textContent);
              requestAnimationFrame(frame);
            });
          });
          await page.goto(home + link).catch((error) => {
            // The first page never finishes loading. Some browsers call that an error.
            if (!/interrupted|ERR_ABORTED/.test(error.message)) throw error;
          });
          await page.waitForURL((url) => url.pathname === "/qclang/playground/");
          assert.match(await program(page), expected, link);
          assert.deepEqual(seen, [], link);
          if (!link.includes("broken")) assert.equal(page.url(), `${home}playground/${link.replace("index.html", "")}`);
          else assert.match(await page.textContent("#notice"), /damaged or incomplete/);
        });
      }
    }),

    it("forwards an old link that is opened in a tab with the home page", () =>
      visit(home, async (page) => {
        await page.evaluate((hash) => (location.hash = hash), "something-else");
        assert.equal(await page.isVisible("h1"), true);
        await page.evaluate((hash) => (location.hash = hash), code(MINE));
        await page.waitForURL((url) => url.pathname === "/qclang/playground/");
        assert.match(await program(page), /qubit mine/);
        await page.goBack();
        await page.waitForURL((url) => url.pathname === "/qclang/");
        assert.equal(await page.isVisible("h1"), true);
      })),

    it("copies links with the new address of the playground", () =>
      visit(
        `${home}playground/#${code(MINE)}`,
        async (page) => {
          await program(page);
          await page.click("#share");
          await page.waitForFunction(() => document.querySelector("#share").textContent === "Copied");
          const link = chromium ? await page.evaluate(() => navigator.clipboard.readText()) : page.url();
          assert.ok(link.startsWith(`${home}playground/#code=`), link);
          await page.click("text=Entanglement");
          await page.waitForURL(`${home}playground/#lesson=entanglement`);
        },
        chromium ? { permissions: ["clipboard-read", "clipboard-write"] } : {},
      )),

    it("still has the programs that visitors wrote at the old address", () =>
      visit(home, async (page) => {
        // The name must stay the same: it is in the browsers of everyone who has used the page.
        await page.evaluate((mine) => localStorage.setItem("qclang-playground/draft/scratchpad", mine), MINE);
        await page.goto(`${home}playground/`);
        assert.match(await program(page), /qubit mine/);
      })),

    it("shows the same page for every address that does not exist", async () => {
      for (const path of ["nothing", "nothing/here/", "docs/nothing", "docs/language/nothing/", "playground/nothing", "playground/nothing/"]) {
        await visit(home + path, async (page, { response }) => {
          assert.equal(response.status(), 404, path);
          assert.match(await page.textContent("main"), /Page not found/, path);
          assert.deepEqual(await theme(page), LIGHT, path);
          await follow(page, "header .site-title", home);
        }, { missing: true });
      }
    }),

    it("fits a small screen", () =>
      visit(
        home,
        async (page) => {
          const [content, screen] = await page.evaluate(() => [document.documentElement.scrollWidth, innerWidth]);
          assert.equal(content, screen, "no sideways scrolling");
        },
        { viewport: { width: 320, height: 700 } },
      )),

    it("can be read without JavaScript", () =>
      visit(
        home,
        async (page) => {
          assert.equal(await page.isVisible("h1"), true);
          assert.equal(await page.isVisible(".theme"), false);
        },
        { javaScriptEnabled: false },
      )),
  ]);
});
