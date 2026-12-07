import type { Season } from "../scene3d/solar";

export type SceneId = "lighthouse" | "street" | "observatory" | "busstop";
export type SceneAspect = "phone" | "desktop";
export type TimeKey = "night" | "dawn" | "noon" | "golden" | "dusk";
export type MotionLevel = "full" | "calm" | "still";
export type TimeMode = "follow" | "lock";
export type Vec2 = [number, number];
export type Vec3 = [number, number, number];

export interface Size {
  w: number;
  h: number;
}

export interface Point {
  x: number;
  y: number;
}

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export type GradeWeights = Record<TimeKey, number>;
export type KeyStops = readonly [Vec3, Vec3];
export type PlateKeys = Partial<Record<TimeKey, KeyStops>>;

export interface MaskSpec {
  url: string;
  rect: Rect;
}

export interface PlateSpec {
  id: string;
  url: string;
  rect: Rect;
  depth: number;
  keys: PlateKeys;
  light?: MaskSpec;
  baked?: MaskSpec;
  haze?: MaskSpec;
}

export interface SkyView {
  horizon: number;
  top: number;
  left: number;
  right: number;
  stageBottom: number;
  azimuth: number;
  fov: number;
  span: number;
  fadeBelow: number;
}

export interface OpenSky {
  cols: number;
  rows: number;
  cell: number;
  bits: string;
}

export interface WaterSpec {
  horizon: number;
  strength: number;
  ripple: number;
  reach: number;
}

export interface LightSpec {
  color: Vec3;
  strength: number;
  flicker: number;
}

export interface LightSet {
  windows: LightSpec;
  lamps: LightSpec;
  sign: LightSpec;
}

export type WeatherKind =
  | "snow"
  | "rain"
  | "leaves"
  | "petals"
  | "fireflies"
  | "dust"
  | "moths"
  | "steam"
  | "motes"
  | "fog";

export interface WeatherSpec {
  kind: WeatherKind;
  density: number;
  seasons: readonly Season[];
  night?: boolean;
  day?: boolean;
  around?: Point;
  radius?: number;
  tint?: Vec3;
}

export type SpriteCue = "rest" | "wind" | "loop";

export type FlutterBand = readonly [number, number];

export interface Flutter {
  hair?: FlutterBand;
  cloth?: FlutterBand;
  amount: number;
}

export interface SpriteCell {
  id: string;
  url: string;
  plate: string;
  frames: number;
  fps: number;
  at: Point;
  size: Size;
  depth: number;
  group?: number;
  cue?: SpriteCue;
  seam?: boolean;
  when?: "day" | "night";
  flutter?: Flutter;
}

export type SwayKind = "foliage" | "grass" | "surf" | "cloth" | "track";

export interface SwaySpecial {
  kind: "surf" | "track" | "cloth";
  pivot?: Point;
  reach?: number;
}

export interface SwayMask {
  plate: string;
  url: string;
  rect: Rect;
  special?: SwaySpecial;
}

export interface SheetSpec {
  url: string;
  frames: number;
  cell: Size;
  anchor: Point;
  scale: number;
  emissiveUrl?: string;
}

export interface TravellerSheet {
  fromScale: number;
  sheet: SheetSpec;
}

export type FrameLoop = "cycle" | "ping" | "still";

export interface TravellerSprite {
  id: string;
  fps: number;
  loop: FrameLoop;
  perspective: boolean;
  pixel: boolean;
  grid?: number;
  flutter?: Flutter;
  sheets: readonly TravellerSheet[];
}

export interface Waypoint {
  x: number;
  y: number;
  scale: number;
}

export interface TravellerStage {
  sprite: string;
  seconds: number;
  waypoints: readonly Waypoint[];
  flip: boolean;
  over: string;
}

export interface Traveller {
  id: string;
  variants: readonly (readonly TravellerStage[])[];
  every: Vec2;
  when?: "day" | "night";
  fadeIn: number;
  fadeOut: number;
  copies?: number;
  avoidBus?: number;
  avoids?: readonly string[];
}

export interface BeamSpec {
  origin: Point;
  depth: number;
  length: number;
  spread: number;
  color: Vec3;
  period: number;
}

export interface BusWheel {
  centre: Point;
  radius: number;
}

export interface BusEventSpec {
  busUrl: string;
  busMaskUrl?: string;
  shadowUrl?: string;
  wheelUrl?: string;
  wheels?: readonly BusWheel[];
  wheelFit?: number;
  size: Size;
  body: { top: number; bottom: number };
  baseline: number;
  stopX: number;
  fromLeft: boolean;
  castCount: number;
  intervalSeconds: number;
  dwellSeconds: number;
  travelSeconds: number;
  phaseSeconds: number;
  plate: string;
}

export type LetteringKind = "pixel" | "poster" | "sign";

export interface LetteringSpec {
  kind: LetteringKind;
  ink: string;
  inkDark?: string;
  unlit: string;
  glow: string;
  panel?: string;
}

export interface CameraGuard {
  grow: number;
  pivot: Point;
}

export interface SeasonPack {
  label: string;
  size: Size;
  focus: Point;
  anchor: Rect;
  anchorDepth: number;
  titleGap: number;
  guard: CameraGuard;
  plates: readonly PlateSpec[];
  reflectUrl?: string;
  stillUrl: string;
  sky: SkyView;
  openSky: OpenSky;
  indoor?: boolean;
  reference: TimeKey;
  water?: WaterSpec;
  lights: LightSet;
  weather: readonly WeatherSpec[];
  sprites: readonly SpriteCell[];
  sway: readonly SwayMask[];
  travellers: readonly Traveller[];
  travellerSprites: Readonly<Record<string, TravellerSprite>>;
  beam?: BeamSpec;
  bus?: BusEventSpec;
  milky?: number;
}

export interface PackMotion {
  cells: readonly SpriteCell[];
  busBaseline?: number;
}

export type SceneSway = Record<
  SceneAspect,
  Readonly<Record<string, readonly SwayMask[]>>
>;

export interface AspectMotion {
  sprites: Readonly<Record<string, TravellerSprite>>;
  travellers: readonly Traveller[];
  bus?: BusEventSpec;
  packs: Readonly<Record<string, PackMotion>>;
}

export interface SceneMotion {
  phone: AspectMotion;
  desktop: AspectMotion;
}

export interface AspectPack {
  seasons: Record<Season, SeasonPack>;
}

export interface ScenePack {
  id: SceneId;
  label: string;
  lettering: LetteringSpec;
  phone: AspectPack;
  desktop: AspectPack;
}
