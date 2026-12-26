// The five lessons. Their programs are in lessons/, where compiler/tests/lessons.rs checks them too.
import deutschJozsaSolution from "./lessons/deutsch-jozsa/solution.qc?raw";
import deutschJozsaStart from "./lessons/deutsch-jozsa/start.qc?raw";
import entanglementSolution from "./lessons/entanglement/solution.qc?raw";
import entanglementStart from "./lessons/entanglement/start.qc?raw";
import groverSolution from "./lessons/grover/solution.qc?raw";
import groverStart from "./lessons/grover/start.qc?raw";
import oneQubitSolution from "./lessons/one-qubit/solution.qc?raw";
import oneQubitStart from "./lessons/one-qubit/start.qc?raw";
import teleportationSolution from "./lessons/teleportation/solution.qc?raw";
import teleportationStart from "./lessons/teleportation/start.qc?raw";

export interface Lesson {
  /** Its name in links. */
  id: string;
  title: string;
  /** With `code` between backticks. Together with the task at most 8 lines on a normal screen. */
  text: string;
  task: string;
  start: string;
  solution: string;
}

/** The compiler sees the same line ends on every system. */
export const clean = (source: string) => source.replace(/\r\n?/g, "\n");

export const LESSONS: Lesson[] = [
  {
    id: "one-qubit",
    title: "One qubit",
    text:
      "A qubit starts as `|0>`, and `X` turns that into `|1>`. `H` makes a superposition: 0 and 1 at once, " +
      "each with a probability of 50%. The sign between the two parts is called the phase, and `Z` changes it. " +
      "Percentages do not show a phase, but it decides what later gates do. You can see it on the dials.",
    task: "Add one gate to each function until every promise is kept.",
    start: oneQubitStart,
    solution: oneQubitSolution,
  },
  {
    id: "entanglement",
    title: "Entanglement",
    text:
      "`H(a)` puts `a` into a superposition, while `b` is still 0. `CNOT(a, b)` then flips `b` if `a` is 1, so " +
      "both are 0 or both are 1. Neither has a value of its own until you measure one of them. Such qubits are " +
      "entangled, and this pair is called a Bell pair.",
    task: "Complete `equal`. Then build `opposite`, where the two results always differ.",
    start: entanglementStart,
    solution: entanglementSolution,
  },
  {
    id: "teleportation",
    title: "Teleportation",
    text:
      "Alice wants to send the state of `msg` to Bob. She cannot copy it, and measuring it would only give 0 or 1. " +
      "But they share a Bell pair. She measures `msg` together with her half and sends Bob the two results: " +
      "`m2` says if his half is flipped, `m1` if its sign is wrong. " +
      "`given any` checks every possible message at once, also superpositions.",
    task: "Correct Bob's qubit. Try the line that is already there first. Which promise is still broken?",
    start: teleportationStart,
    solution: teleportationSolution,
  },
  {
    id: "deutsch-jozsa",
    title: "Deutsch-Jozsa",
    text:
      "`ask` hides a function f(x, y). It is either constant, or 1 for exactly half of the inputs. Which one? " +
      "Trying the inputs can take three questions, but here one is enough. `H` on `x` and `y` asks about all four " +
      "inputs at once. If `out` is `|0> - |1>`, every answer 1 becomes a minus sign, and `H` turns the signs " +
      "into a result.",
    task: "Add the `H` gates that are missing in steps 1 and 3.",
    start: deutschJozsaStart,
    solution: deutschJozsaSolution,
  },
  {
    id: "grover",
    title: "Grover",
    text:
      "One of four items is the right one. Trying them can take three questions, Grover's search takes one. " +
      "`mark` changes the sign of the right item, `11`, and `mirror` mirrors all amplitudes at their average: only " +
      "the marked one is left. `CNOT` flips a bit, but with `H` on `b` before and after it, it flips a sign. " +
      "`mirror` needs the same for `00`, so it calls `mark` between `X` gates on both qubits.",
    task: "Repair `mark`, then `mirror`.",
    start: groverStart,
    solution: groverSolution,
  },
].map((lesson) => ({ ...lesson, start: clean(lesson.start), solution: clean(lesson.solution) }));

/** Spaces and new lines do not change a promise. */
const oneLine = (text: string) => text.trim().replace(/\s+/g, " ");

/** The promises of a lesson. Each one is on a line of its own there. */
export function promisesOf(source: string): string[] {
  return source
    .split("\n")
    .map(oneLine)
    .filter((line) => /^(given|expect) /.test(line));
}

/** Whether all promises of the lesson are there and kept. Without this, deleting them would do. */
export function solves(lesson: Lesson, check: { ok: boolean; promises: { status: string; text: string }[] }): boolean {
  const kept = check.promises.filter((promise) => promise.status === "kept").map((promise) => oneLine(promise.text));
  return (
    check.ok &&
    promisesOf(lesson.start).every((text) => {
      const at = kept.indexOf(text);
      if (at >= 0) kept.splice(at, 1);
      return at >= 0;
    })
  );
}

/** For each line of `after`, whether it is new compared with `before`. */
export function newLines(before: string, after: string): boolean[] {
  const [a, b] = [before.split("\n"), after.split("\n")];
  // common[i][j]: how many lines a[i..] and b[j..] have in common, in the same order.
  const common = Array.from({ length: a.length + 1 }, () => new Array<number>(b.length + 1).fill(0));
  for (let i = a.length - 1; i >= 0; i--) {
    for (let j = b.length - 1; j >= 0; j--) {
      common[i]![j] = a[i] === b[j] ? common[i + 1]![j + 1]! + 1 : Math.max(common[i + 1]![j]!, common[i]![j + 1]!);
    }
  }
  const fresh = new Array<boolean>(b.length).fill(true);
  for (let i = 0, j = 0; i < a.length && j < b.length; ) {
    if (a[i] === b[j]) {
      fresh[j] = false;
      i++;
      j++;
    } else if (common[i + 1]![j]! >= common[i]![j + 1]!) i++;
    else j++;
  }
  return fresh;
}
