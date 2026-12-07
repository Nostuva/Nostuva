export type LinkSite =
  "generic" | "github" | "steam" | "myanimelist" | "wikipedia";

export type CaptureState =
  | "pending"
  | "ready"
  | "failed"
  | "off"
  | "manual"
  | "replacing"
  | "unavailable";

export interface MainImage {
  src: string;
  width: number;
  height: number;
}

export interface Language {
  name: string;
  share?: number;
  color: string;
}

export interface GithubFacts {
  repository: string;
  stars?: number;
  languages: Language[];
}

export interface SteamFacts {
  reviewSummary?: string;
  reviewPercent?: number;
  reviewCount?: number;
  tags: string[];
  price?: string;
  releaseDate?: string;
  developer?: string;
}

export interface AnimeFacts {
  score?: string;
  episodes?: number;
  studio?: string;
  format?: string;
  status?: string;
  aired?: string;
  genres: string[];
}

export interface WikipediaFacts {
  lead?: string;
  sections: string[];
}

export interface Screenshots {
  phone?: string;
  desktop?: string;
  takenAt?: string;
}

export interface LinkView {
  id: string;
  label: string;
  url: string;
  domain: string;
  site: LinkSite;
  title: string;
  description?: string;
  image?: MainImage;
  tags: string[];
  savedAt: string;
  inProtectedSpace?: boolean;
  capture: CaptureState;
  detailsPending?: boolean;
  failure?: string;
  screenshots: Screenshots;
  github?: GithubFacts;
  steam?: SteamFacts;
  anime?: AnimeFacts;
  wikipedia?: WikipediaFacts;
}

export interface CardProps {
  link: LinkView;
  variant: "compact" | "standard";
}

export interface DetailProps {
  link: LinkView;
  onCapture: () => void;
}
