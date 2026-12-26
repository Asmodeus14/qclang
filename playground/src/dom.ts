type Child = Node | string | null | false;

/** An element. Text always goes in as text, never as HTML. */
export function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  attributes: Record<string, string>,
  ...children: Child[]
): HTMLElementTagNameMap[K] {
  const element = document.createElement(tag);
  for (const [name, value] of Object.entries(attributes)) element.setAttribute(name, value);
  element.append(...children.filter((child) => child !== null && child !== false));
  return element;
}

export function button(name: string, text: Child, click: () => void): HTMLButtonElement {
  const element = h("button", { type: "button", class: name }, text);
  element.addEventListener("click", click);
  return element;
}

function drawing(size: number, shapes: string[], attributes: Record<string, string>): SVGSVGElement {
  const make = (tag: string) => document.createElementNS("http://www.w3.org/2000/svg", tag);
  const svg = make("svg") as SVGSVGElement;
  svg.setAttribute("viewBox", `0 0 ${size} ${size}`);
  svg.setAttribute("width", String(size));
  svg.setAttribute("height", String(size));
  for (const [name, value] of Object.entries(attributes)) svg.setAttribute(name, value);
  for (const shape of shapes) {
    const path = make("path");
    path.setAttribute("d", shape);
    svg.append(path);
  }
  return svg;
}

export type Status = "kept" | "broken" | "skipped" | "invalid" | "error" | "warning";

const MARKS: Record<Status, string> = {
  kept: "M4 8.5 7 11.5 12 5",
  broken: "M4.5 4.5 11.5 11.5M11.5 4.5 4.5 11.5",
  skipped: "M4 8H12",
  invalid: "M8 3.5V9M8 12V12.2",
  error: "M8 3.5V9M8 12V12.2",
  warning: "M8 3.5V9M8 12V12.2",
};

/** Each status has a shape of its own, because colour alone does not reach everyone. */
export function icon(status: Status): SVGSVGElement {
  return drawing(16, [MARKS[status]], { class: `icon ${status}`, "aria-hidden": "true" });
}

/** A dial that points to the angle of an amplitude: 0° to the right, 90° up, like in maths. */
export function dial(degrees: number): SVGSVGElement {
  const angle = (degrees * Math.PI) / 180;
  const [x, y] = [11 + 8 * Math.cos(angle), 11 - 8 * Math.sin(angle)];
  const ring = "M20 11A9 9 0 1 1 2 11 9 9 0 1 1 20 11";
  const svg = drawing(22, [ring, `M11 11 ${x.toFixed(2)} ${y.toFixed(2)}`], { class: "dial", role: "img" });
  const title = document.createElementNS("http://www.w3.org/2000/svg", "title");
  title.textContent = `Phase ${degrees}°`;
  svg.prepend(title);
  return svg;
}
