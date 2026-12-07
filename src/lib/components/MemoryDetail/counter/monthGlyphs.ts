export interface MonthGlyph {
  shapes: string[];
  details: string[];
  strokes: string[];
}

type Point = readonly [number, number];

const rounded = (value: number) => Math.round(value * 100) / 100;

function polar(cx: number, cy: number, radius: number, degrees: number): Point {
  const radians = (degrees * Math.PI) / 180;
  return [
    rounded(cx + radius * Math.sin(radians)),
    rounded(cy - radius * Math.cos(radians)),
  ];
}

const at = ([x, y]: Point) => `${x} ${y}`;

function mirror(path: string): string {
  return path.replace(
    /([MLCQ])([^MLCQZ]*)/g,
    (_, command: string, args: string) => {
      const numbers = args.match(/-?\d*\.?\d+/g) ?? [];
      const flipped = numbers.map((value, index) =>
        index % 2 === 0 ? rounded(48 - Number(value)) : value,
      );
      return `${command}${flipped.join(" ")}`;
    },
  );
}

function circle(cx: number, cy: number, radius: number): string {
  return `M${cx - radius} ${cy}a${radius} ${radius} 0 1 0 ${radius * 2} 0a${radius} ${radius} 0 1 0 ${-radius * 2} 0Z`;
}

function mirrored(points: Point[]): Point[] {
  return points.map(([x, y]) => [48 - x, y] as const);
}

function polygon(points: Point[]): string {
  return `M${points.map(at).join("L")}Z`;
}

function blossom(cx: number, cy: number, radius: number, rotation: number) {
  const segments: string[] = [];
  for (let petal = 0; petal < 5; petal++) {
    const angle = rotation + petal * 72;
    if (petal === 0) {
      segments.push(`M${at(polar(cx, cy, radius * 0.22, angle - 36))}`);
    }
    segments.push(
      `C${at(polar(cx, cy, radius * 1.3, angle - 34))} ${at(polar(cx, cy, radius * 1.15, angle - 9))} ${at(polar(cx, cy, radius * 0.76, angle))}`,
      `C${at(polar(cx, cy, radius * 1.15, angle + 9))} ${at(polar(cx, cy, radius * 1.3, angle + 34))} ${at(polar(cx, cy, radius * 0.22, angle + 36))}`,
    );
  }
  return `${segments.join("")}Z`;
}

function sunflowerPetals(cx: number, cy: number, valley: number, tip: number) {
  const count = 12;
  const control = tip * 2 - valley * Math.cos(Math.PI / count);
  const segments: string[] = [`M${at(polar(cx, cy, valley, -15))}`];
  for (let petal = 0; petal < count; petal++) {
    const angle = petal * 30;
    segments.push(
      `Q${at(polar(cx, cy, control, angle))} ${at(polar(cx, cy, valley, angle + 15))}`,
    );
  }
  return `${segments.join("")}Z`;
}

function snowflake(cx: number, cy: number, radius: number): string[] {
  const lines: string[] = [];
  for (let arm = 0; arm < 6; arm++) {
    const angle = arm * 60;
    lines.push(
      `M${at(polar(cx, cy, radius * 0.1, angle))}L${at(polar(cx, cy, radius, angle))}`,
    );
    for (const [along, length] of [
      [0.46, 0.3],
      [0.74, 0.22],
    ]) {
      const base = polar(cx, cy, radius * along, angle);
      for (const side of [-1, 1]) {
        const [bx, by] = base;
        const [tx, ty] = polar(bx, by, radius * length, angle + side * 55);
        lines.push(`M${bx} ${by}L${tx} ${ty}`);
      }
    }
  }
  return lines;
}

function coneScales(): string[] {
  const scaleWidth = 5.2;
  const rows: Array<[number, number]> = [
    [12, 2],
    [17.3, 3],
    [22.6, 4],
    [28, 5],
    [33.4, 4],
    [38.8, 3],
  ];
  return rows.map(([y, scallops]) => {
    const left = 24 - (scallops * scaleWidth) / 2;
    const segments = [`M${rounded(left)} ${y}`];
    for (let scallop = 0; scallop < scallops; scallop++) {
      const from = left + scallop * scaleWidth;
      segments.push(
        `Q${rounded(from + scaleWidth / 2)} ${y + 8} ${rounded(from + scaleWidth)} ${y}`,
      );
    }
    return segments.join("");
  });
}

const maple: Point[] = [
  [24, 3],
  [27.5, 10],
  [30.5, 8.5],
  [31.2, 16.5],
  [36.5, 13.5],
  [35.5, 21],
  [44, 20.5],
  [38.5, 28],
  [41, 31],
  [31, 35],
  [32, 38.5],
  [24, 36],
];

const teardrop = (x: number, y: number) =>
  `M${x} ${y}C${x + 2.2} ${y + 2.8} ${x + 2.2} ${y + 5.2} ${x} ${y + 5.2}C${x - 2.2} ${y + 5.2} ${x - 2.2} ${y + 2.8} ${x} ${y}Z`;

export const MONTH_GLYPHS: readonly MonthGlyph[] = [
  {
    shapes: [
      circle(26, 5.6, 2),
      circle(11.5, 13, 2),
      circle(34.5, 9.5, 2),
      circle(38.5, 22.5, 2),
      circle(8, 25.5, 2),
    ],
    details: [],
    strokes: [
      "M12 45C15 37 19 31 22 25C24 21 25.5 14 26 7.6",
      "M22 25C18 23 14 20 12.2 15",
      "M23.5 21.5C28 20 32 16.5 34 11.5",
      "M19 31.5C24 30.5 31 28 36.8 23.8",
      "M16.5 35C13.5 33.5 10 30 8.6 27.4",
    ],
  },
  {
    shapes: [
      "M35 14C31 16 30.4 23 33 29.6C34.6 27 35 20 35 14Z",
      "M35 14C39 16 39.6 23 37 29.6C35.4 27 35 20 35 14Z",
      "M35 14C32.6 19 32.8 26 35 31.4C37.2 26 37.4 19 35 14Z",
      "M23 45C15 43.5 8 38 7 29.5C14 32 20 37.5 23 45Z",
      "M24 45C29 43.5 34.5 40.5 37 36C31 36.5 26 39.5 24 45Z",
    ],
    details: ["M35 15C34 20 34 26 35 30"],
    strokes: [
      "M23 45C20.5 33 20.5 17.5 27.5 9.5C31 5.6 35 8 35 14",
      "M23.4 45C23 40 23.4 36 24.4 32",
    ],
  },
  {
    shapes: [
      "M13.5 28C9 28 6.8 24.4 8.4 21.4C9.4 19 12 18 14 18.6C14.6 14.2 18.6 11.4 22.6 12.6C24.6 9.4 30 9.4 32.2 14C36.6 13.6 40 17 39 21C41.6 22 42 25.4 40 27.2C39.2 27.9 38 28 37 28Z",
      teardrop(12, 32),
      teardrop(20, 32),
      teardrop(28, 32),
      teardrop(36, 32),
      teardrop(16, 40),
      teardrop(24, 40),
      teardrop(32, 40),
    ],
    details: [],
    strokes: [],
  },
  {
    shapes: [
      blossom(17, 5.6, 3.9, 10),
      blossom(35, 14, 6.6, 40),
      blossom(12.5, 22.5, 6.8, 20),
      blossom(34.5, 34, 7, 0),
      blossom(14, 39.5, 6, 30),
    ],
    details: [
      circle(17, 5.6, 0.8),
      circle(35, 14, 1),
      circle(12.5, 22.5, 1),
      circle(34.5, 34, 1),
      circle(14, 39.5, 1),
    ],
    strokes: [
      "M25 46C24.6 36 24.2 24 22.5 10",
      "M24.6 34C27 34 28 34 29.2 34",
      "M24.2 24.5C23 23.5 21.5 22.8 19.8 22.6",
      "M23.2 16C25.5 15.5 27 14.8 28.6 14.2",
      "M24.8 40C23 39.8 22 39.7 20.2 39.5",
      "M22.8 9C21 8.2 20 7.6 20 6.8",
    ],
  },
  {
    shapes: [
      "M23 23.5C17 18 11 8 6.5 7.5C3.5 7.5 3 14 6.5 20C9.5 25 16 27 23 25.5Z",
      mirror(
        "M23 23.5C17 18 11 8 6.5 7.5C3.5 7.5 3 14 6.5 20C9.5 25 16 27 23 25.5Z",
      ),
      "M23 27C17 26.5 10.5 28 9.5 33.5C9 39 16 42 20 37.5C22 35 23 31 23 27Z",
      mirror(
        "M23 27C17 26.5 10.5 28 9.5 33.5C9 39 16 42 20 37.5C22 35 23 31 23 27Z",
      ),
      "M24 19C25.4 21.5 25.8 33 24 39C22.2 33 22.6 21.5 24 19Z",
    ],
    details: [
      "M22.5 24C17.5 20.5 12.5 14.5 8.5 10.5",
      "M22 25C16.5 24 11.5 22 7.5 18.5",
      mirror("M22.5 24C17.5 20.5 12.5 14.5 8.5 10.5"),
      mirror("M22 25C16.5 24 11.5 22 7.5 18.5"),
      "M22 29C17.5 29.5 13.5 31.5 11.5 34.5",
      mirror("M22 29C17.5 29.5 13.5 31.5 11.5 34.5"),
    ],
    strokes: [
      "M24 19.6C23.4 15.5 21.5 12.5 19 11",
      "M24 19.6C24.6 15.5 26.5 12.5 29 11",
    ],
  },
  {
    shapes: [circle(24, 24, 8.4)],
    details: [],
    strokes: Array.from({ length: 12 }, (_, ray) => {
      const angle = ray * 30;
      const outer = ray % 2 === 0 ? 20.5 : 17.5;
      return `M${at(polar(24, 24, 13, angle))}L${at(polar(24, 24, outer, angle))}`;
    }),
  },
  {
    shapes: [
      "M5 39C10 38 13 30 17 23C21 16 27 9 35 8.5C41 8.2 44.5 12.5 43 17.5C42 21 38 22 36.2 19.8C35 18.2 36 15.8 38.5 16C33.8 14.5 29.5 19 29.5 25C29.5 31 33 35 43 38C30 41 16 41 5 39Z",
    ],
    details: [
      "M12 34.4C17.6 32.4 20.4 26 24.6 20.4",
      "M18.6 36C23.4 34.6 26 30.6 27 26",
    ],
    strokes: ["M6 43C16 42.6 28 42.6 42.5 43", "M12 46C22 45.8 32 45.8 40 46"],
  },
  {
    shapes: [
      sunflowerPetals(24, 14.5, 6.8, 12.8),
      "M24 38C17.5 32.5 8.5 33.5 5 37.5C9 43 18.5 43.5 24 38Z",
      mirror("M24 38C17.5 32.5 8.5 33.5 5 37.5C9 43 18.5 43.5 24 38Z"),
    ],
    details: [
      circle(24, 14.5, 5.2),
      "M22.6 38C18 37.6 12.6 37.8 8 38",
      mirror("M22.6 38C18 37.6 12.6 37.8 8 38"),
    ],
    strokes: ["M24 27.4L24 45.5"],
  },
  {
    shapes: [
      polygon([...maple, ...mirrored([...maple].reverse()).slice(1, -1)]),
    ],
    details: [
      "M24 10L24 36",
      "M24 28L13.4 21",
      "M24 28L34.6 21",
      "M24 32.4L15.6 30.6",
      "M24 32.4L32.4 30.6",
    ],
    strokes: ["M24 36L24 45.5"],
  },
  {
    shapes: [
      "M24 16.8C30.4 13.8 41.4 14.8 43.2 27C44.4 36 35.4 42.2 24 41.2C12.6 42.2 3.6 36 4.8 27C6.6 14.8 17.6 13.8 24 16.8Z",
      "M21.2 16C21.8 11.8 20.8 8.4 22.8 5.8C24.4 3.8 27.4 4.8 27.2 7.6C27 10.6 26 13.2 27.2 16.4Z",
    ],
    details: [
      "M24 16.8C16.6 20.6 16.6 37.4 24 41.2",
      "M24 16.8C31.4 20.6 31.4 37.4 24 41.2",
      "M14.6 17.8C8.6 24 9.6 35 17 40.4",
      "M33.4 17.8C39.4 24 38.4 35 31 40.4",
    ],
    strokes: [],
  },
  {
    shapes: [
      "M24 4.6C31.4 8 38 16 37 28C36 38 30 44.2 24 44.2C18 44.2 12 38 11 28C10 16 16.6 8 24 4.6Z",
    ],
    details: coneScales(),
    strokes: [],
  },
  {
    shapes: [
      polygon(
        Array.from({ length: 6 }, (_, corner) =>
          polar(24, 24, 2.8, corner * 60 + 30),
        ),
      ),
    ],
    details: [],
    strokes: snowflake(24, 24, 20.5),
  },
];
