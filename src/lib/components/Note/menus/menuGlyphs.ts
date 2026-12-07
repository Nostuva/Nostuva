export const menuGlyphs = {
  listBullet: `<path d="M9 6h11M9 12h11M9 18h11"/><circle class="solid" cx="4.5" cy="6" r="1.1"/><circle class="solid" cx="4.5" cy="12" r="1.1"/><circle class="solid" cx="4.5" cy="18" r="1.1"/>`,
  listOrdered: `<path d="M10 6h10M10 12h10M10 18h10M4 4.5l1.5-1v5M4 13.5c0-1 .8-1.5 1.6-1.5s1.4.5 1.4 1.3c0 1-1.9 1.6-3 2.7h3M4 17.5h2.8L5.3 19a1.5 1.5 0 1 1-1.3 2.4"/>`,
  listTask: `<path d="M4 4.5h5v5H4zM5.2 7.1l1.2 1.2 1.8-2M4 14.5h5v5H4zM12 7h8M12 17h8"/>`,
  code: `<path d="m8 7-5 5 5 5M16 7l5 5-5 5"/>`,
  quote: `<path d="M5 8h5v5.5c0 2.5-1.5 4-4 4.5M14 8h5v5.5c0 2.5-1.5 4-4 4.5"/>`,
  divider: `<path d="M4 12h16"/>`,
  table: `<path d="M4 5h16v14H4zM4 10h16M4 15h16M10 5v14M16 5v14"/>`,
  image: `<path d="M4 5h16v14H4zM4 16l4.5-4.5 3.5 3.5 2.5-2.5L20 17"/><circle class="solid" cx="15.5" cy="9.5" r="1.2"/>`,
  file: `<path d="M6 3h8l4 4v14H6zM14 3v4h4M9 12h6M9 16h6"/>`,
  columns2: `<path d="M4 5h7v14H4zM13 5h7v14h-7z"/>`,
  columns3: `<path d="M3 5h5v14H3zM9.5 5h5v14h-5zM16 5h5v14h-5z"/>`,
  columns4: `<path d="M3 5h3v14H3zM8 5h3v14H8zM13 5h3v14h-3zM18 5h3v14h-3z"/>`,
  close: `<path d="m6 6 12 12M18 6 6 18"/>`,
} as const;

export type MenuGlyphName = keyof typeof menuGlyphs;

export function isMenuGlyph(name: string): name is MenuGlyphName {
  return name in menuGlyphs;
}
