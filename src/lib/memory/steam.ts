export interface SteamDetails {
	reviewSummary: string;
	positivePercent: number;
	reviewCount: number;
	tags: string[];
	price: {
		discount_percent: number;
		initial_formatted: string;
		final_formatted: string;
	};
}

export const steamReviewTone = (summary: string) =>
	summary === 'Mixed'
		? 'mixed'
		: summary.endsWith('Positive')
			? 'positive'
			: summary.endsWith('Negative')
				? 'negative'
				: 'unrated';
