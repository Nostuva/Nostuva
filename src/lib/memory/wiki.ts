export interface WikiArticle {
	extract: string;
	sections: string[];
}

const articles: Record<string, WikiArticle> = {
	Osaka: {
		extract:
			"It is the capital of and most populous city in Osaka Prefecture, and the third-most populous city proper in Japan, following the special wards of Tokyo and Yokohama. Osaka was traditionally considered Japan's economic hub.",
		sections: ['History', 'Geography', 'Cityscape', 'Demographics', 'Economy']
	},
	Lighthouse: {
		extract:
			'Lighthouses mark dangerous coastlines, hazardous shoals, reefs, rocks, and safe entries to harbors; they also assist in aerial navigation.',
		sections: ['History', 'Technology', 'Building', 'Maintenance']
	},
	'Voynich manuscript': {
		extract:
			'The vellum on which it is written has been carbon-dated to the early 15th century (1404–1438). Stylistic analysis has indicated the manuscript may have been composed in Italy during the Italian Renaissance.',
		sections: ['Description', 'History', 'Facsimiles', 'Cultural influence']
	}
};

export const articleOf = (title: string): WikiArticle | undefined => articles[title];
