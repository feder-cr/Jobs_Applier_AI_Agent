// Turns a place in someone's own words into what the job search filters by: a city, a state and a country.
import type { CatalogJobsQuery } from "./tsenta/client";

export type Where = Pick<CatalogJobsQuery, "country" | "state" | "city" | "workplaceType">;

/** `known` is false for a word this file does not know. It is then tried as the name of a city. */
export function findPlace(words: string): { where: Where; known: boolean } {
  const remote = /\bremote\b/i.test(words);
  const rest = words.replace(/\b(remote|anywhere|worldwide)\b/gi, " ").replace(/[()]/g, " ");
  const parts = rest
    .split(/,| - |\//)
    .map((part) => part.replace(/^[\s-]+|[\s-]+$/g, "").replace(/\s+/g, " "))
    .filter(Boolean);
  const { where, known } = parts.length === 0 ? { where: {}, known: true } : resolve(parts);
  return { where: remote ? { ...where, workplaceType: "REMOTE" } : where, known };
}

/** The name of a country by its code, or null when no country has it. */
export function countryName(code: string): string | null {
  return CODES.has(code) ? (names.of(code) ?? null) : null;
}

/** The country of "GB" or "GBR", or null. "CA" and "DE" are also states, and `isStateCode` says so. */
export const countryOfCode = (code: string): string | null => (CODES.has(code) ? code : (BY_THREE.get(code) ?? null));
export const isStateCode = (code: string): boolean => STATE_CODES.get(code)?.country === "US";

/** The countries a text names, by their codes. "US" is one, and the "us" of "join us" is none. */
export function countriesIn(text: string): Set<string> {
  const words = ` ${plain(text)} `;
  const named = [...COUNTRIES].filter(
    ([name]) =>
      words.includes(` ${name} `) && (name.length > 2 || new RegExp(`\\b${name.toUpperCase()}\\b`).test(text)),
  );
  return new Set(named.map(([, code]) => code));
}

/** These have no postal codes, so nobody there can be asked for one. */
export const NO_POSTAL_CODES = new Set(
  "AE AG AO AW BF BI BJ BO BS BW BZ CD CF CG CI CK CM DJ DM ER FJ GA GD GM GQ GY HK KI KM KN KP ML MO MR MW NR NU QA RW SB SC SL SR ST SY TD TG TK TL TO TV UG VU YE ZW".split(
    " ",
  ),
);
/** The United States and the territories that share its ZIP codes. */
export const ZIP_COUNTRIES = new Set(["US", "PR", "GU", "VI", "AS", "MP"]);

function resolve(parts: string[]): { where: Where; known: boolean } {
  const [first = "", ...others] = parts;
  const city = CITIES.get(plain(first));
  const last = others.at(-1);
  if (last === undefined) {
    const one = city ?? REGIONS.get(plain(first)) ?? country(first) ?? byStateCode(first);
    return one ? { where: one, known: true } : { where: { city: first }, known: false };
  }
  // "Berlin, Munich" and "Germany, Austria" are two places, and nobody should get the jobs of one without a word.
  const place = plain(last);
  const another = CITIES.has(place) && !REGIONS.has(place) && !country(last) && CITIES.get(place)?.city !== city?.city;
  if (another || (!city && country(first) && country(last) && country(first)?.country !== country(last)?.country))
    return { where: { city: parts.join(", ") }, known: false };
  // "Berlin, DE" and "Dover, DE": a code can be a country or a state, and the city says which.
  const home = city?.country;
  const itsCountry = country(last);
  if (home && (itsCountry?.country === home || last.toUpperCase() === home)) return { where: city, known: true };
  const region = others.map((part) => REGIONS.get(plain(part)) ?? byStateCode(part)).find(Boolean) ?? null;
  const around = region && (!itsCountry || itsCountry.country === region.country) ? region : itsCountry;
  const name = city?.city ?? first;
  if (around) return { where: { ...around, city: name }, known: true };
  return { where: city ?? { city: name }, known: city !== undefined };
}

function byStateCode(code: string): Where | undefined {
  return STATE_CODES.get(code.toUpperCase().replaceAll(".", "")); // "TX", "D.C."
}

function country(words: string): Where | undefined {
  const code = COUNTRIES.get(plain(words)) ?? (CODES.has(words) && !STATE_CODES.has(words) ? words : undefined);
  return code ? { country: code } : undefined;
}

/** "München" and "MUNCHEN" are the same word, and so are "St. Louis" and "st louis". */
function plain(words: string): string {
  return words
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .replace(/ß/g, "ss")
    .replace(/ø/g, "o")
    .replace(/ł/g, "l")
    .replace(/[^\p{L}\p{N}]+/gu, " ")
    .trim();
}

// ISO 3166-1. The names come from the runtime, and the ones people use besides them are below.
const CODES = new Set(
  (
    "AD AE AF AG AI AL AM AO AQ AR AS AT AU AW AX AZ BA BB BD BE BF BG BH BI BJ BL BM BN BO BQ BR BS BT BV BW BY BZ CA CC " +
    "CD CF CG CH CI CK CL CM CN CO CR CU CV CW CX CY CZ DE DJ DK DM DO DZ EC EE EG EH ER ES ET FI FJ FK FM FO FR GA GB GD " +
    "GE GF GG GH GI GL GM GN GP GQ GR GS GT GU GW GY HK HM HN HR HT HU ID IE IL IM IN IO IQ IR IS IT JE JM JO JP KE KG KH " +
    "KI KM KN KP KR KW KY KZ LA LB LC LI LK LR LS LT LU LV LY MA MC MD ME MF MG MH MK ML MM MN MO MP MQ MR MS MT MU MV MW " +
    "MX MY MZ NA NC NE NF NG NI NL NO NP NR NU NZ OM PA PE PF PG PH PK PL PM PN PR PS PT PW PY QA RE RO RS RU RW SA SB SC " +
    "SD SE SG SH SI SJ SK SL SM SN SO SR SS ST SV SX SY SZ TC TD TF TG TH TJ TK TL TM TN TO TR TT TV TW TZ UA UG UM US UY " +
    "UZ VA VC VE VG VI VN VU WF WS YE YT ZA ZM ZW"
  ).split(" "),
);
// The same countries in the same order.
const THREE_LETTERS = (
  "AND ARE AFG ATG AIA ALB ARM AGO ATA ARG ASM AUT AUS ABW ALA AZE BIH BRB BGD BEL BFA BGR BHR BDI BEN BLM BMU BRN " +
  "BOL BES BRA BHS BTN BVT BWA BLR BLZ CAN CCK COD CAF COG CHE CIV COK CHL CMR CHN COL CRI CUB CPV CUW CXR CYP CZE " +
  "DEU DJI DNK DMA DOM DZA ECU EST EGY ESH ERI ESP ETH FIN FJI FLK FSM FRO FRA GAB GBR GRD GEO GUF GGY GHA GIB GRL " +
  "GMB GIN GLP GNQ GRC SGS GTM GUM GNB GUY HKG HMD HND HRV HTI HUN IDN IRL ISR IMN IND IOT IRQ IRN ISL ITA JEY JAM " +
  "JOR JPN KEN KGZ KHM KIR COM KNA PRK KOR KWT CYM KAZ LAO LBN LCA LIE LKA LBR LSO LTU LUX LVA LBY MAR MCO MDA MNE " +
  "MAF MDG MHL MKD MLI MMR MNG MAC MNP MTQ MRT MSR MLT MUS MDV MWI MEX MYS MOZ NAM NCL NER NFK NGA NIC NLD NOR NPL " +
  "NRU NIU NZL OMN PAN PER PYF PNG PHL PAK POL SPM PCN PRI PSE PRT PLW PRY QAT REU ROU SRB RUS RWA SAU SLB SYC SDN " +
  "SWE SGP SHN SVN SJM SVK SLE SMR SEN SOM SUR SSD STP SLV SXM SYR SWZ TCA TCD ATF TGO THA TJK TKL TLS TKM TUN TON " +
  "TUR TTO TUV TWN TZA UKR UGA UMI USA URY UZB VAT VCT VEN VGB VIR VNM VUT WLF WSM YEM MYT ZAF ZMB ZWE"
).split(" ");
const BY_THREE = new Map([...CODES].map((code, at) => [THREE_LETTERS[at], code]));
const names = new Intl.DisplayNames("en", { type: "region" });
const COUNTRIES = new Map([...CODES].map((code) => [plain(names.of(code) ?? code), code]));
for (const [code, others] of Object.entries({
  US: "us, usa, u s, u s a, united states of america, america, the united states, states",
  GB: "uk, u k, great britain, britain",
  AE: "uae, emirates",
  AT: "osterreich",
  BE: "belgique, belgie",
  BR: "brasil",
  CH: "schweiz, suisse, svizzera",
  CI: "ivory coast",
  CZ: "czech republic, czech",
  DE: "deutschland",
  DK: "danmark",
  ES: "espana",
  FI: "suomi",
  HK: "hong kong",
  IT: "italia",
  KR: "korea, republic of korea",
  MX: "mexico",
  NL: "holland, the netherlands, nederland",
  NO: "norge",
  PL: "polska",
  SE: "sverige",
  TR: "turkey",
  VN: "viet nam",
})) {
  for (const other of others.split(", ")) COUNTRIES.set(other, code);
}

const STATES = {
  US:
    "AL Alabama, AK Alaska, AZ Arizona, AR Arkansas, CA California, CO Colorado, CT Connecticut, DE Delaware, " +
    "DC District of Columbia, FL Florida, GA Georgia, HI Hawaii, ID Idaho, IL Illinois, IN Indiana, IA Iowa, KS Kansas, " +
    "KY Kentucky, LA Louisiana, ME Maine, MD Maryland, MA Massachusetts, MI Michigan, MN Minnesota, MS Mississippi, " +
    "MO Missouri, MT Montana, NE Nebraska, NV Nevada, NH New Hampshire, NJ New Jersey, NM New Mexico, NY New York State, " +
    "NC North Carolina, ND North Dakota, OH Ohio, OK Oklahoma, OR Oregon, PA Pennsylvania, RI Rhode Island, " +
    "SC South Carolina, SD South Dakota, TN Tennessee, TX Texas, UT Utah, VT Vermont, VA Virginia, WA Washington, " +
    "WV West Virginia, WI Wisconsin, WY Wyoming",
  CA:
    "AB Alberta, BC British Columbia, MB Manitoba, NB New Brunswick, NL Newfoundland and Labrador, NS Nova Scotia, " +
    "NT Northwest Territories, NU Nunavut, ON Ontario, PE Prince Edward Island, QC Quebec, SK Saskatchewan, YT Yukon",
};
const STATE_CODES = new Map<string, Where>();
const REGIONS = new Map<string, Where>();
for (const [code, states] of Object.entries(STATES)) {
  for (const line of states.split(", ")) {
    const state = { country: code, state: line.slice(0, 2) };
    // By NL people mean the Netherlands, not Newfoundland and Labrador.
    if (state.state !== "NL") STATE_CODES.set(state.state, state);
    REGIONS.set(plain(line.slice(3)), state);
  }
}
REGIONS.set("washington dc", { country: "US", state: "DC" });
REGIONS.set("washington d c", { country: "US", state: "DC" });
for (const nation of ["England", "Scotland", "Wales", "Northern Ireland"]) {
  REGIONS.set(plain(nation), { country: "GB", state: nation });
}

// Cities people search for most, with the country, so that Paris is not the one in Texas. After = come other names.
const CITIES = new Map<string, Where>();
for (const [code, cities] of Object.entries({
  US:
    "New York=nyc=new york city=manhattan=brooklyn, San Francisco=sf=bay area=san francisco bay area=sf bay area, " +
    "Los Angeles=la, Chicago, Houston, Phoenix, Philadelphia=philly, San Antonio, San Diego, Dallas, Austin, San Jose, " +
    "Fort Worth, Jacksonville, Columbus, Charlotte, Indianapolis, Seattle, Denver, Boston, Nashville, Detroit, Portland, " +
    "Las Vegas, Memphis, Louisville, Baltimore, Milwaukee, Albuquerque, Tucson, Fresno, Sacramento, Kansas City, Atlanta, " +
    "Omaha, Raleigh, Miami, Oakland, Minneapolis, Tulsa, Tampa, New Orleans, Cleveland, Pittsburgh, Cincinnati, " +
    "St. Louis=saint louis, Orlando, Salt Lake City, Boulder, Durham, Palo Alto, Mountain View, Santa Clara, Sunnyvale, " +
    "Cambridge, Jersey City, Irvine, Richmond, Madison, Honolulu, Ann Arbor, Bellevue, Redmond, Arlington",
  CA: "Toronto, Montreal, Vancouver, Calgary, Edmonton, Ottawa, Winnipeg, Waterloo, Halifax",
  GB:
    "London=greater london, Manchester, Birmingham, Leeds, Glasgow, Edinburgh, Bristol, Liverpool, Sheffield, Cardiff, " +
    "Belfast, Nottingham, Oxford, Newcastle upon Tyne=newcastle, Brighton, Reading",
  DE:
    "Berlin, Munich=munchen=muenchen, Hamburg, Cologne=koln=koeln, Frankfurt=frankfurt am main, Stuttgart, " +
    "Düsseldorf=duesseldorf, Leipzig, Dresden, Hanover=hannover, Nuremberg=nurnberg=nuernberg, Bremen, Dortmund, Essen, " +
    "Karlsruhe, Mannheim, Bonn",
  FR: "Paris, Lyon, Marseille, Toulouse, Nice, Nantes, Bordeaux, Lille, Strasbourg, Grenoble",
  ES: "Madrid, Barcelona, Valencia, Seville=sevilla, Malaga, Bilbao",
  IT: "Milan=milano, Rome=roma, Turin=torino, Bologna, Florence=firenze, Naples=napoli",
  NL: "Amsterdam, Rotterdam, The Hague=den haag, Utrecht, Eindhoven",
  BE: "Brussels=bruxelles=brussel, Antwerp=antwerpen, Ghent=gent",
  CH: "Zurich, Geneva=geneve=genf, Basel, Lausanne, Bern",
  AT: "Vienna=wien, Graz, Salzburg, Linz",
  IE: "Dublin, Cork, Galway",
  PT: "Lisbon=lisboa, Porto=oporto",
  PL: "Warsaw=warszawa, Krakow=cracow, Wroclaw, Gdansk, Poznan",
  CZ: "Prague=praha, Brno",
  DK: "Copenhagen=kobenhavn, Aarhus",
  SE: "Stockholm, Gothenburg=goteborg, Malmö=malmo",
  NO: "Oslo, Bergen",
  FI: "Helsinki, Tampere, Espoo",
  HU: "Budapest",
  RO: "Bucharest=bucuresti, Cluj-Napoca=cluj",
  BG: "Sofia",
  GR: "Athens",
  RS: "Belgrade=beograd",
  EE: "Tallinn",
  LV: "Riga",
  LT: "Vilnius",
  UA: "Kyiv=kiev, Lviv",
  TR: "Istanbul, Ankara",
  IL: "Tel Aviv=tel aviv yafo, Jerusalem, Haifa",
  AE: "Dubai, Abu Dhabi",
  SA: "Riyadh, Jeddah",
  EG: "Cairo",
  NG: "Lagos",
  KE: "Nairobi",
  ZA: "Cape Town, Johannesburg",
  IN:
    "Bengaluru=bangalore, Mumbai=bombay, Delhi=new delhi, Hyderabad, Chennai=madras, Pune, Kolkata=calcutta, " +
    "Gurugram=gurgaon, Noida, Ahmedabad",
  PK: "Karachi, Lahore, Islamabad",
  BD: "Dhaka",
  CN: "Shanghai, Beijing, Shenzhen, Guangzhou, Hangzhou",
  TW: "Taipei",
  JP: "Tokyo, Osaka, Kyoto, Fukuoka",
  KR: "Seoul, Busan",
  TH: "Bangkok",
  VN: "Ho Chi Minh City=saigon, Hanoi",
  MY: "Kuala Lumpur",
  ID: "Jakarta",
  PH: "Manila, Makati, Cebu City=cebu",
  AU: "Sydney, Melbourne, Brisbane, Perth, Adelaide, Canberra",
  NZ: "Auckland, Wellington, Christchurch",
  BR: "São Paulo, Rio de Janeiro, Belo Horizonte, Curitiba",
  AR: "Buenos Aires",
  CL: "Santiago",
  CO: "Bogotá, Medellín",
  PE: "Lima",
  MX: "Mexico City=ciudad de mexico=cdmx, Guadalajara, Monterrey",
})) {
  for (const line of cities.split(", ")) {
    const [city = "", ...others] = line.split("=");
    for (const name of [plain(city), ...others]) CITIES.set(name, { country: code, city });
  }
}
