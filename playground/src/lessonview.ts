import { button, h, icon } from "./dom";
import { highlight } from "./language";
import { LESSONS, newLines } from "./lessons";
import type { Lesson } from "./lessons";

/** Text in which `code` stands between backticks. */
function prose(text: string): (string | HTMLElement)[] {
  return text.split("`").map((part, i) => (i % 2 === 1 ? h("code", {}, part) : part));
}

/** The scratchpad (null) and the lessons. */
export function showPlaces(
  nav: HTMLElement,
  current: Lesson | null,
  isSolved: (lesson: Lesson) => boolean,
  open: (lesson: Lesson | null) => void,
): void {
  const item = (lesson: Lesson | null, ...name: (Node | string | false)[]) => {
    const place = button("place-button", null, () => open(lesson));
    place.append(...name.filter((part) => part !== false));
    if (lesson === current) place.setAttribute("aria-current", "page");
    return place;
  };
  const lessons = LESSONS.map((lesson, i) =>
    h(
      "li",
      {},
      item(
        lesson,
        h("span", { class: "number" }, String(i + 1)),
        lesson.title,
        isSolved(lesson) && icon("kept"),
        isSolved(lesson) && h("span", { class: "heard" }, "complete"),
      ),
    ),
  );
  // The focus stays on the button that was pressed.
  const focused = nav.contains(document.activeElement);
  nav.replaceChildren(item(null, "Scratchpad"), h("ol", {}, ...lessons));
  const chosen = nav.querySelector<HTMLElement>("[aria-current]")!;
  if (focused) chosen.focus({ preventScroll: true });
  // On a small screen the row can be longer than the page.
  nav.scrollLeft = chosen.offsetLeft - nav.offsetLeft - (nav.clientWidth - chosen.offsetWidth) / 2;
}

export function showLesson(panel: HTMLElement, lesson: Lesson | null, solution: { shown: boolean; toggle(): void }): void {
  panel.hidden = lesson === null;
  if (!lesson) {
    panel.replaceChildren();
    return;
  }
  const toggle = button("more", solution.shown ? "Hide solution" : "Show solution", solution.toggle);
  toggle.id = "toggle-solution";
  toggle.setAttribute("aria-expanded", String(solution.shown));
  toggle.setAttribute("aria-controls", "solution");
  panel.replaceChildren(
    h("h2", { class: "heard" }, lesson.title),
    h("p", {}, ...prose(lesson.text)),
    h("p", { class: "task" }, ...prose(lesson.task)),
    toggle,
  );
}

export function showSolution(panel: HTMLElement, lesson: Lesson, use: () => void): void {
  const fresh = newLines(lesson.start, lesson.solution);
  const lines = highlight(lesson.solution).map((parts, i) =>
    h(
      "span",
      { class: fresh[i] ? "line new" : "line" },
      ...parts.map(({ text, colour }) => (colour ? h("span", { class: colour }, text) : text)),
      "\n",
    ),
  );
  panel.replaceChildren(
    button("copy", "Put it in the editor", use),
    h("p", { class: "note-line" }, "The marked lines are the ones to add."),
    h("pre", { class: "qasm" }, ...lines),
  );
}

/** What a run means for the lesson, and where to go from here. */
export function lessonNews(
  lesson: Lesson,
  solved: boolean,
  open: (lesson: Lesson | null) => void,
): HTMLElement {
  if (!solved) {
    return h(
      "p",
      { class: "news" },
      "The program is valid, but a promise of this lesson is missing or changed. Reset lesson brings it back.",
    );
  }
  const next = LESSONS[LESSONS.indexOf(lesson) + 1] ?? null;
  return h(
    "p",
    { class: "news" },
    next ? "Lesson complete. " : "That was the last lesson. ",
    button("next", next ? `Next lesson: ${next.title}` : "Try your own ideas in the scratchpad", () => open(next)),
  );
}
