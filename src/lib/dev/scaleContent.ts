import { documentBody, links, media, paragraph } from "./data";
import {
  ANIME_GENRES,
  ANIME_LEADS,
  ANIME_NOUNS,
  ARTICLE_DESCRIPTIONS,
  ARTICLE_HOSTS,
  ARTICLE_STYLES,
  COUNTDOWN_LEADS,
  DAYS_SINCE_LEADS,
  DISHES,
  DISH_STYLES,
  DISH_VERDICTS,
  DOCUMENT_EDITIONS,
  DOCUMENT_KINDS,
  FILE_TEXTS,
  FILE_TITLES,
  GAME_ADJECTIVES,
  GAME_DESCRIPTIONS,
  GAME_NOUNS,
  GITHUB_DESCRIPTIONS,
  GITHUB_OWNERS,
  GITHUB_REPOS,
  HABITS,
  HABIT_SUFFIXES,
  HIGHLIGHTS,
  IMAGE_LIGHTS,
  IMAGE_SUBJECTS,
  INGREDIENTS,
  KITCHEN_RULES,
  METHOD_STEPS,
  PLACES,
  QUOTES,
  READING_CLOSE,
  READING_CODE,
  READING_DETAIL,
  READING_FORMS,
  READING_OPEN,
  READING_PARTS,
  READING_QUESTIONS,
  READING_SHORT,
  READING_SUBJECTS,
  RECIPE_CLOSE,
  RECIPE_CODE,
  RECIPE_DETAIL,
  RECIPE_OPEN,
  RECIPE_SHORT,
  SMALL_TASKS,
  TODO_LEADS,
  TRAVEL_CLOSE,
  TRAVEL_CODE,
  TRAVEL_DETAIL,
  TRAVEL_OPEN,
  TRAVEL_PLAN_ITEMS,
  TRAVEL_QUALIFIERS,
  TRAVEL_SHORT,
  TRAVEL_TOPICS,
  VIDEO_SUBJECTS,
  VOICE_TOPICS,
  WIKIPEDIA_DESCRIPTIONS,
  WIKIPEDIA_FORMS,
} from "./scalePools";
import {
  compose,
  fill,
  lowerFirst,
  slug,
  upperFirst,
  type Random,
} from "./scaleRandom";

export type CounterKind = "decrease" | "increase_manual" | "increase_auto";

export type ScaleContent =
  | { kind: "note"; title: string; body: string }
  | { kind: "todo"; title: string; body: string }
  | { kind: "image"; title: string; file: string; mime: string }
  | { kind: "video"; title: string; file: string; mime: string }
  | { kind: "pdf"; title: string; file: string; mime: string }
  | { kind: "voice"; title: string }
  | { kind: "file"; title: string; text: string; file: string; mime: string }
  | { kind: "link"; title: string; description: string; source_url: string }
  | {
      kind: "counter";
      title: string;
      counter: CounterKind;
      startDaysAgo: number;
      targetDaysAhead?: number;
      activeDaysAgo?: number[];
    };

type ListSpec = {
  heading: string;
  type: "bulletList" | "orderedList";
  items: readonly string[];
  min: number;
  max: number;
};

type Theme = {
  parts(ordinal: number): string[];
  title(parts: string[]): string;
  heading(parts: string[]): string;
  values(parts: string[]): Record<string, string>;
  short: readonly string[];
  open: readonly string[];
  detail: readonly string[];
  close: readonly string[];
  lists: readonly ListSpec[];
  codeHeading: string;
  code: readonly { language: string; text: string }[];
  quotes: readonly string[];
};

const travel: Theme = {
  parts: ordinal =>
    compose("travel", [PLACES, TRAVEL_TOPICS, TRAVEL_QUALIFIERS], ordinal),
  title: ([place, topic, qualifier]) =>
    `${upperFirst(topic)} in ${place} (${qualifier})`,
  heading: ([place]) => `A few days in ${place}`,
  values: ([place, topic, qualifier]) => ({
    place,
    topic,
    qualifier,
    slug: slug(place),
  }),
  short: TRAVEL_SHORT,
  open: TRAVEL_OPEN,
  detail: TRAVEL_DETAIL,
  close: TRAVEL_CLOSE,
  lists: [
    {
      heading: "Plan",
      type: "orderedList",
      items: TRAVEL_PLAN_ITEMS,
      min: 4,
      max: 6,
    },
  ],
  codeHeading: "Budget",
  code: TRAVEL_CODE,
  quotes: QUOTES,
};

const recipe: Theme = {
  parts: ordinal =>
    compose("recipe", [DISHES, DISH_STYLES, DISH_VERDICTS], ordinal),
  title: ([dish, style, verdict]) => `${dish}, ${style} (${verdict})`,
  heading: ([dish]) => `${dish}, step by step`,
  values: ([dish, style, verdict]) => ({
    dish,
    dishLower: lowerFirst(dish),
    style,
    verdict,
    slug: slug(dish),
  }),
  short: RECIPE_SHORT,
  open: RECIPE_OPEN,
  detail: RECIPE_DETAIL,
  close: RECIPE_CLOSE,
  lists: [
    {
      heading: "Ingredients",
      type: "bulletList",
      items: INGREDIENTS,
      min: 5,
      max: 8,
    },
    {
      heading: "Method",
      type: "orderedList",
      items: METHOD_STEPS,
      min: 4,
      max: 6,
    },
  ],
  codeHeading: "Scaling",
  code: RECIPE_CODE,
  quotes: KITCHEN_RULES,
};

const reading: Theme = {
  parts: ordinal =>
    compose(
      "reading",
      [READING_FORMS, READING_SUBJECTS, READING_PARTS],
      ordinal,
    ),
  title: ([form, subject, part]) => `${form}: ${subject}, ${part}`,
  heading: ([, subject]) => `${upperFirst(subject)}, in my own words`,
  values: ([form, subject, part]) => ({
    form,
    subject,
    part,
    slug: slug(subject),
  }),
  short: READING_SHORT,
  open: READING_OPEN,
  detail: READING_DETAIL,
  close: READING_CLOSE,
  lists: [
    {
      heading: "Highlights",
      type: "bulletList",
      items: HIGHLIGHTS,
      min: 3,
      max: 5,
    },
    {
      heading: "Questions",
      type: "orderedList",
      items: READING_QUESTIONS,
      min: 3,
      max: 4,
    },
  ],
  codeHeading: "Reading log",
  code: READING_CODE,
  quotes: QUOTES,
};

const themes = [travel, recipe, reading];

function heading(level: number, text: string) {
  return {
    type: "heading",
    attrs: { level },
    content: [{ type: "text", text }],
  };
}

function list(type: string, items: readonly string[]) {
  return {
    type,
    content: items.map(text => ({
      type: "listItem",
      content: [paragraph(text)],
    })),
  };
}

function codeBlock(language: string, text: string) {
  return {
    type: "codeBlock",
    attrs: { language },
    content: [{ type: "text", text }],
  };
}

function blockquote(text: string) {
  return { type: "blockquote", content: [paragraph(text)] };
}

function noteLength(ordinal: number) {
  const slot = (ordinal * 7 + 3) % 20;
  if (slot < 12) return "short";
  return slot < 19 ? "medium" : "long";
}

function noteBody(
  theme: Theme,
  length: string,
  headline: string,
  values: Record<string, string>,
  rng: Random,
) {
  const sentence = (templates: readonly string[]) =>
    fill(rng.pick(templates), values);
  if (length === "short") return documentBody(paragraph(sentence(theme.short)));
  if (length === "medium") {
    const middle = rng.sample(theme.detail, rng.int(0, 2));
    return documentBody(
      ...[sentence(theme.open), ...middle, sentence(theme.close)].map(
        paragraph,
      ),
    );
  }
  const code = rng.pick(theme.code);
  return documentBody(
    heading(1, headline),
    paragraph(sentence(theme.open)),
    ...theme.lists.flatMap(spec => [
      heading(2, spec.heading),
      list(spec.type, rng.sample(spec.items, rng.int(spec.min, spec.max))),
    ]),
    paragraph(rng.pick(theme.detail)),
    heading(2, theme.codeHeading),
    codeBlock(code.language, fill(code.text, values)),
    heading(2, "Worth remembering"),
    blockquote(rng.pick(theme.quotes)),
    paragraph(sentence(theme.close)),
  );
}

function noteContent(ordinal: number, rng: Random): ScaleContent {
  const theme = themes[ordinal % themes.length];
  const parts = theme.parts(Math.floor(ordinal / themes.length));
  const title = theme.title(parts);
  const body = noteBody(
    theme,
    noteLength(ordinal),
    theme.heading(parts),
    theme.values(parts),
    rng,
  );
  return { kind: "note", title, body };
}

function todoContent(ordinal: number, rng: Random): ScaleContent {
  const [lead, place] = compose("todo", [TODO_LEADS, PLACES], ordinal);
  const tasks = rng.sample(SMALL_TASKS, rng.int(3, 6));
  return {
    kind: "todo",
    title: `${lead} ${place}`,
    body: documentBody({
      type: "taskList",
      content: tasks.map(text => ({
        type: "taskItem",
        attrs: { checked: rng.chance(0.35) },
        content: [paragraph(text)],
      })),
    }),
  };
}

function mediaFixture(key: string) {
  const fixture = media.find(item => item.key === key);
  if (!fixture) throw new Error(`Unknown media fixture: ${key}`);
  return fixture;
}

const IMAGE_KEYS = [
  "landscape",
  "portrait",
  "photo-large",
  "screenshot",
  "heic",
];

function imageContent(ordinal: number): ScaleContent {
  const [subject, light, place] = compose(
    "image",
    [IMAGE_SUBJECTS, IMAGE_LIGHTS, PLACES],
    ordinal,
  );
  const { file, mime } = mediaFixture(IMAGE_KEYS[ordinal % IMAGE_KEYS.length]);
  return {
    kind: "image",
    title: `${subject}, ${light} · ${place}`,
    file,
    mime,
  };
}

function videoContent(ordinal: number): ScaleContent {
  const [subject, place] = compose("video", [VIDEO_SUBJECTS, PLACES], ordinal);
  const { file, mime } = mediaFixture("video");
  return { kind: "video", title: `${subject} — ${place}`, file, mime };
}

function pdfContent(ordinal: number): ScaleContent {
  const [document, place, edition] = compose(
    "pdf",
    [DOCUMENT_KINDS, PLACES, DOCUMENT_EDITIONS],
    ordinal,
  );
  const { file, mime } = mediaFixture("pdf");
  return {
    kind: "pdf",
    title: `${document}: ${place} (${edition})`,
    file,
    mime,
  };
}

function voiceContent(ordinal: number): ScaleContent {
  const [topic, place] = compose("voice", [VOICE_TOPICS, PLACES], ordinal);
  return { kind: "voice", title: `Voice memo: ${topic}, ${place}` };
}

function fileContent(ordinal: number, rng: Random): ScaleContent {
  const [what, place] = compose("file", [FILE_TITLES, PLACES], ordinal);
  const { file, mime } = mediaFixture(ordinal % 2 === 0 ? "file" : "pdf");
  return {
    kind: "file",
    title: `${what} for ${place}`,
    text: rng.pick(FILE_TEXTS),
    file,
    mime,
  };
}

type LinkFixture = (typeof links)[number] & {
  title: string;
  description: string;
};

const LINK_FIXTURES = links.filter(
  (item): item is LinkFixture => "title" in item && "description" in item,
);

function underscored(text: string) {
  return text.replace(/ /g, "_");
}

function generatedLink(index: number): ScaleContent {
  const source = index % 5;
  const ordinal = Math.floor(index / 5);
  if (source === 0) {
    const [owner, repo, description] = compose(
      "github",
      [GITHUB_OWNERS, GITHUB_REPOS, GITHUB_DESCRIPTIONS],
      ordinal,
    );
    return {
      kind: "link",
      title: `${owner}/${repo}`,
      description,
      source_url: `https://github.com/${owner}/${repo}`,
    };
  }
  if (source === 1) {
    const [form, place, description] = compose(
      "wikipedia",
      [WIKIPEDIA_FORMS, PLACES, WIKIPEDIA_DESCRIPTIONS],
      ordinal,
    );
    const title = `${form} ${place}`;
    return {
      kind: "link",
      title,
      description,
      source_url: `https://en.wikipedia.org/wiki/${underscored(title)}`,
    };
  }
  if (source === 2) {
    const [style, subject, host, description] = compose(
      "article",
      [ARTICLE_STYLES, READING_SUBJECTS, ARTICLE_HOSTS, ARTICLE_DESCRIPTIONS],
      ordinal,
    );
    const title = `${style} ${subject}`;
    return {
      kind: "link",
      title,
      description,
      source_url: `https://${host}/${slug(title)}`,
    };
  }
  if (source === 3) {
    const [adjective, noun, description] = compose(
      "game",
      [GAME_ADJECTIVES, GAME_NOUNS, GAME_DESCRIPTIONS],
      ordinal,
    );
    const title = `${adjective} ${noun}`;
    return {
      kind: "link",
      title,
      description,
      source_url: `https://store.steampowered.com/app/${1100000 + ordinal * 37}/${underscored(title)}/`,
    };
  }
  const [lead, noun, genres] = compose(
    "anime",
    [ANIME_LEADS, ANIME_NOUNS, ANIME_GENRES],
    ordinal,
  );
  const title = `${lead} ${noun}`;
  const episodes = [12, 13, 24, 26][ordinal % 4];
  return {
    kind: "link",
    title,
    description: `TV · ${episodes} episodes · ${genres}`,
    source_url: `https://myanimelist.net/anime/${50000 + ordinal * 13}/${underscored(title)}`,
  };
}

function linkContent(ordinal: number): ScaleContent {
  if (ordinal < LINK_FIXTURES.length) {
    const { title, description, source_url } = LINK_FIXTURES[ordinal];
    return { kind: "link", title, description, source_url };
  }
  return generatedLink(ordinal - LINK_FIXTURES.length);
}

function counterContent(ordinal: number, rng: Random): ScaleContent {
  const counter = (["decrease", "increase_manual", "increase_auto"] as const)[
    ordinal % 3
  ];
  const index = Math.floor(ordinal / 3);
  if (counter === "decrease") {
    const [lead, place] = compose(
      "countdown",
      [COUNTDOWN_LEADS, PLACES],
      index,
    );
    return {
      kind: "counter",
      title: `${lead} ${place}`,
      counter,
      startDaysAgo: rng.int(30, 300),
      targetDaysAhead: rng.int(5, 420),
    };
  }
  if (counter === "increase_manual") {
    const [habit, suffix] = compose("streak", [HABITS, HABIT_SUFFIXES], index);
    const span = rng.int(6, 18);
    const activeDaysAgo = Array.from({ length: span }, (_, day) => day).filter(
      day => day === 0 || rng.chance(0.8),
    );
    return {
      kind: "counter",
      title: `${habit} ${suffix}`,
      counter,
      startDaysAgo: rng.int(span, 400),
      activeDaysAgo,
    };
  }
  const [lead, place] = compose(
    "days-since",
    [DAYS_SINCE_LEADS, PLACES],
    index,
  );
  return {
    kind: "counter",
    title: `${lead} ${place}`,
    counter,
    startDaysAgo: rng.int(10, 900),
  };
}

export function scaleContent(
  kind: ScaleContent["kind"],
  ordinal: number,
  rng: Random,
): ScaleContent {
  switch (kind) {
    case "note":
      return noteContent(ordinal, rng);
    case "todo":
      return todoContent(ordinal, rng);
    case "image":
      return imageContent(ordinal);
    case "video":
      return videoContent(ordinal);
    case "pdf":
      return pdfContent(ordinal);
    case "voice":
      return voiceContent(ordinal);
    case "file":
      return fileContent(ordinal, rng);
    case "link":
      return linkContent(ordinal);
    case "counter":
      return counterContent(ordinal, rng);
  }
}
