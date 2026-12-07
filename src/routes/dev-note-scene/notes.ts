const PICTURE = `data:image/svg+xml,${encodeURIComponent(
  '<svg xmlns="http://www.w3.org/2000/svg" width="640" height="420"><defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#8c97a3"/><stop offset="0.55" stop-color="#d9b48f"/><stop offset="0.56" stop-color="#3b4652"/><stop offset="1" stop-color="#1b2027"/></linearGradient></defs><rect width="640" height="420" fill="url(#s)"/></svg>',
)}`;

const PARAGRAPHS = [
  "Boxes for the kitchen first, then the books. Ask Dana whether the shelf fits in her car or whether we need the van for a second trip.",
  "Call the landlord about the deposit before Friday. Photos of every room are in the album, including the mark on the hallway wall.",
  "Keep one box open for the first night: kettle, two mugs, the good knife, a towel, the plant.",
  "I keep thinking the new place will feel strange for a week and then suddenly like it was always ours. That's how it went last time, and the time before that.",
  "The radiator in the back room needs bleeding every autumn. The key is taped under the sink, next to the stopcock.",
  "Ask about the bike shed. Ask whether the neighbours mind music after ten. Ask where the recycling goes on Thursdays.",
];

const TABLE = `<table><tbody><tr><th><p>Item</p></th><th><p>Paid</p></th><th><p>Who</p></th></tr><tr><td><p>Train</p></td><td><p>84.20</p></td><td><p>Sam</p></td></tr><tr><td><p>Hostel</p></td><td><p>120.00</p></td><td><p>Me</p></td></tr><tr><td><p>Dinner</p></td><td><p>46.50</p></td><td><p>Ana</p></td></tr></tbody></table>`;

export const NOTES: Record<string, { title: string; body: string }> = {
  long: {
    title: "Before the move",
    body: [...PARAGRAPHS, ...PARAGRAPHS, ...PARAGRAPHS]
      .map(p => `<p>${p}</p>`)
      .join(""),
  },
  short: {
    title: "Bread",
    body: "<p>Rye, and the seeded one if they have it.</p>",
  },
  empty: { title: "", body: "" },
  mixed: {
    title: "Trip costs",
    body: `<h2>Settle up</h2>${TABLE}<p><img src="${PICTURE}"></p><p>Settle up before Friday.</p><ul><li><p>Send Ana the photos</p></li><li><p>Return the hostel key</p></li></ul>${PARAGRAPHS.slice(
      0,
      3,
    )
      .map(p => `<p>${p}</p>`)
      .join("")}`,
  },
};
