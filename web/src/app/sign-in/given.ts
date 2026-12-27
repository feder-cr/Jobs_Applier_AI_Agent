// The address someone typed on the start page, kept in the tab until this page has it. It never stands in an address.
const GIVEN = "aihawk-email";

export function giveEmail(email: string) {
  sessionStorage.setItem(GIVEN, email.trim());
}

/** Once: whoever comes here again later finds the field as they left it. */
export function takeEmail(): string | null {
  const email = sessionStorage.getItem(GIVEN);
  sessionStorage.removeItem(GIVEN);
  return email;
}
