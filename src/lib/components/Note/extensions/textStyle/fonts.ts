export interface FontFaceFile {
  url: string;
  weight: string;
  style: "normal" | "italic";
  unicodeRange: string;
}

export interface FontEntry {
  id: string;
  label: string;
  family: string;
  stack: string;
  licence: string;
  licenceFile: string;
  declaredInStylesheet?: boolean;
  faces: readonly FontFaceFile[];
}

const LATIN_RANGE =
  "U+0000-00FF, U+0131, U+0152-0153, U+02BB-02BC, U+02C6, U+02DA, U+02DC, U+0304, U+0308, U+0329, U+2000-206F, U+20AC, U+2122, U+2191, U+2193, U+2212, U+2215, U+FEFF, U+FFFD";

const LATIN_EXTENDED_RANGE =
  "U+0100-02BA, U+02BD-02C5, U+02C7-02CC, U+02CE-02D7, U+02DD-02FF, U+0304, U+0308, U+0329, U+1D00-1DBF, U+1E00-1E9F, U+1EF2-1EFF, U+2020, U+20A0-20AB, U+20AD-20C0, U+2113, U+2C60-2C7F, U+A720-A7FF";

function variableFaces(file: string, weight: string): FontFaceFile[] {
  return [
    {
      url: `/fonts/${file}-latin-ext-wght-normal.woff2`,
      weight,
      style: "normal",
      unicodeRange: LATIN_EXTENDED_RANGE,
    },
    {
      url: `/fonts/${file}-latin-wght-normal.woff2`,
      weight,
      style: "normal",
      unicodeRange: LATIN_RANGE,
    },
  ];
}

function staticFaces(
  file: string,
  styles: readonly { weight: string; style: "normal" | "italic" }[],
): FontFaceFile[] {
  return styles.flatMap(({ weight, style }) => {
    const suffix = style === "italic" ? `${weight}-italic` : weight;
    return [
      {
        url: `/fonts/${file}-${suffix}-latin-ext.woff2`,
        weight,
        style,
        unicodeRange: LATIN_EXTENDED_RANGE,
      },
      {
        url: `/fonts/${file}-${suffix}-latin.woff2`,
        weight,
        style,
        unicodeRange: LATIN_RANGE,
      },
    ];
  });
}

const REGULAR_ITALIC_BOLD = [
  { weight: "400", style: "normal" },
  { weight: "400", style: "italic" },
  { weight: "700", style: "normal" },
] as const;

export const FONTS: readonly FontEntry[] = [
  {
    id: "sans",
    label: "Sans",
    family: "Inter",
    stack: '"Inter", system-ui, -apple-system, "Segoe UI", sans-serif',
    licence: "SIL Open Font License 1.1",
    licenceFile: "/fonts/OFL-inter.txt",
    faces: variableFaces("inter", "100 900"),
  },
  {
    id: "serif",
    label: "Spectral",
    family: "Spectral",
    stack: '"Spectral", Georgia, "Times New Roman", serif',
    licence: "SIL Open Font License 1.1",
    licenceFile: "/fonts/OFL-spectral.txt",
    declaredInStylesheet: true,
    faces: [],
  },
  {
    id: "mono",
    label: "Mono",
    family: "JetBrains Mono",
    stack: '"JetBrains Mono", "SF Mono", ui-monospace, Menlo, monospace',
    licence: "SIL Open Font License 1.1",
    licenceFile: "/fonts/OFL-jetbrains-mono.txt",
    faces: variableFaces("jetbrains-mono", "100 800"),
  },
  {
    id: "fraunces",
    label: "Fraunces",
    family: "Fraunces",
    stack: '"Fraunces", Georgia, "Times New Roman", serif',
    licence: "SIL Open Font License 1.1",
    licenceFile: "/fonts/OFL-fraunces.txt",
    faces: staticFaces("fraunces", REGULAR_ITALIC_BOLD),
  },
  {
    id: "bitter",
    label: "Bitter",
    family: "Bitter",
    stack: '"Bitter", Georgia, "Times New Roman", serif',
    licence: "SIL Open Font License 1.1",
    licenceFile: "/fonts/OFL-bitter.txt",
    faces: staticFaces("bitter", REGULAR_ITALIC_BOLD),
  },
  {
    id: "atkinson",
    label: "Atkinson Hyperlegible",
    family: "Atkinson Hyperlegible",
    stack:
      '"Atkinson Hyperlegible", system-ui, -apple-system, "Segoe UI", sans-serif',
    licence: "SIL Open Font License 1.1",
    licenceFile: "/fonts/OFL-atkinson-hyperlegible.txt",
    faces: staticFaces("atkinson-hyperlegible", REGULAR_ITALIC_BOLD),
  },
];

export const SYSTEM_FONT_STACK =
  "system-ui, -apple-system, 'Segoe UI', sans-serif";

export function fontById(id: string | null | undefined): FontEntry | null {
  return FONTS.find(font => font.id === id) ?? null;
}

export function fontByStack(
  stack: string | null | undefined,
): FontEntry | null {
  return FONTS.find(font => font.stack === stack) ?? null;
}

export function bundledFontFiles(): string[] {
  return FONTS.flatMap(font => [
    font.licenceFile,
    ...font.faces.map(face => face.url),
  ]);
}

let installed = false;

export function installBundledFonts(): void {
  if (installed || typeof document === "undefined" || !document.fonts) return;
  installed = true;
  for (const font of FONTS) {
    for (const face of font.faces) {
      document.fonts.add(
        new FontFace(font.family, `url(${face.url}) format("woff2")`, {
          weight: face.weight,
          style: face.style,
          unicodeRange: face.unicodeRange,
          display: "swap",
        }),
      );
    }
  }
}
