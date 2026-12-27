// Code in the colours of the playground: reserved words are bold, gates and qubit states blue. Only
// `given` and `expect` have the accent colour of the site.
const theme = (name, type, { ink, paper, comment, quantum, accent }) => ({
  name,
  type,
  colors: { "editor.background": paper, "editor.foreground": ink },
  settings: [
    { settings: { foreground: ink, background: paper } },
    { scope: ["comment", "punctuation.definition.comment"], settings: { foreground: comment } },
    { scope: ["keyword.control", "storage", "support.type"], settings: { foreground: ink, fontStyle: "bold" } },
    { scope: ["constant.other.ket", "support.function.gate"], settings: { foreground: quantum } },
    { scope: ["keyword.other.promise"], settings: { foreground: accent, fontStyle: "bold" } },
  ],
});

export default [
  theme("qclang-light", "light", {
    ink: "#111827",
    paper: "#ffffff",
    comment: "#5b6472",
    quantum: "#1f5fd6",
    accent: "#b91c1c",
  }),
  theme("qclang-dark", "dark", {
    ink: "#f3f4f6",
    paper: "#0b1220",
    comment: "#9ca3af",
    quantum: "#8ab4ff",
    accent: "#f87171",
  }),
];
