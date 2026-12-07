const wrap = (body: string) =>
	`<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">${body}</svg>`;

export const documentGlyph = wrap(
	'<path d="M4 1.8h5.2L12.5 5v9.2H4z"/><path d="M9 1.8V5h3.5M6 8h4.5M6 10.5h4.5"/>'
);
export const linkGlyph = wrap(
	'<path d="M6.8 9.2a2.6 2.6 0 003.7 0l2.2-2.2a2.6 2.6 0 00-3.7-3.7l-.9.9M9.2 6.8a2.6 2.6 0 00-3.7 0L3.3 9a2.6 2.6 0 003.7 3.7l.9-.9"/>'
);
export const externalGlyph = wrap('<path d="M9 3h4v4M13 3L7.5 8.5M11 9.5V13H3V5h3.5"/>');
export const stackGlyph = wrap(
	'<rect x="2.5" y="5.5" width="9" height="8" rx="1.5"/><path d="M5 3.2h8.5v7.8M7.2 1.2H15"/>'
);
export const starGlyph = wrap(
	'<path d="M8 2l1.8 3.8 4.2.5-3.1 2.9.8 4.1L8 11.2 4.3 13.3l.8-4.1L2 6.3l4.2-.5z"/>'
);
export const leafGlyph = wrap(
	'<path d="M8 14V6M8 9c-3 0-4.5-2-4.5-4.5C6.5 4.5 8 6 8 9zM8 7c0-2.5 1.5-4.5 4.5-4.5C12.5 5 11 7 8 7z"/>'
);
export const flameGlyph = wrap(
	'<path d="M8 14c-2.6 0-4-1.8-4-3.8 0-2.2 2-3.4 2.3-5.7 1.4.8 2.2 2 2.2 3.2.8-.4 1.2-1.2 1.3-2.2C11.2 7 12 8.4 12 10.2 12 12.2 10.6 14 8 14z"/>'
);
