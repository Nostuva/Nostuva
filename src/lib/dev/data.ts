export const SOURCE_PREFIX = "nostuva-dev-parity-7cb0d6a9:";
export const SEED_TAG = "nostuva-parity-fixture";
export const LOCK_PASSWORD = "parity-fixture-only";

export function paragraph(text: string) {
  return { type: "paragraph", content: [{ type: "text", text }] };
}

export function documentBody(...content: unknown[]) {
  return JSON.stringify({ type: "doc", content });
}

export const notes = [
  {
    key: "short-note",
    title: "The long way home",
    body: documentBody(
      paragraph(
        "Take the path behind the lighthouse. It's longer, but the cliffs catch the last light, and the bakery on the corner stays open late.",
      ),
    ),
  },
  {
    key: "long-note",
    title: "Field notes: a slower week in Osaka",
    body: documentBody(
      {
        type: "heading",
        attrs: { level: 1 },
        content: [{ type: "text", text: "A slower week" }],
      },
      ...Array.from({ length: 8 }, (_, i) =>
        paragraph(
          `Day ${i + 1}. Walk before breakfast. Take the long way home by the lighthouse. Notice the light, the little shops, and the places worth returning to.`,
        ),
      ),
      {
        type: "heading",
        attrs: { level: 2 },
        content: [{ type: "text", text: "Bring along" }],
      },
      {
        type: "bulletList",
        content: ["Notebook", "Camera", "A map without a deadline"].map(
          text => ({ type: "listItem", content: [paragraph(text)] }),
        ),
      },
    ),
  },
  {
    key: "todo",
    title: "Weekend, loosely planned",
    body: documentBody({
      type: "taskList",
      content: [
        "Buy coffee beans",
        "Water the plants",
        "Book the train tickets",
      ].map((text, i) => ({
        type: "taskItem",
        attrs: { checked: i === 0 },
        content: [paragraph(text)],
      })),
    }),
  },
  {
    key: "quote",
    title: "Mary Oliver",
    body: documentBody({
      type: "blockquote",
      content: [
        paragraph(
          "Tell me, what is it you plan to do with your one wild and precious life?",
        ),
      ],
    }),
  },
  {
    key: "code",
    title: "A tiny debounce",
    body: documentBody({
      type: "codeBlock",
      attrs: { language: "typescript" },
      content: [
        {
          type: "text",
          text: "const debounce = (fn, ms = 250) => {\n  let t;\n  return (...args) => {\n    clearTimeout(t);\n    t = setTimeout(() => fn(...args), ms);\n  };\n};",
        },
      ],
    }),
  },
  {
    key: "untitled",
    body: documentBody(
      paragraph("No title. A small thought that did not need one."),
    ),
  },
  {
    key: "long-title",
    title:
      "A very long title about taking the path behind the lighthouse, collecting field notes from Osaka, finding a late-night bakery and remembering every small detail along the way".repeat(
        3,
      ),
    body: documentBody(
      paragraph("The title is deliberately longer than a card can show."),
    ),
  },
  {
    key: "non-latin",
    title: "大阪の朝 · 台北的午後 · صباح الخير",
    body: documentBody(
      paragraph("雨上がりの道。燈塔旁的麵包店還開著。مرحبا بالعالم。🌧️"),
    ),
  },
  {
    key: "locked-note",
    title: "Private travel journal",
    body: documentBody(
      paragraph(
        "A fixture secret inside the locked parity space. Password: parity-fixture-only.",
      ),
    ),
  },
  {
    key: "product",
    title: "Koen Runner",
    body: documentBody(
      paragraph(
        "Koen Athletics · $128 · Everyday sneakers with a pared-back shape and a cushioned sole.",
      ),
    ),
  },
];

export const links = [
  {
    key: "github",
    title: "sample/fieldnotes",
    description: "A small home for your notes",
    source_url: "https://github.com/sample/fieldnotes",
  },
  {
    key: "steam",
    title: "Songs of Syx",
    description:
      "A fantasy city-builder: design, manage and grow your settlement.",
    source_url: "https://store.steampowered.com/app/1162750/Songs_of_Syx/",
  },
  {
    key: "mal",
    title: "Frieren: Beyond Journey’s End",
    description: "TV · 28 episodes · Fantasy · Adventure",
    source_url: "https://myanimelist.net/anime/52991/Sousou_no_Frieren",
  },
  {
    key: "wikipedia",
    title: "Osaka",
    description:
      "Osaka is a designated city in the Kansai region of Honshu in Japan.",
    source_url: "https://en.wikipedia.org/wiki/Osaka",
  },
  {
    key: "article",
    title: "Before the frost",
    description:
      "Plant the garlic before the first frost. Pointy end up, two inches deep, a hand apart.",
    source_url: "https://example.com/before-the-frost",
  },
  { key: "no-metadata", source_url: "https://example.invalid/no-metadata" },
];

export const media = [
  {
    key: "landscape",
    file: "landscape.webp",
    mime: "image/webp",
    title: "Volcanic coast under an ember dusk sky",
  },
  {
    key: "portrait",
    file: "portrait.webp",
    mime: "image/webp",
    title: "Above the clouds",
  },
  {
    key: "photo-large",
    file: "photo-4032x3024.jpg",
    mime: "image/jpeg",
    title: "Mornings · 4032 × 3024",
  },
  {
    key: "screenshot",
    file: "screenshot.jpg",
    mime: "image/jpeg",
    title: "Osaka · saved page with text",
  },
  {
    key: "heic",
    file: "mornings.heic",
    mime: "image/heic",
    title: "Mornings · HEIC",
  },
  {
    key: "video",
    file: "osaka-snow.mp4",
    mime: "video/mp4",
    title: "Osaka, the first snow",
  },
  {
    key: "pdf",
    file: "attention.pdf",
    mime: "application/pdf",
    title: "Attention Is All You Need (fixture PDF)",
  },
  { key: "file", file: "packing.csv", mime: "text/csv", title: "Packing list" },
];
