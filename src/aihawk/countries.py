"""The countries by the two letters the API knows them by, for a person who types a name."""

from __future__ import annotations

NAMES = {
    "AE": "United Arab Emirates", "AR": "Argentina", "AT": "Austria", "AU": "Australia", "BD": "Bangladesh", "BE": "Belgium", "BG": "Bulgaria",
    "BR": "Brazil", "CA": "Canada", "CH": "Switzerland", "CL": "Chile", "CN": "China", "CO": "Colombia", "CR": "Costa Rica", "CY": "Cyprus",
    "CZ": "Czechia", "DE": "Germany", "DK": "Denmark", "EE": "Estonia", "EG": "Egypt", "ES": "Spain", "FI": "Finland", "FR": "France",
    "GB": "United Kingdom", "GH": "Ghana", "GR": "Greece", "HK": "Hong Kong", "HR": "Croatia", "HU": "Hungary", "ID": "Indonesia", "IE": "Ireland",
    "IL": "Israel", "IN": "India", "IS": "Iceland", "IT": "Italy", "JP": "Japan", "KE": "Kenya", "KR": "South Korea", "LT": "Lithuania",
    "LU": "Luxembourg", "LV": "Latvia", "MA": "Morocco", "MT": "Malta", "MX": "Mexico", "MY": "Malaysia", "NG": "Nigeria", "NL": "Netherlands",
    "NO": "Norway", "NZ": "New Zealand", "PE": "Peru", "PH": "Philippines", "PK": "Pakistan", "PL": "Poland", "PT": "Portugal", "RO": "Romania",
    "RS": "Serbia", "SA": "Saudi Arabia", "SE": "Sweden", "SG": "Singapore", "SI": "Slovenia", "SK": "Slovakia", "TH": "Thailand", "TR": "Turkey",
    "TW": "Taiwan", "UA": "Ukraine", "US": "United States", "UY": "Uruguay", "VN": "Vietnam", "ZA": "South Africa",
}  # fmt: skip
OTHER_NAMES = {
    "uk": "GB", "great britain": "GB", "england": "GB", "scotland": "GB", "wales": "GB", "usa": "US", "u.s.": "US", "u.s.a.": "US", "america": "US",
    "united states of america": "US", "czech republic": "CZ", "the netherlands": "NL", "holland": "NL", "korea": "KR", "uae": "AE",
    "deutschland": "DE", "italia": "IT", "españa": "ES", "österreich": "AT", "schweiz": "CH", "brasil": "BR", "türkiye": "TR",
}  # fmt: skip
CODES = {**{name.lower(): code for code, name in NAMES.items()}, **OTHER_NAMES}


def country_code(text: str) -> str:
    """The two letters of a country given by name or by them; empty when it is neither. Any two letters are taken: the list above
    is of the countries people name most, and the API knows them all."""
    text = " ".join(text.split())
    if found := CODES.get(text.lower()):
        return found
    return text.upper() if len(text) == 2 and text.isascii() and text.isalpha() else ""


def country_name(code: str) -> str:
    return NAMES.get(code.upper(), code)
