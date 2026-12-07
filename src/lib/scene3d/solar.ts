const RAD = Math.PI / 180;
const DAY_MS = 86_400_000;
const JULIAN_1970 = 2_440_588;
const JULIAN_2000 = 2_451_545;
const OBLIQUITY = RAD * 23.4397;
const EARTH_PERIHELION = RAD * 102.9372;
const SUN_DISTANCE_KM = 149_598_000;

export type Season = "spring" | "summer" | "autumn" | "winter";

export interface Place {
  latitude: number;
  longitude: number;
}

export interface Horizontal {
  azimuth: number;
  altitude: number;
}

export interface MoonState extends Horizontal {
  fraction: number;
  phase: number;
}

const ZONE_LATITUDES: Record<string, number> = {
  "Africa/Cairo": 30,
  "Africa/Casablanca": 34,
  "Africa/Johannesburg": -26,
  "Africa/Lagos": 6.5,
  "Africa/Nairobi": -1.3,
  "America/Anchorage": 61,
  "America/Argentina/Buenos_Aires": -34.6,
  "America/Bogota": 4.7,
  "America/Caracas": 10.5,
  "America/Chicago": 41.9,
  "America/Denver": 39.7,
  "America/Edmonton": 53.5,
  "America/Halifax": 44.6,
  "America/Havana": 23.1,
  "America/Lima": -12,
  "America/Los_Angeles": 34,
  "America/Mexico_City": 19.4,
  "America/New_York": 40.7,
  "America/Phoenix": 33.4,
  "America/Santiago": -33.4,
  "America/Sao_Paulo": -23.5,
  "America/Toronto": 43.7,
  "America/Vancouver": 49.3,
  "Asia/Bangkok": 13.8,
  "Asia/Dhaka": 23.8,
  "Asia/Dubai": 25.2,
  "Asia/Ho_Chi_Minh": 10.8,
  "Asia/Hong_Kong": 22.3,
  "Asia/Jakarta": -6.2,
  "Asia/Jerusalem": 31.8,
  "Asia/Karachi": 24.9,
  "Asia/Kathmandu": 27.7,
  "Asia/Kolkata": 22.6,
  "Asia/Manila": 14.6,
  "Asia/Seoul": 37.6,
  "Asia/Shanghai": 31.2,
  "Asia/Singapore": 1.35,
  "Asia/Taipei": 25,
  "Asia/Tehran": 35.7,
  "Asia/Tokyo": 35.7,
  "Asia/Yekaterinburg": 56.8,
  "Atlantic/Reykjavik": 64.1,
  "Australia/Adelaide": -34.9,
  "Australia/Brisbane": -27.5,
  "Australia/Melbourne": -37.8,
  "Australia/Perth": -32,
  "Australia/Sydney": -33.9,
  "Europe/Amsterdam": 52.4,
  "Europe/Athens": 38,
  "Europe/Berlin": 52.5,
  "Europe/Helsinki": 60.2,
  "Europe/Istanbul": 41,
  "Europe/Kyiv": 50.4,
  "Europe/Lisbon": 38.7,
  "Europe/London": 51.5,
  "Europe/Madrid": 40.4,
  "Europe/Moscow": 55.8,
  "Europe/Oslo": 59.9,
  "Europe/Paris": 48.9,
  "Europe/Rome": 41.9,
  "Europe/Stockholm": 59.3,
  "Europe/Warsaw": 52.2,
  "Pacific/Auckland": -36.9,
  "Pacific/Fiji": -18,
  "Pacific/Honolulu": 21.3,
};

const REGION_LATITUDES: Record<string, number> = {
  Africa: 5,
  America: 35,
  Antarctica: -75,
  Arctic: 75,
  Asia: 30,
  Atlantic: 40,
  Australia: -30,
  Europe: 50,
  Indian: -10,
  Pacific: -5,
};

const FALLBACK_LATITUDE = 40;

export function latitudeForZone(zone: string | undefined): number {
  if (!zone) return FALLBACK_LATITUDE;
  const exact = ZONE_LATITUDES[zone];
  if (exact !== undefined) return exact;
  const region = zone.split("/")[0];
  return REGION_LATITUDES[region] ?? FALLBACK_LATITUDE;
}

export function standardOffsetHours(date: Date): number {
  const year = date.getFullYear();
  const january = new Date(year, 0, 1).getTimezoneOffset();
  const july = new Date(year, 6, 1).getTimezoneOffset();
  return -Math.max(january, july) / 60;
}

export function placeFromClock(date: Date, zone?: string): Place {
  const resolved = zone ?? Intl.DateTimeFormat().resolvedOptions().timeZone;
  return {
    latitude: latitudeForZone(resolved),
    longitude: standardOffsetHours(date) * 15,
  };
}

function toDays(date: Date): number {
  return date.valueOf() / DAY_MS - 0.5 + JULIAN_1970 - JULIAN_2000;
}

function rightAscension(longitude: number, latitude: number): number {
  return Math.atan2(
    Math.sin(longitude) * Math.cos(OBLIQUITY) -
      Math.tan(latitude) * Math.sin(OBLIQUITY),
    Math.cos(longitude),
  );
}

function declination(longitude: number, latitude: number): number {
  return Math.asin(
    Math.sin(latitude) * Math.cos(OBLIQUITY) +
      Math.cos(latitude) * Math.sin(OBLIQUITY) * Math.sin(longitude),
  );
}

function azimuthOf(hourAngle: number, latitude: number, dec: number): number {
  return Math.atan2(
    Math.sin(hourAngle),
    Math.cos(hourAngle) * Math.sin(latitude) -
      Math.tan(dec) * Math.cos(latitude),
  );
}

function altitudeOf(hourAngle: number, latitude: number, dec: number): number {
  return Math.asin(
    Math.sin(latitude) * Math.sin(dec) +
      Math.cos(latitude) * Math.cos(dec) * Math.cos(hourAngle),
  );
}

function siderealTime(days: number, westLongitude: number): number {
  return RAD * (280.16 + 360.9856235 * days) - westLongitude;
}

function sunCoordinates(days: number) {
  const anomaly = RAD * (357.5291 + 0.98560028 * days);
  const center =
    RAD *
    (1.9148 * Math.sin(anomaly) +
      0.02 * Math.sin(2 * anomaly) +
      0.0003 * Math.sin(3 * anomaly));
  const longitude = anomaly + center + EARTH_PERIHELION + Math.PI;
  return { dec: declination(longitude, 0), ra: rightAscension(longitude, 0) };
}

function moonCoordinates(days: number) {
  const meanLongitude = RAD * (218.316 + 13.176396 * days);
  const anomaly = RAD * (134.963 + 13.064993 * days);
  const distanceArg = RAD * (93.272 + 13.22935 * days);
  const longitude = meanLongitude + RAD * 6.289 * Math.sin(anomaly);
  const latitude = RAD * 5.128 * Math.sin(distanceArg);
  return {
    ra: rightAscension(longitude, latitude),
    dec: declination(longitude, latitude),
    distance: 385_001 - 20_905 * Math.cos(anomaly),
  };
}

export function sunPosition(date: Date, place: Place): Horizontal {
  const days = toDays(date);
  const { dec, ra } = sunCoordinates(days);
  const hourAngle = siderealTime(days, RAD * -place.longitude) - ra;
  const latitude = RAD * place.latitude;
  return {
    azimuth: azimuthOf(hourAngle, latitude, dec),
    altitude: altitudeOf(hourAngle, latitude, dec),
  };
}

export function moonPosition(date: Date, place: Place): MoonState {
  const days = toDays(date);
  const moon = moonCoordinates(days);
  const sun = sunCoordinates(days);
  const hourAngle = siderealTime(days, RAD * -place.longitude) - moon.ra;
  const latitude = RAD * place.latitude;
  const elongation = Math.acos(
    Math.sin(sun.dec) * Math.sin(moon.dec) +
      Math.cos(sun.dec) * Math.cos(moon.dec) * Math.cos(sun.ra - moon.ra),
  );
  const incidence = Math.atan2(
    SUN_DISTANCE_KM * Math.sin(elongation),
    moon.distance - SUN_DISTANCE_KM * Math.cos(elongation),
  );
  const brightLimb = Math.atan2(
    Math.cos(sun.dec) * Math.sin(sun.ra - moon.ra),
    Math.sin(sun.dec) * Math.cos(moon.dec) -
      Math.cos(sun.dec) * Math.sin(moon.dec) * Math.cos(sun.ra - moon.ra),
  );
  return {
    azimuth: azimuthOf(hourAngle, latitude, moon.dec),
    altitude: altitudeOf(hourAngle, latitude, moon.dec),
    fraction: (1 + Math.cos(incidence)) / 2,
    phase: 0.5 + (0.5 * incidence * (brightLimb < 0 ? -1 : 1)) / Math.PI,
  };
}

export function seasonFor(date: Date, latitude: number): Season {
  const month = date.getMonth();
  const northern: Season[] = [
    "winter",
    "winter",
    "spring",
    "spring",
    "spring",
    "summer",
    "summer",
    "summer",
    "autumn",
    "autumn",
    "autumn",
    "winter",
  ];
  const season = northern[month];
  if (latitude >= 0) return season;
  const flipped: Record<Season, Season> = {
    winter: "summer",
    summer: "winter",
    spring: "autumn",
    autumn: "spring",
  };
  return flipped[season];
}

export function localHours(date: Date): number {
  return date.getHours() + date.getMinutes() / 60 + date.getSeconds() / 3600;
}

export function viewDirection(
  horizontal: Horizontal,
  latitude: number,
): [number, number, number] {
  const facing = latitude >= 0 ? 0 : Math.PI;
  const relative = horizontal.azimuth - facing;
  const shown = displayAltitude(horizontal.altitude);
  const flat = Math.cos(shown);
  return [
    Math.sin(relative) * flat,
    Math.sin(shown),
    -Math.cos(relative) * flat,
  ];
}

export function displayAltitude(altitude: number): number {
  if (altitude <= 0) return altitude;
  const limit = 30 * RAD;
  return limit * (1 - Math.exp(-altitude / (35 * RAD)));
}
